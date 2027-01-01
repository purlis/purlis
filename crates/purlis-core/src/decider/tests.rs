// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The home decides its chats' questions with no window** (#10617), asked as the session host
//! asks: through the [`purlis_host::Decide`] each binary gives it.

use purlis_host::{Asking, Decide as _, Decided};
use serde_json::{Value, json};

use std::sync::Arc;

use super::*;
use crate::attendance::{Begun, ClaudeCodeMode};
use crate::enforcement::{Family, Resolved, digest_of, press, set_in_the_app_for_this_test};
use crate::hookwire::relay::Heard as Line;
use crate::sandbox::local::OwnConfigHome;

/// A plane whose settings file says `committed`, not a repository: its file is all there is.
fn plane(committed: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("charter.toml"), committed).expect("the settings file");
    dir
}

/// The link of the window that tells the home, in every test with one window.
const WINDOW: u64 = 1;

const OPEN: &str = "[policy]\ntemplate = \"open\"\n";

/// A home of the project at `root`, as a host with no window opens it, told of `chats`.
fn a_home(root: &Path, chats: Vec<ChatFacts>) -> Arc<dyn purlis_host::Decider> {
    let home = Decides::default()
        .open("a-project", root)
        .expect("a decider");
    tell(
        &*home,
        Telling {
            whole: true,
            chats,
            ..Telling::default()
        },
    );
    home
}

fn tell(home: &dyn purlis_host::Decider, telling: Telling) -> HomeHolds {
    tell_from(WINDOW, home, telling)
}

/// What the window on `link` tells `home`.
fn tell_from(link: u64, home: &dyn purlis_host::Decider, telling: Telling) -> HomeHolds {
    try_telling(link, home, telling).expect("kept")
}

/// [`tell_from`], or why the home kept nothing of it.
fn try_telling(
    link: u64,
    home: &dyn purlis_host::Decider,
    telling: Telling,
) -> Result<HomeHolds, String> {
    let told = serde_json::to_value(telling).expect("told");
    home.told(link, told)
        .map(|holds| serde_json::from_value(holds).expect("what the home holds"))
}

/// Chat `chat`, which the person started, in workspace `site`.
fn a_chat(chat: u32) -> ChatFacts {
    ChatFacts {
        chat,
        id: Some(format!("20261226-1000{chat:02}-abcd")),
        name: format!("chat {chat}"),
        persona: Some("steward".to_owned()),
        harness: Some("claude".to_owned()),
        workspace: Some("site".to_owned()),
        from: None,
        lineage: Some(format!("20261226-1000{chat:02}-abcd")),
        run_started: Some(1_000),
        attendance: Some(Fact::at_start(
            Begun::Person,
            Some(crate::harness::Harness::ClaudeCode),
            &[],
        )),
        pressed: false,
        stuck: false,
        left_work: None,
        asks_open: false,
        notice_in_turn: None,
        masks_know: false,
        settles_here: false,
        records_here: false,
        as_asker: None,
        smart_closing: false,
        stepped_in: false,
        hibernated: false,
        heard: Heard::default(),
        restart: Restart::default(),
    }
}

/// The board as a channel keeps it, and an asker that still waits.
#[derive(Default)]
struct Asks {
    board: Board,
    connection: u64,
}

impl Asking for Asks {
    fn board(&self) -> Value {
        serde_json::to_value(self.board.kept()).expect("a board")
    }
    fn connection(&self) -> u64 {
        self.connection
    }
    fn still_waits(&self) -> bool {
        true
    }
}

fn asked(home: &dyn purlis_host::Decider, ask: &Ask) -> Decided {
    home.decide(
        &serde_json::to_value(ask).expect("an ask"),
        &Asks::default(),
    )
}

fn answered(home: &dyn purlis_host::Decider, ask: &Ask) -> Answer {
    match asked(home, ask) {
        Decided::Answered(answer) => serde_json::from_value(answer).expect("an answer"),
        other => panic!("the home did not answer: {other:?}"),
    }
}

fn attendance(chat: u32, unattended: bool, mode: Option<ClaudeCodeMode>) -> Ask {
    Ask::Attendance(crate::hookwire::AttendanceAsk {
        chat,
        unattended,
        claude_code_mode: mode,
    })
}

