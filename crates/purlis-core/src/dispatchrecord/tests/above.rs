// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `above`: whether one chat is above another, by the dispatch records alone (#10635).

use super::*;

/// The id of the `n`th chat of a path: chat 0 asked chat 1, which asked chat 2, and so on.
pub(super) fn id(n: usize) -> String {
    format!("01K6AB0VE{n:017}")
}

/// The task chat `asker` gave chat `worker`, on a branch of its own.
fn a_task(asker: usize, worker: usize) -> Opening {
    let mut opening = a_task_as_lineage_wants_it();
    opening.asker.chat = builder(&id(asker));
    opening.worker.chat = builder(&id(worker));
    let tree = opening.place.worktree.as_mut().unwrap();
    tree.branch = Some(format!("task/work-{worker}"));
    opening
}

/// A project where each of chats 0 to `last` asked the next one.
pub(super) fn a_path(last: usize) -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = project();
    for asker in 0..last {
        open(&root, a_task(asker, asker + 1), at("2026-11-24T09:00:00Z")).unwrap();
    }
    (dir, root)
}

/// The record whose worker is chat `worker`.
fn of(records: &mut [Record], worker: usize) -> &mut Record {
    records
        .iter_mut()
        .find(|r| r.worker.chat.id == Some(id(worker)))
        .unwrap()
}

/// Whether chat `a` is above chat `b` by `records`, as far as a walk ever reaches.
fn is_above(records: &[Record], a: usize, b: usize) -> bool {
    above(records, &[], &id(a), &id(b), ABOVE_MAX_HOPS)
}

#[test]
fn a_chat_is_above_every_chat_its_tasks_lead_to_and_above_nothing_else() {
    let (_d, root) = a_path(3);
    // A second task of chat 1, beside chat 2.
    open(&root, a_task(1, 7), at("2026-11-24T09:00:00Z")).unwrap();
    let records = list(&root);
    for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3), (0, 7)] {
        assert!(is_above(&records, a, b), "{a} is above {b}");
        assert!(!is_above(&records, b, a), "{b} is not above {a}");
    }
    // Not itself, not one with the same asking chat, and not a chat no record names.
    for (a, b) in [(0, 0), (2, 2), (2, 7), (7, 2), (7, 3), (9, 2), (0, 9)] {
        assert!(!is_above(&records, a, b), "{a} is not above {b}");
    }
}

#[test]
fn whether_a_task_runs_or_has_ended_is_nothing_to_who_is_above_it() {
    let (_d, root) = a_path(2);
    for record in list(&root) {
        end_it(&root, &record);
    }
    assert!(is_above(&list(&root), 0, 2));
}

