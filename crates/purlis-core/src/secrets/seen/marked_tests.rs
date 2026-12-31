// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each test has marks of its own, so none shares the process's.

use super::*;

fn started(dir: &Path) -> Kept {
    starting(Some(dir.to_path_buf()))
}

fn starting(dir: Option<PathBuf>) -> Kept {
    let kept = Kept::default();
    let read = Marks::starts(dir);
    kept.with(|marks| *marks = read);
    kept
}

impl Kept {
    fn marks(&self, id: &str) {
        self.with(|marks| marks.adds(id.to_owned()));
    }

    fn begins(&self, id: &str) {
        self.with(|marks| marks.begins(id));
    }

    /// Chat `reader` reads what list `list` holds.
    fn is_told(&self, list: usize, reader: Option<usize>, is_new: bool) {
        let reader = reader.map(id);
        self.with(|marks| marks.is_told(&id(list), reader.as_deref(), is_new));
    }

    /// The words of `from` are given to `to`.
    fn gives(&self, from: &[usize], to: usize) -> bool {
        let from: Vec<String> = from.iter().copied().map(id).collect();
        self.with(|marks| marks.gives(&from, true, &id(to)))
    }

    /// The lists `gone` are let go of, and each of `merged` is kept as the other.
    fn lets_go(&self, merged: &[(usize, usize)], gone: &[usize]) -> u64 {
        let merged: Vec<(String, String)> = merged
            .iter()
            .map(|(one, into)| (id(*one), id(*into)))
            .collect();
        let gone: Vec<String> = gone.iter().copied().map(id).collect();
        self.with(|marks| marks.lets_go(&merged, &gone))
    }

    fn has(&self, id: &str) -> bool {
        self.held().has(id)
    }

    fn has_any(&self) -> bool {
        self.held().has_any()
    }
}

fn id(at: usize) -> String {
    format!("{at:026}")
}

fn ids(of: &[usize]) -> BTreeSet<String> {
    of.iter().copied().map(id).collect()
}

#[test]
fn a_mark_is_on_the_disk_at_once_and_no_other_chat_has_one() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    assert!(!marks.has_any());

    marks.marks(&id(1));

    // Not written again as the app ends: it is stopped here.
    for start in 0..3 {
        let marks = started(dir.path());
        assert!(marks.has_any() && marks.has(&id(1)), "start {start}");
        assert!(!marks.has(&id(2)), "start {start}");
    }
}

#[test]
fn a_file_that_cannot_be_read_marks_every_chat_but_those_that_begin_after() {
    let another = serde_json::json!({ "v": V + 1, "chats": [] }).to_string();
    for bad in ["", "{", "[]", another.as_str()] {
        let dir = tempfile::tempdir().unwrap();
        started(dir.path()).marks(&id(1));
        std::fs::write(dir.path().join(FILE), bad).unwrap();

        let marks = started(dir.path());
        marks.begins(&id(3));

        for start in 0..2 {
            let marks = started(dir.path());
            assert!(marks.has(&id(1)), "{bad:?}, start {start}");
            assert!(marks.has(&id(2)), "{bad:?}, start {start}: from before");
            assert!(!marks.has(&id(3)), "{bad:?}, start {start}: begun since");
        }
    }
}

#[test]
fn past_the_most_marks_every_chat_from_before_has_one() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.held().file.chats = (0..MOST).map(id).collect();
    marks.marks(&id(0));
    assert!(!marks.has(&id(MOST + 7)), "one it has takes no room");

    marks.marks(&id(MOST));

    assert!(marks.has(&id(0)) && marks.has(&id(MOST + 7)));
    let marks = started(dir.path());
    assert!(marks.has(&id(0)) && marks.has(&id(MOST + 7)));
}

#[test]
fn a_folder_that_takes_no_file_marks_every_chat_there_is() {
    let dir = tempfile::tempdir().unwrap();
    // A file stands where the folder is to be.
    let taken = dir.path().join("a-file");
    std::fs::write(&taken, "").unwrap();

    for start in 0..2 {
        let marks = started(&taken);
        assert!(marks.has(&id(1)), "start {start}");
        marks.begins(&id(2));
        assert!(marks.has(&id(2)), "start {start}: it could not be written");
    }
}

