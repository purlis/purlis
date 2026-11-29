// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use super::*;

/// A project root with its state folder.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(purlis_core::plane::state_dir(dir.path())).unwrap();
    dir
}

/// A record over `root` whose chats 1 and 2 are `chat-one` and `chat-two`.
fn record(root: &Path) -> Record {
    Record::new(
        root.to_path_buf(),
        Arc::new(|session| match session {
            1 => Some("chat-one".to_owned()),
            2 => Some("chat-two".to_owned()),
            _ => None,
        }),
    )
}

fn push(session: u32, ask: u64, branch: &str) -> (u32, u64, String, String, String) {
    (
        session,
        ask,
        "CI-file push".to_owned(),
        "acme/app".to_owned(),
        branch.to_owned(),
    )
}

#[test]
fn a_restart_tells_each_chat_whose_ask_waited_that_it_was_lost_and_to_ask_again() {
    purlis_core::unsteered!();
    let dir = project();
    // The run before: three asks wait when purlis stops.
    let before = record(dir.path());
    assert!(
        before.told(|_| None).is_empty(),
        "nothing was left before it"
    );
    before.keep(&[push(1, 5, "t1"), push(1, 6, "t6"), push(2, 7, "t3")]);
    drop(before);

    // The next launch: the chats are put back under new numbers, and chat-two is not back.
    let after = record(dir.path());
    let told = after.told(|id| (id == "chat-one").then_some(41));
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told.iter().all(|(session, _)| *session == 41));
    let line = told[0].1.outcome().line();
    assert!(
        line.contains("CI-file push of `t1` in `acme/app` (Ask 5)"),
        "{line}"
    );
    assert!(line.contains("Lost when purlis restarted"), "{line}");
    assert!(line.contains("push the branch again"), "{line}");
    // Told once: the record is emptied, and a third launch tells nothing.
    assert!(!path_of(dir.path()).exists());
    assert!(record(dir.path()).told(|_| Some(1)).is_empty());
}

#[test]
fn the_record_is_not_written_before_the_launch_has_told_the_last_runs_asks() {
    purlis_core::unsteered!();
    let dir = project();
    let before = record(dir.path());
    before.told(|_| None);
    before.keep(&[push(1, 5, "t1")]);
    // The next launch lists its asks (none yet) before its chats are put back: the last run's
    // record stays until it is told.
    let after = record(dir.path());
    after.keep(&[]);
    assert!(
        path_of(dir.path()).exists(),
        "the last run's record is kept"
    );
    assert_eq!(after.told(|_| Some(9)).len(), 1);
}

#[test]
fn an_ask_answered_or_gone_leaves_the_record_and_none_waiting_removes_it() {
    purlis_core::unsteered!();
    let dir = project();
    let one = record(dir.path());
    one.told(|_| None);
    one.keep(&[push(1, 5, "t1"), push(2, 7, "t3")]);
    one.keep(&[push(2, 7, "t3")]);
    let left = take(dir.path());
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].chat, "chat-two");
    one.keep(&[push(2, 7, "t3")]);
    one.keep(&[]);
    assert!(!path_of(dir.path()).exists());
}

#[test]
fn a_chat_with_no_lasting_id_is_left_out_and_a_record_that_does_not_read_names_none() {
    purlis_core::unsteered!();
    let dir = project();
    let one = record(dir.path());
    one.told(|_| None);
    one.keep(&[push(3, 5, "t1")]);
    assert!(
        !path_of(dir.path()).exists(),
        "nothing could name chat 3 later"
    );
    std::fs::write(path_of(dir.path()), b"{ not json").unwrap();
    assert!(record(dir.path()).told(|_| Some(1)).is_empty());
}

#[test]
fn a_second_put_back_in_the_same_run_tells_nothing_of_the_asks_that_wait_now() {
    purlis_core::unsteered!();
    let dir = project();
    let one = record(dir.path());
    one.told(|_| None);
    // An ask raised in this run, which waits.
    one.keep(&[push(1, 5, "t1")]);
    // A put back retried in the same run (`PutBack::Unread`) runs the reopen again: the ask
    // that waits now is not lost, and is not told so.
    assert!(one.told(|_| Some(1)).is_empty());
    assert!(path_of(dir.path()).exists(), "it is still recorded");
}
