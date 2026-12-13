// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The turn on a workspace's changes is taken where no chat can hold it** (#9518): purlis's
//! writers of a record and of a log line, and the delete of a start's untouched change, take
//! turns on a lock file beside the start's notes in purlis's data home, never on `changes/`,
//! which a chat can open and keep locked. A writer that can't reach that file, a sandboxed
//! chat's own `purlis change`, takes its turn on `changes/` instead, as the delete does too.

use crate::support;

use std::fs::File;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use purlis_core::change::{Member, Record, landing, started, store};

const WHEN: &str = "2026-12-12T10:00:00Z";

/// Long enough for a thread that nothing holds back to have written, and far below the wait
/// for a lock.
const A_MOMENT: Duration = Duration::from_millis(400);

/// Past the wait for a lock, for what is expected to end.
const ENDS: Duration = Duration::from_secs(30);

/// Well below the 5 s a writer waits for a lock: a write that waited out a lock's whole wait
/// takes longer.
const PROMPTLY: Duration = Duration::from_secs(2);

fn record(slug: &str, repo: &str) -> Record {
    let mut record = Record::new(slug, "Fix it", "Fixture", "2026-12-12T10:00:00+00:00");
    record.members.push(Member {
        repo: repo.to_owned(),
        branch: slug.to_owned(),
        needs: Vec::new(),
    });
    record
}

/// The change `slug` as a start writes one, and the file its note is in.
fn started(f: &support::Fixture, slug: &str) -> PathBuf {
    store::write(&f.plane, &f.ws, &record(slug, &f.repo)).unwrap();
    let now = WHEN.parse().unwrap();
    started::record(&f.plane, &f.ws, slug, &f.repo, slug, now).unwrap()
}

fn landed(f: &support::Fixture, slug: &str) -> Option<PathBuf> {
    let landing = landing::Landing::new(slug, &f.repo, 7, "h", "m", WHEN.parse().unwrap());
    landing::append(&f.plane, &f.ws, "desk", &landing)
}

/// `path`, opened and locked as any program of the person's could, until it is dropped.
fn kept_locked(path: &Path) -> File {
    let held = File::open(path).unwrap();
    held.lock().unwrap();
    held
}

/// `act` on a thread of its own, and where its answer arrives.
fn meanwhile<T: Send + 'static>(act: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (said, answer) = mpsc::channel();
    std::thread::spawn(move || said.send(act()));
    answer
}

#[test]
fn a_chat_that_keeps_changes_locked_holds_up_no_write() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    started(&f, "lane");
    let _the_chats = kept_locked(&store::dir(&f.plane, &f.ws));

    store::write(&f.plane, &f.ws, &record("other", &f.repo)).expect("the record is written");
    assert!(landed(&f, "other").is_some(), "the landing is logged");
}

#[test]
fn a_writer_and_the_delete_of_a_starts_change_wait_for_one_turn() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let lock = started(&f, "lane").with_extension("lock");
    assert_eq!(
        std::fs::metadata(&lock).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let turn = kept_locked(&lock);

    let (plane, ws, repo) = (f.plane.clone(), f.ws.clone(), f.repo.clone());
    let let_go = meanwhile(move || started::let_go(&plane, &ws, &repo, "lane"));
    assert!(let_go.recv_timeout(A_MOMENT).is_err(), "the delete waits");
    assert!(store::exists(&f.plane, &f.ws, "lane"));
    drop(turn);
    let gone = let_go.recv_timeout(ENDS).unwrap().unwrap();
    assert!(gone.is_some(), "the turn over, the untouched change goes");

    let turn = kept_locked(&lock);
    let (plane, ws, other) = (f.plane.clone(), f.ws.clone(), record("other", &f.repo));
    let written = meanwhile(move || store::write(&plane, &ws, &other).map_err(|e| e.to_string()));
    assert!(written.recv_timeout(A_MOMENT).is_err(), "the write waits");
    assert!(!store::exists(&f.plane, &f.ws, "other"));
    drop(turn);
    written.recv_timeout(ENDS).unwrap().unwrap();
}