#[test]
fn with_no_folder_what_came_before_a_start_is_marked_and_what_begins_is_not() {
    let marks = starting(None);
    marks.begins(&id(2));
    assert!(marks.has(&id(1)) && !marks.has(&id(2)));
    marks.marks(&id(2));
    assert!(marks.has(&id(2)));
}

#[test]
fn a_chat_still_waiting_to_be_judged_as_the_app_stops_is_marked_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.with(|marks| marks.waits(&id(1)));
    marks.with(|marks| marks.waits(&id(2)));
    assert!(!marks.has(&id(1)), "it is not marked yet");
    marks.with(|marks| marks.is_judged(&id(2)));

    // Not written again as the app ends: it is stopped here.
    for start in 0..2 {
        let marks = started(dir.path());
        assert!(marks.has(&id(1)), "start {start}");
        assert!(!marks.has(&id(2)), "start {start}");
    }
}

/// #10619: this process masks what it was handed, and the next one does not.
#[test]
fn a_chat_marked_from_the_next_start_on_is_as_any_other_until_then_whatever_else_it_waits_for() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.with(|marks| marks.is_from_the_next(&id(1)));
    assert!(!marks.has(&id(1)) && !marks.has_any());
    // Words it was given were judged since.
    marks.with(|marks| marks.waits(&id(1)));
    marks.with(|marks| marks.is_judged(&id(1)));

    for start in 0..2 {
        let marks = started(dir.path());
        assert!(marks.has(&id(1)), "start {start}");
        assert!(!marks.has(&id(2)), "start {start}");
    }
}

#[test]
fn past_the_most_marked_from_the_next_start_on_one_more_is_marked_now() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.held().from_the_next = (0..MOST).map(id).collect();

    marks.with(|marks| marks.is_from_the_next(&id(0)));
    assert!(!marks.has(&id(0)), "one it has takes no room");
    marks.with(|marks| marks.is_from_the_next(&id(MOST)));

    assert!(marks.has(&id(MOST)) && !marks.has(&id(0)));
}

/// #10619: whoever draws a chat asks whether it is marked, and the disk may take its time.
#[test]
fn whether_a_chat_is_marked_is_answered_while_a_mark_is_on_its_way_to_the_disk() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    starts_again_for_tests(Some(dir.path().to_path_buf()));
    let (writes, writing) = std::sync::mpsc::channel();
    let (goes_on, may_go_on) = std::sync::mpsc::channel::<()>();
    let marking = std::thread::spawn(move || {
        let _slow = crate::rewrite::hook::set(move |_, _| {
            writes.send(()).ok();
            may_go_on.recv().ok();
            Ok(())
        });
        handed_one_not_masked(&id(1));
    });
    writing.recv().expect("it is written");

    let (answers, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || answers.send((is_marked(&id(1)), is_marked(&id(2)))));

    let answered = answered.recv_timeout(std::time::Duration::from_secs(10));
    goes_on.send(()).unwrap();
    marking.join().unwrap();
    assert_eq!(answered, Ok((true, false)));
}

#[test]
fn the_words_of_a_chat_that_no_list_reached_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(7), true);
    // Removed, so one written again is seen, whatever it says.
    std::fs::remove_file(dir.path().join(FILE)).unwrap();

    marks.gives(&[1], 2);
    marks.gives(&[2, 1], 3);
    marks.lets_go(&[], &[]);

    assert!(!dir.path().join(FILE).exists());
    marks.gives(&[7], 2);
    assert!(dir.path().join(FILE).exists());
}

