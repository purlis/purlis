// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::reopen::{Choice, HandedFrom, Mode, Owed, Record};
use crate::state::run::RunState;

const GB: u64 = 1_000_000_000;

fn room(free: u64, size: u64) -> Room {
    Room {
        device: 1,
        free,
        size,
    }
}

#[test]
fn a_later_task_has_never_waited_since_an_earlier_moment() {
    // Two projects' queues on one disk are ordered by it: out of order, each could wait for the
    // other for good.
    let at = |second| Timestamp::from_second(second).expect("a moment");
    let mut queue = Queue::default();
    for (number, since) in [(7, 30), (8, 10), (9, 40)] {
        queue.join(Waiting {
            since: at(since),
            ..waiting(number)
        });
    }

    let since: Vec<Timestamp> = queue.tasks().map(|task| task.since).collect();

    assert_eq!(since, [at(30), at(30), at(40)]);
}

#[test]
fn a_chat_s_grant_ends_with_the_app_unless_the_person_took_it_back() {
    let by_its_chat = |number| Waiting {
        let_by: LetBy::Chat,
        ..waiting(number)
    };
    let mut queue = Queue::default();
    queue.join(by_its_chat(7));
    queue.join(by_its_chat(8));
    queue.chat_grant_taken_back(8);

    let mut launched = Queue::default();
    launched.put_back(queue.kept().cloned().collect());

    let let_by: Vec<LetBy> = launched.tasks().map(|task| task.let_by).collect();
    assert_eq!(let_by, [LetBy::Once, LetBy::Standing]);
}

/// A task as a dispatch leaves it waiting, under `number`.
pub(crate) fn waiting(number: u32) -> Waiting {
    Waiting {
        chat: Chat {
            name: number.to_string(),
            number: Some(number),
            label: Some(format!("task {number}")),
            profile: Some("claude".to_owned()),
            persona: Some("steward".to_owned()),
            from: Some(HandedFrom {
                chat: 3,
                name: "steward 3".to_owned(),
                id: None,
                workspace: crate::active::Place::Workspace("alpha".to_owned()),
                report: Owed::Due,
                mode: Mode::Task,
                depth: 1,
                root: None,
                above: None,
                by_person: false,
                long: false,
                policy: None,
            }),
            ..Default::default()
        },
        id: "01K6E8ZK6V4Q9T0N3M2B1C5D7E".to_owned(),
        brief: "# Check the queue".to_owned(),
        message: "[a stamp]\n\n# Check the queue".to_owned(),
        repo: Repo {
            workspace: "alpha".to_owned(),
            repo: "svc".to_owned(),
            piece: Some("fix".to_owned()),
            from_default: true,
            on: None,
            branch: None,
        },
        start: Some("0123456789abcdef0123456789abcdef".to_owned()),
        passed: None,
        asking_as: Some("steward".to_owned()),
        let_by: LetBy::Standing,
        pool: None,
        since: Timestamp::UNIX_EPOCH,
    }
}

#[test]
fn a_task_waits_below_the_floor_of_its_own_disk_and_behind_a_task_that_waits() {
    let limits = Limits::default();
    // 1 TB: 15 GB. 20 GB: 2 GB.
    for (free, size, waits) in [
        (15 * GB - 1, 1_000 * GB, true),
        (15 * GB, 1_000 * GB, false),
        (2 * GB - 1, 20 * GB, true),
        (2 * GB, 20 * GB, false),
    ] {
        assert_eq!(
            holds(Some(room(free, size)), false, &limits),
            waits,
            "{free} free of {size}"
        );
    }
    assert!(
        holds(Some(room(17 * GB, 1_000 * GB)), true, &limits),
        "it joins the tail"
    );
}

#[test]
fn free_space_that_cannot_be_read_holds_no_task_but_behind_one_that_waits() {
    let limits = Limits::default();
    assert!(!holds(None, false, &limits));
    assert!(
        holds(None, true, &limits),
        "a later task passes no earlier one, whatever the free space"
    );
    // A pseudo-filesystem's size of 0 is no figure.
    assert!(!holds(Some(room(0, 0)), false, &limits));
    assert!(!resumes(room(0, 0), &limits));
}

