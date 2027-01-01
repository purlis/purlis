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

// ---- whom a waiting task waits for, and whom is told (#10649). The plain chain alone: who may merge
// is tested with the merges ----

/// The names of the chats on chat `of`'s plain chain, nearest first.
fn plain_chain(root: &Path, of: usize) -> Vec<Option<String>> {
    let chain = lineage_of(root, &id(of), ABOVE_MAX_HOPS).asked_by();
    chain.into_iter().map(|one| Some(one.id)).collect()
}

/// Whom chat `of` waits for where the chats of `open` are open.
fn waited_for(root: &Path, of: usize, open: &[usize]) -> WaitsFor {
    let open: Vec<String> = open.iter().map(|n| id(*n)).collect();
    lineage_of(root, &id(of), ABOVE_MAX_HOPS).waits_for(|chat| open.iter().any(|one| one == chat))
}

/// The id of the chat above that `waits` names.
fn above_it(waits: WaitsFor) -> Option<String> {
    match waits {
        WaitsFor::ChatAbove(chat) => Some(chat.id),
        _ => None,
    }
}

/// The id of the chat that is told as nobody is left, or that nobody is.
fn nobody_and_told(waits: WaitsFor) -> Option<Option<String>> {
    match waits {
        WaitsFor::Nobody { tell } => Some(tell.map(|chat| chat.id)),
        _ => None,
    }
}

/// Changes the record of chat `worker`'s dispatch.
fn changed(root: &Path, worker: usize, change: impl FnOnce(&mut Record)) {
    let mut record = list(root)
        .into_iter()
        .find(|one| one.worker.chat.id == Some(id(worker)))
        .unwrap();
    change(&mut record);
    stored(root, &record);
}

#[test]
fn the_plain_chain_is_every_chat_that_asked_nearest_first_whatever_kind_each_dispatch_was() {
    let (_d, root) = a_path(3);
    changed(&root, 2, |record| record.mode = Mode::Handoff);
    changed(&root, 1, |record| {
        record.persona = Some("steward".to_owned())
    });
    assert_eq!(
        plain_chain(&root, 3),
        [Some(id(2)), Some(id(1)), Some(id(0))]
    );
    assert!(plain_chain(&root, 0).is_empty());
}

#[test]
fn a_waiting_task_waits_for_its_asking_chat_then_for_the_nearest_open_chat_that_may_wake_it() {
    let (_d, root) = a_path(3);
    assert_eq!(waited_for(&root, 3, &[0, 1, 2]), WaitsFor::ItsAskingChat);
    assert_eq!(above_it(waited_for(&root, 3, &[0, 1])), Some(id(1)));
    assert_eq!(above_it(waited_for(&root, 3, &[0])), Some(id(0)));
    assert_eq!(nobody_and_told(waited_for(&root, 3, &[])), Some(None));
    assert_eq!(nobody_and_told(waited_for(&root, 3, &[7])), Some(None));
}

#[test]
fn a_handoff_or_another_persona_on_the_way_up_leaves_nobody_to_wait_for_but_a_chat_to_tell() {
    let breaks: [fn(&mut Record); 2] = [
        |record| record.mode = Mode::Handoff,
        |record| record.asker.chat.persona = Some("steward".to_owned()),
    ];
    for (worker, broken) in breaks.into_iter().flat_map(|one| [(1, one), (2, one)]) {
        let (_d, root) = a_path(2);
        changed(&root, worker, broken);
        assert_eq!(waited_for(&root, 2, &[0, 1]), WaitsFor::ItsAskingChat);
        assert_eq!(
            nobody_and_told(waited_for(&root, 2, &[0])),
            Some(Some(id(0))),
            "chat {worker}'s dispatch"
        );
    }
}

#[test]
fn a_record_that_does_not_read_on_the_way_up_leaves_a_waiting_task_undecided() {
    for worker in [1, 2] {
        let (_d, root) = a_path(2);
        torn(&root, worker);
        assert_eq!(waited_for(&root, 2, &[]), WaitsFor::NotKnown, "{worker}");
    }
    let (_d, root) = a_path(2);
    let unopenable = dir(&root).join(format!("{}.json", mint()));
    std::fs::create_dir(&unopenable).unwrap();
    assert_eq!(waited_for(&root, 2, &[]), WaitsFor::NotKnown);
    std::fs::remove_dir(&unopenable).unwrap();
    // One cut short before it names the chat it was worked by may be of a chat on the way up.
    std::fs::write(&unopenable, "{ \"torn").unwrap();
    assert_eq!(waited_for(&root, 2, &[]), WaitsFor::NotKnown);
    // One that names another chat there is no doubt about it.
    std::fs::write(&unopenable, worked_elsewhere()).unwrap();
    assert_eq!(nobody_and_told(waited_for(&root, 2, &[])), Some(None));
    assert_eq!(waited_for(&root, 9, &[]), WaitsFor::NotKnown, "no record");
}

/// A record cut short after it says it was worked by a chat of no path here.
fn worked_elsewhere() -> String {
    format!("{{\"v\":1,\"worker\":{{\"id\":\"{}\"}},\"task\":", id(77))
}

