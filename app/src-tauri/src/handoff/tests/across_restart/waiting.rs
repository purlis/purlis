// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task waiting on its request, across a restart** (#10653): it comes back waiting as the
//! same chat, or it ends, and the chat that asked for it is told of that once, whatever ended
//! first.

use purlis_core::dispatchrecord::Outcome as Said;
use purlis_core::dispatchtalk::{person_said, waiting as messages_for};
use purlis_core::forge::pr::{Polled, State as Stands};
use purlis_core::reopen::Owed;

use super::*;
use crate::requestends::{OfAProject, Reader, Waiting as _};

const REQUEST: u64 = 12;

/// A steward chat and its task, which reported and waits on request 12 at rest.
fn a_steward_and_a_waiting_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let made = a_steward_and_a_working_task();
    let (_, _, _, _, held, _, task) = &made;
    the_board_hears(held, *task, Event::Stop);
    held.chats().owes(*task, Owed::Waiting { request: REQUEST });
    crate::dispatches::reported_while_waiting(held, *task, Said::Done, "Built.", None);
    made
}

/// The steward tells `task` of a fix, and whatever that woke is done.
fn tells(held: &Held, id: &PlaneId, steward: u32, task: u32) {
    let said = asks(
        held,
        id,
        steward,
        What::Tell {
            to: task,
            text: "The build is red.".to_owned(),
        },
    );
    assert!(matches!(said, Answer::Task(_)), "{said:?}");
    crate::dispatched::woke_later::settled();
}

/// purlis's own words that wait for chat `chat`'s next turn.
fn words_for(held: &Held, chat: u32) -> Vec<String> {
    crate::dispatched::woke_later::settled();
    held.tasks()
        .ledger()
        .talk
        .from_person(chat)
        .iter()
        .map(person_said)
        .collect()
}

/// The one thing chat `chat` was told.
fn told_once(held: &Held, chat: u32) -> String {
    let told = words_for(held, chat);
    let [told] = told.as_slice() else {
        panic!("told once: {told:?}");
    };
    told.clone()
}

fn id_of(held: &Held, chat: u32) -> Option<String> {
    held.chats().chat_at(chat).and_then(|at| at.id)
}

fn owes(held: &Held, task: u32) -> Option<Owed> {
    held.chats().handed_from(task).map(|from| from.report)
}

fn is_open(held: &Held, chat: u32) -> bool {
    held.chats().recorded_chat(chat).is_some()
}

fn sleeps(held: &Held, chat: u32) -> bool {
    crate::dispatched::woke_later::settled();
    held.hibernated().of(chat).is_some()
}

fn was_started(host: &Pretend, chat: u32) -> bool {
    host.asked().iter().any(|(number, _)| *number == chat)
}

/// Request 12 merged, as the merge watch's consumer tells it.
fn its_request_merges(held: &Arc<Held>, task: u32) {
    let one = crate::requestends::Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request: REQUEST,
    };
    let merged = purlis_core::requestended::How::Merged;
    OfAProject(Arc::downgrade(held)).ended(&one, "acme/app", merged);
    crate::dispatched::woke_later::settled();
}

/// No conversation of `task`'s is in `record`, so nothing could start it again.
fn without_a_conversation(record: &mut Record, task: u32) {
    for chat in &mut record.chats {
        if chat.number == Some(task) {
            chat.resume = None;
        }
    }
}

// ---- it comes back ------------------------------------------------------------------------------

#[test]
fn a_waiting_task_at_rest_comes_back_waiting_asleep_as_the_same_chat() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let was = id_of(&held, task);
    let at_quit = quits(&held);

    let (relaunched, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert_eq!(id_of(&held, task), was);
    assert_eq!(owes(&held, task), Some(Owed::Waiting { request: REQUEST }));
    assert_eq!(
        held.chats().handed_from(task).map(|from| from.chat),
        Some(steward)
    );
    assert!(record_of(&held, task).running());
    assert!(sleeps(&held, task), "nothing was asked of it");
    assert!(!was_started(&relaunched, task));
    assert_eq!(words_for(&held, steward), Vec::<String>::new());
    // The ledger knows it, so a fix it is told is owed a report.
    let now = std::time::SystemTime::now();
    assert!(held.tasks().ledger().age(task, now).is_some());
}

