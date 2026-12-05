// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::*;

/// The most a commit is read for here: enough for every commit these tests write.
const MOST: u64 = 64 * 1024;

/// The committer's time every commit here is written with: 2025-11-28T18:00:00Z.
const AT: i64 = 1_764_352_800;

/// A clone of git's own shape, its `.git` a folder, with no commit yet.
fn a_clone() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path().join("clone");
    let git = clone.join(".git");
    for folder in ["objects/pack", "objects/info", "refs/heads"] {
        std::fs::create_dir_all(git.join(folder)).unwrap();
    }
    std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    (dir, clone)
}

/// The path git keeps the loose object `id` at.
fn loose_path(clone: &Path, id: &gix::ObjectId) -> PathBuf {
    let hex = id.to_string();
    clone.join(".git/objects").join(&hex[..2]).join(&hex[2..])
}

/// Writes `data` as a loose object of `kind`, as git writes one: its header and data, deflated.
fn loose(clone: &Path, kind: gix::objs::Kind, data: &[u8]) -> gix::ObjectId {
    let id = gix::objs::compute_hash(gix::hash::Kind::Sha1, kind, data).unwrap();
    let mut whole = gix::objs::encode::loose_header(kind, data.len() as u64).to_vec();
    whole.extend_from_slice(data);
    let mut deflated = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    deflated.write_all(&whole).unwrap();
    let path = loose_path(clone, &id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, deflated.finish().unwrap()).unwrap();
    id
}

/// Writes a commit of the empty tree, with `message`, committed at [`AT`] in `+0100`, and
/// points `branch` at it with a loose ref.
fn committed(clone: &Path, branch: &str, message: &str) -> gix::ObjectId {
    let tree = loose(clone, gix::objs::Kind::Tree, b"");
    let commit = format!(
        "tree {tree}\nauthor A <a@e.invalid> 1700000000 +0000\n\
         committer C <c@e.invalid> {} +0100\n\n{message}",
        AT
    );
    let id = loose(clone, gix::objs::Kind::Commit, commit.as_bytes());
    std::fs::write(
        clone.join(".git/refs/heads").join(branch),
        format!("{id}\n"),
    )
    .unwrap();
    id
}

fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(AT).unwrap()
}

#[test]
fn a_branchs_last_commit_is_read_from_its_loose_object() {
    let (_dir, clone) = a_clone();
    let id = committed(
        &clone,
        "lane",
        "Retry the queue\nonce more\n\nWhy it is retried.\n",
    );

    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        Some(Commit {
            sha: id.to_string(),
            // Its subject as git's `%s` says it: the first paragraph, its lines joined.
            subject: "Retry the queue once more".to_owned(),
            at: at(),
        })
    );
}

#[test]
fn a_branchs_last_commit_is_read_from_a_pack() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Packed away\n");
    // git packs every object and every ref, and leaves no loose one.
    for args in [
        &["repack", "-a", "-d", "-q"][..],
        &["prune-packed"],
        &["pack-refs", "--all"],
    ] {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(
        !clone.join(".git/refs/heads/lane").exists(),
        "the ref is packed"
    );

    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        Some(Commit {
            sha: id.to_string(),
            subject: "Packed away".to_owned(),
            at: at(),
        })
    );
}

/// A commit's text, of the empty tree, with `message`, committed at [`AT`].
fn commit_text(clone: &Path, message: &str) -> Vec<u8> {
    let tree = loose(clone, gix::objs::Kind::Tree, b"");
    format!(
        "tree {tree}\nauthor A <a@e.invalid> 1700000000 +0000\n\
         committer C <c@e.invalid> {AT} +0100\n\n{message}"
    )
    .into_bytes()
}

/// Points `branch` at `id` with a loose ref.
fn branch_at(clone: &Path, branch: &str, id: &gix::ObjectId) {
    std::fs::write(
        clone.join(".git/refs/heads").join(branch),
        format!("{id}\n"),
    )
    .unwrap();
}

