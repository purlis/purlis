// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Recovering a root left part-way, against real git: two clones of one plane, a rebase cut off
//! between two picks, and what a chat wrote after it.

use std::path::{Path, PathBuf};

use super::*;
use crate::planegit::tests::twoclones::{Two, commit, read, run, write};

/// A step under way at a root, for as long as it is held: the marker is removed when it drops.
///
/// No step this build runs at a root is multi-step any more (#5855): a replay and a resolve are
/// made off to the side, and the root moves with one `reset --keep`. So nothing marks one; the
/// tests write the marker a build from before that left, which recovery still reads.
#[derive(Debug)]
struct Marked {
    path: PathBuf,
}

impl Drop for Marked {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Write the marker for `op` at `root`, going `onto` from `base`. `None` where the root is on
/// no branch or the marker could not be written: the step then runs unmarked, as it did before.
fn mark(root: &Path, op: Op, onto: &str, base: &str) -> Option<Marked> {
    let marker = Marker {
        op,
        branch: line_of(root, &["symbolic-ref", "-q", "HEAD"])?,
        orig_head: head(root)?,
        onto: onto.to_owned(),
        base: base.to_owned(),
        stop_head: None,
        result: None,
        pid: std::process::id(),
        rest: Default::default(),
    };
    let git_dir = git_dir_of(root);
    marker.write(&git_dir)?;
    Some(Marked {
        path: git_dir.join(MARKER),
    })
}

const INDEX: &str = "personas/steward/memory/MEMORY.md";

const SHARED: &str = "one\ntwo\nthree\nfour\nfive\n";

/// A plane with four commits of its own since the seed, and a commit of the remote's it has
/// fetched and not brought in.
fn ahead_and_behind() -> (Two, String) {
    let two = Two::new(&[
        ("shared.md", SHARED),
        ("old.md", "old\n"),
        ("gone-later.md", "a chat deletes this\n"),
        ("notes/kept.md", "kept\n"),
        (INDEX, "# Memory\n"),
    ]);
    let base = two.head();
    write(&two.mine, "mine-1.md", "one of mine\n");
    commit(&two.mine, "mine 1");
    write(
        &two.mine,
        "shared.md",
        &SHARED.replace("one\n", "one, mine\n"),
    );
    commit(&two.mine, "mine 2");
    write(&two.mine, "mine-3.md", "three of mine\n");
    std::fs::remove_file(two.mine.join("old.md")).unwrap();
    commit(&two.mine, "mine 3");
    write(&two.mine, "mine-4.md", "four of mine\n");
    commit(&two.mine, "mine 4");
    write(&two.theirs, "theirs.md", "the remote's\n");
    write(
        &two.theirs,
        "shared.md",
        &SHARED.replace("five\n", "five, theirs\n"),
    );
    two.land_theirs("theirs");
    (two, base)
}

/// `git rebase --onto origin/release <base>` stopped after its second pick, as a quit cuts one
/// off: the rebase's folder, a detached HEAD, and nothing to say it stopped for a person.
fn rebase_cut_off_after_two_picks(root: &Path, base: &str) {
    let out = crate::forklock::output(
        std::process::Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "sequence.editor=perl -pi -e 'print qq(break\\n) if $. == 3'",
                "rebase",
                "-q",
                "-i",
                "--onto",
                "refs/remotes/origin/release",
                base,
            ]),
    )
    .unwrap();
    assert!(
        root.join(".git/rebase-merge").is_dir(),
        "the rebase stopped part-way: {out:?}"
    );
}

/// What a chat wrote after the stop: a file of its own, a line of a file, and a file deleted.
fn a_chat_writes(root: &Path) {
    write(root, "chat.md", "a chat's words\n");
    let shared = read(root, "shared.md").replace("three\n", "three, a chat\n");
    write(root, "shared.md", &shared);
    std::fs::remove_file(root.join("gone-later.md")).unwrap();
}

fn tracked(root: &Path, file: &str) -> Option<String> {
    let done = crate::testgit::run(root, &["show", &format!("HEAD:{file}")]);
    done.ok().then_some(done.out)
}

