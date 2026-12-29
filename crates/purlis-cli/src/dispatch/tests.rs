// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// **A sender kept from the queue is pointed to the tools only where they queue** (#3914):
/// the command, in a chat whose harness runs purlis's tools outside its sandbox (Claude
/// Code). The tools themselves, and the command under Codex or opencode, whose wrap holds
/// the tools too, are told to send it again once the app answers, and nothing else.
#[test]
fn a_sender_kept_from_the_queue_is_pointed_to_the_tools_only_where_they_queue() {
    use super::Via;
    use purlis_core::dispatchqueue::{ToolPath, Unqueued};
    let kept = || Unqueued::Unreachable(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    let tool = "with purlis's dispatch tool for it, which queues it";
    let command_in_claude = super::not_queued_for(&kept(), Via::Command, ToolPath::Queues);
    assert!(command_in_claude.contains(tool), "{command_in_claude}");
    for (via, tools) in [
        (Via::Tool, ToolPath::Queues),
        (Via::Command, ToolPath::KeptOut),
        (Via::Tool, ToolPath::KeptOut),
    ] {
        let said = super::not_queued_for(&kept(), via, tools);
        assert!(!said.contains("tool"), "{said}");
        assert!(
            said.contains("Send it again once the app answers."),
            "{said}"
        );
        assert!(said.contains("Nothing was sent."), "{said}");
    }
}

/// **A `--long`-first line reaches no subcommand** (#3905): `Bash(purlis dispatch --long *)`
/// is pre-allowed for Claude Code, and it allows the task and nothing else only because the
/// command's arguments and its subcommands exclude each other
/// (`args_conflicts_with_subcommands`). So a subcommand after `--long` is no command at all,
/// and `--long` is a task's flag, never a subcommand's.
#[test]
fn a_long_first_line_reaches_no_subcommand() {
    for words in [
        vec!["purlis", "dispatch", "--long", "cancel", "9"],
        vec!["purlis", "dispatch", "--long", "close", "9"],
        vec![
            "purlis",
            "dispatch",
            "--long",
            "report",
            "--outcome",
            "done",
            "x",
        ],
        vec!["purlis", "dispatch", "--long", "tell", "9", "x"],
        vec!["purlis", "dispatch", "cancel", "9", "--long"],
    ] {
        assert!(crate::parsing::parsed(&words).is_err(), "{words:?}");
    }
    for words in [
        vec!["purlis", "dispatch", "--long", "--name", "x"],
        vec!["purlis", "dispatch", "--name", "x", "--long"],
        vec![
            "purlis", "dispatch", "--long", "--to", "devops", "--name", "x",
        ],
    ] {
        assert!(crate::parsing::parsed(&words).is_ok(), "{words:?}");
    }
}

use super::*;

#[test]
fn a_refused_message_is_said_whole_however_long_the_app_s_sentence_is() {
    // What the app answers `tell`, `answer`, `note`, `ask`, `wait` and `cancel` with when it
    // refuses. Each ends with what to do instead, and none is cut.
    let refusals = [
        purlis_core::dispatchtalk::no_question("check the queue", 9),
        purlis_core::dispatched::not_yours(9),
        purlis_core::dispatched::asked_by_the_person(9),
        purlis_core::dispatchtalk::NO_ASKING_CHAT.to_owned(),
        purlis_core::dispatchtalk::ALREADY_REPORTED.to_owned(),
        purlis_core::dispatchtalk::ASKED_BY_THE_PERSON.to_owned(),
        purlis_core::dispatched::being_stopped("check the queue", 9),
    ];
    let longest = refusals
        .iter()
        .map(|why| why.chars().count())
        .max()
        .expect("some");
    assert!(longest > purlis_core::shown::DISPLAY_LIMIT, "{longest}");
    for why in refusals {
        let said = task_refused(&why);
        assert_eq!(said, format!("{SAYS} {why}"));
        assert!(!said.contains('…') && !said.contains('\n'), "{said}");
    }
}

#[test]
fn a_refusal_longer_than_a_name_s_budget_is_said_whole_and_on_one_line() {
    // The longest refusal a dispatch has: what an unattended chat with no standing grant
    // is told. It ends with what to do, which is the part a cut would lose.
    let why = purlis_core::dispatchunattended::Missing {
        asking: Some("steward".to_owned()),
        target: "devops".to_owned(),
        unreviewed: false,
    }
    .say();
    assert!(why.chars().count() > purlis_core::shown::DISPLAY_LIMIT);

    let said = app_refused(&why);

    assert_eq!(said, format!("{SAYS} {why} {NOTHING}"));
    assert!(!said.contains('…'), "{said}");
    // Still one line, whatever the app's sentence held.
    assert!(!app_refused("one\ntwo").contains('\n'));
    // And a refusal that already says nothing was started is not told so twice.
    let none = purlis_core::personaprofile::Refused::NoProfile.say();
    assert_eq!(app_refused(&none), format!("{SAYS} {none}"));
}

#[test]
fn an_app_that_does_not_answer_in_time_is_never_said_to_have_started_nothing() {
    // #1453 review, fold-in 2: the app may still be cutting the worktree.
    // #8264, #7593: and it is told that dispatching it again is safe, the same dispatch
    // carrying the same start token.
    assert_eq!(
        no_answer("check the queue", true, 3),
        "purlis dispatch: the purlis app did not answer in time, so purlis cannot say yet \
         whether the chat started. purlis asked 3 times, with one start token. Cutting a \
         worktree of a large repo can take longer than this command waits, and the chat may \
         still start. To hear for certain, dispatch 'check the queue' again exactly as before \
         (the same name, brief and place) within 30 minutes: if it started, the app answers \
         with its task and starts nothing more."
    );
    for cuts in [true, false] {
        assert!(
            !no_answer("x", cuts, 1)
                .to_lowercase()
                .contains("nothing was started")
        );
    }
    assert!(A_WORKTREE_TAKES_AT_MOST > crate::handoff::AN_OPEN_TAKES_AT_MOST);
}

#[test]
fn a_persona_that_isolates_by_default_is_given_the_worktree_s_wait() {
    // #3903: its default cut may ask the remote for its default branch, so it is waited
    // on as `--in worktree` is.
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path();
    std::fs::create_dir_all(root.join("personas/web")).expect("a persona folder");
    std::fs::write(
        root.join("personas/web/persona.md"),
        "---\nname: web\ndescription: the site\ndispatch-isolation: worktree\n---\n# web\n",
    )
    .expect("its definition");
    std::fs::create_dir_all(root.join("personas/ops")).expect("a persona folder");
    std::fs::write(
        root.join("personas/ops/persona.md"),
        "---\nname: ops\ndescription: the servers\n---\n# ops\n",
    )
    .expect("its definition");

    assert!(may_cut_a_worktree(root, None, Some("web")));
    assert!(!may_cut_a_worktree(root, None, Some("ops")));
    assert!(!may_cut_a_worktree(root, None, None));
    assert!(may_cut_a_worktree(root, Some("worktree"), None));
    assert!(may_cut_a_worktree(root, Some("worktree:api"), Some("ops")));
    assert!(may_cut_a_worktree(
        root,
        Some("workspace:beta:worktree"),
        None
    ));
    // #9733: nor is the asking chat's folder, said by its word.
    assert!(!may_cut_a_worktree(root, Some("here"), Some("web")));
    // A place that names another workspace alone is never a worktree, whatever the persona
    // says.
    assert!(!may_cut_a_worktree(
        root,
        Some("workspace:beta"),
        Some("web")
    ));
}

#[test]
fn a_ticket_the_app_will_not_mint_is_said_in_a_dispatch_s_words() {
    // A ticket is one run of a command's own (#1441): a chat that dispatches several tasks
    // in one step mints one for each, up to as many as it may have under way at once. The
    // refusal past that is the app's sentence, said as a dispatch's and whole. It names no
    // other command, so there is nothing in it to reword.
    use purlis_core::hookwire::{MOST_LIVE_TICKETS_A_CHAT, Tickets};
    let tickets = Tickets::default();
    let now = std::time::Instant::now();
    for connection in 0..u64::try_from(MOST_LIVE_TICKETS_A_CHAT).expect("a small number") {
        tickets.mint(3, connection, now).expect("under the cap");
    }
    let why = tickets.mint(3, 99, now).expect_err("the cap");

    let said = app_refused(&why);

    assert_eq!(
        said,
        format!(
            "{SAYS} chat 3 has {MOST_LIVE_TICKETS_A_CHAT} requests to the app under way at \
             once; try again in a few seconds {NOTHING}"
        )
    );
    assert!(!said.contains("handoff"), "{said}");
    // A second ticket on one connection is refused too, and said the same way.
    let again = Tickets::default();
    again.mint(3, 1, now).expect("the first");
    let why = again
        .mint(3, 1, now)
        .expect_err("one live ticket a connection");
    assert_eq!(
        app_refused(&why),
        format!(
            "{SAYS} this connection already holds a ticket for chat 3; spend it first \
             {NOTHING}"
        )
    );
}

/// A chat whose dispatch waits because it moves work is told, before the person answers, that a
/// refusal holds for that place while it runs (#4862).
#[test]
fn a_chat_held_to_move_is_told_a_refusal_holds_for_that_place() {
    let said = held_to_move("pool:builds", "lint");
    assert!(said.contains("It asks to run on pool 'builds'"), "{said}");
    assert!(
        said.contains(
            "its dispatches to run on pool 'builds' are refused from then on without asking them"
        ),
        "{said}"
    );
}

/// **A silent app is told apart from a closed connection and an unreadable reply** (#5772):
/// each used to read "the purlis app did not answer", so a chat could not tell an app that
/// is running but busy from one that is gone. A timeout names how long this command waited.
#[test]
fn an_ask_that_runs_out_of_time_says_the_app_is_busy_not_gone() {
    use std::io;
    let within = std::time::Duration::from_secs(2);
    for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::TimedOut] {
        let failed = failed_of(Err(io::Error::from(kind)), within);
        assert!(matches!(failed, Err(Failed::NoAnswer(Silence::OutOfTime(t))) if t == within));
    }
    let said = no_answer_said(&Silence::OutOfTime(within));
    assert_eq!(
        said,
        "purlis dispatch: the purlis app did not answer within 2 seconds. It is running but \
         busy, so try again in a moment. `purlis dispatch list` shows where this chat's tasks \
         stand."
    );

    let closed = failed_of(
        Err(io::Error::new(io::ErrorKind::UnexpectedEof, "closed")),
        within,
    );
    assert!(matches!(closed, Err(Failed::NoAnswer(Silence::Closed))));
    assert!(no_answer_said(&Silence::Closed).contains("closed the connection"));

    let unreadable = failed_of(Err(io::Error::other("not json")), within);
    assert!(matches!(
        unreadable,
        Err(Failed::NoAnswer(Silence::Unreadable))
    ));
    assert!(no_answer_said(&Silence::Unreadable).contains("could not read"));

    // An answer that is not a task's is not one this command can use either.
    let wrong = failed_of(Ok(Answer::Alive { said: None }), within);
    assert!(matches!(wrong, Err(Failed::NoAnswer(Silence::Unreadable))));
    // And no sentence says the app is gone: `the_app` says that where nothing connected.
    for silence in [
        Silence::OutOfTime(within),
        Silence::Closed,
        Silence::Unreadable,
    ] {
        assert!(!no_answer_said(&silence).contains("no purlis app"));
    }
}

