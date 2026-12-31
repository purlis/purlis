// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A report or a session record sent with no window there is settled in the home** (#2226).

use super::*;
use crate::dispatchrecord::{Asker as AskedBy, Opening, Worker};
use crate::handback::{self, For, Outcome};
use crate::hookwire::{RecordAsk, ReportBack, TaskReport};

pub(super) const ASKER: u32 = 3;
pub(super) const TASK: u32 = 7;

/// Task 7, dispatched by chat 3, which owes `report` and may be settled at home.
pub(super) fn a_task(report: Owed) -> ChatFacts {
    ChatFacts {
        from: Some(HandedFrom {
            chat: ASKER,
            id: a_chat(ASKER).id,
            name: "chat 3".to_owned(),
            workspace: Place::Workspace("site".to_owned()),
            report,
            mode: Mode::Task,
            depth: 1,
            root: None,
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        settles_here: true,
        records_here: true,
        ..a_chat(TASK)
    }
}

/// The running record of that task, by its id.
pub(super) fn its_record(root: &Path) -> String {
    let opening = Opening {
        mode: dispatchrecord::Mode::Task,
        asker: AskedBy {
            chat: a_chat(ASKER).as_recorded(),
            by_person: false,
            ..Default::default()
        },
        persona: None,
        worker: Worker {
            chat: a_chat(TASK).as_recorded(),
            ..Default::default()
        },
        task: Some("check prod".to_owned()),
        place: Default::default(),
        brief: "Is the rollout healthy?".to_owned(),
        report_owed: true,
    };
    dispatchrecord::open(root, opening, jiff::Timestamp::UNIX_EPOCH)
        .expect("a record")
        .id
}

/// `ask` on hook connection `connection`; none where the home leaves it to the window.
pub(super) fn on(home: &dyn purlis_host::Decider, connection: u64, ask: &Ask) -> Option<Answer> {
    let asks = Asks {
        connection,
        ..Asks::default()
    };
    match home.decide(&serde_json::to_value(ask).expect("an ask"), &asks) {
        Decided::Answered(answer) => Some(serde_json::from_value(answer).expect("an answer")),
        Decided::NotMine => None,
        other => panic!("{other:?}"),
    }
}

fn ticket(home: &dyn purlis_host::Decider, connection: u64) -> Option<String> {
    match on(home, connection, &Ask::Ticket { chat: TASK })? {
        Answer::Ticket { ticket } => Some(ticket),
        other => panic!("{other:?}"),
    }
}

pub(super) fn reporting(ticket: &str, outcome: Outcome) -> Ask {
    Ask::Report(Box::new(ReportBack {
        chat: TASK,
        summary: "The rollout is healthy.".to_owned(),
        ticket: ticket.to_owned(),
        task: Some(TaskReport {
            outcome,
            changed: None,
        }),
    }))
}

/// The task reports `outcome`, on a ticket of its own.
fn reports(home: &dyn purlis_host::Decider, outcome: Outcome) -> Option<Answer> {
    let ticket = ticket(home, 1)?;
    on(home, 1, &reporting(&ticket, outcome))
}

fn refused(answer: Option<Answer>) -> bool {
    matches!(answer, Some(Answer::No { .. }))
}

fn whole(chats: Vec<ChatFacts>) -> Telling {
    Telling {
        whole: true,
        chats,
        ..Telling::default()
    }
}

#[test]
fn a_report_sent_with_no_window_reaches_the_chat_that_asked_and_ends_the_task() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let home = a_home(root, vec![a_chat(ASKER), a_task(Owed::Due)]);

    let answer = reports(&*home, Outcome::Done);

    assert_eq!(
        answer,
        Some(Answer::Reported {
            to: "chat 3".to_owned(),
            kept_for: None,
        })
    );
    let waiting = handback::take(root, For::Chat(ASKER));
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].summary, "The rollout is healthy.");
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert!(!record.running());
    assert_eq!(
        record.report.expect("its report").outcome,
        dispatchrecord::Outcome::Done
    );
    assert_eq!(record.undelivered, None);
}

#[test]
fn a_task_that_reported_at_home_sends_no_second_report() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*home, Outcome::Done);

    assert!(refused(reports(&*home, Outcome::Failed)));

    assert_eq!(handback::take(plane.path(), For::Chat(ASKER)).len(), 1);
}