/// 1 read the value and its words went to 2, whose words went to 3. 2 is closed since, which nothing is
/// told of here: it is kept as reached for as long as the list is.
#[test]
fn a_list_let_go_of_marks_each_chat_it_reached_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(5, Some(5), true);
    marks.gives(&[1], 2);
    marks.gives(&[2], 3);
    marks.gives(&[5], 6);
    marks.gives(&[4], 7);

    let marks = started(dir.path());
    assert_eq!(marks.lets_go(&[], &[5]), 0);
    assert_eq!(marks.held().file.chats, ids(&[5, 6]));

    let marks = started(dir.path());
    assert_eq!(marks.lets_go(&[], &[1]), 0);
    let marks = started(dir.path());
    assert_eq!(marks.held().file.chats, ids(&[1, 2, 3, 5, 6]));
    assert!(marks.held().file.reached.is_empty());
}

#[test]
fn lists_let_go_of_together_each_mark_the_chats_they_reached() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    for at in [1, 2, 3] {
        marks.is_told(at, Some(at), true);
        marks.gives(&[at], at + 10);
        marks.gives(&[at + 10], at + 20);
    }

    assert_eq!(marks.lets_go(&[], &[1, 2, 3]), 0);

    let marks = started(dir.path());
    let every = ids(&[1, 2, 3, 11, 12, 13, 21, 22, 23]);
    assert_eq!(marks.held().file.chats, every);
}

#[test]
fn a_chat_that_goes_on_from_one_that_was_reached_passes_it_on_and_it_is_on_the_disk_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.gives(&[2, 1], 3);

    // Not written again as the app ends: it is stopped here.
    let marks = started(dir.path());
    std::fs::remove_file(dir.path().join(FILE)).unwrap();
    marks.gives(&[2, 1], 3);
    assert!(!dir.path().join(FILE).exists(), "it is kept already");
    marks.lets_go(&[], &[1]);
    assert!(marks.has(&id(3)));
}

/// The list was let go of as its words were on their way.
#[test]
fn words_of_a_chat_that_is_marked_by_now_mark_the_one_they_are_given_to() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.lets_go(&[], &[1]);

    assert!(marks.gives(&[1], 2));
    // So do those of one it is not known what it goes on from.
    assert!(marks.with(|marks| marks.gives(&[], false, &id(3))));

    let marks = started(dir.path());
    assert_eq!(marks.held().file.chats, ids(&[1, 2, 3]));
}

#[test]
fn words_of_a_chat_not_known_whole_reach_their_chat_from_every_list_and_leave_each_known() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(2, Some(2), true);

    assert!(!marks.with(|marks| marks.gives(&[id(8)], false, &id(9))));
    // Of a list there comes to be after it, nothing was in them.
    marks.is_told(3, Some(3), true);

    assert_eq!(marks.lets_go(&[], &[3]), 0);
    assert!(!marks.has(&id(9)));
    assert_eq!(marks.lets_go(&[], &[1]), 0);
    assert!(marks.has(&id(9)));
}

#[test]
fn what_is_not_known_of_one_list_is_of_no_other_and_ends_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    // Read by a chat with no id, and by one more such after one that has one.
    marks.is_told(1, None, true);
    marks.is_told(2, Some(2), true);
    marks.is_told(2, None, false);
    // It stays so, whoever reads it after.
    marks.is_told(1, Some(7), false);
    marks.is_told(3, Some(3), true);

    // Nor is one of an app that kept none known.
    assert_eq!(marks.lets_go(&[], &[1, 2, 3, 99]), 3);
    assert!(marks.has(&id(3)));
    marks.is_told(4, Some(4), true);
    assert_eq!(marks.lets_go(&[], &[4]), 0);

    // By a file that could not be read.
    std::fs::write(dir.path().join(FILE), "{").unwrap();
    assert_eq!(started(dir.path()).lets_go(&[], &[5]), 1);
}

#[test]
fn a_list_kept_as_another_has_reached_the_chats_of_both() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    for at in [1, 2, 3] {
        marks.is_told(at, Some(at), true);
    }
    marks.gives(&[1], 11);
    // 1 is kept as 2, and that one as 3.
    assert_eq!(marks.lets_go(&[(1, 2), (2, 3)], &[]), 0);
    assert_eq!(
        marks.held().file.reached,
        BTreeMap::from([(id(3), ids(&[1, 2, 3, 11]))])
    );

    // One that is not known makes the other so.
    marks.is_told(4, None, true);
    assert_eq!(marks.lets_go(&[(4, 3)], &[]), 0);
    assert_eq!(marks.lets_go(&[], &[3]), 1);
}

