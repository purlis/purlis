// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::chatrecords::StartedBy;
use crate::dispatchrecord::{
    self, Asker, Changed, ChatRef, EndedBy, EndedWay, Ending, Mode, Opening, Outcome, Place,
    Report, Worker,
};

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn at(time: &str) -> jiff::Timestamp {
    str::parse::<jiff::Timestamp>(time).unwrap()
}

const ASKER_ID: &str = "01K6ASKER0000000000000000A";
const WORKER_ID: &str = "01K6W0RKER000000000000000B";

/// A task chat 641 worked for `steward 3`, opened and not yet ended.
fn task_641(root: &std::path::Path) -> String {
    task_641_as(root, Some(WORKER_ID))
}

/// [`task_641`], its chat given `id`: none for a task no chat ever was.
fn task_641_as(root: &std::path::Path, id: Option<&str>) -> String {
    let opening = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: ChatRef {
                chat: 3,
                id: Some(ASKER_ID.to_owned()),
                name: "steward 3".to_owned(),
                persona: Some("steward".to_owned()),
            },
            workspace: Some("smart-ide".to_owned()),
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: Some("steward".to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: 641,
                id: id.map(str::to_owned),
                name: "Signed commits #5607".to_owned(),
                persona: Some("steward".to_owned()),
            },
            harness: Some("claude".to_owned()),
            profile: None,
            session_record: None,
            rest: Default::default(),
        },
        task: Some("Signed commits #5607".to_owned()),
        place: Place {
            workspace: Some("smart-ide".to_owned()),
            folder: Some("workspaces/smart-ide".to_owned()),
            worktree: None,
            rest: Default::default(),
        },
        brief: "Sign the commits.".to_owned(),
        report_owed: true,
    };
    dispatchrecord::open(root, opening, at("2026-11-11T10:00:00Z"))
        .unwrap()
        .id
}

fn report(outcome: Outcome, text: &str) -> Ending {
    Ending {
        report: Some(Report {
            outcome,
            text: text.to_owned(),
            changed: Changed::default(),
            rest: Default::default(),
        }),
        usage: None,
    }
}

fn open_chat(number: u32, id: &str) -> OpenChat {
    OpenChat {
        number,
        id: Some(id.to_owned()),
        earlier: Vec::new(),
    }
}

#[test]
fn an_open_chat_is_found_open_under_its_number() {
    let (_dir, root) = project();
    let found = by_number_in(&root, 641, &[open_chat(641, WORKER_ID)]);
    assert_eq!(found, Found::Open { number: 641 });
}

