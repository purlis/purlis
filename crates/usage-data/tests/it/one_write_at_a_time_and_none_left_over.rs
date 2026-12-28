// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Two processes may hold one folder, and either may die in the middle of a write (#10806): one
//! writes at a time, by what the other left, and no half-written copy of the ID stays.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use purlis_usage_data::recording::Recording;
use purlis_usage_data::{FILE, LOCK_FILE, SENT_FILE, Sends, Terms};

use crate::support::{ANSWERED, Rig, TERMS, at, days, hours, minutes};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

/// Runs `meanwhile` as the process that holds the lock, while this one records a fact, and answers
/// whether the fact was kept.
fn recorded_while_another_holds_the_lock(rig: &Rig, meanwhile: impl FnOnce()) -> bool {
    let lock = std::fs::File::options()
        .write(true)
        .open(rig.dir().join(LOCK_FILE))
        .unwrap();
    lock.lock().unwrap();
    let device = rig.device();
    let (tell, told) = channel();
    std::thread::scope(|threads| {
        threads.spawn(move || tell.send(device.record(ANSWERED, at(DAY_ONE)).unwrap()));
        let early = told.recv_timeout(Duration::from_millis(400));
        meanwhile();
        lock.unlock().unwrap();
        assert_eq!(
            early,
            Err(RecvTimeoutError::Timeout),
            "it did not wait for the lock"
        );
        told.recv_timeout(Duration::from_secs(30))
            .expect("it went on")
    })
}

#[test]
fn a_write_waits_for_another_process_to_finish_its_own() {
    let rig = Rig::new();
    rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
    assert!(recorded_while_another_holds_the_lock(&rig, || {}));
}

#[test]
fn the_answer_another_process_writes_meanwhile_is_the_one_a_fact_meets() {
    // A no, and a yes to another notice, which leaves an ID there.
    for yes in [false, true] {
        let (rig, mut other) = (Rig::new(), Rig::new());
        rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
        other.recording = Arc::new(Recording::new(Terms { notice: 2, ..TERMS }));
        if yes {
            other.device().say_yes(&[], at(DAY_ONE)).unwrap();
        } else {
            other.device().say_no(at(DAY_ONE)).unwrap();
        }
        let theirs = std::fs::read(other.dir().join(FILE)).unwrap();
        let kept = recorded_while_another_holds_the_lock(&rig, || {
            std::fs::write(rig.dir().join(FILE), &theirs).unwrap();
        });
        assert!(!kept, "yes: {yes}");
        assert_eq!(std::fs::read(rig.dir().join(FILE)).unwrap(), theirs);
    }
}

/// What a write leaves that is interrupted before its rename. `kept::tests` holds the name to the
/// one a write really uses.
fn left_by_an_interrupted_write(rig: &Rig) -> PathBuf {
    let left = rig.dir().join(".unfinished-abc123");
    std::fs::write(&left, "{\"id\":\"half\"}").unwrap();
    left
}

#[test]
fn what_an_interrupted_write_left_is_removed_whatever_the_answer_is() {
    let rig = Rig::new();
    let left = left_by_an_interrupted_write(&rig);
    rig.device().send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    assert!(!left.exists(), "by a look, with no answer");
    let left = left_by_an_interrupted_write(&rig);
    rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
    assert!(!left.exists(), "by a yes");
    let left = left_by_an_interrupted_write(&rig);
    rig.device().say_no(at(DAY_ONE)).unwrap();
    assert!(!left.exists(), "by a no");
}

#[test]
fn a_sent_list_that_outlived_a_no_is_deleted_at_the_next_look() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_no(at(DAY_ONE)).unwrap();
    // purlis died between keeping the no and deleting the list.
    std::fs::write(rig.dir().join(SENT_FILE), "{\"version\":1,\"sent\":[]}").unwrap();
    device.send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    assert!(!rig.dir().join(SENT_FILE).exists());
}

#[test]
fn a_send_that_could_not_be_listed_does_not_leave_and_is_not_tried_again_that_day() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    // A folder where the list should be: it cannot be written.
    std::fs::create_dir(rig.dir().join(SENT_FILE)).unwrap();
    let due = at(DAY_ONE) + minutes(10);
    assert!(device.send_due(&*rig.recording, due).is_err());
    std::fs::remove_dir(rig.dir().join(SENT_FILE)).unwrap();

    assert_eq!(rig.run(&device, due, hours(14)), 0);
    assert_eq!(rig.run(&device, due + hours(14), days(2)), 1);
    let standing = device.standing(due + days(2)).unwrap();
    assert_eq!(standing.sent.len(), 1, "only what left is listed");
}

#[test]
fn a_no_whose_sent_list_will_not_go_answers_the_ids_and_says_so() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let id = device.standing(at(DAY_ONE)).unwrap().id.unwrap();
    std::fs::create_dir(rig.dir().join(SENT_FILE)).unwrap();
    let deleted = device.say_no(at(DAY_ONE)).unwrap();
    assert_eq!(deleted.ids, [id]);
    assert!(deleted.sent_list_left.is_some(), "it is still there");
    assert_eq!(device.standing(at(DAY_ONE)).unwrap().sends, Sends::SaidNo);
}

#[cfg(unix)]
#[test]
fn a_file_the_disk_will_not_give_is_an_error_and_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(1)), 1);
    rig.forget_what_was_told();
    let next = at(DAY_ONE) + days(1);
    device.record(ANSWERED, next).unwrap();
    for file in [FILE, SENT_FILE] {
        let path = rig.dir().join(file);
        let was = std::fs::read(&path).unwrap();
        let mode = |mode| std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
        mode(0o000);
        if std::fs::read(&path).is_ok() {
            return; // Run as root, who is refused nothing.
        }
        let looked = device.send_due(&*rig.recording, next + minutes(10));
        let no = (file == FILE).then(|| device.say_no(next).is_err());
        mode(0o600);
        assert!(looked.is_err(), "{file}");
        assert_ne!(no, Some(false), "a no that would forget what was told");
        assert_eq!(std::fs::read(&path).unwrap(), was, "{file}");
    }
}

#[test]
fn a_sent_list_that_outlived_a_no_does_not_come_back_with_the_next_yes() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(1)), 1);
    let list = std::fs::read(rig.dir().join(SENT_FILE)).unwrap();
    device.say_no(at(DAY_ONE)).unwrap();

    // One that will not go refuses the yes.
    std::fs::create_dir(rig.dir().join(SENT_FILE)).unwrap();
    assert!(device.say_yes(&[], at(DAY_ONE)).is_err());
    assert_eq!(device.standing(at(DAY_ONE)).unwrap().sends, Sends::SaidNo);
    std::fs::remove_dir(rig.dir().join(SENT_FILE)).unwrap();

    std::fs::write(rig.dir().join(SENT_FILE), list).unwrap();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    assert_eq!(device.standing(at(DAY_ONE)).unwrap().sent, []);
}