#[test]
fn a_blocked_report_leaves_the_task_one_more_at_home_too() {
    let plane = plane(OPEN);
    let id = its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);

    reports(&*home, Outcome::Blocked);
    assert!(!refused(reports(&*home, Outcome::Done)));

    let record = dispatchrecord::read(plane.path(), &id).expect("its record");
    assert_eq!(
        record.report.expect("its report").outcome,
        dispatchrecord::Outcome::Done
    );
    assert_eq!(record.earlier.len(), 1);
}

#[test]
fn a_report_whose_asker_is_not_there_is_kept_for_its_workspace_and_owed() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    // Another chat has the number the asking chat had.
    let another = ChatFacts {
        id: Some("20261226-999999-ffff".to_owned()),
        ..a_chat(ASKER)
    };
    let home = a_home(root, vec![another, a_task(Owed::Due)]);

    let answer = reports(&*home, Outcome::Done);

    assert_eq!(
        answer,
        Some(Answer::Reported {
            to: "chat 3".to_owned(),
            kept_for: Some("site".to_owned()),
        })
    );
    assert!(handback::take(root, For::Chat(ASKER)).is_empty());
    let record = dispatchrecord::read(root, &id).expect("its record");
    let kept = record.undelivered.expect("owed").kept.expect("kept");
    let (folder, file) = kept.split_once('/').expect("a folder and a file");
    // It says whose it is, for the window that hands it on.
    assert_eq!(
        handback::whose_words(root, folder, &[file.to_owned()]),
        [handback::Whose::Chat(
            a_task(Owed::Due).id.expect("it has an id")
        )]
    );
    // So the window that comes back tells the person.
    assert!(record.settled_at_home.expect("settled at home").unread);
}

#[test]
fn a_ticket_is_good_once_and_on_its_own_connection_only() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);

    let minted = ticket(&*home, 1).expect("a ticket");
    assert!(refused(on(&*home, 2, &reporting(&minted, Outcome::Done))));
    assert!(!refused(on(&*home, 1, &reporting(&minted, Outcome::Done))));
    assert!(refused(on(&*home, 1, &reporting(&minted, Outcome::Done))));
}

#[test]
fn a_ticket_a_window_minted_is_not_taken_at_home() {
    let plane = plane(OPEN);
    let id = its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);

    assert!(refused(on(
        &*home,
        1,
        &reporting("the window's", Outcome::Done)
    )));

    assert!(dispatchrecord::read(plane.path(), &id).is_some_and(|one| one.running()));
}

#[test]
fn everything_is_the_window_s_while_one_holds_the_project() {
    let plane = plane(OPEN);
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    home.held_by(WINDOW);

    assert_eq!(ticket(&*home, 1), None);
    assert_eq!(on(&*home, 1, &reporting("one", Outcome::Done)), None);
    assert_eq!(on(&*home, 1, &recording()), None);
}

#[test]
fn a_chat_its_window_did_not_say_may_be_settled_here_is_left_to_the_window() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let not_here = ChatFacts {
        settles_here: false,
        ..a_task(Owed::Due)
    };
    let home = a_home(plane.path(), vec![a_chat(ASKER), not_here]);

    assert_eq!(ticket(&*home, 1), None);
    assert_eq!(on(&*home, 1, &reporting("one", Outcome::Done)), None);
}

#[test]
fn a_home_told_of_no_chat_settles_nothing_whatever_the_records_say() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), Vec::new());

    assert_eq!(ticket(&*home, 1), None);
    assert_eq!(on(&*home, 1, &recording()), None);
}

#[test]
fn a_window_that_comes_back_is_told_what_was_settled_until_it_knows() {
    let plane = plane(OPEN);
    let home = {
        its_record(plane.path());
        a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)])
    };
    reports(&*home, Outcome::Done);

    let holds = tell(&*home, whole(vec![a_chat(ASKER), a_task(Owed::Due)]));
    assert_eq!(holds.settled.len(), 1);
    assert_eq!(
        (holds.settled[0].chat, holds.settled[0].owes),
        (TASK, Owed::Sent)
    );

    // A window that says the task owes what it owes since has not said that it knows why.
    let after = whole(vec![a_chat(ASKER), a_task(Owed::Sent)]);
    assert_eq!(tell(&*home, after.clone()).settled, holds.settled);

    knows(&*home, &holds.settled[0].settlement);
    // The person took it up again: what was settled before says nothing of that.
    assert_eq!(tell(&*home, after).settled, []);
    let again = tell(&*home, whole(vec![a_chat(ASKER), a_task(Owed::Again)]));
    assert_eq!(again.settled, []);
}

