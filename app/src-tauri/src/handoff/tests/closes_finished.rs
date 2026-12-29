// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat closes its finished task whose chat has closed already (#10458). A task's chat closes
//! at its report (#1485), so this is what most closes meet: only the task's dispatch record is
//! left to clear.
//!
//! Against the app's own records, on a pretend session host. A restart is two apps, one after
//! the other, as in [`super::across_restart`].

use purlis_core::dispatched::{Answered, What};
use purlis_core::dispatchrecord::{self, Record};

use super::across_restart::{launches_again, quits};
use super::ends_at_report::{finished_under, reports_and_ends, reports_as_and_ends};
use super::reports_from_last_message::{
    a_finished_open_task, closes_counting_reads, seeds_ended_dispatches,
};
use super::*;

/// How many other dispatches the store of a project that has run many tasks holds here.
const SEEDED: usize = 300;

/// A steward chat and its task, which has reported and whose chat has closed.
fn a_closed_finished_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    reports_and_ends(&held, &id, task);
    assert!(!open_chats(&held).contains(&task), "its chat has closed");
    assert_eq!(finished_under(&held, steward).len(), 1, "it is a row");
    (plane, host, planes, id, held, steward, task)
}

/// [`a_closed_finished_task`], after a quit and the launch that follows it.
fn a_finished_task_from_before_a_restart() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32)
{
    let (plane, host, planes, _id, held, steward, task) = a_closed_finished_task();
    let at_quit = quits(&held);
    let (host, planes, id, held, _opened) = launches_again(&plane, (host, planes, held), &at_quit);
    assert!(open_chats(&held).contains(&steward), "the steward is back");
    assert_eq!(finished_under(&held, steward).len(), 1, "it is still a row");
    (plane, host, planes, id, held, steward, task)
}

/// Rewrites the dispatch record of chat `asker`'s one finished row by `edit`. The store's
/// summary is removed, so the next read builds it from the record as it is now.
fn its_record_says(held: &Held, asker: u32, edit: impl FnOnce(&mut Record)) {
    let row = finished_under(held, asker).remove(0);
    let mut record = dispatchrecord::read(held.root(), &row.id).expect("its record");
    edit(&mut record);
    std::fs::write(
        dispatchrecord::dir(held.root()).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(&record).expect("it serializes"),
    )
    .expect("written");
    let summary = dispatchrecord::dir(held.root()).join(dispatchrecord::SUMMARY_NAME);
    let _ = std::fs::remove_file(summary);
}

/// The number and the name a close was answered with.
fn closed(said: Answer) -> (u32, String) {
    let Answer::Task(answered) = said else {
        panic!("closed, not {said:?}");
    };
    let Answered::Closed { of, name, .. } = *answered else {
        panic!("closed, not {answered:?}");
    };
    (of, name)
}

/// What `purlis dispatch list` prints for chat `asker`.
fn its_list(held: &Held, id: &PlaneId, asker: u32) -> String {
    let Answer::Task(answered) = asks(held, id, asker, What::List) else {
        panic!("a list");
    };
    let Answered::Listed { rows, .. } = *answered else {
        panic!("a list, not {answered:?}");
    };
    purlis_core::dispatched::list_text(&rows)
}

#[test]
fn closing_a_finished_task_reads_no_more_records_in_a_large_store_10458() {
    let (_plane, _host, _planes, id, held, steward, task) = a_closed_finished_task();
    let row = finished_under(&held, steward).remove(0);
    seeds_ended_dispatches(&held, &row.id, SEEDED);

    let (said, read) = closes_counting_reads(&held, &id, steward, task);

    assert_eq!(closed(said), (task, "check prod".to_owned()));
    assert_eq!(finished_under(&held, steward), Vec::new());
    assert!(
        read < SEEDED / 10,
        "the close's answer read {read} record files in a store of {} records",
        SEEDED + 1
    );
}

#[test]
fn a_finished_task_from_before_a_restart_is_closed_by_the_number_its_list_gives_it_10458() {
    let (plane, _host, _planes, id, held, steward, task) = a_finished_task_from_before_a_restart();
    let row = finished_under(&held, steward).remove(0);
    seeds_ended_dispatches(&held, &row.id, SEEDED);

    // Another chat of the project, which did not dispatch it, cannot close it.
    let alpha = held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    let said = asks(&held, &id, other, What::Close { of: task });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert_eq!(finished_under(&held, steward).len(), 1);

    let listed = its_list(&held, &id, steward);
    let (said, read) = closes_counting_reads(&held, &id, steward, task);

    assert_eq!(closed(said), (task, "check prod".to_owned()));
    assert_eq!(finished_under(&held, steward), Vec::new());
    assert!(
        read < SEEDED / 10,
        "the close's answer read {read} record files in a store of {} records",
        SEEDED + 1
    );
    assert!(
        listed.contains(&format!("`purlis dispatch close {task}`")),
        "its list said how to close it: {listed}"
    );
    // Asked again, as a chat whose first ask got no answer asks: it stays closed (#8267).
    let again = asks(&held, &id, steward, What::Close { of: task });
    assert_eq!(closed(again), (task, "check prod".to_owned()));
}

