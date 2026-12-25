// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::path::PathBuf;

/// A project folder, a repository standing in for the remote, and a clone of it whose
/// remote-tracking branch has a reflog.
fn a_clone() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let (root, upstream, clone) = (base.join("plane"), base.join("up"), base.join("clone"));
    for folder in [&root, &upstream] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // In the repository's own config: CI runners have no git identity.
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["commit", "-q", "--allow-empty", "-m", "one"],
    ] {
        let ran = crate::testgit::run(&upstream, args);
        assert!(ran.ok(), "{args:?}: {}", ran.err);
    }
    let from = upstream.display().to_string();
    let to = clone.display().to_string();
    for (dir, args) in [
        (&base, &["clone", "-q", from.as_str(), to.as_str()][..]),
        (&upstream, &["commit", "-q", "--allow-empty", "-m", "two"]),
    ] {
        let ran = crate::testgit::run(dir, args);
        assert!(ran.ok(), "{args:?}: {}", ran.err);
    }
    (dir, root, upstream, clone)
}

#[cfg(unix)]
#[test]
fn a_fetch_refuses_a_git_folder_whose_ref_records_are_links() {
    let (dir, root, _upstream, clone) = a_clone();
    let fixed = dir.path().join("fixed");
    std::fs::write(&fixed, "fixed\n").unwrap();
    let reflog = clone.join(".git/logs/refs/remotes/origin/main");
    let _ = std::fs::remove_file(&reflog);
    std::fs::create_dir_all(reflog.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&fixed, &reflog).unwrap();

    let refused = fetch_remote(&root, &clone, "origin", None).unwrap_err();

    assert!(refused.contains("is a link"), "{refused}");
    assert_eq!(std::fs::read_to_string(&fixed).unwrap(), "fixed\n");
}

#[test]
fn a_fetch_with_plain_reflogs_moves_the_remote_tracking_branch() {
    let (_dir, root, upstream, clone) = a_clone();
    fetch_remote(&root, &clone, "origin", None).expect("fetched");
    let theirs = crate::testgit::run(&upstream, &["rev-parse", "--verify", "HEAD"]);
    let tracking = crate::testgit::run(
        &clone,
        &["rev-parse", "--verify", "refs/remotes/origin/main"],
    );
    assert!(
        theirs.ok() && tracking.ok(),
        "{} {}",
        theirs.err,
        tracking.err
    );
    assert_eq!(tracking.out.trim(), theirs.out.trim());
}

/// What a pulse wrote to its asker.
#[derive(Clone, Default)]
struct Written(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// #10494: whoever waits on a long fetch hears that it moves, and how far it has got.
#[test]
fn a_fetch_tells_its_asker_how_far_it_has_got() {
    let (_dir, root, _upstream, clone) = a_clone();
    let written = Written::default();
    let pulse = crate::hookwire::alive::Pulse::to(written.clone());

    crate::hookwire::alive::within(Some(&pulse), || fetch_remote(&root, &clone, "origin", None))
        .expect("fetched");

    let said = String::from_utf8(written.0.lock().unwrap().clone()).unwrap();
    let first = said.lines().next().expect("it said something");
    assert!(first.contains("Fetching from origin"), "{said}");
}

/// #10494: a fetch no longer ends for being slow, so one that has stopped moving has to end for
/// that, and say it.
#[cfg(unix)]
#[test]
fn a_fetch_that_has_stopped_moving_is_ended_and_says_it_stalled() {
    let (_dir, root, upstream, clone) = a_clone();
    // `upload-pack` waits for ever on a FIFO where its refs are.
    let refs = upstream.join(".git/packed-refs");
    let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(&refs)).unwrap();
    assert!(made.success());
    let patience = Patience {
        silent: std::time::Duration::from_millis(400),
        ..FETCHING
    };

    let stalled = fetch_remote_within(&root, &clone, "origin", None, patience).unwrap_err();

    assert!(stalled.contains("was silent for"), "{stalled}");
}

/// #10494: git's progress comes before what it says went wrong, and is not why.
#[test]
fn what_went_wrong_with_a_fetch_is_not_its_progress() {
    let said = "remote: Enumerating objects: 9, done.\n\
                remote: Counting objects:  50% (1/2)\rremote: Counting objects: 100% (2/2), done.\n\
                Receiving objects:  11% (1/9), 2.00 MiB | 1.00 MiB/s\r\
                fatal: early EOF\nfatal: fetch-pack: invalid index-pack output\n";
    assert_eq!(why_it_failed(said), "fatal: early EOF");
    let stalled = "git was silent for 120 s and was stopped\nReceiving objects:  11% (1/9)\r";
    assert_eq!(
        why_it_failed(stalled),
        "git was silent for 120 s and was stopped"
    );
    assert_eq!(why_it_failed(""), "");
}
