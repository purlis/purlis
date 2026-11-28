// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A kept link's steps join the Start it was made for, and no later one** (#7864, #7927): its
//! first dial names the Start while that Start still runs, no redial names it, whether the link
//! dropped or never came up, and each dial holds its handshake, so a sum of the rows with no
//! parent counts each try once.
//!
//! A binary of its own: it reads what `purlis::step` writes through a subscriber of this thread,
//! and tracing caches whether a callsite is listened to across every thread of a process, so a
//! test beside it that meets the same steps with nobody listening can leave its lines unwritten.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use purlis_session_protocol::hostlink::{self, Connector, Handshake, Linked, Links, Liveness};
use purlis_session_protocol::link::Link;
use purlis_session_protocol::session::Client;

mod common;
use common::hosts::{Board, CHAT, Cable, ToB, a_as_pinned, b_as_pinned, host_a, serve_b};

fn keep(to_b: &ToB) -> Links {
    keep_through(to_b.clone())
}

fn keep_through(connector: impl Connector) -> Links {
    hostlink::keep_linked(
        connector,
        Handshake::THIS_BUILD,
        host_a(),
        b_as_pinned(),
        Liveness::default(),
    )
}

async fn up(links: &mut Links) -> Link {
    match links.next().await.expect("the link is kept") {
        Linked::Up(link) => *link,
        Linked::Down(why) => panic!("the link did not come up: {why}"),
    }
}

async fn down(links: &mut Links) {
    match tokio::time::timeout(Duration::from_secs(60), links.next()).await {
        Ok(Some(Linked::Down(_))) => {}
        _ => panic!("the cut link was not told down"),
    }
}

/// The session protocol works on `link`: host B lists its chat.
async fn lists(link: Link) -> Client {
    let (client, _views, _events) = Client::new(link);
    let chats = client.list().await.expect("host B answers");
    assert_eq!(chats[0].chat, CHAT);
    client
}

/// Host B through a connector that does not connect for its first `refusals` tries.
#[derive(Clone)]
struct NotAtFirst {
    to_b: ToB,
    refusals: std::sync::Arc<AtomicU32>,
}

impl Connector for NotAtFirst {
    type Io = <ToB as Connector>::Io;

    fn connect(&self) -> futures::future::BoxFuture<'static, std::io::Result<Self::Io>> {
        let refused = self
            .refusals
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .is_ok();
        if refused {
            Box::pin(async { Err(std::io::Error::other("host B is not there yet")) })
        } else {
            self.to_b.connect()
        }
    }
}

/// What `purlis::step` wrote, kept while it is held.
#[derive(Clone, Default)]
struct StepLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for StepLog {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for StepLog {
    type Writer = StepLog;
    fn make_writer(&'a self) -> StepLog {
        self.clone()
    }
}

/// A subscriber of this thread that writes `purlis::step`'s lines, `info` and up, to `log`.
fn logging_to(log: &StepLog) -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(log.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .finish(),
    )
}

/// Each `link_dial` line `log` holds, in order.
fn dials_in(log: &StepLog) -> (Vec<String>, String) {
    let said = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
    let dials = said
        .lines()
        .filter(|line| line.contains("step link_dial "))
        .map(str::to_owned)
        .collect();
    (dials, said)
}

const START: &str = "01JD3Q4M0R8W2ZK7A6F1B9CXYE";

#[tokio::test(start_paused = true)]
async fn a_link_that_never_came_up_names_its_start_on_its_first_dial_alone() {
    use purlis_session_protocol::steps::{StartId, starting};
    // #7927: the backoff redials of a runner that cannot be reached are for no Start, so a
    // per-Start sum does not count them.
    let log = StepLog::default();
    let _logging = logging_to(&log);
    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let not_at_first = NotAtFirst {
        to_b: ToB::new(b),
        refusals: std::sync::Arc::new(AtomicU32::new(2)),
    };
    let _start = starting(StartId::parse(START).unwrap());
    let mut links = keep_through(not_at_first);
    down(&mut links).await;
    down(&mut links).await;
    let _up = lists(up(&mut links).await).await;

    let (dials, said) = dials_in(&log);
    assert_eq!(dials.len(), 3, "{said}");
    assert!(dials[0].contains(&format!("start: {START}")), "{said}");
    assert!(dials[0].contains("attempt: 1"), "{said}");
    assert!(
        dials[1..].iter().all(|dial| !dial.contains("start")),
        "{said}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_kept_link_whose_start_ended_before_it_dialled_names_no_start() {
    use purlis_session_protocol::steps::{StartId, starting};
    // #7927: a Start the person cancelled is over, and a dial after it is for no Start.
    let log = StepLog::default();
    let _logging = logging_to(&log);
    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let to_b = ToB::new(b);
    let mut links = {
        let _cancelled = starting(StartId::parse(START).unwrap());
        keep(&to_b)
    };
    let _up = lists(up(&mut links).await).await;

    let (dials, said) = dials_in(&log);
    assert_eq!(dials.len(), 1, "{said}");
    assert!(!dials[0].contains("start"), "{said}");
}

#[tokio::test(start_paused = true)]
async fn a_kept_link_names_its_start_until_it_first_comes_up_and_each_dial_holds_its_handshake() {
    use purlis_session_protocol::steps::{StartId, starting};
    // #7864: a redial an hour later is for no Start, and a sum of the rows with no parent counts
    // each try once.
    let log = StepLog::default();
    let _logging = logging_to(&log);
    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let to_b = ToB::new(b);
    let start = starting(StartId::parse("01JD3Q4M0R8W2ZK7A6F1B9CXYE").unwrap());
    let mut links = keep(&to_b);
    let _first = lists(up(&mut links).await).await;
    drop(start);
    to_b.set(Cable::Cut);
    down(&mut links).await;
    let _again = lists(up(&mut links).await).await;

    let said = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
    let dials: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("step link_dial "))
        .collect();
    assert_eq!(dials.len(), 2, "{said}");
    assert!(
        dials[0].contains("start: 01JD3Q4M0R8W2ZK7A6F1B9CXYE"),
        "{said}"
    );
    assert!(!dials[1].contains("start"), "{said}");
    let handshakes: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("step link_handshake "))
        .collect();
    assert_eq!(handshakes.len(), 2, "{said}");
    assert!(
        handshakes
            .iter()
            .all(|line| line.contains("parent: link_dial")),
        "{said}"
    );
}
