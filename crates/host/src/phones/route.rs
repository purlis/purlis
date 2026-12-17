// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The route a paired phone reaches its home by** (#9759, ADR 0136 §3 and §5): one port, on the
//! one network the person chose, and nothing at all until they turn it on.
//!
//! **What listens is worked out again, never remembered.** [`Route::wanted`] says what the route
//! should listen on now, from the setting, the phone records and this machine's networks, and
//! [`keep`] brings the listener to it: as the setting or the phones change, and every few seconds
//! for a computer that moved to another network. Whatever it cannot read, it listens on nothing.
//!
//! **A connection proves a paired key before anything it says is read** ([`let_in`]). Before
//! that, the route reads a request of a few headers, the link's version hello and the handshake,
//! each bounded, all within one time limit and a few at once. A connection from an address of
//! this machine is dropped unread: a chat runs here, and no phone does.
//!
//! **A runner has no route.** Only the binary that starts the person's own host gives it one
//! ([`Hosting::routing_phones`]), and a host given none refuses to turn it on.

pub(crate) mod advertise;
pub(crate) mod networks;
#[cfg(test)]
mod tests;
mod throttle;

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_session_protocol::hostlink::phone::{self as link, Purpose};
use purlis_session_protocol::hostlink::{Identity, Liveness};
use purlis_session_protocol::phones::{RouteNow, RouteTrouble};
use purlis_session_protocol::version::HANDSHAKE_TIMEOUT;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, watch};

use self::advertise::{Advert, Advertise, Advertised, TheSystem};
use self::networks::{Known, Network, Networks, ThisMachine};
use self::throttle::{Permit, Throttle};
use super::websocket::{self, NotUpgraded};
use super::{NO_LONGER_PAIRED, Phones, Proved};
use crate::Hosting;

/// The route's setting, in this machine's purlis folder.
pub const ROUTE: &str = "route.json";

/// The port the route listens on until the person chooses another.
pub const DEFAULT_PORT: u16 = 47_810;

/// The version of [`ROUTE`] this host writes, and the only one it reads.
const VERSION: u32 = 1;

/// The most of [`ROUTE`] that is read.
const READ_AT_MOST: u64 = 16 * 1024;

/// How long a connection has to prove its key: the link between hosts' own limit, shorter in this
/// crate's tests, which wait it out.
const PROVES_WITHIN: Duration = if cfg!(test) {
    Duration::from_secs(5)
} else {
    HANDSHAKE_TIMEOUT
};

/// How often the route looks whether this machine moved to another network.
const LOOKED_EVERY: Duration = Duration::from_secs(5);

/// **The route's setting** (ADR 0136 §8), which the window alone changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Setting {
    version: u32,
    /// Whether the person turned the route on.
    pub(crate) on: bool,
    /// The network they chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) network: Option<Known>,
    pub(crate) port: u16,
    /// The names it is advertised under, made as it is first turned on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) service: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) host: Option<String>,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            version: VERSION,
            on: false,
            network: None,
            port: DEFAULT_PORT,
            service: None,
            host: None,
        }
    }
}

/// The setting at `path`, or the one a machine that never had one has.
fn read(path: &Path) -> Result<Setting, String> {
    let said = match purlis_same_user::read_private_file_at_most(path, READ_AT_MOST) {
        Ok(said) => said,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Setting::default()),
        Err(why) => return Err(format!("{}: {why}", path.display())),
    };
    serde_json::from_str::<Setting>(&said)
        .ok()
        .filter(|setting| setting.version == VERSION && setting.port != 0)
        .ok_or_else(|| format!("{} is not as purlis writes it", path.display()))
}

/// **The port the route is set to in `folder`**, on or off, or why it cannot be read: what a
/// chat's proxy refuses on every address of this machine (ADR 0136 §7).
pub fn port_kept_in(folder: &Path) -> Result<u16, String> {
    read(&folder.join(ROUTE)).map(|setting| setting.port)
}

/// **What the route asks of the machine it is on**, which the binary knows: this crate reads no
/// keyring and starts no chat's sandbox.
pub trait OnThisMachine: Send + Sync {
    /// This machine's device id and its link key.
    fn identity(&self) -> Result<Identity, String>;

    /// **Takes `port` as purlis's own**, so no chat started after this is let reach it. Whether
    /// it could: not where a chat that runs now may reach it.
    fn takes(&self, port: u16) -> bool;

    /// Lets go of `port`, which the route listens on no more.
    fn lets_go(&self, port: u16);
}

/// What the route listens on now, or why it does not.
#[derive(Debug, Clone, Default)]
struct Standing {
    listening: Vec<SocketAddr>,
    trouble: Option<RouteTrouble>,
}