/// A report of chat `chat`, whose line says `detail`.
fn a_report(chat: u32, detail: Value) -> Value {
    let mut whole = serde_json::to_value(crate::state::Detail::default()).expect("a detail");
    for (key, value) in detail.as_object().expect("an object") {
        whole[key] = value.clone();
    }
    let report: crate::hookwire::Report =
        serde_json::from_value(json!({"chat": chat, "event": "stop", "detail": whole}))
            .expect("a report");
    serde_json::to_value(Line::Report(report)).expect("a line")
}

#[test]
fn a_chat_the_window_said_is_attended_is_attended_with_no_window() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.no_window();
    assert_eq!(
        answered(&*home, &attendance(4, false, None)),
        Answer::Attended { attended: true }
    );
}

#[test]
fn a_hook_line_lowers_attendance_for_its_own_answer_and_a_report_lowers_it_for_good() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    let no = Answer::Attended { attended: false };
    // The line's own word lowers its own answer, and moves nothing.
    assert_eq!(answered(&*home, &attendance(4, true, None)), no);
    let still = answered(&*home, &attendance(4, false, None));
    assert_eq!(still, Answer::Attended { attended: true });
    // What the chat reports lowers what the home holds.
    home.heard(4, &a_report(4, json!({"unattended": true})));
    assert_eq!(answered(&*home, &attendance(4, false, None)), no);
}

#[test]
fn nothing_said_after_raises_attendance_again() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    let no = Answer::Attended { attended: false };
    home.heard(4, &a_report(4, json!({"unattended": true})));
    // A window that holds no fact of it, a report that says nothing of it, a line in the mode it was
    // started in, and a window that comes back holding the older fact.
    let unsaid = ChatFacts {
        attendance: None,
        ..a_chat(4)
    };
    tell(
        &*home,
        Telling {
            chats: vec![unsaid],
            ..Telling::default()
        },
    );
    home.heard(4, &a_report(4, json!({"claude_code_mode": "default"})));
    let line = attendance(4, false, Some(ClaudeCodeMode::Default));
    assert_eq!(answered(&*home, &line), no);
    let holds = tell(
        &*home,
        Telling {
            whole: true,
            chats: vec![a_chat(4)],
            ..Telling::default()
        },
    );
    assert_eq!(answered(&*home, &line), no);
    // And the window is told to lower its own.
    assert_eq!(holds.unattended, vec![(4, a_chat(4).id)]);
}

#[test]
fn another_chat_given_a_closed_ones_number_has_its_own_attendance() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.heard(4, &a_report(4, json!({"unattended": true})));
    let next = ChatFacts {
        id: Some("20261226-110000-ffff".to_owned()),
        ..a_chat(4)
    };
    let holds = tell(
        &*home,
        Telling {
            chats: vec![next],
            ..Telling::default()
        },
    );
    assert_eq!(holds, HomeHolds::default());
    assert_eq!(
        answered(&*home, &attendance(4, false, None)),
        Answer::Attended { attended: true }
    );
}

#[test]
fn a_chat_the_home_was_never_told_of_is_left_to_the_window() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    for ask in [
        attendance(9, false, None),
        Ask::Policy(crate::hookwire::PolicyAsk { chat: 9 }),
        Ask::Prerequisites(crate::hookwire::PrerequisitesAsk { chat: 9 }),
    ] {
        assert_eq!(asked(&*home, &ask), Decided::NotMine, "{ask:?}");
    }
    home.closed(4);
    assert_eq!(asked(&*home, &attendance(4, false, None)), Decided::NotMine);
}

fn the_policy(answer: Answer) -> (Resolved, bool, bool) {
    match answer {
        Answer::Policy {
            spelled,
            unaccepted,
            pressed,
            unchecked,
        } => (
            Resolved::parse(&spelled)
                .with_unaccepted(&unaccepted)
                .with_unchecked(unchecked),
            pressed,
            unchecked,
        ),
        other => panic!("not a policy: {other:?}"),
    }
}

#[test]
fn a_home_that_is_the_app_reads_the_accepted_policy_with_no_window_not_the_strict_fallback() {
    let _home = OwnConfigHome::new();
    let root = plane(OPEN);
    press(root.path(), &digest_of(root.path())).expect("accepted");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.no_window();
    let ask = Ask::Policy(crate::hookwire::PolicyAsk { chat: 4 });
    let (runs, _, unchecked) = the_policy(answered(&*home, &ask));
    assert!(!unchecked);
    assert_eq!(runs, crate::enforcement::in_force(root.path()));
    assert_ne!(
        runs.mode(Family::GuardsGit),
        crate::enforcement::Mode::Enforce
    );
}

