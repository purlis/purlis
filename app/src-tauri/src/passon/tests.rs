// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// When each test's question is asked, in seconds.
const NOW: i64 = 5_000;
/// Ten minutes, in seconds.
const TEN: i64 = 600;

/// A task chat 3 asks for as a chat does, to its own persona.
fn a_task(name: &str) -> Wanted {
    Wanted {
        chat: 3,
        to: None,
        name: name.to_owned(),
        brief: format!("# {name}"),
        profile: None,
        place: None,
        by: purlis_core::dispatchdecision::By::Chat,
        moved: None,
        long: false,
        runs_on: None,
        start: None,
        lapsed: false,
    }
}

/// The names of the tasks waiting on root 3's question, at `now`.
fn names(pass_on: &PassOn, now: i64) -> Vec<String> {
    pass_on.shown(None, now)[0]
        .waiting
        .iter()
        .map(|one| one.name.clone())
        .collect()
}

/// The numbers of the tasks waiting on root 3's question, at `now`: what an answer names back.
fn ids(pass_on: &PassOn, now: i64) -> Vec<u32> {
    pass_on.shown(None, now)[0]
        .waiting
        .iter()
        .map(|one| one.id)
        .collect()
}

/// Chat 3, a root running as steward.
fn a_root() -> PassOn {
    let pass_on = PassOn::default();
    pass_on.person_started(3, Some("steward"));
    pass_on
}

#[test]
fn a_chat_the_person_started_without_the_sandbox_is_a_root_and_a_task_that_inherited_it_is_not() {
    let pass_on = a_root();
    assert_eq!(pass_on.standing(3), Standing::Root);

    pass_on.inherits(7, 3);
    // Its start was the person's opt-out too, by the root's answer: still never a root.
    pass_on.person_started(7, Some("steward"));
    assert_eq!(pass_on.standing(7), Standing::Inherited { root: 3 });
    assert_eq!(pass_on.standing(9), Standing::Neither);
}

#[test]
fn a_chat_on_no_persona_is_no_root() {
    let pass_on = PassOn::default();
    pass_on.person_started(4, None);
    assert_eq!(pass_on.standing(4), Standing::Neither);
}

#[test]
fn the_roots_run_ending_ends_its_answer_and_its_tasks_pass_nothing_on() {
    for ends in ["restart", "hibernation", "close"] {
        let pass_on = a_root();
        pass_on.inherits(7, 3);
        assert!(pass_on.wait(3, &a_task("tidy up"), "tidy up", NOW));
        pass_on
            .answered(3, Answer::Run, &ids(&pass_on, NOW), NOW)
            .expect("answered");

        // Each way a run ends reaches the same place: `Chats` calls it for each.
        pass_on.ended(3);

        assert_eq!(pass_on.standing(3), Standing::Neither, "{ends}");
        assert_eq!(pass_on.question(3), None, "{ends}");
        assert_eq!(
            pass_on.standing(7),
            Standing::Neither,
            "{ends}: its task's chain is broken"
        );
        // A new run of the same chat, under a new number, starts with no answer.
        pass_on.person_started(11, Some("steward"));
        assert_eq!(pass_on.question(11), None, "{ends}");
    }
}

#[test]
fn an_app_restart_holds_no_answer() {
    // Nothing is written: a new app's state is empty, whatever the last one held.
    let before = a_root();
    assert!(before.wait(3, &a_task("tidy up"), "tidy up", NOW));
    let after = PassOn::default();
    assert_eq!(after.standing(3), Standing::Neither);
    assert!(after.shown(None, NOW).is_empty());
}

