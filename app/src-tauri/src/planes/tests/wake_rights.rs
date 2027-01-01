// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who may wake a task waiting on its request, and the task limits it is woken under**
//! (#10646): a tell is taken from the chat that asked or an open chat above it, and from nobody
//! else. A woken task counts against the limits until it sleeps again. A tell past one is
//! queued, its sender is told, and it goes out by itself, in order, once there is room.

use super::*;

use purlis_core::dispatched::{Answered, What};
use purlis_core::dispatchrecord::{self, Asker, Mode, Opening, Place, Worker, waiting_fixture};
use purlis_core::dispatchtalk::Delivered;
use purlis_core::hookwire::Answer;

/// A chat at rest that nobody dispatched.
pub(super) fn a_chat(held: &Held, dir: &Path) -> u32 {
    a_chat_heard_at_rest(held, dir, purlis_core::ownwork::Said::default(), false)
}

/// The record of `worker`'s dispatch by `asker`, in one workspace and as one persona, changed by
/// `change` first.
pub(super) fn dispatched_by(
    held: &Held,
    asker: u32,
    worker: u32,
    change: impl FnOnce(&mut Opening),
) {
    let chat = |session| {
        let mut chat = crate::dispatches::chat_ref(held, session).expect("its chat");
        chat.persona = Some("builder".to_owned());
        chat
    };
    let mut opening = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: chat(asker),
            workspace: Some("alpha".to_owned()),
            ..Asker::default()
        },
        persona: Some("builder".to_owned()),
        worker: Worker {
            chat: chat(worker),
            ..Worker::default()
        },
        task: Some("build the form".to_owned()),
        place: Place {
            workspace: Some("alpha".to_owned()),
            ..Place::default()
        },
        brief: "Build the form.".to_owned(),
        report_owed: true,
    };
    change(&mut opening);
    dispatchrecord::open(held.root(), opening, jiff::Timestamp::now())
        .expect("its record is written");
}

/// A task of `asker`'s waiting on its request, asleep, with its dispatch record.
fn a_sleeping_task(host: &Pretend, held: &Held, dir: &Path, asker: u32) -> u32 {
    let task = a_task_heard_at_rest(held, dir, asker, waiting_fixture::WAITING);
    dispatched_by(held, asker, task, |_| {});
    held.tasks()
        .ledger()
        .started(task, std::time::SystemTime::now());
    a_turn(held, task);
    assert!(sleeps(host, held, task), "it waits asleep");
    task
}

/// A task of `asker`'s that still owes its report, with its dispatch record.
pub(super) fn a_working_task(held: &Held, dir: &Path, asker: u32) -> u32 {
    let task = a_task_heard_at_rest(held, dir, asker, purlis_core::reopen::Owed::Due);
    dispatched_by(held, asker, task, |_| {});
    task
}

/// `sender` tells `task` of a fix: what it is answered, once every chat that wakes has.
pub(super) fn tells(held: &Held, sender: u32, task: u32) -> Answer {
    let said = asks_after(
        held,
        sender,
        What::Tell {
            to: task,
            text: "The build is red.".to_owned(),
        },
    );
    crate::dispatched::woke_later::settled();
    said
}

/// Whether `said` is that the tell was sent.
pub(super) fn was_sent(said: &Answer) -> bool {
    matches!(said, Answer::Task(answered) if matches!(**answered, Answered::Sent { .. }))
}

/// Why the tell `said` answers was queued at a limit.
fn queued_at(said: &Answer) -> String {
    match said {
        Answer::Task(answered) => match &**answered {
            Answered::WaitsForRoom { why, .. } => why.clone(),
            other => panic!("not queued at a limit: {other:?}"),
        },
        other => panic!("not queued at a limit: {other:?}"),
    }
}

/// The run `task` woke as, once its harness has been heard from.
fn woken(held: &Held, task: u32) -> u32 {
    let woken = held.hibernated().woken_as(task).expect("it is awake");
    heard_from_the_woken_run(held, woken);
    woken
}

/// Woken `task` works its fix and is at rest: its first turn ends with no report, so it is asked
/// for one, and purlis makes one at the end of the next.
fn its_fix_is_done(held: &Held, task: u32) {
    a_turn(held, task);
    a_turn(held, task);
}

/// The project's `[dispatch]` table is `table`.
fn limited(held: &Held, table: &str) {
    std::fs::write(
        held.root().join(purlis_core::plane::MANIFEST),
        format!("[dispatch]\n{table}\n"),
    )
    .expect("its charter.toml");
}