#[test]
fn a_dispatched_chat_is_never_answered_looser_than_the_chat_that_asked_for_it() {
    let _home = OwnConfigHome::new();
    let root = plane(OPEN);
    press(root.path(), &digest_of(root.path())).expect("accepted");
    let from = HandedFrom {
        chat: 4,
        id: a_chat(4).id,
        name: "chat 4".to_owned(),
        workspace: Place::PlaneRoot,
        report: Owed::Due,
        mode: Mode::Task,
        depth: 1,
        root: a_chat(4).id,
        above: None,
        by_person: false,
        long: false,
        policy: Some(Resolved::strict().spelled()),
    };
    let task = ChatFacts {
        from: Some(from),
        ..a_chat(5)
    };
    let home = a_home(root.path(), vec![a_chat(4), task]);
    let ask = Ask::Policy(crate::hookwire::PolicyAsk { chat: 5 });
    let (runs, _, _) = the_policy(answered(&*home, &ask));
    assert_eq!(
        runs.mode(Family::GuardsGit),
        crate::enforcement::Mode::Enforce
    );
}

#[test]
fn a_press_of_accept_counts_for_the_run_it_reached_and_goes_as_that_program_ends() {
    let _home = OwnConfigHome::new();
    let root = plane(OPEN);
    press(root.path(), &digest_of(root.path())).expect("accepted");
    let pressed = ChatFacts {
        pressed: true,
        ..a_chat(4)
    };
    let home = a_home(root.path(), vec![pressed]);
    let ask = Ask::Policy(crate::hookwire::PolicyAsk { chat: 4 });
    assert!(the_policy(answered(&*home, &ask)).1);
    home.ended(4);
    assert!(!the_policy(answered(&*home, &ask)).1);
}

#[test]
fn a_home_that_cannot_verify_a_policy_enforces_every_family_and_says_that_is_why() {
    let _home = OwnConfigHome::new();
    let root = plane(OPEN);
    press(root.path(), &digest_of(root.path())).expect("accepted");
    let pressed = ChatFacts {
        pressed: true,
        ..a_chat(4)
    };
    let home = a_home(root.path(), vec![pressed]);
    let ask = Ask::Policy(crate::hookwire::PolicyAsk { chat: 4 });
    set_in_the_app_for_this_test(false);
    let decided = asked(&*home, &ask);
    set_in_the_app_for_this_test(true);
    // A window there, which can verify it, answers in its place.
    let Decided::WithNoWindow(answer) = decided else {
        panic!("answered over a window: {decided:?}");
    };
    let (runs, pressed, unchecked) = the_policy(serde_json::from_value(answer).expect("an answer"));
    assert!(unchecked && !pressed, "a press lifts nothing here");
    for family in Family::ALL
        .into_iter()
        .filter(|family| *family != Family::GuardsIssues)
    {
        assert_eq!(
            runs.mode(family),
            crate::enforcement::Mode::Enforce,
            "{family:?}"
        );
    }
    let why = runs.cause_said(crate::enforcement::AcceptedOn::ThisMachine);
    assert!(why.contains("could not check"), "{why}");
}

#[test]
fn a_home_that_is_not_the_app_leaves_prerequisites_to_a_window_that_is_there() {
    let _home = OwnConfigHome::new();
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    let ask = Ask::Prerequisites(crate::hookwire::PrerequisitesAsk { chat: 4 });
    set_in_the_app_for_this_test(false);
    let decided = asked(&*home, &ask);
    set_in_the_app_for_this_test(true);
    // A window there, which can verify what the person accepted, answers in its place.
    let Decided::WithNoWindow(answer) = decided else {
        panic!("answered over a window: {decided:?}");
    };
    let answer = serde_json::from_value(answer).expect("an answer");
    assert!(matches!(answer, Answer::Prerequisites { .. }), "{answer:?}");
}

#[test]
fn a_telling_that_cannot_be_read_is_refused_without_quoting_it() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    assert_eq!(
        home.told(WINDOW, json!({"chats": "a word of the window's"})),
        Err("what the window told of its chats could not be read".to_owned())
    );
}

