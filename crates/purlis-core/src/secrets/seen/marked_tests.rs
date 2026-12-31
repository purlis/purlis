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