/// A sandboxed chat's `purlis change create` can't open the lock file. It still writes, in
/// turn on `changes/`, which the delete takes as well: neither goes in the other's middle.
#[test]
fn a_writer_out_of_the_locks_reach_takes_its_turn_on_changes() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let note = started(&f, "lane");

    // The delete waits for a writer that has only `changes/`.
    let writer = kept_locked(&store::dir(&f.plane, &f.ws));
    let (plane, ws, repo) = (f.plane.clone(), f.ws.clone(), f.repo.clone());
    let let_go = meanwhile(move || started::let_go(&plane, &ws, &repo, "lane"));
    assert!(let_go.recv_timeout(A_MOMENT).is_err(), "the delete waits");
    drop(writer);
    assert!(let_go.recv_timeout(ENDS).unwrap().unwrap().is_some());

    // The folder of the lock out of reach: something no folder can be opened or made at.
    let folder = note.parent().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
    std::fs::write(folder, "").unwrap();
    store::write(&f.plane, &f.ws, &record("other", &f.repo)).expect("it still writes");
    let answer = started::let_go(&f.plane, &f.ws, &f.repo, "other");
    assert!(answer.is_err(), "the notes out of reach: {answer:?}");
    assert!(
        store::exists(&f.plane, &f.ws, "other"),
        "the change is kept"
    );
    let delete = kept_locked(&store::dir(&f.plane, &f.ws));
    let (plane, ws, third) = (f.plane.clone(), f.ws.clone(), record("third", &f.repo));
    let written = meanwhile(move || store::write(&plane, &ws, &third).map_err(|e| e.to_string()));
    assert!(written.recv_timeout(A_MOMENT).is_err(), "the write waits");
    drop(delete);
    written.recv_timeout(ENDS).unwrap().unwrap();
}

/// A chat keeping `changes/` locked holds up the delete of a start's change, which then
/// keeps it, but never through the delete purlis's writers: the delete waits on `changes/`
/// before it takes the turn, never with the turn held.
#[test]
fn a_delete_waiting_on_changes_holds_up_no_write() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    started(&f, "lane");
    let the_chats = kept_locked(&store::dir(&f.plane, &f.ws));
    let (plane, ws, repo) = (f.plane.clone(), f.ws.clone(), f.repo.clone());
    let let_go = meanwhile(move || started::let_go(&plane, &ws, &repo, "lane"));
    assert!(let_go.recv_timeout(A_MOMENT).is_err(), "the delete waits");

    let (plane, ws, other) = (f.plane.clone(), f.ws.clone(), record("other", &f.repo));
    let written = meanwhile(move || store::write(&plane, &ws, &other).map_err(|e| e.to_string()));
    let answer = written.recv_timeout(PROMPTLY);

    assert!(
        matches!(answer, Ok(Ok(_))),
        "the write is held up by the delete: {answer:?}"
    );
    let gone = let_go.recv_timeout(ENDS).unwrap();
    drop(the_chats);
    assert!(gone.is_err(), "the delete gives up: {gone:?}");
    assert!(store::exists(&f.plane, &f.ws, "lane"), "the change is kept");
}

/// A lock file that can't be opened (EACCES) where the notes still read: a writer takes its
/// turn on `changes/`, and the delete is refused, keeping the change.
#[test]
fn a_lock_file_that_cannot_be_opened_keeps_a_starts_change() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let lock = started(&f, "lane").with_extension("lock");
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o000)).unwrap();

    store::write(&f.plane, &f.ws, &record("other", &f.repo)).expect("it still writes");
    let answer = started::let_go(&f.plane, &f.ws, &f.repo, "lane");
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(answer.is_err(), "{answer:?}");
    assert!(store::exists(&f.plane, &f.ws, "lane"), "the change is kept");
}