#[test]
fn an_awake_waiting_task_with_an_unanswered_tell_is_told_to_carry_on() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    tells(&held, &id, steward, task);
    works(&held, task);
    let at_quit = quits(&held);

    let (relaunched, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert_eq!(
        started_with(&relaunched, task).last().map(String::as_str),
        Some(CARRY_ON)
    );
    assert_eq!(owes(&held, task), Some(Owed::Waiting { request: REQUEST }));
}

#[test]
fn a_waiting_task_that_reported_its_fix_comes_back_asleep_and_is_not_told_to_carry_on() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    tells(&held, &id, steward, task);
    works(&held, task);
    let _ = purlis_core::dispatchtalk::take(held.root(), task);
    crate::dispatches::reported_while_waiting(&held, task, Said::Done, "Fixed.", None);
    the_board_hears(&held, task, Event::Stop);
    let at_quit = quits(&held);

    let (relaunched, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert!(sleeps(&held, task));
    assert!(!was_started(&relaunched, task));
}

// ---- it could not be brought back ---------------------------------------------------------------

#[test]
fn a_waiting_task_whose_start_a_launch_refuses_waits_asleep_and_its_asker_is_told_once() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    tells(&held, &id, steward, task);
    works(&held, task);
    let at_quit = quits(&held);
    let relaunched = Pretend::default();
    // The steward's program ran on, so only the task needs a start.
    relaunched.leaves_running(steward, None);
    relaunched.refuses(Some("its folder moved"));
    let next = planes_on(&relaunched);

    let (again, held, _opened) = reopens(
        &plane,
        (host, planes, held),
        &next,
        Ok(at_quit),
        Choice::ReopenAll,
    );

    assert!(held.chats().would_not_start().is_empty());
    assert!(sleeps(&held, task));
    assert!(record_of(&held, task).running(), "a refusal is not an end");
    let told = told_once(&held, steward);
    assert!(
        told.contains("stopped while waiting on request 12"),
        "{told}"
    );
    assert!(told.contains("dispatch_tell"), "{told}");
    // And the way out it names works.
    relaunched.refuses(None);
    tells(&held, &again, steward, task);
    assert!(held.hibernated().woken_as(task).is_some());
}

#[test]
fn a_waiting_task_not_put_back_ends_with_its_report_and_its_asker_is_told_once() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let record = record_of(&held, task).id;
    let mut at_quit = quits(&held);
    without_a_conversation(&mut at_quit, task);

    let (relaunched, planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert!(!is_open(&held, task));
    let ended = dispatchrecord::read(held.root(), &record).expect("its record");
    assert!(!ended.running());
    assert_eq!(ended.report.expect("its last report").text, "Built.");
    assert!(ended.undelivered.is_none(), "it had reported");
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new(), "no failure");
    let told = told_once(&held, steward);
    assert!(told.contains("request 12"), "{told}");
    assert!(told.contains("`check prod`"), "{told}");

    // Once: a second relaunch says it no second time.
    let at_quit = quits(&held);
    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (relaunched, planes, held), &at_quit);
    assert_eq!(told_once(&held, steward), told, "the same word, unread");
}

// ---- what ended first, in every order with the restart ------------------------------------------

#[test]
fn a_word_of_a_merge_its_asker_had_not_read_is_told_once_after_the_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    its_request_merges(&held, task);
    let told = told_once(&held, steward);
    assert!(told.contains("merged"), "precondition: {told}");
    let at_quit = quits(&held);

    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert!(!is_open(&held, task));
    assert_eq!(told_once(&held, steward), told);
}

