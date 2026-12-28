// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The one loader of the dispatch records that name a chat and those above it (#10639).

use super::above::{a_path, id, torn};
use super::*;

/// A project whose chat `CHILD` was `PARENT`'s task, ended.
fn an_ended_child() -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = project();
    an_ended_task(&root, |_| {});
    (dir, root)
}

/// `record` as its file, whatever it says.
fn stored(root: &Path, record: &Record) {
    std::fs::write(
        dir(root).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(record).unwrap(),
    )
    .unwrap();
}

/// `many` more ended dispatches, of other chats, and the store's summary of them written.
fn seeded(root: &Path, many: usize) {
    let model = list(root).remove(0);
    for _ in 0..many {
        let mut other = model.clone();
        other.id = mint();
        other.asker.chat.id = Some(mint());
        other.worker.chat.id = Some(mint());
        other.ended = Some(other.started.clone());
        stored(root, &other);
    }
    let _ = ledger(root);
}

#[test]
fn an_ended_tasks_branch_is_taken_up_by_its_own_record_alone_however_many_there_are() {
    let (_d, root) = an_ended_child();
    seeded(&root, 300);
    let _ = reads::taken();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT));
    assert_eq!(reads::taken(), 1);
}

/// S7: a file of the store that cannot be opened may be the child's still running task, and says
/// nothing of it. So nothing is a link while one stands.
#[test]
fn a_record_file_that_cannot_be_opened_is_no_lineage() {
    let (_d, root) = an_ended_child();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT), "as it stands");
    let unopenable = dir(&root).join(format!("{}.json", mint()));
    std::fs::create_dir(&unopenable).unwrap();
    assert!(!lineage_allows(&root, PARENT, CHILD, CUT), "a folder");
    std::fs::remove_dir(&unopenable).unwrap();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT), "gone again");

    #[cfg(unix)]
    {
        let elsewhere = root.join("elsewhere.json");
        std::fs::write(&elsewhere, "{}").unwrap();
        for to in [elsewhere, root.join("nowhere.json")] {
            std::os::unix::fs::symlink(&to, &unopenable).unwrap();
            assert!(!lineage_allows(&root, PARENT, CHILD, CUT), "{to:?}");
            std::fs::remove_file(&unopenable).unwrap();
        }
    }
}

#[test]
fn a_load_reads_a_newer_builds_record_and_leaves_its_fields_where_they_are() {
    let (_d, root) = an_ended_child();
    let file = path_of(&root, &list(&root)[0].id).unwrap();
    let stored = || std::fs::read_to_string(&file).unwrap();
    let whole = serde_json::from_str(&stored()).unwrap();
    let newer = crate::unknownkeys::as_a_newer_build_writes(&whole, &[]).to_string();
    std::fs::write(&file, &newer).unwrap();
    // The first load makes the store's summary, and the second reads it.
    for _ in 0..2 {
        assert!(lineage_allows(&root, PARENT, CHILD, CUT));
    }
    assert_eq!(stored(), newer);
}

/// [`TaskOn`] of `CHILD`, given by `PARENT`, on the branch purlis cut for it.
fn on_the_cut_branch(root: &Path) -> Option<TaskOn> {
    task_on(root, PARENT, CHILD, CUT)
}