#[test]
fn a_task_resumes_a_step_past_the_floor_of_its_own_disk() {
    let limits = Limits::default();
    for (free, size, does) in [
        (20 * GB - 1, 1_000 * GB, false),
        (20 * GB, 1_000 * GB, true),
        (3 * GB - 1, 20 * GB, false),
        (3 * GB, 20 * GB, true),
    ] {
        assert_eq!(resumes(room(free, size), &limits), does, "{free} of {size}");
    }
}

#[test]
fn the_wait_sentence_names_the_chats_list_until_the_view_is_mounted() {
    let limits = Limits::default();
    let on_1_tb = Some(room(12 * GB, 1_000 * GB));
    {
        let _view = crate::sweep::view_mounted_for_a_test(false);
        assert_eq!(
            needs_said(on_1_tb, &limits),
            "needs 20 GB free; 12 GB now. The person can start it from the Chats list."
        );
        assert_eq!(
            needs_said(None, &limits),
            "its disk could not be read. The person can start it from the Chats list."
        );
        // A 20 GB disk's own numbers, and free space never rounded up to what is needed.
        assert_eq!(
            needs_said(Some(room(2_999_999_999, 20 * GB)), &limits),
            "needs 3.0 GB free; 2.9 GB now. The person can start it from the Chats list."
        );
    }
    let _view = crate::sweep::view_mounted_for_a_test(true);
    assert_eq!(
        needs_said(on_1_tb, &limits),
        "needs 20 GB free; 12 GB now. The person can start it from Repos."
    );
}

#[test]
fn the_waiting_row_says_what_is_free_and_where_it_starts() {
    let limits = Limits::default();
    assert_eq!(
        row_said(room(12 * GB, 1_000 * GB), &limits),
        "Waiting for disk · 12 GB free, starts at 20 GB."
    );
    assert_eq!(
        row_said(room(19_999_999_999, 1_000 * GB), &limits),
        "Waiting for disk · 19 GB free, starts at 20 GB."
    );
}

#[test]
fn a_waiting_task_is_taken_once_and_its_run_is_held_for_the_disk_until_then() {
    let mut queue = Queue::default();
    for number in [7, 8, 9] {
        queue.join(waiting(number));
    }
    // Said twice, it waits once.
    queue.put_back(vec![waiting(8)]);
    assert_eq!(queue.admission_waits(), 3, "one per wait");

    let run = queue.run_of(8).expect("it has a run");
    assert_eq!(run.state(), RunState::Queued);
    assert_eq!(run.holds().collect::<Vec<_>>(), [Hold::Disk]);

    assert_eq!(queue.take(8).map(|task| task.number()), Some(8));
    assert_eq!(queue.take(8), None, "whoever asks second starts nothing");
    assert_eq!(queue.take(42), None, "it never waited");
    let run = queue.run_of(8).expect("still kept");
    assert_eq!(run.state(), RunState::Starting, "admitted");
    assert_eq!(
        queue.tasks().map(Waiting::number).collect::<Vec<_>>(),
        [7, 9],
        "the others wait on, in order"
    );
}

#[test]
fn a_task_taken_is_kept_in_the_record_until_its_dispatch_has_one() {
    let mut queue = Queue::default();
    queue.join(waiting(7));
    queue.join(waiting(8));
    let kept = |queue: &Queue| queue.kept().map(Waiting::number).collect::<Vec<_>>();

    queue.take(7).expect("it waits");
    assert_eq!(
        kept(&queue),
        [7, 8],
        "an app that ends now does not lose it"
    );
    assert_eq!(
        queue.cancel(7),
        None,
        "it is starting, so no cancel drops it"
    );

    // Its start could not begin: it waits again, first as it was.
    queue.untake(7);
    assert_eq!(
        queue.tasks().map(Waiting::number).collect::<Vec<_>>(),
        [7, 8]
    );
    let run = queue.run_of(7).expect("it waits");
    assert_eq!(run.holds().collect::<Vec<_>>(), [Hold::Disk]);

    assert!(
        !queue.recorded(7),
        "one that waits has no record to pass to"
    );
    queue.take(7).expect("it waits");
    assert!(queue.recorded(7));
    assert_eq!(kept(&queue), [8]);
}

