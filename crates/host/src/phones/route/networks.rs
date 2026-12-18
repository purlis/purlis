// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The networks this machine is on, and the one the person chose for the route** (#9759, ADR
//! 0136 §5). A network is known again by what does not change: a local one by its interface, its
//! address range and its router's hardware address, and a private one the person runs, such as a
//! VPN, by its interface and its range. Never by its name, which anyone can give a network.
//!
//! **Which network this is, its addresses and masks say**, read from the system at each look. The
//! router only tells two networks of one range apart: one that has not answered yet, or answers
//! no more, ends nothing ([`Known::may_be`]), and it is asked for as the interfaces change and
//! not at each look ([`Routers`]).
//!
//! **A phone comes in by the chosen network alone** ([`comes_by`]): its address is in that
//! network's range, and in no other range of this machine's.
//!
//! **IPv4 addresses only.** An interface has many IPv6 addresses, which come and go and say
//! nothing of which network it is on, so the route listens on none.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use nix::net::if_::InterfaceFlags;
use purlis_session_protocol::phones::{NetworkKind, NetworkShown};
use serde::{Deserialize, Serialize};

/// What tells one network from another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Known {
    /// The interface this machine is on it by, such as `en0`.
    pub(crate) interface: String,
    /// Its address range, such as `192.168.1.0/24`.
    pub(crate) range: String,
    /// Its router's hardware address; none for a private network, which has none, and for a local
    /// one whose router has not answered yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) router: Option<String>,
    /// Whether it is a private network the person runs, such as a VPN.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) private: bool,
}

impl Known {
    /// What the window names it by to the host: everything that tells it from another.
    pub(crate) fn id(&self) -> String {
        match &self.router {
            Some(router) => format!("{} {} {router}", self.interface, self.range),
            None => format!("{} {}", self.interface, self.range),
        }
    }

    /// Whether the network the window named `id` is this one: its router may have answered, or
    /// stopped answering, since the window was shown it.
    pub(crate) fn is_named(&self, id: &str) -> bool {
        let mut said = id.splitn(3, ' ');
        said.next() == Some(&*self.interface)
            && said.next() == Some(&*self.range)
            && said
                .next()
                .zip(self.router.as_deref())
                .is_none_or(|(said, router)| said == router)
    }

    /// **Whether `here`, which this machine is on now, may be this network**: the same interface
    /// and range, and not one whose router is known to be another.
    pub(crate) fn may_be(&self, here: &Self) -> bool {
        self.interface == here.interface
            && self.range == here.range
            && self
                .router
                .as_ref()
                .zip(here.router.as_ref())
                .is_none_or(|(ours, theirs)| ours == theirs)
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            interface: self.interface.clone(),
            range: self.range.clone(),
        }
    }

    pub(crate) fn shown(&self) -> NetworkShown {
        NetworkShown {
            id: self.id(),
            kind: if self.private {
                NetworkKind::Private
            } else {
                NetworkKind::Local
            },
            interface: self.interface.clone(),
            range: self.range.clone(),
        }
    }
}

/// Where the route listens: an interface, and the range it has there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) interface: String,
    pub(crate) range: String,
}

/// A network this machine is on now, with its own addresses there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Network {
    pub(crate) known: Known,
    pub(crate) addresses: Vec<Ipv4Addr>,
    /// Whether the person may choose it: a private one, or a local one with a router. One with no
    /// router is mostly a network of this machine's own, such as its containers'.
    pub(crate) offered: bool,
}

/// What an interface is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Loopback,
    /// Point to point: a VPN's.
    Private,
    Local,
}

/// One address of this machine, and the range it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Own {
    pub(crate) interface: String,
    pub(crate) kind: Kind,
    pub(crate) address: IpAddr,
    /// Its range's mask, of an IPv4 address alone.
    pub(crate) mask: Option<Ipv4Addr>,
    pub(crate) router: Router,
}

/// What is known of the router a local interface reaches other networks by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Router {
    /// It has none.
    None,
    /// It has one, whose hardware address is not known.
    Silent,
    /// Its hardware address.
    At(String),
}

impl Own {
    fn v4(&self) -> Option<(Ipv4Addr, Ipv4Addr)> {
        match self.address {
            IpAddr::V4(address) => Some((address, self.mask?)),
            IpAddr::V6(_) => None,
        }
    }

    fn range(&self) -> Option<String> {
        self.v4().map(|(address, mask)| range(address, mask))
    }

