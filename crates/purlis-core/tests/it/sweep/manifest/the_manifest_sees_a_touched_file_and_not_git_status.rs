// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-109: the manifest sees a touched file and not `git status`** (design §3.4, C8): a file
//! touched changes `tree`; a `git status` that rewrites the git record's `index` changes neither
//! digest; a link is recorded as itself and never followed; and a build output is read by its
//! device and inode only, so what is inside it may change.

use purlis_core::sweep::manifest;

use super::super::super::support;
use super::{plane_and_folder, record_of};

#[test]
fn the_manifest_sees_a_touched_file_and_not_git_status() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    std::fs::create_dir_all(done.join("target/debug")).unwrap();
    std::fs::write(done.join("target/debug/app"), "built\n").unwrap();
    // `target/` is a build output beside the manifest of the build that writes it.
    std::fs::write(done.join("Cargo.toml"), "[package]\n").unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("far.txt"), "far away\n").unwrap();
    std::fs::create_dir_all(outside.path().join("deep/er")).unwrap();
    std::os::unix::fs::symlink(outside.path(), done.join("link")).unwrap();
    let record = record_of(&f, "done");
    let take =
        || manifest::take(&done, &record, vec!["target/".to_owned()], 64).expect("a manifest");

    let m0 = take();
    let lines = String::from_utf8(m0.tree_lines.clone()).unwrap();
    // The link is one entry, a link, and nothing behind it was walked.
    assert!(lines.contains("\"p\":\"link\""), "{lines}");
    assert!(lines.contains("\"k\":\"l\""), "{lines}");
    assert!(
        !lines.contains("far.txt") && !lines.contains("deep"),
        "{lines}"
    );
    // The build output is one line by its identity, and nothing inside it.
    assert!(lines.contains("\"p\":\"target\",\"out\""), "{lines}");
    assert!(!lines.contains("target/debug"), "{lines}");

    // Something written behind the link, or inside the build output, changes nothing.
    std::fs::write(outside.path().join("far.txt"), "moved on\n").unwrap();
    std::fs::write(done.join("target/debug/app"), "built again, longer\n").unwrap();
    assert!(
        take().same(&m0),
        "a change behind the link or in target/ was seen"
    );

    // git status rewrites the record's index (its refresh), and changes neither digest.
    let index = record.join("index");
    let before = std::fs::metadata(&index).unwrap().modified().unwrap();
    std::fs::write(done.join("README.md"), "one\n").unwrap();
    let m1 = take();
    support::git(&done, &["status", "--porcelain"]);
    let after = std::fs::metadata(&index).unwrap().modified().unwrap();
    assert_ne!(
        before, after,
        "git status did not rewrite the index: nothing was shown"
    );
    let m2 = take();
    assert_eq!(m2.tree, m1.tree);
    assert_eq!(m2.record, m1.record);

    // A file touched, same bytes, changes the tree.
    std::fs::write(done.join("README.md"), "one\n").unwrap();
    let touched = take();
    assert_ne!(touched.tree, m2.tree, "a touched file was not seen");
    assert_eq!(touched.record, m2.record);
}

#[test]
fn a_folder_that_is_itself_a_mount_point_is_named_mounted() {
    // Off Linux the walk is the `Mounts` seam: a disk mounted at the folder itself is on
    // another device than the folder it is in, and is named as mounted, never walked into as
    // if it were a plain folder.
    purlis_core::unsteered!();
    use std::os::unix::fs::MetadataExt as _;
    let Some(mounted) = ["/dev", "/System/Volumes/Data", "/run", "/tmp"]
        .into_iter()
        .map(std::path::Path::new)
        .find(|at| {
            let (Ok(it), Some(Ok(above))) = (
                std::fs::symlink_metadata(at),
                at.parent().map(std::fs::symlink_metadata),
            ) else {
                return false;
            };
            it.is_dir() && it.dev() != above.dev()
        })
    else {
        panic!("no mount point to read on this machine");
    };
    let record = tempfile::tempdir().unwrap();
    let m =
        manifest::take(mounted, record.path(), Vec::new(), 64).expect("named, never walked into");
    assert_eq!(m.mounted.as_deref(), Some(mounted), "{}", mounted.display());
    assert_eq!(m.entries, 0, "nothing below a mount point is read");
}

