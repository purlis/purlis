// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Of a push and an enqueue at one head, at most one goes on, though their project closes or
//! opens again meanwhile** (#11229). The two with the project open throughout are
//! `mergeholds::tests`.

use super::*;

use purlis_core::enforcement::CarriedMerge;
use purlis_core::forge::mergestance::Unlisted;
use purlis_core::forge::pr::Repo as OnForge;
use purlis_core::forge::proxy::HeadWaits;
use purlis_core::forge::{Forge, Kind};

use crate::forgewiring::{head_waits_in, on_its_way_in};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const STEWARD: &str = "01JFB7AAAAAAAAAAAAAAAAAAAA";

const ENQUEUE: CarriedMerge<'_> = CarriedMerge {
    repo: "github.com/o/r",
    request: 12,
    head: HEAD,
    voucher: None,
    pushed_by: None,
    base: "main",
};

fn on_github() -> OnForge {
    OnForge {
        forge: Forge {
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
        },
        path: "o/r".to_owned(),
    }
}

/// A window whose queued requests are kept in `dir`, with a project open in it, and its root.
fn a_window_with_a_project(dir: &Path) -> (Planes, PlaneId, PathBuf) {
    let store = purlis_core::mergequeued::Store::at(dir.join("queued"));
    let planes = planes().keeping_queued_merges(Some(store));
    let id = planes.open(&a_plane(&dir.join("one")));
    let root = id.root().to_path_buf();
    (planes, id, root)
}

/// What waits on [`HEAD`], as a chat's push from it asks.
fn waits(planes: &Planes, root: &Path) -> Option<HeadWaits> {
    head_waits_in(planes, root, "github.com", 443, "o/r", HEAD)
}

#[test]
fn an_enqueue_is_held_while_a_push_that_began_as_its_project_closed_is_on_its_way() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let held = planes.held(&id).expect("held");
    let teller = crate::carriedmerges::teller_of(Some(&held));

    // Out of the registry, and not let go of yet.
    let closing = planes.closing(&id).expect("it closes");
    let push = on_its_way_in(&planes, &root, "github.com", 443, "o/r", HEAD);
    assert_eq!(waits(&planes, &root), None, "the push goes on");

    assert_eq!(
        teller.will_queue(STEWARD, &ENQUEUE),
        Err(Unlisted::HeadMoving)
    );
    assert_eq!(waits(&planes, &root), None, "not listed");
    drop(push);
    closing.finish();
}

#[test]
fn an_enqueue_is_held_while_a_push_from_before_its_project_opened_again_is_on_its_way() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let push = on_its_way_in(&planes, &root, "github.com", 443, "o/r", HEAD);

    planes.close(&id).expect("it closes");
    planes.open(&root);
    let held = planes.held(&id).expect("held again");

    assert_eq!(
        held.merge_holds()
            .will_queue(&on_github(), STEWARD, &ENQUEUE),
        Err(Unlisted::HeadMoving)
    );
    drop(push);
    assert_eq!(
        held.merge_holds()
            .will_queue(&on_github(), STEWARD, &ENQUEUE),
        Ok(()),
        "the push was answered"
    );
    assert_eq!(waits(&planes, &root), Some(HeadWaits::Queued));
}

#[test]
fn a_push_racing_an_enqueue_as_their_project_closes_never_goes_on_with_it() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let held = planes.held(&id).expect("held");
    let holds = held.merge_holds();
    let on = on_github();
    let _closing = planes.closing(&id).expect("it closes");
    for round in 0..300 {
        let start = std::sync::Barrier::new(2);
        // Each keeps what it holds until both are decided, as a request does until it is answered.
        let (push, enqueue) = std::thread::scope(|scope| {
            let push = scope.spawn(|| {
                start.wait();
                let way = on_its_way_in(&planes, &root, "github.com", 443, "o/r", HEAD);
                (waits(&planes, &root), way)
            });
            let enqueue = scope.spawn(|| {
                start.wait();
                holds.will_queue(&on, STEWARD, &ENQUEUE)
            });
            (push.join().unwrap(), enqueue.join().unwrap())
        });
        assert!(
            push.0.is_some() || enqueue.is_err(),
            "round {round}: both went on"
        );
        if enqueue.is_ok() {
            holds.queue_answered(&on, &ENQUEUE);
        }
    }
}

/// The project open now read the list as it opened, so what an earlier one lists after that is on
/// no list a push asks.
#[test]
fn an_enqueue_of_a_project_since_opened_again_is_held() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let before = planes.held(&id).expect("held");
    planes.close(&id).expect("it closes");
    planes.open(&root);

    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    assert_eq!(
        before
            .merge_holds()
            .will_queue(&on_github(), STEWARD, &ENQUEUE),
        Err(Unlisted::OpenedAgain {
            list: Some(store.file(&root))
        })
    );
    assert_eq!(waits(&planes, &root), None, "not listed");
}

/// The forge refused an enqueue after its project opened again: the opening that sent it no longer
/// writes the list, which is the latest one's, and whose watch lets the request go.
#[test]
fn an_answer_that_outlives_its_projects_opening_leaves_the_list_of_the_latest_one() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let before = planes.held(&id).expect("held");
    let sent = before
        .merge_holds()
        .will_queue(&on_github(), STEWARD, &ENQUEUE);
    assert_eq!(sent, Ok(()));
    planes.close(&id).expect("it closes");
    planes.open(&root);
    assert_eq!(waits(&planes, &root), Some(HeadWaits::Queued));

    before.merge_holds().queue_answered(&on_github(), &ENQUEUE);

    planes.close(&id).expect("it closes");
    assert_eq!(
        waits(&planes, &root),
        Some(HeadWaits::Queued),
        "read from the disk"
    );
}

/// #10674: while a branch changes hands no push from its commit goes on and no enqueue there is
/// listed, in a project that closes meanwhile too; and nobody else gives it. A push that was on its
/// way first is still seen.
#[test]
fn a_branch_that_changes_hands_sends_no_push_and_lists_no_enqueue_until_it_is_let_go() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let (planes, id, root) = a_window_with_a_project(dir.path());
    let held = planes.held(&id).expect("held");
    let moving = held.merge_holds().moving();
    let first = on_its_way_in(&planes, &root, "github.com", 443, "o/r", HEAD);

    let given = moving
        .given("github.com", 443, "o/r", HEAD)
        .expect("it is nobody else's to give");

    assert!(moving.given("GitHub.com", 443, "O/R", HEAD).is_none());
    assert!(moving.moves("github.com", 443, "o/r", HEAD), "the first");
    drop(first);
    assert!(!moving.moves("github.com", 443, "o/r", HEAD));
    assert_eq!(waits(&planes, &root), Some(HeadWaits::BeingGiven));
    assert!(
        held.merge_holds()
            .will_queue(&on_github(), STEWARD, &ENQUEUE)
            .is_err()
    );
    let closing = planes.closing(&id).expect("it closes");
    assert_eq!(waits(&planes, &root), Some(HeadWaits::BeingGiven), "closed");
    closing.finish();

    drop(given);
    assert_eq!(waits(&planes, &root), None);
}
