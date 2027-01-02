// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What the window feeds each chat's turn record (ADR 0138, #10244): what it hears of the chat's
//! run and does for it, in the order it happened, and nothing the board or the ledger decides by.

use std::time::Duration;

use purlis_core::dispatched::InPrompt;
use purlis_core::dispatched::turns::{Delivery, Kind, Page, SentBy, TaskEnded};
use purlis_core::hookwire::{Output, TurnOutput};
use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::session::PromptHolds;

use super::*;
use crate::smartclose::Unsure;

/// What chat `chat`'s record holds of the run it is in, oldest first.
fn kept(held: &Held, chat: u32) -> Vec<Kind> {
    let run = held.chats().run_of(chat).expect("the chat is in a run");
    let taken = held.tasks().ledger().read_turns(chat, &run, Page::Newest);
    taken
        .map(|taken| {
            taken
                .masked()
                .entries
                .into_iter()
                .map(|entry| entry.kind)
                .collect()
        })
        .unwrap_or_default()
}

/// [`kept`], as though no value were remembered since any of it was cut.
fn kept_as_cut(held: &Held, chat: u32) -> Vec<Kind> {
    let run = held.chats().run_of(chat).expect("the chat is in a run");
    let taken = held.tasks().ledger().read_turns(chat, &run, Page::Newest);
    let read = taken.expect("the run's record").masked_as_cut();
    read.entries.into_iter().map(|entry| entry.kind).collect()
}

/// Chat `chat`'s own run put out `turn_output`.
fn puts_out(held: &Held, chat: u32, turn_output: Output) {
    crate::dispatched::said(
        held,
        TurnOutput {
            chat,
            turn_output,
            speaker: purlis_core::hookwire::Speaker::default(),
        },
    );
}

/// Chat `chat`'s harness reports `event`, and the app hears it.
fn reports_event(held: &Held, chat: u32, event: Event) {
    use purlis_core::hookwire::{Conversation, Report};
    the_board_hears(held, chat, event);
    let report = Report {
        chat,
        event,
        conversation: held
            .board()
            .conversation(chat)
            .map_or(Conversation::Unknown, Conversation::Named),
        pid: Some(4000 + chat),
        agent: None,
        detail: purlis_core::state::Detail::default(),
    };
    crate::dispatched::heard(held, &report);
}

fn from_the_phone(text: &str, state: Delivery) -> Kind {
    Kind::Sent {
        text: text.to_owned(),
        by: SentBy::Phone,
        action: None,
        state,
    }
}

fn asked(text: &str) -> Kind {
    Kind::Asked {
        text: text.to_owned(),
    }
}

/// Waits until chat `chat`'s record holds what `looks` accepts.
fn until(held: &Held, chat: u32, looks: impl Fn(&[Kind]) -> bool) {
    let started = std::time::Instant::now();
    while !looks(&kept(held, chat)) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            kept(held, chat)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// #10300: Claude Code reports a prompt of its own as a background command ends.
#[test]
fn a_task_notification_is_not_kept_as_what_the_person_asked() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");

    let nobodys = Output::Prompt {
        text: "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n\
               </task-notification>"
            .to_owned(),
    };
    puts_out(&held, chat, nobodys);
    reports_event(&held, chat, Event::UserPromptSubmit);
    let last = Output::last_message("The build passed.").expect("a message");
    puts_out(&held, chat, last);
    reports_event(&held, chat, Event::Stop);

    assert_eq!(
        kept(&held, chat),
        [Kind::Answered {
            text: "The build passed.".to_owned()
        }]
    );
}

#[test]
fn a_turn_reads_as_what_was_asked_what_it_ran_and_what_it_answered() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");

    let typed = Output::Prompt {
        text: "check the build".to_owned(),
    };
    puts_out(&held, chat, typed);
    reports_event(&held, chat, Event::UserPromptSubmit);
    let ran = Output::Ran {
        command: "cargo check".to_owned(),
        exit: Some(101),
        failed: true,
    };
    puts_out(&held, chat, ran);
    let last = Output::last_message("It does not build.").expect("a message");
    puts_out(&held, chat, last);
    reports_event(&held, chat, Event::Stop);

    assert_eq!(
        kept(&held, chat),
        [
            asked("check the build"),
            Kind::Ran {
                line: "cargo check".to_owned(),
                exit: Some(101),
                failed: true,
            },
            Kind::Answered {
                text: "It does not build.".to_owned()
            },
        ]
    );
    let run = held.chats().run_of(chat).expect("a run");
    let taken = held.tasks().ledger().read_turns(chat, &run, Page::Newest);
    let read = taken.expect("the run's record").masked();
    assert!(
        read.entries.iter().all(|entry| entry.turn == 1),
        "all of the one turn: {read:?}"
    );
}

#[test]
fn a_prompt_kept_begins_no_turn_and_moves_no_chat() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    let last = Output::last_message("Which branch?").expect("a message");
    puts_out(&held, chat, last);
    reports_event(&held, chat, Event::Stop);

    let before = held.board().glance(chat).in_its_turn();
    let typed = Output::Prompt {
        text: "main".to_owned(),
    };
    puts_out(&held, chat, typed);
    assert_eq!(held.board().glance(chat).in_its_turn(), before);
    assert_eq!(
        held.tasks().ledger().last_said(chat),
        Some("Which branch?"),
        "only the report of the turn's beginning clears it"
    );
    assert_eq!(kept(&held, chat).last(), Some(&asked("main")));
}

#[test]
fn a_message_from_a_phone_waits_and_is_delivered_once_the_chat_s_hook_reads_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    std::thread::scope(|scope| {
        let sending =
            scope.spawn(|| crate::dispatched::from_a_phone(&held, chat, "go on".to_owned(), None));
        until(&held, chat, |kept| {
            kept == [from_the_phone("go on", Delivery::Waiting)]
        });
        // The line purlis typed for it is what its harness was prompted with: no one typed it.
        until_typed(&held, chat);
        let line = Output::Prompt {
            text: "purlis: the person has sent this chat a message".to_owned(),
        };
        puts_out(&held, chat, line);
        reports_event(&held, chat, Event::UserPromptSubmit);
        assert_eq!(
            kept(&held, chat),
            [from_the_phone("go on", Delivery::Waiting)],
            "a turn began, and its hook has not read it"
        );
        // That turn's hook reads what the person said, which is what hands the message over.
        let read = crate::turnfeed::read_from_person(&held, chat);
        assert_eq!(read.len(), 1, "the message is there to read");
        let came_to = sending.join().expect("answered");
        assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
    });
    assert_eq!(
        kept(&held, chat),
        [from_the_phone("go on", Delivery::Delivered)]
    );
}

/// #11042: the host hands a phone's message to its project here, which tells Usage data of it.
#[test]
fn a_message_from_a_phone_the_chat_took_is_the_persons_use_of_it_and_a_refused_one_tells_nothing() {
    use crate::hostedasks::AsksHere as _;
    use purlis_core::usagedata::{Agent, Fact, Feature, Used, used};
    use purlis_session_protocol::phones::MessageToDeliver;

    let told: Arc<Mutex<Vec<Fact>>> = Arc::default();
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    host.names_its_programs();
    let telling = Arc::clone(&told);
    let planes = planes_on(&host).telling_usage_data(Arc::new(move |fact| {
        if !matches!(fact, Fact::Milestone { .. }) {
            telling.lock().expect("told").push(fact);
        }
    }));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let chat = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    rests(&held, chat);
    let take = || std::mem::take(&mut *told.lock().expect("told"));
    take();
    let asks = crate::planes::AsksOf(
        Arc::downgrade(&held),
        crate::phonereads::FirstSeen::default(),
    );
    let message = MessageToDeliver {
        question: 1,
        project: String::new(),
        chat,
        program: format!("run-{chat}"),
        run: String::new(),
        by: "phone:a".to_owned(),
        words: "go on".to_owned(),
        action: None,
    };

    // Of a program the phone saw that the chat no longer runs.
    let gone = asks.deliver(&MessageToDeliver {
        program: "run-0".to_owned(),
        ..message.clone()
    });
    assert_eq!(gone, AskOutcome::Gone {});
    // A chat at work takes none.
    the_board_hears(&held, chat, Event::UserPromptSubmit);
    let at_work = asks.deliver(&message);
    assert!(matches!(at_work, AskOutcome::Refused { .. }), "{at_work:?}");
    the_board_hears(&held, chat, Event::Stop);
    assert_eq!(take(), []);

    std::thread::scope(|scope| {
        let sending = scope.spawn(|| asks.deliver(&message));
        until(&held, chat, |kept| !kept.is_empty());
        until_typed(&held, chat);
        reports_event(&held, chat, Event::UserPromptSubmit);
        crate::turnfeed::read_from_person(&held, chat);
        assert_eq!(sending.join().expect("answered"), AskOutcome::Done {});
    });
    let its = held.chats().id_of(chat).expect("its id");
    // Reached from the phone, and sent a line: one call each.
    assert_eq!(
        take(),
        [
            Fact::PersonActed,
            used(Feature::Phone, &its),
            Fact::PersonActed,
            Fact::Used(Used::Agent(Agent::ClaudeCode)),
            used(Feature::Chats, &its),
        ]
    );
}