    fn holds(&self, peer: Ipv4Addr) -> bool {
        self.v4().is_some_and(|(address, mask)| {
            let mask = u32::from(mask);
            u32::from(address) & mask == u32::from(peer) & mask
        })
    }

    fn is_at(&self, place: &Place) -> bool {
        self.interface == place.interface && self.range().as_ref() == Some(&place.range)
    }

    /// Whether both are on one network, as a computer on it by a cable and by Wi-Fi is: one range,
    /// and one router.
    fn shares_a_network_with(&self, other: &Self) -> bool {
        self.range() == other.range()
            && matches!((&self.router, &other.router), (Router::At(one), Router::At(two)) if one == two)
    }
}

/// **Whether a connection from `peer` to this machine's `at` came by the network at `place`**,
/// where this machine's addresses are `own`: the peer is in that network's range and in no other
/// of this machine's, and is no address of this machine. A chat runs here, or in a container or a
/// virtual machine here, and no phone does.
///
/// A VPN may give this machine a range of its one address, which holds no peer. There, a peer is on
/// that network where this machine `answers_from` `at`.
pub(crate) fn comes_by(
    place: &Place,
    at: IpAddr,
    peer: IpAddr,
    own: &[Own],
    answers_from: impl Fn(Ipv4Addr) -> Option<Ipv4Addr>,
) -> bool {
    let IpAddr::V4(peer) = peer.to_canonical() else {
        return false;
    };
    if own.iter().any(|one| one.address.to_canonical() == peer) {
        return false;
    }
    let Some(chosen) = own.iter().find(|one| one.is_at(place)) else {
        return false;
    };
    let on_another = own
        .iter()
        .filter(|one| !one.is_at(place) && one.holds(peer))
        .any(|one| !one.shares_a_network_with(chosen));
    if on_another {
        return false;
    }
    if chosen.mask == Some(Ipv4Addr::BROADCAST) {
        return answers_from(peer).map(IpAddr::V4) == Some(at.to_canonical());
    }
    chosen.holds(peer)
}

/// The address of this machine it would reach `peer` from, as its routes say now. Nothing is sent.
pub(crate) fn answers_from(peer: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((peer, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) => Some(address),
        IpAddr::V6(_) => None,
    }
}

/// **What this machine says of its networks.** The real one is [`ThisMachine`]; a test gives its
/// own.
pub(crate) trait Networks: Send + Sync {
    /// Every address of this machine with its range, or why one could not be read.
    fn own(&self) -> Result<Vec<Own>, String>;

    /// The networks this machine is on now.
    fn now(&self) -> Result<Vec<Network>, String> {
        self.own().map(|own| networks_in(&own))
    }

    /// Whether the route may listen on `address`: never on every address, and never on this
    /// machine's loopback.
    fn may_listen_on(&self, address: Ipv4Addr) -> bool {
        !address.is_unspecified() && !address.is_loopback()
    }
}

/// The networks `own` are addresses of.
fn networks_in(own: &[Own]) -> Vec<Network> {
    let mut found: BTreeMap<(&str, String), Network> = BTreeMap::new();
    for one in own {
        let Some((address, mask)) = one.v4() else {
            continue;
        };
        if one.kind == Kind::Loopback
            || address.is_link_local()
            || address.is_loopback()
            || address.is_unspecified()
        {
            continue;
        }
        let range = range(address, mask);
        let private = one.kind == Kind::Private;
        found
            .entry((&one.interface, range.clone()))
            .or_insert_with(|| Network {
                known: Known {
                    interface: one.interface.clone(),
                    range,
                    router: match &one.router {
                        Router::At(router) if !private => Some(router.clone()),
                        _ => None,
                    },
                    private,
                },
                addresses: Vec::new(),
                offered: private || one.router != Router::None,
            })
            .addresses
            .push(address);
    }
    found.into_values().collect()
}

/// This machine, its addresses read from the system each time.
#[derive(Default)]
pub(crate) struct ThisMachine {
    routers: Mutex<Routers>,
}

impl Networks for ThisMachine {
    fn own(&self) -> Result<Vec<Own>, String> {
        let mut own = addresses()?;
        self.routers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tell(&mut own, Instant::now(), SystemTime::now(), router_of);
        Ok(own)
    }
}

