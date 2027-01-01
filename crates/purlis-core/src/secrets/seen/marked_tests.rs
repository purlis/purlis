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
    fn lets_go(&self, merged: &[(usize, usize)], gone: &[usize]) {
        let merged: Vec<(String, String)> = merged
            .iter()
            .map(|(one, into)| (id(*one), id(*into)))
            .collect();
        let gone: Vec<String> = gone.iter().copied().map(id).collect();
        self.with(|marks| marks.lets_go(&merged, &gone));
    }

    /// The lists there are, are `lists`.
    fn keeps_only(&self, lists: &[usize]) {
        self.with(|marks| marks.keeps_only(&ids(lists)));
    }

    /// The chats that list `list` reached, and whether those are all of them.
    fn reached_by(&self, list: usize) -> Option<(BTreeSet<String>, bool)> {
        let marks = self.held();
        let mut every = marks.file.reached.iter();
        let one = every.find(|one| one.lists.contains(&id(list)))?;
        Some((one.chats.clone(), !one.in_doubt.contains(&id(list))))
    }

    /// Every list something is known of.
    fn lists(&self) -> BTreeSet<String> {
        let marks = self.held();
        let every = marks.file.reached.iter();
        every.flat_map(|one| one.lists.clone()).collect()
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
    let another = serde_json::json!({ "v": V_REFUSED_IN + 1, "chats": [] }).to_string();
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
    marks.lets_go(&[], &[5]);
    assert_eq!(marks.held().file.chats, ids(&[5, 6]));

    let marks = started(dir.path());
    marks.lets_go(&[], &[1]);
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

    marks.lets_go(&[], &[1, 2, 3]);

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

    marks.lets_go(&[], &[3]);
    assert!(!marks.has(&id(9)));
    marks.lets_go(&[], &[1]);
    assert!(marks.has(&id(9)));
}

#[test]
fn a_list_of_which_some_chat_is_not_known_marks_every_chat_there_is_and_none_that_begins_after() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    // One read by a chat with no id after one that has one, and another by such a chat alone.
    marks.is_told(1, Some(1), true);
    marks.is_told(1, None, false);
    marks.is_told(2, None, true);
    marks.is_told(3, Some(3), true);

    marks.lets_go(&[], &[3]);
    assert!(marks.has(&id(3)) && !marks.has(&id(1)) && !marks.has(&id(9)));
    marks.lets_go(&[], &[1]);

    marks.begins(&id(20));
    let marks = started(dir.path());
    for one in [1, 2, 9] {
        assert!(marks.has(&id(one)), "{one}");
    }
    assert!(!marks.has(&id(20)));
}

/// Whoever read one of them was there then, and is marked by now.
#[test]
fn what_is_not_known_of_the_lists_is_settled_once_for_all_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    for list in [1, 2, 3] {
        marks.is_told(list, None, true);
    }
    // Two of an app that kept no chats of them.
    marks.keeps_only(&[1, 2, 3, 98, 99]);
    marks.lets_go(&[], &[1]);
    marks.begins(&id(20));
    marks.begins(&id(21));

    // One of them passes on what it was given by a chat from before.
    assert!(marks.gives(&[9], 21));
    marks.lets_go(&[], &[2, 98]);
    marks.lets_go(&[], &[3, 99]);

    let marks = started(dir.path());
    assert!(!marks.has(&id(20)), "it is asked about no more");
    assert!(marks.has(&id(21)));
}

#[test]
fn another_process_than_the_app_marks_no_chat_by_a_list_it_does_not_know() {
    let marks = Kept::default();
    marks.is_told(1, None, true);
    marks.lets_go(&[], &[1, 2]);
    assert!(!marks.has_any());
}