#[test]
fn only_the_lists_there_are_stay_once_it_is_known_which_those_are() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(2, Some(2), true);

    marks.with(|marks| marks.keeps_only(&ids(&[2, 5])));

    let marks = started(dir.path());
    let reached = marks.held().file.reached.clone();
    assert_eq!(reached, BTreeMap::from([(id(2), ids(&[2]))]));
    assert!(!marks.has(&id(1)));
}

#[test]
fn past_the_most_of_one_list_that_one_is_not_known_and_every_other_is() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(2, Some(2), true);
    marks.with(|marks| marks.reaches(&id(1), (100..99 + A_LIST_REACHES).map(id)));
    assert_eq!(marks.held().file.reached[&id(1)].len(), A_LIST_REACHES);

    marks.gives(&[1], 7);

    let lists: Vec<String> = marks.held().file.reached.keys().cloned().collect();
    assert_eq!(lists, [id(2)]);
}

#[test]
fn past_the_most_of_all_the_one_that_reached_the_most_is_not_known_and_a_full_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    {
        let mut held = marks.held();
        let some =
            |from: usize, many: usize| (from..from + many).map(id).collect::<BTreeSet<String>>();
        held.file.chats = some(100_000, MOST);
        held.file.begun_since = some(200_000, MOST);
        held.file.waiting = some(300_000, MOST);
        held.from_the_next = some(400_000, MOST);
        // Of as many as there are of all: one of 1,020, and each other of 1,000 or less.
        held.file.reached = BTreeMap::from([(id(1), some(1_000, 1_020))]);
        for at in 2..=8 {
            held.file.reached.insert(id(at), some(at * 1_000, 1_000));
        }
        held.file.reached.insert(id(9), some(9_000, 172));
        held.changes(true);
    }
    let of_all = |file: &File| file.reached.values().map(BTreeSet::len).sum::<usize>();
    assert_eq!(of_all(&marks.held().file), MOST_REACHED);
    marks.write();
    let full = read(dir.path()).expect("it is read").expect("it is there");
    assert_eq!(of_all(&full), MOST_REACHED);

    marks.is_told(10, Some(10), true);

    let file = read(dir.path()).expect("it is read").expect("it is there");
    assert_eq!(of_all(&file), MOST_REACHED + 1 - 1_020);
    assert!(!file.reached.contains_key(&id(1)));
}

/// Each window and each project changes the same marks, at any moment.
#[test]
fn many_that_change_the_lists_at_once_bring_back_nothing_another_took_off() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    for at in 0..4 {
        marks.is_told(at, Some(at), true);
        marks.is_told(at + 10, Some(at + 10), true);
    }

    std::thread::scope(|threads| {
        for at in 0..4 {
            let marks = &marks;
            threads.spawn(move || {
                for one in 0..5 {
                    marks.gives(&[at], 100 + at * 10 + one);
                }
            });
            threads.spawn(move || marks.lets_go(&[], &[at + 10]));
        }
    });

    // The disk has what each of them did, and the last one wrote.
    let marks = started(dir.path());
    let lists: Vec<String> = marks.held().file.reached.keys().cloned().collect();
    assert_eq!(lists, [0, 1, 2, 3].map(id));
    for at in 0..4 {
        assert_eq!(marks.held().file.reached[&id(at)].len(), 6, "{at}");
        assert!(marks.has(&id(at + 10)));
    }
}