/// Every address of every interface that is up, with no router yet. An IPv4 one whose mask cannot
/// be read fails them all: nobody could say what is in its range.
fn addresses() -> Result<Vec<Own>, String> {
    let mut own = Vec::new();
    for one in nix::ifaddrs::getifaddrs().map_err(|why| why.to_string())? {
        let flags = one.flags;
        if !flags.contains(InterfaceFlags::IFF_UP) {
            continue;
        }
        let Some(at) = one.address else { continue };
        let (address, mask) = if let Some(v4) = at.as_sockaddr_in() {
            let mask = one
                .netmask
                .as_ref()
                .and_then(|mask| mask.as_sockaddr_in().map(|mask| mask.ip()))
                .ok_or_else(|| format!("{} gives no mask for its address", one.interface_name))?;
            (IpAddr::V4(v4.ip()), Some(mask))
        } else if let Some(v6) = at.as_sockaddr_in6() {
            (IpAddr::V6(v6.ip()), None)
        } else {
            continue;
        };
        own.push(Own {
            kind: if flags.contains(InterfaceFlags::IFF_LOOPBACK) {
                Kind::Loopback
            } else if flags.contains(InterfaceFlags::IFF_POINTOPOINT) {
                Kind::Private
            } else {
                Kind::Local
            },
            interface: one.interface_name,
            address,
            mask,
            router: Router::None,
        });
    }
    Ok(own)
}

/// How long until a router that did not answer is asked for again, at first and at most.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(5);
const ASKED_AGAIN_AT_MOST: Duration = Duration::from_secs(600);

/// How much further the wall clock went than this machine's own, for it to have slept.
const SLEPT: Duration = Duration::from_secs(30);

/// **The routers of the local networks this machine is on**, each asked for as its interface comes
/// or its addresses change, and after this machine slept: at the next looks until it answers, more
/// seldom each time, and then no more. One that answered is kept while its interface has the same
/// range, whether or not it answers again.
#[derive(Default)]
struct Routers {
    of: BTreeMap<(String, String), Asked>,
    looked: Option<(Instant, SystemTime)>,
}

struct Asked {
    addresses: Vec<IpAddr>,
    router: Router,
    /// When it is asked for next, and how long after that again; none once it answered.
    next: Option<(Instant, Duration)>,
}

impl Routers {
    /// Says each local address's router in `own`, asking `router_of` its interface where that is
    /// due.
    fn tell(
        &mut self,
        own: &mut [Own],
        now: Instant,
        wall: SystemTime,
        router_of: impl Fn(&str) -> Router,
    ) {
        let slept = self.looked.is_some_and(|(then, wall_then)| {
            wall.duration_since(wall_then)
                .is_ok_and(|went| went > now.duration_since(then) + SLEPT)
        });
        self.looked = Some((now, wall));
        let mut here: BTreeMap<(String, String), Vec<IpAddr>> = BTreeMap::new();
        for one in own.iter().filter(|one| one.kind == Kind::Local) {
            if let Some(range) = one.range() {
                here.entry((one.interface.clone(), range))
                    .or_default()
                    .push(one.address);
            }
        }
        self.of.retain(|key, _| here.contains_key(key));
        for (key, addresses) in here {
            let interface = key.0.clone();
            let asked = self.of.entry(key).or_insert_with(|| Asked {
                addresses: Vec::new(),
                router: Router::None,
                next: None,
            });
            if slept || asked.addresses != addresses {
                asked.addresses = addresses;
                asked.next = Some((now, ASKED_AGAIN_AFTER));
            }
            let Some((due, after)) = asked.next else {
                continue;
            };
            if due > now {
                continue;
            }
            asked.next = Some((now + after, (after * 2).min(ASKED_AGAIN_AT_MOST)));
            match router_of(&interface) {
                said @ Router::At(_) => {
                    asked.router = said;
                    asked.next = None;
                }
                Router::Silent if asked.router == Router::None => asked.router = Router::Silent,
                Router::Silent | Router::None => {}
            }
        }
        for one in own.iter_mut().filter(|one| one.kind == Kind::Local) {
            if let Some(range) = one.range()
                && let Some(asked) = self.of.get(&(one.interface.clone(), range))
            {
                one.router = asked.router.clone();
            }
        }
    }
}

/// The range `address` is in by `mask`, such as `192.168.1.0/24`.
fn range(address: Ipv4Addr, mask: Ipv4Addr) -> String {
    let (address, mask) = (u32::from(address), u32::from(mask));
    format!("{}/{}", Ipv4Addr::from(address & mask), mask.leading_ones())
}