/// 1 reached a chat that is open, 2 one that closed, and of 3 not every chat is known.
#[test]
fn a_list_goes_after_those_that_reached_no_open_chat_and_before_those_not_known() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(2, Some(2), true);
    marks.is_told(3, Some(3), true);
    marks.is_told(3, None, false);
    let goes = || [1, 2, 3, 4].map(|list| marks.held().goes(&id(list)));
    marks.held().open.extend(ids(&[1, 2, 3]));
    assert_eq!(
        goes(),
        [Goes::AfterThose, Goes::AfterThose, Goes::Last, Goes::Last]
    );

    marks.held().open.remove(&id(2));

    assert_eq!(
        goes(),
        [Goes::AfterThose, Goes::First, Goes::Last, Goes::Last]
    );
    assert!(Goes::First < Goes::AfterThose && Goes::AfterThose < Goes::Last);
}

/// Nothing brings such a chat back.
#[test]
fn a_mark_goes_with_the_last_record_of_its_chat_and_one_that_cannot_be_told_who_it_is_still_counts()
{
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.marks(&id(1));
    marks.marks(&id(2));
    marks.is_told(5, Some(3), true);
    marks.gives(&[3], 4);
    marks.held().open.insert(id(2));

    marks.with(|marks| marks.have_no_record(&ids(&[1, 2, 3, 9])));

    let marks = started(dir.path());
    assert!(!marks.has(&id(1)));
    assert!(marks.has(&id(2)), "it is open");
    assert_eq!(marks.reached_by(5), Some((ids(&[4]), true)));
    // One that goes on from the first can't be told what it goes on from.
    marks.with(|marks| marks.have_no_record(&ids(&[2])));
    let marks = started(dir.path());
    assert!(!marks.has(&id(2)) && marks.has_any());
    assert!(marks.with(|marks| marks.gives(&[id(1)], false, &id(7))));
}

/// A chat resumed from its session record then has the words of one no list names.
#[test]
fn a_list_that_reached_a_chat_with_no_record_says_that_some_chat_is_marked_as_it_goes() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.is_told(2, Some(2), true);
    marks.with(|marks| marks.have_no_record(&ids(&[1])));
    assert!(!marks.has_any(), "it is still masked");

    // It is kept as another, and the app starts again.
    marks.is_told(3, Some(3), true);
    marks.lets_go(&[(1, 3)], &[2]);
    marks.with(|marks| marks.file.chats.clear());
    let marks = started(dir.path());
    marks.lets_go(&[], &[3]);

    let marks = started(dir.path());
    assert!(marks.has_any());
    assert!(!marks.has(&id(1)) && !marks.has(&id(9)));
    assert!(marks.with(|marks| marks.gives(&[id(1)], false, &id(7))));
}

/// So no month of closed chats has every chat count as marked.
#[test]
fn marks_that_go_with_their_chats_never_fill_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    {
        let mut held = marks.held();
        for round in 0..4 {
            let some: Vec<usize> = (round * 3000..(round + 1) * 3000).collect();
            some.iter().for_each(|one| held.adds(id(*one)));
            held.have_no_record(&ids(&some));
        }
    }
    assert!(!marks.has(&id(99_999)));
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
    marks.lets_go(&[(1, 2), (2, 3)], &[]);
    assert_eq!(marks.lists(), ids(&[3]));
    assert_eq!(marks.reached_by(3), Some((ids(&[1, 2, 3, 11]), true)));

    // One of which some chat is not known makes the other so, and one nothing is known of does too.
    marks.is_told(4, None, true);
    marks.lets_go(&[(4, 3)], &[]);
    assert_eq!(marks.reached_by(3), Some((ids(&[1, 2, 3, 11]), false)));
    marks.is_told(5, Some(5), true);
    marks.lets_go(&[(77, 5)], &[]);
    assert_eq!(marks.reached_by(5), Some((ids(&[5]), false)));
    marks.is_told(6, Some(6), true);
    marks.lets_go(&[(6, 78)], &[]);
    assert_eq!(marks.reached_by(78), Some((ids(&[6]), false)));
}

