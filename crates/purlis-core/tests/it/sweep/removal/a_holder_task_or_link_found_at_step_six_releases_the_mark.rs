// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A holder, task or link found at step 6 releases the mark** (R-114's step 6, R-070, C53):
//! each arrives once the folder's open marker stands, after the claims lock is let go of and
//! before anything moves; the mark ends `released`, the marker goes, the folder stays and its
//! branch with it. What cannot be read there keeps it the same way (fail closed): a host that
//! did not answer, a chat with no id, a task record that does not read.

use std::path::Path;
use std::sync::Once;

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::sweep::{Kept, Memory, StepKind};

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::{cut, every, folder, kinds_of, you};

/// What arrives at step 6.
#[derive(Clone, Copy, Debug)]
enum Arrives {
    StandingIn,
    NoId,
    NotAnswered,
    RunningTask,
    UnreadTask,
    Link,
}

/// Runs a Remove of `done` beside a dirty `stays`, `what` arriving once `done`'s marker stands:
/// what it was kept as and its marks' steps; or, where it went, `None`.
fn arriving(what: Option<Arrives>) -> (Option<Kept>, Vec<StepKind>, bool, String) {
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let stays = cut(&f, "stays");
    std::fs::write(stays.join("README.md"), "changed\n").unwrap();
    let records = Memory::new().unwrap();
    let once = Once::new();
    let marked = || records.markers().contains_key(&folder(&f, "done"));
    let open = || {
        if !marked() {
            return OpenChats::nobody();
        }
        once.call_once(|| arrive(&f, &done, &stays, what));
        match what {
            Some(Arrives::StandingIn) => OpenChats {
                stand_at: vec![done.clone()],
                ..OpenChats::nobody()
            },
            Some(Arrives::NoId) => OpenChats {
                unnamed: true,
                ..OpenChats::nobody()
            },
            Some(Arrives::NotAnswered) => OpenChats {
                unknown: true,
                unknown_why: Some(HostUnknown::NotAnswered),
                ..OpenChats::nobody()
            },
            _ => OpenChats::nobody(),
        }
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &records, &open);
    let said = format!("{}\n{swept:?}", said.join("\n"));
    let kept = swept
        .kept
        .iter()
        .find(|(at, _)| at.piece == "done")
        .map(|(_, why)| why.clone());
    assert!(
        !records.markers().contains_key(&folder(&f, "done")),
        "the marker went with the mark: {said}"
    );
    (kept, kinds_of(&records, "done"), done.is_dir(), said)
}

/// Makes `what` so, in `f`, for `done`, beside `stays`.
fn arrive(f: &Fixture, done: &Path, stays: &Path, what: Option<Arrives>) {
    match what {
        Some(Arrives::RunningTask) => {
            support::folders::task_record(f, mint(), "api", "done", "done", "late task", false);
        }
        Some(Arrives::UnreadTask) => {
            let id = mint();
            support::folders::task_record(f, id.clone(), "api", "done", "done", "torn", false);
            let file = std::fs::read_dir(purlis_core::dispatchrecord::dir(&f.plane))
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p.to_string_lossy().contains(&id))
                .expect("its file");
            let text = std::fs::read_to_string(&file).unwrap();
            std::fs::write(&file, &text[..text.len() - 3]).unwrap();
        }
        Some(Arrives::Link) => {
            std::fs::create_dir_all(done.join("app/node_modules")).unwrap();
            std::fs::create_dir_all(stays.join("app")).unwrap();
            std::os::unix::fs::symlink(
                done.join("app/node_modules"),
                stays.join("app/node_modules"),
            )
            .unwrap();
        }
        _ => {}
    }
}

fn mint() -> String {
    purlis_core::dispatchrecord::mint()
}

/// Asserts `what`, arriving at step 6, released the mark and kept the folder as `kept` says.
fn releases(what: Arrives, kept_as: fn(&Kept) -> bool) {
    let (kept, steps, there, said) = arriving(Some(what));
    assert!(there, "{what:?}: {said}");
    assert_eq!(
        steps,
        [StepKind::Marked, StepKind::Released],
        "{what:?}: {said}"
    );
    let kept = kept.unwrap_or_else(|| panic!("{what:?} kept nothing: {said}"));
    assert!(kept_as(&kept), "{what:?} kept as {kept:?}: {said}");
}

#[test]
fn a_holder_task_or_link_found_at_step_six_releases_the_mark() {
    purlis_core::unsteered!();
    releases(Arrives::StandingIn, |k| matches!(k, Kept::Held(_)));
    releases(Arrives::RunningTask, |k| matches!(k, Kept::Task(_)));
    releases(Arrives::Link, |k| matches!(k, Kept::Linked(_)));
}

#[test]
fn a_sweep_releases_the_mark_when_who_is_open_cannot_be_told_at_step_six() {
    purlis_core::unsteered!();
    releases(Arrives::NoId, |k| matches!(k, Kept::Held(_)));
    releases(Arrives::NotAnswered, |k| matches!(k, Kept::Held(_)));
}

#[test]
fn a_sweep_releases_the_mark_when_a_task_record_does_not_read_at_step_six() {
    purlis_core::unsteered!();
    releases(Arrives::UnreadTask, |k| matches!(k, Kept::Task(_)));
}

#[test]
fn a_sweep_removes_the_folder_when_nothing_arrives_at_step_six() {
    // The control.
    purlis_core::unsteered!();
    let (kept, steps, there, said) = arriving(None);
    assert!(!there && kept.is_none(), "{said}");
    assert_eq!(
        steps,
        [StepKind::Marked, StepKind::Branch, StepKind::Removed],
        "{said}"
    );
}