/// The walk cases of S1 (R-137): each is the path 0, 1, 2 with one thing wrong on it.
#[test]
fn a_path_with_anything_but_the_chats_own_tasks_on_it_puts_nobody_above() {
    type Change = fn(&mut Vec<Record>);
    let cases: &[(&str, Change)] = &[
        ("a loop back to the chat it began at", |records| {
            let mut back = records[0].clone();
            back.asker.chat.id = Some(id(2));
            back.worker.chat.id = Some(id(0));
            records.push(back);
        }),
        ("a loop that closes above the chat asked about", |records| {
            for (asker, worker) in [(9, 0), (1, 9)] {
                let mut more = records[0].clone();
                more.asker.chat.id = Some(id(asker));
                more.worker.chat.id = Some(id(worker));
                records.push(more);
            }
        }),
        ("a chat that asked itself", |records| {
            of(records, 1).asker.chat.id = Some(id(1));
        }),
        ("two askers of the middle chat", |records| {
            let mut other = of(records, 1).clone();
            other.asker.chat.id = Some(id(9));
            records.push(other);
        }),
        ("two askers of the last chat", |records| {
            let mut other = of(records, 2).clone();
            other.asker.chat.id = Some(id(9));
            records.push(other);
        }),
        ("a middle chat the person dispatched", |records| {
            of(records, 1).asker.by_person = true;
        }),
        ("a last chat the person dispatched", |records| {
            of(records, 2).asker.by_person = true;
        }),
        ("a handoff to the middle chat", |records| {
            of(records, 1).mode = Mode::Handoff;
        }),
        ("a handoff to the last chat", |records| {
            of(records, 2).mode = Mode::Handoff;
        }),
        ("a handoff to the middle chat beside its task", |records| {
            let mut moved = of(records, 1).clone();
            moved.mode = Mode::Handoff;
            records.push(moved);
        }),
        ("a middle chat of another persona", |records| {
            of(records, 1).persona = Some("tester".to_owned());
        }),
        ("a middle chat that changed persona since", |records| {
            let first = of(records, 1);
            first.persona = Some("tester".to_owned());
            first.asker.chat.persona = Some("tester".to_owned());
            first.worker.chat.persona = Some("tester".to_owned());
        }),
        ("a hop of no named persona", |records| {
            let first = of(records, 1);
            first.persona = None;
            first.asker.chat.persona = None;
        }),
        ("a middle chat in another workspace", |records| {
            of(records, 1).place.workspace = Some("beta".to_owned());
        }),
        ("a middle chat that changed workspace since", |records| {
            let first = of(records, 1);
            first.place.workspace = Some("beta".to_owned());
            first.asker.workspace = Some("beta".to_owned());
        }),
        ("a hop at the project's root", |records| {
            let first = of(records, 1);
            first.place.workspace = None;
            first.asker.workspace = None;
        }),
        ("no record of the middle chat", |records| {
            records.retain(|r| r.worker.chat.id != Some(id(1)));
        }),
        ("no record of the last chat", |records| {
            records.retain(|r| r.worker.chat.id != Some(id(2)));
        }),
        (
            "a middle record the app would not have written",
            |records| {
                of(records, 1).worker.chat.name = "a\u{202e}chat".to_owned();
            },
        ),
        ("a last record the app would not have written", |records| {
            of(records, 2).worker.chat.name = "a\u{202e}chat".to_owned();
        }),
        (
            "an unsound record of the middle chat beside its own",
            |records| {
                let mut unsound = of(records, 1).clone();
                unsound.worker.chat.name = "a\u{202e}chat".to_owned();
                records.push(unsound);
            },
        ),
        ("an asking chat with no id", |records| {
            of(records, 1).asker.chat.id = None;
        }),
    ];
    let (_d, root) = a_path(2);
    let whole = list(&root);
    assert!(is_above(&whole, 0, 2), "the path itself");
    super::lineage::loaded_answers(&whole, true, "the path itself");
    for (case, change) in cases {
        let mut records = whole.clone();
        change(&mut records);
        assert!(!is_above(&records, 0, 2), "{case}");
        super::lineage::loaded_answers(&records, false, case);
        // Nor does the order the records are read in decide it.
        records.reverse();
        assert!(
            !is_above(&records, 0, 2),
            "{case}, read the other way round"
        );
    }
}

/// The file of chat `worker`'s record, cut short after the text that names it.
pub(super) fn torn(root: &Path, worker: usize) {
    let mut records = list(root);
    let path = dir(root).join(format!("{}.json", of(&mut records, worker).id));
    let text = std::fs::read_to_string(&path).unwrap();
    let end = text.rfind(&id(worker)).unwrap() + id(worker).len();
    std::fs::write(&path, &text[..end]).unwrap();
}

#[test]
fn a_record_that_does_not_read_puts_nobody_above_the_chats_it_names() {
    for worker in [1, 2] {
        let (_d, root) = a_path(2);
        torn(&root, worker);
        let unread = unread(&root);
        assert_eq!(unread.len(), 1);
        assert!(!above(
            &list(&root),
            &unread,
            &id(0),
            &id(2),
            ABOVE_MAX_HOPS
        ));
    }
    // A whole path, and one more file that names a chat on it: another task of that chat may
    // stand in it, given by another chat.
    let (_d, root) = a_path(2);
    let records = list(&root);
    let naming = |text: String| {
        let unread = [("01K6T0RN000000000000000000".to_owned(), text)];
        above(&records, &unread, &id(0), &id(2), ABOVE_MAX_HOPS)
    };
    assert!(!naming(format!("{{\"worker\":{{\"id\":\"{}", id(1))));
    assert!(!naming(format!("{{\"worker\":{{\"id\":\"{}", id(2))));
}

