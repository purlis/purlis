// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-524: hidden refs expire by their own age** (design §12, D10.4, D14.5), here for the refs
//! the sweep's delete writes: one older than 30 days goes though its Removed line is gone, and a
//! commit only a hidden ref holds still counts as lost. Phase 3's B2 and phase 4's E2 add the
//! dormant delete's and Discard's.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::trash::Places;
use purlis_core::sweep::{Folder, Scope, TrashPath, Trigger};

use super::super::trash_path::Scripted;
use super::super::{How, cut, removal, swept_as};
use super::{Bench, DAY, git};

#[test]
fn hidden_refs_expire_by_their_own_age() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.run();
    cut(&b.f.plane, &b.f.ws, &b.f.repo, "done");
    let plane = b.f.plane.canonicalize().unwrap();
    let project_state = purlis_core::names::state(&plane);
    std::fs::create_dir_all(&project_state).unwrap();
    let (rename, deleter) = (Scripted::default(), HeldWalk::new());
    let path = TrashPath {
        places: Places {
            plane: &plane,
            state: &b.state,
            project_state: &project_state,
        },
        rename: &rename,
        deleter: &deleter,
        time: &*b.clock,
        queue: None,
    };
    let records = purlis_core::sweep::intent::StateRecords::at(&b.state)
        .with_project(&project_state)
        .with_plane(&plane);
    let (swept, said) = swept_as(
        &b.f.plane,
        Scope::Folders(vec![Folder {
            ws: b.f.ws.clone(),
            repo: b.f.repo.clone(),
            piece: "done".to_owned(),
        }]),
        removal::you(),
        &records,
        &OpenChats::nobody,
        &How {
            trigger: Trigger::You,
            mounts: None,
            trash: Some(&path),
        },
    );
    assert_eq!(swept.removed.len(), 1, "{said:?}");
    let (id, _) = records.marks().unwrap().pop().expect("its mark");
    let hidden = format!("refs/purlis/removed/{id}");
    assert!(b.has(&hidden), "the sweep's delete writes it: {said:?}");

    // A commit only a hidden ref and its own folder hold is still the folder's alone.
    let lane = cut(&b.f.plane, &b.f.ws, &b.f.repo, "lane");
    b.f.commit(&lane, "only here");
    git(&lane, &["update-ref", &hidden, "HEAD"]);
    assert_eq!(
        purlis_core::worktree::unique_commits_of(&lane, Some("lane")),
        Some(1),
        "a commit a hidden ref holds still counts as lost"
    );

    // Its Removed line is gone; the ref's age alone says when it goes.
    std::fs::remove_dir_all(b.state.join("removed-folders")).unwrap();
    b.run_after(DAY);
    b.run_after(28 * DAY);
    b.run_after(DAY);
    assert!(b.has(&hidden), "29 days old at the pass before");
    b.run_after(2 * DAY);
    b.run_after(DAY);
    assert!(!b.has(&hidden), "older than 30 days");
}

#[test]
fn broken_ref_for_ever_hidden_refs_expire_by_their_own_age() {
    purlis_core::sweep::broken::now("ref for ever");
    hidden_refs_expire_by_their_own_age();
}

#[test]
fn broken_ref_early_hidden_refs_expire_by_their_own_age() {
    purlis_core::sweep::broken::now("ref early");
    hidden_refs_expire_by_their_own_age();
}
