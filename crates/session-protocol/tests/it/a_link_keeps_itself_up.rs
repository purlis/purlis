// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The dialing host keeps its link up (#2042, ADR 0078 §2): a link that drops comes back on
//! its own, one that is half-open (open, carrying nothing) is noticed within the ping's deadline
//! at both ends, and a link renews itself ahead of a limit on a stream's life, the new link up
//! before the old one ends, and the old one answering until its reader has moved to the new one
//! (#2215). Each runs on a cable the test cuts or freezes, in the runtime's
//! virtual time.

use std::time::Duration;

use purlis_session_protocol::hostlink::{self, Handshake, Linked, Links, Liveness};
use purlis_session_protocol::link::Link;
use purlis_session_protocol::session::Client;
use tokio::time::Instant;

use crate::common;
use common::hosts::{Board, CHAT, Cable, ToB, a_as_pinned, b_as_pinned, host_a, serve_b};

fn keep(to_b: &ToB, liveness: Liveness) -> Links {
    hostlink::keep_linked(
        to_b.clone(),
        Handshake::THIS_BUILD,
        host_a(),
        b_as_pinned(),
        liveness,
    )
}

async fn up(links: &mut Links) -> Link {
    match links.next().await.expect("the link is kept") {
        Linked::Up(link) => *link,
        Linked::Down(why) => panic!("the link did not come up: {why}"),
    }
}

async fn down(links: &mut Links) -> String {
    match links.next().await.expect("the link is kept") {
        Linked::Down(down) => down.why,
        Linked::Up(_) => panic!("a link came up while the last one was meant to be down"),
    }
}

/// The session protocol works on `link`: host B lists its chat.
async fn lists(link: Link) -> Client {
    let (client, _views, _events) = Client::new(link);
    let chats = client.list().await.expect("host B answers");
    assert_eq!(chats[0].chat, CHAT);
    client
}

#[tokio::test(start_paused = true)]
async fn a_dropped_link_links_again_on_its_own() {
    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, Liveness::default());
    let first = lists(up(&mut links).await).await;

    to_b.set(Cable::Cut);

    let why = down(&mut links).await;
    assert!(why.contains("closed"), "{why}");
    lists(up(&mut links).await).await;
    assert_eq!(to_b.dials(), 2);
    assert!(first.list().await.is_err(), "the dropped link is gone");
}