#[test]
fn one_question_names_every_waiting_task_and_a_task_that_joins_is_listed_after() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("measure the fetch"), "measure the fetch", NOW));
    assert!(pass_on.wait(3, &a_task("read the CI log"), "read the CI log", NOW + 4));
    let shown = pass_on.shown(None, NOW + 5);
    assert_eq!(
        shown,
        vec![PassOnShown {
            session: 3,
            name: String::new(),
            persona: "steward".to_owned(),
            state: PassOnState::Asked,
            waiting: vec![
                WaitingShown {
                    id: 0,
                    name: "measure the fetch".to_owned(),
                    brief: "# measure the fetch".to_owned(),
                },
                WaitingShown {
                    id: 1,
                    name: "read the CI log".to_owned(),
                    brief: "# read the CI log".to_owned(),
                },
            ],
            held: None,
        }]
    );
    // Asked once: the second did not move when it was asked.
    assert_eq!(pass_on.question(3).map(|q| q.asked_at), Some(NOW));
}

#[test]
fn an_answer_to_a_list_the_person_did_not_read_changes_nothing() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    assert!(pass_on.wait(3, &a_task("two"), "two", NOW + 1));
    let first = ids(&pass_on, NOW + 2)[..1].to_vec();
    let refused = pass_on.answered(3, Answer::Run, &first, NOW + 2);
    assert!(refused.is_err());
    assert_eq!(pass_on.question(3).and_then(|q| q.answer), None);
}

#[test]
fn an_answer_lets_its_waiting_tasks_go_once_each() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    assert!(pass_on.due(NOW + 1).is_empty(), "unanswered, it waits");
    pass_on
        .answered(3, Answer::Keep, &ids(&pass_on, NOW + 2), NOW + 2)
        .expect("answered");
    let due = pass_on.due(NOW + 3);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].name, "one");
    assert!(pass_on.due(NOW + 4).is_empty(), "once");
    assert_eq!(pass_on.shown(None, NOW + 4)[0].state, PassOnState::Kept);
}

#[test]
fn unanswered_for_ten_minutes_its_tasks_are_let_go_and_the_question_stays() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    assert!(pass_on.due(NOW + TEN - 1).is_empty());
    assert_eq!(pass_on.due(NOW + TEN).len(), 1);
    let shown = pass_on.shown(None, NOW + TEN);
    assert_eq!(shown[0].state, PassOnState::Lapsed);
    assert!(shown[0].waiting.is_empty());
    // And it is still answered, for the tasks after it.
    pass_on
        .answered(3, Answer::Run, &[], NOW + TEN + 30)
        .expect("answered");
    assert_eq!(
        pass_on.shown(None, NOW + TEN + 30)[0].state,
        PassOnState::Run
    );
}

#[test]
fn a_root_whose_run_ends_while_tasks_wait_lets_them_be_decided_again() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    pass_on.ended(3);
    assert_eq!(pass_on.due(NOW).len(), 1);
    assert!(
        !pass_on.wait(3, &a_task("two"), "two", NOW),
        "no question waits on a root that ended"
    );
}

#[test]
fn a_root_is_offered_its_menu_row_before_any_task_asks() {
    let pass_on = a_root();
    assert_eq!(pass_on.shown(None, NOW)[0].state, PassOnState::NotAsked);
    pass_on
        .answered(3, Answer::Run, &[], NOW)
        .expect("answered from its menu");
    assert_eq!(
        pass_on.question(3).and_then(|q| q.answer),
        Some(Answer::Run)
    );
}

#[test]
fn a_policy_that_keeps_every_task_sandboxed_is_said_on_every_root() {
    let pass_on = a_root();
    let shown = pass_on.shown(Some("Your organisation keeps every chat sandboxed."), NOW);
    assert_eq!(
        shown[0].held.as_deref(),
        Some("Your organisation keeps every chat sandboxed.")
    );
}

#[test]
fn a_task_asked_for_again_waits_once_and_a_question_holds_at_most_its_bound() {
    let pass_on = a_root();
    let mut tidy = a_task("tidy up");
    tidy.start = Some("token-1".to_owned());
    assert!(pass_on.wait(3, &tidy, "tidy up", NOW));
    assert!(
        pass_on.wait(3, &tidy, "tidy up", NOW + 1),
        "asked again: still waits"
    );
    assert_eq!(names(&pass_on, NOW + 1), vec!["tidy up".to_owned()]);

    for n in 1..passon::MOST_WAITING {
        let name = format!("task {n}");
        assert!(pass_on.wait(3, &a_task(&name), &name, NOW + 2), "{n}");
    }
    assert!(
        !pass_on.wait(3, &a_task("one too many"), "one too many", NOW + 3),
        "not held: it starts sandboxed"
    );
    assert_eq!(
        pass_on.shown(None, NOW + 3)[0].waiting.len(),
        passon::MOST_WAITING
    );
}