/// **A tell to a hibernated task whose last wake was refused** (SC-4j, #7639) says that is the
/// earlier wake's reason, that this tell tries again, and how to see whether it took: never
/// that this tell was not read, nor not to wait.
#[test]
fn a_tell_to_a_task_whose_last_wake_was_refused_says_it_tries_again_and_how_to_see_it_took() {
    let said = super::told_text(
        12,
        super::SentTo {
            name: "builder".to_owned(),
            instruction: Some(4),
            not_woken: Some("the kill switch is thrown.".to_owned()),
            not_handed: None,
        },
    );
    assert!(
        said.contains(
            "the last wake purlis tried was refused (the kill switch is thrown); purlis tries \
             again for this tell"
        ),
        "{said}"
    );
    assert!(said.contains("purlis dispatch wait 12"), "{said}");
    assert!(!said.contains("not read"), "{said}");
    assert!(!said.contains("Do not wait"), "{said}");
}

/// #8267: an ask the app does not answer in time is tried again, and the answer a later try
/// gets is the outcome; a refusal is never tried again.
#[test]
fn a_try_the_app_did_not_answer_is_tried_again_until_one_is_answered() {
    let patience = Patience {
        each: std::time::Duration::from_millis(50),
        total: std::time::Duration::from_secs(10),
    };
    let mut seen = Vec::new();
    let (outcome, tries) = tried(patience, |within| {
        seen.push(within);
        match seen.len() {
            1 => Err(Failed::NoAnswer(Silence::OutOfTime(within))),
            2 => Err(Failed::NoAnswer(Silence::Closed)),
            3 => Err(Failed::NoAnswer(Silence::NotReached)),
            _ => Ok("listed"),
        }
    });
    assert!(matches!(outcome, Ok("listed")));
    assert_eq!(tries, 4);
    assert!(seen.iter().all(|within| *within <= patience.each));

    let (refused, tries) = tried(patience, |_| -> Result<(), Failed> {
        Err(Failed::Refused("no".to_owned()))
    });
    assert!(matches!(refused, Err(Failed::Refused(_))));
    assert_eq!(tries, 1, "a refusal is the app's answer");
    let (unreadable, tries) = tried(patience, |_| -> Result<(), Failed> {
        Err(Failed::NoAnswer(Silence::Unreadable))
    });
    assert!(matches!(
        unreadable,
        Err(Failed::NoAnswer(Silence::Unreadable))
    ));
    assert_eq!(tries, 1, "an answer that does not read is not a busy app");
}

