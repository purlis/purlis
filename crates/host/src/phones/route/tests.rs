// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The route as a phone meets it (#9759, ADR 0136): what listens and when, and what a connection
//! proves before it is let in. The listener is a real one, on this machine's loopback, which only
//! the test's own [`Here`] allows.

use std::net::Ipv4Addr;

use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature, SigningKey};
use purlis_client_protocol::pairing::{BringsKey, HomeSays, Introduction, Replaces};
use purlis_client_protocol::{Unlock, signed};
use purlis_session_protocol::hostlink::{LinkKey, LinkRefused, Pinned};
use purlis_session_protocol::phones::{PhoneApproves, PhoneUnlock};
use purlis_session_protocol::version::{self, Speaks, Version};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::networks::{Kind, Own, Router};
use super::*;
use crate::asks::answers::hex;
use crate::phones::tests::Log;
use crate::phones::{Gave, HeldKey, PhoneRecord};
use crate::standin::StandIns;

const HOME: &str = "01J9HME0000000000000000000";
const PHONE: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A2A";
const PATIENCE: Duration = Duration::from_secs(10);

/// A machine whose one network is its loopback, where a test may listen.
struct Here {
    key: LinkKey,
    /// The network's router, where it has answered.
    router: Mutex<Option<String>>,
    /// This machine's other addresses. The test dials from [`Ipv4Addr::LOCALHOST`], which is
    /// another machine's on the chosen network unless it is here.
    others: Mutex<Vec<Own>>,
    taken: Mutex<Vec<u16>>,
    /// A port a chat may reach already.
    given: Mutex<Option<u16>>,
    adverts: Arc<Mutex<Vec<Advert>>>,
    /// A key a runner of this machine is pinned by.
    runner: Mutex<Option<PublicKey>>,
}

impl OnThisMachine for Arc<Here> {
    fn identity(&self) -> Result<Identity, String> {
        Ok(Identity {
            device: HOME.into(),
            key: self.key.clone(),
        })
    }

    fn takes(&self, port: u16) -> bool {
        if *held(&self.given) == Some(port) {
            return false;
        }
        held(&self.taken).push(port);
        true
    }

    fn lets_go(&self, port: u16) {
        held(&self.taken).retain(|one| *one != port);
    }

    fn is_a_runners(&self, key: &PublicKey) -> bool {
        held(&self.runner).as_ref() == Some(key)
    }

    fn unhidden(&self, line: &str) -> String {
        line.replace('\u{202e}', "")
    }

    fn computer_name(&self) -> Option<String> {
        Some(COMPUTER_NAME.to_owned())
    }
}

/// The name the person gave the computer a test's host is on, with a character a reader would
/// not see in it.
pub(crate) const COMPUTER_NAME: &str = "Studio\u{202e} Mac";

/// `address` on `interface`, with its mask and no router.
fn an_address(interface: &str, address: [u8; 4], mask: [u8; 4]) -> Own {
    Own {
        interface: interface.into(),
        kind: Kind::Local,
        address: IpAddr::V4(address.into()),
        mask: Some(mask.into()),
        router: Router::None,
    }
}

impl Networks for Arc<Here> {
    fn now(&self) -> Result<Vec<Network>, String> {
        Ok(vec![Network {
            known: Known {
                interface: "lo0".into(),
                range: "127.0.0.0/8".into(),
                router: held(&self.router).clone(),
                private: false,
            },
            addresses: vec![Ipv4Addr::LOCALHOST],
            offered: true,
        }])
    }

    fn own(&self) -> Result<Vec<Own>, String> {
        let mut own = vec![an_address("lo0", [127, 0, 0, 9], [255, 0, 0, 0])];
        own.extend(held(&self.others).iter().cloned());
        Ok(own)
    }

    fn may_listen_on(&self, _address: Ipv4Addr) -> bool {
        true
    }
}

struct Told(Arc<Mutex<Vec<Advert>>>, Advert);

impl Advertised for Told {}

impl Drop for Told {
    fn drop(&mut self) {
        held(&self.0).retain(|one| *one != self.1);
    }
}

impl Advertise for Arc<Here> {
    fn begin(&self, advert: &Advert) -> Option<Box<dyn Advertised>> {
        held(&self.adverts).push(advert.clone());
        Some(Box::new(Told(Arc::clone(&self.adverts), advert.clone())))
    }
}

/// A phone's three keys.
struct Keys {
    link: LinkKey,
    device: SigningKey,
    signing: SigningKey,
}

impl Keys {
    fn new(seed: u8) -> Self {
        let key = |add| SigningKey::from_slice(&[seed + add; 32]).unwrap();
        Self {
            link: LinkKey::generate().unwrap(),
            device: key(1),
            signing: key(2),
        }
    }

    fn record(&self, device: &str) -> PhoneRecord {
        let public = |key: &SigningKey| hex(key.verifying_key().to_sec1_point(true).as_bytes());
        PhoneRecord {
            device: device.into(),
            name: "Sam's iPhone".into(),
            link_key: hex(self.link.public().as_bytes()),
            device_key: public(&self.device),
            approves: HeldKey::OldKey {
                key: public(&self.signing),
                until: u64::MAX,
            },
            waiting: None,
            gave: Gave::default(),
            paired_at: 5,
            last_seen: None,
        }
    }