#[test]
fn a_window_is_told_what_was_settled_of_a_chat_the_home_may_settle_no_more() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*home, Outcome::Done);

    // As a window says of one it finds the home stopping.
    let not_here = ChatFacts {
        settles_here: false,
        ..a_task(Owed::Due)
    };
    let holds = tell(&*home, whole(vec![a_chat(ASKER), not_here]));

    assert_eq!(holds.settled.len(), 1);
}

/// The window says that it knows what was settled as `settlement`.
fn knows(home: &dyn purlis_host::Decider, settlement: &str) {
    let telling = Telling {
        knows: vec![settlement.to_owned()],
        ..Telling::default()
    };
    assert_eq!(tell(home, telling), HomeHolds::default());
}

#[test]
fn a_report_that_leaves_a_task_owing_what_it_owed_is_told_of_as_any_other() {
    use crate::dispatchrecord::waiting_fixture::WAITING;

    // Blocked before, and blocked again with no window there.
    let blocked = plane(OPEN);
    its_record(blocked.path());
    let home = a_home(blocked.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*home, Outcome::Blocked);
    let every = whole(vec![a_chat(ASKER), a_task(Owed::Again)]);
    let first = tell(&*home, every.clone()).settled;
    knows(&*home, &first[0].settlement);
    assert!(!refused(reports(&*home, Outcome::Blocked)));

    let second = tell(&*home, every).settled;
    assert_eq!(second.len(), 1);
    assert_ne!(second[0].settlement, first[0].settlement);

    // A task that waits on its request goes on waiting, whatever it reports.
    let waiting = plane(OPEN);
    its_record(waiting.path());
    let every = whole(vec![a_chat(ASKER), a_task(WAITING)]);
    let home = a_home(waiting.path(), every.chats.clone());
    assert!(!refused(reports(&*home, Outcome::Done)));

    let settled = tell(&*home, every).settled;
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].owes, WAITING);
}

#[test]
fn what_was_settled_of_a_chat_is_told_of_no_other_chat_with_its_number() {
    let plane = plane(OPEN);
    std::fs::create_dir_all(plane.path().join("workspaces/site")).expect("the workspace");
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    on(&*home, 1, &recording()).expect("a record");
    reports(&*home, Outcome::Done);

    let another = ChatFacts {
        id: Some("20261226-999999-ffff".to_owned()),
        ..a_task(Owed::Due)
    };
    let holds = tell(&*home, whole(vec![a_chat(ASKER), another]));
    assert_eq!((holds.settled, holds.wrote), (Vec::new(), Vec::new()));

    let holds = tell(&*home, whole(vec![a_chat(ASKER), a_task(Owed::Due)]));
    assert_eq!((holds.settled.len(), holds.wrote.len()), (1, 1));
}

#[test]
fn a_window_that_arrives_while_a_report_is_settled_waits_and_is_told_of_it() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = Arc::new(Home::of(plane.path()));
    let chats = vec![a_chat(ASKER), a_task(Owed::Due)];
    home.keep(1, whole(chats.clone())).expect("kept");
    let Some(Answer::Ticket { ticket }) =
        home.settles(&Ask::Ticket { chat: TASK }, 1, &Board::default)
    else {
        panic!("no ticket");
    };
    let (took, taken) = std::sync::mpsc::channel();
    let arrives = std::cell::Cell::new(Some(took));
    // The board is read in the middle of it: whether the chat that asked still runs.
    let board = || {
        if let Some(took) = arrives.take() {
            let home = Arc::clone(&home);
            std::thread::spawn(move || {
                home.held_by(2);
                let _ = took.send(());
            });
            let meanwhile = taken.recv_timeout(std::time::Duration::from_millis(100));
            assert!(meanwhile.is_err(), "the window took it in the middle");
        }
        Board::default()
    };

    let answer = home.settles(&reporting(&ticket, Outcome::Done), 1, &board);

    assert!(
        matches!(answer, Some(Answer::Reported { .. })),
        "{answer:?}"
    );
    taken
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the window has the project");
    let again = reporting(&ticket, Outcome::Done);
    assert_eq!(
        home.settles(&again, 1, &Board::default),
        None,
        "the window's"
    );
    assert_eq!(home.keep(2, whole(chats)).expect("kept").settled.len(), 1);
}

#[test]
fn a_window_takes_the_project_while_a_record_is_written_and_is_told_to_ask_again() {
    let plane = plane(OPEN);
    let home = Home::of(plane.path());
    let chats = vec![a_task(Owed::Due)];
    home.keep(1, whole(chats.clone())).expect("kept");
    lock(&home.holds).writing = 1;

    // It waits for no git.
    home.held_by(2);

    assert!(home.keep(2, whole(chats.clone())).expect("kept").writing);
    lock(&home.holds).writing = 0;
    assert!(!home.keep(2, whole(chats)).expect("kept").writing);
}

