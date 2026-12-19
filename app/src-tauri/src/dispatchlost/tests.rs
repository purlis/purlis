// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use super::{Record, Waiting, path_of, take};

fn record(root: &std::path::Path) -> Record {
    Record::new(
        root.to_path_buf(),
        Arc::new(|session| (session < 100).then(|| format!("CHAT{session}"))),
    )
}

fn waiting(chat: &str, starting: bool) -> Waiting {
    Waiting {
        chat: chat.to_owned(),
        task: "check the queue".to_owned(),
        pool: Some("lab".to_owned()),
        starting,
    }
}

#[test]
fn what_waited_or_started_when_purlis_stopped_is_told_to_its_chat_once_it_is_open_again() {
    let dir = tempfile::tempdir().unwrap();
    let first = record(dir.path());
    assert!(first.told(|_| None).is_empty(), "nothing before");
    first.keep(&[
        (
            3,
            "check the queue".to_owned(),
            Some("lab".to_owned()),
            false,
        ),
        (
            4,
            "check the queue".to_owned(),
            Some("lab".to_owned()),
            true,
        ),
        // No lasting id: nothing could name it after a restart.
        (400, "lost for good".to_owned(), None, false),
    ]);
    assert!(path_of(dir.path()).exists());

    // The next run: chat 3 is open again under 13, chat 4 is not.
    let next = record(dir.path());
    let told = next.told(|id| (id == "CHAT3").then_some(13));
    assert_eq!(told, vec![(13, waiting("CHAT3", false))]);
    assert!(!path_of(dir.path()).exists(), "emptied once told");
    // Once a run: a put back retried tells nothing again.
    assert!(next.told(|_| Some(1)).is_empty());
}

#[test]
fn the_record_follows_what_waits_and_is_removed_once_none_does() {
    let dir = tempfile::tempdir().unwrap();
    let kept = record(dir.path());
    // Before the launch has told the last run's, nothing is written, so an empty first look
    // never erases them.
    kept.keep(&[(3, "check the queue".to_owned(), None, false)]);
    assert!(!path_of(dir.path()).exists());
    kept.told(|_| None);
    kept.keep(&[(3, "check the queue".to_owned(), None, true)]);
    assert_eq!(take(dir.path()).len(), 1);
    kept.keep(&[(3, "check the queue".to_owned(), None, false)]);
    kept.keep(&[]);
    assert!(!path_of(dir.path()).exists());
}

#[test]
fn a_record_too_large_or_unreadable_names_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_of(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "not json").unwrap();
    assert!(take(dir.path()).is_empty());
    std::fs::write(&path, vec![b' '; 2 * 1024 * 1024]).unwrap();
    assert!(take(dir.path()).is_empty());
}

#[test]
fn a_lost_dispatch_says_where_it_was_when_purlis_closed() {
    assert_eq!(
        waiting("CHAT3", false).said(),
        "it waited for the person's answer to start on pool lab"
    );
    assert_eq!(waiting("CHAT3", true).said(), "it was starting on pool lab");
    let nowhere = Waiting {
        pool: None,
        ..waiting("CHAT3", false)
    };
    assert_eq!(nowhere.said(), "it waited for the person's answer");
}

/// **The record is the user's alone** (#9928): written 0600 through a temp file of its own
/// beside it, as purlis's own state is, never left readable by another user.
#[cfg(unix)]
#[test]
fn the_record_is_written_for_the_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let kept = record(dir.path());
    kept.told(|_| None);
    kept.keep(&[(3, "check the queue".to_owned(), None, true)]);
    let mode = std::fs::metadata(path_of(dir.path()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(!path_of(dir.path()).with_extension("json.new").exists());
}
