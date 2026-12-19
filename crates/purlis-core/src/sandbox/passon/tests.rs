// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// The root: chat 3, which the person restarted without the sandbox, running as steward.
const ROOT: u32 = 3;
/// When each test's question was asked, in seconds.
const ASKED: i64 = 1_000;

/// A dispatch of a steward task by chat 3, the root, with nothing in its way.
fn from_the_root() -> Dispatch<'static> {
    Dispatch {
        asker: ROOT,
        by_a_chat: true,
        task: true,
        runs_unsandboxed: true,
        standing: Standing::Root,
        asking_as: Some("steward"),
        to: Some("steward"),
        root_persona: Some("steward"),
        on_a_pool: false,
        held_by_policy: false,
    }
}

fn asked(answer: Option<Answer>) -> Option<Question> {
    Some(Question {
        asked_at: ASKED,
        answer,
    })
}

#[test]
fn a_roots_first_task_of_its_own_persona_waits_for_the_person() {
    assert_eq!(
        verdict(&from_the_root(), None, ASKED),
        Verdict::Waits { root: ROOT }
    );
    assert_eq!(
        verdict(&from_the_root(), asked(None), ASKED + 1),
        Verdict::Waits { root: ROOT }
    );
}

#[test]
fn a_yes_starts_the_roots_tasks_of_its_persona_without_the_sandbox() {
    assert_eq!(
        verdict(&from_the_root(), asked(Some(Answer::Run)), ASKED + 5),
        Verdict::Unsandboxed { root: ROOT }
    );
}

#[test]
fn keep_them_sandboxed_starts_them_sandboxed() {
    assert_eq!(
        verdict(&from_the_root(), asked(Some(Answer::Keep)), ASKED + 5),
        Verdict::Sandboxed(Why::KeptSandboxed)
    );
}

#[test]
fn unanswered_for_ten_minutes_the_tasks_start_sandboxed_and_no_later_one_waits() {
    let ten = i64::try_from(WAITS_FOR.as_secs()).expect("seconds");
    assert_eq!(
        verdict(&from_the_root(), asked(None), ASKED + ten - 1),
        Verdict::Waits { root: ROOT }
    );
    assert_eq!(
        verdict(&from_the_root(), asked(None), ASKED + ten),
        Verdict::Sandboxed(Why::Unanswered)
    );
    assert!(
        Question {
            asked_at: ASKED,
            answer: None
        }
        .lapsed(ASKED + ten)
    );
    // An answer after it applies to the tasks started after it.
    assert_eq!(
        verdict(&from_the_root(), asked(Some(Answer::Run)), ASKED + ten + 60),
        Verdict::Unsandboxed { root: ROOT }
    );
}

#[test]
fn a_task_that_inherited_it_passes_it_on_by_its_roots_answer() {
    let below = Dispatch {
        asker: 7,
        standing: Standing::Inherited { root: ROOT },
        ..from_the_root()
    };
    assert_eq!(
        verdict(&below, asked(Some(Answer::Run)), ASKED),
        Verdict::Unsandboxed { root: ROOT }
    );
    // Its root changed it since: tasks started after start sandboxed.
    assert_eq!(
        verdict(&below, asked(Some(Answer::Keep)), ASKED),
        Verdict::Sandboxed(Why::KeptSandboxed)
    );
}

