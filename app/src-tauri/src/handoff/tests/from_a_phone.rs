// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat the person starts from their paired phone (#9914), by the path the window takes for one
//! ([`crate::phonestart::start`]): what it starts on, and that it is in the sandbox at that start
//! and at every later one, as is a task it asks for. On Linux on a sandbox-only profile, as a sandboxed chat runs there.
//!
//! On a pretend session host, so what is asked is the app's: what it compiled and recorded.

use purlis_core::reopen::Choice;
use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::phones::StartForAPhone;

use super::*;

const A_SIZE: purlis_core::engine::Size = purlis_core::engine::Size {
    columns: 80,
    rows: 24,
};

/// A project on `ops`, whose chats the person has set to run with no sandbox on this machine. The
/// persona's own profile is `work`: on Linux this machine's sandbox-only one, which a sandboxed
/// Claude Code chat there runs on.
fn a_project_with_no_sandbox() -> Plane {
    let plane = Plane::new().a_persona("ops", "profile: work\n");
    std::fs::write(
        plane.root.join(purlis_core::plane::MANIFEST),
        "[persona]\ndefault = \"ops\"\n",
    )
    .expect("charter.toml");
    crate::sandboxing::no_sandbox_here_for_tests(&plane.root);
    plane
}

fn asked(words: &str) -> StartForAPhone {
    StartForAPhone {
        question: 1,
        project: "01J9PRJCT00000000000000000".into(),
        by: "phone:01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
        action: "01JB2Z3V5K7M9P1R3T5W7Y9A1F".into(),
        words: words.into(),
    }
}

/// The sandbox level chat `chat` runs at, `None` where it runs with none.
fn level_of(held: &Held, chat: u32) -> Option<purlis_core::sandbox::Level> {
    held.chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == chat)
        .expect("it is open")
        .sandbox
}

#[test]
fn a_phones_chat_starts_as_the_projects_persona_and_profile_on_the_message_and_is_told() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let arrived = Arc::new(std::sync::Mutex::new(Vec::new()));
    let planes = planes_on(&host).telling_arrivals({
        let arrived = Arc::clone(&arrived);
        Arc::new(move |one| arrived.lock().unwrap().push(one))
    });
    let used = Arc::new(std::sync::Mutex::new(Vec::new()));
    let planes = planes.telling_usage_data({
        let used = Arc::clone(&used);
        Arc::new(move |fact| used.lock().unwrap().push(fact))
    });
    let held = planes.held(&planes.open(&plane.root)).expect("held");

    let (outcome, chat) = crate::phonestart::start(&held, &asked("--help\n/clear the footer"));

    assert_eq!(outcome, AskOutcome::Done {});
    let chat = chat.expect("its number");
    let open = held.chats().open_now().remove(0);
    assert_eq!(open.session, chat);
    assert_eq!(open.profile.as_deref(), Some("work"));
    assert_eq!(open.persona.as_deref(), Some("ops"));
    assert_eq!(open.cwd.as_deref(), Some(held.root()));
    assert!(open.sandbox.is_some(), "it runs in the sandbox: {open:?}");
    let attendance = held.chats().attendance_of(chat).expect("held");
    assert!(!attendance.unattended(), "the person reads it on the phone");
    let args = host.openings().last().expect("its start").args.clone();
    let said = args.last().expect("its first message");
    assert!(said.contains("\n> --help\n> /clear the footer\n"), "{said}");
    assert!(
        args.contains(&chat.to_string()),
        "named by its number: {args:?}"
    );
    let told = arrived.lock().unwrap();
    assert_eq!(told.len(), 1, "the window is told once");
    assert_eq!((told[0].session, told[0].announced), (chat, false));
    assert!(told[0].from.is_none());
    // The person's act, from a phone, and a chat used today (#10711).
    use purlis_core::usagedata::{Fact, Feature};
    let id = held.chats().id_of(chat).expect("its id");
    let used = used.lock().unwrap();
    for fact in [
        Fact::PersonActed,
        purlis_core::usagedata::used(Feature::Phone, &id),
        purlis_core::usagedata::used(Feature::Chats, &id),
    ] {
        assert!(used.contains(&fact), "{fact:?} in {used:?}");
    }
}

#[test]
fn a_phones_chat_stays_in_the_sandbox_when_the_app_starts_it_again() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let (outcome, chat) = crate::phonestart::start(&held, &asked("Fix the footer."));
    assert_eq!(outcome, AskOutcome::Done {});
    let chat = chat.expect("its number");
    assert!(
        level_of(&held, chat).is_some(),
        "sandboxed at its first start"
    );
    let at_quit = held.chats().record();
    assert!(at_quit.chats[0].from_a_phone, "its record says so");
    purlis_core::reopen::write(held.root(), &at_quit).expect("the record is written");
    let read = purlis_core::reopen::read_or_refusal(held.root());
    bounded("the app that quit, closing its project", move || {
        drop((host, planes, held));
    });

    let relaunched = Pretend::default();
    let planes = planes_on(&relaunched);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    held.reopen(A_SIZE, read, Choice::ReopenAll);

    let opened = held.chats().open_now();
    assert_eq!(opened.len(), 1, "it came back");
    assert!(
        opened[0].sandbox.is_some(),
        "started again it runs in the sandbox too: {:?}",
        opened[0]
    );
    assert!(
        held.chats().record().chats[0].from_a_phone,
        "and still says so"
    );
}