#[test]
fn a_message_taken_back_never_reads_as_delivered_though_a_later_one_is_read() {
    use purlis_core::dispatched::PhoneMessage;
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    let (first, sent) = crate::turnfeed::from_a_phone(&held, chat, "first".to_owned(), None);
    // Taken back from the hook, with the record still to let go of it.
    let came_to = held.tasks().ledger().phone_message_taken_back(chat, first);
    assert_eq!(came_to, PhoneMessage::TakenBack);
    crate::turnfeed::from_a_phone(&held, chat, "second".to_owned(), None);
    let read = crate::turnfeed::read_from_person(&held, chat);
    assert_eq!(read.len(), 1, "the hook is handed the second alone");
    assert_eq!(
        kept(&held, chat),
        [
            from_the_phone("first", Delivery::Waiting),
            from_the_phone("second", Delivery::Delivered),
        ]
    );
    crate::turnfeed::not_sent(&held, sent);
    assert_eq!(
        kept(&held, chat),
        [from_the_phone("second", Delivery::Delivered)]
    );
}

#[test]
fn a_message_from_a_phone_the_chat_never_took_is_not_kept_as_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    std::thread::scope(|scope| {
        let sending =
            scope.spawn(|| crate::dispatched::from_a_phone(&held, chat, "go on".to_owned(), None));
        until(&held, chat, |kept| !kept.is_empty());
        until_typed(&held, chat);
        crate::dispatched::line_not_taken(&held, chat);
        let came_to = sending.join().expect("answered");
        assert!(matches!(came_to, AskOutcome::Refused { .. }), "{came_to:?}");
    });
    reports_event(&held, chat, Event::UserPromptSubmit);
    assert_eq!(kept(&held, chat), []);
}

/// #10601: a phone's message checks the prompt at the moment it is typed.
#[test]
fn a_message_from_a_phone_checks_the_prompt_as_its_line_is_typed() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    a_pane_sends(&held, chat, b"abc");
    held.in_its_lane(chat, || {});

    let why = std::thread::scope(|scope| {
        let sending = held.in_its_lane(chat, || {
            host.refuses_next_input("the session host did not answer");
            a_pane_sends(&held, chat, b"\x1b[I");
            a_pane_sends(&held, chat, b"\x7f\x7f\x7f");
            let sending =
                scope.spawn(|| crate::dispatched::from_a_phone(&held, chat, "go on".into(), None));
            let started = std::time::Instant::now();
            while held.waits_in_its_lane(chat) < 3 {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "its line never waited"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            sending
        });
        match sending.join().expect("answered") {
            AskOutcome::Refused { why } => why,
            other => panic!("its prompt is not known: {other:?}"),
        }
    });

    assert_eq!(why, crate::dispatched::not_known(Unsure::NotDelivered));
    assert_eq!(host.typed(chat), [b"abc".to_vec()]);
    assert_eq!(kept(&held, chat), [], "nothing is kept as waiting");
    assert!(
        !held.tasks().ledger().background_turn(chat, false),
        "no line of purlis's is about to begin a turn"
    );
}

/// From another thread, as a pane's keys come from the window's: `bytes` join the back of chat
/// `chat`'s lane.
fn a_pane_sends(held: &Arc<Held>, chat: u32, bytes: &[u8]) {
    std::thread::scope(|scope| {
        scope.spawn(|| held.queue_operator_input(chat, bytes.to_vec()));
    });
}

/// What a phone is told of a message to chat `chat`, with `meanwhile` done once purlis's line for it
/// waits in the chat's lane.
fn told_with_its_line_waiting(held: &Held, chat: u32, meanwhile: impl FnOnce()) -> AskOutcome {
    std::thread::scope(|scope| {
        let sending = held.in_its_lane(chat, || {
            let sending =
                scope.spawn(|| crate::dispatched::from_a_phone(held, chat, "go on".into(), None));
            let started = std::time::Instant::now();
            while held.waits_in_its_lane(chat) == 0 {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "its line never waited"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            meanwhile();
            sending
        });
        sending.join().expect("answered")
    })
}

#[test]
fn a_message_from_a_phone_read_by_a_turn_begun_while_its_line_waited_is_said_to_be_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    let came_to = told_with_its_line_waiting(&held, chat, || {
        a_pane_sends(&held, chat, b"mine\r");
        reports_event(&held, chat, Event::UserPromptSubmit);
        let read = crate::turnfeed::read_from_person(&held, chat);
        assert_eq!(read.len(), 1, "the message is there to read");
    });

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
    assert_eq!(
        kept(&held, chat),
        [from_the_phone("go on", Delivery::Delivered)]
    );
    held.in_its_lane(chat, || {});
    assert_eq!(host.typed(chat), [b"mine\r".to_vec()]);
}

#[test]
fn a_phone_is_told_that_its_chat_is_being_typed_in() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    let came_to = told_with_its_line_waiting(&held, chat, || {
        a_pane_sends(&held, chat, b"a");
        a_pane_sends(&held, chat, b"\x7f");
    });

    let AskOutcome::Refused { why } = came_to else {
        panic!("keys are on their way: {came_to:?}");
    };
    assert_eq!(
        why,
        "this chat is being typed in on your computer, so nothing was sent. Send it again in a \
         moment"
    );
    assert_eq!(kept(&held, chat), [], "nothing is kept as waiting");
    held.in_its_lane(chat, || {});
    assert_eq!(host.typed(chat), [b"a".to_vec(), b"\x7f".to_vec()]);
}

#[test]
fn a_phone_is_told_that_its_chat_s_program_ended_while_its_line_waited() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    let came_to = told_with_its_line_waiting(&held, chat, || host.program_ends(chat, KILLED()));

    let AskOutcome::Refused { why } = came_to else {
        panic!("its program has ended: {came_to:?}");
    };
    assert_eq!(
        why,
        "this chat's program has ended, so nothing was sent. Start it again on your computer, \
         then send it again"
    );
    assert_eq!(host.typed(chat), Vec::<Vec<u8>>::new());
}

#[test]
fn a_message_from_a_phone_is_refused_at_once_where_the_chat_still_takes_what_was_sent_before() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    let why = held.in_its_lane(chat, || {
        std::thread::scope(|scope| {
            scope
                .spawn(|| refused_at_once(&held, chat))
                .join()
                .expect("it answers")
        })
    });

    assert_eq!(
        why,
        "this chat is still taking what was sent to it before, so nothing was sent. Send it again \
         in a moment"
    );
    assert_eq!(host.typed(chat), Vec::<Vec<u8>>::new());
}

#[test]
fn a_line_for_a_phone_s_message_says_at_once_that_the_prompt_holds_words() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    // Typed once the message is kept, and before its line is taken up.
    let _kept = crate::turnfeed::from_a_phone(&held, chat, "go on".to_owned(), None);
    held.operator_input(chat, b"half a thought").expect("typed");

    let told = crate::dispatched::told(&held, chat);

    assert!(
        matches!(
            told,
            Err(crate::smartclose::NotEmpty::Holds(InPrompt::Words, _))
        ),
        "{told:?}"
    );
    assert_eq!(host.typed(chat), [b"half a thought".to_vec()]);
}