#[test]
fn a_word_its_asker_has_read_is_not_told_again_after_the_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    its_request_merges(&held, task);
    let said = held.tasks().ledger().talk.from_person(steward);
    let numbers: Vec<u32> = said.iter().map(|one| one.number()).collect();
    assert_eq!(numbers.len(), 1, "precondition");
    held.tasks().ledger().handed_from_person(steward, &numbers);
    let at_quit = quits(&held);

    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert_eq!(words_for(&held, steward), Vec::<String>::new());
}

#[test]
fn a_waiting_task_the_person_closed_is_told_of_once_after_the_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    held.close_chat_by_the_person(task).expect("it closes");
    let told = told_once(&held, steward);
    let at_quit = quits(&held);

    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert_eq!(told_once(&held, steward), told);
}

/// The app went between the end of the task's record and the end of its wait.
#[test]
fn a_waiting_task_whose_record_ended_as_purlis_went_is_not_put_back_and_is_told_of_once() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let record = record_of(&held, task).id;
    let now = jiff::Timestamp::now();
    dispatchrecord::wait_over(held.root(), &record, "It merged.", None, now).expect("it ends");
    let at_quit = quits(&held);
    assert_eq!(
        owes(&held, task),
        Some(Owed::Waiting { request: REQUEST }),
        "precondition"
    );

    let (relaunched, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert!(!is_open(&held, task));
    assert!(!was_started(&relaunched, task));
    let told = told_once(&held, steward);
    assert!(told.contains("request 12"), "{told}");
    assert!(!told.contains("as purlis restarted"), "before it: {told}");
}

// ---- a deliberate end, and then the restart -----------------------------------------------------

/// What chat `chat` is told of purlis's own once the app has been restarted.
fn told_after_a_restart(
    plane: &Plane,
    quit: (Pretend, Planes, Arc<Held>),
    chat: u32,
) -> Vec<String> {
    crate::dispatched::woke_later::settled();
    let at_quit = quits(&quit.2);
    let (_host, _planes, _again, held, _opened) = launches_again(plane, quit, &at_quit);
    words_for(&held, chat)
}

#[test]
fn a_waiting_task_its_asker_closed_is_said_in_that_answer_and_not_again_after_a_restart() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    let said = asks(&held, &id, steward, What::Close { of: task });
    assert!(format!("{said:?}").contains("equest 12"), "{said:?}");
    assert!(!is_open(&held, task), "precondition: it is closed");

    let told = told_after_a_restart(&plane, (host, planes, held), steward);
    assert_eq!(told, Vec::<String>::new());
}

#[test]
fn a_cancelled_waiting_task_is_not_said_to_have_ended_after_a_restart() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    assert!(held.hibernate_chat(task).is_ok(), "precondition: it sleeps");
    let record = record_of(&held, task).id;
    let said = asks(&held, &id, steward, What::Cancel { of: task });
    assert!(matches!(said, Answer::Task(_)), "{said:?}");
    crate::dispatched::woke_later::settled();
    let ended = dispatchrecord::read(held.root(), &record).expect("its record");
    assert!(!ended.running(), "precondition: its wait ended");

    let told = told_after_a_restart(&plane, (host, planes, held), steward);
    assert_eq!(told, Vec::<String>::new(), "its cancel's answer said it");
}

#[test]
fn a_waiting_task_the_person_stopped_waits_on_and_its_asker_is_told_once_across_a_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    crate::stopping::press_in_a_test(&held, task, false).expect("stopped");
    assert!(sleeps(&held, task), "precondition: it waits on");
    let told = told_once(&held, steward);
    assert!(told.contains("dispatch_tell"), "precondition: {told}");
    let at_quit = quits(&held);

    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    assert_eq!(owes(&held, task), Some(Owed::Waiting { request: REQUEST }));
    assert_eq!(told_once(&held, steward), told);
}

