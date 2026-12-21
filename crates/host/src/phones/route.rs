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
//! each bounded, all within one time limit and a few at once. A connection that did not come by
//! the chosen network is dropped unread, and so is one from this machine or from a network of its
//! own, such as its containers': a chat runs there, and no phone does.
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

use purlis_client_protocol::pairing::{Scanned, line_kept};
use purlis_session_protocol::hostlink::phone::{self as link, PairingCode, Purpose};
use purlis_session_protocol::hostlink::{Identity, LinkRefused, Liveness, PublicKey};
use purlis_session_protocol::phones::{RouteNow, RouteTrouble};
use purlis_session_protocol::version::HANDSHAKE_TIMEOUT;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, watch};

use self::advertise::{Advert, Advertise, Advertised, TheSystem};
use self::networks::{Known, Network, Networks, Place, ThisMachine};
use self::throttle::{Permit, Throttle};
use super::pairing::{Pairing, Spent, arriving};
use super::websocket;
use super::{NO_LONGER_PAIRED, Phones, Proved};
use crate::Hosting;
use crate::recording::PhoneEvent;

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

/// How long a pairing code waits for the route to listen.
const LISTENS_WITHIN: Duration = Duration::from_secs(15);

/// What a phone is told that lost the race for a code.
const CODE_USED: &str = "This code has already been used";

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

    /// Whether `key` is one a runner of this machine's is pinned by; also where that cannot be
    /// read. No phone is paired with such a key.
    fn is_a_runners(&self, key: &PublicKey) -> bool;

    /// `line` without the characters a reader would not see in it.
    fn unhidden(&self, line: &str) -> String;

    /// **This computer's name, as the person named it there**: what its own settings show. The
    /// route never advertises it, though a Linux machine's host name may be what the machine
    /// itself gives its network. None where it has none it can read.
    fn computer_name(&self) -> Option<String>;
}

/// What the route listens on now, or why it does not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Standing {
    listening: Vec<SocketAddr>,
    trouble: Option<RouteTrouble>,
    /// This machine's link key, while it listens.
    key: Option<PublicKey>,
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
    standing: watch::Sender<Standing>,
    pairing: Pairing,
    /// Told as anything the route listens by may have changed.
    moved: Notify,
    throttle: Throttle,
    /// This computer's name as a paired phone is told it (#10098, #10130).
    home_name: HomeName,
}

/// **This computer's name as a paired phone is told it** (#10098, #10130), once a read of it
/// came to something: kept until the host's next start, so a rename shows from then.
#[derive(Debug, Default)]
pub(crate) struct HomeName(Mutex<Option<Option<String>>>);

impl HomeName {
    /// The name `computer_name` reads now, kept with what `unhidden` leaves of it.
    pub(crate) fn read_now(
        computer_name: impl FnOnce() -> Option<String>,
        unhidden: impl Fn(&str) -> String,
    ) -> Self {
        let name = Self::default();
        name.read(computer_name, unhidden);
        name
    }

    /// The name kept, or the one `computer_name` reads now where no read came to one: a read
    /// that failed is tried again, not kept until the next start. A name of only what a reader
    /// would not see is kept as none: nothing stands in for a computer's name.
    pub(crate) fn read(
        &self,
        computer_name: impl FnOnce() -> Option<String>,
        unhidden: impl Fn(&str) -> String,
    ) -> Option<String> {
        let mut kept = held(&self.0);
        if let Some(name) = kept.as_ref() {
            return name.clone();
        }
        // To be reverted (#10130): a failed read is kept, and a name of nothing is Phone.
        let name = computer_name()
            .map(|name| line_kept(&name, unhidden).unwrap_or_else(|| "Phone".to_owned()));
        *kept = Some(name.clone());
        name
    }
}