    fn proof(&self, hash: &[u8]) -> Vec<u8> {
        let signature: Signature = self.device.sign(&signed::link_bytes(hash));
        signature.to_der().as_bytes().to_vec()
    }
}

/// A host with a route, kept as a serving host keeps it.
struct Home {
    hosting: Hosting,
    here: Arc<Here>,
    folder: tempfile::TempDir,
    log: Log,
    port: u16,
    keeping: tokio::task::JoinHandle<()>,
}

impl Drop for Home {
    fn drop(&mut self) {
        self.keeping.abort();
    }
}

fn a_folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn a_free_port() -> u16 {
    std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn hosting_at(folder: &Path, here: &Arc<Here>, log: &Log) -> Hosting {
    Hosting::running_with_its_switch_in(folder, crate::ComposesNothing, StandIns::default())
        .recording_with(log.clone())
        .keeping_phones_in(folder, HOME)
        .routing_phones_with(
            Arc::new(Arc::clone(here)),
            Arc::new(Arc::clone(here)),
            Arc::new(Arc::clone(here)),
        )
}

impl Home {
    fn new() -> Self {
        let here = Arc::new(Here {
            key: LinkKey::generate().unwrap(),
            router: Mutex::new(Some("04:d9:f5:00:1a:2b".into())),
            others: Mutex::default(),
            taken: Mutex::default(),
            given: Mutex::default(),
            adverts: Arc::default(),
            runner: Mutex::default(),
        });
        Self::at(a_folder(), here, a_free_port())
    }

    fn at(folder: tempfile::TempDir, here: Arc<Here>, port: u16) -> Self {
        let log = Log::default();
        let hosting = hosting_at(folder.path(), &here, &log);
        let route = Arc::clone(hosting.route().unwrap());
        let keeping = tokio::spawn(keep(hosting.clone(), route));
        Self {
            hosting,
            here,
            folder,
            log,
            port,
            keeping,
        }
    }

    fn route(&self) -> &Arc<Route> {
        self.hosting.route().unwrap()
    }

    fn pair(&self, keys: &Keys, device: &str) {
        self.hosting
            .phones()
            .unwrap()
            .add(keys.record(device))
            .unwrap();
        self.route().look_again();
    }

    fn turn_on(&self) {
        let id = self.here.now().unwrap()[0].known.id();
        self.route().set(true, Some(&id), Some(self.port)).unwrap();
    }

    fn turn_off(&self) {
        self.route().set(false, None, None).unwrap();
    }

    /// Waits until the route says `what` of itself.
    async fn until(&self, what: impl Fn(&RouteNow) -> bool) -> RouteNow {
        tokio::time::timeout(PATIENCE, async {
            loop {
                let now = self.route().now().unwrap();
                if what(&now) {
                    return now;
                }
                self.route().look_again();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the route never came to it")
    }

    async fn listening(&self) {
        self.until(|now| !now.listening.is_empty()).await;
    }

    fn pinned(&self) -> Pinned {
        Pinned {
            device: HOME.into(),
            key: self.here.key.public(),
        }
    }

    async fn connected(&self) -> std::io::Result<TcpStream> {
        TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).await
    }

    /// A phone's dial, as far as its handshake, with `link` as its link key.
    async fn dialled(
        &self,
        link: &LinkKey,
        home: &Pinned,
    ) -> Result<link::Handshaken<version::Negotiated<websocket::Stream<TcpStream>>>, LinkRefused>
    {
        let stream = self.connected().await?;
        let inside = websocket::asked(stream, "home", Purpose::Phone).await?;
        link::dial(inside, link, home, None).await
    }

    /// A phone let in, or why it was not.
    async fn linked(&self, keys: &Keys) -> Result<tokio::io::DuplexStream, LinkRefused> {
        let mut link = self.dialled(&keys.link, &self.pinned()).await?;
        let proof = keys.proof(link.hash());
        link.say(&proof).await?;
        link.admitted(Liveness::default()).await
    }
}

/// Whether the client protocol is answered on `io`.
async fn speaks_the_client_protocol(io: tokio::io::DuplexStream) -> bool {
    let speaks = Speaks::new([Version {
        major: purlis_client_protocol::VERSION.0,
        minor: purlis_client_protocol::VERSION.1,
    }]);
    version::offer_to(io, &speaks, purlis_client_protocol::MAGIC)
        .await
        .is_ok()
}

async fn ends(mut io: tokio::io::DuplexStream) {
    let mut rest = Vec::new();
    tokio::time::timeout(PATIENCE, io.read_to_end(&mut rest))
        .await
        .expect("the link did not end")
        .unwrap();
}

#[tokio::test]
async fn a_home_with_the_route_off_listens_on_no_network_address() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert!(home.connected().await.is_err());
    let now = home.route().now().unwrap();
    assert!(!now.on);
    assert!(now.listening.is_empty());
    assert!(held(&home.here.adverts).is_empty());
}

#[tokio::test]
async fn a_route_turned_on_with_no_phone_and_no_code_listens_on_nothing() {
    let home = Home::new();
    home.turn_on();
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert!(home.connected().await.is_err());
    let now = home.route().now().unwrap();
    assert!(now.on);
    assert!(now.listening.is_empty());
}

#[tokio::test]
async fn a_paired_phone_is_let_in_and_speaks_the_client_protocol() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;

    let io = home.linked(&keys).await.unwrap();

    assert!(speaks_the_client_protocol(io).await);
}

#[tokio::test]
async fn a_phone_link_that_opens_with_the_session_protocols_magic_is_ended() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;

    let mut io = home.linked(&keys).await.unwrap();
    io.write_all(version::MAGIC).await.unwrap();
    io.write_all(&[0, 2, b'{', b'}']).await.unwrap();

    ends(io).await;
}

