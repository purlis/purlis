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
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("far.txt"), "far away\n").unwrap();
    std::fs::create_dir_all(outside.path().join("deep/er")).unwrap();
    std::os::unix::fs::symlink(outside.path(), done.join("link")).unwrap();
    let record = record_of(&f, "done");
    let take = || manifest::take(&done, &record, vec!["target/".to_owned()]).expect("a manifest");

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
    let m = manifest::take(mounted, record.path(), Vec::new()).expect("named, never walked into");
    assert_eq!(m.mounted.as_deref(), Some(mounted), "{}", mounted.display());
    assert_eq!(m.entries, 0, "nothing below a mount point is read");
}