#[test]
fn a_task_let_go_by_a_lapse_carries_it_and_a_task_let_go_by_an_answer_does_not() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let due = pass_on.due(NOW + TEN);
    assert_eq!(due.len(), 1);
    assert!(
        due[0].lapsed,
        "it starts sandboxed, whatever is answered before it starts"
    );

    // Run, pressed while it is still being started: the next task is let go by the answer.
    pass_on
        .answered(3, Answer::Run, &[], NOW + TEN + 1)
        .expect("answered");
    let other = PassOn::default();
    other.person_started(3, Some("steward"));
    assert!(other.wait(3, &a_task("two"), "two", NOW));
    other
        .answered(3, Answer::Run, &ids(&other, NOW + 1), NOW + 1)
        .expect("answered");
    let due = other.due(NOW + 2);
    assert_eq!(due.len(), 1);
    assert!(!due[0].lapsed);
}

#[test]
fn the_persona_a_root_started_as_is_held_for_its_run() {
    let pass_on = a_root();
    assert_eq!(pass_on.root_persona(3).as_deref(), Some("steward"));
    assert_eq!(pass_on.root_persona(9), None);
    pass_on.ended(3);
    assert_eq!(pass_on.root_persona(3), None);
}

#[test]
fn a_test_stands_in_for_the_clock() {
    let pass_on = a_root();
    pass_on.clock_at(Some(NOW));
    assert_eq!(pass_on.now(), NOW);
    pass_on.clock_at(None);
    assert!(pass_on.now() > NOW);
}

#[test]
fn a_task_of_the_same_name_with_another_brief_waits_as_a_task_of_its_own() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("tidy up"), "tidy up", NOW));
    let mut other = a_task("tidy up");
    other.brief = "# tidy up the docs, not the code".to_owned();
    assert!(pass_on.wait(3, &other, "tidy up", NOW + 1));
    let shown = pass_on.shown(None, NOW + 1);
    assert_eq!(
        names(&pass_on, NOW + 1),
        vec!["tidy up".to_owned(), "tidy up".to_owned()],
        "both listed, neither dropped"
    );
    // And told apart, by the start of each brief (#9842).
    let briefs: Vec<&str> = shown[0]
        .waiting
        .iter()
        .map(|one| one.brief.as_str())
        .collect();
    assert_eq!(briefs, ["# tidy up", "# tidy up the docs, not the code"]);
    pass_on
        .answered(3, Answer::Keep, &ids(&pass_on, NOW + 2), NOW + 2)
        .expect("answered");
    let briefs: Vec<String> = pass_on
        .due(NOW + 3)
        .into_iter()
        .map(|one| one.brief)
        .collect();
    assert_eq!(briefs, ["# tidy up", "# tidy up the docs, not the code"]);
}

// ---- #9842 ------------------------------------------------------------------------------------

#[test]
fn a_task_that_inherited_leaves_with_its_root_so_a_later_run_under_its_number_is_its_own() {
    let pass_on = a_root();
    pass_on.inherits(7, 3);
    pass_on.ended(3);
    // Chat 7's number started again, by the person, without the sandbox: a root of its own, and
    // no longer a task of a root that ended.
    pass_on.person_started(7, Some("steward"));
    assert_eq!(pass_on.standing(7), Standing::Root);
}

#[test]
fn a_policy_seen_forgets_every_answer_so_lifting_it_asks_again() {
    let pass_on = a_root();
    pass_on
        .answered(3, Answer::Run, &[], NOW)
        .expect("answered");
    pass_on.policy_holds();
    assert_eq!(pass_on.question(3), None, "lifted, it asks again");
}