/// Waits until purlis's line is typed into chat `chat`.
fn until_typed(held: &Held, chat: u32) {
    let started = std::time::Instant::now();
    while !held.tasks().ledger().background_turn(chat, false) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no line was typed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The person sends chat `chat` a message from their phone, and its next turn's hook reads it:
/// what the phone is told. `meanwhile` is what happens once the message is kept.
fn sent_from_a_phone_and_read(held: &Held, chat: u32, meanwhile: impl FnOnce()) -> AskOutcome {
    std::thread::scope(|scope| {
        let sending =
            scope.spawn(|| crate::dispatched::from_a_phone(held, chat, "go on".to_owned(), None));
        until(held, chat, |kept| !kept.is_empty());
        meanwhile();
        until_typed(held, chat);
        reports_event(held, chat, Event::UserPromptSubmit);
        crate::turnfeed::read_from_person(held, chat);
        sending.join().expect("answered")
    })
}

/// Why a message from a phone to chat `chat` is refused, which is said at once: well before a
/// message the chat could still take is given up on.
fn refused_at_once(held: &Held, chat: u32) -> String {
    let began = std::time::Instant::now();
    let came_to = crate::dispatched::from_a_phone(held, chat, "go on".to_owned(), None);
    let AskOutcome::Refused { why } = came_to else {
        panic!("nothing can hand it over: {came_to:?}");
    };
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "said after {:?}: {why}",
        began.elapsed()
    );
    assert_eq!(kept(held, chat), [], "nothing is kept as waiting");
    why
}

#[test]
fn a_message_from_a_phone_reaches_a_chat_whose_prompt_the_person_typed_in_and_emptied() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    for keys in [&b"hi"[..], b"\x7f", b"\x7f"] {
        held.operator_input(chat, keys).expect("typed");
    }

    let came_to = sent_from_a_phone_and_read(&held, chat, || {});

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_from_a_phone_is_refused_at_once_where_the_prompt_holds_words_not_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, b"half a thought").expect("typed");

    let why = refused_at_once(&held, chat);

    assert_eq!(why, WORDS_NOT_SENT);
    assert_eq!(
        host.typed(chat),
        [b"half a thought".to_vec()],
        "no line is typed after them"
    );
}

/// What a phone is told of a chat whose prompt holds words not sent.
const WORDS_NOT_SENT: &str = "this chat has words not sent on your computer, so nothing was sent. \
                              Open the chat there and press Enter to send them or Backspace to \
                              delete them, then send it again";

/// What a phone is told of a chat whose prompt is not known to be empty, for `cause`.
fn told_of(cause: Unsure) -> &'static str {
    match cause {
        Unsure::NotFromItsStart => {
            "Nothing was sent: the prompt may not be empty, as purlis was restarted. After a \
             minute at rest, send it a message on your computer, then yours again."
        }
        Unsure::SentInATurn => {
            "Nothing was sent: the prompt may not be empty, as a message was sent while it was not \
             at rest. After a minute at rest, send it a message on your computer, then yours again."
        }
        Unsure::SentWithWorkOut => {
            "Nothing was sent: the prompt may not be empty, as a message was sent during \
             background work. A minute after that work ends, send it a message on your computer, \
             then yours again."
        }
        Unsure::SentBeforeAnotherWasTaken => {
            "Nothing was sent: the prompt may not be empty, as a message was sent before the last \
             one began. After a minute at rest, send it a message on your computer, then yours \
             again."
        }
        Unsure::NotTakenYet => {
            "Nothing was sent: the prompt may not be empty, as purlis did not hear the last \
             message's turn. After a minute at rest, send it a message on your computer, then \
             yours again."
        }
        Unsure::BeganNoTurn => {
            "Nothing was sent: the prompt may not be empty, as no turn was heard for a message \
             sent there. After a minute at rest, send it a message on your computer, then yours \
             again."
        }
        Unsure::NotFollowed => {
            "Nothing was sent: the prompt may not be empty, as a key or paste there could not be \
             followed. Finish what is open there, send it a message on your computer, then yours \
             again."
        }
        Unsure::StoppedWithWords => {
            "Nothing was sent: the prompt may not be empty, as words may be left from when it was \
             stopped. After a minute at rest, send it a message on your computer, then yours again."
        }
        Unsure::AnsweredWithWords => {
            "Nothing was sent: the prompt may not be empty, as words were typed into a question it \
             asked. Finish what is open there, send it a message on your computer, then yours \
             again."
        }
        Unsure::NotDelivered => {
            "Nothing was sent: the prompt may not be empty, as what was typed did not reach the \
             chat. Finish what is open there, send it a message on your computer, then yours again."
        }
        Unsure::HandedAsItWoke => {
            "Nothing was sent: the prompt may not be empty, as the chat woke with a message typed \
             in it. After a minute at rest, send it a message on your computer, then yours again."
        }
        Unsure::PutAside => {
            "Nothing was sent: the prompt may not be empty, as words there may have been put aside. \
             After a minute at rest, send it a message on your computer, twice if needed, then yours \
             again."
        }
    }
}

/// A phone is told `why` its message is refused: the chat's prompt is not known to be empty, for
/// `cause`, with what to do.
#[track_caller]
fn is_not_known_to_be_empty(why: &str, cause: Unsure) {
    assert_eq!(why, told_of(cause));
}

#[test]
fn a_phone_is_told_each_cause_and_what_to_do_within_what_the_host_keeps_of_a_refusal() {
    for cause in Unsure::ALL {
        let why = crate::dispatched::not_known(cause);
        assert_eq!(why, told_of(cause), "{cause:?}");
        assert!(why.chars().count() <= 200, "the host cuts it: {why}");
    }
}

/// Another run than chat `chat`'s own reports `event` with the chat's number: `pid` and
/// `conversation` are what it names.
fn another_run_reports(
    held: &Held,
    chat: u32,
    event: Event,
    pid: u32,
    conversation: purlis_core::hookwire::Conversation,
) {
    let report = purlis_core::hookwire::Report {
        chat,
        event,
        conversation,
        pid: Some(pid),
        agent: None,
        detail: purlis_core::state::Detail::default(),
    };
    crate::dispatched::heard(held, &report);
}

#[test]
fn a_turn_counts_for_the_prompt_only_where_the_chat_s_own_run_began_it() {
    use purlis_core::hookwire::Conversation;
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    reports_event(&held, chat, Event::Stop);
    held.operator_input(chat, b"go on\r").expect("typed");

    // Another process, and another conversation in the chat's own.
    let own = 4000 + chat;
    for (pid, named) in [
        (own + 1, Conversation::Unknown),
        (own, Conversation::Named("another".to_owned())),
    ] {
        another_run_reports(&held, chat, Event::UserPromptSubmit, pid, named.clone());
        another_run_reports(&held, chat, Event::Stop, pid, named);
        assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);
        is_not_known_to_be_empty(&refused_at_once(&held, chat), Unsure::NotTakenYet);
    }

    reports_event(&held, chat, Event::UserPromptSubmit);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Nothing);
}

#[test]
fn a_line_a_chat_took_into_its_turn_leaves_the_next_one_sent_at_rest() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.operator_input(chat, b"go on\r").expect("typed");
    // Taken as a tool came back: its prompt is heard, and the turn goes on to another tool.
    reports_event(&held, chat, Event::UserPromptSubmit);
    runs_a_command(&held, chat, None);
    reports_event(&held, chat, Event::Stop);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);

    held.operator_input(chat, b"and on\r").expect("typed");
    reports_event(&held, chat, Event::UserPromptSubmit);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Nothing);
}

/// A line the person sends that may be a command of the harness's own, and begin no turn.
const COMMAND_LINE: &[u8] = b"/a-command\r";

/// What a phone is told of a chat a relaunched window reattached to.
const NOT_KNOWN_SINCE_A_RESTART: &str = "after a restart purlis does not know what is typed in \
                                         this chat on your computer, so nothing was sent. Open \
                                         the chat there and send it a message, then send yours \
                                         again";

#[test]
fn a_message_from_a_phone_is_refused_where_words_typed_during_the_last_turn_are_not_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.operator_input(chat, b"half a thought").expect("typed");
    reports_event(&held, chat, Event::Stop);
    assert!(
        !held.tasks().ledger().keyed(chat),
        "the turn's end puts the keys behind it"
    );

    let why = refused_at_once(&held, chat);

    assert_eq!(why, WORDS_NOT_SENT);
    assert_eq!(host.typed(chat), [b"half a thought".to_vec()]);
}

#[test]
fn words_typed_during_a_turn_that_wrote_a_session_record_still_hold_a_phone_s_message_back() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.operator_input(chat, b"half a thought").expect("typed");
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Words);

    crate::smartclose::saved(
        &held,
        &purlis_core::hookwire::SessionSaved {
            chat,
            session_saved: plane.root.join("sessions").join("record.md"),
        },
    );
    reports_event(&held, chat, Event::Stop);

    assert_eq!(
        held.closing().left_in_prompt(chat),
        InPrompt::Words,
        "a record saved sends no words"
    );
    assert_eq!(refused_at_once(&held, chat), WORDS_NOT_SENT);
    assert_eq!(host.typed(chat), [b"half a thought".to_vec()]);
}

