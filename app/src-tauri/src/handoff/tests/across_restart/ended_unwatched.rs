// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task's end its session host settled, told to a window after it** (#2226): the chat that
//! asked reads one report of it, whichever of the two comes first and whether that chat is open.

use purlis_core::dispatched::Waited;
use purlis_core::dispatchrestart;
use purlis_core::handback;
use purlis_core::reopen::Owed;

use super::*;

/// One end, as the chat that asked reads it: purlis's word that the task went without a report.
fn one_end() -> Vec<(String, bool, bool)> {
    vec![("check prod".to_owned(), true, false)]
}

/// The session host settles the end of task `task`, as it does where it sees no window.
fn its_host_settles(held: &Held, task: u32) {
    let worker = record_of(held, task).worker.chat;
    let settled = dispatchrecord::ended_unwatched(
        held.root(),
        worker.id.as_deref().expect("its id"),
        task,
        jiff::Timestamp::now(),
    );
    assert_eq!(settled, 1, "precondition: the host settled it");
}

/// This window is told that `task`'s program ended.
fn the_window_is_told(held: &Held, task: u32) {
    let deciding = held.chats().deciding();
    unreported(held, task, &deciding);
}

/// The app went without a quit, and the next window reattaches `running`, of the chats `held` had.
fn comes_back(
    plane: &Plane,
    was: (Pretend, Planes, Arc<Held>),
    running: &[u32],
) -> (Pretend, Planes, PlaneId, Arc<Held>) {
    let mut at_quit = quits(&was.2);
    at_quit
        .chats
        .retain(|chat| chat.number.is_some_and(|number| running.contains(&number)));
    let host = Pretend::default();
    for chat in running {
        host.leaves_running(*chat, None);
    }
    let planes = planes_on(&host);
    let (id, held, _opened) = reopens(plane, was, &planes, Ok(at_quit), Choice::ReopenAll);
    (host, planes, id, held)
}

fn owes(held: &Held, task: u32) -> Option<Owed> {
    held.chats().handed_from(task).map(|from| from.report)
}

#[test]
fn a_task_the_person_started_that_ended_with_no_window_there_is_still_reported_to_its_tab() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = ask_from_the_tab(&held, &id, steward, "devops", "check prod")
        .expect("it starts")
        .session;
    its_host_settles(&held, task);
    assert!(
        record_of(&held, task).undelivered.is_none(),
        "precondition: a host marks the person's own task as owed to no chat"
    );

    let (_host, _planes, _id, held) = comes_back(&plane, (host, planes, held), &[steward, task]);
    the_window_is_told(&held, task);

    assert_eq!(waiting(&held, For::Chat(steward)), one_end());
}

#[test]
fn an_asker_handed_its_host_s_word_is_told_once_and_a_wait_takes_that_word_back() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    its_host_settles(&held, task);
    let (host, _planes, id, held) = comes_back(&plane, (host, planes, held), &[steward, task]);
    rests(&held, steward);
    let before = host.typed(steward).len();

    host.program_ends(task, KILLED());

    eventually(|| (host.typed(steward).len() > before).then_some(()))
        .expect("the idle asker is told a report landed");
    let said = asks(
        &held,
        &id,
        steward,
        What::Wait {
            of: task,
            within_secs: 1,
        },
    );
    assert!(
        matches!(&said, Answer::Task(answered)
            if matches!(&**answered, Answered::Waited { what: Waited::Reported { .. }, .. })),
        "{said:?}"
    );
    // The waiting command has it, and says so: only that takes the file.
    assert_eq!(
        asks(&held, &id, steward, What::Read { of: task }),
        Answer::Task(Box::new(Answered::Noted))
    );
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());
    assert_eq!(host.typed(steward).len(), before + 1, "one line");
}

#[test]
fn an_end_told_while_its_host_s_mark_still_stands_is_reported_once_and_owed_no_more() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    let (_host, _planes, _id, held) = comes_back(&plane, (host, planes, held), &[steward, task]);
    its_host_settles(&held, task);
    assert!(record_of(&held, task).undelivered.is_some());

    the_window_is_told(&held, task);

    assert!(record_of(&held, task).undelivered.is_none());
    let later = dispatchrestart::take_back(held.root(), |_| true);
    assert_eq!(later, Vec::new(), "a later hand-over has nothing to add");
    assert_eq!(waiting(&held, For::Chat(steward)), one_end());
}