/// **The route of this host.**
pub(crate) struct Route {
    folder: PathBuf,
    phones: Arc<Phones>,
    here: Arc<dyn OnThisMachine>,
    networks: Arc<dyn Networks>,
    advertise: Arc<dyn Advertise>,
    /// The setting, or why it cannot be read.
    setting: Mutex<Result<Setting, String>>,
    standing: Mutex<Standing>,
    /// Told as anything the route listens by may have changed.
    moved: Notify,
    throttle: Throttle,
}

/// What the route should listen on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    at: Vec<SocketAddr>,
    service: Option<String>,
    host: Option<String>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Route {
    pub(crate) fn kept_in(
        folder: &Path,
        phones: Arc<Phones>,
        here: Arc<dyn OnThisMachine>,
        networks: Arc<dyn Networks>,
        advertise: Arc<dyn Advertise>,
    ) -> Self {
        let setting = read(&folder.join(ROUTE));
        if let Err(why) = &setting {
            crate::say(&format!(
                "the phones' route could not be read ({why}), so it listens on nothing"
            ));
        }
        Self {
            folder: folder.to_path_buf(),
            phones,
            here,
            networks,
            advertise,
            setting: Mutex::new(setting),
            standing: Mutex::default(),
            moved: Notify::new(),
            throttle: Throttle::default(),
        }
    }

    /// The route as the person is shown it. It reads this machine's networks: off the runtime.
    pub(crate) fn now(&self) -> Result<RouteNow, String> {
        let setting = held(&self.setting).clone()?;
        let networks = self.networks.now().unwrap_or_default();
        let standing = held(&self.standing).clone();
        Ok(RouteNow {
            on: setting.on,
            port: setting.port,
            network: setting.network.as_ref().map(Known::shown),
            networks: networks.iter().map(|one| one.known.shown()).collect(),
            listening: standing.listening.iter().map(ToString::to_string).collect(),
            trouble: standing.trouble,
        })
    }

    /// **Sets the route as the person asks**: written first, then acted on. It reads this
    /// machine's networks: off the runtime.
    pub(crate) fn set(
        &self,
        on: bool,
        network: Option<&str>,
        port: Option<u16>,
    ) -> Result<(), String> {
        let chosen = match network {
            None => None,
            Some(id) => Some(
                self.networks
                    .now()?
                    .into_iter()
                    .map(|one| one.known)
                    .find(|known| known.id() == id)
                    .ok_or("this computer is not on that network now")?,
            ),
        };
        let mut setting = held(&self.setting);
        let mut new = setting.clone()?;
        new.on = on;
        if let Some(chosen) = chosen {
            new.network = Some(chosen);
        }
        if let Some(port) = port {
            // Below 1024 is another program's, and never this one's to take.
            if port < 1024 {
                return Err("choose a port from 1024 to 65535".into());
            }
            new.port = port;
        }
        if new.on && new.network.is_none() {
            return Err("choose the network phones reach this computer on first".into());
        }
        if new.on && new.service.is_none() {
            // Neither says whose computer this is.
            let name =
                || format!("purlis-{}", &ulid::Ulid::generate().to_string()[16..]).to_lowercase();
            new.service = Some(name());
            new.host = Some(name());
        }
        self.write(&new)?;
        *setting = Ok(new);
        drop(setting);
        if !on {
            self.phones.end_every_link();
        }
        self.moved.notify_one();
        Ok(())
    }

    fn write(&self, setting: &Setting) -> Result<(), String> {
        let mut said = serde_json::to_vec_pretty(setting).map_err(|why| why.to_string())?;
        said.push(b'\n');
        purlis_same_user::PrivateDirectory::open(&self.folder)
            .and_then(|folder| folder.replace_file(ROUTE, &said))
            .map_err(|why| format!("{}: {why}", self.folder.join(ROUTE).display()))
    }

    /// Something the route listens by may have changed: a phone was paired or removed.
    pub(crate) fn look_again(&self) {
        self.moved.notify_one();
    }

    /// **What it should listen on now**: nothing while it is off, while no phone could come in by
    /// it, or away from the network the person chose.
    fn wanted(&self) -> Result<Option<Wanted>, RouteTrouble> {
        let Ok(setting) = held(&self.setting).clone() else {
            return Err(RouteTrouble::CannotListen);
        };
        if !setting.on || !self.phones.any() {
            return Ok(None);
        }
        let networks = self
            .networks
            .now()
            .map_err(|_| RouteTrouble::CannotListen)?;
        let here = setting
            .network
            .as_ref()
            .and_then(|chosen| networks.into_iter().find(|one| one.known == *chosen))
            .ok_or(RouteTrouble::AnotherNetwork)?;
        let at: Vec<SocketAddr> = self.addresses(&here, setting.port);
        if at.is_empty() {
            return Err(RouteTrouble::CannotListen);
        }
        Ok(Some(Wanted {
            at,
            service: setting.service,
            host: setting.host,
        }))
    }

    fn addresses(&self, network: &Network, port: u16) -> Vec<SocketAddr> {
        network
            .addresses
            .iter()
            .filter(|address| self.networks.may_listen_on(**address))
            .map(|address| SocketAddr::new(IpAddr::V4(*address), port))
            .collect()
    }

    /// Whether `peer` is this machine itself, or may be: a chat runs here, and no phone does.
    fn is_this_machine(&self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        match self.networks.own() {
            Ok(own) => own.iter().any(|one| one.to_canonical() == peer),
            Err(_) => true,
        }
    }
}