#[test]
fn a_rebase_killed_part_way_with_chats_writing_since_is_recovered_with_nothing_lost() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    let remote = run(root, &["rev-parse", "refs/remotes/origin/release"]);
    // purlis marks the step before it starts it, and the quit kills it before the marker goes.
    let marked = mark(root, Op::Rebase, &remote, &base).expect("the marker");
    rebase_cut_off_after_two_picks(root, &base);
    std::mem::forget(marked);
    a_chat_writes(root);

    let got = recover(root, false);

    let Recovered::Recovered { commit, .. } = got else {
        panic!("not recovered: {got:?}");
    };
    let git_dir = root.join(".git");
    for left in ["rebase-merge", "rebase-apply", "MERGE_HEAD", MARKER] {
        assert!(!git_dir.join(left).exists(), "{left} is left behind");
    }
    assert_eq!(run(root, &["symbolic-ref", "HEAD"]), "refs/heads/release");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), commit);
    assert!(
        crate::testgit::run(root, &["merge-base", "--is-ancestor", &remote, "HEAD"]).ok(),
        "the remote's commits are in it"
    );
    // Every local commit's content, every chat write and the remote's, committed.
    for (file, text) in [
        ("mine-1.md", "one of mine\n"),
        ("mine-3.md", "three of mine\n"),
        ("mine-4.md", "four of mine\n"),
        ("theirs.md", "the remote's\n"),
        ("chat.md", "a chat's words\n"),
        (
            "shared.md",
            "one, mine\ntwo\nthree, a chat\nfour\nfive, theirs\n",
        ),
    ] {
        assert_eq!(tracked(root, file).as_deref(), Some(text), "{file}");
        assert_eq!(read(root, file), text, "{file} in the work tree");
    }
    // Deleted by a commit of its own the rebase never reached, and by the chat: neither back.
    for gone in ["old.md", "gone-later.md"] {
        assert_eq!(tracked(root, gone), None, "{gone} came back");
        assert!(!root.join(gone).exists(), "{gone} came back on disk");
    }
    assert_eq!(run(root, &["status", "--porcelain"]), "");
}

/// A line a save holds a file back for, made as the test runs.
fn secret() -> String {
    ["pass", "word: hunter", "2is\n"].concat()
}

/// Whether git's object store has what is in the file at `path` now.
fn is_stored(root: &Path, path: &str) -> bool {
    let id = run(root, &["hash-object", "--", path]);
    crate::testgit::run(root, &["cat-file", "-e", &id]).ok()
}

#[test]
fn what_a_save_holds_back_stays_out_of_a_recovery_and_the_rest_is_recovered() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    a_chat_writes(root);
    let memory = "personas/steward/memory/held.md";
    let allowlist = crate::scanallow::with_entry(None, "x.md", &crate::scanallow::fingerprint("x"));
    let held = [
        ("notes/new.md", secret()),
        ("notes/kept.md", format!("kept\n{}", secret())),
        (memory, format!("# Held\n{}", secret())),
        (crate::scanallow::NEW_FILE, allowlist),
    ];
    for (path, text) in &held {
        write(root, path, text);
    }
    // One of them staged by hand: a recovery reads what is on disk, and unstages it.
    run(root, &["add", "-N", "notes/new.md"]);
    let index = "# Memory\n- [Held](held.md)\n- [New](new.md)\n";
    write(root, INDEX, index);
    write(root, "personas/steward/memory/new.md", "# New\n");
    write(root, "skills.local.lock", "this machine's\n");

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Recovered { .. }), "{got:?}");
    for (path, text) in &held {
        assert!(&read(root, path) == text, "{path} on disk");
        assert!(!is_stored(root, path), "{path} is in git");
    }
    assert_eq!(tracked(root, "notes/kept.md").as_deref(), Some("kept\n"));
    for left_out in ["notes/new.md", memory, "skills.local.lock"] {
        assert_eq!(tracked(root, left_out), None, "{left_out}");
    }
    // The index loses the held memory's line in the commit, and on disk it does not.
    assert_eq!(
        tracked(root, INDEX).as_deref(),
        Some("# Memory\n- [New](new.md)\n")
    );
    assert_eq!(read(root, INDEX), index);
    for file in ["chat.md", "mine-4.md", "personas/steward/memory/new.md"] {
        assert!(tracked(root, file).is_some(), "{file} is recovered");
    }
    let mut named: Vec<String> = crate::planegit::standing(root)
        .held
        .into_iter()
        .map(|one| one.path)
        .collect();
    named.sort();
    let mut expected: Vec<&str> = held.iter().map(|(path, _)| *path).collect();
    expected.sort_unstable();
    assert_eq!(named, expected);
}