#[test]
fn a_policy_seen_while_tasks_wait_keeps_their_question_asked_so_it_lapses() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    pass_on
        .answered(3, Answer::Run, &ids(&pass_on, NOW + 1), NOW + 1)
        .expect("answered");
    // Answered, and not settled yet, when the policy is seen.
    pass_on.policy_holds();
    assert_eq!(
        pass_on.question(3),
        Some(Question {
            asked_at: NOW,
            answer: None
        })
    );
    assert!(pass_on.due(NOW + 2).is_empty(), "no answer lets it go");
    assert_eq!(pass_on.due(NOW + TEN).len(), 1, "its lapse does");
}

#[test]
fn an_answer_refused_for_a_changed_list_writes_no_audit() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let mut audited = false;
    let refused = pass_on.answered_audited(3, Answer::Run, &[], NOW + 1, |_, _| {
        audited = true;
        Ok(())
    });
    assert!(refused.is_err());
    assert!(!audited, "audited only once accepted");
}

#[test]
fn an_answer_whose_audit_is_refused_is_not_kept() {
    let pass_on = a_root();
    let refused = pass_on.answered_audited(3, Answer::Run, &[], NOW, |persona, waiting| {
        assert_eq!((persona, waiting), ("steward", 0));
        Err("the event log refused it".to_owned())
    });
    assert!(refused.is_err());
    assert_eq!(pass_on.question(3), None);
}

#[test]
fn the_tasks_a_chat_waits_on_are_listed_for_it_alone() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let mut other = a_task("two");
    other.chat = 8;
    pass_on.inherits(8, 3);
    assert!(pass_on.wait(3, &other, "two", NOW + 1));
    assert_eq!(
        pass_on.waiting_of(3),
        vec![TaskOnTheQuestion {
            // The first task to wait in this app, so its number is 0 (#9940).
            id: 0,
            name: "one".to_owned(),
            persona: None,
            root: 3,
        }]
    );
    assert_eq!(pass_on.waiting_of(8).len(), 1);
    assert!(pass_on.waiting_of(9).is_empty());
}

#[test]
fn a_project_with_no_root_has_none() {
    assert!(PassOn::default().no_roots());
    assert!(!a_root().no_roots());
}

#[test]
fn a_passed_on_start_names_its_root_and_the_chat_that_asked_for_it() {
    assert_eq!(
        passed_on_reason(3, 7),
        "passed on from chat 3 by your answer to its question, asked for by chat 7"
    );
}

// ---- the review of #9936 ----------------------------------------------------------------------

#[test]
fn an_answers_audit_runs_with_the_lock_free_so_reading_the_question_meanwhile_does_not_wait() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let seen = ids(&pass_on, NOW);

    // Under the lock, this read would never return: the lock is not reentrant.
    pass_on
        .answered_audited(3, Answer::Keep, &seen, NOW + 1, |_, _| {
            assert!(!pass_on.no_roots(), "read while the audit is written");
            Ok(())
        })
        .expect("kept");

    assert_eq!(
        pass_on.question(3).and_then(|question| question.answer),
        Some(Answer::Keep)
    );
}

#[test]
fn a_task_that_joins_while_the_audit_is_written_refuses_the_answer_and_keeps_nothing() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let seen = ids(&pass_on, NOW);

    let refused = pass_on.answered_audited(3, Answer::Run, &seen, NOW + 1, |_, _| {
        assert!(pass_on.wait(3, &a_task("two"), "two", NOW + 1));
        Ok(())
    });

    assert_eq!(refused, Err(changed()));
    assert_eq!(
        pass_on.question(3).and_then(|question| question.answer),
        None,
        "the list it answered for is not the list now"
    );
}