/// What became of the follow-ups `sender` sent, oldest first, as its list says it.
fn became(held: &Held, sender: u32) -> Vec<Delivered> {
    let said = asks_after(held, sender, What::List);
    crate::dispatched::woke_later::settled();
    let Answer::Task(answered) = said else {
        panic!("a list, not {said:?}");
    };
    let Answered::Listed { messages, .. } = *answered else {
        panic!("a list, not {answered:?}");
    };
    messages
        .into_iter()
        .flat_map(|message| message.to)
        .map(|to| to.state)
        .collect()
}

/// purlis's own words waiting for chat `chat`'s next turn.
pub(super) fn words_for(held: &Held, chat: u32) -> Vec<String> {
    held.tasks()
        .ledger()
        .talk
        .from_person(chat)
        .iter()
        .map(purlis_core::dispatchtalk::person_said)
        .collect()
}

#[test]
fn a_waiting_task_is_woken_by_the_chat_that_asked_and_by_one_two_steps_above_it() {
    for steps in [1, 2] {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, logs, held) = hibernating_on(&host, dir.path());
        let top = a_chat(&held, dir.path());
        let asker = a_working_task(&held, dir.path(), top);
        let task = a_sleeping_task(&host, &held, dir.path(), asker);

        let said = tells(&held, if steps == 1 { asker } else { top }, task);

        assert!(was_sent(&said), "{steps} steps up: {said:?}");
        let woken = held.hibernated().woken_as(task).expect("it is awake");
        assert_eq!(wake_runs(&logs), 1);
        // Its dispatch record says who sent it, where that is not the chat that asked.
        let me = crate::dispatches::chat_ref(&held, woken).expect("its chat");
        let record = dispatchrecord::latest_for(held.root(), &me).expect("its record");
        let text = &record.talk.last().expect("what it was told").text;
        assert_eq!(text.contains("a chat above"), steps == 2, "{text}");
        assert!(text.contains("The build is red."), "{text}");
    }
}

#[test]
fn a_sibling_an_unrelated_chat_and_the_root_alone_wake_no_waiting_task() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, logs, held) = hibernating_on(&host, dir.path());
    let root = a_chat(&held, dir.path());
    // The chat the person started asked for this one as another persona: the root of the
    // lineage, and not above the task.
    let asker = a_task_heard_at_rest(&held, dir.path(), root, purlis_core::reopen::Owed::Due);
    dispatched_by(&held, root, asker, |opening| {
        opening.asker.chat.persona = Some("steward".to_owned());
    });
    let sibling = a_working_task(&held, dir.path(), asker);
    let unrelated = a_chat(&held, dir.path());
    let task = a_sleeping_task(&host, &held, dir.path(), asker);

    for other in [sibling, unrelated, root] {
        let said = tells(&held, other, task);
        assert_eq!(
            said,
            Answer::No {
                why: purlis_core::dispatched::not_yours(task)
            }
        );
    }
    assert!(sleeps(&host, &held, task));
    assert_eq!(wake_runs(&logs), 0);
    assert!(purlis_core::dispatchtalk::waiting(held.root(), task).is_empty());
}

#[test]
fn a_chat_above_tells_only_a_task_that_waits_on_its_request() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_working_task(&held, dir.path(), asker);

    let said = tells(&held, top, task);

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
}

#[test]
fn a_tell_from_a_chat_above_reads_no_more_records_in_a_large_store_8558() {
    const SEEDED: usize = 300;
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_sleeping_task(&host, &held, dir.path(), asker);
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    let model = dispatchrecord::latest_for(held.root(), &me).expect("its record");
    for _ in 0..SEEDED {
        let mut other = model.clone();
        other.id = dispatchrecord::mint();
        other.worker.chat.id = Some(dispatchrecord::mint());
        other.asker.chat.id = Some(dispatchrecord::mint());
        other.ended = Some("2026-10-07T12:04:30+00:00".to_owned());
        std::fs::write(
            dispatchrecord::dir(held.root()).join(format!("{}.json", other.id)),
            serde_json::to_string_pretty(&other).expect("it serializes"),
        )
        .expect("seeded");
    }
    // The store's summary of what ended is written, as the next read of it writes it.
    let _ = dispatchrecord::latest_for(held.root(), &dispatchrecord::ChatRef::default());

    let _ = dispatchrecord::reads::taken();
    let said = asks_after(
        &held,
        top,
        What::Tell {
            to: task,
            text: "The build is red.".to_owned(),
        },
    );
    let read = dispatchrecord::reads::taken();
    crate::dispatched::woke_later::settled();

    assert!(was_sent(&said), "{said:?}");
    assert!(read < SEEDED / 10, "it read {read} record files");
}