/// What the last run alone had is masked no more.
#[test]
fn a_list_that_is_not_there_at_a_start_marks_the_chats_it_reached() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.gives(&[1], 11);
    marks.is_told(2, Some(2), true);

    marks.keeps_only(&[2, 5]);

    let marks = started(dir.path());
    assert_eq!(marks.held().file.chats, ids(&[1, 11]));
    assert_eq!(marks.reached_by(2), Some((ids(&[2]), true)));
    assert_eq!(marks.reached_by(5), Some((ids(&[]), false)));

    // Of one that goes so and is not known whole, neither is who may repeat it.
    marks.is_told(2, None, false);
    marks.keeps_only(&[5]);
    assert!(marks.has(&id(2)) && marks.has(&id(9)));
}

/// A month of one chat's tasks: each list reached that chat, and by it each task after.
#[test]
fn past_the_most_lists_that_reached_the_same_chats_share_them_and_none_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    let reached = |from: usize| (from..from + 200).map(id).collect::<BTreeSet<String>>();
    {
        let mut held = marks.held();
        for list in 0..50 {
            held.is_told(&id(list), Some(&id(1_000)), true);
            held.of_list(&id(list), false).chats.extend(reached(1_000));
            held.keeps_within_the_most();
        }
        // One that reached others.
        held.is_told(&id(60), Some(&id(5_000)), true);
    }

    let of_all = |marks: &Marks| {
        let every = marks.file.reached.iter();
        every.map(|one| one.chats.len()).sum::<usize>()
    };
    assert!(of_all(&marks.held()) <= MOST_REACHED);
    assert!(!marks.has_any());
    for list in 0..50 {
        assert_eq!(marks.reached_by(list), Some((reached(1_000), true)));
    }
    assert_eq!(marks.reached_by(60), Some((ids(&[5_000]), true)));

    // What one of them reaches, each that shares with it counts as having reached, and one goes by itself.
    marks.lets_go(&[], &[0]);
    assert_eq!(marks.held().file.chats, reached(1_000));
    assert!(!marks.has(&id(5_000)));
    assert_eq!(marks.lists().len(), 50);
}

#[test]
fn past_the_most_with_none_in_common_those_of_the_one_with_the_most_are_marked_and_a_full_file_is_read()
 {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    let some = |from: usize, many: usize| (from..from + many).map(id).collect::<BTreeSet<String>>();
    {
        let mut held = marks.held();
        held.file.chats = some(100_000, MOST - 1_020);
        held.file.begun_since = some(200_000, MOST);
        held.file.waiting = some(300_000, MOST);
        held.from_the_next = some(400_000, MOST);
        // Of as many as there are of all: one of 1,020, and each other of 1,000 or less.
        for (list, many) in [1_020, 1_000, 1_000, 1_000, 1_000, 1_000, 1_000, 1_000, 172]
            .into_iter()
            .enumerate()
        {
            held.of_list(&id(list), false).chats = some(list * 2_000 + 1_000, many);
        }
    }
    let of_all = |file: &File| {
        file.reached
            .iter()
            .map(|one| one.chats.len())
            .sum::<usize>()
    };
    assert_eq!(of_all(&marks.held().file), MOST_REACHED);
    marks.write();
    let full = read(dir.path()).expect("it is read").expect("it is there");
    assert_eq!(of_all(&full), MOST_REACHED);

    marks.is_told(10, Some(10), true);

    let file = read(dir.path()).expect("it is read").expect("it is there");
    assert_eq!(of_all(&file), MOST_REACHED + 1 - 1_020);
    assert!(!file.some_missing);
    assert!(some(1_000, 1_020).is_subset(&file.chats));
    // The list is still known: whoever its words reach after is marked by theirs.
    assert_eq!(marks.reached_by(0), Some((ids(&[]), true)));
    assert!(marks.gives(&[1_005], 7));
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
    assert_eq!(marks.lists(), ids(&[0, 1, 2, 3]));
    for at in 0..4 {
        let (reached, is_all) = marks.reached_by(at).expect("it is there");
        assert_eq!((reached.len(), is_all), (6, true), "{at}");
        assert!(marks.has(&id(at + 10)));
    }
}

