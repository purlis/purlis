// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The networks this machine is on, and the one the person chose for the route** (#9759, ADR
//! 0136 §5). A network is known again by what does not change: a local one by its interface, its
//! address range and its router's hardware address, and a private one the person runs, such as a
//! VPN, by its interface and its range. Never by its name, which anyone can give a network.
//!
//! **IPv4 addresses only.** An interface has many IPv6 addresses, which come and go and say
//! nothing of which network it is on, so the route listens on none.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};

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
    /// Its router's hardware address; none for a private network, which has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) router: Option<String>,
}

impl Known {
    /// What the window names it by to the host: everything that tells it from another.
    pub(crate) fn id(&self) -> String {
        match &self.router {
            Some(router) => format!("{} {} {router}", self.interface, self.range),
            None => format!("{} {}", self.interface, self.range),
        }
    }

    pub(crate) fn shown(&self) -> NetworkShown {
        NetworkShown {
            id: self.id(),
            kind: match self.router {
                Some(_) => NetworkKind::Local,
                None => NetworkKind::Private,
            },
            interface: self.interface.clone(),
            range: self.range.clone(),
        }
    }
}

/// A network this machine is on now, with its own addresses there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Network {
    pub(crate) known: Known,
    pub(crate) addresses: Vec<Ipv4Addr>,
}

/// **What this machine says of its networks.** The real one is [`ThisMachine`]; a test gives its
/// own.
pub(crate) trait Networks: Send + Sync {
    /// The networks the route may be chosen for, as they are now.
    fn now(&self) -> Result<Vec<Network>, String>;

    /// Every address of this machine, or why they could not be read.
    fn own(&self) -> Result<Vec<IpAddr>, String>;

    /// Whether the route may listen on `address`: never on every address, and never on this
    /// machine's loopback.
    fn may_listen_on(&self, address: Ipv4Addr) -> bool {
        !address.is_unspecified() && !address.is_loopback()
    }
}

/// This machine, read from the system each time.
pub(crate) struct ThisMachine;

impl Networks for ThisMachine {
    fn now(&self) -> Result<Vec<Network>, String> {
        let mut found: BTreeMap<(String, String), (bool, Vec<Ipv4Addr>)> = BTreeMap::new();
        for one in nix::ifaddrs::getifaddrs().map_err(|why| why.to_string())? {
            let flags = one.flags;
            if !flags.contains(InterfaceFlags::IFF_UP)
                || flags.contains(InterfaceFlags::IFF_LOOPBACK)
            {
                continue;
            }
            let v4 = |at: Option<&nix::sys::socket::SockaddrStorage>| {
                at.and_then(|at| at.as_sockaddr_in().map(|at| at.ip()))
            };
            let (Some(address), Some(mask)) = (v4(one.address.as_ref()), v4(one.netmask.as_ref()))
            else {
                continue;
            };
            if address.is_link_local() || address.is_loopback() || address.is_unspecified() {
                continue;
            }
            let private = flags.contains(InterfaceFlags::IFF_POINTOPOINT);
            found
                .entry((one.interface_name, range(address, mask)))
                .or_insert_with(|| (private, Vec::new()))
                .1
                .push(address);
        }
        Ok(found
            .into_iter()
            .filter_map(|((interface, range), (private, addresses))| {
                let router = if private {
                    None
                } else {
                    // One whose router cannot be told could not be known again.
                    Some(router_of(&interface)?)
                };
                Some(Network {
                    known: Known {
                        interface,
                        range,
                        router,
                    },
                    addresses,
                })
            })
            .collect())
    }

    fn own(&self) -> Result<Vec<IpAddr>, String> {
        Ok(nix::ifaddrs::getifaddrs()
            .map_err(|why| why.to_string())?
            .filter_map(|one| {
                let at = one.address?;
                at.as_sockaddr_in()
                    .map(|v4| IpAddr::V4(v4.ip()))
                    .or_else(|| at.as_sockaddr_in6().map(|v6| IpAddr::V6(v6.ip())))
            })
            .collect())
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

/// The hardware address of the router `interface` reaches other networks by.
#[cfg(target_os = "macos")]
fn router_of(interface: &str) -> Option<String> {
    let routes = printed(
        "/sbin/route",
        &["-n", "get", "-ifscope", interface, "default"],
    )?;
    let router = gateway_in(&routes)?.to_string();
    hardware_in(&printed("/usr/sbin/arp", &["-n", &router])?)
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

/// The hardware address of the router `interface` reaches other networks by.
#[cfg(not(target_os = "macos"))]
fn router_of(interface: &str) -> Option<String> {
    let routes = std::fs::read_to_string("/proc/net/route").ok()?;
    let router = default_route_in(&routes, interface)?;
    let neighbours = std::fs::read_to_string("/proc/net/arp").ok()?;
    neighbour_in(&neighbours, interface, router)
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

    #[test]
    fn a_release_build_refuses_a_loopback_route() {
        assert!(!ThisMachine.may_listen_on(Ipv4Addr::LOCALHOST));
        assert!(!ThisMachine.may_listen_on([127, 1, 2, 3].into()));
        assert!(!ThisMachine.may_listen_on(Ipv4Addr::UNSPECIFIED));
        assert!(ThisMachine.may_listen_on([192, 168, 8, 23].into()));
    }

    #[test]
    fn two_networks_with_one_range_are_told_apart_by_their_router() {
        let known = |router: &str| Known {
            interface: "en0".into(),
            range: "192.168.1.0/24".into(),
            router: Some(router.into()),
        };
        assert_ne!(
            known("04:d9:f5:00:1a:2b").id(),
            known("04:d9:f5:00:1a:2c").id()
        );
    }
}