/// #11212: a file cut short before it names the chat it was worked by may be a second record of any
/// chat on the path, whoever else it names, at one step as at more.
#[test]
fn a_record_cut_short_before_the_chat_it_was_worked_by_puts_nobody_above_anybody() {
    let (_d, root) = a_path(2);
    let mut records = list(&root);
    // Chat 0's second dispatch of the last chat, as a handoff: read whole, it rules the merge out.
    let mut second = of(&mut records, 2).clone();
    second.mode = Mode::Handoff;
    second.asker.chat.id = Some(id(0));
    let whole = serde_json::to_string_pretty(&second).unwrap();
    let worker = whole.find("\"worker\"").unwrap();
    let named = whole.find(&id(2)).unwrap();
    for (last, hops) in [(1, 1), (2, ABOVE_MAX_HOPS)] {
        let beside = |text: &str| {
            let unread = [("01K6T0RN000000000000000000".to_owned(), text.to_owned())];
            above(&records, &unread, &id(0), &id(last), hops)
        };
        for end in [0, 1, worker, worker + 12, named] {
            assert!(!whole[..end].contains(&id(last)));
            assert!(!beside(&whole[..end]), "{last} below, cut at {end}");
        }
        assert!(!beside("not a record"), "{last} below");
        assert!(!beside("{\"worker\":{\"name\":\"a chat\"}}"), "no id");
        let other = format!("{{\"worker\":{{\"id\":\"{}\"}},", id(7));
        assert!(beside(&other), "{last} below");
        assert!(!beside(&format!("{other}\"worker\":{{")), "said twice");
        // The same chat, its id written with an escape.
        let escaped = format!("\\u0030{}", &id(last)[1..]);
        assert!(!beside(&other.replace(&id(7), &escaped)), "{last} below");
        // One that says it was worked by a chat that is not on the path is no record of it.
        let elsewhere = whole.replace(&id(2), &id(7));
        let after = elsewhere.find("\"place\"").unwrap();
        assert!(beside(&elsewhere[..after]), "{last} below");
    }
}

/// The two reaches (R-004): one step without the widening key, `ABOVE_MAX_HOPS` with it.
#[test]
fn the_walk_reaches_as_many_steps_as_it_is_given_and_never_more_than_eight() {
    let (_d, root) = a_path(10);
    let records = list(&root);
    let reaches = |hops: usize, steps: usize| above(&records, &[], &id(0), &id(steps), hops);
    assert!(reaches(1, 1));
    assert!(!reaches(1, 2));
    assert!(!reaches(0, 1));
    assert_eq!(ABOVE_MAX_HOPS, 8);
    assert!(reaches(ABOVE_MAX_HOPS, 8));
    assert!(!reaches(ABOVE_MAX_HOPS, 9));
    assert!(!reaches(usize::MAX, 9), "no caller reaches further");
}

#[test]
fn the_dispatch_depth_a_project_sets_moves_no_reach() {
    use crate::dispatchlimits::{Files, Level};
    for depth in [1, 8] {
        let (_d, root) = a_path(9);
        let set = format!("[dispatch]\ndepth = {depth}\n");
        std::fs::write(crate::names::manifest(&root), set).unwrap();
        let limits = Files::read(&root).in_force(None, None, None, &Level::unset());
        assert_eq!(limits.depth, depth, "the depth is the project's");
        let reaches = |hops, steps| above(&list(&root), &unread(&root), &id(0), &id(steps), hops);
        assert!(reaches(1, 1), "depth {depth}");
        assert!(!reaches(1, 2), "depth {depth}");
        assert!(reaches(ABOVE_MAX_HOPS, 8), "depth {depth}");
        assert!(!reaches(ABOVE_MAX_HOPS, 9), "depth {depth}");
    }
}

/// One hop (R-001): what #10447's link asks for, less the branch.
#[test]
fn a_chats_own_task_is_told_by_its_record_whatever_branch_it_works_on() {
    let (_d, root) = a_path(1);
    let task = list(&root).remove(0);
    let told = |change: fn(&mut Record)| {
        let mut record = task.clone();
        change(&mut record);
        is_task_of(&record, &id(0), &id(1))
    };
    assert!(told(|_| {}));
    assert!(told(|r| r.place.worktree = None));
    assert!(told(|r| {
        r.place.worktree.as_mut().unwrap().branch = Some("task/other".to_owned());
    }));
    assert!(told(|r| r.ended = Some(r.started.clone())));

    assert!(!is_task_of(&task, &id(1), &id(0)), "one way");
    assert!(!is_task_of(&task, &id(9), &id(1)), "another asker");
    assert!(!is_task_of(&task, &id(0), &id(9)), "another worker");
    assert!(!told(|r| r.mode = Mode::Handoff));
    assert!(!told(|r| r.worker.chat.name = "a\u{202e}chat".to_owned()));
    assert!(!told(|r| r.place.workspace = Some("beta".to_owned())));
    assert!(!told(|r| {
        r.place.workspace = None;
        r.asker.workspace = None;
    }));
    assert!(!told(|r| r.persona = Some("tester".to_owned())));
    assert!(!told(|r| {
        r.persona = None;
        r.asker.chat.persona = None;
    }));
}

// ----- kept while the path is live (R-005) -----

/// A reopen record of the chats `open`.
fn reopen_record(open: &[usize]) -> crate::reopen::Record {
    crate::reopen::Record {
        chats: open.iter().map(|n| an_open_chat(*n)).collect(),
        dealt: 40,
        ..Default::default()
    }
}