#[test]
fn a_loose_last_commit_is_read_only_where_git_would_read_it_for_certain() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Fine\n");
    assert!(
        last_commit_of(&clone, "lane", MOST).is_some(),
        "the control"
    );
    let path = loose_path(&clone, &id);
    let bytes = std::fs::read(&path).unwrap();

    // A commit past the bound once inflated, though its file is well within it.
    let long = loose(
        &clone,
        gix::objs::Kind::Commit,
        &commit_text(&clone, &"a".repeat(10 * 1024)),
    );
    branch_at(&clone, "long", &long);
    assert!(std::fs::metadata(loose_path(&clone, &long)).unwrap().len() < 1024);
    assert!(
        last_commit_of(&clone, "long", MOST).is_some(),
        "within the bound"
    );
    assert_eq!(
        last_commit_of(&clone, "long", 1024),
        None,
        "a commit inflated past the bound"
    );

    // A branch at an object that is not a commit, though its bytes read as one.
    let blob = loose(
        &clone,
        gix::objs::Kind::Blob,
        &commit_text(&clone, "Blob\n"),
    );
    branch_at(&clone, "blob", &blob);
    assert_eq!(last_commit_of(&clone, "blob", MOST), None, "a blob");

    #[cfg(unix)]
    {
        // A symlink to the object, and a FIFO, which a plain open would wait on for ever.
        let elsewhere = clone.join("elsewhere");
        std::fs::write(&elsewhere, &bytes).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert_eq!(
            last_commit_of(&clone, "lane", MOST),
            None,
            "a symlinked object"
        );
        std::fs::remove_file(&path).unwrap();
        let made =
            crate::forklock::status(std::process::Command::new("mkfifo").arg(&path)).unwrap();
        assert!(made.success());
        assert_eq!(last_commit_of(&clone, "lane", MOST), None, "a FIFO object");
        std::fs::remove_file(&path).unwrap();
    }

    // Defence in depth, each declined by more than one check: not deflated, cut short, and a
    // committer line that does not parse.
    std::fs::write(&path, b"not deflated").unwrap();
    assert_eq!(last_commit_of(&clone, "lane", MOST), None, "not deflated");
    let mut short = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    short.write_all(b"commit 900\0tree ").unwrap();
    std::fs::write(&path, short.finish().unwrap()).unwrap();
    assert_eq!(last_commit_of(&clone, "lane", MOST), None, "cut short");
    let tree = loose(&clone, gix::objs::Kind::Tree, b"");
    let odd = loose(
        &clone,
        gix::objs::Kind::Commit,
        format!("tree {tree}\nauthor A <a@e.invalid> 1 +0000\ncommitter nobody\n\nOdd\n")
            .as_bytes(),
    );
    branch_at(&clone, "odd", &odd);
    assert_eq!(
        last_commit_of(&clone, "odd", MOST),
        None,
        "no committer to read"
    );

    // No branch, and no clone.
    assert_eq!(
        last_commit_of(&clone, "gone", MOST),
        None,
        "a branch not there"
    );
    assert_eq!(
        last_commit_of(&clone.join("none"), "lane", MOST),
        None,
        "no clone"
    );
}

#[test]
fn a_packed_last_commit_is_read_only_from_plain_pack_files_of_the_clones_own() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Packed\n");
    // A blob whose bytes read as a commit, which git packs as the branch it is on.
    let blob = loose(
        &clone,
        gix::objs::Kind::Blob,
        &commit_text(&clone, "Blob\n"),
    );
    branch_at(&clone, "blob", &blob);
    for args in [&["repack", "-a", "-d", "-q"][..], &["prune-packed"]] {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(!loose_path(&clone, &blob).exists(), "the blob is packed");
    assert!(
        last_commit_of(&clone, "lane", MOST).is_some(),
        "the control"
    );
    assert_eq!(
        last_commit_of(&clone, "lane", 8),
        None,
        "a packed commit over the bound"
    );
    assert_eq!(last_commit_of(&clone, "blob", MOST), None, "a packed blob");

    #[cfg(unix)]
    {
        // A FIFO in the pack folder, which the store's plain open could wait on for ever.
        let fifo = clone.join(".git/objects/pack/pack-0000.idx");
        let made =
            crate::forklock::status(std::process::Command::new("mkfifo").arg(&fifo)).unwrap();
        assert!(made.success());
        assert_eq!(
            last_commit_of(&clone, "lane", MOST),
            None,
            "a FIFO in the pack folder"
        );
        std::fs::remove_file(&fifo).unwrap();
    }

    // Objects borrowed from another store: the commit is there, and not the clone's own.
    let other = clone.parent().unwrap().join("other-objects");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::rename(clone.join(".git/objects/pack"), other.join("pack")).unwrap();
    std::fs::create_dir(clone.join(".git/objects/pack")).unwrap();
    std::fs::write(
        clone.join(".git/objects/info/alternates"),
        format!("{}\n", other.display()),
    )
    .unwrap();
    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        None,
        "a clone that borrows its objects"
    );
}
