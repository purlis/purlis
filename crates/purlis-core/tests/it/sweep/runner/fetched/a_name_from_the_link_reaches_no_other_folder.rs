// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The names in the request come from the link, so each is held to its shape and to this
//! project's own branch folders: nothing else of the machine is removed, whatever is named.

use purlis_host::Clears as _;
use purlis_session_protocol::session::FolderCameTo;

use super::super::{Bench, PROJECT, a_project};
use super::{ask, fetched, gone_in_the_log, said, worked_in};
use crate::support::git;
use crate::sweep::cut;

/// Asks for a folder by `(workspace, repo, folder)` at `commit`, on the branch `one`; it does
/// not go.
fn refused(bench: &Bench, named: (&str, &str, &str), commit: &str) {
    let mut asked = fetched("one", commit);
    asked.workspace = named.0.to_owned();
    asked.repo = named.1.to_owned();
    asked.folder = Some(named.2.to_owned());
    let came = ask(bench, &asked);
    assert!(
        !matches!(came, FolderCameTo::Gone { .. }),
        "{named:?}: {came:?}"
    );
}

#[test]
fn a_name_from_the_link_reaches_no_other_folder() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let absolute = one.to_str().unwrap();
    for named in [
        ("work", "api", ".."),
        ("work", "api", "../one"),
        ("work", "api", "../api/one"),
        ("work", "api", absolute),
        ("work", "api", ""),
        ("work", "api", "."),
        ("work", "api", "one/"),
        ("work", "../work/api", "one"),
        ("work", absolute, "one"),
        ("../workspaces/work", "api", "one"),
        ("..", "api", "one"),
        ("work", "api", "-one"),
        ("no-such", "api", "one"),
        ("work", "no-such", "one"),
        ("work", "api", "no-such"),
        // The clone itself, by its own name.
        ("work", "api", "api"),
    ] {
        refused(&bench, named, &commit);
        assert!(one.join("work.txt").exists(), "{named:?}");
    }
    assert!(gone_in_the_log(&bench).is_empty());
}

#[test]
fn a_link_in_a_folders_place_is_not_followed() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let link = one.with_file_name("link");
    std::os::unix::fs::symlink(&one, &link).unwrap();
    refused(&bench, ("work", "api", "link"), &commit);
    assert!(one.join("work.txt").exists());
    std::fs::remove_file(&link).unwrap();

    // And where git's own folder was moved away and a link left in its place.
    let away = bench.elsewhere();
    std::fs::create_dir(&away).unwrap();
    std::fs::rename(&one, away.join("one")).unwrap();
    std::os::unix::fs::symlink(away.join("one"), &one).unwrap();
    refused(&bench, ("work", "api", "one"), &commit);
    assert!(away.join("one/work.txt").exists());
}

#[test]
fn a_folder_git_does_not_list_as_a_branchs_stays() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let theirs = one.with_file_name("theirs");
    std::fs::create_dir(&theirs).unwrap();
    std::fs::write(theirs.join("notes.md"), "mine").unwrap();
    refused(&bench, ("work", "api", "theirs"), &commit);
    assert!(theirs.join("notes.md").exists());

    // One git lists, cut outside purlis's own place.
    let away = bench.elsewhere();
    let path = away.to_str().unwrap();
    git(&one, &["worktree", "add", "-q", "-b", "away", path]);
    let mut asked = fetched("away", &said(&away, &["rev-parse", "HEAD"]));
    asked.folder = None;
    assert_eq!(ask(&bench, &asked), FolderCameTo::NotThere {});
    assert!(away.exists());
}

#[test]
fn a_project_the_runner_does_not_keep_is_not_touched() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let theirs = a_project(&bench.elsewhere().join(PROJECT));
    let folder = cut(&theirs, "work", "api", "one");
    let head = said(&folder, &["rev-parse", "HEAD"]);
    let came = bench
        .runner
        .fetched(&bench.host, &theirs, &fetched("one", &head));
    assert!(matches!(came, FolderCameTo::Kept { .. }), "{came:?}");
    assert!(folder.exists());

    // Nor is anything where no whole commit is named.
    for commit in ["", "HEAD", "one", &commit[..12]] {
        let came = ask(&bench, &fetched("one", commit));
        assert!(matches!(came, FolderCameTo::Kept { .. }), "{came:?}");
    }
    assert!(one.exists());
}
