// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every removal path takes the mark, the line and the hidden ref** (R-060): the sweep's
//! automatic removal, the person's Remove and prune's, each through the fake records; the
//! terminal's `purlis worktree remove --delete-branch` and a chat's removal the app brokers,
//! each through the real records over the project's state. Each writes one mark, from `marked`
//! through `git_removing`, written before git acts, to `removed`, one Removed line, and keeps
//! the deleted branch's tip under `refs/purlis/removed/<mark>`.
//!
//! **Its trash column** (A3b.2): each sweep path given a trash path moves the folder into the
//! trash, writes `moved` where `git_removing` stood, and ends `deleted`. The terminal's remove and
//! the brokered removal take no trash path until A4.2's switch (B-12), which gives them theirs.

use std::path::Path;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{Answer, GitAsk, GitWork};
use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{BranchFate, Judge, Limits, Memory, Mode, StepKind};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::{cut, folder, kinds_of, marks_of};

/// What one path left of `piece`: its mark's steps, its Removed lines' branch, and the commit
/// its hidden ref keeps.
#[derive(Debug, PartialEq)]
struct Left {
    steps: Vec<StepKind>,
    lines: Vec<BranchFate>,
    hidden: Option<String>,
}

/// One removal path, run on a plane of its own: the plane, the branch's tip before, and what it
/// left.
type RemovalPath = Box<dyn Fn() -> (Fixture, String, Left)>;

/// The time each path removes at: the sweep's own in these tests, never the clock's.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