/// #8267: tries stop within the whole patience, and the silence then names the whole wait.
#[test]
fn tries_stop_within_the_patience_and_say_how_long_it_was() {
    let patience = Patience {
        each: std::time::Duration::from_millis(20),
        total: std::time::Duration::from_millis(600),
    };
    let began = std::time::Instant::now();
    let (outcome, tries) = tried(patience, |within| -> Result<(), Failed> {
        std::thread::sleep(within);
        Err(Failed::NoAnswer(Silence::OutOfTime(within)))
    });
    assert!(began.elapsed() < std::time::Duration::from_secs(2));
    assert!(tries > 1, "{tries}");
    let Err(Failed::NoAnswer(Silence::OutOfTime(waited))) = outcome else {
        panic!("out of time");
    };
    assert!(waited > patience.each, "the whole wait: {waited:?}");
    assert!(no_answer_after(&Silence::OutOfTime(waited), tries).contains("asked"));
}

/// #8267: only what may be asked twice is.
#[test]
fn only_what_does_the_same_asked_twice_may_be_asked_twice() {
    assert!(may_ask_twice(&What::List));
    assert!(may_ask_twice(&What::Output { of: 9 }));
    assert!(may_ask_twice(&What::Read { of: 9 }));
    assert!(may_ask_twice(&What::Close { of: 9 }));
    assert!(may_ask_twice(&What::Cancel { of: 9 }));
    // A task cancelled stays cancelled: a second ask is refused as no longer waiting (#9940).
    assert!(may_ask_twice(&What::CancelWaiting { waiting: 3 }));
    assert!(may_ask_twice(&What::PassOn { to: 9, note: None }));
    assert!(!may_ask_twice(&What::Tell {
        to: 9,
        text: "x".to_owned()
    }));
    assert!(!may_ask_twice(&What::Wait {
        of: 9,
        within_secs: 1
    }));
}