#[test]
fn where_the_file_cannot_be_written_every_chat_counts_as_marked_and_what_a_list_reaches_after_is_kept()
 {
    let dir = tempfile::tempdir().unwrap();
    let place = dir.path().join("remembered");
    let marks = started(&place);
    marks.is_told(1, Some(1), true);
    // A file stands where its folder was.
    std::fs::remove_dir_all(&place).unwrap();
    std::fs::write(&place, "").unwrap();

    marks.gives(&[1], 2);

    assert!(marks.has(&id(2)) && marks.has(&id(9)));
    // It can be written again.
    std::fs::remove_file(&place).unwrap();
    marks.begins(&id(20));
    marks.begins(&id(21));
    marks.begins(&id(22));
    marks.is_told(1, Some(20), false);
    marks.gives(&[20], 21);
    marks.lets_go(&[], &[1]);
    let marks = started(&place);
    assert!(marks.has(&id(20)) && marks.has(&id(21)) && !marks.has(&id(22)));
}

/// A stop leaves what one write left, whichever of the two files was written last.
#[test]
fn a_list_goes_from_the_file_in_the_write_that_marks_the_chats_it_reached() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.is_told(1, Some(1), true);
    marks.gives(&[1], 2);
    let on_disk = || read(dir.path()).unwrap().expect("it is there");
    assert_eq!(on_disk().reached[0].chats, ids(&[1, 2]));

    marks.lets_go(&[], &[1]);

    let file = on_disk();
    assert!(file.reached.is_empty());
    assert_eq!(file.chats, ids(&[1, 2]));
    // The list is in its own file still, where that was not written since: it is not known, never whole.
    let marks = started(dir.path());
    marks.keeps_only(&[1]);
    assert_eq!(marks.reached_by(1), Some((ids(&[]), false)));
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
    marks.keeps_only(&[1]);
    assert!(!marks.has(&id(1)), "it is still masked");
    marks.lets_go(&[], &[1]);
    assert!(marks.has(&id(1)));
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

/// The person, at `at`.
fn a_person(at: u64) -> GoneOn {
    GoneOn {
        at,
        by: Some("sam".to_owned()),
    }
}

fn number(kept: &Kept) -> u64 {
    let marks = kept.held();
    marks.what_is_in_doubt().expect("some is in doubt").number
}

/// The app, as one of those there may be at once.
fn an_app(dir: &Path) -> Kept {
    let kept = Kept::default();
    kept.starts(Some(dir.to_path_buf()));
    kept
}

/// A folder of what the app remembers in one of its own, as the app has it.
fn a_folder() -> (tempfile::TempDir, PathBuf) {
    let above = tempfile::tempdir().unwrap();
    let dir = above.path().join("remembered");
    std::fs::create_dir(&dir).unwrap();
    (above, dir)
}

#[test]
fn a_project_whose_value_was_refused_is_known_after_a_restart_until_the_person_goes_on() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    assert_eq!(kept.held().what_is_in_doubt(), None);
    kept.with(|marks| marks.is_refused_in("one"));
    drop(kept);

    let kept = started(&dir);
    let in_doubt = kept.held().what_is_in_doubt().expect("it is kept");
    assert_eq!(in_doubt.projects, BTreeSet::from(["one".to_owned()]));
    assert!(!in_doubt.every_project && !in_doubt.chats);
    // No chat is kept from a phone by it.
    assert!(!kept.has(&id(1)));

    assert_eq!(kept.goes_on(Some(in_doubt.number), &a_person(5)), Ok(()));
    assert_eq!(kept.held().what_is_in_doubt(), None);
    drop(kept);
    let kept = started(&dir);
    assert_eq!(kept.held().what_is_in_doubt(), None);
    assert_eq!(kept.held().file.gone_on, [a_person(5)]);
}

#[test]
fn the_person_goes_on_and_a_chat_marked_by_its_id_stays_so() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.marks(&id(1));
    kept.with(Marks::some_are_missing);
    assert!(kept.has(&id(2)));
    // Which of them the press is for is known before it.
    kept.with(|marks| assert!(marks.has_by_id(&id(1)) && !marks.has_by_id(&id(2))));

    assert_eq!(kept.goes_on(Some(number(&kept)), &a_person(5)), Ok(()));

    assert!(!kept.has(&id(2)));
    assert!(kept.has(&id(1)));
    drop(kept);
    let kept = started(&dir);
    assert!(kept.has(&id(1)) && !kept.has(&id(2)));
}