#[test]
fn where_chats_work_and_which_there_are_are_answered_with_no_window() {
    let root = plane("");
    let elsewhere = ChatFacts {
        workspace: Some("other".to_owned()),
        ..a_chat(6)
    };
    let home = a_home(root.path(), vec![a_chat(4), a_chat(5), elsewhere]);
    home.no_window();
    let working = answered(
        &*home,
        &Ask::WhereWorking(crate::hookwire::WhereWorking {
            chat: 4,
            tell: Tell::Asked,
        }),
    );
    let Answer::Working(working) = working else {
        panic!("not where chats work: {working:?}");
    };
    let said = serde_json::to_string(&working).expect("said");
    assert!(said.contains("chat 5"), "{said}");

    let listed = answered(
        &*home,
        &Ask::Chats(ChatsAsk {
            chat: 4,
            history: false,
            limit: None,
        }),
    );
    let Answer::Chats { data } = listed else {
        panic!("not the chats: {listed:?}");
    };
    let names: Vec<&str> = data["chats"]
        .as_array()
        .expect("chats")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(names, ["chat 4", "chat 5"], "its own workspace's: {data}");
}

#[test]
fn a_window_that_goes_leaves_no_ask_or_stuck_mark_behind() {
    let root = plane("");
    let home = Home::of(root.path());
    home.keep(
        WINDOW,
        Telling {
            whole: true,
            chats: vec![ChatFacts {
                stuck: true,
                asks_open: true,
                notice_in_turn: Some(2),
                ..a_chat(4)
            }],
            ..Telling::default()
        },
    )
    .unwrap();
    home.no_window();
    assert_eq!(home.held(4), Some(a_chat(4)));
}

/// How chat 3, which works in `site`, asked for a chat.
fn asked_by_chat_3(mode: Mode, report: Owed) -> HandedFrom {
    HandedFrom {
        chat: 3,
        id: a_chat(3).id,
        name: "chat 3".to_owned(),
        workspace: Place::Workspace("site".to_owned()),
        report,
        mode,
        depth: 1,
        root: a_chat(3).id,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    }
}

#[test]
fn a_task_s_report_is_read_off_its_lineage_and_its_outcome_only_once_it_has_one() {
    let facts = |report| {
        let from = asked_by_chat_3(Mode::Task, report);
        task_facts(Some(&from), || Some("done".to_owned())).expect("a task")
    };
    let owed = facts(Owed::Due);
    assert_eq!((owed.report, owed.outcome), (chats::Report::Owed, None));
    for sent in [Owed::Sent, Owed::Again, Owed::Waiting { request: 7 }] {
        let sent = facts(sent);
        let done = Some("done".to_owned());
        assert_eq!((sent.report, sent.outcome), (chats::Report::Sent, done));
    }
    assert_eq!(facts(Owed::Failed).report, chats::Report::Failed);
}

#[test]
fn a_handoff_s_chat_and_a_chat_the_person_opened_are_no_task() {
    let handoff = asked_by_chat_3(Mode::Handoff, Owed::Nothing);
    assert_eq!(task_facts(Some(&handoff), || None), None);
    assert_eq!(task_facts(None, || None), None);
}

#[test]
fn a_chat_counts_its_running_tasks_in_any_workspace_and_no_handoff() {
    let listed = |chat, workspace: &str, mode, state| {
        let mut one = row(&ChatFacts {
            workspace: Some(workspace.to_owned()),
            from: Some(asked_by_chat_3(mode, Owed::Due)),
            ..a_chat(chat)
        });
        one.facts.board = Some(state);
        one
    };
    let mut open = vec![
        row(&a_chat(3)),
        listed(4, "site", Mode::Task, State::Running),
        listed(5, "other", Mode::Task, State::Running),
        listed(6, "other", Mode::Task, State::Waiting),
        listed(7, "other", Mode::Handoff, State::Running),
    ];
    count_tasks_at_work(&mut open);
    let counts: Vec<u32> = open.iter().map(|one| one.facts.tasks_at_work).collect();
    assert_eq!(counts, [2, 0, 0, 0, 0]);
}