/// What `program` prints, or none where it fails. Both programs here only read.
#[cfg(target_os = "macos")]
fn printed(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The router `interface` reaches other networks by.
#[cfg(target_os = "macos")]
fn router_of(interface: &str) -> Router {
    let Some(router) = printed(
        "/sbin/route",
        &["-n", "get", "-ifscope", interface, "default"],
    )
    .as_deref()
    .and_then(gateway_in) else {
        return Router::None;
    };
    printed("/usr/sbin/arp", &["-n", &router.to_string()])
        .as_deref()
        .and_then(hardware_in)
        .map_or(Router::Silent, Router::At)
}

/// The gateway `route get` prints.
#[cfg(any(target_os = "macos", test))]
fn gateway_in(said: &str) -> Option<Ipv4Addr> {
    said.lines()
        .find_map(|line| line.trim().strip_prefix("gateway:"))?
        .trim()
        .parse()
        .ok()
}

/// The hardware address `arp -n` prints, each part as two digits.
#[cfg(any(target_os = "macos", test))]
fn hardware_in(said: &str) -> Option<String> {
    let mut words = said.split_whitespace();
    words.find(|word| *word == "at")?;
    hardware(words.next()?)
}

/// The router `interface` reaches other networks by.
#[cfg(not(target_os = "macos"))]
fn router_of(interface: &str) -> Router {
    let Some(router) = std::fs::read_to_string("/proc/net/route")
        .ok()
        .and_then(|routes| default_route_in(&routes, interface))
    else {
        return Router::None;
    };
    std::fs::read_to_string("/proc/net/arp")
        .ok()
        .and_then(|neighbours| neighbour_in(&neighbours, interface, router))
        .map_or(Router::Silent, Router::At)
}

/// The router of `interface`'s default route, as `/proc/net/route` lists it.
#[cfg(any(not(target_os = "macos"), test))]
fn default_route_in(said: &str, interface: &str) -> Option<Ipv4Addr> {
    said.lines().skip(1).find_map(|line| {
        let mut words = line.split_whitespace();
        let (named, to, by) = (words.next()?, words.next()?, words.next()?);
        if named != interface || to != "00000000" || by == "00000000" {
            return None;
        }
        // In the machine's own byte order, which is the order it is read back in.
        let by = u32::from_str_radix(by, 16).ok()?;
        Some(Ipv4Addr::from(by.to_ne_bytes()))
    })
}

/// The hardware address of `router` on `interface`, as `/proc/net/arp` lists it.
#[cfg(any(not(target_os = "macos"), test))]
fn neighbour_in(said: &str, interface: &str, router: Ipv4Addr) -> Option<String> {
    said.lines().skip(1).find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [address, _, _, at, _, on] = words.as_slice() else {
            return None;
        };
        (*on == interface && address.parse() == Ok(router)).then(|| hardware(at))?
    })
}