#[test]
fn a_waiting_task_round_trips_through_the_record_without_what_a_launch_may_not_pass_on() {
    let dir = tempfile::tempdir().unwrap();
    let task = Waiting {
        passed: Some(3),
        ..waiting(7)
    };
    let record = Record {
        waiting_for_disk: vec![task],
        ..Default::default()
    };
    crate::reopen::write(dir.path(), &record).unwrap();

    let back = crate::reopen::read_or_refusal(dir.path()).unwrap();
    // Its start without the sandbox is not written: a task that waited across a launch is
    // sandboxed.
    assert_eq!(back.waiting_for_disk, [waiting(7)]);
    assert_eq!(back.dealt, 7, "its number is not dealt again");
    assert!(back.holds_anything(), "a launch asks before it starts one");
    let fresh = back.chosen(Choice::StartFresh);
    assert!(fresh.waiting_for_disk.is_empty());
    assert_eq!(fresh.dealt, 7);
}

#[test]
fn a_waiting_task_s_brief_is_written_once_and_its_message_comes_back_whole() {
    let written = to_json(&waiting(7)).to_string();
    assert_eq!(written.matches("# Check the queue").count(), 1, "{written}");
    assert_eq!(from_json(to_json(&waiting(7))), Some(waiting(7)));

    // A message that does not end with the brief is kept as it is.
    let other = Waiting {
        message: "[a stamp] and other words".to_owned(),
        ..waiting(8)
    };
    assert_eq!(from_json(to_json(&other)), Some(other));
}

#[test]
fn a_queue_filled_to_its_bound_reads_back_whole_with_every_open_chat() {
    let chats: Vec<Chat> = (1_000..1_200)
        .map(|number| Chat {
            number: Some(number),
            ..waiting(number).chat
        })
        .collect();
    let stamp = "[a stamp]\n\n";
    let most = crate::handoff::FIRST_MESSAGE_MAX_BYTES - stamp.len();
    // As long as a brief may be: plain, and of what JSON writes longest.
    for (letter, at_least) in [("b", 30), ("\u{1}", 6)] {
        let long = |number| {
            let brief = letter.repeat(most);
            Waiting {
                message: format!("{stamp}{brief}"),
                brief,
                ..waiting(number)
            }
        };
        let mut queue = Queue::default();
        let full = (7..900)
            .find(|number| {
                let room = queue.has_room_for(&long(*number));
                if room {
                    queue.join(long(*number));
                }
                !room
            })
            .expect("it fills");
        assert!(full - 7 >= at_least, "{} tasks filled it", full - 7);

        let dir = tempfile::tempdir().unwrap();
        let record = Record {
            chats: chats.clone(),
            waiting_for_disk: queue.kept().cloned().collect(),
            ..Default::default()
        };
        crate::reopen::write(dir.path(), &record).unwrap();

        let back = crate::reopen::read_or_refusal(dir.path()).expect("not refused as too large");
        assert_eq!(back.waiting_for_disk, record.waiting_for_disk);
        assert_eq!(
            back.chats
                .iter()
                .map(|chat| chat.number)
                .collect::<Vec<_>>(),
            chats.iter().map(|chat| chat.number).collect::<Vec<_>>()
        );

        // One out makes room for one.
        queue.cancel(7).expect("it waits");
        assert!(queue.has_room_for(&long(full)));
    }
}