#[test]
fn the_chats_tool_refuses_a_chat_at_the_root_and_a_limit_past_what_it_lists() {
    let root = plane("");
    let at_root = ChatFacts {
        workspace: None,
        ..a_chat(5)
    };
    let home = a_home(root.path(), vec![a_chat(4), at_root]);
    let refused = |chat, limit| {
        let ask = Ask::Chats(ChatsAsk {
            chat,
            history: true,
            limit,
        });
        match answered(&*home, &ask) {
            Answer::No { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    };
    let said = refused(5, None);
    assert!(said.contains("project's root"), "{said}");
    for limit in [0, chats::HISTORY_MOST + 1] {
        refused(4, Some(limit));
    }
}

#[test]
fn a_chat_is_in_the_lineage_its_record_says_and_never_its_own_where_that_is_not_known() {
    let resumed = ChatFacts {
        lineage: a_chat(3).id,
        ..a_chat(4)
    };
    assert_eq!(known(&resumed, None).lineage, a_chat(3).id);
    let unknown = ChatFacts {
        lineage: None,
        ..a_chat(4)
    };
    assert_eq!(known(&unknown, None).lineage, None);
}

#[test]
fn a_turn_whose_hook_hung_up_is_told_its_roster_again() {
    let root = plane("");
    let task = ChatFacts {
        from: Some(asked_by_chat_3(Mode::Task, Owed::Due)),
        lineage: a_chat(3).id,
        ..a_chat(4)
    };
    let home = Home::of(root.path());
    home.keep(
        WINDOW,
        Telling {
            whole: true,
            chats: vec![a_chat(3), task],
            ..Telling::default()
        },
    )
    .unwrap();
    let turn = |waits: bool| {
        let ask = Ask::WhereWorking(crate::hookwire::WhereWorking {
            chat: 3,
            tell: Tell::Turn,
        });
        match home.answer(&ask, &Board::default, &|| waits) {
            Some(Answer::Working(working)) => working.open_tasks.len(),
            other => panic!("not where it works: {other:?}"),
        }
    };
    assert_eq!(turn(false), 1);
    assert_eq!(turn(true), 1, "the one before never read it");
    assert_eq!(turn(true), 0, "and this one did");
}

/// A telling of `chats`, `whole` or of what changed.
fn telling(whole: bool, chats: Vec<ChatFacts>) -> Telling {
    Telling {
        whole,
        chats,
        ..Telling::default()
    }
}

#[test]
fn a_chat_a_new_window_puts_back_late_is_still_as_unattended_as_the_home_heard() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4), a_chat(5)]);
    let no = Answer::Attended { attended: false };
    home.heard(4, &a_report(4, json!({"unattended": true})));
    // The window that takes the project has put back chat 5 alone.
    tell(&*home, telling(true, vec![a_chat(5)]));
    assert_eq!(answered(&*home, &attendance(4, false, None)), no);
    // A report lowers one that is away too.
    tell(&*home, telling(true, Vec::new()));
    home.heard(5, &a_report(5, json!({"unattended": true})));
    // Each is put back, one under another number.
    let moved = ChatFacts {
        chat: 9,
        ..a_chat(4)
    };
    let holds = tell(&*home, telling(false, vec![moved, a_chat(5)]));
    assert_eq!(
        holds.unattended,
        vec![(9, a_chat(4).id), (5, a_chat(5).id)],
        "the window lowers its own"
    );
    for chat in [9, 5] {
        assert_eq!(answered(&*home, &attendance(chat, false, None)), no);
    }
}

#[test]
fn a_chat_no_window_put_back_yet_is_asked_of_the_window_for_all_but_a_lowered_attendance() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4), a_chat(5)]);
    home.heard(4, &a_report(4, json!({"unattended": true})));
    tell(&*home, telling(true, Vec::new()));
    let policy = Ask::Policy(crate::hookwire::PolicyAsk { chat: 4 });
    assert!(matches!(asked(&*home, &policy), Decided::NotMine));
    let attended = attendance(5, false, None);
    assert!(matches!(asked(&*home, &attended), Decided::NotMine));
    // Closed, it is no chat's any more.
    home.closed(4);
    let lowered = attendance(4, false, None);
    assert!(matches!(asked(&*home, &lowered), Decided::NotMine));
}