/// `said` as a hardware address, each of its six parts as two lower-case digits; none for one
/// that is no address, or the empty one a system gives for a router it has not heard from.
fn hardware(said: &str) -> Option<String> {
    let parts: Vec<u8> = said
        .split(':')
        .map(|part| u8::from_str_radix(part, 16).ok())
        .collect::<Option<_>>()?;
    if parts.len() != 6 || parts.iter().all(|part| *part == 0) {
        return None;
    }
    Some(
        parts
            .iter()
            .map(|part| format!("{part:02x}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_networks_range_is_its_address_by_its_mask() {
        let at = |address: [u8; 4], mask: [u8; 4]| range(address.into(), mask.into());
        assert_eq!(at([192, 168, 8, 23], [255, 255, 255, 0]), "192.168.8.0/24");
        assert_eq!(at([10, 1, 2, 3], [255, 255, 240, 0]), "10.1.0.0/20");
    }

    #[test]
    fn a_router_is_read_from_what_macos_prints() {
        let routes = "   route to: default\ndestination: default\n    gateway: 192.168.8.1\n  \
                      interface: en0\n";
        assert_eq!(gateway_in(routes), Some([192, 168, 8, 1].into()));
        assert_eq!(
            hardware_in("? (192.168.8.1) at 4:d9:f5:0:1a:2b on en0 ifscope [ethernet]\n"),
            Some("04:d9:f5:00:1a:2b".into())
        );
        assert_eq!(
            hardware_in("? (192.168.8.1) at (incomplete) on en0 ifscope [ethernet]\n"),
            None
        );
    }

    #[test]
    fn a_router_is_read_from_what_linux_lists() {
        let by = u32::from_ne_bytes([192, 168, 8, 1]);
        let routes = format!(
            "Iface\tDestination\tGateway\tFlags\n\
             wlan0\t0008A8C0\t00000000\t0001\n\
             wlan0\t00000000\t{by:08X}\t0003\n"
        );
        assert_eq!(
            default_route_in(&routes, "wlan0"),
            Some([192, 168, 8, 1].into())
        );
        assert_eq!(default_route_in(&routes, "eth0"), None);
        let neighbours = "IP address       HW type     Flags       HW address            Mask     Device\n\
                          192.168.8.1      0x1         0x2         04:D9:f5:00:1a:2b     *        wlan0\n\
                          192.168.8.9      0x1         0x0         00:00:00:00:00:00     *        wlan0\n";
        let at = |last| neighbour_in(neighbours, "wlan0", [192, 168, 8, last].into());
        assert_eq!(at(1), Some("04:d9:f5:00:1a:2b".into()));
        assert_eq!(at(9), None);
    }

    /// What this build's own machine allows, which every build but this crate's tests is given
    /// ([`Hosting::routing_phones`]). The crate has no flag or feature that allows more.
    ///
    /// [`Hosting::routing_phones`]: crate::Hosting::routing_phones
    #[test]
    fn this_machine_allows_no_route_on_loopback_or_on_every_address() {
        let here = ThisMachine::default();
        assert!(!here.may_listen_on(Ipv4Addr::LOCALHOST));
        assert!(!here.may_listen_on([127, 1, 2, 3].into()));
        assert!(!here.may_listen_on(Ipv4Addr::UNSPECIFIED));
        assert!(here.may_listen_on([192, 168, 8, 23].into()));
    }

    fn known(router: Option<&str>) -> Known {
        Known {
            interface: "en0".into(),
            range: "192.168.8.0/24".into(),
            router: router.map(Into::into),
            private: false,
        }
    }

    const ONE: &str = "04:d9:f5:00:1a:2b";
    const ANOTHER: &str = "04:d9:f5:00:1a:2c";

    #[test]
    fn two_networks_with_one_range_are_told_apart_by_their_router() {
        assert_ne!(known(Some(ONE)).id(), known(Some(ANOTHER)).id());
        assert!(!known(Some(ONE)).may_be(&known(Some(ANOTHER))));
        assert!(!known(Some(ONE)).is_named(&known(Some(ANOTHER)).id()));
    }

    #[test]
    fn a_network_whose_router_has_not_answered_is_still_the_one_chosen() {
        for (chosen, here) in [(Some(ONE), None), (None, Some(ONE)), (None, None)] {
            assert!(known(chosen).may_be(&known(here)), "{chosen:?} {here:?}");
            assert!(known(here).is_named(&known(chosen).id()));
        }
        let mut elsewhere = known(None);
        elsewhere.range = "192.168.9.0/24".into();
        assert!(!known(Some(ONE)).may_be(&elsewhere));
        assert!(!elsewhere.is_named(&known(None).id()));
    }

    fn own(interface: &str, address: [u8; 4], bits: u32, router: Router) -> Own {
        Own {
            interface: interface.into(),
            kind: Kind::Local,
            address: IpAddr::V4(address.into()),
            mask: Some(Ipv4Addr::from(u32::MAX << (32 - bits))),
            router,
        }
    }

    const HERE: [u8; 4] = [192, 168, 8, 23];

    /// Whether a peer at `peer` came by `en0`'s network, with `others` beside it.
    fn let_in(peer: &str, others: &[Own]) -> bool {
        let mut all = vec![own("en0", HERE, 24, Router::At(ONE.into()))];
        all.extend_from_slice(others);
        comes_by(
            &known(None).place(),
            IpAddr::V4(HERE.into()),
            peer.parse().unwrap(),
            &all,
            |_| panic!("the range says it"),
        )
    }

    #[test]
    fn a_peer_in_the_chosen_range_is_let_in_and_one_outside_it_is_refused() {
        assert!(let_in("192.168.8.40", &[]));
        assert!(let_in("::ffff:192.168.8.40", &[]));
        for outside in ["192.168.9.40", "10.0.0.4", "203.0.113.7", "fd00::40", "::1"] {
            assert!(!let_in(outside, &[]), "{outside}");
        }
        // This machine's own address there.
        assert!(!let_in("192.168.8.23", &[]));
    }

    #[test]
    fn a_peer_in_a_container_style_subnet_of_this_machine_is_refused() {
        let containers = own("bridge100", [172, 17, 0, 1], 16, Router::None);
        assert!(!let_in("172.17.0.2", std::slice::from_ref(&containers)));
        assert!(let_in("192.168.8.40", &[containers]));
        // One inside the chosen range, too.
        let inside = own("bridge101", [192, 168, 8, 65], 26, Router::None);
        assert!(!let_in("192.168.8.70", std::slice::from_ref(&inside)));
        assert!(let_in("192.168.8.40", &[inside]));
    }

    #[test]
    fn a_peer_from_another_interfaces_subnet_is_refused_unless_both_are_one_network() {
        let another = own("en5", [10, 0, 0, 5], 24, Router::At(ANOTHER.into()));
        assert!(!let_in("10.0.0.9", &[another]));
        // A cable and Wi-Fi to the same network.
        let beside = |router| own("en5", [192, 168, 8, 24], 24, router);
        assert!(let_in("192.168.8.40", &[beside(Router::At(ONE.into()))]));
        for not_known in [Router::At(ANOTHER.into()), Router::Silent, Router::None] {
            assert!(!let_in("192.168.8.40", &[beside(not_known)]));
        }
        assert!(!let_in("192.168.8.24", &[beside(Router::At(ONE.into()))]));
    }

    #[test]
    fn a_peer_is_refused_once_the_chosen_network_is_gone() {
        assert!(!comes_by(
            &known(None).place(),
            IpAddr::V4(HERE.into()),
            [192, 168, 8, 40].into(),
            &[own("en1", HERE, 24, Router::Silent)],
            |_| panic!("the range says it"),
        ));
    }

    #[test]
    fn a_vpn_that_gives_one_address_lets_in_the_peers_it_is_answered_by() {
        let at = [100, 64, 0, 5];
        let vpn = Own {
            kind: Kind::Private,
            ..own("utun4", at, 32, Router::None)
        };
        let place = networks_in(std::slice::from_ref(&vpn))[0].known.place();
        let all = [vpn, own("en0", HERE, 24, Router::None)];
        let asked = |peer: [u8; 4], from: [u8; 4]| {
            comes_by(
                &place,
                IpAddr::V4(at.into()),
                IpAddr::V4(peer.into()),
                &all,
                |_| Some(from.into()),
            )
        };
        assert!(asked([100, 64, 0, 9], at));
        assert!(!asked([203, 0, 113, 7], HERE));
        assert!(!asked([192, 168, 8, 40], at));
        assert!(!asked(at, at));
    }

    #[test]
    fn a_local_network_is_offered_where_it_has_a_router_though_it_is_silent() {
        let offered = |router| networks_in(&[own("en0", HERE, 24, router)])[0].offered;
        assert!(offered(Router::Silent));
        assert!(offered(Router::At(ONE.into())));
        assert!(!offered(Router::None));
    }

    #[test]
    fn a_router_is_asked_for_as_its_interface_changes_and_not_at_each_look() {
        let mut routers = Routers::default();
        let (begins, wall) = (Instant::now(), SystemTime::now());
        let asked = std::cell::Cell::new(0);
        let mut look = |after: u64, slept: u64, address: [u8; 4], says: Router| {
            let mut all = [own("en0", address, 24, Router::None)];
            routers.tell(
                &mut all,
                begins + Duration::from_secs(after),
                wall + Duration::from_secs(after + slept),
                |_| {
                    asked.set(asked.get() + 1);
                    says.clone()
                },
            );
            (all[0].router.clone(), asked.get())
        };
        let at = |router: &str| Router::At(router.into());

        // Silent at first, so it is asked for again, and then no more.
        assert_eq!(look(0, 0, HERE, Router::Silent), (Router::Silent, 1));
        assert_eq!(look(5, 0, HERE, at(ONE)), (at(ONE), 2));
        assert_eq!(look(10, 0, HERE, Router::Silent), (at(ONE), 2));
        assert_eq!(look(3600, 0, HERE, Router::Silent), (at(ONE), 2));
        // Another address there, and a router not in the table: the one that answered is kept.
        let moved = [192, 168, 8, 24];
        assert_eq!(look(3605, 0, moved, Router::Silent), (at(ONE), 3));
        assert_eq!(look(3610, 0, moved, at(ONE)), (at(ONE), 4));
        // After a sleep this may be another network with the same range.
        assert_eq!(look(3615, 900, moved, at(ANOTHER)), (at(ANOTHER), 5));
    }
}