#[test]
fn a_tell_past_running_per_chat_is_queued_and_goes_out_once_a_woken_task_sleeps_again() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");

    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);
    let why = queued_at(&tells(&held, asker, second));

    assert!(why.contains("1 task running"), "{why}");
    assert!(sleeps(&host, &held, second), "it is not woken past a limit");
    assert_eq!(
        became(&held, asker),
        [Delivered::Delivered, Delivered::Queued]
    );
    assert!(words_for(&held, asker).is_empty(), "nothing went out yet");

    // Nobody tells it again: the first one's sleep is what makes room.
    its_fix_is_done(&held, first);

    assert!(sleeps(&host, &held, first));
    assert!(held.hibernated().woken_as(second).is_some());
    assert_eq!(wake_runs(&logs), 2);
    assert_eq!(
        became(&held, asker),
        [Delivered::Delivered, Delivered::Delivered]
    );
    let words = words_for(&held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("has gone out"), "{words:?}");
    let typed = typed_lines(&host, asker);
    let said = |line: &&String| line.contains("a message this chat queued");
    assert_eq!(typed.iter().filter(said).count(), 1, "{typed:?}");
}

#[test]
fn a_tell_past_live_per_lineage_is_queued_until_the_lineage_has_room() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    // The chat that asked is one, and a woken task the other.
    limited(&held, "live-per-lineage = 2");

    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);
    let why = queued_at(&tells(&held, asker, second));
    assert!(why.contains("2 running chats"), "{why}");
    assert!(sleeps(&host, &held, second));

    its_fix_is_done(&held, first);
    assert!(held.hibernated().woken_as(second).is_some());
}

#[test]
fn tells_queued_at_a_limit_go_out_in_the_order_they_were_sent() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    let third = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");
    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);

    // The one with the higher number is told first.
    queued_at(&tells(&held, asker, third));
    queued_at(&tells(&held, asker, second));
    its_fix_is_done(&held, first);

    assert!(sleeps(&host, &held, second), "it was told after");
    let third = woken(&held, third);
    its_fix_is_done(&held, third);
    assert!(held.hibernated().woken_as(second).is_some());
}

#[test]
fn a_task_the_person_resumes_takes_what_was_queued_for_it_and_the_sender_is_told() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 0");
    queued_at(&tells(&held, asker, task));

    let woken = held.wake(task, None).expect("the person's Resume");
    crate::dispatched::woke_later::settled();

    assert_eq!(
        purlis_core::dispatchtalk::waiting(held.root(), woken).len(),
        1,
        "it waits for its next turn"
    );
    assert_eq!(became(&held, asker), [Delivered::Delivered]);
    assert_eq!(words_for(&held, asker).len(), 1);
}

#[test]
fn a_queued_tell_whose_task_closes_is_said_to_be_undeliverable() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 0");
    queued_at(&tells(&held, asker, task));

    held.close_chat(task).expect("it closes");
    crate::dispatched::woke_later::settled();

    let became = became(&held, asker);
    assert!(
        matches!(became.as_slice(), [Delivered::Undeliverable { .. }]),
        "{became:?}"
    );
}

#[test]
fn a_queued_tell_whose_wake_is_refused_once_there_is_room_says_why_to_its_sender() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");
    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);
    queued_at(&tells(&held, asker, second));

    host.refuses(Some("the kill switch is thrown"));
    its_fix_is_done(&held, first);

    let words = words_for(&held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("the kill switch is thrown"), "{words:?}");
    assert!(!words[0].contains("has gone out"), "{words:?}");
    // It is kept, and the next tell takes it with it.
    host.refuses(None);
    assert!(was_sent(&tells(&held, asker, second)));
    let second = held.hibernated().woken_as(second).expect("it is awake");
    assert_eq!(
        purlis_core::dispatchtalk::waiting(held.root(), second).len(),
        2
    );
}

#[test]
fn a_tell_to_every_task_wakes_as_many_as_the_limit_has_room_for_and_queues_the_rest() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");

    let said = asks_after(
        &held,
        asker,
        What::TellAll {
            text: "Merge main in.".to_owned(),
        },
    );
    crate::dispatched::woke_later::settled();

    let Answer::Task(answered) = said else {
        panic!("{said:?}");
    };
    let Answered::SentAll { to, .. } = *answered else {
        panic!("{answered:?}");
    };
    let states: Vec<Delivered> = to.into_iter().map(|to| to.state).collect();
    assert_eq!(states, [Delivered::Delivered, Delivered::Queued]);
    assert_eq!(wake_runs(&logs), 1);
    assert!(held.hibernated().woken_as(first).is_some());
    assert!(sleeps(&host, &held, second));
}