#[test]
fn a_command_the_home_heard_is_not_forgotten_for_an_older_telling() {
    let root = plane("");
    let home = Home::of(root.path());
    home.keep(WINDOW, telling(true, vec![a_chat(4)])).unwrap();
    let ran: crate::hookwire::TurnOutput = serde_json::from_value(json!({
        "chat": 4,
        "turn_output": serde_json::to_value(crate::hookwire::Output::Ran {
            command: "cargo test".to_owned(),
            exit: Some(0),
            failed: false,
        })
        .expect("an output"),
    }))
    .expect("a line");
    home.heard(&Line::Output(ran));
    let heard = home.held(4).expect("held").heard;
    assert_ne!(heard, Heard::default());
    home.keep(WINDOW, telling(false, vec![a_chat(4)])).unwrap();
    assert_eq!(home.held(4).expect("held").heard, heard);
}

#[test]
fn a_task_still_starting_is_no_orphan_though_its_record_is_written() {
    use crate::dispatchrecord as records;
    let root = plane("");
    let chat = |one: u32| ChatRef {
        chat: one,
        id: a_chat(one).id,
        name: format!("chat {one}"),
        persona: None,
    };
    records::open(
        root.path(),
        records::Opening {
            mode: records::Mode::Task,
            asker: records::Asker {
                chat: chat(3),
                workspace: Some("site".to_owned()),
                ..records::Asker::default()
            },
            persona: None,
            worker: records::Worker {
                chat: chat(4),
                ..records::Worker::default()
            },
            task: Some("the task".to_owned()),
            place: records::Place::default(),
            brief: "do it".to_owned(),
            report_owed: true,
        },
        jiff::Timestamp::now(),
    )
    .expect("its record");
    let listed = |starting: Vec<u32>| {
        let home = Home::of(root.path());
        home.keep(
            WINDOW,
            Telling {
                project: Some(ProjectFacts {
                    starting,
                    ..ProjectFacts::default()
                }),
                ..telling(true, vec![a_chat(3)])
            },
        )
        .unwrap();
        let ask = Ask::WhereWorking(crate::hookwire::WhereWorking {
            chat: 3,
            tell: Tell::Turn,
        });
        match home.answer(&ask, &Board::default, &|| true) {
            Some(Answer::Working(working)) => working.open_tasks.len(),
            other => panic!("not where it works: {other:?}"),
        }
    };
    assert_eq!(listed(Vec::new()), 1, "orphaned: no chat of it is here");
    assert_eq!(listed(vec![4]), 0);
}

#[test]
fn a_log_line_is_written_by_the_home_alone_whether_or_not_it_can_verify_the_policy() {
    let _home = OwnConfigHome::new();
    let root = plane(OPEN);
    let home = a_home(root.path(), vec![a_chat(4)]);
    let line = Ask::PolicyLog(PolicyLogAsk {
        chat: 4,
        family: "no family".to_owned(),
        rule: "no rule".to_owned(),
        host: None,
    });
    set_in_the_app_for_this_test(false);
    let decided = asked(&*home, &line);
    set_in_the_app_for_this_test(true);
    assert!(matches!(decided, Decided::Answered(_)), "{decided:?}");
}

/// #10657: a carried merge's line is the forge route's alone to write. One handed over the hook
/// socket with any of its fields does not read as an ask, so nothing is kept of it.
#[test]
fn a_line_handed_over_with_a_carried_merges_fields_is_no_ask() {
    let ask = Ask::PolicyLog(PolicyLogAsk {
        chat: 4,
        family: "guards.merge".to_owned(),
        rule: crate::enforcement::RULE_MERGE_HOLD.to_owned(),
        host: None,
    });
    let plain = serde_json::to_string(&ask).expect("JSON");
    assert_eq!(serde_json::from_str::<Ask>(&plain).expect("an ask"), ask);
    for more in [
        "\"request\":7",
        "\"head\":\"1111111111111111111111111111111111111111\"",
        "\"voucher\":\"01JABCDEFGHJKMNPQRSTVWXYZ0\"",
        "\"ending\":\"merged\"",
    ] {
        let forged = plain.replacen("\"chat\":4", &format!("\"chat\":4,{more}"), 1);
        assert_ne!(forged, plain);
        assert!(serde_json::from_str::<Ask>(&forged).is_err(), "{forged}");
    }
}