#[test]
fn a_task_a_phones_chat_asks_for_is_in_the_sandbox_and_stays_there_when_started_again() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let (outcome, chat) = crate::phonestart::start(&held, &asked("Fix the footer."));
    assert_eq!(outcome, AskOutcome::Done {});
    let chat = chat.expect("its number");

    // Its task, and that task's own: the second is two dispatches from the phone's chat.
    let mut asking = chat;
    let mut tasks = Vec::new();
    for name in ["check the links", "check one link"] {
        let (said, told) = dispatch(&held, &id, &Tickets::default(), asking, None, name);
        let task = told
            .unwrap_or_else(|| panic!("it starts: {said:?}"))
            .session;
        assert!(
            level_of(&held, task).is_some(),
            "{name} runs in the sandbox"
        );
        tasks.push(task);
        asking = task;
    }
    let at_quit = held.chats().record();
    assert_eq!(at_quit.chats.len(), 3);
    assert!(at_quit.chats.iter().all(|one| one.from_a_phone));
    purlis_core::reopen::write(held.root(), &at_quit).expect("the record is written");
    let read = purlis_core::reopen::read_or_refusal(held.root());
    bounded("the app that quit, closing its project", move || {
        drop((host, planes, held));
    });

    let relaunched = Pretend::default();
    let planes = planes_on(&relaunched);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    held.reopen(A_SIZE, read, Choice::ReopenAll);

    let opened = held.chats().open_now();
    assert_eq!(opened.len(), 3, "they came back: {opened:?}");
    for one in &opened {
        assert!(one.sandbox.is_some(), "in the sandbox again: {one:?}");
    }
}

#[test]
fn a_finished_task_of_a_phones_chat_is_reopened_in_the_sandbox_as_one_from_the_phone() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let (outcome, chat) = crate::phonestart::start(&held, &asked("Fix the footer."));
    assert_eq!(outcome, AskOutcome::Done {});
    let chat = chat.expect("its number");
    let task = a_task_of(&held, &id, chat, "check the links");
    super::ends_at_report::reports_and_ends(&held, &id, task);
    assert!(record_of(&held, task).from_a_phone, "its record says so");
    let row = super::ends_at_report::finished_under(&held, chat).remove(0);

    let reopened = crate::finished::reopen(&held, &row.id, A_SIZE).expect("reopened");

    assert!(level_of(&held, reopened).is_some(), "in the sandbox");
    let recorded = held.chats().recorded_chat(reopened).expect("open");
    assert!(recorded.from_a_phone, "and at every later start");
}

/// A chat from the person's phone after their Restart without the sandbox, in the window: its number.
fn a_phones_chat_restarted_without_the_sandbox(held: &Held) -> u32 {
    let start = purlis_core::start::Start {
        profile: Some("work".to_owned()),
        persona: Some("ops".to_owned()),
        name: "1".to_owned(),
        cwd: Some(held.root().to_path_buf()),
        without_sandbox: Some(purlis_core::sandbox::OptOut::default()),
        made: purlis_core::sandbox::Made::Phone,
        ..Default::default()
    };
    let ready = purlis_core::start::ready(&start, held.root()).expect("it is ready");
    let phones = Chat {
        program: ready.program.clone(),
        cwd: ready.cwd.clone(),
        name: "1".to_owned(),
        resume: ready.session.clone(),
        profile: Some("work".to_owned()),
        persona: Some("ops".to_owned()),
        from_a_phone: true,
        ..Default::default()
    };
    let chat = held
        .chats()
        .start_ready(&phones, &ready, STARTING)
        .expect("it runs");
    assert!(held.chats().started_unsandboxed(chat));
    chat
}

/// On this module's own profile `work`, which a chat runs on without the sandbox on every system.
/// Where purlis wraps Claude Code its tasks are refused on that profile, and elsewhere they start in
/// the sandbox: nowhere is the person asked about them.
#[test]
fn a_task_of_a_phones_chat_restarted_without_the_sandbox_starts_only_in_it_and_nobody_is_asked() {
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let chat = a_phones_chat_restarted_without_the_sandbox(&held);

    let (said, told) = dispatch(&held, &id, &Tickets::default(), chat, None, "check a link");

    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "{said:?}"
    );
    assert!(crate::passon::shown(&held).is_empty(), "nothing is offered");
    let wrapped = crate::sandboxing::claude_is_wrapped_here_for_tests();
    assert_eq!(told.is_none(), wrapped, "{said:?}");
    if let Some(task) = told {
        assert!(level_of(&held, task.session).is_some(), "in the sandbox");
    }
}

/// The dispatch's own rule, whatever the pass-on's record holds of the asking chat: here that chat
/// is written there as one the person started without the sandbox.
#[test]
fn a_dispatch_of_a_phones_chat_asks_nobody_about_the_sandbox_whatever_the_pass_on_has_of_it() {
    use purlis_core::sandbox::passon::Standing;
    let plane = a_project_with_no_sandbox();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let chat = a_phones_chat_restarted_without_the_sandbox(&held);
    let pass_on = held.chats().pass_on();
    pass_on.person_started(chat, Some("ops"));
    assert_eq!(pass_on.standing(chat), Standing::Root, "written there");

    let (said, told) = dispatch(&held, &id, &Tickets::default(), chat, None, "check a link");

    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "{said:?}"
    );
    assert_eq!(pass_on.question(chat), None, "nobody is asked");
    if let Some(task) = told {
        assert!(level_of(&held, task.session).is_some(), "in the sandbox");
        assert_eq!(pass_on.standing(task.session), Standing::Neither);
    }
}