#[test]
fn a_tell_to_every_task_names_the_limit_that_queued_one_and_says_not_to_send_it_again() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    a_sleeping_task(&host, &held, dir.path(), asker);
    a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");

    let said = asks_after(
        &held,
        asker,
        What::TellAll {
            text: "Merge main in.".to_owned(),
        },
    );
    crate::dispatched::woke_later::settled();

    let Answer::Task(answered) = said else {
        panic!("{said:?}");
    };
    let Answered::SentAll { to, .. } = *answered else {
        panic!("{answered:?}");
    };
    assert_eq!(to[0].say(), "delivered");
    let queued = to[1].say();
    assert!(queued.contains("1 task running"), "{queued}");
    assert!(queued.contains("purlis sends it by itself"), "{queued}");
    assert!(queued.contains("Do not send it again"), "{queued}");
}

#[test]
fn a_tell_kept_after_a_refused_wake_is_undeliverable_once_its_task_closes() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 1");
    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);
    queued_at(&tells(&held, asker, second));
    host.refuses(Some("the kill switch is thrown"));
    its_fix_is_done(&held, first);
    assert_eq!(
        became(&held, asker),
        [Delivered::Delivered, Delivered::Queued],
        "it is kept for the next wake"
    );

    held.close_chat(second).expect("it closes");
    crate::dispatched::woke_later::settled();

    let became = became(&held, asker);
    assert!(
        matches!(
            became.as_slice(),
            [Delivered::Delivered, Delivered::Undeliverable { .. }]
        ),
        "{became:?}"
    );
}

/// A task of `asker`'s waiting on its request, at rest and awake: nothing has looked at it since.
fn an_awake_waiting_task(host: &Pretend, held: &Held, dir: &Path, asker: u32) -> u32 {
    let task = a_task_heard_at_rest(held, dir, asker, waiting_fixture::WAITING);
    dispatched_by(held, asker, task, |_| {});
    held.tasks()
        .ledger()
        .started(task, std::time::SystemTime::now());
    assert!(!sleeps(host, held, task), "it waits awake");
    task
}

#[test]
fn a_task_that_falls_asleep_before_its_tell_reaches_it_is_woken_only_where_there_is_room() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let first = a_sleeping_task(&host, &held, dir.path(), asker);
    let second = an_awake_waiting_task(&host, &held, dir.path(), asker);
    assert!(was_sent(&tells(&held, asker, first)));
    let first = woken(&held, first);
    limited(&held, "running-per-chat = 1");

    // It is awake as it is told, and asleep by the time its line would be typed: the person's
    // Stop, which no line about to be typed holds back.
    crate::dispatched::woken_after_in_a_test(&held, || {
        let said = asks_after(
            &held,
            asker,
            What::Tell {
                to: second,
                text: "The build is red.".to_owned(),
            },
        );
        assert!(was_sent(&said), "{said:?}");
        held.hibernate_chat_stopped(second).expect("it hibernates");
    });
    crate::dispatched::woke_later::settled();

    assert!(sleeps(&host, &held, second), "it is not woken past a limit");
    assert_eq!(wake_runs(&logs), 1);
    assert_eq!(
        became(&held, asker),
        [Delivered::Delivered, Delivered::Queued]
    );
    let words = words_for(&held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("is queued"), "{words:?}");
    assert!(words[0].contains("1 task running"), "{words:?}");

    its_fix_is_done(&held, first);

    assert!(held.hibernated().woken_as(second).is_some());
    assert_eq!(
        became(&held, asker),
        [Delivered::Delivered, Delivered::Delivered]
    );
    let words = words_for(&held, asker);
    assert_eq!(words.len(), 1, "the latest alone: {words:?}");
    assert!(words[0].contains("has gone out"), "{words:?}");
}

#[test]
fn a_tell_queued_as_its_task_hibernates_is_typed_at_once_where_the_hibernation_gives_way() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = an_awake_waiting_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 0");
    let before = typed_lines(&host, task).len();
    host.hibernates_not(task, Some("the host said no"));
    host.as_it_hibernates({
        let held = Arc::clone(&held);
        move || {
            queued_at(&tells(&held, asker, task));
        }
    });

    assert!(held.hibernate_chat(task).is_err(), "it gave way");
    crate::dispatched::woke_later::settled();

    let typed = typed_lines(&host, task);
    assert_eq!(typed.len(), before + 1, "{typed:?}");
    assert_eq!(became(&held, asker), [Delivered::Delivered]);
}