#[test]
fn a_held_file_the_recovery_would_write_over_stops_it_named_and_nothing_moves() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    // Of the commits not replayed yet, one adds the first and one removes the second.
    for path in ["mine-4.md", "old.md"] {
        write(root, path, &secret());
    }
    let head = run(root, &["rev-parse", "HEAD"]);
    let status = run(root, &["status", "--porcelain"]);

    let got = recover(root, false);

    let Recovered::InTheWay(mut files) = got else {
        panic!("not stopped: {got:?}");
    };
    files.sort();
    assert_eq!(files, ["mine-4.md", "old.md"]);
    assert!(root.join(".git/rebase-merge").is_dir(), "nothing moved");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(run(root, &["status", "--porcelain"]), status);
    let marker = std::fs::read_to_string(root.join(".git").join(MARKER)).unwrap();
    assert!(!marker.contains("\"result\""), "no move began: {marker}");
    for path in ["mine-4.md", "old.md"] {
        assert!(read(root, path) == secret(), "{path}");
        assert!(!is_stored(root, path), "{path} is in git");
    }
    let blocked = crate::planegit::standing(root).blocked.unwrap_or_default();
    assert!(blocked.contains("mine-4.md"), "{blocked}");
}

/// The file holds the value only while git reads it: what a recovery commits is what git read.
#[test]
fn a_value_written_as_a_recovery_stages_and_taken_out_again_is_not_committed() {
    use crate::planegit::tests::{AFTER_THE_ADD, BEFORE_THE_ADD, doing_at};
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    write(root, "notes/new.md", "clean\n");
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = doing_at(
        &BEFORE_THE_ADD,
        |root| write(root, "notes/new.md", &secret()),
        || {
            doing_at(
                &AFTER_THE_ADD,
                |root| write(root, "notes/new.md", "clean\n"),
                || recover(root, false),
            )
        },
    );

    assert!(!matches!(got, Recovered::Recovered { .. }), "{got:?}");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head, "nothing moved");
    assert_eq!(read(root, "notes/new.md"), "clean\n");
    write(root, "notes/new.md", &secret());
    assert!(!is_stored(root, "notes/new.md"), "it is in git");
}

/// The recovery writes the index twice beside a file git's untracked cache does not know of.
#[test]
fn a_held_file_made_in_the_indexs_second_is_still_named_after_a_recovery() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    crate::planegit::tests::twoclones::made_in_the_indexs_second(root, "notes/held.md", &secret());

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Recovered { .. }), "{got:?}");
    let held = crate::planegit::standing(root).held;
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held[0].path, "notes/held.md");
}

#[test]
fn a_rebase_nobody_marked_is_the_persons_and_nothing_changes() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    rebase_cut_off_after_two_picks(root, &base);
    a_chat_writes(root);
    let head = run(root, &["rev-parse", "HEAD"]);
    let status = run(root, &["status", "--porcelain"]);

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Persons(_)), "{got:?}");
    assert!(root.join(".git/rebase-merge").is_dir());
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(run(root, &["status", "--porcelain"]), status);
}

#[test]
fn a_rebase_a_purlis_before_the_marker_left_is_recovered_once_it_has_been_still() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    rebase_cut_off_after_two_picks(root, &base);
    a_chat_writes(root);
    // Still for a minute and more, as one cut off by a quit is.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    std::fs::File::open(root.join(".git/rebase-merge"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    let got = recover(root, false);

    assert!(matches!(got, Recovered::Recovered { .. }), "{got:?}");
    assert_eq!(run(root, &["symbolic-ref", "HEAD"]), "refs/heads/release");
    for file in [
        "mine-1.md",
        "mine-3.md",
        "mine-4.md",
        "theirs.md",
        "chat.md",
    ] {
        assert!(tracked(root, file).is_some(), "{file}");
    }
    assert_eq!(tracked(root, "old.md"), None);
}