#[test]
fn a_waiting_task_its_stop_closed_is_told_of_once_across_a_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    host.hibernates_not(task, Some("the host said no"));
    crate::stopping::press_in_a_test(&held, task, false).expect("stopped");
    let told = told_once(&held, steward);
    assert!(!is_open(&held, task), "precondition: it is closed");
    assert!(told.contains("the person closed"), "precondition: {told}");

    let after = told_after_a_restart(&plane, (host, planes, held), steward);
    assert_eq!(after, [told]);
}

#[test]
fn a_waiting_task_stopped_with_its_asker_is_told_of_once_to_the_chat_above_across_a_restart() {
    let (plane, host, planes, id, held, steward, asker) = a_steward_and_a_working_task();
    let task = a_task_of(&held, &id, asker, "check staging");
    works(&held, task);
    the_board_hears(&held, task, Event::Stop);
    held.chats().owes(task, Owed::Waiting { request: REQUEST });
    crate::dispatches::reported_while_waiting(&held, task, Said::Done, "Built.", None);

    let way = crate::stopping::Way::Now;
    crate::stopping::end_task_in_a_test(&held, asker, way, true).expect("stopped");
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, asker) && !is_open(&held, task), "both");

    let after = told_after_a_restart(&plane, (host, planes, held), steward);
    let [told] = after.as_slice() else {
        panic!("told once: {after:?}");
    };
    assert!(told.contains("the person closed `check staging`"), "{told}");
    assert!(told.contains("only the person can merge it"), "{told}");
}

#[test]
fn a_waiting_task_stopped_at_a_limit_is_told_of_once_across_a_restart() {
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    host.hibernates_not(task, Some("the host said no"));
    let reached = purlis_core::dispatchlimits::Reached::Time {
        limit: 30,
        worked: 30,
    };
    assert_eq!(crate::stopping::stop_at_a_limit(&held, task, reached), 1);
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task), "precondition: it is closed");

    let after = told_after_a_restart(&plane, (host, planes, held), steward);
    let [told] = after.as_slice() else {
        panic!("told once: {after:?}");
    };
    assert!(told.contains("at its time limit"), "{told}");
    assert!(told.contains("equest 12"), "{told}");
}

// ---- a tell queued for room ---------------------------------------------------------------------

#[test]
fn a_tell_queued_for_room_goes_out_after_a_restart_and_its_sender_is_told() {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_waiting_task();
    let other = a_task_of(&held, &id, steward, "check staging");
    works(&held, other);
    assert!(held.hibernate_chat(task).is_ok(), "precondition: it sleeps");
    let manifest = held.root().join(purlis_core::plane::MANIFEST);
    let before = std::fs::read_to_string(&manifest).unwrap_or_default();
    let limited = format!("{before}\n[dispatch]\nrunning-per-chat = 1\n");
    std::fs::write(&manifest, limited).expect("the limit");
    tells(&held, &id, steward, task);
    assert_eq!(messages_for(held.root(), task).len(), 1, "precondition");
    assert!(sleeps(&held, task), "precondition: no room to wake it");
    let at_quit = quits(&held);
    std::fs::write(&manifest, before).expect("the limit goes");

    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);
    crate::dispatched::woke_later::settled();

    assert!(held.hibernated().woken_as(task).is_some(), "it was woken");
    let told = told_once(&held, steward);
    assert!(told.contains("has gone out"), "{told}");
}

// ---- a request that ended while purlis was off --------------------------------------------------

/// Task `task`'s dispatch was cut a branch of `app`, as its record says.
fn on_a_branch_of_app(held: &Held, task: u32) {
    let record = record_of(held, task);
    let file = dispatchrecord::dir(held.root()).join(format!("{}.json", record.id));
    let text = std::fs::read_to_string(&file).expect("its record");
    let mut stored: serde_json::Value = serde_json::from_str(&text).expect("json");
    stored["place"]["workspace"] = "alpha".into();
    stored["place"]["worktree"] =
        serde_json::json!({"repo": "app", "piece": "work-12", "branch": "task/work-12"});
    std::fs::write(&file, stored.to_string()).expect("written");
}