/// #11212: a file that names only the chat that merges, cut short before the chat it was worked by,
/// holds a merge of that chat's own task and a push to its branch, and is said as a record that does
/// not read.
#[test]
fn a_record_cut_short_naming_only_the_chat_that_merges_holds_its_merge_at_every_distance() {
    let (_d, root) = an_ended_path(2);
    let _key = WithTheKey::at(&root);
    let file = dir(&root).join(format!("{}.json", mint()));
    let takes_up = || lineage_allows(&root, &id(0), &id(1), "task/work-1");
    std::fs::write(&file, worked_elsewhere()).unwrap();
    for worker in [1, 2] {
        assert_eq!(from_the_top(&root, worker), Link::Task(TaskOn::Ended));
    }
    assert!(takes_up());

    let cut = format!(
        "{{\"v\":1,\"mode\":\"handoff\",\"asker\":{{\"id\":\"{}\"}},",
        id(0)
    );
    std::fs::write(&file, cut).unwrap();
    for worker in [1, 2] {
        let link = from_the_top(&root, worker);
        assert!(matches!(link, Link::Unread { .. }), "{worker}: {link:?}");
    }
    assert!(!takes_up());
    assert!(!lineage_of(&root, &id(0), 1).started_by_no_dispatch());
}

/// How chat 0 stands to chat `worker` on the branch purlis cut for it, with the project's
/// `[merge_lineage]` in force.
fn from_the_top(root: &Path, worker: usize) -> Link {
    link_on(root, &id(0), &id(worker), &format!("task/work-{worker}"))
}

/// The committed key, accepted and the gate lifted for the test, in the project at `root`.
struct WithTheKey {
    _lifted: crate::enforcement::MergeLineageLifted,
}

impl WithTheKey {
    fn at(root: &Path) -> Self {
        let _lifted = crate::enforcement::lift_merge_lineage_gate();
        let key = "[merge_lineage]\nreach = \"any\"\n";
        std::fs::write(root.join(crate::plane::MANIFEST), key).unwrap();
        crate::enforcement::merge_lineage_accepted_on_this_thread(Some(root));
        assert!(crate::enforcement::merge_lineage_in_force(root));
        Self { _lifted }
    }
}

impl Drop for WithTheKey {
    fn drop(&mut self) {
        crate::enforcement::merge_lineage_accepted_on_this_thread(None);
    }
}

/// R-043: with the key a merge reaches [`ABOVE_MAX_HOPS`] steps and not one more, of a task that
/// runs or has ended. A push reaches what it did.
#[test]
fn with_the_key_a_merge_reaches_eight_steps_below_and_a_push_none_of_them() {
    for (ended, on) in [(false, TaskOn::Running), (true, TaskOn::Ended)] {
        let (_d, root) = if ended { an_ended_path(9) } else { a_path(9) };
        let without = from_the_top(&root, 8);
        assert!(
            matches!(
                &without,
                Link::MoreThanOneStep {
                    the_key_alone: true,
                    ..
                }
            ),
            "{without:?}"
        );
        let _key = WithTheKey::at(&root);
        for worker in 1..=8 {
            assert_eq!(from_the_top(&root, worker), Link::Task(on), "{worker}");
        }
        assert!(!matches!(from_the_top(&root, 9), Link::Task(_)), "nine");
        for worker in 2..=8 {
            let cut = format!("task/work-{worker}");
            assert_eq!(task_on(&root, &id(0), &id(worker), &cut), None);
            assert!(!lineage_allows(&root, &id(0), &id(worker), &cut));
        }
    }
}

/// R-256: whose the head is comes first, then the branch, then whether lineage is allowed.
#[test]
fn a_head_further_below_is_told_the_first_thing_that_is_wrong_with_it() {
    let deny = |root: &Path| {
        let text = "[policy]\nlineage = \"deny\"\n[merge_lineage]\nreach = \"any\"\n";
        std::fs::write(root.join(crate::plane::MANIFEST), text).unwrap();
    };
    let (_d, root) = a_path(3);
    let _key = WithTheKey::at(&root);
    assert_eq!(from_the_top(&root, 3), Link::Task(TaskOn::Running));
    deny(&root);
    assert_eq!(from_the_top(&root, 3), Link::Denied);
    let other = link_on(&root, &id(0), &id(3), "task/other");
    assert_eq!(other, Link::NotCut, "the branch before the denial");
    let below = link_on(&root, &id(3), &id(0), "task/work-0");
    assert!(
        !matches!(below, Link::Denied | Link::NotCut),
        "whose it is before both: {below:?}"
    );
}

/// R-044: the branch the task found there is not one purlis cut for it.
#[test]
fn a_branch_that_was_there_before_the_task_is_not_cut_for_it_beyond_one_step() {
    let (_d, root) = a_path(2);
    let _key = WithTheKey::at(&root);
    changed(&root, 2, |record| {
        record.place.worktree.as_mut().unwrap().there_before = true;
    });
    assert_eq!(from_the_top(&root, 2), Link::NotCut);
    let near = link_on(&root, &id(1), &id(2), "task/work-2");
    assert_eq!(near, Link::Task(TaskOn::Running), "one step below");
}

/// R-045: a record on the way that does not read is said, wherever on the way it is.
#[test]
fn a_record_on_the_way_that_does_not_read_is_said_as_that() {
    for worker in 1..=3 {
        let (_d, root) = a_path(3);
        let _key = WithTheKey::at(&root);
        torn(&root, worker);
        let link = from_the_top(&root, 3);
        assert!(matches!(link, Link::Unread { .. }), "{worker}: {link:?}");
    }
}