#[test]
fn a_build_output_that_stops_being_one_is_read_whole_again() {
    // A folder counts as a build output only by what it holds and what is beside it, and with
    // no repository inside: a later walk asks that again, with no git, so a notes file
    // written in `logs/`, or a `.git` made under `__pycache__/`, changes the manifest.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let record = record_of(&f, "done");
    std::fs::create_dir_all(done.join("__pycache__")).unwrap();
    std::fs::write(done.join("__pycache__/a.pyc"), "built\n").unwrap();
    std::fs::write(done.join("package.json"), "{}\n").unwrap();
    std::fs::create_dir_all(done.join("logs")).unwrap();
    std::fs::write(done.join("logs/run.log"), "ran\n").unwrap();
    let outputs = vec!["__pycache__/".to_owned(), "logs/".to_owned()];
    let m0 = manifest::take(&done, &record, outputs, 64).expect("M0");
    let lines = String::from_utf8(m0.tree_lines.clone()).unwrap();
    assert!(lines.contains("\"p\":\"__pycache__\",\"out\""), "{lines}");
    assert!(lines.contains("\"p\":\"logs\",\"out\""), "{lines}");
    // A log more is still only logs.
    std::fs::write(done.join("logs/again.log"), "ran again\n").unwrap();
    assert!(manifest::again(&done, &record, &m0).unwrap().same(&m0));

    std::fs::write(done.join("logs/notes.md"), "mine\n").unwrap();
    let m1 = manifest::again(&done, &record, &m0).unwrap();
    assert!(!m1.same(&m0), "a notes file in logs/ was not seen");
    assert!(
        String::from_utf8(m1.tree_lines)
            .unwrap()
            .contains("logs/notes.md")
    );
    std::fs::remove_file(done.join("logs/notes.md")).unwrap();

    std::fs::create_dir_all(done.join("__pycache__/inner/.git")).unwrap();
    let m2 = manifest::again(&done, &record, &m0).unwrap();
    assert!(
        !m2.same(&m0),
        "a repository under __pycache__/ was not seen"
    );
    assert!(
        String::from_utf8(m2.tree_lines)
            .unwrap()
            .contains("__pycache__/inner/.git")
    );
}

#[test]
fn a_tree_deeper_than_the_walk_reads_is_an_error_with_its_handles_bounded() {
    // The walk keeps one open folder per level and reads no deeper than its limit: a deeper
    // tree is an error (the folder is kept as not read), never a stack overflow or a run out
    // of handles. Here deeper than macOS's default limit of 256 open files.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let record = record_of(&f, "done");
    let mut at = done.clone();
    // Within the limit, a tree is read whole.
    for _ in 0..20 {
        at.push("d");
        std::fs::create_dir(&at).unwrap();
    }
    let whole = manifest::take(&done, &record, Vec::new(), 64).expect("20 deep is read");
    assert!(
        String::from_utf8(whole.tree_lines)
            .unwrap()
            .contains(&"d/".repeat(19))
    );
    // Short names, so the path stays well within what the system names.
    for _ in 20..300 {
        at.push("d");
        std::fs::create_dir(&at).unwrap();
    }
    let why = manifest::take(&done, &record, Vec::new(), 64).expect_err("too deep to read");
    assert!(why.to_string().contains("more than 64 deep"), "{why}");
}

#[test]
fn a_node_modules_holding_only_vite_s_cache_stops_being_an_output_once_it_holds_more() {
    // Vite's own `node_modules/`, beside no `package.json`, counts while it holds only
    // `.vite/`; anything else in it is read whole by the next walk.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let record = record_of(&f, "done");
    std::fs::create_dir_all(done.join("web/node_modules/.vite/deps")).unwrap();
    std::fs::write(done.join("web/node_modules/.vite/deps/a.js"), "built\n").unwrap();
    let m0 = manifest::take(&done, &record, vec!["web/node_modules/".to_owned()], 64).unwrap();
    let lines = String::from_utf8(m0.tree_lines.clone()).unwrap();
    assert!(
        lines.contains("\"p\":\"web/node_modules\",\"out\""),
        "{lines}"
    );
    std::fs::write(done.join("web/node_modules/.vite/deps/b.js"), "built\n").unwrap();
    assert!(manifest::again(&done, &record, &m0).unwrap().same(&m0));

    std::fs::write(done.join("web/node_modules/notes.md"), "mine\n").unwrap();
    let m1 = manifest::again(&done, &record, &m0).unwrap();
    assert!(!m1.same(&m0), "a notes file beside .vite/ was not seen");
    assert!(
        String::from_utf8(m1.tree_lines)
            .unwrap()
            .contains("web/node_modules/notes.md")
    );
}