/// The person types `keys` in a chat at rest and presses Cancel on its smart close: what its
/// prompt was known to hold before that, and after.
fn left_around_a_cancel(keys: &[u8]) -> (InPrompt, InPrompt) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, keys).expect("typed");
    let before = held.closing().left_in_prompt(chat);

    crate::smartclose::cancel(&held, chat);

    (before, held.closing().left_in_prompt(chat))
}

#[test]
fn cancelling_a_smart_close_keeps_the_words_known_to_be_in_the_prompt() {
    assert_eq!(
        left_around_a_cancel(b"half a thought"),
        (InPrompt::Words, InPrompt::Words)
    );
}

#[test]
fn cancelling_a_smart_close_leaves_a_prompt_that_was_not_known_not_known() {
    assert_eq!(
        left_around_a_cancel(b"\x1b\x1b"),
        (InPrompt::NotKnown, InPrompt::NotKnown)
    );
}

#[test]
fn a_key_not_followed_during_a_turn_holds_a_phone_s_message_back_until_a_line_is_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    // Two lines, the second begun with Shift+Enter.
    held.operator_input(chat, b"one\x1b\rtwo").expect("typed");
    reports_event(&held, chat, Event::Stop);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);

    is_not_known_to_be_empty(&refused_at_once(&held, chat), Unsure::NotFollowed);

    // Done as told: the chat takes the person's line there, and the phone's after its turn.
    held.operator_input(chat, b"\r").expect("typed");
    reports_event(&held, chat, Event::UserPromptSubmit);
    reports_event(&held, chat, Event::Stop);
    let came_to = sent_from_a_phone_and_read(&held, chat, || {});
    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

/// A Codex chat in `held`, at rest.
fn a_codex_chat_at_rest(held: &Held, plane: &Plane) -> u32 {
    use purlis_core::hookwire::{Conversation, Report};
    let start = purlis_core::start::Start {
        profile: Some("cx".to_owned()),
        persona: Some("ops".to_owned()),
        name: "1".to_owned(),
        cwd: Some(plane.root.clone()),
        without_sandbox: Some(purlis_core::sandbox::OptOut { reason: None }),
        ..Default::default()
    };
    let ready = purlis_core::start::ready(&start, &plane.root).expect("the Codex chat starts");
    let chat = Chat {
        program: ready.program.clone(),
        cwd: ready.cwd.clone(),
        name: "1".to_owned(),
        resume: ready.session.clone(),
        profile: Some("cx".to_owned()),
        persona: Some("ops".to_owned()),
        ..Default::default()
    };
    let chat = held
        .chats()
        .start_ready(&chat, &ready, STARTING)
        .expect("it runs");
    for event in [Event::UserPromptSubmit, Event::Stop] {
        // Codex names no process of its own.
        held.hooks().board().reported(&Report {
            chat,
            event,
            conversation: Conversation::Unknown,
            pid: None,
            agent: None,
            detail: purlis_core::state::Detail::default(),
        });
    }
    chat
}

#[test]
fn a_quiet_time_after_ctrl_s_is_enough_only_where_the_harness_never_says_it_sits_idle() {
    let left_after = |held: &Held, chat: u32| {
        let closing = held.closing();
        closing.lines_lapse_when_at_rest_for(Duration::ZERO);
        held.operator_input(chat, b"a draft\x13").expect("typed");
        for line in [&b"one\r"[..], b"two\r"] {
            held.operator_input(chat, line).expect("typed");
            closing.own_turn_began(chat, std::time::Instant::now());
            closing.own_turn_ended(chat, std::time::Instant::now());
        }
        closing.left_in_prompt(chat)
    };

    let plane = a_plane_with_personas();
    let (planes, id, claude_code) = a_steward_chat(&Pretend::default(), &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, claude_code);
    assert_eq!(left_after(&held, claude_code), InPrompt::NotKnown);

    let plane = Plane::new().with_a_codex_persona();
    let planes = planes_on(&Pretend::default());
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let codex = a_codex_chat_at_rest(&held, &plane);
    assert_eq!(left_after(&held, codex), InPrompt::Nothing);
}

/// A chat at rest that a relaunched window reattached to, which its new host has run on.
fn a_chat_reattached(plane: &Plane) -> (Pretend, Planes, Arc<Held>, u32) {
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    let at_quit = held.chats().record();
    bounded("the app that went, closing its project", move || {
        drop((host, planes, held));
    });
    let relaunched = Pretend::default();
    relaunched.leaves_running(chat, None);
    let planes = planes_on(&relaunched);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    held.reopen(size, Ok(at_quit), purlis_core::reopen::Choice::ReopenAll);
    assert_eq!(relaunched.reattached(), [chat], "precondition: reattached");
    rests(&held, chat);
    (relaunched, planes, held, chat)
}

#[test]
fn a_chat_reattached_takes_a_phone_s_message_with_no_line_typed_where_the_host_knows_it_is_empty() {
    // #10601
    let plane = a_plane_with_personas();
    let (host, _planes, held, chat) = a_chat_reattached(&plane);
    host.prompts_hold(Some(PromptHolds::Nothing));

    let came_to = sent_from_a_phone_and_read(&held, chat, || {});

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
    assert_eq!(host.typed(chat).len(), 1, "purlis's own line, and no other");
}

#[test]
fn a_chat_reattached_is_refused_as_before_where_the_host_does_not_know_that_it_is_empty() {
    for holds in [
        None,
        Some(PromptHolds::NotKnown),
        Some(PromptHolds::Something),
    ] {
        let plane = a_plane_with_personas();
        let (host, _planes, held, chat) = a_chat_reattached(&plane);
        host.prompts_hold(holds);
        assert_eq!(
            refused_at_once(&held, chat),
            NOT_KNOWN_SINCE_A_RESTART,
            "{holds:?}"
        );
        assert!(host.typed(chat).is_empty(), "{holds:?}");
    }
}

#[test]
fn words_typed_since_a_chat_was_reattached_hold_a_phone_s_message_back_whatever_the_host_says() {
    let plane = a_plane_with_personas();
    let (host, _planes, held, chat) = a_chat_reattached(&plane);
    host.prompts_hold(Some(PromptHolds::Nothing));
    held.operator_input(chat, b"half a thought").expect("typed");
    assert_eq!(refused_at_once(&held, chat), WORDS_NOT_SENT);
    assert_eq!(host.typed(chat), [b"half a thought".to_vec()]);
}

#[test]
fn a_chat_reattached_with_its_prompt_not_seen_takes_a_phone_s_message_once_a_line_is_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    let at_quit = held.chats().record();
    bounded("the app that went, closing its project", move || {
        drop((host, planes, held));
    });

    let relaunched = Pretend::default();
    relaunched.leaves_running(chat, None);
    let planes = planes_on(&relaunched);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    held.reopen(size, Ok(at_quit), purlis_core::reopen::Choice::ReopenAll);
    assert_eq!(relaunched.reattached(), [chat], "precondition: reattached");
    rests(&held, chat);

    assert_eq!(refused_at_once(&held, chat), NOT_KNOWN_SINCE_A_RESTART);
    // Nor does a letter taken back say what was there before it.
    held.operator_input(chat, b"x").expect("typed");
    held.operator_input(chat, b"\x7f").expect("typed");
    assert_eq!(refused_at_once(&held, chat), NOT_KNOWN_SINCE_A_RESTART);

    held.operator_input(chat, b"go on\r").expect("typed");
    reports_event(&held, chat, Event::UserPromptSubmit);
    reports_event(&held, chat, Event::Stop);
    let came_to = sent_from_a_phone_and_read(&held, chat, || {});
    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_from_a_phone_is_refused_after_a_key_the_app_did_not_follow() {
    for key in [
        &b"\x1b\x1b"[..],
        b"\x1bp",
        b"\x12",
        b"\x0f",
        b"\x07",
        b"\x1a",
    ] {
        let plane = a_plane_with_personas();
        let host = Pretend::default();
        let (planes, id, chat) = a_steward_chat(&host, &plane);
        let held = planes.held(&id).expect("held");
        rests(&held, chat);
        held.operator_input(chat, key).expect("typed");
        held.operator_input(chat, b"\x03").expect("typed");

        let why = refused_at_once(&held, chat);

        is_not_known_to_be_empty(&why, Unsure::NotFollowed);
        assert_eq!(host.typed(chat), [key.to_vec(), b"\x03".to_vec()]);
    }
}

/// A helper of chat `chat` reported `event`: nothing the chat's own turn did.
fn a_helper_reports(held: &Held, chat: u32, event: Event) {
    use purlis_core::hookwire::{Conversation, Report};
    let report = Report {
        chat,
        event,
        conversation: Conversation::Unknown,
        pid: Some(4000 + chat),
        agent: Some("sub-1".to_owned()),
        detail: purlis_core::state::Detail::default(),
    };
    crate::dispatched::heard(held, &report);
}