#[test]
fn a_link_or_a_folder_at_the_locks_name_is_refused_and_never_followed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let lock = started(&f, "lane").with_extension("lock");
    let elsewhere = f.plane.join("elsewhere");
    for odd in ["a link", "a folder"] {
        let _ = std::fs::remove_file(&lock);
        if odd == "a link" {
            std::os::unix::fs::symlink(&elsewhere, &lock).unwrap();
        } else {
            std::fs::create_dir(&lock).unwrap();
        }
        let refused = store::write(&f.plane, &f.ws, &record("other", &f.repo))
            .expect_err(odd)
            .to_string();
        assert!(refused.contains("is not a plain file"), "{odd}: {refused}");
        assert!(started::let_go(&f.plane, &f.ws, &f.repo, "lane").is_err());
    }
    assert!(!elsewhere.exists(), "nothing was made through the link");
    assert!(store::exists(&f.plane, &f.ws, "lane"));
    assert!(!store::exists(&f.plane, &f.ws, "other"));
}

/// Any entry named as a log that is not a plain file with one name may hold, or hide, a line
/// naming the change: it is an error, so the change is kept, never read as naming nothing.
#[test]
fn a_starts_change_is_kept_while_an_entry_named_as_a_log_is_no_plain_file() {
    purlis_core::unsteered!();
    for below in ["log", "log/pending"] {
        for odd in ["a link", "a hard link", "a FIFO", "a folder"] {
            let f = support::plane_with_clone("api");
            started(&f, "lane");
            let folder = store::dir(&f.plane, &f.ws).join(below);
            std::fs::create_dir_all(&folder).unwrap();
            let outside = f.plane.join("outside.txt");
            std::fs::write(&outside, "{\"change\":\"another\"}\n").unwrap();
            let log = folder.join("desk.jsonl");
            match odd {
                "a link" => std::os::unix::fs::symlink(&outside, &log).unwrap(),
                "a hard link" => std::fs::hard_link(&outside, &log).unwrap(),
                "a folder" => std::fs::create_dir(&log).unwrap(),
                _ => {
                    let made = purlis_core::forklock::status(
                        std::process::Command::new("mkfifo").arg(&log),
                    );
                    assert!(made.unwrap().success());
                }
            }

            let answer = started::let_go(&f.plane, &f.ws, &f.repo, "lane");

            assert!(answer.is_err(), "{odd} in {below}: {answer:?}");
            assert!(
                store::exists(&f.plane, &f.ws, "lane"),
                "{odd} in {below}: the change is kept"
            );
        }
    }
}

/// The notes and the lock are in the very folder the sandbox holds from every chat
/// ([`started::root`]), in a data home the environment names.
#[test]
fn the_notes_and_the_lock_are_in_the_folder_the_sandbox_holds() {
    purlis_core::unsteered!();
    let data = tempfile::tempdir().unwrap();
    purlis_core::testrun::rerun_steered(
        &["a_chat_cannot_hold_the_change_stores_turn::in_a_named_data_home"],
        &[("PURLIS_DATA_HOME", data.path().as_os_str())],
    );
}

/// The child of [`the_notes_and_the_lock_are_in_the_folder_the_sandbox_holds`]; in any other
/// run no data home is named, and it does nothing.
#[test]
fn in_a_named_data_home() {
    purlis_core::unsteered!();
    let Some(data) = purlis_core::envvar::var_os("PURLIS_DATA_HOME") else {
        return;
    };
    let f = support::plane_with_clone("api");
    let note = started(&f, "lane");
    let held = started::root(&purlis_core::sandbox::Machine::this()).expect("a data home");
    assert!(held.starts_with(&data), "{}", held.display());
    assert_eq!(note.parent(), Some(held.as_path()));
    assert!(note.with_extension("lock").is_file());
}