#[test]
fn a_chats_write_that_conflicts_with_where_the_step_was_going_is_said_and_nothing_moves() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    let remote = run(root, &["rev-parse", "refs/remotes/origin/release"]);
    let marked = mark(root, Op::Rebase, &remote, &base).expect("the marker");
    rebase_cut_off_after_two_picks(root, &base);
    std::mem::forget(marked);
    // The chat wrote, after the stop, a file of the name a commit not yet replayed adds.
    write(root, "mine-4.md", "a chat's four\n");
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = recover(root, false);

    assert_eq!(got, Recovered::Conflict(vec!["mine-4.md".to_owned()]));
    assert!(root.join(".git/rebase-merge").is_dir(), "nothing moved");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(read(root, "mine-4.md"), "a chat's four\n");
}

/// A rebase marked by purlis and cut off after two picks, as a quit leaves one.
fn marked_and_cut_off(two: &Two, base: &str) -> String {
    let root = &two.mine;
    let remote = run(root, &["rev-parse", "refs/remotes/origin/release"]);
    let marked = mark(root, Op::Rebase, &remote, base).expect("the marker");
    rebase_cut_off_after_two_picks(root, base);
    std::mem::forget(marked);
    remote
}

#[test]
fn a_commit_made_on_the_detached_head_during_the_stop_survives_recovery() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    // A person, or a chat, commits on the detached HEAD the stop left.
    write(root, "made-in-the-stop.md", "committed during the stop\n");
    commit(root, "made in the stop");
    a_chat_writes(root);

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Recovered { .. }), "{got:?}");
    assert_eq!(
        tracked(root, "made-in-the-stop.md").as_deref(),
        Some("committed during the stop\n"),
        "the commit made during the stop is in the result"
    );
    assert_eq!(
        read(root, "made-in-the-stop.md"),
        "committed during the stop\n"
    );
    assert_eq!(
        tracked(root, "chat.md").as_deref(),
        Some("a chat's words\n")
    );
    assert_eq!(run(root, &["status", "--porcelain"]), "");
}

#[test]
fn a_branch_moved_since_the_step_began_is_not_overwritten() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    // Someone points the branch somewhere else while the stop sits there.
    run(root, &["update-ref", "refs/heads/release", &base]);
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Failed(_)), "{got:?}");
    assert_eq!(run(root, &["rev-parse", "refs/heads/release"]), base);
    assert!(root.join(".git/rebase-merge").is_dir(), "nothing moved");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
}

/// `rebase-merge` set as still for ten minutes, as a pre-marker stop cut off by a quit is.
fn left_still(root: &Path) {
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    std::fs::File::open(root.join(".git/rebase-merge"))
        .unwrap()
        .set_modified(old)
        .unwrap();
}

#[test]
fn a_persons_rebase_onto_an_older_commit_of_the_target_is_never_taken_over() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    // The person's own `git rebase -i <base>`: onto a commit of origin's target, not its tip.
    let out = crate::forklock::output(
        std::process::Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "sequence.editor=perl -pi -e 'print qq(break\\n) if $. == 3'",
                "rebase",
                "-q",
                "-i",
                &base,
            ]),
    )
    .unwrap();
    assert!(root.join(".git/rebase-merge").is_dir(), "{out:?}");
    left_still(root);
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Persons(_)), "{got:?}");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
    assert!(root.join(".git/rebase-merge").is_dir());
}

#[test]
fn a_pre_marker_rebase_whose_branch_moved_since_is_the_persons() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    rebase_cut_off_after_two_picks(root, &base);
    left_still(root);
    // The branch is no longer where the rebase found it: not the stop purlis left.
    run(root, &["update-ref", "refs/heads/release", &base]);

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Persons(_)), "{got:?}");
    assert!(root.join(".git/rebase-merge").is_dir());
}

/// A plane whose own commit and the remote's change one line, and a marked rebase of it that
/// stopped on that conflict, then was cut off: `stopped-sha`, an unmerged path, markers on disk.
fn marked_and_stopped_on_a_conflict() -> Two {
    let two = Two::new(&[("shared.md", SHARED)]);
    let base = two.head();
    let root = &two.mine;
    write(root, "shared.md", &SHARED.replace("one\n", "one, mine\n"));
    commit(root, "mine");
    write(
        &two.theirs,
        "shared.md",
        &SHARED.replace("one\n", "one, theirs\n"),
    );
    two.land_theirs("theirs");
    let remote = run(root, &["rev-parse", "refs/remotes/origin/release"]);
    let marked = mark(root, Op::Rebase, &remote, &base).expect("the marker");
    let stopped = crate::testgit::run(
        root,
        &[
            "-c",
            "commit.gpgsign=false",
            "rebase",
            "-q",
            "refs/remotes/origin/release",
        ],
    );
    assert!(
        !stopped.ok(),
        "the rebase stopped on the conflict: {stopped:?}"
    );
    std::mem::forget(marked);
    assert!(read(root, "shared.md").contains("<<<<<<<"));
    two
}