/// A turn of chat `chat`'s own begins and ends, which may not be the one its line began: a phone's
/// message is still refused, until the person sends one line once it was at rest for the bound a
/// line is taken within, and its turn begins.
#[track_caller]
fn a_turn_leaves_it_not_known_until_a_line_of_its_own(held: &Held, chat: u32, cause: Unsure) {
    reports_event(held, chat, Event::UserPromptSubmit);
    reports_event(held, chat, Event::Stop);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);
    is_not_known_to_be_empty(&refused_at_once(held, chat), cause);

    held.closing().lines_lapse_when_at_rest_for(Duration::ZERO);
    held.operator_input(chat, b"go on\r").expect("typed");
    reports_event(held, chat, Event::UserPromptSubmit);
    reports_event(held, chat, Event::Stop);
    let came_to = sent_from_a_phone_and_read(held, chat, || {});
    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_line_sent_during_a_turn_holds_a_phone_s_message_back_until_one_sent_at_rest_begins_a_turn() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.operator_input(chat, COMMAND_LINE).expect("typed");
    reports_event(&held, chat, Event::Stop);
    is_not_known_to_be_empty(&refused_at_once(&held, chat), Unsure::SentInATurn);
    assert_eq!(host.typed(chat), [COMMAND_LINE.to_vec()]);

    a_turn_leaves_it_not_known_until_a_line_of_its_own(&held, chat, Unsure::SentInATurn);
}

#[test]
fn two_lines_sent_in_one_turn_are_not_both_taken_by_the_next_turn() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.operator_input(chat, b"go on\r").expect("typed");
    held.operator_input(chat, COMMAND_LINE).expect("typed");
    reports_event(&held, chat, Event::Stop);

    a_turn_leaves_it_not_known_until_a_line_of_its_own(&held, chat, Unsure::SentInATurn);
}

#[test]
fn a_second_line_sent_before_the_first_one_s_turn_is_heard_is_not_taken_by_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, b"go on\r").expect("typed");
    held.operator_input(chat, COMMAND_LINE).expect("typed");

    a_turn_leaves_it_not_known_until_a_line_of_its_own(
        &held,
        chat,
        Unsure::SentBeforeAnotherWasTaken,
    );
}

/// A turn of chat `chat`'s ends, the person sends a line, and the turn of one sent before it begins
/// and ends: what the prompt is known to hold is not that line's to say.
#[track_caller]
fn a_line_sent_before_an_earlier_one_s_turn_is_not_taken_by_it(held: &Held, chat: u32) {
    reports_event(held, chat, Event::UserPromptSubmit);
    reports_event(held, chat, Event::Stop);
    held.operator_input(chat, COMMAND_LINE).expect("typed");
    reports_event(held, chat, Event::UserPromptSubmit);
    reports_event(held, chat, Event::Stop);

    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);
    is_not_known_to_be_empty(
        &refused_at_once(held, chat),
        Unsure::SentBeforeAnotherWasTaken,
    );
}

#[test]
fn a_line_sent_between_the_turns_of_two_others_is_not_taken_by_the_second_one_s() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, b"one\r").expect("typed");
    held.operator_input(chat, b"two\r").expect("typed");

    a_line_sent_before_an_earlier_one_s_turn_is_not_taken_by_it(&held, chat);
}

#[test]
fn a_line_sent_between_the_turns_of_purlis_s_line_and_another_is_not_taken_by_the_second_one_s() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.type_in_turn(chat, b"\x1b[200~A task reported.\x1b[201~\r")
        .expect("typed");
    held.operator_input(chat, b"one\r").expect("typed");

    a_line_sent_before_an_earlier_one_s_turn_is_not_taken_by_it(&held, chat);
}

#[test]
fn a_turn_the_chat_s_own_work_may_have_begun_takes_no_line_the_person_sent() {
    use purlis_core::hookwire::{Conversation, Report};
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    let ended = Report {
        chat,
        event: Event::Stop,
        conversation: held
            .board()
            .conversation(chat)
            .map_or(Conversation::Unknown, Conversation::Named),
        pid: Some(4000 + chat),
        agent: None,
        detail: purlis_core::state::Detail {
            own_work: purlis_core::ownwork::Said {
                monitors: 1,
                ..purlis_core::ownwork::Said::default()
            },
            ..purlis_core::state::Detail::default()
        },
    };
    held.hooks().board().reported(&ended);
    crate::dispatched::heard(&held, &ended);
    assert!(
        held.board().glance(chat).wakes_on_its_own_work,
        "precondition: its own work may wake it"
    );
    held.operator_input(chat, COMMAND_LINE).expect("typed");

    a_turn_leaves_it_not_known_until_a_line_of_its_own(&held, chat, Unsure::SentWithWorkOut);
}

#[test]
fn a_turn_purlis_s_line_may_have_begun_takes_no_line_the_person_sent() {
    for purlis_first in [true, false] {
        let plane = a_plane_with_personas();
        let host = Pretend::default();
        let (planes, id, chat) = a_steward_chat(&host, &plane);
        let held = planes.held(&id).expect("held");
        rests(&held, chat);
        let purlis_types = || {
            held.type_in_turn(chat, b"\x1b[200~A task reported.\x1b[201~\r")
                .expect("typed");
        };
        if purlis_first {
            purlis_types();
        }
        held.operator_input(chat, COMMAND_LINE).expect("typed");
        if !purlis_first {
            purlis_types();
        }

        a_turn_leaves_it_not_known_until_a_line_of_its_own(
            &held,
            chat,
            Unsure::SentBeforeAnotherWasTaken,
        );
    }
}

#[test]
fn a_helper_s_turn_leaves_a_line_sent_waiting_for_the_chat_s_own() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, COMMAND_LINE).expect("typed");

    a_helper_reports(&held, chat, Event::UserPromptSubmit);
    a_helper_reports(&held, chat, Event::Stop);

    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);
    is_not_known_to_be_empty(&refused_at_once(&held, chat), Unsure::NotTakenYet);
}

/// What a chat's prompt is known to hold after `keys`, each one write, typed during a turn of its
/// that has since ended. `asks` is whether its harness showed a prompt of its own once the first
/// of them was typed.
fn left_by_a_turn_with(keys: &[&[u8]], asks: bool) -> InPrompt {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    for (at, key) in keys.iter().enumerate() {
        held.operator_input(chat, key).expect("typed");
        if at == 0 && asks {
            reports_event(&held, chat, Event::Notification);
            assert!(held.hooks().board().waits_on_its_prompt(chat));
        }
    }
    reports_event(&held, chat, Event::Stop);
    held.closing().left_in_prompt(chat)
}

#[test]
fn a_turn_the_person_stopped_leaves_the_prompt_not_known_though_it_was_empty() {
    let cases: [&[&[u8]]; 4] = [
        &[b"half a thought", b"\x03"],
        &[b"x", b"\x7f", b"\x03"],
        &[b"\x03"],
        &[b"\x1b"],
    ];
    for keys in cases {
        let left = left_by_a_turn_with(keys, false);
        assert_eq!(left, InPrompt::NotKnown, "{keys:?}");
    }
    // Stopped at a question its harness asked.
    for key in [&b"\x03"[..], b"\x1b"] {
        let left = left_by_a_turn_with(&[b"\r", key], true);
        assert_eq!(left, InPrompt::NotKnown, "{key:?}");
    }
}

#[test]
fn a_turn_purlis_stopped_leaves_the_prompt_not_known() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    held.type_in_turn(chat, purlis_core::dispatched::INTERRUPT)
        .expect("typed");
    reports_event(&held, chat, Event::Stop);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::NotKnown);
}

/// Chat `chat`'s own run reports `event` with `detail`, to the board and to the app.
fn reports_with(held: &Held, chat: u32, event: Event, detail: purlis_core::state::Detail) {
    use purlis_core::hookwire::{Conversation, Report};
    let report = Report {
        chat,
        event,
        conversation: held
            .board()
            .conversation(chat)
            .map_or(Conversation::Unknown, Conversation::Named),
        pid: Some(4000 + chat),
        agent: None,
        detail,
    };
    held.hooks().board().reported(&report);
    crate::dispatched::heard(held, &report);
}