/// Whether the home answers chat `chat`'s attendance and policy from what it was told.
fn answers_for(home: &dyn purlis_host::Decider, chat: u32) -> bool {
    let policy = Ask::Policy(crate::hookwire::PolicyAsk { chat });
    let answered = |ask: &Ask| !matches!(asked(home, ask), Decided::NotMine);
    let attended = answered(&attendance(chat, false, None));
    let policy = answered(&policy);
    assert_eq!(attended, policy, "chat {chat}");
    policy
}

#[test]
fn a_window_that_takes_the_project_and_has_not_told_it_all_stops_the_last_ones_facts_being_used() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4), a_chat(5)]);
    home.held_by(WINDOW);
    assert!(answers_for(&*home, 4));
    home.let_go_by(WINDOW);
    home.no_window();
    assert!(answers_for(&*home, 4), "with no window, the home answers");

    home.held_by(2);
    assert!(!answers_for(&*home, 4));
    // One chat told is not every chat the window has, so nothing is answered from it.
    try_telling(2, &*home, telling(false, vec![a_chat(5)])).expect_err("not told it all");
    assert!(!answers_for(&*home, 5));
    tell_from(2, &*home, telling(true, vec![a_chat(4), a_chat(5)]));
    assert!(answers_for(&*home, 4));
}

#[test]
fn a_window_whose_link_ends_after_the_next_one_took_the_project_leaves_no_facts_in_use() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.held_by(WINDOW);
    home.held_by(2);
    assert!(answers_for(&*home, 4), "the window that told it is there");
    home.let_go_by(WINDOW);
    assert!(!answers_for(&*home, 4));
}

#[test]
fn a_window_whose_link_ends_after_the_next_one_told_it_all_changes_nothing() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.held_by(WINDOW);
    home.held_by(2);
    tell_from(2, &*home, telling(true, vec![a_chat(4)]));
    home.let_go_by(WINDOW);
    assert!(answers_for(&*home, 4));
}

#[test]
fn what_the_home_heard_itself_outlasts_the_facts_a_window_told_it() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    let no = Answer::Attended { attended: false };
    home.held_by(WINDOW);
    home.let_go_by(WINDOW);
    home.no_window();
    home.heard(4, &a_report(4, json!({"unattended": true})));
    home.held_by(2);
    let ask = attendance(4, false, None);
    assert_eq!(answered(&*home, &ask), no, "before it is told");
    let holds = tell_from(2, &*home, telling(true, vec![a_chat(4)]));
    assert_eq!(holds.unattended, vec![(4, a_chat(4).id)]);
    assert_eq!(answered(&*home, &ask), no);
}

#[test]
fn a_lowered_report_heard_before_a_chat_is_told_lowers_it_once_it_is() {
    let root = plane("");
    let home = a_home(root.path(), Vec::new());
    let no = Answer::Attended { attended: false };
    home.heard(4, &a_report(4, json!({"unattended": true})));
    home.heard(
        5,
        &a_report(5, json!({"claude_code_mode": "bypassPermissions"})),
    );
    home.heard(6, &a_report(6, json!({"claude_code_mode": "default"})));
    // A window that takes the project meanwhile does not lose it.
    tell(&*home, telling(true, Vec::new()));
    let holds = tell(
        &*home,
        telling(false, vec![a_chat(4), a_chat(5), a_chat(6)]),
    );
    assert_eq!(
        holds.unattended,
        vec![(4, a_chat(4).id), (5, a_chat(5).id)],
        "the window lowers its own"
    );
    for chat in [4, 5] {
        assert_eq!(answered(&*home, &attendance(chat, false, None)), no);
    }
    let as_started = answered(&*home, &attendance(6, false, None));
    assert_eq!(as_started, Answer::Attended { attended: true });
}

#[test]
fn a_lowered_report_of_a_closed_chat_is_not_the_next_ones_of_its_number() {
    let root = plane("");
    let home = a_home(root.path(), Vec::new());
    home.heard(4, &a_report(4, json!({"unattended": true})));
    home.closed(4);
    tell(&*home, telling(false, vec![a_chat(4)]));
    assert_eq!(
        answered(&*home, &attendance(4, false, None)),
        Answer::Attended { attended: true }
    );
}

