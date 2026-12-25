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

use purlis_core::forge::hostroute::desk::{DesktopRoute, UNREAD, WAITS};
use purlis_core::forge::proxy::ChatId;
use purlis_core::forge::proxy::listener::{
    ChatCa, PushGate, PushRead, PushVerdict, serve_terminated,
};
use purlis_session_protocol::forge::{Door, Forwarded, Opens};

use crate::support::forge_listener::{Answer, Reply, World, basic, pkt, plain};

fn authority() -> ChatCa {
    ChatCa::new(&["github.com".to_owned(), "api.github.com".to_owned()]).unwrap()
}

/// The head of what `from` is sent, or what of it came before its end.
fn head_of(from: &mut impl Read) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && matches!(from.read(&mut byte), Ok(1)) {
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

/// The desktop's route for the run, and how many connections the host opened to it.
struct Desktop {
    world: Arc<World>,
    ca: Arc<ChatCa>,
    opened: Arc<AtomicUsize>,
}

impl Desktop {
    fn new() -> Self {
        Self::of(World::new())
    }

    fn of(world: World) -> Self {
        Self {
            world: Arc::new(world),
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
                let head = head_of(&mut desktop);
                let Some(target) = head.split(' ').nth(1) else {
                    return;
                };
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
    host_listing(&["main", "task"], desk, gate)
}

/// [`host`], where the forge lists `branches`.
fn host_listing(branches: &[&str], desk: DesktopRoute, gate: PushVerdict) -> World {
    let mut world = World::on_a_native_host(branches);
    world.wiring.desk = Some(Arc::new(desk));
    world.wiring.push = Arc::new(Says(gate));
    world
}

fn merge(world: &World) -> Reply {
    // It pins the head, as a merge that can be asked about does.
    let body = format!(r#"{{"sha":"{}"}}"#, "b".repeat(40));
    let request = format!(
        "PUT /repos/acme/app/pulls/7/merge HTTP/1.1\r\nHost: api.github.localhost\r\nAuthorization: token {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        world.sentinel.expose(),
        body.len()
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
        "POST /acme/app.git/git-receive-pack HTTP/1.1\r\nHost: github.com\r\nUser-Agent: git/2.51.0\r\nAuthorization: {}\r\nContent-Type: application/x-git-receive-pack-request\r\nContent-Length: {}\r\n\r\n{body}",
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
    let host = host_listing(&["main"], desk, PushVerdict::OnTheDesktop);

    assert!(merge(&host).text().contains(WAITS));
    assert!(push(&host, MADE).text().contains("no link to it now"));
    assert!(host.fake.requests().is_empty());
}

/// The desktop is there and hears the read of the branches, then ends the connection.
#[test]
fn a_push_whose_branches_the_desktop_did_not_finish_reading_is_not_handed_over() {
    purlis_core::unsteered!();
    let desktop = Desktop::new();
    let (ca, opened) = (desktop.ca.clone(), desktop.opened.clone());
    let (heard, hears) = std::sync::mpsc::channel();
    let quiet: Opens = Arc::new(move |_| {
        opened.fetch_add(1, Ordering::SeqCst);
        let (host, mut desktop) = UnixStream::pair()?;
        let (ca, heard) = (ca.clone(), heard.clone());
        std::thread::spawn(move || {
            head_of(&mut desktop);
            desktop.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            let session =
                rustls::ServerConnection::new(ca.server_config_for("github.com").unwrap()).unwrap();
            let mut route = rustls::StreamOwned::new(session, desktop);
            heard.send(head_of(&mut route)).unwrap();
        });
        Ok(host)
    });
    let desk = DesktopRoute::new(&desktop.forwarded(&desktop.ca), quiet).unwrap();
    let host = host(desk, PushVerdict::OnTheDesktop);

    let reply = push(&host, MOVED);

    let asked = hears.try_recv().unwrap();
    assert!(
        asked.starts_with("GET /acme/app.git/info/refs?service=git-receive-pack "),
        "{asked}"
    );
    assert!(reply.text().contains(UNREAD), "{}", reply.text());
    assert_eq!(desktop.opened.load(Ordering::SeqCst), 1, "no push after it");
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

/// The forge's list of `acme/app`'s branches, as git reads it before a push.
fn listing(branches: &[&str]) -> Answer {
    let listed: String = branches
        .iter()
        .map(|branch| pkt(&format!("{MOVED} refs/heads/{branch}\n")))
        .collect();
    Answer::ok(&format!(
        "{}0000{listed}0000",
        pkt("# service=git-receive-pack\n")
    ))
}

/// A desktop whose person can be asked, and the project it asks in. Its forge lists `branches`,
/// which it has not read: the run's git reads them from the host's route.
fn asking(branches: &[&str]) -> (Desktop, tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let config = root.join("config");
    std::fs::create_dir(&config).unwrap();
    let desktop = Desktop::of(World::asking_unread(config, root.clone()));
    desktop.world.fake.answer(listing(branches));
    (desktop, dir, root)
}

#[test]
fn a_push_to_a_branch_not_the_chats_that_the_gate_lets_by_is_asked_about_on_the_desktop() {
    purlis_core::unsteered!();
    let (desktop, _dir, root) = asking(&["main", "task"]);
    let host = host(desktop.route(), PushVerdict::Forward);

    let reply = push(&host, MOVED);

    assert!(
        reply
            .text()
            .contains("Let this chat push it is waiting in the window"),
        "{}",
        reply.text()
    );
    assert_eq!(purlis_core::windowonly::every(&root).len(), 1);
    // The desktop only read the branches: the push went nowhere.
    let read: Vec<String> = desktop
        .world
        .fake
        .requests()
        .into_iter()
        .map(|sent| sent.method)
        .collect();
    assert_eq!(read, ["GET"]);
    assert!(host.fake.requests().is_empty());
    purlis_core::windowonly::project_ended(&root);
}

/// The desktop's own gate reads it, and asks: here it says so.
#[test]
fn a_push_of_ci_files_on_a_new_branch_is_judged_by_the_desktops_gate_against_the_forges_branches() {
    purlis_core::unsteered!();
    let (mut desktop, _dir, _root) = asking(&["main"]);
    let asks = "the person is asked about its CI files";
    Arc::get_mut(&mut desktop.world).unwrap().wiring.push =
        Arc::new(Says(PushVerdict::Refuse(asks.to_owned())));
    let host = host_listing(&["main"], desktop.route(), PushVerdict::OnTheDesktop);

    let reply = push(&host, MADE);

    assert!(reply.text().contains(asks), "{}", reply.text());
    let read = desktop.world.fake.requests();
    assert_eq!(read.len(), 1);
    assert!(
        read[0]
            .url
            .ends_with("/acme/app.git/info/refs?service=git-receive-pack"),
        "{}",
        read[0].url
    );
    assert!(
        read[0]
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("user-agent") && value == "git/2.51.0"),
        "read as git: {:?}",
        read[0].headers
    );
    assert!(host.fake.requests().is_empty());
}