#[tokio::test]
async fn an_unpaired_phone_key_is_refused_before_any_frame() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    let another = Keys::new(20);
    // It says nothing after its handshake, and is refused all the same.
    let link = home.dialled(&another.link, &home.pinned()).await.unwrap();
    let refused = tokio::time::timeout(PATIENCE, link.admitted(Liveness::default()))
        .await
        .unwrap();

    assert!(
        matches!(&refused, Err(LinkRefused::ByThePeer(why)) if why == NO_LONGER_PAIRED),
        "{:?}",
        refused.err()
    );
}

#[tokio::test]
async fn a_link_key_without_its_device_keys_signature_is_refused() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;

    for wrong in [Vec::new(), Keys::new(20).proof(b"another hash")] {
        let mut link = home.dialled(&keys.link, &home.pinned()).await.unwrap();
        link.say(&wrong).await.unwrap();
        assert!(link.admitted(Liveness::default()).await.is_err());
    }
    // The right key's signature, over another handshake.
    let mut link = home.dialled(&keys.link, &home.pinned()).await.unwrap();
    link.say(&keys.proof(&[9; 32])).await.unwrap();
    assert!(link.admitted(Liveness::default()).await.is_err());
}

/// The phone's handshake is complete and the home waits for its proof as it is removed.
#[tokio::test]
async fn a_handshake_begun_before_removal_is_refused_after_it() {
    let home = Home::new();
    let (keys, another) = (Keys::new(10), Keys::new(20));
    home.pair(&keys, PHONE);
    // The route listens on for this one.
    home.pair(&another, "01JB2Z3V5K7M9P1R3T5W7Y9A2B");
    home.turn_on();
    home.listening().await;
    let mut link = home.dialled(&keys.link, &home.pinned()).await.unwrap();
    let proof = keys.proof(link.hash());

    assert!(home.hosting.phones().unwrap().remove(PHONE).unwrap());
    link.say(&proof).await.unwrap();

    let refused = tokio::time::timeout(PATIENCE, link.admitted(Liveness::default()))
        .await
        .unwrap();
    assert!(
        matches!(&refused, Err(LinkRefused::ByThePeer(why)) if why == NO_LONGER_PAIRED),
        "{:?}",
        refused.err()
    );
    assert!(home.linked(&another).await.is_ok());
}

#[tokio::test]
async fn a_runners_pinned_key_is_refused_on_the_route() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    let runner = Keys::new(20);
    *held(&home.here.runner) = Some(runner.link.public());
    home.turn_on();
    home.listening().await;

    let refused = home.linked(&runner).await;

    assert!(refused.is_err());
}

/// Each address of the chosen network, and no other: not every address, nor another network's.
#[tokio::test]
async fn the_route_listens_only_on_the_chosen_networks_addresses() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    let now = home.route().now().unwrap();
    assert_eq!(now.listening, [format!("127.0.0.1:{}", home.port)]);
    // Another program may listen on the port at another address, which a route that listened on
    // every address would hold.
    assert!(std::net::TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, home.port)).is_ok());
}

/// A phone's link is answered by the client protocol alone: none of its frames is a command of
/// the session protocol, whatever it says in them.
#[tokio::test]
async fn a_phone_link_never_reaches_the_session_protocol() {
    use futures::{SinkExt as _, StreamExt as _};
    use tokio_util::codec::{Framed, LengthDelimitedCodec};
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;

    for command in [
        serde_json::json!({"id": 1, "command": "list"}),
        serde_json::json!({"id": 1, "command": {"remove_phone": {"device": PHONE}}}),
        serde_json::json!({"call": {"id": 1, "command": "stop_all"}}),
    ] {
        let io = home.linked(&keys).await.unwrap();
        let speaks = Speaks::new([Version {
            major: purlis_client_protocol::VERSION.0,
            minor: purlis_client_protocol::VERSION.1,
        }]);
        let (_, io) = version::offer_to(io, &speaks, purlis_client_protocol::MAGIC)
            .await
            .unwrap();
        let mut io = Framed::new(io, LengthDelimitedCodec::new());
        io.send(bytes::Bytes::from(serde_json::to_vec(&command).unwrap()))
            .await
            .unwrap();
        let answered = tokio::time::timeout(PATIENCE, io.next())
            .await
            .expect("the link was not ended");
        assert!(answered.is_none_or(|frame| frame.is_err()), "{command}");
    }
    assert!(home.hosting.phones().unwrap().any());
}