#[test]
fn the_chain_breaks_at_the_first_sandboxed_chat_and_never_resumes_below_it() {
    // A sandboxed devops task that dispatches a steward task.
    let devops = Dispatch {
        asker: 8,
        runs_unsandboxed: false,
        standing: Standing::Neither,
        asking_as: Some("devops"),
        ..from_the_root()
    };
    assert_eq!(
        verdict(&devops, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    // A steward task started sandboxed before the answer.
    let before = Dispatch {
        asker: 9,
        runs_unsandboxed: false,
        standing: Standing::Neither,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&before, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    // Even a record that names a root is not read past a sandboxed run.
    let held = Dispatch {
        runs_unsandboxed: false,
        standing: Standing::Inherited { root: ROOT },
        ..from_the_root()
    };
    assert_eq!(
        verdict(&held, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
}

#[test]
fn a_task_as_another_persona_starts_sandboxed_and_is_never_asked_about() {
    let devops = Dispatch {
        to: Some("devops"),
        ..from_the_root()
    };
    assert_eq!(
        verdict(&devops, None, ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    let nobody = Dispatch {
        asking_as: None,
        to: None,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&nobody, None, ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
}

#[test]
fn a_chat_without_the_sandbox_for_another_reason_is_no_root() {
    let your_level = Dispatch {
        standing: Standing::Neither,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&your_level, None, ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
}

#[test]
fn only_a_task_a_chat_asks_for_is_passed_it() {
    let handoff = Dispatch {
        task: false,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&handoff, None, ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    let the_persons = Dispatch {
        by_a_chat: false,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&the_persons, None, ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
}

#[test]
fn a_task_on_a_pool_is_never_asked_about_and_starts_sandboxed() {
    let pool = Dispatch {
        on_a_pool: true,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&pool, None, ASKED),
        Verdict::Sandboxed(Why::OnAPool)
    );
    assert_eq!(
        verdict(&pool, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::OnAPool)
    );
}

#[test]
fn under_a_policy_that_holds_the_sandbox_there_is_no_ask_and_a_later_one_wins() {
    let held = Dispatch {
        held_by_policy: true,
        ..from_the_root()
    };
    assert_eq!(verdict(&held, None, ASKED), Verdict::Sandboxed(Why::Policy));
    // A policy that tightened after the answer.
    assert_eq!(
        verdict(&held, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::Policy)
    );
}

#[test]
fn every_verdict_but_a_wait_says_whether_its_root_was_asked() {
    assert!(Why::KeptSandboxed.answered());
    assert!(Why::Unanswered.answered());
    assert!(!Why::NotPassedOn.answered());
    assert!(!Why::OnAPool.answered());
    assert!(!Why::Policy.answered());
}

/// A project with `manifest` after its schema line.
fn project(manifest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a project");
    std::fs::write(
        dir.path().join("charter.toml"),
        format!("schema = 1\n{manifest}"),
    )
    .expect("charter.toml");
    dir
}

#[test]
fn a_project_whose_policy_keeps_every_chat_sandboxed_holds_the_pass_on_and_says_why() {
    let never = project("[sandbox]\nmode = \"on\"\npolicy = \"never\"\n");
    let locks = super::super::policy::Locks::of(never.path());
    let why = held_by_policy(never.path(), &locks).expect("held");
    assert!(!why.is_empty());

    let open = project("[sandbox]\nmode = \"on\"\n");
    let locks = super::super::policy::Locks::of(open.path());
    assert_eq!(held_by_policy(open.path(), &locks), None);
}

#[test]
fn a_strict_policy_holds_the_pass_on() {
    let strict = project("[sandbox]\nmode = \"on\"\n[policy]\ntemplate = \"strict\"\n");
    let made = crate::testgit::run(strict.path(), &["init", "-q"]);
    assert!(made.ok(), "{made:?}");
    crate::testgit::run(strict.path(), &["add", "charter.toml"]);
    let committed = crate::testgit::run(
        strict.path(),
        &[
            "-c",
            "user.name=A teammate",
            "-c",
            "user.email=someone@example.invalid",
            "commit",
            "-q",
            "-m",
            "strict",
        ],
    );
    assert!(committed.ok(), "{committed:?}");
    let locks = super::super::policy::Locks::of(strict.path());
    assert!(held_by_policy(strict.path(), &locks).is_some());
}

#[test]
fn a_question_lists_its_tasks_once_each_and_says_when_it_last_changed() {
    let mut waiting = Waiting::default();
    assert!(waiting.join(11, "measure the fetch", ASKED));
    assert!(waiting.join(12, "read the CI log", ASKED + 2));
    // The same task asked again is not listed twice, and the list did not change.
    assert!(!waiting.join(11, "measure the fetch", ASKED + 3));
    assert_eq!(
        waiting.names(),
        vec!["measure the fetch".to_owned(), "read the CI log".to_owned()]
    );
    assert_eq!(waiting.changed_at(), Some(ASKED + 2));
    assert_eq!(waiting.take(), vec![11, 12]);
    assert!(waiting.names().is_empty());
}

#[test]
fn a_task_is_passed_it_only_as_the_persona_its_root_ran_as_at_its_start() {
    // The project's default persona changed under a root that names none: the asking chat and
    // the task now both read as devops, but the root started, and was answered, as steward.
    let moved = Dispatch {
        asking_as: Some("devops"),
        to: Some("devops"),
        ..from_the_root()
    };
    assert_eq!(
        verdict(&moved, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    let unknown = Dispatch {
        root_persona: None,
        ..from_the_root()
    };
    assert_eq!(
        verdict(&unknown, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
    // Below a root too.
    let below = Dispatch {
        asker: 7,
        standing: Standing::Inherited { root: ROOT },
        asking_as: Some("devops"),
        to: Some("devops"),
        ..from_the_root()
    };
    assert_eq!(
        verdict(&below, asked(Some(Answer::Run)), ASKED),
        Verdict::Sandboxed(Why::NotPassedOn)
    );
}

#[test]
fn a_question_names_at_most_its_bound_of_tasks() {
    let mut waiting = Waiting::default();
    for id in 0..u32::try_from(MOST_WAITING).unwrap() {
        assert!(!waiting.is_full(), "{id}");
        assert!(waiting.join(id, &format!("task {id}"), ASKED));
    }
    assert!(waiting.is_full());
    assert!(!waiting.join(999, "one too many", ASKED), "not listed");
    assert_eq!(waiting.names().len(), MOST_WAITING);
}

#[test]
fn a_task_the_person_cancels_leaves_the_question_and_the_others_keep_their_order() {
    let mut waiting = Waiting::default();
    waiting.join(1, "tidy", 10);
    waiting.join(2, "docs", 11);
    waiting.join(3, "tests", 12);

    assert!(waiting.remove(2, 20));

    assert_eq!(waiting.ids(), [1, 3]);
    assert_eq!(waiting.names(), ["tidy", "tests"]);
    assert_eq!(
        waiting.changed_at(),
        Some(20),
        "the list changed when it left"
    );
    assert!(!waiting.remove(2, 30), "a task that waits no longer");
    assert_eq!(waiting.changed_at(), Some(20), "nothing changed");
}