#[test]
fn where_the_file_cannot_be_written_no_list_is_known_and_every_chat_counts_as_marked() {
    let dir = tempfile::tempdir().unwrap();
    let place = dir.path().join("remembered");
    let marks = started(&place);
    marks.is_told(1, Some(1), true);
    // A file stands where its folder was.
    std::fs::remove_dir_all(&place).unwrap();
    std::fs::write(&place, "").unwrap();

    marks.gives(&[1], 2);

    assert!(marks.held().file.reached.is_empty());
    assert!(marks.has(&id(2)) && marks.has(&id(9)));
    assert_eq!(marks.lets_go(&[], &[1]), 1);
}

/// A stop leaves what one write left, whichever of the two files was written last.
#[test]
fn a_list_goes_from_the_file_in_the_write_that_marks_the_chats_it_reached() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.gives(&[1], 2);
    let on_disk = || read(dir.path()).unwrap().expect("it is there");
    assert_eq!(on_disk().reached[&id(1)], ids(&[1, 2]));

    marks.lets_go(&[], &[1]);

    let file = on_disk();
    assert!(file.reached.is_empty());
    assert_eq!(file.chats, ids(&[1, 2]));
    // The list is in its own file still, where that was not written since: it is not known, never whole.
    assert_eq!(started(dir.path()).lets_go(&[], &[1]), 1);
}

/// An app of before this keeps every mark and writes no list.
#[test]
fn a_file_an_older_app_wrote_after_this_one_has_every_mark_and_knows_no_list() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.marks(&id(5));
    marks.is_told(1, Some(1), true);
    let mut older: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join(FILE)).unwrap()).unwrap();
    let lists = older.as_object_mut().unwrap().remove("reached");
    assert!(lists.is_some());
    std::fs::write(dir.path().join(FILE), older.to_string()).unwrap();

    let marks = started(dir.path());

    assert!(marks.has(&id(5)) && !marks.has(&id(1)));
    assert_eq!(marks.lets_go(&[], &[1]), 1);
}

/// Words that are readied may be given to none.
#[test]
fn whether_words_would_give_anything_is_answered_with_nothing_changed() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    let would = |from: usize, is_whole: bool, to: usize| {
        let before = marks.held().file.clone();
        let would = marks.held().would_give(&[id(from)], is_whole, &id(to));
        assert_eq!(marks.held().file, before);
        would
    };

    assert!(would(1, true, 2));
    assert!(!would(5, true, 2), "nothing reached it");
    assert!(would(5, false, 2));
    marks.gives(&[1], 2);
    assert!(!would(1, true, 2), "it is kept already");
    marks.marks(&id(5));
    assert!(would(5, true, 6));
    marks.marks(&id(6));
    assert!(!would(5, true, 6));
}

/// The file is the app's own, so what another puts in its place is not taken for it.
#[cfg(unix)]
#[test]
fn a_link_in_the_files_place_is_neither_read_nor_written_through() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().join("elsewhere");
    let says = serde_json::json!({ "v": V, "chats": [id(1)] }).to_string();
    std::fs::write(&elsewhere, &says).unwrap();
    let folder = dir.path().join("remembered");
    std::fs::create_dir(&folder).unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.join(FILE)).unwrap();

    for start in 0..2 {
        let marks = started(&folder);
        assert!(
            marks.has(&id(2)),
            "start {start}: what it says is not known"
        );
        marks.marks(&id(3));
        assert!(marks.has(&id(3)), "start {start}");
        let kept = std::fs::read_to_string(&elsewhere).unwrap();
        assert_eq!(kept, says, "start {start}");
    }
}

/// A mark that could not be written is not forgotten by the next start.
#[cfg(unix)]
#[test]
fn a_write_that_fails_leaves_a_file_the_next_start_cannot_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let may_change = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(dir.path(), mode).unwrap();
    };
    let marks = started(dir.path());
    // Nothing new can be made in it, while the file there can still be changed.
    may_change(0o500);
    if std::fs::write(dir.path().join("probe"), "").is_ok() {
        // Root writes where it likes.
        may_change(0o700);
        return;
    }

    marks.marks(&id(1));

    assert!(marks.has(&id(2)), "all of now count as marked");
    may_change(0o700);
    let marks = started(dir.path());
    assert!(marks.has(&id(1)) && marks.has(&id(2)));
}