#[test]
fn a_press_for_what_was_unknown_before_ends_nothing_that_became_so_since() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.with(Marks::some_are_missing);
    let shown = number(&kept);
    kept.with(|marks| marks.is_refused_in("one"));

    assert_eq!(
        kept.goes_on(Some(shown), &a_person(5)),
        Err(NotGoneOn::IsAnotherOne)
    );
    assert!(kept.has(&id(2)));
    assert_eq!(kept.goes_on(Some(number(&kept)), &a_person(6)), Ok(()));
    // Nothing is in doubt any more, so nothing is written of a press.
    assert_eq!(
        kept.goes_on(Some(shown), &a_person(7)),
        Err(NotGoneOn::IsAnotherOne)
    );
    assert_eq!(kept.held().file.gone_on, [a_person(6)]);
}

#[test]
fn a_file_that_cannot_be_read_leaves_every_project_in_doubt_too() {
    let (_above, dir) = a_folder();
    std::fs::write(dir.join(FILE), "no json").unwrap();

    let kept = started(&dir);

    let in_doubt = kept.held().what_is_in_doubt().expect("nothing is known");
    assert!(in_doubt.every_project && in_doubt.chats);
}

/// An app from before `refused_in` takes the file as another version's, and says so in what it writes.
#[test]
fn an_app_that_does_not_know_a_refused_project_reads_none_of_its_file() {
    let (_above, dir) = a_folder();
    let v = |dir: &Path| {
        let text = std::fs::read(dir.join(FILE)).unwrap();
        let file: serde_json::Value = serde_json::from_slice(&text).unwrap();
        file["v"].clone()
    };
    let kept = started(&dir);
    kept.marks(&id(1));
    assert_eq!(v(&dir), 1);
    kept.with(|marks| marks.is_refused_in("one"));
    assert_eq!(v(&dir), 2);
    assert_eq!(kept.goes_on(Some(number(&kept)), &a_person(5)), Ok(()));
    assert_eq!(v(&dir), 1);
}

/// Only where a file's rights hold for whoever runs this.
#[cfg(unix)]
#[test]
fn what_can_be_neither_written_nor_emptied_is_told_of_beside_its_folder() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.marks(&id(1));
    let may = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    may(&dir.join(FILE), 0o400);
    may(&dir, 0o500);
    if std::fs::write(dir.join("a-file"), "").is_ok() {
        may(&dir, 0o700);
        return;
    }

    kept.marks(&id(2));
    drop(kept);
    may(&dir, 0o700);
    may(&dir.join(FILE), 0o600);

    assert!(lost_in(&dir).exists());
    let kept = started(&dir);
    assert!(kept.has(&id(2)) && kept.has(&id(3)));
    // The file says so itself from now on.
    assert!(!lost_in(&dir).exists());
    drop(kept);
    assert!(started(&dir).has(&id(3)));
}

#[test]
fn an_app_that_finds_another_at_the_file_writes_nothing_and_knows_no_mark() {
    let (_above, dir) = a_folder();
    let first = an_app(&dir);
    first.marks(&id(1));
    let before = std::fs::read(dir.join(FILE)).unwrap();

    let second = an_app(&dir);

    assert!(second.has(&id(2)));
    second.marks(&id(3));
    assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), before);
    assert_eq!(
        second.goes_on(Some(number(&second)), &a_person(5)),
        Err(NotGoneOn::IsAnotherS)
    );
    assert!(second.has(&id(2)));
    // The first goes on as before.
    first.marks(&id(4));
    drop((first, second));
    let next = an_app(&dir);
    assert!(next.has(&id(4)) && !next.has(&id(3)));
}

#[test]
fn what_is_held_from_chats_is_the_file_beside_the_folder_the_app_remembers_in() {
    let data = Path::new("a-data-home");
    let beside = lost_in(&data.join(super::super::DIR));
    assert_eq!(beside, data.join(LOST_BESIDE));
}

