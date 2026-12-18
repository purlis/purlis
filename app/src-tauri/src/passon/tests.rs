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
            .answered(3, Answer::Run, &["tidy up".to_owned()], NOW)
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
            waiting: vec!["measure the fetch".to_owned(), "read the CI log".to_owned()],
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
    let refused = pass_on.answered(3, Answer::Run, &["one".to_owned()], NOW + 2);
    assert!(refused.is_err());
    assert_eq!(pass_on.question(3).and_then(|q| q.answer), None);
}

#[test]
fn an_answer_lets_its_waiting_tasks_go_once_each() {
    let pass_on = a_root();
    assert!(pass_on.wait(3, &a_task("one"), "one", NOW));
    assert!(pass_on.due(NOW + 1).is_empty(), "unanswered, it waits");
    pass_on
        .answered(3, Answer::Keep, &["one".to_owned()], NOW + 2)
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
    assert_eq!(
        pass_on.shown(None, NOW + 1)[0].waiting,
        vec!["tidy up".to_owned()]
    );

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
        .answered(3, Answer::Run, &["two".to_owned()], NOW + 1)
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
    assert_eq!(
        pass_on.shown(None, NOW + 1)[0].waiting,
        vec!["tidy up".to_owned(), "tidy up".to_owned()],
        "both listed, neither dropped"
    );
    pass_on
        .answered(
            3,
            Answer::Keep,
            &["tidy up".to_owned(), "tidy up".to_owned()],
            NOW + 2,
        )
        .expect("answered");
    let briefs: Vec<String> = pass_on
        .due(NOW + 3)
        .into_iter()
        .map(|one| one.brief)
        .collect();
    assert_eq!(briefs, ["# tidy up", "# tidy up the docs, not the code"]);
}
