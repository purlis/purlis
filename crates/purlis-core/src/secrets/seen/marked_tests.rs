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

    /// The words of `from` are given to `to`, as a kept value is `of` those chats.
    fn gives(&self, from: &[usize], to: usize, of: &[usize]) -> bool {
        let from: Vec<String> = from.iter().copied().map(id).collect();
        self.with(|marks| marks.gives(&from, true, Some(&id(to)), Some(&ids(of))))
    }

    /// The value of the chats `of` is let go of, and one of the chats `kept` stays.
    fn lets_go(&self, of: &[usize], kept: &[usize]) -> bool {
        self.with(|marks| marks.lets_go(&ids(of), Some(&ids(kept))))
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
fn the_words_of_a_chat_that_no_kept_value_is_of_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    // Removed, so one written again is seen, whatever it says.
    std::fs::remove_file(dir.path().join(FILE)).unwrap();

    marks.gives(&[1], 2, &[]);
    marks.gives(&[1], 2, &[7]);
    marks.with(|marks| marks.gives(&[id(1)], true, None, Some(&ids(&[7]))));
    marks.lets_go(&[], &[]);

    assert!(!dir.path().join(FILE).exists());
    marks.gives(&[7], 2, &[7]);
    assert!(dir.path().join(FILE).exists());
}

/// 1 read the value and its words went to 2, whose words went to 3. 2 is closed since, which nothing is
/// told of here: what it was given is kept as long as the value is.
#[test]
fn a_value_let_go_of_marks_each_chat_its_words_reached_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.gives(&[1], 2, &[1, 5]);
    marks.gives(&[2], 3, &[1, 5]);
    marks.gives(&[5], 6, &[1, 5]);

    // The value of 5 goes first, and what leads from 1 stays.
    let marks = started(dir.path());
    assert!(marks.lets_go(&[5], &[1]));
    assert_eq!(marks.held().file.chats, ids(&[5, 6]));

    let marks = started(dir.path());
    assert!(marks.lets_go(&[1], &[]));
    let marks = started(dir.path());
    assert_eq!(marks.held().file.chats, ids(&[1, 2, 3, 5, 6]));
    assert!(marks.held().file.given.is_empty(), "nothing kept leads on");
    assert!(!marks.has(&id(4)));
}

#[test]
fn words_are_kept_of_each_chat_their_own_goes_on_from_and_are_on_the_disk_at_once() {
    let dir = tempfile::tempdir().unwrap();
    started(dir.path()).gives(&[2, 1], 3, &[1]);

    // Not written again as the app ends: it is stopped here.
    let marks = started(dir.path());
    std::fs::remove_file(dir.path().join(FILE)).unwrap();
    marks.gives(&[2, 1], 3, &[1]);
    assert!(!dir.path().join(FILE).exists(), "it is kept already");
    assert!(marks.lets_go(&[1], &[]));
    assert!(marks.has(&id(3)));
}

/// The value was let go of as its words were on their way.
#[test]
fn words_of_a_chat_that_is_marked_by_now_mark_the_one_they_are_given_to() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    assert!(marks.lets_go(&[1], &[]));

    assert!(marks.gives(&[1], 2, &[]));
    // So do those of one it is not known what it goes on from.
    assert!(marks.with(|marks| marks.gives(&[], false, Some(&id(3)), Some(&ids(&[])))));

    let marks = started(dir.path());
    assert_eq!(marks.held().file.chats, ids(&[1, 2, 3]));
}

/// The file of what is kept is read some time after the start.
#[test]
fn until_it_is_known_what_is_kept_every_word_is_kept_and_none_goes() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    marks.gives(&[1], 2, &[1]);
    marks.with(|marks| marks.gives(&[id(2)], true, Some(&id(3)), None));
    marks.with(|marks| marks.gives(&[id(8)], true, Some(&id(9)), None));
    assert!(marks.with(|marks| marks.lets_go(&ids(&[5]), None)));
    assert_eq!(marks.held().file.given.len(), 3);

    // Known now: what leads on from none of it goes.
    marks.lets_go(&[], &[1]);

    assert_eq!(marks.held().file.given.len(), 2);
    assert!(marks.lets_go(&[1], &[]));
    assert_eq!(marks.held().file.chats, ids(&[1, 2, 3, 5]));
}

#[test]
fn where_it_is_not_known_who_had_the_words_nor_is_it_as_the_value_is_let_go_of() {
    // To a chat with no id yet, and of one it is not known what it goes on from.
    for (is_whole, to) in [(true, None), (false, Some(id(2)))] {
        let dir = tempfile::tempdir().unwrap();
        started(dir.path())
            .with(|marks| marks.gives(&[id(1)], is_whole, to.as_deref(), Some(&ids(&[1]))));
        let marks = started(dir.path());
        assert!(!marks.lets_go(&[1], &[]), "{is_whole} {to:?}");
        assert!(marks.has(&id(1)));
        // Nothing is kept by now, so there is nothing to know of it.
        marks.gives(&[4], 5, &[4]);
        assert!(marks.lets_go(&[4], &[]), "{is_whole} {to:?}");
    }
    // Of a value it is not known who read it.
    let dir = tempfile::tempdir().unwrap();
    assert!(!started(dir.path()).lets_go(&[], &[1]));
    // By an app that kept none of this.
    let older = serde_json::json!({ "v": V, "chats": [id(4)] }).to_string();
    std::fs::write(dir.path().join(FILE), older).unwrap();
    assert!(!started(dir.path()).lets_go(&[1], &[]));
    // By a file that could not be read.
    std::fs::write(dir.path().join(FILE), "{").unwrap();
    assert!(!started(dir.path()).lets_go(&[1], &[]));
}

#[test]
fn past_the_most_given_not_all_is_known_and_a_full_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let marks = started(dir.path());
    {
        let mut held = marks.held();
        let some = |from: usize| (from..from + MOST).map(id).collect::<BTreeSet<String>>();
        held.file.chats = some(100_000);
        held.file.begun_since = some(200_000);
        held.file.waiting = some(300_000);
        held.from_the_next = some(400_000);
        held.file.given = (0..MOST_GIVEN).map(|at| (id(at), ids(&[at + 1]))).collect();
        held.changes(true);
    }
    marks.gives(&[0], 1, &[0]);
    let full = read(dir.path()).expect("it is read").expect("it is there");
    assert_eq!(full.given.len(), MOST_GIVEN);
    assert!(full.all_given);

    marks.gives(&[1], 7, &[0]);

    let file = read(dir.path()).expect("it is read").expect("it is there");
    assert!(!file.all_given);
    assert!(file.given.values().map(BTreeSet::len).sum::<usize>() <= MOST_GIVEN);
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
