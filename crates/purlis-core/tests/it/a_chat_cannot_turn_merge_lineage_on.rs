// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat cannot widen how far below it a request it merges may come from** (#10506): the
//! project's `[merge_lineage]` table is the person's to write. A chat's commit that would add,
//! change or remove it is held as one of `[policy]` is, its sandbox denies it the settings files,
//! and a write purlis makes for it leaves the table as it is. What a chat may do is propose the
//! change, which `purlis-app`'s `proposals::tests` holds to a row that waits for the person.

use crate::support;

use std::path::{Path, PathBuf};

use purlis_core::brokered;
use purlis_core::diffscan;
use purlis_core::names::{LOCAL_SETTINGS, PLANE_MANIFEST};
use purlis_core::sandbox::{Access, Denied, Machine, Os, Reach};

const BASE: &str = "schema = 1\n";
const ANY: &str = "schema = 1\n[merge_lineage]\nreach = \"any\"\n";

/// Every name of the project's settings files.
fn settings_files() -> Vec<&'static str> {
    PLANE_MANIFEST
        .spellings()
        .chain(LOCAL_SETTINGS.spellings())
        .collect()
}

/// A repository whose settings file `file` says `committed`, committed.
fn a_project(file: &str, committed: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let root = dir.path().to_path_buf();
    support::git(&root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join(file), committed).expect("the settings file");
    support::git(&root, &["add", file]);
    support::git(&root, &["commit", "-q", "-m", "base"]);
    (dir, root)
}

/// Whether a chat's commit is held for what it stages, with `staged` in the index as `file` and
/// the working tree's file as `committed` left it: all a chat denied writing the file can do.
fn held(root: &Path, file: &str, staged: &str, committed: &str) -> bool {
    std::fs::write(root.join(file), staged).expect("staged");
    support::git(root, &["add", file]);
    std::fs::write(root.join(file), committed).expect("put back");
    diffscan::checked(root)
        .expect("scanned")
        .stages_what_a_chat_runs_under
}

#[test]
fn a_chats_commit_that_adds_changes_or_removes_the_table_is_held() {
    purlis_core::unsteered!();
    for file in settings_files() {
        for (committed, staged) in [
            (BASE, ANY),
            (BASE, "schema = 1\nmerge_lineage = { reach = \"any\" }\n"),
            (BASE, "merge_lineage.reach = \"any\"\nschema = 1\n"),
            ("schema = 1\n[merge_lineage]\nreach = \"one\"\n", ANY),
            (ANY, BASE),
        ] {
            let (_dir, root) = a_project(file, committed);
            assert!(
                held(&root, file, staged, committed),
                "{file}: {committed:?} to {staged:?}"
            );
        }
        // The table left as it is holds nothing.
        let (_dir, root) = a_project(file, ANY);
        let renamed = format!("name = \"x\"\n{ANY}");
        assert!(!held(&root, file, &renamed, ANY), "{file}");
    }
}

#[test]
fn a_chats_sandbox_denies_it_writing_the_settings_files() {
    purlis_core::unsteered!();
    let (_dir, root) = a_project(PLANE_MANIFEST.write, BASE);
    for os in [Os::MacOs, Os::Linux] {
        let machine = Machine {
            env: purlis_core::secrets::Env::of(&[]),
            home: None,
            os,
        };
        let denied = Denied::of(&root, &machine);
        for file in settings_files() {
            let path = root.join(file);
            assert!(
                denied.paths.iter().any(|one| one.path == path
                    && one.access == Access::Write
                    && one.reach == Reach::AndBelow),
                "{file} is writable on {os:?}"
            );
        }
    }
}

#[test]
fn a_write_purlis_makes_for_a_chat_never_changes_the_table() {
    purlis_core::unsteered!();
    for file in settings_files() {
        for (committed, after) in [(BASE, ANY), (ANY, BASE)] {
            let (_dir, root) = a_project(file, committed);
            let path = root.join(file);
            let why = brokered::guard(&root, &path, Some(after)).expect_err(file);
            assert!(why.contains("[merge_lineage]"), "{why}");
            assert_eq!(brokered::guard(&root, &path, Some(committed)), Ok(()));
        }
    }
}