#[test]
fn a_request_closed_while_purlis_was_off_ends_its_task_though_no_list_names_it() {
    use purlis_core::forge::{Account, Kind, poll::WatchKey};
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let at_quit = quits(&held);
    let (_host, _planes, _again, held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);
    on_a_branch_of_app(&held, task);
    let project: Arc<dyn crate::requestends::Waiting> = Arc::new(OfAProject(Arc::downgrade(&held)));
    let waiting = || -> Vec<_> {
        let all = project.waiting().into_iter();
        all.map(|one| (Arc::clone(&project), one)).collect()
    };
    assert_eq!(waiting().len(), 1, "precondition: it waits");
    let key = WatchKey {
        account: Account {
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
        },
        path: "acme/app".into(),
    };
    let asked = std::sync::Mutex::new(Vec::new());

    // The list's page has moved past it.
    let empty = Polled::Changed(Vec::new());
    let answers = |reader: &Reader, stands: Stands| {
        reader.heard(&key, &empty, waiting(), &|number| {
            asked.lock().expect("asked").push(number);
            Ok(stands.clone())
        });
        std::mem::take(&mut *asked.lock().expect("asked"))
    };
    // Still open: read once for the launch, and not at each read of its repo.
    let reader = Reader::default();
    assert_eq!(answers(&reader, Stands::Open), [REQUEST], "read once");
    let again = answers(&reader, Stands::Open);
    assert_eq!(again, Vec::<u64>::new(), "no second read");
    // Closed, as the next launch's reader asks.
    assert_eq!(answers(&Reader::default(), Stands::Closed), [REQUEST]);

    let told = told_once(&held, steward);
    assert!(told.contains("closed without merging"), "{told}");
    assert_ne!(owes(&held, task), Some(Owed::Waiting { request: REQUEST }));
}

// ---- the asking chat, resumed -------------------------------------------------------------------

#[test]
fn a_chat_resumed_from_an_asking_chat_is_told_the_requests_its_tasks_left_open() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let path = writes_its_record(&held, steward);
    closes(&held, steward).expect("closed");
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task), "precondition: no chat is above it");

    let resumed = resumes_the_steward(&held, &path).expect("it resumes");

    let told = told_once(&held, resumed);
    assert!(told.contains("equest 12"), "{told}");
    assert!(told.contains("Review tab"), "{told}");
}

#[test]
fn a_chat_resumed_from_an_asking_chat_is_told_nothing_of_a_request_that_ended() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    let path = writes_its_record(&held, steward);
    its_request_merges(&held, task);
    closes(&held, steward).expect("closed");

    let resumed = resumes_the_steward(&held, &path).expect("it resumes");

    assert_eq!(words_for(&held, resumed), Vec::<String>::new());
}

#[test]
fn a_steward_brought_back_is_told_which_request_its_task_waits_on_and_who_merges_it() {
    let (plane, host, planes, _id, held, steward, _task) = a_steward_and_a_waiting_task();
    works(&held, steward);
    let at_quit = quits(&held);

    let (relaunched, _planes, _again, _held, _opened) =
        launches_again(&plane, (host, planes, held), &at_quit);

    let line = started_with(&relaunched, steward).pop().expect("its line");
    assert!(line.contains("request 12"), "{line}");
    assert!(line.contains("Review tab"), "{line}");
}

// ---- a hibernated steward -----------------------------------------------------------------------

#[test]
fn a_hibernated_steward_keeps_its_waiting_task_and_reads_of_the_merge_once_it_wakes() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_waiting_task();
    assert!(held.hibernate_chat(task).is_ok(), "precondition: it sleeps");
    rests(&held, steward);
    assert!(held.hibernate_chat(steward).is_ok(), "precondition");

    crate::waitends::put_back_settled(&held, true);
    assert!(sleeps(&held, task), "a sleeping chat is still there for it");
    its_request_merges(&held, task);

    assert!(sleeps(&held, steward), "it is not woken for it");
    let told = told_once(&held, steward);
    assert!(told.contains("merged"), "{told}");
}