#[test]
fn a_task_the_person_cancels_never_starts_and_the_others_still_wait() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    assert!(pass_on.wait(3, &a_task("two"), "two", NOW));
    let before = ids(&pass_on, NOW);

    let gone = pass_on.cancelled(3, before[0], NOW + 1).expect("cancelled");

    assert_eq!(gone.name, "one");
    assert_eq!(names(&pass_on, NOW + 1), ["two"]);
    assert_eq!(
        pass_on.answered(3, Answer::Run, &before, NOW + 2),
        Err(changed()),
        "an answer to the list as it was is refused"
    );
    assert_eq!(
        pass_on
            .cancelled(3, before[0], NOW + 2)
            .map(|wanted| wanted.name),
        Err(not_waiting()),
        "once"
    );
    assert!(pass_on.due(NOW + TEN).iter().all(|one| one.name != "one"));
}

#[test]
fn cancelling_the_last_task_of_an_unanswered_question_asks_the_next_task_afresh() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let id = ids(&pass_on, NOW)[0];

    pass_on.cancelled(3, id, NOW + 1).expect("cancelled");

    assert_eq!(pass_on.question(3), None, "nothing waits, nothing is asked");
    assert_eq!(pass_on.shown(None, NOW + 1)[0].state, PassOnState::NotAsked);
}

#[test]
fn a_chat_that_cancels_its_task_and_dispatches_again_never_moves_the_lapse_on() {
    // #9983, the steward's ruling: the lapse counts from the question's first task.
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let id = ids(&pass_on, NOW)[0];
    pass_on
        .cancelled_by_its_chat(3, 3, id, NOW + TEN - 60)
        .expect("its own task");
    assert_eq!(pass_on.question(3), None, "nothing waits, nothing is asked");

    assert!(pass_on.wait(3, &a_task("two"), "two", NOW + TEN - 30));

    assert_eq!(
        pass_on.asked_since(3),
        Some(NOW),
        "asked from its first task"
    );
    assert!(pass_on.due(NOW + TEN - 1).is_empty());
    let due = pass_on.due(NOW + TEN);
    assert_eq!(due.len(), 1, "let go at the first task's lapse");
    assert_eq!(due[0].name, "two");
    assert!(due[0].lapsed, "and it starts sandboxed");
}

#[test]
fn a_task_asked_after_the_person_cancels_the_last_one_waits_only_until_the_first_lapse() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    let id = ids(&pass_on, NOW)[0];
    pass_on.cancelled(3, id, NOW + 1).expect("cancelled");

    assert!(
        !pass_on.wait(3, &a_task("two"), "two", NOW + TEN + 5),
        "not held even until the next settle: it starts sandboxed now"
    );

    assert_eq!(
        pass_on.shown(None, NOW + TEN + 5)[0].state,
        PassOnState::Lapsed,
        "nobody answered within ten minutes of the first task"
    );
    assert!(
        ids(&pass_on, NOW + TEN + 5).is_empty(),
        "no task to press Run on"
    );
    assert!(pass_on.due(NOW + TEN + 5).is_empty());
    assert!(
        !pass_on.wait(3, &a_task("three"), "three", NOW + TEN + 60),
        "nor a later one"
    );
}

#[test]
fn after_a_policy_lifts_the_next_task_is_asked_from_the_first_task_and_so_starts_sandboxed() {
    // #9983 as ruled: a policy forgets the answer, never when the question was first asked, so
    // a lift an hour on asks nobody again, and fails closed until the person restarts the root.
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    pass_on
        .answered(3, Answer::Run, &ids(&pass_on, NOW + 1), NOW + 1)
        .expect("answered");
    assert_eq!(pass_on.due(NOW + 2).len(), 1, "it runs as answered");
    pass_on.policy_holds();
    assert_eq!(pass_on.question(3), None, "the answer is forgotten");

    assert!(
        !pass_on.wait(3, &a_task("two"), "two", NOW + 3600),
        "asked from the first task, so lapsed: it starts sandboxed"
    );
    assert_eq!(pass_on.asked_since(3), Some(NOW));
    assert_eq!(
        pass_on.shown(None, NOW + 3600)[0].state,
        PassOnState::Lapsed
    );
}