#[tokio::test]
async fn an_oversized_upgrade_or_hello_is_refused() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    let mut upgrade = home.connected().await.unwrap();
    let long = format!(
        "GET {} HTTP/1.1\r\nX-Long: {}",
        websocket::PATH,
        "x".repeat(websocket::MOST_UPGRADE_BYTES)
    );
    upgrade
        .write_all(&long.as_bytes()[..websocket::MOST_UPGRADE_BYTES])
        .await
        .unwrap();
    let mut said = vec![0u8; 64];
    let read = tokio::time::timeout(PATIENCE, upgrade.read(&mut said))
        .await
        .unwrap()
        .unwrap();
    assert!(said[..read].starts_with(b"HTTP/1.1 400 "));

    // A hello that says it is longer than any is, with none of it sent.
    let stream = home.connected().await.unwrap();
    let mut inside = websocket::asked(stream, "home", Purpose::Phone)
        .await
        .unwrap();
    inside.write_all(link::MAGIC).await.unwrap();
    inside.write_all(&[0xff, 0xff]).await.unwrap();
    inside.flush().await.unwrap();
    let mut rest = Vec::new();
    let begun = std::time::Instant::now();
    let _ = tokio::time::timeout(PATIENCE, inside.read_to_end(&mut rest))
        .await
        .unwrap();
    // At once, and not as one too slow.
    assert!(begun.elapsed() < PROVES_WITHIN);
}

#[tokio::test]
async fn a_changed_home_link_key_refuses_every_phone() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;

    let old = Pinned {
        device: HOME.into(),
        key: LinkKey::generate().unwrap().public(),
    };

    assert!(home.dialled(&keys.link, &old).await.is_err());
}

#[tokio::test]
async fn a_route_connection_from_an_address_of_this_machine_is_refused() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    held(&home.here.others).push(an_address("en0", [127, 0, 0, 1], [255, 255, 255, 255]));

    let mut stream = home.connected().await.unwrap();
    let mut said = Vec::new();
    // Closed unread, with nothing said.
    let _ = tokio::time::timeout(PATIENCE, stream.read_to_end(&mut said))
        .await
        .unwrap();
    assert!(said.is_empty());
    assert!(home.linked(&keys).await.is_err());
}

#[tokio::test]
async fn a_route_connection_from_a_network_of_this_machines_own_is_refused() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    assert!(home.linked(&keys).await.is_ok());
    // The peer's address is in a network of this machine's containers.
    held(&home.here.others).push(an_address("bridge100", [127, 0, 0, 2], [255, 255, 255, 0]));

    assert!(home.linked(&keys).await.is_err());
}

#[tokio::test]
async fn a_router_that_answers_no_more_ends_no_link_and_closes_no_listener() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    let io = home.linked(&keys).await.unwrap();

    *held(&home.here.router) = None;
    for _ in 0..3 {
        home.route().look_again();
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    let now = home.route().now().unwrap();
    assert!(!now.listening.is_empty());
    assert_eq!(now.trouble, None);
    // The window still knows it for the one chosen.
    assert_eq!(now.network.unwrap().id, now.networks[0].id);
    assert!(speaks_the_client_protocol(io).await);
}

#[tokio::test]
async fn a_network_chosen_before_its_router_answered_is_known_by_it_once_it_does() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    *held(&home.here.router) = None;
    home.turn_on();
    home.listening().await;

    *held(&home.here.router) = Some("04:d9:f5:00:1a:2b".into());
    home.until(|now| {
        now.network
            .as_ref()
            .is_some_and(|one| one.id.ends_with("04:d9:f5:00:1a:2b"))
    })
    .await;
    assert!(!home.route().now().unwrap().listening.is_empty());

    *held(&home.here.router) = Some("04:d9:f5:00:1a:2c".into());
    let now = home.until(|now| now.listening.is_empty()).await;
    assert_eq!(now.trouble, Some(RouteTrouble::AnotherNetwork));
}

/// What the route was found to want just before it was turned off lets nobody in after it.
#[tokio::test]
async fn a_look_begun_before_the_route_was_turned_off_lets_nobody_in_after_it() {
    let home = Home::new();
    // Nothing looks but this test.
    home.keeping.abort();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    let phones = home.hosting.phones().unwrap();
    let hash = [9u8; 32];
    let (link_key, signature) = (keys.link.public(), keys.proof(&hash));
    let admitted = || {
        phones.admit(
            &Proved {
                link_key: link_key.as_bytes(),
                hash: &hash,
                signature: &signature,
            },
            7,
        )
    };
    assert!(home.route().wanted().unwrap().is_some());

    home.turn_off();
    assert!(!home.route().lets_in());

    assert!(admitted().is_none());
    home.turn_on();
    assert!(home.route().lets_in());
    assert!(admitted().is_some());
}

#[tokio::test]
async fn a_pairing_connection_while_no_code_is_live_is_refused_at_its_upgrade() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    let stream = home.connected().await.unwrap();
    let refused = websocket::asked(stream, "home", Purpose::Pairing).await;

    assert_eq!(refused.err().unwrap().to_string(), "403");
}