#[test]
fn ctrl_c_at_rest_is_trusted_unless_a_turn_ended_with_work_out_or_went_on() {
    use purlis_core::state::Detail;
    let work_out = Detail {
        helpers_at_work: true,
        ..Detail::default()
    };
    let went_on = Detail {
        went_on: true,
        ..Detail::default()
    };
    for (detail, left) in [
        (Detail::default(), InPrompt::Nothing),
        (work_out, InPrompt::NotKnown),
        (went_on, InPrompt::NotKnown),
    ] {
        let plane = a_plane_with_personas();
        let host = Pretend::default();
        let (planes, id, chat) = a_steward_chat(&host, &plane);
        let held = planes.held(&id).expect("held");
        reports_event(&held, chat, Event::UserPromptSubmit);
        reports_with(&held, chat, Event::Stop, detail.clone());
        // A turn after it, which leaves none of that work out.
        reports_event(&held, chat, Event::UserPromptSubmit);
        reports_event(&held, chat, Event::Stop);
        assert!(!held.board().glance(chat).wakes_on_its_own_work);
        held.closing().lines_lapse_when_at_rest_for(Duration::ZERO);

        held.operator_input(chat, b"half a thought").expect("typed");
        held.operator_input(chat, b"\x03").expect("typed");

        assert_eq!(held.closing().left_in_prompt(chat), left, "{detail:?}");
    }
}

#[test]
fn a_chat_said_to_sit_idle_after_its_turn_was_stopped_runs_none() {
    for idle in [true, false] {
        let plane = a_plane_with_personas();
        let host = Pretend::default();
        let (planes, id, chat) = a_steward_chat(&host, &plane);
        let held = planes.held(&id).expect("held");
        held.closing().lines_lapse_when_at_rest_for(Duration::ZERO);
        reports_event(&held, chat, Event::UserPromptSubmit);
        held.operator_input(chat, b"\x1b").expect("typed");
        if idle {
            let detail = purlis_core::state::Detail {
                idle: true,
                ..purlis_core::state::Detail::default()
            };
            reports_with(&held, chat, Event::Notification, detail);
        } else {
            the_board_hears(&held, chat, Event::Stop);
        }

        held.operator_input(chat, b"go on\r").expect("typed");
        reports_event(&held, chat, Event::UserPromptSubmit);
        assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Nothing);
        reports_event(&held, chat, Event::Stop);
        held.operator_input(chat, b"half a thought").expect("typed");
        held.operator_input(chat, b"\x03").expect("typed");
        let known = held.closing().left_in_prompt(chat) == InPrompt::Nothing;
        assert_eq!(known, idle);
    }
}

#[test]
fn a_prompt_heard_late_clears_the_line_of_its_own_run_alone() {
    use crate::hooks::PromptUnheard;
    use purlis_core::hookwire::{Conversation, PromptHeardLate, Speaker};
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, b"go on\r").expect("typed");
    reports_event(&held, chat, Event::Stop);
    let own = 4000 + chat;
    for (pid, left) in [(own + 1, InPrompt::NotKnown), (own, InPrompt::Nothing)] {
        let late = PromptHeardLate {
            chat,
            speaker: Speaker {
                pid: Some(pid),
                conversation: held
                    .board()
                    .conversation(chat)
                    .map_or(Conversation::Unknown, Conversation::Named),
            },
        };
        held.hooks()
            .prompt_unheard_as_the_socket_does(PromptUnheard::Late(late));
        assert_eq!(held.closing().left_in_prompt(chat), left);
    }
}

#[test]
fn a_prompt_made_up_and_then_heard_leaves_the_next_line_one_sent_at_rest() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.operator_input(chat, b"go on\r").expect("typed");
    // A tool says a turn runs whose prompt was not heard, and then it is.
    held.hooks()
        .prompt_unheard_as_the_socket_does(crate::hooks::PromptUnheard::MadeUp { chat });
    reports_event(&held, chat, Event::UserPromptSubmit);
    runs_a_command(&held, chat, None);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Nothing);
    reports_event(&held, chat, Event::UserPromptSubmit);
    reports_event(&held, chat, Event::Stop);

    held.operator_input(chat, b"and on\r").expect("typed");
    reports_event(&held, chat, Event::UserPromptSubmit);
    assert_eq!(held.closing().left_in_prompt(chat), InPrompt::Nothing);
}

#[test]
fn an_option_picked_in_a_prompt_its_harness_shows_sends_nothing_typed_before() {
    let cases: [(&[&[u8]], InPrompt); 3] = [
        // Words typed before its harness asked are still in its prompt.
        (&[b"half a thought", b"\x1b[B", b"\r"], InPrompt::NotKnown),
        (&[b"\r", b"\x1b[B", b"\r"], InPrompt::Nothing),
        // A line of words is no option: it may have been sent.
        (&[b"\r", COMMAND_LINE], InPrompt::NotKnown),
    ];
    for (keys, left) in cases {
        assert_eq!(left_by_a_turn_with(keys, true), left, "{keys:?}");
    }
}

#[test]
fn a_message_from_a_phone_is_refused_where_a_prompt_purlis_typed_waits_to_be_sent() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.closing().put_in_prompt(chat);

    // Backspace takes back what the person typed, and never says that this went.
    held.operator_input(chat, b"\x7f").expect("typed");
    assert_eq!(
        refused_at_once(&held, chat),
        "this chat has a prompt waiting to be sent on your computer, so nothing was sent. Open \
         the chat there and press Enter to send it or Ctrl+C to clear it, then send yours again"
    );

    held.operator_input(chat, b"\x03").expect("typed");
    let came_to = sent_from_a_phone_and_read(&held, chat, || {});
    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_from_a_phone_reaches_a_chat_whose_prompt_was_answered_with_a_digit() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    reports_event(&held, chat, Event::UserPromptSubmit);
    reports_event(&held, chat, Event::Notification);
    assert!(held.hooks().board().waits_on_its_prompt(chat));
    held.operator_input(chat, b"1").expect("typed");
    reports_event(&held, chat, Event::Stop);
    assert_eq!(
        held.closing().left_in_prompt(chat),
        InPrompt::Nothing,
        "the digit went to the prompt its harness showed"
    );

    let came_to = sent_from_a_phone_and_read(&held, chat, || {});

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_from_a_phone_to_a_hibernated_chat_says_so_and_not_that_its_program_ended() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.hibernated().asleep(
        chat,
        crate::hibernation::By::Operator,
        crate::chats::Own::default(),
    );
    // A hibernated chat's program has ended too: which of the two is said is the point.
    held.hooks().board().exited(chat, Some(0));

    let why = refused_at_once(&held, chat);

    assert_eq!(
        why,
        "this chat is hibernated, so nothing was sent. Resume it on your computer, then send it \
         again"
    );
}

#[test]
fn a_message_from_a_phone_is_refused_at_once_after_a_line_the_app_did_not_follow() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    // Its Enter empties the prompt, and a command may change what the prompt shows.
    held.operator_input(chat, COMMAND_LINE).expect("typed");
    // A key after it says no more: what the phone is told to do has to be more than that.
    held.operator_input(chat, b"\x1b").expect("typed");

    let why = refused_at_once(&held, chat);
    is_not_known_to_be_empty(&why, Unsure::NotFollowed);

    // Two lines sent, and one turn: which of them began it is not known. The next one's is.
    held.operator_input(chat, b"go on\r").expect("typed");
    a_turn_leaves_it_not_known_until_a_line_of_its_own(
        &held,
        chat,
        Unsure::SentBeforeAnotherWasTaken,
    );
}

#[test]
fn a_message_from_a_phone_is_refused_at_once_where_the_chat_s_program_ended() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    held.hooks().board().exited(chat, Some(1));

    let why = refused_at_once(&held, chat);

    assert!(why.contains("Start it again on your computer"), "{why}");
}

#[test]
fn a_message_from_a_phone_reaches_a_chat_shown_as_failed_for_a_task_of_its() {
    use purlis_core::state::{FailedTask, HowFailed};
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    let failed = FailedTask::new("r-1", "check prod", HowFailed::Unreported, "");
    assert!(held.hooks().board().task_failed(chat, failed));

    let came_to = sent_from_a_phone_and_read(&held, chat, || {});

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_from_a_phone_reaches_a_chat_brought_back_by_a_relaunch_once_it_is_heard() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    let at_quit = held.chats().record();
    purlis_core::reopen::write(held.root(), &at_quit).expect("the record is written");
    let read = purlis_core::reopen::read_or_refusal(held.root());
    bounded("the app that quit, closing its project", move || {
        drop((host, planes, held));
    });

    let relaunched = Pretend::default();
    let planes = planes_on(&relaunched);
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    held.reopen(size, read, purlis_core::reopen::Choice::ReopenAll);
    let chat = held.chats().open_now().first().expect("it is back").session;

    // Sent while its program is still starting: kept until its harness is heard from.
    let came_to = sent_from_a_phone_and_read(&held, chat, || {
        reports_event(&held, chat, Event::SessionStart);
    });

    assert!(matches!(came_to, AskOutcome::Done {}), "{came_to:?}");
}