/// What the route should listen on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    /// The network it is, less its router, which may answer only later.
    place: Place,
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
            networks,
            advertise,
            setting: Mutex::new(setting),
            standing: watch::Sender::default(),
            pairing: Pairing::default(),
            moved: Notify::new(),
            throttle: Throttle::default(),
            home_name: HomeName::read_now(|| here.computer_name(), |line| here.unhidden(line)),
            here,
        }
    }

    /// The route as the person is shown it. It reads this machine's networks: off the runtime.
    pub(crate) fn now(&self) -> Result<RouteNow, String> {
        let setting = held(&self.setting).clone()?;
        let networks = self.networks.now().unwrap_or_default();
        let standing = self.standing.borrow().clone();
        Ok(RouteNow {
            on: setting.on,
            port: setting.port,
            network: setting.network.as_ref().map(Known::shown),
            networks: networks
                .iter()
                .filter_map(|one| match &setting.network {
                    // As it was chosen, so the window knows the two for one.
                    Some(chosen) if chosen.may_be(&one.known) => Some(chosen.shown()),
                    _ => one.offered.then(|| one.known.shown()),
                })
                .collect(),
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
                    .filter(|one| one.offered)
                    .map(|one| one.known)
                    .find(|known| known.is_named(id))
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
            self.pairing.cancelled();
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

    pub(crate) fn pairing(&self) -> &Pairing {
        &self.pairing
    }

    pub(crate) fn phones(&self) -> &Arc<Phones> {
        &self.phones
    }

    /// The names it is advertised under: its service's and its host's.
    pub(crate) fn names(&self) -> (Option<String>, Option<String>) {
        held(&self.setting)
            .as_ref()
            .map_or((None, None), |one| (one.service.clone(), one.host.clone()))
    }

    /// Whether `key` is this machine's own link key, or a runner's of it.
    pub(crate) fn is_anothers(&self, key: &PublicKey) -> bool {
        self.standing.borrow().key.as_ref() == Some(key) || self.here.is_a_runners(key)
    }

    /// `line` without what a reader would not see in it.
    pub(crate) fn unhidden(&self, line: &str) -> String {
        self.here.unhidden(line)
    }

    /// **This computer's name, as a paired phone is told it** (#10098): kept as a phone's own
    /// name is, one line without what a reader would not see in it, and none where nothing is
    /// left. Read as the route is built, and read again here where that read failed (#10130).
    pub(crate) fn home_name(&self) -> Option<String> {
        self.home_name.read(
            || self.here.computer_name(),
            |line| self.here.unhidden(line),
        )
    }

    /// **Makes a pairing code** (#9760), and the text of its QR code once the route listens for
    /// the phone that scans it; or says why it listens on nothing, with no code left live.
    pub(crate) async fn pairs_one(&self) -> Result<String, String> {
        let on = held(&self.setting).as_ref().is_ok_and(|one| one.on);
        if !on {
            return Err("turn on Let phones connect first".into());
        }
        let code = self.pairing.begins()?;
        self.look_again();
        let mut standing = self.standing.subscribe();
        let stands = tokio::time::timeout(
            LISTENS_WITHIN,
            standing.wait_for(|now| !now.listening.is_empty() || now.trouble.is_some()),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .map(|now| now.clone());
        let Some((at, key)) = stands.and_then(|now| Some((*now.listening.first()?, now.key?)))
        else {
            self.pairing.cancelled();
            self.look_again();
            return Err(
                "this computer is not listening for phones now, so no code was made. Settings \
                 says why under Let phones connect"
                    .into(),
            );
        };
        Ok(Scanned {
            code: *code.bytes(),
            home: self.phones.home().to_owned(),
            key: *key.as_bytes(),
            address: at.ip(),
            port: at.port(),
        }
        .text())
    }

    /// **What it should listen on now**: nothing while it is off, while no phone could come in by
    /// it, or away from the network the person chose.
    fn wanted(&self) -> Result<Option<Wanted>, RouteTrouble> {
        let Ok(setting) = held(&self.setting).clone() else {
            return Err(RouteTrouble::CannotListen);
        };
        if !setting.on || !(self.phones.any() || self.pairing.is_on()) {
            return Ok(None);
        }
        let networks = self
            .networks
            .now()
            .map_err(|_| RouteTrouble::CannotListen)?;
        let here = setting
            .network
            .as_ref()
            .and_then(|chosen| networks.into_iter().find(|one| chosen.may_be(&one.known)))
            .ok_or(RouteTrouble::AnotherNetwork)?;
        self.knows_its_router(&here.known);
        let at: Vec<SocketAddr> = self.addresses(&here, setting.port);
        if at.is_empty() {
            return Err(RouteTrouble::CannotListen);
        }
        Ok(Some(Wanted {
            place: here.known.place(),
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

    /// **Keeps the router of the chosen network** as it first answers, where it had not when the
    /// person chose: from then on another router there is another network.
    fn knows_its_router(&self, here: &Known) {
        if here.router.is_none() {
            return;
        }
        let mut setting = held(&self.setting);
        let Ok(new) = setting.as_ref() else { return };
        let mut new = new.clone();
        match &mut new.network {
            Some(chosen) if chosen.router.is_none() && chosen.may_be(here) => {
                chosen.router.clone_from(&here.router);
            }
            _ => return,
        }
        // One that cannot be written is tried again at the next look.
        if self.write(&new).is_ok() {
            *setting = Ok(new);
        }
    }

    /// **Lets paired phones in while the route is on**, read under the lock that turning it off
    /// writes under, so a look begun before that admits nobody after it. Whether it is on.
    fn lets_in(&self) -> bool {
        let setting = held(&self.setting);
        let on = setting.as_ref().is_ok_and(|one| one.on);
        if on {
            self.phones.lets_in();
        }
        on
    }

    /// Whether a connection from `peer` to `at` came by the network at `place`. Not where this
    /// machine's addresses cannot be read.
    fn comes_by(&self, place: &Place, at: IpAddr, peer: IpAddr) -> bool {
        self.networks
            .own()
            .is_ok_and(|own| networks::comes_by(place, at, peer, &own, networks::answers_from))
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
    key: PublicKey,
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
        let (looked, recording) = (Arc::clone(&route), hosting.clone());
        let wanted = tokio::task::spawn_blocking(move || {
            for (why, tried) in looked.pairing.unrecorded() {
                recording.recorded(&PhoneEvent::NotPaired { why, tried });
            }
            looked.wanted()
        })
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
        if listening.is_some() && !route.lets_in() {
            // Turned off since it was looked at: closed here, and not at the next look.
            listening = None;
        }
        let standing = Standing {
            listening: listening
                .as_ref()
                .map(|one| one.wanted.at.clone())
                .unwrap_or_default(),
            trouble,
            key: listening.as_ref().map(|one| one.key),
        };
        let changed = route.standing.send_if_modified(|held| {
            let changed = *held != standing;
            *held = standing;
            changed
        });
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
    let key = ours.key.public();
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
                wanted.place.clone(),
                closes.clone(),
            ))
        })
        .collect();
    let advert = match (&wanted.service, &wanted.host, wanted.at.first()) {
        (Some(service), Some(host), Some(SocketAddr::V4(at))) => Some(Advert {
            interface: wanted.place.interface.clone(),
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
        key,
    })
}

async fn accept(
    listener: TcpListener,
    hosting: Hosting,
    route: Arc<Route>,
    ours: Arc<Identity>,
    place: Place,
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
        let (place, mut closes) = (place.clone(), closes.clone());
        tokio::spawn(async move {
            let proving = prove(&route, &ours, stream, place, peer);
            let proved = tokio::select! {
                // The listener closed first, so this one has no way in either.
                _ = closes.changed() => return,
                proved = tokio::time::timeout(PROVES_WITHIN, proving) => proved,
            };
            let proved = match proved {
                Ok(Ok(proved)) => proved,
                Ok(Err(NotProved::ByAnotherNetwork)) => return,
                Ok(Err(NotProved::Refused)) | Err(_) => {
                    route.throttle.failed(peer);
                    return;
                }
            };
            let pairs = matches!(proved, Arrived::ToPair { .. });
            tokio::select! {
                // A phone's own link is ended by its phones; a pairing ends with the listener.
                _ = closes.changed(), if pairs => {}
                () = let_in(&hosting, &route, peer, proved, permit) => {}
            }
        });
    }
}

/// Why a connection proved nothing.
enum NotProved {
    /// It came by another network than the chosen one, or from this machine, and was dropped
    /// unread.
    ByAnotherNetwork,
    /// It did not complete a handshake, or the key it proved is in no phone record.
    Refused,
}

/// A connection that completed a handshake.
enum Arrived {
    /// With a paired phone's link key; and what that phone's device key should have signed.
    Phone { link: Link, signature: Vec<u8> },
    /// With the live pairing code, which it spent.
    ToPair { link: Link, spent: Spent },
}

type Link =
    link::Handshaken<purlis_session_protocol::version::Negotiated<websocket::Stream<TcpStream>>>;

/// Takes one connection as far as a key in a phone record and that phone's signature, or as far
/// as the live pairing code.
async fn prove(
    route: &Arc<Route>,
    ours: &Identity,
    stream: TcpStream,
    place: Place,
    peer: IpAddr,
) -> Result<Arrived, NotProved> {
    let looked = Arc::clone(route);
    let by_it = match stream.local_addr() {
        Ok(at) => tokio::task::spawn_blocking(move || looked.comes_by(&place, at.ip(), peer))
            .await
            .unwrap_or(false),
        Err(_) => false,
    };
    if !by_it {
        return Err(NotProved::ByAnotherNetwork);
    }
    let _ = stream.set_nodelay(true);
    let refused = |_| NotProved::Refused;
    let mut code: Option<PairingCode> = None;
    let (_, inside) = websocket::upgraded(stream, |purpose| {
        if purpose == Purpose::Pairing {
            code = Some(route.pairing.may_dial()?);
        }
        Ok(())
    })
    .await
    .map_err(|_| NotProved::Refused)?;
    if let Some(code) = code {
        let link = link::answer(inside, ours, Some(&code))
            .await
            .map_err(|why| {
                // One that went away, or that ran out of time, may well have known the code.
                if matches!(why, LinkRefused::HandshakeFailed(_)) {
                    route.pairing.failed();
                }
                NotProved::Refused
            })?;
        // Spent by completing, before anything it says is read.
        let Some(spent) = route.pairing.spends(&code) else {
            link.refuse(CODE_USED).await;
            return Err(NotProved::Refused);
        };
        return Ok(Arrived::ToPair { link, spent });
    }
    let mut link = link::answer(inside, ours, None).await.map_err(refused)?;
    // Before a frame of it is read. Its phone is admitted under the lock removal takes, below.
    if !route.phones.knows(&link.key()) {
        link.refuse(NO_LONGER_PAIRED).await;
        return Err(NotProved::Refused);
    }
    let signature = link.heard().await.map_err(refused)?;
    Ok(Arrived::Phone { link, signature })
}

/// **Lets a phone in where its device key signed its handshake**, and serves it until either side
/// ends it; or pairs one that holds the code.
async fn let_in(hosting: &Hosting, route: &Route, peer: IpAddr, arrived: Arrived, permit: Permit) {
    let (link, signature) = match arrived {
        Arrived::Phone { link, signature } => (link, signature),
        Arrived::ToPair { link, spent } => {
            route.throttle.proved(peer);
            drop(permit);
            return arriving::serve(hosting, route, link, spent).await;
        }
    };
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
    route.throttle.linked(peer);
    // It is a phone's now, and counts no more among those that have proved nothing.
    drop(permit);
    let Ok((io, heard)) = link.admit(Liveness::default()).await else {
        return;
    };
    let pace = super::serving::Pace::default();
    let _ = super::serving::serve(hosting.clone(), linked, io, heard, pace).await;
}

impl Hosting {
    /// **Gives the phones kept here their route** (#9759), off until the person turns it on. Set
    /// once, as the binary builds the person's own host, after [`Hosting::keeping_phones_in`]:
    /// a runner's host is given none.
    pub fn routing_phones(self, here: impl OnThisMachine + 'static) -> Hosting {
        self.routing_phones_with(
            Arc::new(here),
            Arc::new(ThisMachine::default()),
            Arc::new(TheSystem),
        )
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