/// The request `task` waits on merged, as the merge watch's consumer tells it.
fn its_request_merges(held: &Arc<Held>, task: u32) {
    use crate::requestends::{OfAProject, Waiting as _, Waits};
    let one = Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request: waiting_fixture::REQUEST,
    };
    let merged = purlis_core::requestended::How::Merged;
    OfAProject(Arc::downgrade(held)).ended(&one, "acme/app", merged);
    crate::dispatched::woke_later::settled();
}

/// `sender` tells `task` of a fix on a thread of its own.
fn telling(held: &Arc<Held>, sender: u32, what: What) -> std::thread::JoinHandle<Answer> {
    let held = Arc::clone(held);
    std::thread::spawn(move || asks_after(&held, sender, what))
}

/// #11059: whether its request ended is asked, and the tell left, under the lock that end is taken
/// under, so the one is wholly before the other.
#[test]
fn no_request_ends_between_a_tells_check_of_it_and_the_tell() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_sleeping_task(&host, &held, dir.path(), asker);
    let text = "The build is red.".to_owned();
    for what in [
        What::Tell {
            to: task,
            text: text.clone(),
        },
        What::TellAll { text },
    ] {
        let gate = crate::planes::tests_pause::hold_a_tell_once_it_is_checked(held.root());
        let told = telling(&held, asker, what);
        gate.reached();
        let may_end = held.chats().try_deciding().is_some();
        gate.open();
        told.join().expect("answered");
        assert!(!may_end, "its request could end here");
    }
    crate::dispatched::woke_later::settled();
}

/// #11059: the request ends once the tell is left and before the task is woken for it.
#[test]
fn a_tell_whose_tasks_request_ends_before_it_is_let_through_is_not_said_to_be_sent() {
    for to_all in [false, true] {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, logs, held) = hibernating_on(&host, dir.path());
        let asker = a_chat(&held, dir.path());
        let task = a_sleeping_task(&host, &held, dir.path(), asker);
        let text = "The build is red.".to_owned();
        let what = if to_all {
            What::TellAll { text }
        } else {
            What::Tell { to: task, text }
        };
        let gate = crate::planes::tests_pause::hold_a_tell_before_it_is_let_through(held.root());
        let told = telling(&held, asker, what);
        gate.reached();

        its_request_merges(&held, task);
        gate.open();
        let said = told.join().expect("answered");
        crate::dispatched::woke_later::settled();

        let why = match &said {
            Answer::No { why } if !to_all => why.clone(),
            Answer::Task(answered) if to_all => match &**answered {
                Answered::SentAll { to, .. } => match &to[0].state {
                    Delivered::Undeliverable { why } => why.clone(),
                    other => panic!("undeliverable, not {other:?}"),
                },
                other => panic!("sent to all, not {other:?}"),
            },
            other => panic!("refused, not {other:?}"),
        };
        assert!(why.contains("the request it waited on"), "{why}");
        assert_eq!(wake_runs(&logs), 0, "it is not woken to end");
        let became = became(&held, asker);
        assert!(
            matches!(became.as_slice(), [Delivered::Undeliverable { .. }]),
            "{became:?}"
        );
    }
}

/// #11059: what waited for room is let go of, and looked at again it wakes nothing.
#[test]
fn a_tell_queued_at_a_limit_is_undeliverable_once_its_tasks_request_ends_and_wakes_nothing() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, logs, held) = hibernating_on(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_sleeping_task(&host, &held, dir.path(), asker);
    limited(&held, "running-per-chat = 0");
    queued_at(&tells(&held, asker, task));

    its_request_merges(&held, task);

    let undeliverable = |became: Vec<Delivered>| {
        assert!(
            matches!(became.as_slice(), [Delivered::Undeliverable { .. }]),
            "{became:?}"
        );
    };
    undeliverable(became(&held, asker));

    // There is room now, and the message is still in the project: it is found waiting again.
    limited(&held, "running-per-chat = 6");
    assert!(held.hibernated().of(task).is_some(), "not closed yet");
    crate::dispatched::room_again(&held, &[task]);
    crate::dispatched::woke_later::settled();

    assert_eq!(wake_runs(&logs), 0, "it is not woken to end");
    undeliverable(became(&held, asker));
}