#[test]
fn a_message_taken_back_after_a_turn_began_does_not_read_as_delivered() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);

    std::thread::scope(|scope| {
        let sending =
            scope.spawn(|| crate::dispatched::from_a_phone(&held, chat, "go on".to_owned(), None));
        until_typed(&held, chat);
        // A turn that never hands the message over.
        let run = held.chats().run_of(chat).expect("a run");
        held.tasks()
            .ledger()
            .keep_turns(|turns| turns.turn_began(chat, &run));
        assert_eq!(
            kept(&held, chat),
            [from_the_phone("go on", Delivery::Waiting)],
            "no hook read it"
        );
        crate::dispatched::line_not_taken(&held, chat);
        let came_to = sending.join().expect("answered");
        assert!(matches!(came_to, AskOutcome::Refused { .. }), "{came_to:?}");
    });
    assert_eq!(kept(&held, chat), []);
}

#[test]
fn a_value_remembered_after_a_long_question_was_asked_shows_no_part_of_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    // Built from parts so no line of this file holds the value whole. It stands across where a
    // report's text of this length has its middle cut out, a quarter of the way in.
    let head = "Tq remembered later";
    let value = format!("{head}{}", " and its many words".repeat(4));
    let before = purlis_core::handoff::MOST_REPORT_BYTES / 4 - 30;
    let question = format!("{}{value}{}", "a".repeat(before), " or b".repeat(1000));
    let summary = purlis_core::handback::last_message_summary(Some(&question));
    assert!(
        summary.contains(head) && !summary.contains(&value),
        "a cut in the middle parts the value"
    );

    puts_out(&held, chat, Output::asking(&question));
    // As a server of before an update sent it.
    puts_out(&held, chat, Output::Asking { question: summary });
    let titles = |held: &Held| -> Vec<Option<String>> {
        kept(held, chat)
            .into_iter()
            .map(|kind| match kind {
                Kind::Ask { title, .. } => Some(title),
                Kind::Withheld => None,
                other => panic!("an ask, not {other:?}"),
            })
            .collect()
    };
    assert_eq!(titles(&held).len(), 2, "both are kept");
    purlis_core::secrets::seen::remember(&value);
    for title in titles(&held).into_iter().flatten() {
        assert!(!title.contains(head), "the value's head is shown");
    }
}

/// What a phone is told chat `chat`'s Chat state is, and when it came into it.
fn told_state(held: &Held, chat: u32) -> (Option<String>, Option<u64>) {
    let about = crate::phonereads::told_about(held, &held.chats().open_now());
    let one = about.into_iter().find(|one| one.chat == chat);
    let one = one.expect("the chat is told of");
    (one.chat_state, one.last)
}

/// The window's page last told chat `chat`'s Chat state as `state`.
fn the_page_told(held: &Held, chat: u32, state: &str) {
    held.shown_for_phones()
        .told(&[crate::phonereads::ChatStateForAPhone {
            session: chat,
            state: state.to_owned(),
            since: Some(1_797_500_014_250.0),
        }]);
}

/// A page nobody looks at tells its states late: the phone goes by the board, as a send does.
#[test]
fn a_chat_whose_turn_began_since_the_page_told_its_state_is_told_to_a_phone_as_working() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    the_page_told(&held, chat, "needs");
    let as_told = (Some("needs".to_owned()), Some(1_797_500_014));
    assert_eq!(told_state(&held, chat), as_told, "it waits, as told");

    works(&held, chat);

    assert_eq!(
        told_state(&held, chat),
        (Some("working".to_owned()), None),
        "and when its turn began is not known"
    );
}

/// Chat `chat`, which waits on the person, begins a turn nobody typed.
fn a_background_turn_begins(held: &Held, chat: u32) {
    use purlis_core::hookwire::{Conversation, Report};
    let conversation = held
        .board()
        .conversation(chat)
        .map_or(Conversation::Unknown, Conversation::Named);
    let report = Report {
        chat,
        event: Event::UserPromptSubmit,
        conversation,
        pid: Some(4000 + chat),
        agent: None,
        detail: purlis_core::state::Detail::default(),
    };
    let waits = purlis_core::state::Waits {
        background_turn: true,
        ..purlis_core::state::Waits::default()
    };
    held.hooks().board().reported_while(&report, waits);
    assert!(
        held.hooks().board().background_turn(chat),
        "it runs over the wait"
    );
}

#[test]
fn a_message_refused_during_a_background_turn_says_the_chat_still_waits_for_the_person() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    rests(&held, chat);
    the_page_told(&held, chat, "needs");
    a_background_turn_begins(&held, chat);

    let (state, _) = told_state(&held, chat);
    assert_eq!(state.as_deref(), Some("needs"), "its wait on them stands");
    let came_to = crate::dispatched::from_a_phone(&held, chat, "go on".to_owned(), None);
    let AskOutcome::Refused { why } = came_to else {
        panic!("a chat in a turn is sent nothing: {came_to:?}");
    };
    assert!(why.contains("still waits for you"), "{why}");
    assert_eq!(kept(&held, chat), [], "nothing was sent");
}

#[test]
fn a_task_is_kept_as_started_and_with_the_first_line_of_its_report() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    let the_task = |held: &Held| match kept(held, steward).as_slice() {
        [Kind::Task { chat, name, ended }] => (*chat, name.clone(), ended.clone()),
        other => panic!("one task, not {other:?}"),
    };
    let (chat, name, ended) = the_task(&held);
    assert_eq!((chat, ended), (task, None));
    assert!(name.contains("check prod"), "{name}");

    reports(&held, &id, task);
    let (_, _, ended) = the_task(&held);
    let TaskEnded { outcome, says } = ended.expect("it reported");
    assert_eq!(outcome, "done");
    assert!(says.is_some_and(|says| !says.is_empty() && !says.contains('\n')));
}

/// What chat `asker`'s one task is kept as having said, where it ended and reads at all.
fn the_task_says(held: &Held, asker: u32) -> Option<String> {
    match kept(held, asker).as_slice() {
        [Kind::Task { ended, .. }] => ended.clone().expect("it ended").says,
        [Kind::Withheld] => None,
        other => panic!("one task, not {other:?}"),
    }
}

#[test]
fn a_value_remembered_between_a_long_last_message_and_its_report_shows_no_part_of_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    // Built from parts so no line of this file holds the value whole. It stands across where the
    // report's middle is cut out, a quarter of the way in.
    let head = "Yp remembered later";
    let value = format!("{head}{}", " and its many words".repeat(4));
    let before = purlis_core::handoff::MOST_REPORT_BYTES / 4 - 30;
    let last = format!("{}{value}{}", "a".repeat(before), " or b".repeat(1000));
    puts_out(&held, task, Output::last_message(&last).expect("a message"));
    // Remembered before the report is made, and too late for the message, whose middle is gone.
    purlis_core::secrets::seen::remember(&value);
    let summary = held.tasks().ledger().last_said(task).map(str::to_owned);
    let summary = summary.expect("what it said last");
    assert!(
        summary.contains(head) && !summary.contains(&value),
        "the cut in its middle parts the value"
    );

    crate::handoff::made_from_last_message(&held, task, Some(&summary));
    let kept = kept_as_cut(&held, steward);
    let [Kind::Task { ended, .. }] = &kept[..] else {
        panic!("one task, not {kept:?}");
    };
    let ended = ended.as_ref().expect("how it ended is kept");
    assert_eq!(ended.says.as_deref().map(str::len), None, "no first line");
}

#[test]
fn a_report_made_from_what_an_earlier_run_said_last_is_kept_without_its_first_line() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    let said = "Checked: 3 errors.";
    // As a chat started again keeps what its earlier run said: with nothing of when it was heard.
    held.tasks()
        .ledger()
        .said_again(task, vec![said.to_owned()]);
    assert_eq!(held.tasks().ledger().last_said(task), Some(said));

    crate::handoff::made_from_last_message(&held, task, Some(said));
    let kept = kept(&held, steward);
    assert!(
        matches!(&kept[..], [Kind::Task { ended: Some(_), .. }]),
        "how it ended is kept: {kept:?}"
    );
    assert_eq!(the_task_says(&held, steward), None);
}

