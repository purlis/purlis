// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No chat reaches the phones' route** (#9759, ADR 0136 §7): the port a paired phone reaches
//! this machine's session host on, refused to every chat, agent browser and extension on every
//! address of this machine.
//!
//! **Refused whether the route is on or off**, at the port it is set to and at the one it starts
//! with, so a chat that was let reach a port before the person turned the route on gains
//! nothing. A setting that cannot be read refuses every port of this machine's addresses.
//!
//! The host that listens refuses a connection from this machine as well
//! (`purlis_host::phones::route`): this is the chat's side of the same rule.

use std::net::{IpAddr, SocketAddr};

/// The port the route starts with: the only one it has where nothing says otherwise.
fn starts_with() -> Vec<u16> {
    #[cfg(unix)]
    {
        vec![purlis_host::phones::route::DEFAULT_PORT]
    }
    // No session host runs here, so no route does.
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}

/// The ports that are the route's, or none where its setting cannot be read.
fn ports() -> Option<Vec<u16>> {
    #[cfg(unix)]
    {
        use purlis_host::phones::route;
        let Some(config) = crate::machine::config_root_unheld() else {
            return Some(starts_with());
        };
        // A fenced (test) build never reads a store outside its fence, so it has no setting.
        if crate::fence::FENCED && !crate::fence::inside(&config, &crate::fence::fence()) {
            return Some(starts_with());
        }
        let set = route::port_kept_in(&crate::machine::dir(&config)).ok()?;
        Some(vec![route::DEFAULT_PORT, set])
    }
    #[cfg(not(unix))]
    Some(starts_with())
}

/// The ports that are the route's: the one it starts with, where its setting cannot be read.
pub fn its_ports() -> Vec<u16> {
    ports().unwrap_or_else(starts_with)
}

/// Whether `port` is the route's: never a service of the person's own a chat may be allowed.
pub fn is_its_port(port: u16) -> bool {
    its_ports().contains(&port)
}

/// **Whether a chat is refused a connection to `at`**, as the phones' route of this machine.
pub fn refuses(at: SocketAddr) -> bool {
    refused(at, ports().as_deref(), &|| {
        crate::sandbox::hosts::own_addresses_read()
    })
}

/// [`refuses`], with the route's `ports` and this machine's `own` addresses given: either one
/// that cannot be read refuses what it would have said.
fn refused(at: SocketAddr, ports: Option<&[u16]>, own: &dyn Fn() -> Option<Vec<IpAddr>>) -> bool {
    if ports.is_some_and(|ports| !ports.contains(&at.port())) {
        return false;
    }
    match own() {
        Some(own) => crate::sandbox::browser_reach::this_machine(at.ip(), &own),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTE: u16 = 47_810;

    fn at(address: &str) -> SocketAddr {
        address.parse().unwrap()
    }

    fn own() -> Option<Vec<IpAddr>> {
        Some(vec![
            "192.168.8.23".parse().unwrap(),
            "fd00::23".parse().unwrap(),
        ])
    }

    #[test]
    fn a_chat_is_refused_the_route_on_every_address_of_this_machine() {
        for address in [
            "192.168.8.23:47810",
            "127.0.0.1:47810",
            "0.0.0.0:47810",
            "[::1]:47810",
            "[fd00::23]:47810",
            // The IPv4 address inside an IPv6 one.
            "[::ffff:192.168.8.23]:47810",
            "[64:ff9b::192.168.8.23]:47810",
        ] {
            assert!(refused(at(address), Some(&[ROUTE]), &own), "{address}");
        }
    }

    #[test]
    fn another_port_or_another_machine_is_not_the_route() {
        for address in ["192.168.8.23:5432", "192.168.8.24:47810", "192.0.2.1:47810"] {
            assert!(!refused(at(address), Some(&[ROUTE]), &own), "{address}");
        }
    }

    #[test]
    fn a_route_that_cannot_be_read_refuses_this_machine_whole() {
        assert!(refused(at("192.168.8.23:5432"), None, &own));
        assert!(!refused(at("192.0.2.1:5432"), None, &own));
        assert!(refused(at("192.0.2.1:47810"), Some(&[ROUTE]), &|| None));
    }
}