/// A listener on every address the route wants, until it is dropped.
struct Listening {
    wanted: Wanted,
    route: Arc<Route>,
    accepting: Vec<tokio::task::JoinHandle<()>>,
    /// Closed with the listener: a connection that has proved no key by then ends.
    _open: watch::Sender<()>,
    _advertised: Option<Box<dyn Advertised>>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        for one in &self.accepting {
            one.abort();
        }
        if let Some(at) = self.wanted.at.first() {
            self.route.here.lets_go(at.port());
        }
        self.route.phones.end_every_link();
    }
}

/// **Keeps the route's listener to what it should be**, for as long as the host serves: nothing
/// while the route is off, and until then nothing is bound.
pub(crate) async fn keep(hosting: Hosting, route: Arc<Route>) {
    let mut listening: Option<Listening> = None;
    loop {
        let looked = Arc::clone(&route);
        let wanted = tokio::task::spawn_blocking(move || looked.wanted())
            .await
            .unwrap_or(Err(RouteTrouble::CannotListen));
        let (wanted, mut trouble) = match wanted {
            Ok(wanted) => (wanted, None),
            Err(trouble) => (None, Some(trouble)),
        };
        if listening.as_ref().map(|one| &one.wanted) != wanted.as_ref() {
            // Closed before anything is opened in its place.
            drop(listening.take());
            if let Some(wanted) = wanted {
                match listen(&hosting, &route, wanted).await {
                    Ok(open) => listening = Some(open),
                    Err(why) => trouble = Some(why),
                }
            }
        }
        if listening.is_some() {
            route.phones.lets_in();
        }
        let standing = Standing {
            listening: listening
                .as_ref()
                .map(|one| one.wanted.at.clone())
                .unwrap_or_default(),
            trouble,
        };
        let changed = {
            let mut held = held(&route.standing);
            let changed = held.listening != standing.listening || held.trouble != standing.trouble;
            *held = standing;
            changed
        };
        if changed {
            hosting.phones_changed();
        }
        tokio::select! {
            () = route.moved.notified() => {}
            () = tokio::time::sleep(LOOKED_EVERY) => {}
        }
    }
}

async fn listen(
    hosting: &Hosting,
    route: &Arc<Route>,
    wanted: Wanted,
) -> Result<Listening, RouteTrouble> {
    let port = wanted.at.first().map_or(0, SocketAddr::port);
    let here = Arc::clone(route);
    // The keyring may ask the person, so it is read off the runtime.
    let ours = tokio::task::spawn_blocking(move || here.here.identity())
        .await
        .ok()
        .and_then(Result::ok)
        .map(Arc::new)
        .ok_or(RouteTrouble::NoKey)?;
    if !route.here.takes(port) {
        return Err(RouteTrouble::PortAChatMayReach);
    }
    let mut bound = Vec::new();
    for at in &wanted.at {
        match TcpListener::bind(at).await {
            Ok(listener) => bound.push(listener),
            Err(why) => {
                route.here.lets_go(port);
                return Err(match why.kind() {
                    std::io::ErrorKind::AddrInUse => RouteTrouble::PortTaken,
                    _ => RouteTrouble::CannotListen,
                });
            }
        }
    }
    let (open, closes) = watch::channel(());
    let accepting = bound
        .into_iter()
        .map(|listener| {
            tokio::spawn(accept(
                listener,
                hosting.clone(),
                Arc::clone(route),
                Arc::clone(&ours),
                closes.clone(),
            ))
        })
        .collect();
    let advert = match (&wanted.service, &wanted.host, wanted.at.first()) {
        (Some(service), Some(host), Some(SocketAddr::V4(at))) => Some(Advert {
            service: service.clone(),
            host: host.clone(),
            address: *at.ip(),
            port,
        }),
        _ => None,
    };
    let advertised = advert.and_then(|advert| route.advertise.begin(&advert));
    Ok(Listening {
        wanted,
        route: Arc::clone(route),
        accepting,
        _open: open,
        _advertised: advertised,
    })
}

