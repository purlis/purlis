// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What Usage data is told was used today** (#10711), where it happens: what the person did, which
//! makes a day active, told apart from what only an agent did.

use super::*;

use purlis_core::usagedata::{Agent, Fact, Feature, Used, used};

/// The facts told, but for the milestones.
#[derive(Default, Clone)]
struct Told(Arc<Mutex<Vec<Fact>>>);

impl Told {
    fn telling(&self, planes: Planes) -> Planes {
        let told = Arc::clone(&self.0);
        planes.telling_usage_data(Arc::new(move |fact| {
            if !matches!(fact, Fact::Milestone { .. }) {
                told.lock().expect("told").push(fact);
            }
        }))
    }

    /// What was told since this was last asked.
    fn take(&self) -> Vec<Fact> {
        std::mem::take(&mut *self.0.lock().expect("told"))
    }
}

const CODEX: Fact = Fact::Used(Used::Agent(Agent::Codex));

#[test]
fn a_chat_the_person_starts_and_each_line_they_send_it_are_their_use_of_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    let chat = used(Feature::Chats, &the_id_of(&held, session));
    assert_eq!(told.take(), [Fact::PersonActed, CODEX, chat]);

    held.operator_input(session, b"hi").expect("sent");
    held.operator_input(session, b"\x1b[12;1R").expect("sent");
    assert_eq!(
        told.take(),
        [],
        "a key that sends nothing, and the terminal"
    );

    held.operator_input(session, b"\r").expect("sent");
    assert_eq!(told.take(), [Fact::PersonActed, CODEX, chat]);
}

#[test]
fn a_digit_that_answers_its_harness_s_prompt_is_the_persons_use_of_a_chat() {
    use purlis_core::state::Event::{Notification, SessionStart, UserPromptSubmit};
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    let chat = used(Feature::Chats, &the_id_of(&held, session));
    for event in [SessionStart, UserPromptSubmit] {
        heard_from_its_harness(&held, session, event);
    }
    told.take();
    held.operator_input(session, b"1").expect("sent");
    assert_eq!(told.take(), [], "a digit of a line they have not sent");

    heard_from_its_harness(&held, session, Notification);
    assert!(held.board().glance(session).waits_on_its_prompt());
    held.operator_input(session, b"1").expect("sent");
    assert_eq!(told.take(), [Fact::PersonActed, CODEX, chat]);
}

#[test]
fn a_chat_that_works_on_by_itself_tells_no_act_of_the_persons() {
    use purlis_core::state::Event::{SessionStart, Stop, UserPromptSubmit};
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    told.take();
    for event in [SessionStart, UserPromptSubmit, Stop, UserPromptSubmit, Stop] {
        heard_from_its_harness(&held, session, event);
    }
    assert_eq!(told.take(), []);
}

#[test]
fn a_chat_purlis_starts_again_is_no_new_use_of_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_chat_at_rest_heard(&held, dir.path());
    held.hibernate_chat(session).expect("it hibernates");
    told.take();
    held.wake_chat(session, STARTING).expect("it wakes");
    assert_eq!(told.take(), []);
}

#[test]
fn a_line_in_the_persons_own_shell_is_their_act_and_no_chat() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let shell = one_chat_on("/bin/sh").chats.remove(0);
    let shell = held
        .chats()
        .start_operator_shell(&shell, STARTING)
        .expect("the shell starts");
    assert_eq!(told.take(), []);
    held.operator_input(shell, b"ls\r").expect("sent");
    assert_eq!(told.take(), [Fact::PersonActed]);
}

#[test]
fn a_look_at_changes_is_the_persons_and_each_branch_is_a_thing_of_its_own() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let look = |what: &str| {
        crate::usagedata::looked_at(&held, what);
        told.take()
    };
    let [act, one] = look("a/b/c")[..] else {
        panic!("an act and a look");
    };
    assert_eq!(act, Fact::PersonActed);
    assert!(matches!(
        one,
        Fact::Used(Used::Feature(Feature::ChangeReview, _))
    ));
    assert_eq!(look("a/b/c"), [act, one]);
    assert_ne!(look("a/b/d")[1], one);
}

#[test]
fn a_chat_that_starts_on_a_runner_is_a_use_of_one_and_a_task_is_no_chat() {
    let told = Told::default();
    let teller: purlis_core::usagedata::Teller = {
        let told = Arc::clone(&told.0);
        Arc::new(move |fact| told.lock().expect("told").push(fact))
    };
    let mut started = crate::chats::AgentStarted {
        chat: Some(crate::chats::InUse {
            id: "one".to_owned(),
            harness: None,
            is_a_task: true,
            on_a_runner: true,
        }),
        is_new: true,
        by_the_person: false,
    };
    crate::usagedata::agent_started(&teller, &started);
    let other = Fact::Used(Used::Agent(Agent::Other));
    let on_a_runner = used(Feature::RemoteRunners, "one");
    assert_eq!(told.take()[1..], [other, on_a_runner]);

    started.is_new = false;
    crate::usagedata::agent_started(&teller, &started);
    assert_eq!(told.take().len(), 1, "the milestone, which is told once");
}

#[test]
fn a_skill_that_runs_in_a_chat_is_used_and_is_no_act_of_the_persons() {
    use purlis_core::hookwire::{Decision, SkillStarted, ToolCall};
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    told.take();
    let run = "01JB0000000000000000000001";
    held.hooks().skill_runs().heard(&ToolCall {
        chat: session,
        tool_hook: "posttooluse-skill".to_owned(),
        tool: Some("Skill".to_owned()),
        call: Some("toolu_1".to_owned()),
        args: None,
        decision: Decision::None,
        rule: None,
        arm: None,
        hook_ms: 1,
        agent: None,
        at_ms: 0,
        skill: Some(Box::new(SkillStarted {
            skill: "deploy".to_owned(),
            run: run.to_owned(),
            started_by: purlis_core::skills::runs::StartedBy::SkillTool,
            workspace: None,
            level: None,
        })),
    });
    assert_eq!(told.take(), [used(Feature::Skills, run)]);
}

#[test]
fn a_chat_reached_from_a_phone_is_the_persons_act() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    told.take();
    held.a_phone_reached(session);
    let phone = used(Feature::Phone, &the_id_of(&held, session));
    assert_eq!(told.take(), [Fact::PersonActed, phone]);
}

#[test]
fn a_browser_a_chat_acts_in_is_used_and_is_no_act_of_the_persons() {
    use purlis_core::hookwire::{Answer, BrowseAsk, Browsing};
    use purlis_session_protocol::browsing::Act;
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let driver = Arc::new(crate::chatbrowsers::tests::Hosted::default());
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| {
        told.telling(p).driving_browsers_with(driver)
    });
    let session = a_codex_chat(&held, dir.path());
    told.take();
    let browses = || {
        let ask = BrowseAsk {
            chat: session,
            browser: None,
            call_id: "c-1".into(),
            waited: false,
            asked: Browsing::Act(Act::Open {
                address: "https://example.com/".into(),
            }),
        };
        crate::chatbrowsers::answered(&held, &ask, 0)
    };
    assert!(matches!(browses(), Answer::No { .. }));
    assert_eq!(told.take(), [], "a browser nobody allowed");
    held.browsers().allow(session, true);
    let answer = browses();
    assert!(matches!(answer, Answer::Browsed { .. }), "{answer:?}");
    assert_eq!(told.take(), [used(Feature::Browser, "program-1")]);
}