/// #8339 round 2: a refusal on a try after the first never says nothing was started, since
/// the first try, which the app did not answer in time, may have started or held the task. It
/// says so, and that the same dispatch run again is found by its start token. The first try's
/// refusal still says nothing was started.
#[test]
fn a_refusal_on_a_later_try_never_says_nothing_was_started() {
    let why = "this chat's ticket was already spent";
    assert!(refused_on_try(why, 1).ends_with(NOTHING));
    for tries in [2, 5] {
        let said = refused_on_try(why, tries);
        assert!(
            !said.to_lowercase().contains("nothing was started"),
            "{said}"
        );
        assert!(said.contains("may have started or held the task"), "{said}");
        assert!(said.contains("same start token"), "{said}");
    }
    assert!(
        !gone_on_a_later_try()
            .to_lowercase()
            .contains("nothing was started")
    );
}

/// #10297: only the app starts a question's clock, so a hook takes what it printed off disk
/// itself only where no app will. A full app read nothing of the take, and will have room.
#[test]
fn a_take_is_left_to_an_app_that_is_full_or_slow_and_done_here_where_it_refuses_or_is_gone() {
    use super::{Answer, is_the_app_s};
    let no = |why: &str| {
        Ok(Answer::No {
            why: why.to_owned(),
        })
    };
    let full = "the app is already serving as many connections as it serves at once (128), so \
                this one was not read; try again in a moment";
    assert!(
        purlis_core::hookwire::turned_away(full),
        "what a full app says"
    );
    let slow = Err(std::io::ErrorKind::TimedOut.into());

    assert!(is_the_app_s(Some(Some(&no(full)))), "full");
    assert!(is_the_app_s(Some(Some(&slow))), "slow");
    assert!(is_the_app_s(None), "still being said");
    assert!(!is_the_app_s(Some(Some(&no("not this chat's")))), "refused");
    assert!(!is_the_app_s(Some(None)), "gone");
}