#[tokio::test]
async fn turning_the_route_off_ends_every_phone_link_and_removes_no_phone() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    let io = home.linked(&keys).await.unwrap();

    home.turn_off();

    ends(io).await;
    home.until(|now| now.listening.is_empty()).await;
    assert!(home.connected().await.is_err());
    assert_eq!(
        home.hosting.phones().unwrap().now().unwrap().phones.len(),
        1
    );
    // And back on, its phone comes back.
    home.turn_on();
    home.listening().await;
    assert!(home.linked(&keys).await.is_ok());
}

#[tokio::test]
async fn removing_the_last_phone_closes_the_listener() {
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    let io = home.linked(&keys).await.unwrap();

    assert!(home.hosting.phones().unwrap().remove(PHONE).unwrap());
    home.hosting.phones_changed();

    ends(io).await;
    home.until(|now| now.listening.is_empty()).await;
    assert!(home.connected().await.is_err());
}

#[tokio::test]
async fn a_home_restarted_with_the_route_on_listens_again_and_admits_its_phones() {
    let mut home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    home.keeping.abort();
    let _ = (&mut home.keeping).await;

    let folder = std::mem::replace(&mut home.folder, a_folder());
    let again = Home::at(folder, Arc::clone(&home.here), home.port);
    again.listening().await;

    assert!(again.linked(&keys).await.is_ok());
}

#[tokio::test]
async fn moving_to_another_network_stops_the_listener_until_the_person_says() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    *held(&home.here.router) = Some("04:d9:f5:00:1a:2c".into());

    let now = home.until(|now| now.listening.is_empty()).await;
    assert_eq!(now.trouble, Some(RouteTrouble::AnotherNetwork));
    assert!(home.connected().await.is_err());
    home.turn_on();
    home.listening().await;
}

#[tokio::test]
async fn the_home_advertises_only_while_it_listens_and_never_its_own_name() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    assert!(held(&home.here.adverts).is_empty());
    home.turn_on();
    home.listening().await;

    let advert = held(&home.here.adverts)[0].clone();
    for name in [&advert.service, &advert.host] {
        let random = name.strip_prefix("purlis-").unwrap();
        assert_eq!(random.len(), 10, "{name}");
        assert!(random.bytes().all(|one| one.is_ascii_alphanumeric()));
    }
    assert_ne!(advert.service, advert.host);
    assert_eq!(advert.interface, "lo0");

    home.turn_off();
    home.until(|now| now.listening.is_empty()).await;
    assert!(held(&home.here.adverts).is_empty());
}

#[tokio::test]
async fn a_port_another_program_has_or_a_chat_may_reach_is_said_and_not_listened_on() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    let taken = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, home.port)).unwrap();
    home.turn_on();
    let now = home.until(|now| now.trouble.is_some()).await;
    assert_eq!(now.trouble, Some(RouteTrouble::PortTaken));
    assert!(held(&home.here.taken).is_empty());

    drop(taken);
    *held(&home.here.given) = Some(home.port);
    let now = home
        .until(|now| now.trouble != Some(RouteTrouble::PortTaken))
        .await;
    assert_eq!(now.trouble, Some(RouteTrouble::PortAChatMayReach));
    assert!(now.listening.is_empty());
}

#[tokio::test]
async fn a_route_is_not_turned_on_without_a_network_this_computer_is_on() {
    let home = Home::new();
    for network in [None, Some("en0 192.168.1.0/24 04:d9:f5:00:1a:2b")] {
        assert!(
            home.route().set(true, network, None).is_err(),
            "{network:?}"
        );
    }
    assert!(!home.route().now().unwrap().on);
    assert!(home.route().set(false, None, Some(80)).is_err());
}

#[tokio::test]
async fn a_setting_that_cannot_be_read_listens_on_nothing_and_is_not_written_over() {
    let folder = a_folder();
    let path = folder.path().join(ROUTE);
    std::fs::write(&path, "not a setting").unwrap();
    let before = Home::new();
    let home = Home::at(folder, Arc::clone(&before.here), before.port);

    assert!(home.route().now().is_err());
    assert!(home.route().set(false, None, None).is_err());
    assert!(port_kept_in(home.folder.path()).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "not a setting");
}

#[tokio::test]
async fn a_handshake_past_its_time_limit_is_ended() {
    let home = Home::new();
    home.pair(&Keys::new(10), PHONE);
    home.turn_on();
    home.listening().await;

    let mut stream = home.connected().await.unwrap();
    let mut said = Vec::new();
    // It says nothing, and is closed.
    tokio::time::timeout(PROVES_WITHIN * 3, stream.read_to_end(&mut said))
        .await
        .unwrap()
        .unwrap();
    assert!(said.is_empty());
}

/// A runner's host is built with no phones and no route (ADR 0134 §1), so there is nothing a link
/// to it could turn on.
#[tokio::test]
async fn a_runner_refuses_to_turn_the_route_on() {
    let folder = a_folder();
    let runner = Hosting::running_with_its_switch_in(
        folder.path(),
        crate::ComposesNothing,
        StandIns::default(),
    );

    let refused = runner.set_route(true, None, None).await.unwrap_err();

    assert_eq!(refused.code, purlis_session_protocol::session::NOT_ALLOWED);
    assert!(!folder.path().join(ROUTE).exists());
}

