// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Being removed refuses a chat's git** (A2.3, R-523, R-128, D12.2): the app's answer to the
//! plain-git guard's ask about a listed write in a folder being removed is `BEING_REMOVED`,
//! with the chat's sentence naming the folder, which the guard refuses on; a shell tab, the
//! person's own, is never held. The guard is not a wall: a write it never saw, made before the
//! removal judges the folder in place, is caught there, and the mark ends `released` with the
//! folder and its commit where they were (steps 9 and 11 take this over at A3b). Through the
//! trash (A3b.2, R-523's later part), a commit it never saw between the judge and the move makes
//! step 11's M1 differ, and the folder goes back with its commit.

use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{self, Answer, ClaimAct, GitAsk, GitWork};
use purlis_core::pieces::Who;
use purlis_core::repocmd::Say;
use purlis_core::sweep::{self, BeingRemoved, StepKind};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, git};
use super::super::swept_with;
use super::{Hooked, cut, every, folder, kinds_in, live, marks_in, project_state, you};

/// Chat 3, asking from its own harness (`harnessed`) or a shell tab.
fn chat_3(harnessed: bool) -> Asker {
    Asker {
        chat: 3,
        cwd: None,
        persona: None,
        harnessed,
        unsandboxed: true,
        roots_git_held: false,
        policy: None,
        decided_as: purlis_core::policy::decide::ChatFacts {
            workspace: None,
            persona: None,
            sandboxed: false,
            level: None,
            attended: true,
            harness_mode: None,
        },
        unreadable: Vec::new(),
        config: None,
        id: Some("01ASKING".to_owned()),
        live: Some(vec![live("01ASKING", 3)]),
        open: purlis_core::gitbroker::Open::FromAsker,
    }
}

#[test]
fn being_removed_refuses_a_chat_s_git() {
    purlis_core::unsteered!();
    let _unmounted = sweep::view_mounted_for_a_test(false);
    let f = support::plane_with_clone("api");
    cut(&f, "done");
    let _state = project_state(&f);
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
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
    let asked = |asker: &Asker, act| {
        gitbroker::answer(
            &f.plane,
            asker,
            &GitAsk {
                chat: 0,
                workspace: f.ws.clone(),
                alive: false,
                work: GitWork::WorktreeClaim {
                    repo: f.repo.clone(),
                    piece: "done".to_owned(),
                    act,
                    amend: false,
                    skip_hooks: false,
                },
            },
            &Isolated::default(),
            now,
        )
    };
    let sentence = BeingRemoved {
        folder: folder(&f, "done"),
    }
    .refusal();
    for act in [ClaimAct::Commit, ClaimAct::Update, ClaimAct::Push] {
        assert_eq!(
            asked(&chat_3(true), act),
            Answer::Said {
                lines: vec![Say::Fail(sentence.clone().into())],
                code: hookwire::BEING_REMOVED,
            },
            "{act:?}"
        );
        // A shell tab is the person's own: never held.
        assert_eq!(
            asked(&chat_3(false), act),
            Answer::Said {
                lines: Vec::new(),
                code: 0
            },
            "{act:?}"
        );
    }
    marking.ended(&f.plane, false, now).unwrap();
}

#[test]
fn a_write_the_guard_never_saw_before_the_judge_releases_the_mark() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "done");
    let (_state, records) = project_state(&f);
    // Marked and confirmed, the chat's own git commits there unseen: no app answered its guard.
    let on = |kind: StepKind, mark: &sweep::Mark| {
        if kind == StepKind::GitRemoving && mark.folder.piece == "done" {
            std::fs::write(path.join("README.md"), "unseen\n").unwrap();
            git(&path, &["commit", "-q", "-a", "-m", "unseen"]);
        }
    };
    let hooked = Hooked {
        inner: &records,
        on: &on,
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &hooked, &|| {
        purlis_core::dispatchplace::OpenChats::nobody()
    });
    assert!(swept.removed.is_empty(), "{said:?}");
    assert!(path.is_dir(), "{said:?}");
    let marks = marks_in(&records, "done");
    assert_eq!(marks.len(), 1, "{said:?}");
    assert_eq!(
        kinds_in(&records, marks[0]),
        [StepKind::Marked, StepKind::GitRemoving, StepKind::Released],
        "{said:?}"
    );
    let log = git(&path, &["log", "-1", "--format=%s"]);
    assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "unseen");
}

#[cfg(unix)]
#[test]
fn an_unseen_commit_between_the_judge_and_the_move_sends_the_folder_back() {
    use super::super::trash_path::{Bench, Scripted, kinds_of, removed_by_you};

    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "done");
    let rename = Scripted::default().before(|at| {
        std::fs::write(at.join("README.md"), "unseen\n").unwrap();
        git(at, &["commit", "-q", "-a", "-m", "unseen"]);
    });
    let bench = Bench::new(&f, rename);
    let records = sweep::Memory::new().unwrap();

    let (swept, said) = removed_by_you(&f, "done", &records, &bench);

    assert!(swept.removed.is_empty(), "{said:?} {swept:?}");
    assert!(swept.failed.is_empty(), "{said:?} {swept:?}");
    assert_eq!(bench.rename.tried(), (1, 1), "moved, and back: {said:?}");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{said:?}"
    );
    assert_eq!(
        std::fs::read_to_string(path.join("README.md")).unwrap(),
        "unseen\n"
    );
    let subject = git(&path, &["log", "-1", "--format=%s"]);
    assert_eq!(String::from_utf8_lossy(&subject.stdout).trim(), "unseen");
}
