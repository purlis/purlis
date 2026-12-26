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
            "this machine has no pool named 'nowhere'. Settings › Pools in the window lists its pools."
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

/// A link's status, as the window would read it, and the end that says it.
fn a_status(
    said: hostlink::Status,
) -> (
    tokio::sync::watch::Sender<hostlink::Status>,
    tokio::sync::watch::Receiver<hostlink::Status>,
) {
    tokio::sync::watch::channel(said)
}

fn stopped_refused() -> hostlink::Status {
    hostlink::Status {
        up: false,
        attempt: 1,
        cause: Some(purlis_session_protocol::steps::Cause::Refused),
        next_try: None,
        last_dial: Vec::new(),
        rtt: None,
    }
}

#[test]
fn a_refusal_is_forgotten_once_a_later_link_comes_up_and_is_let_go_of() {
    let config = a_pool();
    let kept = Kept::default();
    let (refused, read) = a_status(stopped_refused());
    kept.keeping_status("builds", read);
    drop(refused);
    assert_eq!(
        answer(config.path(), &kept, "builds").map(|s| s.state),
        Ok(State::Refused)
    );

    let (good, read) = a_status(hostlink::Status {
        up: true,
        ..hostlink::Status::default()
    });
    kept.keeping_status("builds", read);
    assert_eq!(
        answer(config.path(), &kept, "builds").map(|s| s.state),
        Ok(State::Linked)
    );
    // The link ends as a kept link does once it is let go of: down, and not stopped.
    good.send_replace(hostlink::Status::default());
    drop(good);

    assert_eq!(
        answer(config.path(), &kept, "builds").map(|s| s.state),
        Ok(State::NotLinked)
    );
}

#[test]
fn a_refusal_is_forgotten_once_a_later_link_ends_without_stopping() {
    let config = a_pool();
    let kept = Kept::default();
    let (refused, read) = a_status(stopped_refused());
    kept.keeping_status("builds", read);
    drop(refused);
    let (trying, read) = a_status(hostlink::Status::default());
    kept.keeping_status("builds", read);
    drop(trying);

    assert_eq!(
        answer(config.path(), &kept, "builds").map(|s| s.state),
        Ok(State::NotLinked)
    );
}

#[test]
fn a_pool_removed_and_made_again_under_its_name_has_no_word_of_the_old_ones_links() {
    let config = a_pool();
    let kept = Kept::default();
    let (refused, read) = a_status(stopped_refused());
    kept.keeping_status("builds", read);
    drop(refused);

    kept.forget("builds");

    assert_eq!(
        answer(config.path(), &kept, "builds").map(|s| s.state),
        Ok(State::NotLinked)
    );
}

#[test]
fn the_window_line_says_a_pools_standing_or_refuses_in_words() {
    let config = a_pool();
    let kept = Kept::default();

    let standing = super::said(config.path(), &kept, "builds");
    let refused = super::said(config.path(), &kept, "nowhere");

    assert!(
        matches!(&standing, purlis_core::windowline::Said::PoolStatus(s) if s.state == State::NotLinked),
        "{standing:?}"
    );
    assert!(
        matches!(&refused, purlis_core::windowline::Said::Refused { why } if why.contains("no pool named 'nowhere'")),
        "{refused:?}"
    );
}

/// A config home with pool `builds` on a machine reached at `route`.
fn a_pool_on_another_machine(host: &str) -> (tempfile::TempDir, String) {
    let config = tempfile::tempdir().unwrap();
    let route =
        purlis_core::sshroute::Route::parse(&format!("ssh://me@{host}/var/run/docker.sock"))
            .unwrap();
    let remote = purlis_core::runners::Remote {
        route: route.clone(),
        pin: purlis_core::sshroute::Pin {
            host_key: purlis_core::sshroute::HostKey::parse(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            )
            .unwrap(),
            engine: purlis_core::sshroute::EnginePin::Docker("ABCD:EFGH:IJKL".to_owned()),
        },
    };
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let pool =
        purlis_core::runners::Pool::new("builds", image, purlis_core::runners::Set::default())
            .unwrap()
            .on(Some(remote));
    purlis_core::runners::record_pool(config.path(), &pool).unwrap();
    (config, route.spelled())
}

#[test]
fn a_pool_says_in_a_word_what_the_windows_last_check_of_its_machine_found() {
    let (config, route) = a_pool_on_another_machine("status-word-box");
    purlis_core::poolsetup::doctoring::note(
        &route,
        &Err(purlis_core::sshroute::connect::Finding::NoAnswer {
            host: "status-word-box".into(),
            port: 22,
        }),
    );

    let standing = answer(config.path(), &Kept::default(), "builds");
    purlis_core::poolsetup::doctoring::forget(&route);

    assert_eq!(
        standing.map(|s| s.last_found),
        Ok(Some("no-answer".to_owned()))
    );
}

#[test]
fn every_pool_this_machine_has_says_where_it_stands() {
    let config = a_pool();
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let lab = purlis_core::runners::Pool::new("lab", image, purlis_core::runners::Set::default())
        .unwrap();
    purlis_core::runners::record_pool(config.path(), &lab).unwrap();
    let kept = Kept::default();
    let (_refused, read) = a_status(stopped_refused());
    kept.keeping_status("lab", read);

    let every = super::standings(config.path(), &kept).expect("this machine's pools");

    assert_eq!(
        every
            .iter()
            .map(|s| (s.pool.as_str(), s.state))
            .collect::<Vec<_>>(),
        [("builds", State::NotLinked), ("lab", State::Refused)]
    );
}
