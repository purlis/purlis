// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host killed after it moved a chat's build outputs, and before they were deleted, leaves them
//! in the trash: the next host's first look deletes them and writes the line that says they went.
//! A deletion that failed under this host is tried again by a later look.

use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    ClearedBecause, ClearingLine, Folder, LastCommit, Mark, Records as _, RemovedWhy, Step,
};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use purlis_core::forge::budget::Time as _;

use super::{Bench, has_its_target};

/// The `target/` of the folder `one`, moved to the trash by a clearing at `wall`, which `was_done`
/// or not, and not deleted. Answers where it is.
fn half_done(bench: &Bench, one: &Path, wall: u64, was_done: bool) -> PathBuf {
    let target = one.join("target");
    let was = target.symlink_metadata().unwrap();
    let mark = Mark {
        id: ulid::Ulid::from_parts(wall, 7),
        folder: Folder {
            ws: "work".to_owned(),
            repo: "api".to_owned(),
            piece: "one".to_owned(),
        },
    };
    let records = StateRecords::at(&bench.state)
        .with_project(&purlis_core::names::state(&bench.plane))
        .with_plane(&bench.plane);
    let ts = "2025-11-24T16:00:00Z".to_owned();
    let cleared = Step::Cleared {
        ts: ts.clone(),
        bytes: 4,
    };
    records
        .step(
            &mark,
            Step::Clearing {
                ts,
                ws: mark.folder.ws.clone(),
                repo: mark.folder.repo.clone(),
                piece: mark.folder.piece.clone(),
                line: Some(Box::new(ClearingLine {
                    because: ClearedBecause::ChatEnded,
                    branch: "one".to_owned(),
                    base: "main".to_owned(),
                    title: None,
                    last_commit: LastCommit {
                        sha: String::new(),
                        subject: String::new(),
                        at: String::new(),
                    },
                    trigger: "chat_closed".to_owned(),
                    trigger_request: None,
                })),
            },
        )
        .unwrap();
    records
        .step(
            &mark,
            Step::ClearingEntry {
                path: "target".to_owned(),
                dev: was.dev(),
                ino: was.ino(),
                bytes: Some(4),
                in_place: false,
            },
        )
        .unwrap();
    let trash = bench.state.join("trash").join(mark.id.to_string());
    purlis_same_user::PrivateDirectory::open(&bench.state.join("trash")).unwrap();
    purlis_same_user::PrivateDirectory::open(&trash).unwrap();
    std::fs::rename(&target, trash.join("0-target")).unwrap();
    if was_done {
        records.step(&mark, cleared).unwrap();
    }
    trash.join("0-target")
}

#[test]
fn a_deletion_that_failed_is_tried_again() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 1);
    bench.built("other", 1);
    bench.look(5);
    let left = half_done(&bench, &one, bench.clock.wall(), true);

    bench.look(6);
    assert!(left.exists(), "its deletion may be under way");
    bench.look(5 + 11);
    assert!(!left.exists(), "it is deleted");
}

#[test]
fn a_clearing_the_last_host_left_half_done_is_settled_at_the_first_look() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 1);
    // Another folder's output, so the look has a time to count from.
    let other = bench.built("other", 1);
    // Cleared as it was built: what Removed says is read a month back.
    let built = one.join("target").symlink_metadata().unwrap().mtime();
    let wall = u64::try_from(built).unwrap() * 1_000;
    let left = half_done(&bench, &one, wall, false);

    bench.look(5);

    assert!(!left.exists(), "it is deleted");
    assert_eq!(
        bench.removed(),
        [RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::ChatEnded
        }]
    );
    assert!(has_its_target(&other));
}
