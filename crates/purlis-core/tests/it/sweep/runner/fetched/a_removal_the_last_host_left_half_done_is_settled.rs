// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host that ends in the middle of a removal, after any line of its record: the folder's files
//! are whole at that moment, in their place or in the trash, or recorded as gone; and the next
//! host's first look leaves the folder back in its place with its branch, or gone, and nothing in
//! the trash. Asked again, the folder then goes, or is not there.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::Forges;
use purlis_core::forge::budget::Time as _;
use purlis_core::pieces::Who;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    self, Asked, Asker, BranchPolicy, Folder, Limits, Mode, Scope, Trigger, here,
};
use purlis_core::worktree::git::Isolated;
use purlis_session_protocol::session::FolderCameTo;

use super::super::{REPO, WS};
use super::{Bench, ask, fetched, has_branch, worked_in};
use crate::sweep::trash_path::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;

/// The removal a host makes of the folder `one`, whose process ends after the `after`th line of
/// its record. Whether it ended there.
fn cut_short(bench: &Bench, commit: &str, after: usize) -> bool {
    let records = StateRecords::at(&bench.state)
        .with_project(&purlis_core::names::state(&bench.plane))
        .with_plane(&bench.plane)
        .telling_no_one();
    let crashing = Crashing {
        inner: &records,
        after,
        written: AtomicUsize::new(0),
    };
    let wall = i64::try_from(bench.clock.wall()).unwrap();
    let now = jiff::Timestamp::from_millisecond(wall).unwrap();
    let who = Who::here(None, None, None);
    let nobody = OpenChats::nobody;
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        here::with_trash_at(&bench.plane, &bench.state, None, &*bench.clock, |trash| {
            sweep::run(
                &bench.plane,
                &Asked {
                    scope: Scope::Folders(vec![Folder {
                        ws: WS.to_owned(),
                        repo: REPO.to_owned(),
                        piece: "one".to_owned(),
                    }]),
                    mode: Mode::Fetched {
                        commit: commit.to_owned(),
                    },
                    branches: BranchPolicy::DeleteReached,
                    open: &nobody,
                    asker: Asker {
                        who: &who,
                        live: None,
                        brokered: true,
                        stands_in: None,
                    },
                    who: &who,
                    isolation: &Isolated::default(),
                    forge: Forges::asking(Forges::unasked()),
                    records: &crashing,
                    limits: &Limits::default(),
                    trigger: Trigger::ChatClosed,
                    sizes: None,
                    mounts: None,
                    agreed: None,
                    trash,
                },
                now,
                &mut |_| {},
            )
        })
    }))
    .is_err()
}

/// Whether the folder's work is whole at `at`.
fn whole(at: &Path) -> bool {
    std::fs::read_to_string(at.join("work.txt")).is_ok_and(|text| text == "done\n")
}

/// What is in the runner's trash.
fn in_the_trash(bench: &Bench) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(bench.state.join("trash"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .flat_map(|mark| {
            std::fs::read_dir(mark.path())
                .into_iter()
                .flatten()
                .flatten()
        })
        .map(|entry| entry.path())
        .collect()
}

#[test]
fn a_removal_the_last_host_left_half_done_is_settled() {
    purlis_core::unsteered!();
    let (mut back, mut gone) = (0, 0);
    for after in 1..40 {
        let (bench, one, commit) = worked_in();
        // Something with a time of its own for the look to count from.
        bench.built("other", 1);
        if !cut_short(&bench, &commit, after) {
            assert!(after > 3, "it died nowhere");
            break;
        }

        bench.look(5);

        assert_eq!(in_the_trash(&bench), [] as [&Path; 0], "line {after}");
        if one.exists() {
            back += 1;
            assert!(whole(&one), "line {after}: it came back whole");
            assert!(has_branch(&bench, "one"), "line {after}");
        } else {
            gone += 1;
        }
        let came = ask(&bench, &fetched("one", &commit));
        assert!(
            !matches!(came, FolderCameTo::Kept { .. }),
            "line {after}: {came:?}"
        );
        assert!(!one.exists(), "line {after}");
    }
    assert!(back > 0 && gone > 0, "{back} came back and {gone} went");
}

/// Every file below `at`.
fn files_below(at: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found.extend(files_below(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}

/// A removal another command began, a person's among them, is that command's to finish.
#[test]
fn a_removal_that_is_not_the_hosts_own_is_not_finished_by_it() {
    purlis_core::unsteered!();
    for after in 1..40 {
        let (bench, one, commit) = worked_in();
        bench.built("other", 1);
        assert!(cut_short(&bench, &commit, after), "it never moved");
        if in_the_trash(&bench).is_empty() || one.exists() || after < 2 {
            continue;
        }
        let mut marks = 0;
        for file in files_below(&bench.state) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            if text.contains(r#""by":"fetched""#) {
                std::fs::write(&file, text.replace(r#""by":"fetched""#, r#""by":"you""#)).unwrap();
                marks += 1;
            }
        }
        assert_eq!(marks, 1);
        let before = in_the_trash(&bench);

        bench.look(5);

        assert_eq!(in_the_trash(&bench), before);
        assert!(has_branch(&bench, "one"));
        return;
    }
}
