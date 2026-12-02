// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every claim act on a marked folder is refused** (A2.3, R-126, D7.9): `take`,
//! `take_telling` and a chat's `removing` of a folder whose open marker stands are each refused
//! with the being-removed refusal, claim nothing and run nothing; a marker that cannot be read
//! holds the folder the same way (fail closed). A chat that claims the folder after step 6, as
//! the removal acts, is refused by the marker too (A2.2's review: R-126 closes step 6's
//! open-after-check window).

use std::sync::Mutex;

use purlis_core::piececlaim::{self, Act, Judged, Refusal};
use purlis_core::pieces::Who;
use purlis_core::sweep::{self, BeingRemoved, StepKind};

use super::super::super::support;
use super::super::swept_with;
use super::{Hooked, chat, cut, every, folder, located, project_state, you};

const NOW: &str = "2026-11-29T09:00:00Z";

/// The `claimed` lines of the workspace's piece logs that chat `id` wrote for `piece`.
fn claims_by(f: &support::Fixture, id: &str, piece: &str) -> usize {
    purlis_core::pieces::events(&f.plane, &f.ws)
        .into_iter()
        .filter(|e| {
            e["event"] == "claimed" && e["piece"] == piece && e["chat"].as_str() == Some(id)
        })
        .count()
}

#[test]
fn every_claim_act_on_a_marked_folder_is_refused() {
    purlis_core::unsteered!();
    let _unmounted = sweep::view_mounted_for_a_test(false);
    let f = support::plane_with_clone("api");
    cut(&f, "done");
    cut(&f, "free");
    let (state, _records) = project_state(&f);
    let now = NOW.parse().unwrap();
    let asker = chat("01ASKING", 3);
    let live = [super::live("01ASKING", 3)];

    // The control: a folder nobody removes is taken by the chat that writes first.
    assert_eq!(
        piececlaim::take(
            &f.plane,
            &located(&f, "free"),
            &asker,
            Some(&live),
            Act::Commit,
            now
        ),
        Ok(())
    );

    // The person's Remove has marked `done`, and holds its mark.
    let marking = purlis_core::prune::mark_removal(
        &f.plane,
        &folder(&f, "done"),
        false,
        false,
        &Who::here(None, None, None),
        now,
    )
    .unwrap()
    .expect("recorded");
    let refusal = BeingRemoved {
        folder: folder(&f, "done"),
    }
    .refusal();
    let done = located(&f, "done");

    for act in [Act::Commit, Act::Update, Act::Push] {
        assert_eq!(
            piececlaim::take(&f.plane, &done, &asker, Some(&live), act, now),
            Err(refusal.clone()),
            "{act:?}"
        );
        assert_eq!(
            piececlaim::take_telling(&f.plane, &done, &asker, Some(&live), act, now),
            Err(Refusal::BeingRemoved(refusal.clone())),
            "{act:?}"
        );
    }
    let mut ran = false;
    let removed = piececlaim::removing(
        &f.plane,
        &done,
        &asker,
        Judged::ByAChat(Some(&live)),
        now,
        || {
            ran = true;
            0
        },
    );
    assert_eq!(removed, Err(refusal.clone()));
    assert!(!ran, "a chat's removal of a folder being removed ran");
    assert_eq!(claims_by(&f, "01ASKING", "done"), 0, "nothing was claimed");

    // A marker that cannot be read holds the folder (fail closed): neither folder is taken.
    let markers = state.join("removing/open").join(&f.ws).join(&f.repo);
    let mode = |m: u32| {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&markers, std::fs::Permissions::from_mode(m)).unwrap();
    };
    mode(0o000);
    let unread = piececlaim::take_telling(
        &f.plane,
        &located(&f, "free"),
        &asker,
        Some(&live),
        Act::Push,
        now,
    );
    mode(0o700);
    let Err(Refusal::BeingRemoved(why)) = unread else {
        panic!("a marker that cannot be read let the push through: {unread:?}");
    };
    assert!(why.starts_with("api's branch folder 'free': "), "{why}");
    marking.ended(&f.plane, false, now).unwrap();
}

#[test]
fn a_chat_claiming_after_step_six_is_refused_by_the_open_marker() {
    purlis_core::unsteered!();
    let _unmounted = sweep::view_mounted_for_a_test(false);
    let f = support::plane_with_clone("api");
    let path = cut(&f, "late");
    let (_state, records) = project_state(&f);
    let now = NOW.parse().unwrap();
    let late = located(&f, "late");
    let answered: Mutex<Vec<Result<(), String>>> = Mutex::new(Vec::new());
    // Once step 6 has confirmed nobody holds it, and before git acts, a chat writes there.
    let on = |kind: StepKind, mark: &sweep::Mark| {
        if kind == StepKind::GitRemoving && mark.folder.piece == "late" {
            let took = piececlaim::take(
                &f.plane,
                &late,
                &chat("01LATE", 5),
                Some(&[super::live("01LATE", 5)]),
                Act::Commit,
                now,
            );
            answered.lock().unwrap().push(took);
        }
    };
    let hooked = Hooked {
        inner: &records,
        on: &on,
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &hooked, &|| {
        purlis_core::dispatchplace::OpenChats::nobody()
    });
    let answered = answered.into_inner().unwrap();
    assert_eq!(
        answered,
        [Err(BeingRemoved {
            folder: folder(&f, "late")
        }
        .refusal())],
        "{said:?}"
    );
    assert_eq!(claims_by(&f, "01LATE", "late"), 0);
    assert_eq!(swept.removed.len(), 1, "{said:?}");
    assert!(!path.exists());
}