#[test]
fn a_task_a_pool_s_chat_asked_for_is_the_person_s_to_start_after_a_launch() {
    let on_a_pool = |number| Waiting {
        pool: Some("builds".to_owned()),
        ..waiting(number)
    };
    let by_themselves =
        |queue: &Queue| -> Vec<u32> { queue.start_by_themselves().map(Waiting::number).collect() };
    let mut queue = Queue::default();
    queue.join(on_a_pool(7));
    assert_eq!(
        by_themselves(&queue),
        [7],
        "the person let it through, in this launch"
    );

    let mut again = Queue::default();
    again.put_back(vec![on_a_pool(7), waiting(8)]);
    assert_eq!(by_themselves(&again), [8]);
    assert_eq!(
        again.tasks().map(Waiting::number).collect::<Vec<_>>(),
        [7, 8],
        "it waits on, and is listed"
    );
    assert!(again.take(7).is_some(), "the person starts it");
    let _view = crate::sweep::view_mounted_for_a_test(false);
    assert_eq!(
        person_starts_it_said("builds"),
        "the chat that asked for it ran on pool builds's runner, so since the app was started \
         again only the person starts it, from the Chats list."
    );
}

#[test]
fn a_copy_of_a_project_whose_one_open_thing_is_a_waiting_task_starts_none_of_it() {
    use crate::reopen::{Arrival, CloneSeat, arrive};
    let original = tempfile::tempdir().unwrap();
    let copy = tempfile::tempdir().unwrap();
    let seat = |at: &std::path::Path| CloneSeat::of(at, Some("this-device".to_owned()));
    let record = Record {
        waiting_for_disk: vec![waiting(7)],
        clone_seat: Some(seat(original.path())),
        ..Default::default()
    };
    crate::reopen::write(original.path(), &record).unwrap();
    let here = seat(copy.path());

    let (arrival, arrived) = arrive(record.clone(), &here, Vec::new);
    assert_eq!(arrival, Arrival::Copied);
    assert!(
        arrived.waiting_for_disk.is_empty(),
        "the original starts it"
    );

    // Moved, it is the same project, and keeps it.
    drop(original);
    let (arrival, arrived) = arrive(record, &here, Vec::new);
    assert_eq!(arrival, Arrival::Moved);
    assert_eq!(arrived.waiting_for_disk, [waiting(7)]);
}

#[test]
fn a_record_no_task_waits_in_does_not_name_the_list() {
    let dir = tempfile::tempdir().unwrap();
    crate::reopen::write(dir.path(), &Record::default()).unwrap();
    let text = std::fs::read_to_string(crate::reopen::path(dir.path())).unwrap();
    assert!(!text.contains("waiting_for_disk"), "{text}");
}

#[test]
fn an_entry_purlis_would_not_have_written_is_dropped() {
    let with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut value = to_json(&waiting(7));
        change(&mut value);
        from_json(value)
    };
    assert_eq!(with(&|_| {}), Some(waiting(7)), "the control");
    type Change = dyn Fn(&mut serde_json::Value);
    let bad: [(&str, &Change); 7] = [
        ("a workspace that climbs", &|v| {
            v["repo"]["workspace"] = "../out".into();
        }),
        ("a repo that climbs", &|v| {
            v["repo"]["repo"] = "../out".into()
        }),
        ("a branch read as a flag", &|v| {
            v["repo"]["on"] = "-f".into()
        }),
        ("a base read as a flag", &|v| {
            v["repo"]["branch"] = "-f".into();
        }),
        ("an id that is no ULID", &|v| v["id"] = "x".into()),
        ("a message read as a flag", &|v| {
            v["message"] = "-p hi".into()
        }),
        ("no chat asked for it", &|v| {
            v["chat"].as_object_mut().unwrap().remove("from");
        }),
    ];
    for (why, change) in bad {
        assert_eq!(with(change), None, "{why}");
    }
}

#[test]
fn a_waiting_task_s_disk_is_read_at_the_nearest_folder_that_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let task = waiting(7);
    assert_eq!(task.reads_at(&root).as_deref(), Some(root.as_path()));
    let folder = crate::worktree::path_for(&root, "alpha", "svc", "x").unwrap();
    let above = folder.parent().unwrap();
    std::fs::create_dir_all(above).unwrap();
    assert_eq!(task.reads_at(&root).as_deref(), Some(above));
}
