// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The explorer's Remove takes the protocol and keeps the branch** (A2.4, R-133, #8005;
//! design §3.4): until X1 retires it, `Explorer part="repos"`'s Remove of a finished folder
//! takes the removal's steps with `KeepAll`. Its mark is taken under the claims lock, judged
//! again in place, and ended `removed` with one Removed line; its branch stays. A chat that
//! holds the folder by its claim, or stands in it, keeps it. That includes a chat that comes
//! after the first read, by its claim or by where it stands, and one that claims the folder
//! while that read is made: the check under the lock, and again in place, sees it. Every
//! Remove here runs through the project's real records, as the window's does.

use std::path::Path;

use purlis_core::dispatchplace::{self, ExplorerRemove, OpenChats};
use purlis_core::finished::Forge;
use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{BranchFate, Limits, Step, StepKind, Trigger};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, Fixture};
use super::cut;

/// The time the window presses Remove at, in these tests.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

/// The explorer's Remove of `piece`, never forced, who is open read from `open`.
pub fn removed_from_the_explorer(
    f: &Fixture,
    piece: &str,
    open: &(dyn Fn() -> OpenChats + Sync),
) -> Result<(), String> {
    dispatchplace::remove_from_the_explorer(
        &f.plane,
        &f.ws,
        &f.repo,
        piece,
        false,
        || false,
        Forge::none(),
        &ExplorerRemove {
            open,
            isolation: &Isolated::default(),
            now: at(),
            queue: None,
        },
    )
}

/// Each mark of `piece` the project's intent record holds, with its steps, oldest first.
/// None where the project has no app state yet.
pub fn marks_of(f: &Fixture, piece: &str) -> Vec<Vec<Step>> {
    let Some(state) = purlis_core::appstate::dir(&f.plane) else {
        return Vec::new();
    };
    let records = StateRecords::at(&state);
    let mut ids: Vec<ulid::Ulid> = std::fs::read_dir(state.join("removing"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.strip_suffix(".jsonl")
                        .and_then(|id| id.parse::<ulid::Ulid>().ok())
                })
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.into_iter()
        .filter_map(|id| match records.read(id).unwrap() {
            Some(MarkFile::Lines(lines)) => {
                let steps: Vec<Step> = lines.into_iter().map(|l| l.step).collect();
                match steps.first() {
                    Some(Step::Marked(m)) if m.piece == piece => Some(steps),
                    _ => None,
                }
            }
            other => panic!("{other:?}"),
        })
        .collect()
}

/// The Removed lines of `f`'s workspace.
/// None where the project has no app state yet.
pub fn removed_lines(f: &Fixture) -> Vec<purlis_core::sweep::removed::Entry> {
    let Some(state) = purlis_core::appstate::dir(&f.plane) else {
        return Vec::new();
    };
    Removed::at(&state)
        .read(&f.ws, at(), Limits::default().keep_for)
        .map(|read| read.entries)
        .unwrap_or_default()
}

fn has_branch(f: &Fixture, branch: &str) -> bool {
    support::git_tried(
        &f.clone,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ],
    )
    .status
    .success()
}

fn kinds(steps: &[Step]) -> Vec<StepKind> {
    steps.iter().map(Step::kind).collect()
}

#[test]
fn the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");

    assert_eq!(
        removed_from_the_explorer(&f, "done", &OpenChats::nobody),
        Ok(())
    );

    assert!(!done.exists(), "the folder went");
    assert!(
        has_branch(&f, "done"),
        "the explorer's Remove keeps the branch"
    );
    let marks = marks_of(&f, "done");
    assert_eq!(marks.len(), 1, "one mark: {marks:?}");
    // Through the trash where removals go through it here (A4.2's switch, R-622).
    let want: &[StepKind] = if purlis_core::sweep::removes_through_the_trash() {
        &[
            StepKind::Marked,
            StepKind::Moved,
            StepKind::Branch,
            StepKind::Removed,
            StepKind::Deleting,
            StepKind::Deleted,
        ]
    } else {
        &[
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed,
        ]
    };
    assert_eq!(kinds(&marks[0]), want);
    let Some(Step::Marked(marked)) = marks[0].first() else {
        unreachable!()
    };
    assert_eq!(marked.fate, BranchFate::Kept);
    assert_eq!(marked.by, "you");
    assert_eq!(marked.trigger, Trigger::You);
    let lines = removed_lines(&f);
    assert_eq!(lines.len(), 1, "one Removed line: {lines:?}");
    assert_eq!(lines[0].piece, "done");
    assert_eq!(lines[0].branch, BranchFate::Kept);
}