#[tokio::test(start_paused = true)]
async fn a_half_open_link_is_noticed_at_both_ends_within_the_pings_deadline() {
    let board = Board::default();
    let liveness = Liveness::default();
    let (b, _told) = serve_b(board.clone(), a_as_pinned(), liveness);
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, liveness);
    let _held = lists(up(&mut links).await).await;
    // A while of pings back and forth, so nothing is left of the link's first exchange.
    tokio::time::sleep(Duration::from_secs(95)).await;
    let frozen = Instant::now();

    to_b.set(Cable::Frozen);

    let why = down(&mut links).await;
    assert!(
        frozen.elapsed() <= liveness.deadline,
        "noticed after {:?}",
        frozen.elapsed()
    );
    assert!(why.contains("sent nothing"), "{why}");
    while board.links_ended() == 0 {
        assert!(
            frozen.elapsed() <= liveness.deadline,
            "host B noticed only after {:?}",
            frozen.elapsed()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    lists(up(&mut links).await).await;
}

#[tokio::test(start_paused = true)]
async fn a_link_that_stays_quiet_but_answers_its_pings_lives_on() {
    let board = Board::default();
    let liveness = Liveness::default();
    let (b, _told) = serve_b(board.clone(), a_as_pinned(), liveness);
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, liveness);
    let client = lists(up(&mut links).await).await;

    tokio::time::sleep(Duration::from_secs(50 * 60)).await;

    assert!(client.list().await.is_ok(), "the link is still up");
    assert_eq!(board.links_ended(), 0);
    assert_eq!(to_b.dials(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_link_renews_itself_ahead_of_its_limit_with_the_new_one_up_first() {
    let board = Board::default();
    let liveness = Liveness {
        renew_after: Some(Duration::from_secs(60 * 60)),
        ..Liveness::default()
    };
    let (b, _told) = serve_b(board.clone(), a_as_pinned(), liveness);
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, liveness);
    let first = lists(up(&mut links).await).await;
    let linked = Instant::now();

    let second = lists(up(&mut links).await).await;

    let renewed = linked.elapsed();
    assert!(
        renewed >= Duration::from_secs(60 * 60) && renewed < Duration::from_secs(61 * 60),
        "renewed after {renewed:?}"
    );
    assert_eq!(to_b.dials(), 2);
    assert!(second.list().await.is_ok());
    while first.list().await.is_ok() {
        assert!(
            linked.elapsed() < Duration::from_secs(62 * 60),
            "the old link never ended"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_renewed_link_answers_what_was_in_flight_until_its_reader_has_moved_to_the_new_one() {
    let board = Board::default();
    let liveness = Liveness {
        renew_after: Some(Duration::from_secs(60 * 60)),
        ..Liveness::default()
    };
    let (b, _told) = serve_b(board.clone(), a_as_pinned(), liveness);
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, liveness);
    let first = lists(up(&mut links).await).await;
    links.moved();

    let second = lists(up(&mut links).await).await;
    let renewed = Instant::now();

    // Until the reader has moved, the link it was using still answers.
    tokio::time::sleep(liveness.deadline / 2).await;
    let still = first.list().await;
    assert!(
        still.is_ok(),
        "the renewed link ended before the reader moved: {still:?}"
    );
    links.moved();
    while first.list().await.is_ok() {
        assert!(
            renewed.elapsed() < liveness.deadline,
            "the renewed link outlived the move"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(second.list().await.is_ok());
}

/// Try now (#7187): the connector's own memory of why its last try failed is let go of before
/// the pause ends, so the try that follows is made and not answered from that memory.
#[tokio::test(start_paused = true)]
async fn try_now_lets_go_of_what_the_connector_remembers_before_the_next_try() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let to_b = ToB::new(b);
    let forgotten = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&forgotten);
    let mut links = keep(&to_b, Liveness::default()).with_try_now(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    let first = lists(up(&mut links).await).await;
    to_b.set(Cable::Cut);
    first
        .list()
        .await
        .expect_err("the cut cable carries nothing");
    down(&mut links).await;
    assert_eq!(
        forgotten.load(Ordering::SeqCst),
        0,
        "nothing is forgotten on its own"
    );
    links.try_now();
    assert_eq!(forgotten.load(Ordering::SeqCst), 1);
    lists(up(&mut links).await).await;
}

/// A connector whose far end answers and refuses (#7187): sign-in, Docker or forwarding fails.
#[derive(Clone)]
struct ToARefusingFarEnd {
    tries: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl hostlink::Connector for ToARefusingFarEnd {
    type Io = tokio::io::DuplexStream;

    fn connect(&self) -> futures::future::BoxFuture<'static, std::io::Result<Self::Io>> {
        self.tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(std::io::Error::other(hostlink::FarEndRefused(
                "the machine refused the sign-in".into(),
            )))
        })
    }
}

/// **Refused stops retrying** (#7187): a far end that answers and refuses is told once, as
/// refused, and the kept link ends there instead of dialing it every pause. Another try is made
/// only where something asks for it.
#[tokio::test(start_paused = true)]
async fn a_far_end_that_answers_and_refuses_is_told_once_and_not_tried_again() {
    let tries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut links = hostlink::keep_linked(
        ToARefusingFarEnd {
            tries: std::sync::Arc::clone(&tries),
        },
        Handshake::THIS_BUILD,
        host_a(),
        b_as_pinned(),
        Liveness::default(),
    );
    let Some(Linked::Down(down)) = links.next().await else {
        panic!("a refused far end is told as down")
    };
    assert!(down.refused, "it said the far end refused: {down:?}");
    assert!(!down.key_changed && !down.gone);
    assert!(
        down.why.contains("refused the sign-in"),
        "its reason is shown: {down:?}"
    );
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert!(links.next().await.is_none(), "the kept link ended");
    assert_eq!(tries.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A connector whose far end presents another host key or engine than the pinned one (#7187).
#[derive(Clone)]
struct ToAFarEndWithAnotherKey {
    tries: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl hostlink::Connector for ToAFarEndWithAnotherKey {
    type Io = tokio::io::DuplexStream;

    fn connect(&self) -> futures::future::BoxFuture<'static, std::io::Result<Self::Io>> {
        self.tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(std::io::Error::other(hostlink::FarEndHostKeyChanged(
                "the machine presented another host key".into(),
            )))
        })
    }
}

/// **A changed host key is its own state, and never retried** (#7187): it is told as
/// `host_key_changed`, not as refused, and the kept link ends there until the person says it is
/// all right in the pool's settings.
#[tokio::test(start_paused = true)]
async fn a_far_end_with_another_host_key_is_told_once_as_its_own_state_and_not_tried_again() {
    let tries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut links = hostlink::keep_linked(
        ToAFarEndWithAnotherKey {
            tries: std::sync::Arc::clone(&tries),
        },
        Handshake::THIS_BUILD,
        host_a(),
        b_as_pinned(),
        Liveness::default(),
    );
    let Some(Linked::Down(down)) = links.next().await else {
        panic!("a far end with another key is told as down")
    };
    assert!(down.host_key_changed, "{down:?}");
    assert!(!down.refused && !down.key_changed && !down.gone, "{down:?}");
    assert!(down.stops_retrying());
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert!(links.next().await.is_none(), "the kept link ended");
    assert_eq!(tries.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A connector to a host that is not there: every connection is refused.
struct Nowhere;

impl hostlink::Connector for Nowhere {
    type Io = tokio::io::DuplexStream;

    fn connect(&self) -> futures::future::BoxFuture<'static, std::io::Result<Self::Io>> {
        Box::pin(async { Err(std::io::ErrorKind::ConnectionRefused.into()) })
    }
}

/// **A kept link says where it stands** (#7865): a link that will not come up says which try it
/// is on, why the last one failed, and when the next one is, from its first failure.
#[tokio::test(start_paused = true)]
async fn a_link_that_will_not_come_up_says_its_attempt_its_cause_and_when_it_tries_next() {
    use purlis_session_protocol::steps::Cause;
    let mut links = hostlink::keep_linked(
        Nowhere,
        Handshake::THIS_BUILD,
        host_a(),
        b_as_pinned(),
        Liveness::default(),
    );
    let status = links.status();

    down(&mut links).await;
    down(&mut links).await;

    let now = status.borrow().clone();
    assert!(!now.up, "{now:?}");
    assert_eq!(now.attempt, 2, "{now:?}");
    assert_eq!(now.cause, Some(Cause::Unreachable), "{now:?}");
    // The pause doubles from 250 ms: after the second failure, the next try is 500 ms away.
    let next = now.next_try.expect("a next try") - Instant::now();
    assert!(
        next > Duration::from_millis(250) && next <= Duration::from_millis(500),
        "next try in {next:?}"
    );
    assert_eq!(
        now.last_dial
            .iter()
            .map(|took| (took.step, took.outcome))
            .collect::<Vec<_>>(),
        [("link_dial", "refused")],
        "{now:?}"
    );
}

/// **A link that is up says how its last dial went, step by step, and its round trip**
/// (#7865): the try count starts again, there is no next try, and the first ping's answer
/// measures the round trip.
#[tokio::test(start_paused = true)]
async fn a_link_that_is_up_says_its_last_dials_steps_and_its_round_trip() {
    let (b, _told) = serve_b(Board::default(), a_as_pinned(), Liveness::default());
    let to_b = ToB::new(b);
    let mut links = keep(&to_b, Liveness::default());
    let status = links.status();
    let _client = lists(up(&mut links).await).await;

    let now = status.borrow().clone();
    assert!(now.up, "{now:?}");
    assert_eq!((now.attempt, now.cause, now.next_try), (0, None, None));
    let steps: Vec<_> = now
        .last_dial
        .iter()
        .map(|took| (took.step, took.outcome))
        .collect();
    assert_eq!(
        steps,
        [("link_handshake", "done"), ("link_dial", "done")],
        "{now:?}"
    );
    assert_eq!(now.rtt, None, "no ping has been answered yet");

    tokio::time::sleep(Liveness::default().ping_every + Duration::from_secs(1)).await;

    assert!(status.borrow().rtt.is_some(), "{:?}", status.borrow());
}
