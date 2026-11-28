// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;
use std::time::Duration;

use purlis_core::poolstatus::State;
use purlis_session_protocol::hostlink::{
    self, Handshake, Identity, LinkKey, Linked, Liveness, Pinned,
};

use super::{Kept, answer};

/// A config home with one Docker pool, `builds`.
fn a_pool() -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let pool =
        purlis_core::runners::Pool::new("builds", image, purlis_core::runners::Set::default())
            .unwrap();
    purlis_core::runners::record_pool(config.path(), &pool).unwrap();
    config
}

/// A link kept to a runner whose program is not there: every try fails, unreachable.
fn a_link_to_nowhere() -> hostlink::Links {
    let connector = purlis_host::CommandConnector::checked(
        "/nonexistent/purlis-bridge",
        Vec::new(),
        Arc::new(|| Ok(())),
    );
    hostlink::keep_linked(
        connector,
        Handshake::THIS_BUILD,
        Identity {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap(),
        },
        Pinned {
            device: "01JB0RUNNER000000000000000".into(),
            key: LinkKey::generate().unwrap().public(),
        },
        Liveness::default(),
    )
}

#[tokio::test]
async fn a_pool_whose_link_keeps_failing_says_so_with_its_attempt() {
    let config = a_pool();
    let kept = Kept::default();
    let mut links = a_link_to_nowhere();
    kept.keeping("builds", &links);

    let first = tokio::time::timeout(Duration::from_secs(10), links.next()).await;
    assert!(
        matches!(first, Ok(Some(Linked::Down(_)))),
        "it never failed"
    );

    let standing = answer(config.path(), &kept, "builds").expect("a pool this machine has");
    assert_eq!(standing.state, State::Unreachable, "{standing:?}");
    assert_eq!(standing.attempt, 1, "{standing:?}");
    assert!(standing.next_try_in_ms.is_some(), "{standing:?}");
}

#[tokio::test]
async fn a_pool_whose_link_was_let_go_of_is_not_linked() {
    let config = a_pool();
    let kept = Kept::default();
    let links = a_link_to_nowhere();
    kept.keeping("builds", &links);

    drop(links);
    // The keeper notices as it next tells something, after its first try.
    let mut gone = false;
    for _ in 0..100 {
        if answer(config.path(), &kept, "builds").map(|s| s.state) == Ok(State::NotLinked) {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "a link let go of still says where it stands");
}

#[test]
fn a_pool_this_machine_has_not_is_refused_in_words() {
    let config = a_pool();

    let refused = answer(config.path(), &Kept::default(), "nowhere");

    assert_eq!(
        refused,
        Err(
            "this machine has no pool named 'nowhere'. Pool setup in the window lists its pools."
                .to_owned()
        )
    );
}

/// A link kept to a runner whose machine answers and refuses: the link stops on its first try.
fn a_link_to_a_machine_that_refuses() -> hostlink::Links {
    let connector = purlis_host::CommandConnector::checked(
        "/nonexistent/purlis-bridge",
        Vec::new(),
        Arc::new(|| {
            Err(crate::runnerlinks::not_checked_as(
                "the machine refused the sign-in".to_owned(),
                purlis_core::sshroute::connect::RemoteState::Refused,
            ))
        }),
    );
    hostlink::keep_linked(
        connector,
        Handshake::THIS_BUILD,
        Identity {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap(),
        },
        Pinned {
            device: "01JB0RUNNER000000000000000".into(),
            key: LinkKey::generate().unwrap().public(),
        },
        Liveness::default(),
    )
}

#[tokio::test]
async fn a_pool_whose_link_stopped_on_a_refusal_still_says_refused_once_the_link_ends() {
    let config = a_pool();
    let kept = Kept::default();
    let mut links = a_link_to_a_machine_that_refuses();
    kept.keeping("builds", &links);

    let first = tokio::time::timeout(Duration::from_secs(10), links.next()).await;
    assert!(
        matches!(first, Ok(Some(Linked::Down(_)))),
        "it never failed"
    );
    // The kept link ends there: nothing more comes.
    let then = tokio::time::timeout(Duration::from_secs(10), links.next()).await;
    assert!(matches!(then, Ok(None)), "the link went on");

    let standing = answer(config.path(), &kept, "builds").expect("a pool this machine has");
    assert_eq!(standing.state, State::Refused, "{standing:?}");
    assert_eq!(standing.next_try_in_ms, None, "{standing:?}");
}