#[test]
fn a_chats_question_is_answered_while_the_records_of_what_was_settled_are_read() {
    let plane = plane(OPEN);
    let home = Arc::new(Home::of(plane.path()));
    home.keep(1, whole(vec![a_chat(ASKER)])).expect("kept");
    // Held where those records are read.
    let reading = lock(&home.told_settled);
    let telling = std::thread::spawn({
        let home = Arc::clone(&home);
        move || home.keep(1, whole(vec![a_chat(ASKER)]))
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn({
        let home = Arc::clone(&home);
        move || say.send(home.held(ASKER).is_some())
    });

    let known = said.recv_timeout(std::time::Duration::from_secs(10));

    drop(reading);
    assert_eq!(known, Ok(true));
    telling.join().expect("told").expect("kept");
}

#[test]
fn a_report_settled_at_home_says_the_person_typed_in_the_tasks_pane() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let stepped_in = ChatFacts {
        stepped_in: true,
        ..a_task(Owed::Due)
    };
    let home = a_home(plane.path(), vec![a_chat(ASKER), stepped_in]);

    reports(&*home, Outcome::Done);

    let read = handback::take(plane.path(), For::Chat(ASKER));
    assert!(read[0].task.as_ref().is_some_and(|task| task.stepped_in));
}

#[test]
fn a_record_is_written_at_home_only_for_a_window_that_takes_it_over() {
    let plane = plane(OPEN);
    std::fs::create_dir_all(plane.path().join("workspaces/site")).expect("the workspace");
    // As a window before 1.134 tells of it.
    let not_here = ChatFacts {
        records_here: false,
        smart_closing: true,
        ..a_task(Owed::Due)
    };
    let home = a_home(plane.path(), vec![a_chat(ASKER), not_here]);

    assert_eq!(on(&*home, 1, &recording()), None);
}

#[test]
fn what_was_settled_stands_over_a_restart_of_the_home() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*home, Outcome::Done);
    drop(home);

    let another = Decides::default()
        .open("a-project", plane.path())
        .expect("a decider");
    let holds = tell(&*another, whole(vec![a_chat(ASKER), a_task(Owed::Due)]));

    assert_eq!(holds.settled.len(), 1);
}

fn recording() -> Ask {
    Ask::SessionRecord(Box::new(RecordAsk {
        chat: TASK,
        title: "Checked prod".to_owned(),
        body: "## Goal\n\ng\n\n## Done\n\nd\n\n## Decisions\n\nx\n\n## Open\n\no\n\n\
               ## How to resume\n\nr\n"
            .to_owned(),
        pieces: Vec::new(),
        cwd: None,
    }))
}

#[test]
fn a_session_record_sent_with_no_window_is_written_and_closes_nothing() {
    let plane = plane(OPEN);
    std::fs::create_dir_all(plane.path().join("workspaces/site")).expect("the workspace");
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);

    let Some(Answer::Recorded { record, closes, .. }) = on(&*home, 1, &recording()) else {
        panic!("the record was not written");
    };

    assert!(!closes);
    assert!(plane.path().join(&record).is_file(), "{record}");
}

/// Task 7's program ends with no window there, as its host keeps it and then tells the home.
fn its_program_ends(home: &dyn purlis_host::Decider, root: &Path) {
    let id = a_chat(TASK).id.expect("its id");
    let now = jiff::Timestamp::UNIX_EPOCH;
    assert_eq!(dispatchrecord::ended_unwatched(root, &id, TASK, now), 1);
    let board = serde_json::to_value(Board::default().kept()).expect("a board");
    home.ended_with_no_window(TASK, board);
}

#[test]
fn a_task_that_ends_with_no_report_and_no_window_is_told_of_at_once_and_once() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let home = a_home(root, vec![a_chat(ASKER), a_task(Owed::Due)]);

    its_program_ends(&*home, root);

    let told = handback::take(root, For::Chat(ASKER));
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].summary, handback::UNREPORTED);
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert!(crate::taskreport::told_by_its_host(&record));
}

#[test]
fn a_task_that_ends_with_its_asker_not_there_stays_owed() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let home = a_home(root, vec![a_task(Owed::Due)]);

    its_program_ends(&*home, root);

    assert!(handback::take(root, For::Chat(ASKER)).is_empty());
    assert!(dispatchrecord::read(root, &id).is_some_and(|one| one.undelivered.is_some()));
}

