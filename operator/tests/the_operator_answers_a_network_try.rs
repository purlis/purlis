// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The operator's two ports for telling whether network policies are enforced: each takes a
//! connection and closes it at once, with nothing sent; the policy that lets a runner reach one of
//! them names that one alone; and a Pool says which operator pod answers, with its address only
//! where a runner's own policies leave it out.

use purlis_cluster_operator::networktry::{self, Ports, Room};
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

const SOON: Duration = Duration::from_secs(5);

async fn closed_with_nothing_said(port: u16) {
    let mut stream = tokio::time::timeout(SOON, TcpStream::connect(("127.0.0.1", port)))
        .await
        .expect("in time")
        .expect("the port takes a connection");
    let mut said = Vec::new();
    tokio::time::timeout(SOON, stream.read_to_end(&mut said))
        .await
        .expect("closed at once")
        .expect("closed, not reset");
    assert!(said.is_empty(), "{said:?}");
}

#[tokio::test]
async fn both_ports_take_a_connection_and_close_it_with_nothing_sent() {
    let ports = Ports::bind(0, 0).await.expect("bound");
    let (allowed, forbidden) = ports.numbers().expect("their numbers");
    let serving = tokio::spawn(ports.serve());
    closed_with_nothing_said(allowed).await;
    closed_with_nothing_said(forbidden).await;
    serving.abort();
}

/// Connections left open by their askers, more than the cap from one address: the next is still
/// taken and closed, so no asker holds the ports.
#[tokio::test]
async fn an_asker_that_never_closes_does_not_hold_the_ports() {
    let ports = Ports::bind(0, 0).await.expect("bound");
    let (allowed, forbidden) = ports.numbers().expect("their numbers");
    let serving = tokio::spawn(ports.serve());
    let mut left_open = Vec::new();
    for _ in 0..40 {
        left_open.push(
            TcpStream::connect(("127.0.0.1", allowed))
                .await
                .expect("taken"),
        );
    }
    closed_with_nothing_said(allowed).await;
    closed_with_nothing_said(forbidden).await;
    serving.abort();
}

/// An asker's address, by its last number.
fn asker(last: u8) -> IpAddr {
    Ipv4Addr::new(10, 244, 0, last).into()
}

/// One address holds four connections at most, however its socket spells it, and closing one makes
/// room.
#[test]
fn one_address_holds_only_so_many_connections() {
    let room = Room::default();
    let mut held: Vec<_> = (0..4)
        .map(|_| room.admit(asker(7)).expect("room"))
        .collect();
    assert!(room.admit(asker(7)).is_none(), "a fifth from one address");
    let in_ipv6: IpAddr = "::ffff:10.244.0.7".parse().expect("an address");
    assert!(room.admit(in_ipv6).is_none(), "the same address in IPv6");
    assert!(room.admit(asker(8)).is_some(), "another address");
    held.pop();
    assert!(room.admit(asker(7)).is_some(), "one was closed");
}

/// Sixteen at most from all addresses together, and closing one makes room.
#[test]
fn all_addresses_together_hold_only_so_many_connections() {
    let room = Room::default();
    let mut held: Vec<_> = (0..16)
        .map(|n| room.admit(asker(n)).expect("room"))
        .collect();
    assert!(room.admit(asker(200)).is_none(), "a seventeenth");
    held.pop();
    assert!(room.admit(asker(200)).is_some(), "one was closed");
}

/// Neither port without the other: a port nothing listens on would look like one a policy forbids.
#[tokio::test]
async fn neither_port_is_served_where_one_is_taken() {
    let held = tokio::net::TcpListener::bind(("::", 0))
        .await
        .expect("held");
    let taken = held.local_addr().expect("its address").port();
    assert!(Ports::bind(0, taken).await.is_err());
}

#[test]
fn the_policy_lets_a_runner_reach_the_allowed_port_of_the_operator_alone() {
    let policy = networktry::egress_policy("purlis-runners-b5fc85e55755f9e0", "purlis-system");
    assert_eq!(policy.metadata.name.as_deref(), Some("purlis-network-try"));
    assert_eq!(
        policy.metadata.namespace.as_deref(),
        Some("purlis-runners-b5fc85e55755f9e0")
    );
    assert_eq!(
        serde_json::to_value(policy.spec.expect("its spec")).expect("JSON"),
        json!({
            "podSelector": {},
            "policyTypes": ["Egress"],
            "egress": [{
                "to": [{
                    "namespaceSelector": { "matchLabels": { "kubernetes.io/metadata.name": "purlis-system" } },
                    "podSelector": { "matchLabels": { "app.kubernetes.io/name": "purlis-cluster-operator" } },
                }],
                "ports": [{ "port": 8444, "protocol": "TCP" }],
            }],
        })
    );
}

const POD: &str = "3f0c2c52-9f0e-4d57-8a45-0f1f5c1d2e3f";

#[test]
fn a_pool_names_the_operator_pod_and_an_address_a_runners_policies_leave_out() {
    for address in [
        "10.244.0.7",
        "172.16.3.4",
        "172.31.255.1",
        "192.168.9.9",
        "fd00:10:244::7",
    ] {
        let said = networktry::said_of(Some(POD), Some(address)).expect("said");
        assert_eq!(said.pod, POD);
        assert_eq!(said.address.as_deref(), Some(address));
    }
}

/// Where pods have addresses a runner may reach anyway, a try would say nothing of the policies.
#[test]
fn an_address_a_runner_may_reach_anyway_is_left_out() {
    for address in [
        "100.64.0.7",
        "8.8.8.8",
        "172.32.0.1",
        "2001:db8::7",
        "127.0.0.1",
    ] {
        let said = networktry::said_of(Some(POD), Some(address)).expect("said");
        assert_eq!((said.pod.as_str(), said.address), (POD, None), "{address}");
    }
}

#[test]
fn an_operator_not_told_its_pod_says_nothing() {
    assert_eq!(networktry::said_of(None, Some("10.244.0.7")), None);
    assert_eq!(networktry::said_of(Some(""), Some("10.244.0.7")), None);
    assert_eq!(networktry::said_of(Some(POD), None), None);
    assert_eq!(networktry::said_of(Some(POD), Some("the-operator")), None);
}