#[test]
fn a_finished_task_whose_record_has_an_earlier_number_of_its_chat_is_closed_with_its_row_10458() {
    // A chat started again in its own place keeps its id and is dealt a new number, and its
    // dispatch record keeps the number it was opened under.
    let (_plane, _host, _planes, id, held, steward, task) = a_closed_finished_task();
    its_record_says(&held, steward, |record| record.worker.chat.chat = 9_000);

    let said = asks(&held, &id, steward, What::Close { of: task });

    assert_eq!(closed(said), (task, "check prod".to_owned()));
    assert_eq!(finished_under(&held, steward), Vec::new());
}

#[test]
fn a_task_the_person_started_is_not_closed_by_the_chat_after_a_restart_10458() {
    let (_plane, _host, _planes, id, held, steward, task) = a_finished_task_from_before_a_restart();
    its_record_says(&held, steward, |record| record.asker.by_person = true);

    let said = asks(&held, &id, steward, What::Close { of: task });

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert_eq!(finished_under(&held, steward).len(), 1);
    let listed = its_list(&held, &id, steward);
    assert!(!listed.contains("purlis dispatch close"), "{listed}");
}

#[test]
fn a_task_the_person_started_is_not_closed_by_the_chat_in_the_same_launch_10560() {
    if ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let theirs = ask_from_the_tab(&held, &id, steward, "devops", "check prod")
        .expect("the person's ask starts")
        .session;
    reports_as_and_ends(&held, &id, theirs, Outcome::Failed);
    // Its report does not end it: it is their conversation, and a row once they close it.
    closes(&held, theirs).expect("the person closes it");
    assert!(!open_chats(&held).contains(&theirs), "its chat has closed");
    let rows = finished_under(&held, steward);
    assert_eq!(rows.len(), 1, "it is a row");
    let needs_you = held.hooks().board().failed_tasks(steward);
    assert_eq!(needs_you.len(), 1, "it needs the person: {needs_you:?}");

    let said = asks(&held, &id, steward, What::Close { of: theirs });

    let Answer::No { why } = said else {
        panic!("refused, not {said:?}");
    };
    assert_eq!(why, purlis_core::dispatched::asked_by_the_person(theirs));
    assert_eq!(finished_under(&held, steward), rows);
    assert_eq!(held.hooks().board().failed_tasks(steward), needs_you);
}

#[test]
fn a_finished_task_is_not_closed_by_a_number_that_is_another_chat_s_now_10560() {
    // Its number was dealt again after the restart: its record still has it, and the app
    // knows which chat it is now.
    let (plane, _host, _planes, id, held, steward, _task) = a_finished_task_from_before_a_restart();
    let alpha = held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    its_record_says(&held, steward, |record| record.worker.chat.chat = other);
    let rows = finished_under(&held, steward);
    assert_eq!(rows.len(), 1, "it is still a row");

    let listed = its_list(&held, &id, steward);
    let said = asks(&held, &id, steward, What::Close { of: other });

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert_eq!(finished_under(&held, steward), rows);
    // So its list does not say to close it by that number.
    assert!(!listed.contains("purlis dispatch close"), "{listed}");
}

#[test]
fn closing_an_open_task_leaves_the_row_of_another_that_had_its_number_10560() {
    let (_plane, _host, _planes, id, held, steward, open) = a_finished_open_task();
    let (its_record, _) = crate::finished::task_record(&held, open).expect("it has a record");
    let earlier = a_task_of(&held, &id, steward, "check staging");
    reports_and_ends(&held, &id, earlier);
    // The earlier one had the number the open one has now, whose own record is gone.
    its_record_says(&held, steward, |record| record.worker.chat.chat = open);
    std::fs::remove_file(dispatchrecord::dir(held.root()).join(format!("{its_record}.json")))
        .expect("removed");
    let rows = finished_under(&held, steward);
    assert_eq!(rows.len(), 1, "the earlier one is a row");

    let said = asks(&held, &id, steward, What::Close { of: open });

    assert_eq!(closed(said).0, open);
    assert!(!open_chats(&held).contains(&open), "it is closed");
    assert_eq!(finished_under(&held, steward), rows);
}