/// #9718: a tell whose text may never reach the task is not said to be sent.
#[test]
fn a_tell_whose_text_may_not_be_handed_over_says_so_and_never_that_it_was_sent() {
    let said = super::told_text(
        12,
        super::SentTo {
            name: "builder".to_owned(),
            instruction: Some(4),
            not_woken: None,
            not_handed: Some("the link is down.".to_owned()),
        },
    );
    assert!(
        said.contains("purlis can't say the task will be handed its text: the link is down. "),
        "{said}"
    );
    assert!(said.contains("follow-up kept for 'builder'"), "{said}");
    assert!(said.contains("instruction 4"), "{said}");
    assert!(!said.contains("follow-up sent"), "{said}");
}

/// #9718: an answer that came after its question stopped waiting is no surer than a follow-up.
#[test]
fn an_answer_whose_text_may_not_be_handed_over_says_so_and_never_that_it_was_sent() {
    let sent = |not_handed| super::SentTo {
        name: "builder".to_owned(),
        instruction: None,
        not_woken: None,
        not_handed,
    };

    let late = super::answered_text(12, sent(Some("the link is down.".to_owned())));
    assert!(
        late.contains("answer kept for 'builder' (chat 12)"),
        "{late}"
    );
    assert!(
        late.ends_with("purlis can't say the task will be handed its text: the link is down."),
        "{late}"
    );
    assert!(!late.contains("answer sent"), "{late}");

    let in_time = super::answered_text(12, sent(None));
    assert!(in_time.contains("answer sent to 'builder'"), "{in_time}");
}

/// #9718: what waits on the app's machine reaches a chat whose own disk, a runner's, has none;
/// a chat that finds its messages on its own disk asks the app nothing.
#[test]
fn a_turn_is_handed_the_messages_on_the_app_s_disk_where_its_own_has_none() {
    use purlis_core::dispatchtalk::{Kind, Message, leave, waiting};
    let (app_s, runner_s) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let message = Message {
        kind: Kind::FollowUp,
        from: "steward 1".to_owned(),
        chat: 1,
        text: "Check your build.\nThen the docs.".to_owned(),
        instruction: Some(496),
    };
    leave(app_s.path(), 9, &message).expect("left");

    let on_a_runner =
        super::here_or_at_the_app(runner_s.path(), 9, || Some(waiting(app_s.path(), 9)));
    let texts: Vec<&Message> = on_a_runner.iter().map(|(_, one)| one).collect();
    assert_eq!(texts, [&message]);

    let here = super::here_or_at_the_app(app_s.path(), 9, || panic!("it asked the app"));
    assert_eq!(here, on_a_runner);
    assert!(super::here_or_at_the_app(runner_s.path(), 9, || None).is_empty());
}

/// #10646: a tell queued at a task limit says which, and that it goes out by itself.
#[test]
fn a_tell_queued_at_a_task_limit_says_which_and_that_it_goes_out_by_itself() {
    let said = super::waits_for_room(
        12,
        "builder",
        Some(4),
        "the chat that asked for it has 6 tasks running, and may have 6 at once",
    );
    assert!(
        said.contains("follow-up queued for 'builder' (chat 12)"),
        "{said}"
    );
    assert!(
        said.contains("it has 6 tasks running, and may have 6 at once. "),
        "{said}"
    );
    assert!(said.contains("tells this chat when it goes out"), "{said}");
    assert!(said.contains("instruction 4"), "{said}");
    assert!(!said.contains("follow-up sent"), "{said}");
}