#[test]
fn a_late_telling_from_a_link_that_has_gone_is_refused() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4)]);
    home.held_by(WINDOW);
    home.held_by(2);
    home.let_go_by(WINDOW);
    for whole in [true, false] {
        try_telling(WINDOW, &*home, telling(whole, vec![a_chat(4)])).expect_err("it has gone");
        assert!(!answers_for(&*home, 4));
    }
}

#[test]
fn a_change_from_a_window_that_did_not_tell_the_facts_in_use_is_refused_and_changes_none() {
    let root = plane("");
    let home = a_home(root.path(), vec![a_chat(4), a_chat(5)]);
    home.held_by(WINDOW);
    home.held_by(2);
    tell_from(2, &*home, telling(true, vec![a_chat(4), a_chat(5)]));

    try_telling(WINDOW, &*home, telling(false, vec![a_chat(4)])).expect_err("not its facts");
    assert!(answers_for(&*home, 4) && answers_for(&*home, 5));
    home.let_go_by(WINDOW);
    assert!(answers_for(&*home, 4) && answers_for(&*home, 5));
}

/// A window as `homefacts` tells a home: what changed, and once refused, every chat it has.
struct TellsAsItChanges {
    link: u64,
    told: bool,
    tellings: usize,
}

impl TellsAsItChanges {
    fn tells(&mut self, home: &dyn purlis_host::Decider) {
        self.tellings += 1;
        let telling = telling(!self.told, vec![a_chat(4)]);
        self.told = try_telling(self.link, home, telling).is_ok();
    }

    /// One of its chats changed: it tells until it is taken, as nothing else is waited for.
    fn changed(&mut self, home: &dyn purlis_host::Decider) {
        self.tells(home);
        while !self.told {
            assert!(self.tellings < 100, "it tells for ever");
            self.tells(home);
        }
    }
}

#[test]
fn two_windows_there_at_once_each_tell_at_most_twice_for_a_change_of_their_own() {
    let root = plane("");
    let home = Decides::default()
        .open("a-project", root.path())
        .expect("a decider");
    let mut windows = [WINDOW, 2].map(|link| {
        home.held_by(link);
        TellsAsItChanges {
            link,
            told: false,
            tellings: 0,
        }
    });
    for window in &mut windows {
        window.changed(&*home);
        assert_eq!(window.tellings, 1, "every chat, taken at once");
    }
    for _ in 0..5 {
        for window in &mut windows {
            let before = window.tellings;
            window.changed(&*home);
            // The other told last: its change is refused, and then every chat is taken.
            assert_eq!(window.tellings - before, 2);
            assert!(answers_for(&*home, 4));
        }
    }
    // With nothing of the other's between, a change is told once.
    windows[1].changed(&*home);
    assert_eq!(windows[1].tellings, 12);
}

#[test]
fn a_chat_reported_unattended_and_told_by_nobody_yet_is_answered_so_with_a_window_there() {
    let root = plane("");
    let home = a_home(root.path(), Vec::new());
    let no = Answer::Attended { attended: false };
    let says = |chat, mode| home.heard(chat, &a_report(chat, json!({"claude_code_mode": mode})));
    says(4, "bypassPermissions");
    says(5, "a mode nobody measured");
    // One of the two is not the mode it was started in.
    says(6, "default");
    says(6, "plan");
    home.held_by(2);
    for chat in [4, 5, 6] {
        assert_eq!(
            answered(&*home, &attendance(chat, false, None)),
            no,
            "{chat}"
        );
    }
    // Neither says how its chat was started: one mode may be the one set, and Codex says the
    // bypass of every chat.
    says(7, "default");
    home.heard(8, &a_report(8, json!({"unattended": true})));
    for chat in [7, 8] {
        let ask = attendance(chat, false, None);
        assert!(matches!(asked(&*home, &ask), Decided::NotMine), "{chat}");
    }
    // Told of, the Codex chat is attended, as the person who started it is.
    let codex = ChatFacts {
        harness: Some("codex".to_owned()),
        attendance: Some(Fact::at_start(
            Begun::Person,
            Some(crate::harness::Harness::Codex),
            &[],
        )),
        ..a_chat(8)
    };
    tell_from(2, &*home, telling(true, vec![codex]));
    let told = answered(&*home, &attendance(8, false, None));
    assert_eq!(told, Answer::Attended { attended: true });
}

mod dispatches;
mod settles;
mod stops;