#[test]
fn a_task_that_reported_at_home_and_then_ends_ends_with_the_report_it_sent() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let home = a_home(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*home, Outcome::Done);

    let its = a_chat(TASK).id.expect("its id");
    let now = jiff::Timestamp::UNIX_EPOCH;
    assert_eq!(dispatchrecord::ended_unwatched(root, &its, TASK, now), 0);
    home.ended_with_no_window(TASK, Value::Null);

    assert_eq!(handback::take(root, For::Chat(ASKER)).len(), 1);
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert_eq!(record.ended_by, None);
    assert_eq!(
        record.report.expect("its report").text,
        "The rollout is healthy."
    );
}

#[test]
fn a_report_left_before_its_home_stopped_and_sent_again_is_read_once() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let before = dispatchrecord::read(root, &id).expect("its record");
    let its = dispatchrecord::settlement_of(&before);
    let first = a_home(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    reports(&*first, Outcome::Done);
    let left = handback::take(root, For::Chat(ASKER)).remove(0);
    // As a home that stopped after it left the report and before the record said so.
    let another = plane_with_the_task_still_running();
    let root = another.path();
    let id = dispatchrecord::list(root).remove(0).id;
    let running = dispatchrecord::read(root, &id).expect("its record");
    let again = dispatchrecord::settlement_of(&running);
    assert_ne!(
        its, again,
        "another dispatch's report is another settlement"
    );
    handback::leave_settling(root, For::Chat(ASKER), &left, None, &again).expect("left");

    let home = a_home(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    assert!(!refused(reports(&*home, Outcome::Done)));

    assert_eq!(handback::take(root, For::Chat(ASKER)), [left]);
}

fn plane_with_the_task_still_running() -> tempfile::TempDir {
    let another = plane(OPEN);
    its_record(another.path());
    another
}

#[test]
fn a_task_that_says_the_same_twice_is_read_twice() {
    let plane = plane(OPEN);
    its_record(plane.path());
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);

    reports(&*home, Outcome::Blocked);
    reports(&*home, Outcome::Blocked);

    assert_eq!(handback::take(plane.path(), For::Chat(ASKER)).len(), 2);
}

#[test]
fn a_window_that_comes_back_is_told_of_a_record_written_at_home_until_it_knows() {
    let plane = plane(OPEN);
    std::fs::create_dir_all(plane.path().join("workspaces/site")).expect("the workspace");
    let closing = ChatFacts {
        smart_closing: true,
        ..a_task(Owed::Due)
    };
    let home = a_home(plane.path(), vec![a_chat(ASKER), closing.clone()]);
    let Some(Answer::Recorded { record, .. }) = on(&*home, 1, &recording()) else {
        panic!("the record was not written");
    };

    let every = whole(vec![a_chat(ASKER), closing]);
    let wrote = tell(&*home, every.clone()).wrote;

    assert_eq!(wrote.len(), 1);
    assert_eq!((wrote[0].chat, &wrote[0].path), (TASK, &record));
    assert!(wrote[0].smart_closing);
    // The answer may not have reached it: its link ended, and it takes the project again.
    assert_eq!(tell(&*home, every.clone()).wrote, wrote);

    knows(&*home, &wrote[0].settlement);
    assert_eq!(tell(&*home, every).wrote, []);
}

#[test]
fn who_ended_a_task_and_how_is_kept_with_what_its_home_settles() {
    use dispatchrecord::{EndedBy, EndedWay};
    let project = tempfile::tempdir().expect("a folder");
    let root = project.path();
    let id = its_record(root);
    let task = a_chat(TASK).as_recorded();
    let record = dispatchrecord::latest_for(root, &task).expect("its record");
    let stopped = dispatchrecord::Outcome::Stopped;
    let settling = dispatchrecord::AtHome {
        lands: crate::taskreport::Lands::AsItsEnd,
        ending: dispatchrecord::ended_reporting(&record, stopped, "Closed.", None, None),
        owes: Owed::Failed,
        undelivered: None,
        unread: false,
        by: Some(EndedBy::Person),
        way: Some(EndedWay::Closed),
    };
    let settled = dispatchrecord::settled_at_home(root, &id, settling, jiff::Timestamp::UNIX_EPOCH);
    assert!(matches!(settled, Ok(true)), "{settled:?}");
    let ended = dispatchrecord::latest_for(root, &task).expect("its record");
    assert_eq!(ended.ended_by, Some(EndedBy::Person));
    assert_eq!(ended.ended_way, Some(EndedWay::Closed));
}