/// What a phone says of itself over a handshake whose hash is `hash`.
fn introduction(keys: &Keys, hash: &[u8]) -> Introduction {
    let signed = |key: &SigningKey, bytes: Vec<u8>| {
        let signature: Signature = key.sign(&bytes);
        hex(signature.to_der().as_bytes())
    };
    Introduction {
        device_key: keys.record(PHONE).device_key,
        device_signature: signed(&keys.device, signed::pairing_device_bytes(hash)),
        signing_key: hex(keys.signing.verifying_key().to_sec1_point(true).as_bytes()),
        signing_signature: signed(&keys.signing, signed::pairing_signing_bytes(hash)),
        name: "Sam's\u{202e} iPhone\n".into(),
        app: "1.0".into(),
        approves: Some(BringsKey::ApprovalKey {
            unlock: Unlock::Face,
        }),
        replaces: None,
    }
}

impl Home {
    /// A code the person had made, as the phone's camera reads it.
    async fn code(&self) -> Scanned {
        Scanned::read(&self.route().pairs_one().await.unwrap()).unwrap()
    }

    /// A phone's pairing handshake with `code`, to the home `home` names.
    async fn pairs(
        &self,
        keys: &Keys,
        home: &Pinned,
        code: [u8; 16],
    ) -> Result<link::Handshaken<version::Negotiated<websocket::Stream<TcpStream>>>, LinkRefused>
    {
        let stream = self.connected().await?;
        let inside = websocket::asked(stream, "home", Purpose::Pairing).await?;
        link::dial(
            inside,
            &keys.link,
            home,
            Some(&PairingCode::from_bytes(code)),
        )
        .await
    }
}

async fn says<S>(link: &mut link::Handshaken<S>) -> HomeSays
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let words = tokio::time::timeout(PATIENCE, link.heard())
        .await
        .expect("the home said nothing")
        .unwrap();
    serde_json::from_slice(&words).unwrap()
}

#[tokio::test]
async fn a_phone_scans_the_code_is_confirmed_by_its_number_and_links() {
    let home = Home::new();
    home.turn_on();
    let keys = Keys::new(10);
    let scanned = home.code().await;
    assert_eq!(scanned.key, *home.here.key.public().as_bytes());
    assert_eq!(scanned.port, home.port);

    let mut link = home
        .pairs(&keys, &home.pinned(), scanned.code)
        .await
        .unwrap();
    let said = introduction(&keys, link.hash());
    link.say(&serde_json::to_vec(&said).unwrap()).await.unwrap();
    assert_eq!(says(&mut link).await, HomeSays::Waiting {});
    let waits = home.route().pairing().now().unwrap();
    assert_eq!(waits.waiting.as_deref(), Some("Sam's iPhone"));
    // Nothing is paired by the scan alone.
    assert!(!home.hosting.phones().unwrap().any());

    let number = link::number(link.hash());
    home.hosting.confirm_phone(number).await.unwrap();

    let HomeSays::Paired { device, .. } = says(&mut link).await else {
        panic!("the phone was not told it is paired");
    };
    assert_ne!(device, PHONE, "the home mints the device id");
    drop(link);
    home.listening().await;
    let io = home.linked(&keys).await.unwrap();
    assert!(speaks_the_client_protocol(io).await);
}