fn an_open_chat(n: usize) -> crate::reopen::Chat {
    crate::reopen::Chat {
        program: "claude".into(),
        number: Some(u32::try_from(n).unwrap() + 1),
        identity: crate::reopen::Identity {
            id: Some(id(n)),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Whether chat 0 is above chat `last` once the project is opened with only `open` coming
/// back, 40 days after every task on the path ended; and how many records that collected.
fn after_forty_days(last: usize, open: &[usize]) -> (bool, usize) {
    let (_d, root) = a_path(last);
    let long_ago = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 40);
    for record in list(&root) {
        let mut old = record;
        old.started = crate::dispatch::stamp(long_ago);
        old.ended = Some(crate::dispatch::stamp(long_ago));
        let path = dir(&root).join(format!("{}.json", old.id));
        std::fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    }
    crate::reopen::write(&root, &reopen_record(open)).unwrap();
    let swept = crate::retention::on_open(&root, std::time::SystemTime::now());
    (
        above(
            &list(&root),
            &unread(&root),
            &id(0),
            &id(last),
            ABOVE_MAX_HOPS,
        ),
        swept.dispatches,
    )
}

#[test]
fn a_live_paths_records_outlive_the_month_a_record_is_kept() {
    assert_eq!(after_forty_days(3, &[0, 1, 2, 3]), (true, 0));
    // A chat closed in the middle: each of its two records names an open chat.
    assert_eq!(after_forty_days(2, &[0, 2]), (true, 0));
    // The sweep did run: with nobody back, all of them go.
    assert_eq!(after_forty_days(3, &[]), (false, 3));
    // Two closed chats side by side: the record between them names no open chat, so it goes
    // and the path is broken. Nobody is above by a record that is not there.
    assert_eq!(after_forty_days(3, &[0, 3]), (false, 1));
}

/// What [`above`] says of a refusal that rests on a second record: it lasts as long as the record.
#[test]
fn a_second_asker_of_a_closed_chat_is_forgotten_with_its_record_and_the_path_stands_again() {
    let (_d, root) = a_path(2);
    open(&root, a_task(9, 1), at("2026-11-24T09:00:00Z")).unwrap();
    let long_ago = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 40);
    for mut old in list(&root) {
        old.started = crate::dispatch::stamp(long_ago);
        old.ended = Some(crate::dispatch::stamp(long_ago));
        let path = dir(&root).join(format!("{}.json", old.id));
        std::fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    }
    let sweeps = |open: &[usize]| {
        crate::reopen::write(&root, &reopen_record(open)).unwrap();
        crate::retention::on_open(&root, std::time::SystemTime::now()).dispatches
    };
    // While the chat two others asked is open, each of its records is kept.
    assert_eq!(sweeps(&[0, 1, 2]), 0);
    assert!(!is_above(&list(&root), 0, 2));
    // Closed, the record that names no open chat goes, and the path's own two stay.
    assert_eq!(sweeps(&[0, 2]), 1);
    assert!(is_above(&list(&root), 0, 2));
}

// ----- open, for the callers of `above` (R-144) -----

#[test]
fn a_chat_is_open_while_the_record_of_open_chats_holds_it_in_each_of_its_three_states() {
    let (_d, root) = project();
    let running = crate::reopen::Chat {
        pid: Some(4242),
        ..an_open_chat(1)
    };
    let hibernated = crate::reopen::Chat {
        hibernated: Some(crate::reopen::Hibernation {
            by: crate::reopen::HibernatedBy::Idle,
            at: 1_798_275_600,
        }),
        ..an_open_chat(2)
    };
    // As the app records a chat a launch could not start yet: its entry, and no program.
    let waiting_to_start = an_open_chat(3);
    crate::reopen::write(
        &root,
        &crate::reopen::Record {
            chats: vec![running, hibernated, waiting_to_start],
            dealt: 40,
            ..Default::default()
        },
    )
    .unwrap();
    let open = crate::reopen::read_strictly(&root).unwrap().unwrap();
    assert_eq!(open.chats[0].pid, Some(4242));
    assert!(open.chats[1].hibernated.is_some());
    assert_eq!((open.chats[2].pid, open.chats[2].hibernated), (None, None));

    assert!(open.holds_open(&id(1)), "running");
    assert!(open.holds_open(&id(2)), "hibernated");
    assert!(open.holds_open(&id(3)), "waiting to start");
    // A closed chat has no entry, and an entry with no id is nobody's.
    assert!(!open.holds_open(&id(4)));
    let nameless = crate::reopen::Record {
        chats: vec![crate::reopen::Chat {
            identity: Default::default(),
            ..an_open_chat(4)
        }],
        ..Default::default()
    };
    assert!(!nameless.holds_open(&id(4)));
    assert!(!nameless.holds_open(""));
}
