// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A holder, task or link found at step 6 releases the mark** (R-114's step 6, R-070, C53):
//! each arrives once the folder's open marker stands, before anything moves (a task or a link
//! as its `marked` is written, a chat as who is open is read again); the mark ends `released`,
//! the marker goes, the folder stays and its branch with it. What cannot be read there keeps it
//! the same way (fail closed): a host that did not answer, a chat with no id beside a claim
//! whose chat is not open by its id (#8867), a task record that does not read.

use std::path::Path;
use std::sync::Once;

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::filelock::Held;
use purlis_core::sweep::{
    BranchFate, Folder, Kept, Mark, Memory, Mode, Records, RemovedLine, Step, StepKind,
    UnreadableMark, Unrecorded,
};

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::{claimed_by_a_chat_not_open, cut, every, folder, kinds_of, you};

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

/// [`Memory`], with `arrive` run once, as `done`'s `marked` is written and its marker made.
struct Arriving<'a> {
    inner: &'a Memory,
    once: &'a Once,
    arrive: &'a (dyn Fn() + Sync),
}

impl Records for Arriving<'_> {
    fn step(&self, mark: &Mark, step: Step) -> std::io::Result<()> {
        let marked = step.kind() == StepKind::Marked && mark.folder.piece == "done";
        self.inner.step(mark, step)?;
        if marked {
            self.once.call_once(self.arrive);
        }
        Ok(())
    }
    fn removed(&self, line: &RemovedLine) -> std::io::Result<()> {
        self.inner.removed(line)
    }
    fn open_marks(&self, ws: &str) -> std::io::Result<Vec<Mark>> {
        self.inner.open_marks(ws)
    }
    fn lock_mark(&self, mark: &Mark) -> std::io::Result<Option<Held>> {
        self.inner.lock_mark(mark)
    }
    fn newer_version(&self) -> std::io::Result<bool> {
        self.inner.newer_version()
    }
    fn unreadable_marks(&self, ws: &str) -> std::io::Result<Vec<UnreadableMark>> {
        self.inner.unreadable_marks(ws)
    }
    fn unrecorded(&self) -> Option<Unrecorded> {
        self.inner.unrecorded()
    }
    fn being_removed(&self, folder: &Folder) -> std::io::Result<bool> {
        self.inner.being_removed(folder)
    }
    fn steps_of(&self, id: ulid::Ulid) -> std::io::Result<Option<Vec<Step>>> {
        self.inner.steps_of(id)
    }
    fn has_removed(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.has_removed(mark)
    }
    fn settle_marker(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.settle_marker(mark)
    }
    fn branch_for(
        &self,
        mark: &Mark,
        fate: BranchFate,
        now: jiff::Timestamp,
    ) -> std::io::Result<()> {
        self.inner.branch_for(mark, fate, now)
    }
    fn restoring(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.restoring(mark)
    }
    fn forget_manifest(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.forget_manifest(mark)
    }

    fn kept_manifest(&self, mark: &Mark, tree: &str) -> std::io::Result<Vec<u8>> {
        self.inner.kept_manifest(mark, tree)
    }

    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> std::io::Result<()> {
        self.inner.keep_manifest(mark, lines)
    }
}

/// Runs a Remove of `done` beside a dirty `stays`, `what` arriving once `done`'s marker stands:
/// what it was kept as and its marks' steps; or, where it went, `None`.
fn arriving(what: Option<Arrives>) -> (Option<Kept>, Vec<StepKind>, bool, String) {
    arriving_in(what, you())
}

/// [`arriving`], the run in `mode`.
fn arriving_in(what: Option<Arrives>, mode: Mode) -> (Option<Kept>, Vec<StepKind>, bool, String) {
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let stays = cut(&f, "stays");
    std::fs::write(stays.join("README.md"), "changed\n").unwrap();
    // A chat with no id holds only what a claim could name it the holder of (#8867): one by a
    // chat not open by id, which reads as nothing holding it until that chat opens.
    if matches!(what, Some(Arrives::NoId)) {
        claimed_by_a_chat_not_open(&f, "done");
    }
    let records = Memory::new().unwrap();
    let once = Once::new();
    let arrives = || arrive(&f, &done, &stays, what);
    let arriving = Arriving {
        inner: &records,
        once: &once,
        arrive: &arrives,
    };
    let marked = || records.markers().contains_key(&folder(&f, "done"));
    let open = || {
        if !marked() {
            return OpenChats::nobody();
        }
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
    let (swept, said) = swept_with(&f.plane, every(&f), mode, &arriving, &open);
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
    releases(
        Arrives::StandingIn,
        |k| matches!(k, Kept::HeldBy { by, why } if by == "a chat" && why == "a chat started in it meanwhile"),
    );
    releases(Arrives::RunningTask, |k| matches!(k, Kept::Task(_)));
    releases(Arrives::Link, |k| matches!(k, Kept::Linked(_)));
}

/// **R-157: a chat that started in the folder after it was judged** is said in design §3.6's
/// words, by the person's prune too: the mark is released with them, and the terminal prints
/// "Kept {x}: a chat started in it meanwhile." as the design has it.
#[test]
fn a_chat_found_at_step_six_is_said_to_have_started_meanwhile() {
    purlis_core::unsteered!();
    let (kept, _, _, said) = arriving(Some(Arrives::StandingIn));
    assert_eq!(
        kept,
        Some(Kept::HeldBy {
            by: "a chat".to_owned(),
            why: "a chat started in it meanwhile".to_owned()
        }),
        "{said}"
    );
    let prune = Mode::Prune {
        dry_run: false,
        keep_branches: true,
        repo: None,
    };
    let (_, steps, there, said) = arriving_in(Some(Arrives::StandingIn), prune);
    assert!(there, "{said}");
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{said}");
    assert!(
        said.lines()
            .any(|line| line == "Kept api · done: a chat started in it meanwhile."),
        "{said}"
    );
}

#[test]
fn a_sweep_releases_the_mark_when_who_is_open_cannot_be_told_at_step_six() {
    purlis_core::unsteered!();
    releases(Arrives::NoId, |k| {
        matches!(k, Kept::HeldNotKnown { host: None, .. })
    });
    releases(Arrives::NotAnswered, |k| {
        matches!(
            k,
            Kept::HeldNotKnown {
                host: Some(purlis_core::dispatchplace::HostUnknown::NotAnswered),
                ..
            }
        )
    });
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
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ],
        "{said}"
    );
}