/// The commit `name` names in `f`'s clone.
fn commit(f: &Fixture, name: &str) -> Option<String> {
    let out = support::git_tried(&f.clone, &["rev-parse", "--verify", "-q", name]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// `piece` removed by the sweep in `mode`, through the fake records.
fn swept(mode: Mode) -> (Fixture, String, Left) {
    let f = support::plane_with_clone("api");
    let piece = "done";
    cut(&f, piece);
    let tip = commit(&f, &format!("refs/heads/{piece}")).expect("its branch");
    let records = Memory::new().unwrap();
    let scope = purlis_core::sweep::Scope::Folders(vec![folder(&f, piece)]);
    let (_, said) = swept_with(&f.plane, scope, mode, &records, &OpenChats::nobody);
    let marks = marks_of(&records, piece);
    assert_eq!(marks.len(), 1, "{said:?}");
    let left = Left {
        steps: kinds_of(&records, piece),
        lines: records
            .lines()
            .iter()
            .filter(|l| l.piece == piece)
            .map(|l| l.branch)
            .collect(),
        hidden: commit(&f, &format!("refs/purlis/removed/{}", marks[0].id)),
    };
    (f, tip, left)
}

/// What the project's real records hold of `piece`'s one mark.
fn recorded(f: &Fixture, piece: &str) -> Left {
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let removed = Removed::at(&state)
        .read(&f.ws, at(), Limits::default().keep_for)
        .unwrap();
    let mine: Vec<_> = removed
        .entries
        .iter()
        .filter(|e| e.piece == piece)
        .collect();
    assert_eq!(mine.len(), 1, "one Removed line: {removed:?}");
    let id = mine[0].id;
    let steps = match StateRecords::at(&state).read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    };
    Left {
        steps,
        lines: mine.iter().map(|e| e.branch).collect(),
        hidden: commit(f, &format!("refs/purlis/removed/{id}")),
    }
}

/// `piece` removed from the person's terminal: `purlis worktree remove --delete-branch`.
fn terminal() -> (Fixture, String, Left) {
    let f = support::plane_with_clone("api");
    let piece = "done";
    cut(&f, piece);
    let tip = commit(&f, &format!("refs/heads/{piece}")).expect("its branch");
    let now = at();
    let who = purlis_core::pieces::Who::here(None, None, None);
    let marking =
        purlis_core::prune::mark_removal(&f.plane, &folder(&f, piece), true, false, &who, now)
            .unwrap()
            .expect("recorded");
    let code = marking
        .removing(now, || {
            purlis_core::piececmd::remove(
                &f.plane,
                &f.ws,
                &f.repo,
                piece,
                false,
                true,
                purlis_core::finished::merged::Forge::none(),
                &mut |_| {},
            )
        })
        .unwrap();
    assert_eq!(code, 0);
    marking.ended(&f.plane, true, now).unwrap();
    let left = recorded(&f, piece);
    (f, tip, left)
}

/// `piece` removed by the app for a chat standing at the workspace's top.
fn brokered() -> (Fixture, String, Left) {
    let f = support::plane_with_clone("api");
    let piece = "done";
    cut(&f, piece);
    let tip = commit(&f, &format!("refs/heads/{piece}")).expect("its branch");
    let answer = gitbroker::answer(
        &f.plane,
        &Asker {
            chat: 4,
            cwd: Some(f.workspace()),
            persona: None,
            harnessed: true,
            unsandboxed: false,
            open: purlis_core::gitbroker::Open::FromAsker,
            roots_git_held: false,
            confined: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: None,
            live: None,
        },
        &GitAsk {
            chat: 4,
            workspace: f.ws.clone(),
            alive: false,
            work: GitWork::WorktreeRemove {
                repo: f.repo.clone(),
                piece: piece.to_owned(),
                delete_branch: true,
            },
        },
        &Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        at(),
    );
    assert!(matches!(answer, Answer::Said { code: 0, .. }), "{answer:?}");
    let left = recorded(&f, piece);
    (f, tip, left)
}

#[test]
fn every_removal_path_takes_the_mark_the_line_and_the_hidden_ref() {
    purlis_core::unsteered!();
    let prune = Mode::Prune {
        dry_run: false,
        keep_branches: false,
        repo: None,
    };
    let you = Mode::You {
        judge: Judge::Finished,
    };
    let paths: [(&str, RemovalPath); 5] = [
        (
            "the sweep's automatic removal",
            Box::new(|| swept(Mode::Auto)),
        ),
        ("the person's Remove", Box::new(move || swept(you.clone()))),
        ("prune", Box::new(move || swept(prune.clone()))),
        ("the terminal's remove --delete-branch", Box::new(terminal)),
        ("a chat's removal the app brokers", Box::new(brokered)),
    ];
    let mut wrong = Vec::new();
    for (path, run) in paths {
        let (f, tip, left) = run();
        let want = Left {
            steps: vec![
                StepKind::Marked,
                StepKind::GitRemoving,
                StepKind::Branch,
                StepKind::Removed,
            ],
            lines: vec![BranchFate::Deleted],
            hidden: Some(tip),
        };
        if left != want {
            wrong.push(format!("{path}: {left:?}, not {want:?}"));
        }
        if commit(&f, "refs/heads/done").is_some() {
            wrong.push(format!("{path}: its branch is still there"));
        }
        assert!(!Path::new(&f.workspace().join(".worktrees/api/done")).exists());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[cfg(unix)]
#[test]
fn every_sweep_path_moves_the_folder_through_the_trash() {
    use super::super::trash_path::{Bench, Scripted, removed_through};
    use purlis_core::sweep::Trigger;

    purlis_core::unsteered!();
    let paths = [
        (
            "the sweep's automatic removal",
            Mode::Auto,
            Trigger::ProjectOpened,
        ),
        (
            "the person's Remove",
            Mode::You {
                judge: Judge::Finished,
            },
            Trigger::You,
        ),
        (
            "prune",
            Mode::Prune {
                dry_run: false,
                keep_branches: false,
                repo: None,
            },
            Trigger::You,
        ),
    ];
    let mut wrong = Vec::new();
    for (path, mode, trigger) in paths {
        let f = support::plane_with_clone("api");
        let done = cut(&f, "done");
        let tip = commit(&f, "refs/heads/done").expect("its branch");
        let bench = Bench::new(&f, Scripted::default());
        let records = Memory::new().unwrap();
        let (_, said) = removed_through(&f, "done", mode, trigger, &records, &bench);
        let marks = marks_of(&records, "done");
        let left = Left {
            steps: kinds_of(&records, "done"),
            lines: records
                .lines()
                .iter()
                .filter(|l| l.piece == "done")
                .map(|l| l.branch)
                .collect(),
            hidden: marks
                .first()
                .and_then(|mark| commit(&f, &format!("refs/purlis/removed/{}", mark.id))),
        };
        let want = Left {
            steps: vec![
                StepKind::Marked,
                StepKind::Moved,
                StepKind::Branch,
                StepKind::Removed,
                StepKind::Deleting,
                StepKind::Deleted,
            ],
            lines: vec![BranchFate::Deleted],
            hidden: Some(tip),
        };
        if left != want {
            wrong.push(format!("{path}: {left:?}, not {want:?}: {said:?}"));
        }
        if done.exists() {
            wrong.push(format!("{path}: the folder is at its place"));
        }
        if let Some(mark) = marks.first()
            && bench.state.join("trash").join(mark.id.to_string()).exists()
        {
            wrong.push(format!("{path}: its trash entry is left"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **The terminal's remove and a chat's brokered removal leave nothing in the trash** (A4.2,
/// #8980): they stay on today's guarded removal until #8980 moves them onto the steps, so each
/// deletes its folder where it stands, `git_removing` and no `moved`, and its app state's trash
/// holds no entry that nothing would empty.
#[test]
fn the_terminal_remove_and_a_chat_s_removal_leave_nothing_in_the_trash() {
    purlis_core::unsteered!();
    let paths: [(&str, RemovalPath); 2] = [
        ("the terminal's remove --delete-branch", Box::new(terminal)),
        ("a chat's removal the app brokers", Box::new(brokered)),
    ];
    for (path, run) in paths {
        let (f, _, left) = run();
        assert!(
            left.steps.contains(&StepKind::GitRemoving),
            "{path}: {left:?}"
        );
        assert!(!left.steps.contains(&StepKind::Moved), "{path}: {left:?}");
        let state = purlis_core::appstate::dir(&f.plane).expect("the state");
        let project = purlis_core::names::state(&f.plane);
        for trash in [state.join("trash"), project.join("trash")] {
            let entries: Vec<_> = std::fs::read_dir(&trash)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name())
                .filter(|name| ulid::Ulid::from_string(&name.to_string_lossy()).is_ok())
                .collect();
            assert!(
                entries.is_empty(),
                "{path}: {} holds {entries:?}",
                trash.display()
            );
        }
    }
}
