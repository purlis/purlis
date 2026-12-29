// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-141, R-145 for a cleared mark** (the #8881 review): a mark folder that cannot be read may
//! hold an entry a `clearing_entry` line names, so nothing in it is passed over. The child
//! writes no `deleted` while it is so: each failure is a `forward_failed`, tried again (`LATER`),
//! and at `Limits::set_aside_after` of them the mark is set aside as `CouldNotDelete`, never
//! retried for ever. Its entries are all still there. The same holds for an entry whose own
//! `stat` fails after its folder was listed (its folder's mode changed in between), for a
//! `trash/` others may reach, and for an entry renamed within the folder while it was cleared:
//! the folder is listed again before `deleted`, and a named entry still there keeps it open.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::PathBuf;

use purlis_core::sweep::child;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::{Ended, FailWhy, Limits, PlaceRoot, SetAsideWhy, Step, StepKind};

use super::{Bench, ts};

/// A cleared mark whose folder in the state's trash holds `names`, each a folder with one
/// four-byte file, its `clearing_entry` lines naming each: the bench, the mark, its folder.
fn cleared(names: &[&str]) -> (Bench, ulid::Ulid, PathBuf) {
    cleared_in(names, false)
}

/// [`cleared`], its folder in the project's trash where `project`.
fn cleared_in(names: &[&str], project: bool) -> (Bench, ulid::Ulid, PathBuf) {
    let bench = Bench::new(&[]);
    let mark = super::fresh();
    let trash = if project {
        &bench.project_state
    } else {
        &bench.state
    }
    .join("trash");
    let folder = trash.join(mark.to_string());
    for name in names {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join("a"), "1234").unwrap();
    }
    std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
    bench.append(
        mark,
        Step::Clearing {
            ts: ts(),
            ws: bench.f.ws.clone(),
            repo: bench.f.repo.clone(),
            piece: "done".to_owned(),
            line: None,
        },
    );
    for name in names {
        let meta = std::fs::symlink_metadata(folder.join(name)).unwrap();
        bench.append(
            mark,
            Step::ClearingEntry {
                path: (*name).to_owned(),
                dev: meta.dev(),
                ino: meta.ino(),
                bytes: None,
                in_place: false,
            },
        );
    }
    bench.append(mark, Step::Cleared { ts: ts(), bytes: 4 });
    (bench, mark, folder)
}

/// Whether `out` is a try again later whose why says `what`.
fn later_for(out: &child::Outcome, what: &str) -> bool {
    out.code == child::LATER && matches!(&out.ended, Some(Ended::Later(why)) if why.contains(what))
}

#[test]
fn a_cleared_entry_that_cannot_be_read_is_never_recorded_deleted() {
    purlis_core::unsteered!();

    // Listed, then its folder no longer searched: its entry cannot be read, never passed over.
    let (bench, mark, folder) = cleared(&["target"]);
    let shut = folder.clone();
    let out = bench.child_with(
        mark,
        &HeldWalk::new().midway(move || {
            std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o600)).unwrap();
        }),
    );
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(later_for(&out, "target could not be read"), "{out:?}");
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));
    assert!(folder.join("target/a").is_file());

    // Renamed within its folder while it was cleared: there still, never counted deleted.
    let (bench, mark, folder) = cleared(&["dist", "target"]);
    let (from, to) = (folder.join("target"), folder.join("zz-target"));
    let out = bench.child_with(
        mark,
        &HeldWalk::new().midway(move || std::fs::rename(&from, &to).unwrap()),
    );
    assert!(later_for(&out, "zz-target is there still"), "{out:?}");
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));
    assert!(folder.join("zz-target/a").is_file());
    // The next run finds it by its identity, and only then is the mark deleted.
    let out = bench.child(mark);
    assert_eq!(out.ended, Some(Ended::Deleted(4)), "{out:?}");
    assert!(!folder.join("zz-target").exists());

    // An entry that appeared while it was cleared, named by no line: it keeps the mark open.
    let (bench, mark, folder) = cleared(&["target"]);
    let new = folder.join("new-work");
    let out = bench.child_with(
        mark,
        &HeldWalk::new().midway(move || std::fs::create_dir(&new).unwrap()),
    );
    assert!(later_for(&out, "new-work is there still"), "{out:?}");
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));
    assert!(folder.join("new-work").is_dir());

    // A `trash/` others may reach: nothing in it is read.
    let (bench, mark, folder) = cleared(&["target"]);
    let trash = bench.state.join("trash");
    std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = bench.child(mark);
    std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(later_for(&out, "could not be reached"), "{out:?}");
    assert!(folder.join("target/a").is_file());
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));

    // A mark folder that cannot be listed, run after run, in the project's trash: set aside at
    // the cap, where it is.
    let (bench, mark, folder) = cleared_in(&["target"], true);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o600)).unwrap();
    let most = Limits::default().set_aside_after;
    let mut ended = Vec::new();
    for _ in 0..most {
        let out = bench.child(mark);
        ended.push((out.code, out.ended));
    }
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();

    for (code, end) in &ended[..most - 1] {
        assert_eq!(*code, child::LATER, "{ended:?}");
        assert!(
            matches!(end, Some(Ended::Later(why)) if why.contains("could not be listed")),
            "{ended:?}"
        );
    }
    assert!(
        matches!(
            &ended[most - 1].1,
            Some(Ended::SetAside(SetAsideWhy::CouldNotDelete(
                FailWhy::NoPermission(_)
            )))
        ),
        "{ended:?}"
    );
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Deleted), "{kinds:?}");
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == StepKind::ForwardFailed)
            .count(),
        most,
        "{kinds:?}"
    );
    assert_eq!(kinds.last(), Some(&StepKind::SetAside), "{kinds:?}");
    let at = bench.steps(mark).iter().rev().find_map(|step| match step {
        Step::SetAside { at, .. } => Some(at.clone()),
        _ => None,
    });
    assert_eq!(
        at.map(|at| (at.at, at.path)),
        Some((PlaceRoot::Project, format!("trash/{mark}"))),
        "set aside where it failed"
    );
    assert!(folder.join("target/a").is_file(), "its entry stays");

    // Set aside, nothing automatic touches it again.
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Nothing(_))), "{out:?}");
    assert!(folder.join("target/a").is_file());
}