#[test]
fn a_report_made_from_what_the_task_s_own_run_said_last_is_kept_with_its_first_line() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    let said = "Checked: 3 errors.";
    puts_out(&held, task, Output::last_message(said).expect("a message"));

    crate::handoff::made_from_last_message(&held, task, Some(said));
    assert_eq!(the_task_says(&held, steward).as_deref(), Some(said));
}

#[test]
fn a_report_made_from_other_words_than_its_run_said_last_is_kept_without_its_first_line() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    // Its own run said something, and the report is made from something else.
    let last = Output::last_message("Checked again: none.").expect("a message");
    puts_out(&held, task, last);

    crate::handoff::made_from_last_message(&held, task, Some("Checked: 3 errors."));
    let kept = kept(&held, steward);
    assert!(
        matches!(&kept[..], [Kind::Task { ended: Some(_), .. }]),
        "how it ended is kept: {kept:?}"
    );
    assert_eq!(the_task_says(&held, steward), None);
}

/// Chat `chat` asks to run `command`, and the record hears of it.
fn asks_to_run(held: &Held, chat: u32, command: &str) {
    raises(held, chat, command);
    held.hooks().asks_teller()();
}

/// Chat `chat` asks to run `command`, and the record has not heard of it yet.
fn raises(held: &Held, chat: u32, command: &str) {
    let payload = serde_json::json!({
        "session_id": "s",
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": command},
    });
    held.hooks()
        .asks()
        .raise(
            &chat.to_string(),
            purlis_core::harness::hooked::Source::ClaudeCode,
            &payload,
            std::time::Instant::now(),
        )
        .expect("it is held");
}

/// The title of the one ask `kept` holds, or none where it is withheld.
fn the_title(kept: &[Kind]) -> Option<String> {
    match kept {
        [Kind::Ask { title, .. }] => Some(title.clone()),
        [Kind::Withheld] => None,
        other => panic!("one ask, not {other:?}"),
    }
}

#[test]
fn a_value_remembered_after_an_ask_s_title_was_cut_shows_no_part_of_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    // Built from parts so no line of this file holds the value whole.
    let head = "Qd remembered later";
    let value = format!("{head}{}", " and its many words".repeat(15));
    asks_to_run(&held, chat, &format!("deploy --as '{value}'"));
    let title = the_title(&kept_as_cut(&held, chat)).expect("it is shown");
    assert!(
        title.contains(head) && title.ends_with('…'),
        "the title is cut inside the value"
    );

    purlis_core::secrets::seen::remember(&value);
    assert_eq!(the_title(&kept(&held, chat)), None);
}

#[test]
fn a_value_remembered_between_an_ask_s_title_being_cut_and_kept_shows_no_part_of_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let head = "Qe remembered in between";
    let value = format!("{head}{}", " and its many words".repeat(15));
    raises(&held, chat, &format!("deploy --as '{value}'"));
    let asking = held.asks();
    let title = &asking.asks[0].says;
    assert!(
        title.contains(head) && title.ends_with('…'),
        "the title is cut inside the value"
    );

    purlis_core::secrets::seen::remember(&value);
    held.hooks().asks_teller()();
    assert_eq!(the_title(&kept(&held, chat)), None);
}

#[test]
fn a_value_with_a_tab_remembered_after_an_ask_s_title_was_put_on_one_line_shows_no_part_of_it() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let value = format!("Qf remembered\t{}", "later, with a tab");
    asks_to_run(&held, chat, &format!("deploy --as '{value}'"));
    let title = the_title(&kept_as_cut(&held, chat)).expect("it is shown");
    assert!(
        title.contains("Qf remembered later, with a tab"),
        "its tab is a space in the title"
    );

    purlis_core::secrets::seen::remember(&value);
    assert_eq!(the_title(&kept(&held, chat)), None);
}

#[test]
fn an_ask_that_says_its_command_word_for_word_still_reads_once_a_value_is_remembered() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let value = ["Qg", "remembered later"].concat();
    asks_to_run(&held, chat, &format!("deploy --as '{value}' now"));
    purlis_core::secrets::seen::remember(&value);
    let title = the_title(&kept(&held, chat)).expect("it is shown, masked");
    assert!(
        title.contains("deploy --as") && title.contains("now") && !title.contains(&value),
        "the value alone is masked: {title}"
    );
}

#[test]
fn an_ask_past_its_deadline_that_has_not_lapsed_yet_is_not_kept_as_over() {
    use purlis_core::harness::hooked::{HOOK_TIMEOUT, Source};
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let outcomes = || -> Vec<Option<String>> {
        kept(&held, chat)
            .into_iter()
            .map(|kind| match kind {
                Kind::Ask { outcome, .. } => outcome,
                other => panic!("an ask, not {other:?}"),
            })
            .collect()
    };
    let payload = serde_json::json!({
        "session_id": "s",
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo publish"},
    });
    // Its hook has run for all but two seconds of what it may, so its deadline is soon.
    let margin = purlis_core::harness::model::HOOK_MARGIN;
    let ran_for = HOOK_TIMEOUT
        .checked_sub(margin + Duration::from_secs(2))
        .expect("a hook may run longer");
    let asks = held.hooks().asks();
    let raised = asks
        .raise_after(
            &chat.to_string(),
            Source::ClaudeCode,
            &payload,
            ran_for,
            std::time::Instant::now(),
        )
        .expect("it is held")
        .raised;
    held.hooks().asks_teller()();
    assert_eq!(outcomes(), [None], "it is kept as open");

    let started = std::time::Instant::now();
    while !asks.pending(std::time::Instant::now()).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10), "no deadline");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        asks.lapsed(std::time::Instant::now()).is_empty(),
        "nothing let it lapse yet"
    );
    held.hooks().asks_teller()();
    assert_eq!(outcomes(), [None], "it is about to lapse");

    asks.lapse(&raised.id, std::time::Instant::now());
    held.hooks().asks_teller()();
    assert_eq!(outcomes(), [None], "it can be answered still");
}

#[test]
fn an_open_ask_still_waits_though_a_teller_that_read_none_tells_after_it_was_kept() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let asks_now = || held.asks();
    let outcomes = || -> Vec<Option<String>> {
        kept(&held, chat)
            .into_iter()
            .map(|kind| match kind {
                Kind::Ask { outcome, .. } => outcome,
                other => panic!("an ask, not {other:?}"),
            })
            .collect()
    };
    let none_yet = asks_now();
    let payload = serde_json::json!({
        "session_id": "s",
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo publish"},
    });
    let raised = held
        .hooks()
        .asks()
        .raise(
            &chat.to_string(),
            purlis_core::harness::hooked::Source::ClaudeCode,
            &payload,
            std::time::Instant::now(),
        )
        .expect("it is held")
        .raised;
    held.hooks().asks_teller()();
    assert_eq!(outcomes(), [None], "it is kept as open");
    let one_open = asks_now();
    assert_eq!((none_yet.asks.len(), one_open.asks.len()), (0, 1));

    held.hooks().tells_late(none_yet);
    assert_eq!(outcomes(), [None], "it waits still");

    // Nor is one that is over open again, told of by a teller that read it while it waited.
    assert!(held.hooks().asks().withdraw(&raised.id));
    held.hooks().tells_late(one_open);
    assert_eq!(outcomes(), [Some("no longer waiting".to_owned())]);
}

#[test]
fn an_ask_is_kept_with_the_answer_it_was_given() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let payload = serde_json::json!({
        "session_id": "s",
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo publish"},
    });
    let raised = held
        .hooks()
        .asks()
        .raise(
            &chat.to_string(),
            purlis_core::harness::hooked::Source::ClaudeCode,
            &payload,
            std::time::Instant::now(),
        )
        .expect("it is held")
        .raised;
    held.hooks().asks_teller()();
    let the_ask = |held: &Held| match kept(held, chat).as_slice() {
        [
            Kind::Ask {
                ask,
                title,
                outcome,
            },
        ] => (ask.clone(), title.clone(), outcome.clone()),
        other => panic!("one ask, not {other:?}"),
    };
    let (ask, title, outcome) = the_ask(&held);
    assert_eq!((ask, outcome), (raised.id.to_string(), None));
    assert!(title.contains("cargo publish"), "{title}");

    let allow = raised
        .ask
        .options
        .iter()
        .find(|one| one.kind == purlis_core::harness::model::ChoiceKind::Allow)
        .expect("an allow");
    held.answer_ask(chat, &raised.id.to_string(), &allow.id)
        .expect("it is answered");
    assert_eq!(the_ask(&held).2, Some(allow.label.clone()));
}
