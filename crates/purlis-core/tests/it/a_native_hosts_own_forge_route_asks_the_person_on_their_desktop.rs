// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What only the person lets by is asked on their desktop** (#10267): a native SSH host's own
//! forge route hands a held request to the route the desktop made for the run, over the link, and
//! sends nothing itself. With the link down nothing is asked and nothing is sent. Both routes here
//! are the real listener, the desktop's met over its real TLS, on socket pairs.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::hostroute::desk::{DesktopRoute, WAITS};
use purlis_core::forge::proxy::ChatId;
use purlis_core::forge::proxy::listener::{
    ChatCa, PushGate, PushRead, PushVerdict, serve_terminated,
};
use purlis_session_protocol::forge::{Door, Forwarded, Opens};

use crate::support::forge_listener::{Reply, World, basic, pkt, plain};

fn authority() -> ChatCa {
    ChatCa::new(&["github.com".to_owned(), "api.github.com".to_owned()]).unwrap()
}

/// The desktop's route for the run, and how many connections the host opened to it.
struct Desktop {
    world: Arc<World>,
    ca: Arc<ChatCa>,
    opened: Arc<AtomicUsize>,
}

impl Desktop {
    fn new() -> Self {
        Self {
            world: Arc::new(World::new()),
            ca: Arc::new(authority()),
            opened: Arc::default(),
        }
    }

    /// The streams the link opens to it: each answered its `CONNECT`, then served.
    fn opens(&self) -> Opens {
        let (world, ca, opened) = (self.world.clone(), self.ca.clone(), self.opened.clone());
        Arc::new(move |door| {
            assert_eq!(door, Door::Connect);
            opened.fetch_add(1, Ordering::SeqCst);
            let (host, mut desktop) = UnixStream::pair()?;
            let (world, ca) = (world.clone(), ca.clone());
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if desktop.read(&mut byte).unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8(head).unwrap();
                let target = head.split(' ').nth(1).unwrap().to_owned();
                let (name, port) = target.rsplit_once(':').unwrap();
                desktop.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
                serve_terminated(&world.wiring, &ca, name, port.parse().unwrap(), desktop);
            });
            Ok(host)
        })
    }

    fn forwarded(&self, ca: &ChatCa) -> Forwarded {
        Forwarded {
            sentinel: self.world.sentinel.expose().to_owned(),
            ca: ca.certificate_pem().to_owned(),
            hosts: vec!["github.com".to_owned(), "api.github.com".to_owned()],
            repos: Vec::new(),
        }
    }

    fn route(&self) -> DesktopRoute {
        DesktopRoute::new(&self.forwarded(&self.ca), self.opens()).unwrap()
    }
}

/// A gate that answers every push alike.
struct Says(PushVerdict);

impl PushGate for Says {
    fn check(&self, _: &ChatId, _: &PushRead) -> PushVerdict {
        self.0.clone()
    }
}

/// The host's own route, handing what is held to `desk`.
fn host(desk: DesktopRoute, gate: PushVerdict) -> World {
    let mut world = World::on_a_native_host();
    world.wiring.desk = Some(Arc::new(desk));
    world.wiring.push = Arc::new(Says(gate));
    world
}

fn merge(world: &World) -> Reply {
    let request = format!(
        "PUT /repos/acme/app/pulls/7/merge HTTP/1.1\r\nHost: api.github.localhost\r\nAuthorization: token {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}",
        world.sentinel.expose()
    );
    plain(world, request.as_bytes())
}

/// A push of `task` from `old`, as git sends it.
fn push(world: &World, old: &str) -> Reply {
    let command = pkt(&format!(
        "{old} {} refs/heads/task\0 report-status",
        "b".repeat(40)
    ));
    let body = format!("{command}0000PACK");
    let request = format!(
        "POST /acme/app.git/git-receive-pack HTTP/1.1\r\nHost: github.com\r\nAuthorization: {}\r\nContent-Type: application/x-git-receive-pack-request\r\nContent-Length: {}\r\n\r\n{body}",
        basic("x-access-token", world.sentinel.expose()),
        body.len()
    );
    let ca = authority();
    crate::support::forge_listener::tls(
        world,
        &ca,
        "github.com",
        443,
        "github.com",
        request.as_bytes(),
    )
    .unwrap()
}

const MADE: &str = "0000000000000000000000000000000000000000";
const MOVED: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[test]
fn a_merge_is_answered_by_the_desktops_route_and_the_host_sends_nothing() {
    purlis_core::unsteered!();
    let desktop = Desktop::new();
    let host = host(desktop.route(), PushVerdict::Forward);

    let reply = merge(&host);

    assert_eq!(reply.status, 403, "{}", reply.text());
    // The desktop's own sentence: it proved itself there by the desktop's sentinel.
    assert!(
        reply.text().contains("A merge on `github.com/acme/app`"),
        "{}",
        reply.text()
    );
    assert_eq!(desktop.opened.load(Ordering::SeqCst), 1);
    assert!(host.fake.requests().is_empty());
}

#[test]
fn with_the_link_down_a_merge_and_a_push_of_ci_files_are_told_they_wait_and_nothing_is_sent() {
    purlis_core::unsteered!();
    let down: Opens = Arc::new(|_| Err(std::io::Error::other("no link")));
    let desktop = Desktop::new();
    let desk = DesktopRoute::new(&desktop.forwarded(&desktop.ca), down).unwrap();
    let host = host(desk, PushVerdict::OnTheDesktop);

    assert!(merge(&host).text().contains(WAITS));
    assert!(push(&host, MADE).text().contains("no link to it now"));
    assert!(host.fake.requests().is_empty());
}

#[test]
fn a_desktop_with_another_authority_is_handed_nothing() {
    purlis_core::unsteered!();
    let desktop = Desktop::new();
    let another = authority();
    let desk = DesktopRoute::new(&desktop.forwarded(&another), desktop.opens()).unwrap();
    let host = host(desk, PushVerdict::Forward);

    assert!(merge(&host).text().contains(WAITS));
    assert!(desktop.world.proxy.audit(&desktop.world.chat).is_empty());
}

#[test]
fn a_push_to_a_branch_not_the_chats_that_the_hosts_gate_refuses_never_reaches_the_desktop() {
    purlis_core::unsteered!();
    let desktop = Desktop::new();
    let why = "it holds a secret".to_owned();
    let host = host(desktop.route(), PushVerdict::Refuse(why.clone()));

    let reply = push(&host, MOVED);

    assert!(reply.text().contains(&why), "{}", reply.text());
    assert_eq!(desktop.opened.load(Ordering::SeqCst), 0);
    assert!(host.fake.requests().is_empty());
}

#[test]
fn a_push_to_a_branch_not_the_chats_that_the_gate_lets_by_is_handed_to_the_desktop() {
    purlis_core::unsteered!();
    let desktop = Desktop::new();
    let host = host(desktop.route(), PushVerdict::Forward);

    push(&host, MOVED);

    assert_eq!(desktop.opened.load(Ordering::SeqCst), 1);
    assert!(host.fake.requests().is_empty());
}