/// How a chat comes to hold `done` while the explorer's Remove of it runs.
#[derive(Clone, Copy, Debug)]
enum Arrives {
    /// It stands in the folder, with no claim, from the read under the claims lock on.
    Stands,
    /// Its claim was there before the Remove; the chat is open from the read under the lock on.
    Opens,
    /// It claims the folder while the Remove makes its first read, before the Remove takes the
    /// claims lock, and is open from then on.
    Claims,
}

/// Who is open: nobody at the first read, then chat 7 as `how` says, in the folder at `at` of
/// `f`'s workspace.
fn arriving(f: &Fixture, at: &Path, how: Arrives) -> impl Fn() -> OpenChats + Sync + use<> {
    let reads = std::sync::atomic::AtomicUsize::new(0);
    let (plane, ws, repo) = (f.plane.clone(), f.ws.clone(), f.repo.clone());
    let at = at.to_path_buf();
    move || {
        let first = reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
        if first && matches!(how, Arrives::Claims) {
            claim(&plane, &ws, &repo);
        }
        if first {
            return OpenChats::nobody();
        }
        match how {
            Arrives::Stands => OpenChats {
                stand_at: vec![at.clone()],
                ..OpenChats::nobody()
            },
            Arrives::Opens | Arrives::Claims => OpenChats {
                live: Some(vec![purlis_core::piececlaim::Live {
                    id: "01CHAT".to_owned(),
                    chat: Some(7),
                    back: true,
                    title: None,
                }]),
                ..OpenChats::nobody()
            },
        }
    }
}

/// Chat 7's claim on `done`, in the workspace's claims log.
fn claim(plane: &Path, ws: &str, repo: &str) {
    purlis_core::piececlaim::take(
        plane,
        &purlis_core::worktree::Located {
            workspace: ws.to_owned(),
            repo: repo.to_owned(),
            piece: "done".to_owned(),
        },
        &purlis_core::pieces::Who {
            chat: Some("01CHAT".to_owned()),
            ..purlis_core::pieces::Who::here(None, None, None)
        },
        None,
        purlis_core::piececlaim::Act::Update,
        at(),
    )
    .expect("chat 7 claims it");
}

#[test]
fn the_explorer_s_remove_sees_a_chat_that_comes_to_hold_the_folder_before_it_takes_the_claims_lock()
{
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for how in [Arrives::Stands, Arrives::Opens, Arrives::Claims] {
        let f = support::plane_with_clone("api");
        let done = cut(&f, "done");
        if matches!(how, Arrives::Opens) {
            claim(&f.plane, &f.ws, &f.repo);
        }
        let open = arriving(&f, &done, how);

        let removed = removed_from_the_explorer(&f, "done", &open);

        match &removed {
            Err(why) if why.contains("Nothing was removed") => {}
            other => wrong.push(format!("{how:?}: {other:?}")),
        }
        if !done.is_dir() {
            wrong.push(format!("{how:?}: its folder went"));
        }
        if !removed_lines(&f).is_empty() {
            wrong.push(format!("{how:?}: a Removed line was written"));
        }
        // No mark went past the check: none, or one released in place.
        for steps in marks_of(&f, "done") {
            if kinds(&steps) != [StepKind::Marked, StepKind::Released] {
                wrong.push(format!("{how:?}: {:?}", kinds(&steps)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