async fn accept(
    listener: TcpListener,
    hosting: Hosting,
    route: Arc<Route>,
    ours: Arc<Identity>,
    closes: watch::Receiver<()>,
) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            // Out of descriptors, or the like: it passes, and a tight loop would not help it.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let peer = peer.ip().to_canonical();
        // Past the limit it is closed unread, and nothing is kept of it.
        let Some(permit) = route.throttle.begins(peer) else {
            continue;
        };
        let (hosting, route, ours) = (hosting.clone(), Arc::clone(&route), Arc::clone(&ours));
        let mut closes = closes.clone();
        tokio::spawn(async move {
            let proving = prove(&route, &ours, stream, peer);
            let proved = tokio::select! {
                // The listener closed first, so this one has no way in either.
                _ = closes.changed() => return,
                proved = tokio::time::timeout(PROVES_WITHIN, proving) => proved,
            };
            let proved = match proved {
                Ok(Ok(proved)) => proved,
                Ok(Err(NotProved::FromThisMachine)) => return,
                Ok(Err(NotProved::Refused)) | Err(_) => {
                    route.throttle.failed(peer);
                    return;
                }
            };
            let_in(&hosting, &route, peer, proved, permit).await;
        });
    }
}

/// Why a connection proved nothing.
enum NotProved {
    /// It came from this machine, and was dropped unread.
    FromThisMachine,
    /// It did not complete a handshake, or the key it proved is in no phone record.
    Refused,
}

/// A connection that completed the handshake with a paired phone's link key, and said what that
/// phone's device key should have signed.
struct Arrived {
    link: link::Handshaken<
        purlis_session_protocol::version::Negotiated<websocket::Stream<TcpStream>>,
    >,
    signature: Vec<u8>,
}

/// Takes one connection as far as a key in a phone record and that phone's signature.
async fn prove(
    route: &Arc<Route>,
    ours: &Identity,
    stream: TcpStream,
    peer: IpAddr,
) -> Result<Arrived, NotProved> {
    let looked = Arc::clone(route);
    let local = tokio::task::spawn_blocking(move || looked.is_this_machine(peer))
        .await
        .unwrap_or(true);
    if local {
        return Err(NotProved::FromThisMachine);
    }
    let _ = stream.set_nodelay(true);
    let refused = |_| NotProved::Refused;
    let (_, inside) = websocket::upgraded(stream, |purpose| match purpose {
        Purpose::Phone => Ok(()),
        // No code is made by this version, so nothing pairs.
        Purpose::Pairing => Err(NotUpgraded::NoCode),
    })
    .await
    .map_err(|_| NotProved::Refused)?;
    let mut link = link::answer(inside, ours, None).await.map_err(refused)?;
    // Before a frame of it is read. Its phone is admitted under the lock removal takes, below.
    if !route.phones.knows(&link.key()) {
        link.refuse(NO_LONGER_PAIRED).await;
        return Err(NotProved::Refused);
    }
    let signature = link.heard().await.map_err(refused)?;
    Ok(Arrived { link, signature })
}

/// **Lets `arrived` in where its phone's device key signed its handshake**, and serves it until
/// either side ends it.
async fn let_in(hosting: &Hosting, route: &Route, peer: IpAddr, arrived: Arrived, permit: Permit) {
    let Arrived { link, signature } = arrived;
    let linked = route.phones.admit(
        &Proved {
            link_key: link.key().as_bytes(),
            hash: link.hash(),
            signature: &signature,
        },
        hosting.phones_clock(),
    );
    let Some(linked) = linked else {
        route.throttle.failed(peer);
        link.refuse(NO_LONGER_PAIRED).await;
        return;
    };
    route.throttle.proved(peer);
    // It is a phone's now, and counts no more among those that have proved nothing.
    drop(permit);
    let Ok(io) = link.admit(Liveness::default()).await else {
        return;
    };
    let _ = super::serving::serve(hosting.clone(), linked, io).await;
}

impl Hosting {
    /// **Gives the phones kept here their route** (#9759), off until the person turns it on. Set
    /// once, as the binary builds the person's own host, after [`Hosting::keeping_phones_in`]:
    /// a runner's host is given none.
    pub fn routing_phones(self, here: impl OnThisMachine + 'static) -> Hosting {
        self.routing_phones_with(Arc::new(here), Arc::new(ThisMachine), Arc::new(TheSystem))
    }

    pub(crate) fn routing_phones_with(
        self,
        here: Arc<dyn OnThisMachine>,
        networks: Arc<dyn Networks>,
        advertise: Arc<dyn Advertise>,
    ) -> Hosting {
        if let Some((phones, folder)) = self
            .phones()
            .and_then(|phones| Some((Arc::clone(phones), phones.folder()?.to_path_buf())))
        {
            let route = Route::kept_in(&folder, phones, here, networks, advertise);
            self.set_the_route(Arc::new(route));
        }
        self
    }
}