#[tokio::test]
async fn a_used_code_is_refused_at_its_upgrade() {
    let home = Home::new();
    home.turn_on();
    let scanned = home.code().await;
    let _first = home
        .pairs(&Keys::new(10), &home.pinned(), scanned.code)
        .await
        .unwrap();
    // The home has spent it by the time it says so.
    tokio::time::timeout(PATIENCE, async {
        while !home.route().pairing().now().unwrap().used {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let second = home
        .pairs(&Keys::new(20), &home.pinned(), scanned.code)
        .await;

    assert!(second.is_err());
}

#[tokio::test]
async fn a_pairing_with_the_wrong_number_is_in_the_event_log_without_it() {
    let home = Home::new();
    home.turn_on();
    let keys = Keys::new(10);
    let scanned = home.code().await;
    let mut link = home
        .pairs(&keys, &home.pinned(), scanned.code)
        .await
        .unwrap();
    let said = introduction(&keys, link.hash());
    link.say(&serde_json::to_vec(&said).unwrap()).await.unwrap();
    assert_eq!(says(&mut link).await, HomeSays::Waiting {});

    assert!(
        home.hosting
            .confirm_phone("no number".into())
            .await
            .is_err()
    );

    tokio::time::timeout(PATIENCE, async {
        while home.log.said().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(home.log.said(), ["not paired wrong_number of 0"]);
}

/// Only a handshake that does not know the code is one: not a phone that goes away, or is slow.
#[tokio::test]
async fn a_dialer_that_goes_away_or_is_slow_is_not_counted_as_one_without_the_code() {
    let home = Home::new();
    home.turn_on();
    home.code().await;

    let gone = home.connected().await.unwrap();
    let gone = websocket::asked(gone, "home", Purpose::Pairing)
        .await
        .unwrap();
    drop(gone);
    let slow = home.connected().await.unwrap();
    let _slow = websocket::asked(slow, "home", Purpose::Pairing)
        .await
        .unwrap();
    tokio::time::sleep(PROVES_WITHIN + Duration::from_millis(500)).await;

    assert_eq!(home.route().pairing().now().unwrap().tried, 0);
}

#[tokio::test]
async fn a_dialer_without_the_code_cannot_spend_it() {
    let home = Home::new();
    home.turn_on();
    let scanned = home.code().await;

    let wrong = home.pairs(&Keys::new(20), &home.pinned(), [7; 16]).await;
    assert!(wrong.is_err());
    tokio::time::timeout(PATIENCE, async {
        while home.route().pairing().now().unwrap().tried == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    assert!(
        home.pairs(&Keys::new(10), &home.pinned(), scanned.code)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_pairing_to_a_home_whose_key_is_not_in_the_code_fails_at_its_first_message() {
    let home = Home::new();
    home.turn_on();
    let scanned = home.code().await;
    let another = Pinned {
        device: HOME.into(),
        key: LinkKey::generate().unwrap().public(),
    };

    let dialled = home.pairs(&Keys::new(10), &another, scanned.code).await;

    assert!(dialled.is_err());
    assert!(!home.route().pairing().now().unwrap().used);
}

#[tokio::test]
async fn a_key_already_paired_or_a_runners_or_the_homes_own_is_refused() {
    let home = Home::new();
    let paired = Keys::new(10);
    home.pair(&paired, PHONE);
    home.turn_on();
    let runners = Keys::new(20);
    *held(&home.here.runner) = Some(runners.link.public());
    let mut own = Keys::new(30);
    own.link = home.here.key.clone();

    for keys in [&paired, &runners, &own] {
        let scanned = home.code().await;
        let mut link = home
            .pairs(keys, &home.pinned(), scanned.code)
            .await
            .unwrap();
        let said = introduction(keys, link.hash());
        link.say(&serde_json::to_vec(&said).unwrap()).await.unwrap();

        assert!(matches!(says(&mut link).await, HomeSays::NotPaired { .. }));
    }
    assert_eq!(
        home.hosting.phones().unwrap().now().unwrap().phones.len(),
        1
    );
}

impl Home {
    /// A phone that holds `keys` pairs, saying what `changed` makes of its introduction. Its link,
    /// once the home answered, and that answer.
    async fn introduced(
        &self,
        keys: &Keys,
        changed: impl FnOnce(&mut Introduction, &[u8]),
    ) -> (HomeSays, String) {
        let scanned = self.code().await;
        let mut link = self
            .pairs(keys, &self.pinned(), scanned.code)
            .await
            .unwrap();
        let mut said = introduction(keys, link.hash());
        changed(&mut said, link.hash());
        link.say(&serde_json::to_vec(&said).unwrap()).await.unwrap();
        let first = says(&mut link).await;
        if first != (HomeSays::Waiting {}) {
            return (first, String::new());
        }
        let waits = self.route().pairing().now().unwrap();
        assert_eq!(
            waits.reads_only,
            said.approves == Some(BringsKey::Nothing {})
        );
        let number = link::number(link.hash());
        self.hosting.confirm_phone(number).await.unwrap();
        let HomeSays::Paired { device, .. } = says(&mut link).await else {
            panic!("the phone was not told it is paired");
        };
        (first, device)
    }

    /// What the paired phones approve with, as their records have it.
    fn held_by(&self, device: &str) -> Option<PhoneApproves> {
        let phones = self.hosting.phones().unwrap().now().unwrap().phones;
        phones
            .into_iter()
            .find(|one| one.device == device)?
            .approves
    }
}

/// The signature with which the phone that holds `keys` says it was `device`.
fn was(keys: &Keys, device: &str, hash: &[u8]) -> Option<Replaces> {
    let signature: Signature = keys.device.sign(&signed::replaces_bytes(hash, device));
    Some(Replaces {
        device: device.into(),
        signature: hex(signature.to_der().as_bytes()),
    })
}

#[tokio::test]
async fn an_introduction_says_what_kind_of_key_the_record_holds() {
    let home = Home::new();
    home.turn_on();
    let unlock = Unlock::Touch;

    let (_, named) = home
        .introduced(&Keys::new(10), |said, _| {
            said.approves = Some(BringsKey::ApprovalKey { unlock });
        })
        .await;

    assert_eq!(
        home.held_by(&named),
        Some(PhoneApproves::ApprovalKey {
            unlock: PhoneUnlock::Touch
        })
    );
}

/// An app from before approval keys, which would pair with an old one.
#[tokio::test]
async fn an_introduction_that_names_no_kind_of_key_is_refused() {
    let home = Home::new();
    home.turn_on();

    let (said, _) = home
        .introduced(&Keys::new(10), |said, _| said.approves = None)
        .await;

    let HomeSays::NotPaired { why } = said else {
        panic!("it was let on to its number: {said:?}");
    };
    assert_eq!(why, "Update purlis on this phone, then pair again");
    assert!(!home.hosting.phones().unwrap().any());
}

#[tokio::test]
async fn a_phone_with_no_approval_key_pairs_as_reading_only() {
    let home = Home::new();
    home.turn_on();
    let none = |said: &mut Introduction| {
        said.approves = Some(BringsKey::Nothing {});
        said.signing_signature = String::new();
    };

    let (_, device) = home
        .introduced(&Keys::new(10), |said, _| {
            none(said);
            said.signing_key = String::new();
        })
        .await;
    // One that says it brings none, and brings one.
    let (refused, _) = home.introduced(&Keys::new(20), |said, _| none(said)).await;

    assert_eq!(home.held_by(&device), Some(PhoneApproves::Nothing));
    assert!(matches!(refused, HomeSays::NotPaired { .. }));
}

#[tokio::test]
async fn a_phone_paired_again_takes_its_old_records_place_in_one_write() {
    let home = Home::new();
    let old = Keys::new(10);
    home.pair(&old, PHONE);
    home.turn_on();

    let (_, device) = home
        .introduced(&Keys::new(20), |said, hash| {
            said.replaces = was(&old, PHONE, hash);
        })
        .await;

    let phones = home.hosting.phones().unwrap().now().unwrap().phones;
    assert_eq!(phones.len(), 1);
    assert_eq!(phones[0].device, device);
    assert_ne!(device, PHONE);
}

#[tokio::test]
async fn a_replacement_not_signed_by_the_old_device_key_is_refused() {
    let home = Home::new();
    let old = Keys::new(10);
    home.pair(&old, PHONE);
    home.turn_on();
    let new = Keys::new(20);

    let (by_the_new_key, _) = home
        .introduced(&new, |said, hash| said.replaces = was(&new, PHONE, hash))
        .await;
    let (of_another_handshake, _) = home
        .introduced(&new, |said, _| said.replaces = was(&old, PHONE, &[7; 32]))
        .await;

    for said in [by_the_new_key, of_another_handshake] {
        assert!(matches!(said, HomeSays::NotPaired { .. }), "{said:?}");
    }
    let phones = home.hosting.phones().unwrap().now().unwrap().phones;
    assert_eq!(phones.len(), 1);
    assert_eq!(phones[0].device, PHONE);
}

#[tokio::test]
async fn no_code_is_made_while_the_route_is_off_or_listens_on_nothing() {
    let home = Home::new();
    assert!(home.route().pairs_one().await.is_err());
    home.turn_on();
    *held(&home.here.router) = Some("04:d9:f5:99:99:99".into());

    assert!(home.route().pairs_one().await.is_err());

    assert!(!home.route().pairing().is_on());
}

#[tokio::test]
async fn turning_the_route_off_cancels_the_pairing() {
    let home = Home::new();
    home.turn_on();
    home.code().await;

    home.turn_off();

    assert_eq!(
        home.route().pairing().now().unwrap().ended,
        Some(purlis_session_protocol::phones::PairingEnded::Cancelled)
    );
    home.until(|now| now.listening.is_empty()).await;
}

#[tokio::test]
async fn a_paired_phone_is_told_the_computers_name_as_a_phones_own_name_is_kept() {
    use futures::{SinkExt as _, StreamExt as _};
    use purlis_client_protocol::{Follow, FromClient, FromHome};
    use tokio_util::codec::{Framed, LengthDelimitedCodec};
    let home = Home::new();
    let keys = Keys::new(10);
    home.pair(&keys, PHONE);
    home.turn_on();
    home.listening().await;
    let io = home.linked(&keys).await.unwrap();
    let speaks = Speaks::new([Version {
        major: purlis_client_protocol::VERSION.0,
        minor: purlis_client_protocol::VERSION.1,
    }]);
    let (_, io) = version::offer_to(io, &speaks, purlis_client_protocol::MAGIC)
        .await
        .unwrap();
    let mut io = Framed::new(io, LengthDelimitedCodec::new());

    let follow = serde_json::to_vec(&FromClient::Follow(Follow::default())).unwrap();
    io.send(bytes::Bytes::from(follow)).await.unwrap();
    let frame = tokio::time::timeout(PATIENCE, io.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let FromHome::Snapshot(snapshot) = serde_json::from_slice(&frame).unwrap() else {
        panic!("not a snapshot");
    };
    assert_eq!(snapshot.home_name.as_deref(), Some("Studio Mac"));
    assert_ne!(COMPUTER_NAME, "Studio Mac", "the name kept is cleaned");
}

#[test]
fn a_computer_name_of_only_hidden_characters_is_told_as_none() {
    let name = HomeName::read_now(
        || Some("\u{202e}\n ".to_owned()),
        |line| line.replace('\u{202e}', ""),
    );

    assert_eq!(name.read(|| None, str::to_owned), None, "never Phone");
}

#[test]
fn a_failed_read_of_the_computers_name_is_tried_again_and_a_name_read_is_kept() {
    let name = HomeName::read_now(|| None, str::to_owned);
    let reads = std::cell::Cell::new(0);
    let read = || {
        reads.set(reads.get() + 1);
        Some("Studio Mac".to_owned())
    };

    assert_eq!(
        name.read(read, str::to_owned).as_deref(),
        Some("Studio Mac")
    );
    assert_eq!(
        name.read(read, str::to_owned).as_deref(),
        Some("Studio Mac")
    );
    assert_eq!(reads.get(), 1, "read again once, and kept from then");
}