#[test]
fn an_end_that_cannot_be_told_is_still_owed() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    let (_host, _planes, _id, held) = comes_back(&plane, (host, planes, held), &[steward, task]);
    its_host_settles(&held, task);
    // The asker's folder cannot be made: a file has its name.
    std::fs::create_dir_all(handback::dir(held.root())).expect("the reports' folder");
    let blocked = handback::dir(held.root()).join(format!("chat-{steward}"));
    std::fs::write(&blocked, "").expect("a file in its place");

    the_window_is_told(&held, task);

    assert!(record_of(&held, task).undelivered.is_some());
    assert_eq!(owes(&held, task), Some(Owed::Due));
    // And it is told once it can be.
    std::fs::remove_file(&blocked).expect("the file goes");
    the_window_is_told(&held, task);
    assert_eq!(waiting(&held, For::Chat(steward)), one_end());
    assert!(record_of(&held, task).undelivered.is_none());
}

/// A report left in the steward's folder for its next turn.
fn left_for(held: &Held, steward: u32, task: u32) -> std::path::PathBuf {
    let report = handback::Handback {
        from: "check prod".to_owned(),
        from_workspace: Place::Workspace("alpha".to_owned()),
        to: "steward".to_owned(),
        to_workspace: Place::Workspace("alpha".to_owned()),
        summary: handback::UNREPORTED.to_owned(),
        task: Some(handback::Task::unreported(None, false)),
        answered: None,
        stopped: None,
    };
    assert_eq!(owes(held, task), Some(Owed::Due), "precondition");
    handback::leave_at(held.root(), For::Chat(steward), &report).expect("it is left")
}

#[test]
fn a_host_that_settles_an_end_as_a_window_reports_it_leaves_nothing_owed() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_working_task();
    // The window read a record nothing had settled, and left its report; then the host settled.
    let left = left_for(&held, steward, task);
    its_host_settles(&held, task);

    owed_no_more(&held, task, false, &left);

    assert!(record_of(&held, task).undelivered.is_none());
    assert_eq!(waiting(&held, For::Chat(steward)), one_end());
}

#[test]
fn a_report_another_handed_over_meanwhile_is_taken_back() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_working_task();
    its_host_settles(&held, task);
    let left = left_for(&held, steward, task);
    let id = record_of(&held, task).id;
    dispatchrecord::delivered_late(held.root(), &id).expect("another claims it");

    owed_no_more(&held, task, true, &left);

    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());
}

#[test]
fn an_end_told_while_its_asker_is_closed_is_read_once_by_the_asker_resumed() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    let asker = record_of(&held, task).asker.chat.id.expect("its id");
    let (_host, _planes, _id, held) = comes_back(&plane, (host, planes, held), &[task]);
    assert_eq!(owes(&held, task), Some(Owed::Due), "precondition");
    its_host_settles(&held, task);

    the_window_is_told(&held, task);
    crate::restored::reopening(&held, &asker, || Ok(steward)).expect("the asker is resumed");

    assert_eq!(waiting(&held, For::Chat(steward)), one_end());
    let alpha = Place::Workspace("alpha".to_owned());
    assert_eq!(waiting(&held, For::Place(&alpha)), Vec::new());
    assert!(record_of(&held, task).undelivered.is_none());
}

/// As above for a task that waits on its request (#10653): it had reported, so its program's end
/// is no end of its dispatch, and nothing of it reaches the chat that asked as a report.
#[test]
fn a_waiting_task_whose_program_ended_with_no_window_there_waits_on_and_no_report_is_told() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    held.chats().owes(task, Owed::Waiting { request: 12 });
    let record = record_of(&held, task);
    // Its report could not be written on its record: it waits all the same.
    assert!(record.earlier.is_empty(), "precondition");
    let id = record.worker.chat.id.expect("its id");
    let now = jiff::Timestamp::now();

    let settled = dispatchrecord::ended_unwatched(held.root(), &id, task, now);
    let (_host, _planes, _id, held) = comes_back(&plane, (host, planes, held), &[steward, task]);
    the_window_is_told(&held, task);

    assert_eq!(settled, 0, "its wait goes on");
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());
    assert!(record_of(&held, task).running());
    assert!(record_of(&held, task).undelivered.is_none());
    assert_eq!(owes(&held, task), Some(Owed::Waiting { request: 12 }));
}