#[test]
fn a_marked_rebase_cut_off_on_a_conflict_is_refused_and_its_markers_never_committed() {
    let two = marked_and_stopped_on_a_conflict();
    let root = &two.mine;
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = recover(root, false);

    assert_eq!(got, Recovered::Unsettled(vec!["shared.md".to_owned()]));
    assert!(root.join(".git/rebase-merge").is_dir(), "nothing moved");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);

    // Staged with its markers still in it, the file is no longer unmerged: still refused.
    run(root, &["add", "shared.md"]);
    let got = recover(root, false);
    assert_eq!(got, Recovered::Unsettled(vec!["shared.md".to_owned()]));
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);

    // Held back as well, it is still a conflict nobody settled.
    let text = read(root, "shared.md") + &secret();
    write(root, "shared.md", &text);
    let got = recover(root, false);
    assert_eq!(got, Recovered::Unsettled(vec!["shared.md".to_owned()]));
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
    let log = run(root, &["log", "--all", "-p", "--format=%H"]);
    assert!(
        !log.contains("+<<<<<<<"),
        "a commit holds the markers:\n{log}"
    );
}

/// `index.lock` in the root's git directory, last written `ago` back.
fn a_lock_left(root: &Path, ago: std::time::Duration) -> std::path::PathBuf {
    let lock = root.join(".git/index.lock");
    std::fs::write(&lock, b"").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - ago)
        .unwrap();
    lock
}

#[test]
fn an_index_lock_a_cut_off_step_left_is_removed_once_old_and_said() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    a_chat_writes(root);
    let lock = a_lock_left(root, std::time::Duration::from_secs(3600));

    let got = recover(root, false);

    let Recovered::Recovered { lock_removed, .. } = got else {
        panic!("not recovered: {got:?}");
    };
    assert!(lock_removed.is_some(), "the removal is said");
    assert!(!lock.exists());
    assert_eq!(run(root, &["symbolic-ref", "HEAD"]), "refs/heads/release");
}

#[test]
fn a_young_index_lock_is_left_and_named() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    let lock = a_lock_left(root, std::time::Duration::from_secs(5));
    let head = run(root, &["rev-parse", "HEAD"]);

    let got = recover(root, false);

    let Recovered::Failed(why) = &got else {
        panic!("not refused: {got:?}");
    };
    assert!(why.contains("index.lock"), "the lock is named: {why}");
    assert!(lock.exists(), "a young lock is never removed");
    assert_eq!(run(root, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_recovery_refused_on_a_look_reaches_the_standing() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    write(root, "mine-4.md", "a chat's four\n");

    // The window's look recovers with nobody to tell: what it found is kept for the standing.
    let got = recover(root, false);
    assert!(matches!(got, Recovered::Conflict(_)), "{got:?}");

    let standing = crate::planegit::standing(root);
    assert_eq!(standing.stage, crate::planegit::Stage::Blocked);
    let blocked = standing.blocked.unwrap_or_default();
    assert!(blocked.contains("mine-4.md"), "{blocked}");
}

#[test]
fn a_marker_keeps_every_field_a_newer_build_put_in_it_as_a_recovery_writes_it_again() {
    let (two, base) = ahead_and_behind();
    let root = &two.mine;
    marked_and_cut_off(&two, &base);
    let file = root.join(".git").join(MARKER);
    let marker = || {
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let newer = crate::unknownkeys::as_a_newer_build_writes(&marker(), &[]);
    std::fs::write(&file, newer.to_string()).unwrap();
    // A lock on the branch stops the recovery after it writes the marker, so the marker stays.
    std::fs::write(root.join(".git/refs/heads/release.lock"), "").unwrap();

    let got = recover(root, false);

    assert!(matches!(got, Recovered::Failed(_)), "{got:?}");
    let now = marker();
    assert!(now["result"].is_string(), "it was written again: {now}");
    assert_eq!(now["later"], newer["later"]);
}