#[test]
fn a_finished_task_is_found_ended_with_its_record() {
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close(
        &root,
        &id,
        report(Outcome::Done, "Signed all 12."),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let Found::Ended(ended) = by_number_in(&root, 641, &[open_chat(3, ASKER_ID)]) else {
        panic!("not found ended");
    };
    assert_eq!(ended.record.id, id);
    assert_eq!(ended.record.worker.chat.id.as_deref(), Some(WORKER_ID));
    assert_eq!(
        dispatchrecord::Finished::of(&ended.record),
        Some(dispatchrecord::Finished::Done)
    );
}

#[test]
fn a_task_the_person_closed_is_found_ended_as_closed() {
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close_as(
        &root,
        &id,
        report(Outcome::Stopped, "closed by the person"),
        Some(EndedBy::Person),
        Some(EndedWay::Closed),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let Found::Ended(ended) = by_number_in(&root, 641, &[]) else {
        panic!("not found ended");
    };
    assert_eq!(
        dispatchrecord::Finished::of(&ended.record),
        Some(dispatchrecord::Finished::ClosedByThePerson)
    );
}

#[test]
fn a_chat_started_again_is_found_under_its_new_number() {
    // A restart keeps the ULID and deals a new number: 641 is the record's, 668 the chat's now.
    let (_dir, root) = project();
    task_641(&root);
    let found = by_number_in(&root, 641, &[open_chat(668, WORKER_ID)]);
    assert_eq!(found, Found::Restarted { now: 668 });
}

#[test]
fn a_finished_task_reopened_is_found_under_its_new_number() {
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close(
        &root,
        &id,
        report(Outcome::Done, "ok"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let found = by_number_in(&root, 641, &[open_chat(668, WORKER_ID)]);
    assert_eq!(found, Found::Restarted { now: 668 });
}

#[test]
fn an_unknown_number_is_no_chat() {
    let (_dir, root) = project();
    task_641(&root);
    assert_eq!(
        by_number_in(&root, 9999, &[open_chat(3, ASKER_ID)]),
        Found::NoChat
    );
}

#[test]
fn a_running_task_whose_chat_is_not_open_is_no_chat() {
    // Its record is open and no chat has it: nothing to show a card of yet.
    let (_dir, root) = project();
    task_641(&root);
    assert_eq!(by_number_in(&root, 641, &[]), Found::NoChat);
}

#[test]
fn the_newest_record_of_a_number_answers() {
    let (_dir, root) = project();
    let first = task_641(&root);
    dispatchrecord::close(
        &root,
        &first,
        report(Outcome::Blocked, "stuck"),
        at("2026-11-11T10:30:00Z"),
    )
    .unwrap();
    let second = task_641(&root);
    dispatchrecord::close(
        &root,
        &second,
        report(Outcome::Done, "done"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let Found::Ended(ended) = by_number_in(&root, 641, &[]) else {
        panic!("not found ended");
    };
    assert_eq!(ended.record.id, second);
}

#[test]
fn a_task_that_never_started_is_no_chat() {
    // Its number was dealt for a chat that never was, and names nobody (#1497).
    let (_dir, root) = project();
    let id = task_641_as(&root, None);
    dispatchrecord::did_not_start(&root, &id, "no profile", 1, at("2026-11-11T10:01:00Z")).unwrap();
    assert_eq!(by_number_in(&root, 641, &[]), Found::NoChat);
}

// #6304: a chat no dispatch started, kept by the app as it closed (`chatrecords`).

const ORDINARY_ID: &str = "01K6CHATS0000000000000000C";

/// Chat 702, started by the person in the window and closed by them.
fn closed_702() -> ChatRecord {
    ChatRecord {
        number: 702,
        id: ORDINARY_ID.to_owned(),
        title: "Tidy the changelog".to_owned(),
        started: "2026-11-12T09:00:00Z".to_owned(),
        ended: "2026-11-12T09:40:00Z".to_owned(),
        started_by: StartedBy::Person,
        place: "smart-ide".to_owned(),
        earlier: Vec::new(),
        chat: None,
    }
}

#[test]
fn an_ordinary_chat_that_closed_is_found_closed_with_its_record() {
    let (_dir, root) = project();
    chatrecords::keep(&root, &closed_702()).unwrap();
    assert_eq!(
        by_number_in(&root, 702, &[open_chat(3, ASKER_ID)]),
        Found::Closed(Box::new(closed_702()))
    );
}

#[test]
fn an_ordinary_chat_open_again_is_found_under_its_new_number() {
    let (_dir, root) = project();
    chatrecords::keep(&root, &closed_702()).unwrap();
    assert_eq!(
        by_number_in(&root, 702, &[open_chat(731, ORDINARY_ID)]),
        Found::Restarted { now: 731 }
    );
}

#[test]
fn a_dispatch_record_answers_before_the_chat_record_of_its_number() {
    // A task's chat is kept both ways as it closes: its dispatch record is the fuller card.
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close(
        &root,
        &id,
        report(Outcome::Done, "ok"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    chatrecords::keep(
        &root,
        &ChatRecord {
            number: 641,
            id: WORKER_ID.to_owned(),
            ..closed_702()
        },
    )
    .unwrap();
    assert!(matches!(by_number_in(&root, 641, &[]), Found::Ended(_)));
}

#[test]
fn the_records_read_once_answer_as_one_read_does() {
    let (_dir, root) = project();
    chatrecords::keep(&root, &closed_702()).unwrap();
    let known = Known::read(&root);
    assert_eq!(by_number(702, &[], &known), by_number_in(&root, 702, &[]));
    assert_eq!(by_number(9999, &[], &known), Found::NoChat);
}

// A dispatch record answers only where it makes a card: a handoff's, or a task's that owed no
// report, has none (`Finished::of` is None), so the chat's own record answers for it.

/// [`task_641`] as `mode`, owing a report or not, ended with no report.
fn ended_unreported(root: &std::path::Path, mode: Mode, report_owed: bool) {
    let opening = Opening {
        mode,
        asker: Asker {
            chat: ChatRef {
                chat: 3,
                id: Some(ASKER_ID.to_owned()),
                name: "steward 3".to_owned(),
                persona: Some("steward".to_owned()),
            },
            workspace: Some("smart-ide".to_owned()),
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: Some("steward".to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: 641,
                id: Some(WORKER_ID.to_owned()),
                name: "Signed commits #5607".to_owned(),
                persona: Some("steward".to_owned()),
            },
            harness: Some("claude".to_owned()),
            profile: None,
            session_record: None,
            rest: Default::default(),
        },
        task: Some("Signed commits #5607".to_owned()),
        place: Place {
            workspace: Some("smart-ide".to_owned()),
            folder: Some("workspaces/smart-ide".to_owned()),
            worktree: None,
            rest: Default::default(),
        },
        brief: "Sign the commits.".to_owned(),
        report_owed,
    };
    let id = dispatchrecord::open(root, opening, at("2026-11-11T10:00:00Z"))
        .unwrap()
        .id;
    dispatchrecord::close(
        root,
        &id,
        Ending {
            report: None,
            usage: None,
        },
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
}

/// Chat 641's own record, as the app kept it as it closed: handed off to by `steward 3`.
fn closed_641() -> ChatRecord {
    ChatRecord {
        number: 641,
        id: WORKER_ID.to_owned(),
        title: "Signed commits #5607".to_owned(),
        started: "2026-11-11T10:00:00Z".to_owned(),
        ended: "2026-11-11T11:08:00Z".to_owned(),
        started_by: StartedBy::Chat {
            name: "steward 3".to_owned(),
        },
        place: "smart-ide".to_owned(),
        earlier: Vec::new(),
        chat: None,
    }
}

#[test]
fn a_closed_handoff_is_found_closed_with_its_chat_record() {
    let (_dir, root) = project();
    ended_unreported(&root, Mode::Handoff, false);
    chatrecords::keep(&root, &closed_641()).unwrap();
    assert_eq!(
        by_number_in(&root, 641, &[open_chat(3, ASKER_ID)]),
        Found::Closed(Box::new(closed_641()))
    );
}

#[test]
fn a_task_that_ended_owing_no_report_is_found_closed_with_its_chat_record() {
    let (_dir, root) = project();
    ended_unreported(&root, Mode::Task, false);
    chatrecords::keep(&root, &closed_641()).unwrap();
    assert_eq!(
        by_number_in(&root, 641, &[]),
        Found::Closed(Box::new(closed_641()))
    );
}

#[test]
fn a_running_task_whose_chat_closed_is_found_closed_with_its_chat_record() {
    let (_dir, root) = project();
    task_641(&root);
    chatrecords::keep(&root, &closed_641()).unwrap();
    assert_eq!(
        by_number_in(&root, 641, &[]),
        Found::Closed(Box::new(closed_641()))
    );
}

#[test]
fn a_closed_handoff_never_shows_another_chats_record_of_its_number() {
    // The count of numbers starts over where the record of open chats could not be read, so
    // 641 may be an older chat's too: the handoff's ULID says which chat it was.
    let (_dir, root) = project();
    ended_unreported(&root, Mode::Handoff, false);
    chatrecords::keep(
        &root,
        &ChatRecord {
            number: 641,
            ..closed_702()
        },
    )
    .unwrap();
    assert_eq!(by_number_in(&root, 641, &[]), Found::NoChat);
}

#[test]
fn a_closed_handoff_is_found_by_its_ulid_closed_again_under_a_later_number() {
    let (_dir, root) = project();
    ended_unreported(&root, Mode::Handoff, false);
    let later = ChatRecord {
        number: 668,
        ..closed_641()
    };
    chatrecords::keep(&root, &later).unwrap();
    assert_eq!(
        by_number_in(&root, 641, &[]),
        Found::Closed(Box::new(later))
    );
}

// #6486: a restart deals a new number and keeps the ULID, so every number a chat had answers.

#[test]
fn an_open_chat_is_found_under_every_number_it_had_before_a_restart() {
    let (_dir, root) = project();
    let restarted = OpenChat {
        earlier: vec![702, 715],
        ..open_chat(731, ORDINARY_ID)
    };
    for was in [702, 715] {
        assert_eq!(
            by_number_in(&root, was, std::slice::from_ref(&restarted)),
            Found::Restarted { now: 731 },
            "chat {was}"
        );
    }
    assert_eq!(
        by_number_in(&root, 716, std::slice::from_ref(&restarted)),
        Found::NoChat
    );
}

#[test]
fn a_closed_chat_is_found_under_every_number_it_had_before_a_restart() {
    let (_dir, root) = project();
    let closed = ChatRecord {
        number: 731,
        earlier: vec![702, 715],
        ..closed_702()
    };
    chatrecords::keep(&root, &closed).unwrap();
    for was in [702, 715, 731] {
        assert_eq!(
            by_number_in(&root, was, &[]),
            Found::Closed(Box::new(closed.clone())),
            "chat {was}"
        );
    }
}

// #6484: the Chats list's filter finds a closed chat among those not open again.

#[test]
fn the_closed_chats_are_every_record_but_those_open_again() {
    const OTHER_ID: &str = "01K6CHATS0000000000000000D";
    let reopened = ChatRecord {
        number: 650,
        id: OTHER_ID.to_owned(),
        ..closed_702()
    };
    let chats = vec![closed_702(), reopened];

    let closed = closed_now(&chats, &[open_chat(731, OTHER_ID)]);

    assert_eq!(
        closed.iter().map(|chat| chat.number).collect::<Vec<_>>(),
        [702]
    );
}

// #6685's review: a row of the Chats list's filter opens its own chat, by its ULID, never by the
// number typed, which more than one record may answer to where a number was dealt twice (#6740).

#[test]
fn a_closed_chat_is_found_by_its_ulid_where_a_newer_record_answers_to_its_number() {
    let (_dir, root) = project();
    const RESTARTED_ID: &str = "01K6CHATS0000000000000000D";
    let restarted = ChatRecord {
        number: 731,
        id: RESTARTED_ID.to_owned(),
        earlier: vec![702],
        ended: "2026-11-12T11:00:00Z".to_owned(),
        ..closed_702()
    };
    chatrecords::keep_all(&root, &[restarted.clone(), closed_702()]).unwrap();
    assert_eq!(
        by_number_in(&root, 702, &[]),
        Found::Closed(Box::new(restarted.clone())),
        "the newest record answers to the number"
    );

    assert_eq!(
        by_id_in(&root, ORDINARY_ID, &[]),
        Found::Closed(Box::new(closed_702()))
    );
    assert_eq!(
        by_id_in(&root, RESTARTED_ID, &[]),
        Found::Closed(Box::new(restarted))
    );
}

#[test]
fn a_closed_chat_is_found_by_its_ulid_where_a_task_s_record_names_its_number() {
    // A task's chat 641 finished; another chat closed under 641 too.
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close(
        &root,
        &id,
        report(Outcome::Done, "ok"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let closed = ChatRecord {
        number: 641,
        ..closed_702()
    };
    chatrecords::keep(&root, &closed).unwrap();
    assert!(matches!(by_number_in(&root, 641, &[]), Found::Ended(_)));

    assert_eq!(
        by_id_in(&root, ORDINARY_ID, &[]),
        Found::Closed(Box::new(closed))
    );
}

#[test]
fn a_finished_task_s_chat_is_found_by_its_ulid_ended_with_its_record() {
    let (_dir, root) = project();
    let id = task_641(&root);
    dispatchrecord::close(
        &root,
        &id,
        report(Outcome::Done, "ok"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    assert!(matches!(by_id_in(&root, WORKER_ID, &[]), Found::Ended(_)));
}

#[test]
fn a_chat_open_again_is_found_by_its_ulid_under_its_new_number() {
    let (_dir, root) = project();
    chatrecords::keep(&root, &closed_702()).unwrap();
    assert_eq!(
        by_id_in(&root, ORDINARY_ID, &[open_chat(760, ORDINARY_ID)]),
        Found::Restarted { now: 760 }
    );
    assert_eq!(
        by_id_in(&root, "01K6CHATS0000000000000000Z", &[]),
        Found::NoChat
    );
}

/// Task 641, finished, its chat renumbered 702 by a restart before it closed (#7145).
fn finished_641_closed_as_702(root: &std::path::Path) -> ChatRecord {
    let id = task_641(root);
    dispatchrecord::close(
        root,
        &id,
        report(Outcome::Done, "ok"),
        at("2026-11-11T11:08:00Z"),
    )
    .unwrap();
    let closed = ChatRecord {
        number: 702,
        earlier: vec![641],
        ..closed_641()
    };
    chatrecords::keep(root, &closed).unwrap();
    closed
}

#[test]
fn a_finished_task_is_found_ended_with_the_record_its_chat_closed_under_from_the_same_read() {
    // #7145: what its card is titled by comes with the lookup, never from a second read.
    let (_dir, root) = project();
    let closed = finished_641_closed_as_702(&root);

    for found in [
        by_number_in(&root, 641, &[]),
        by_id_in(&root, WORKER_ID, &[]),
    ] {
        let Found::Ended(ended) = found else {
            panic!("not found ended: {found:?}");
        };
        assert_eq!(ended.closed.as_ref(), Some(&closed));
    }
}

#[test]
fn a_renumbered_task_is_found_ended_by_the_number_its_chat_closed_under() {
    // #7145: no dispatch record names 702, the number a restart dealt its chat; its record of
    // the close does, and the task's card answers for it, not a bare closed chat's.
    let (_dir, root) = project();
    let closed = finished_641_closed_as_702(&root);

    let Found::Ended(ended) = by_number_in(&root, 702, &[]) else {
        panic!("not found ended");
    };
    assert_eq!(ended.record.worker.chat.id.as_deref(), Some(WORKER_ID));
    assert_eq!(ended.closed, Some(closed));
}

#[test]
fn a_renumbered_task_open_again_is_found_under_its_new_number_by_the_number_it_closed_under() {
    let (_dir, root) = project();
    finished_641_closed_as_702(&root);

    assert_eq!(
        by_number_in(&root, 702, &[open_chat(760, WORKER_ID)]),
        Found::Restarted { now: 760 }
    );
}