/// 1 read the value of list 1, which every chat then counts as marked by. After the press the list is there
/// still, and nobody knows who read it.
#[test]
fn a_list_from_before_the_press_marks_every_chat_there_is_as_it_is_let_go_of() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.is_told(1, Some(1), true);
    kept.with(Marks::some_are_missing);
    assert_eq!(kept.goes_on(Some(number(&kept)), &a_person(5)), Ok(()));
    assert!(!kept.has(&id(1)));
    // One that came after the press is known whole, and marks its own alone.
    kept.is_told(2, Some(2), true);
    kept.lets_go(&[], &[2]);
    assert!(kept.has(&id(2)) && !kept.has(&id(1)));

    kept.lets_go(&[], &[1]);

    assert!(kept.has(&id(1)));
}

/// Of a press for a project alone each list is known as before.
#[test]
fn a_press_for_a_refused_project_leaves_each_list_known() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.is_told(1, Some(1), true);
    kept.with(|marks| marks.is_refused_in("one"));
    assert_eq!(kept.goes_on(Some(number(&kept)), &a_person(5)), Ok(()));

    kept.lets_go(&[], &[1]);

    assert!(kept.has(&id(1)) && !kept.has(&id(2)));
}

#[test]
fn nothing_is_shown_by_a_press_until_the_disk_has_it() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.with(Marks::some_are_missing);
    let shown = number(&kept);
    let slow = kept.writing.lock().unwrap();
    std::thread::scope(|scope| {
        let pressed = scope.spawn(|| kept.goes_on(Some(shown), &a_person(5)));
        let by = Instant::now() + Duration::from_secs(20);
        while kept.held().file.gone_on.is_empty() {
            assert!(Instant::now() < by, "the press is taken");
            std::thread::sleep(Duration::from_millis(5));
        }

        assert!(kept.has(&id(1)));

        drop(slow);
        assert_eq!(pressed.join().unwrap(), Ok(()));
    });
    assert!(!kept.has(&id(1)));
}

/// More becomes unknown as the press is on its way to the disk.
#[test]
fn a_press_ends_nothing_that_became_unknown_as_it_was_written() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    kept.with(Marks::some_are_missing);
    let shown = number(&kept);
    let slow = kept.writing.lock().unwrap();
    std::thread::scope(|scope| {
        let pressed = scope.spawn(|| kept.goes_on(Some(shown), &a_person(5)));
        let by = Instant::now() + Duration::from_secs(20);
        while kept.held().file.gone_on.is_empty() {
            assert!(Instant::now() < by, "the press is taken");
            std::thread::sleep(Duration::from_millis(5));
        }
        kept.held().is_refused_in("one");
        drop(slow);
        assert_eq!(pressed.join().unwrap(), Err(NotGoneOn::IsAnotherOne));
    });
    assert!(kept.has(&id(1)));
    drop(kept);
    // Nor is it kept that they went on.
    let kept = started(&dir);
    assert!(kept.held().file.gone_on.is_empty() && kept.has(&id(1)));
}

#[test]
fn a_press_that_can_not_be_written_shows_nothing() {
    let kept = starting(None);
    assert!(kept.has(&id(1)));

    let pressed = kept.goes_on(Some(number(&kept)), &a_person(5));

    assert_eq!(pressed, Err(NotGoneOn::NotWritten));
    assert!(kept.has(&id(1)));
}

/// A project that is named already, and one where every project is.
#[test]
fn a_press_ends_no_refusal_that_came_after_it_was_shown_whatever_was_named_already() {
    let (_above, dir) = a_folder();
    let kept = started(&dir);
    for refused in [&["one"][..], &[EVERY, "one"]] {
        for one in refused {
            kept.with(|marks| marks.is_refused_in(one));
        }
        let shown = number(&kept);
        kept.with(|marks| marks.is_refused_in("one"));

        let pressed = kept.goes_on(Some(shown), &a_person(5));

        assert_eq!(pressed, Err(NotGoneOn::IsAnotherOne));
        assert!(kept.held().what_is_in_doubt().is_some());
    }
}