#[test]
fn one_load_tells_a_running_task_from_an_ended_one_and_from_none() {
    let (_d, root) = project();
    let task = open(
        &root,
        a_task_as_lineage_wants_it(),
        at("2026-11-24T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(on_the_cut_branch(&root), Some(TaskOn::Running));
    assert_eq!(task_on(&root, CHILD, PARENT, CUT), None);
    assert_eq!(task_on(&root, PARENT, CHILD, "task/other"), None);

    // S7 holds the merge of a running task's head as it holds the rest.
    let unopenable = dir(&root).join(format!("{}.json", mint()));
    std::fs::create_dir(&unopenable).unwrap();
    assert_eq!(on_the_cut_branch(&root), None);
    std::fs::remove_dir(&unopenable).unwrap();

    end_it(&root, &task);
    assert_eq!(on_the_cut_branch(&root), Some(TaskOn::Ended));
}

/// The ruling on B-01a: a task the person dispatched from a chat's tab is not that chat's, while
/// it runs or once it has ended. Nor is one that another chat dispatched too.
#[test]
fn a_task_the_person_or_a_second_chat_gave_is_not_the_chats_on_its_branch() {
    type Change = fn(&mut Opening);
    let cases: [(&str, bool, Change); 2] = [
        ("the person gave it", false, |task| {
            task.asker.by_person = true;
        }),
        ("another chat gave it too", true, |task| {
            task.asker.chat = builder(&id(9));
        }),
    ];
    for (case, beside_its_own, change) in cases {
        for ended in [false, true] {
            let (_d, root) = project();
            let mut changed = a_task_as_lineage_wants_it();
            change(&mut changed);
            let mut tasks = vec![changed];
            if beside_its_own {
                tasks.push(a_task_as_lineage_wants_it());
            }
            for task in tasks {
                let record = open(&root, task, at("2026-11-24T09:00:00Z")).unwrap();
                if ended {
                    end_it(&root, &record);
                }
            }
            assert_eq!(on_the_cut_branch(&root), None, "{case}, ended: {ended}");
            assert!(!lineage_allows(&root, PARENT, CHILD, CUT), "{case}");
        }
    }
}

/// Checks that the loader answers whether chat 0 is above chat 2 as `expected`, over a store of
/// `records`: with the tasks running, and with them ended and in the store's summary.
pub(super) fn loaded_answers(records: &[Record], expected: bool, case: &str) {
    for ended in [false, true] {
        let (_d, root) = project();
        std::fs::create_dir_all(dir(&root)).unwrap();
        for record in records {
            let mut record = record.clone();
            // A case may hold a record twice, changed: each is a file of its own.
            record.id = mint();
            record.ended = ended.then(|| crate::dispatch::stamp(at("2026-11-24T10:00:00Z")));
            stored(&root, &record);
        }
        let _ = ledger(&root);
        for hops in [2, ABOVE_MAX_HOPS] {
            assert_eq!(
                lineage_of(&root, &id(2), hops).above(&id(0)),
                expected,
                "{case}, loaded {hops} steps up, ended: {ended}"
            );
        }
    }
}

/// A path of chats 0 to `last`, every task on it ended.
fn an_ended_path(last: usize) -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = a_path(last);
    for record in list(&root) {
        end_it(&root, &record);
    }
    (dir, root)
}

#[test]
fn a_load_opens_one_record_for_each_step_it_is_given_however_many_have_ended() {
    let (_d, root) = an_ended_path(10);
    seeded(&root, 300);
    for (hops, opened) in [(0, 0), (1, 1), (3, 3), (8, 8), (usize::MAX, 8)] {
        let _ = reads::taken();
        let lineage = lineage_of(&root, &id(10), hops);
        assert_eq!(reads::taken(), opened, "{hops} steps");
        assert_eq!(lineage.above(&id(9)), opened >= 1, "{hops} steps");
        assert_eq!(lineage.above(&id(2)), opened >= 8, "{hops} steps");
        assert!(!lineage.above(&id(1)), "{hops} steps");
        assert!(!lineage.above(&id(10)), "never above itself");
    }
}

/// A record on the path that the summary holds as ended and that no longer reads, or no longer
/// opens, is found out when the path needs it.
#[test]
fn a_record_of_the_path_gone_bad_since_the_summary_was_written_puts_nobody_above() {
    for worker in [1, 2] {
        let (_d, root) = an_ended_path(2);
        let _ = ledger(&root);
        let above = || lineage_of(&root, &id(2), ABOVE_MAX_HOPS).above(&id(0));
        assert!(above());
        let file = list(&root)
            .into_iter()
            .find(|r| r.worker.chat.id == Some(id(worker)))
            .map(|r| dir(&root).join(format!("{}.json", r.id)))
            .unwrap();
        torn(&root, worker);
        assert!(!above(), "torn, chat {worker}");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(!above(), "a folder, chat {worker}");
    }
}

#[test]
fn a_file_that_cannot_be_opened_anywhere_in_the_store_puts_nobody_above() {
    let (_d, root) = an_ended_path(2);
    let above = || lineage_of(&root, &id(2), ABOVE_MAX_HOPS).above(&id(0));
    assert!(above());
    std::fs::create_dir(dir(&root).join(format!("{}.json", mint()))).unwrap();
    assert!(!above());
}
