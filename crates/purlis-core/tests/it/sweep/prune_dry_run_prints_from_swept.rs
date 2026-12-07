// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune --dry-run` prints from `Swept`** (R-565): what it says over a
//! workspace holding every kind of folder prune reads, byte for byte as it said it before it
//! read through `sweep::run` (recorded at e064040b5f's prune). Unix only: its links are
//! symbolic links.
#![cfg(unix)]

use purlis_core::pieces::Who;
use purlis_core::prune::{self, Asked, Asker};

use super::super::support::folders::{excluding, spoken, task_folder};
use super::super::support::{self, git};
use super::cut;

/// What a dry run over the mixed workspace says, each task folder's piece named by its part.
fn dry_run_of_the_mixed_workspace(keep_branches: bool) -> String {
    let f = support::plane_with_clone("api");
    excluding(&f, "node_modules");
    std::fs::create_dir_all(f.clone.join("app")).unwrap();
    std::fs::write(f.clone.join("app/package.json"), "{}\n").unwrap();
    git(&f.clone, &["add", "app/package.json"]);
    git(&f.clone, &["commit", "-q", "-m", "app"]);

    cut(&f.plane, &f.ws, &f.repo, "done");
    let ahead = cut(&f.plane, &f.ws, &f.repo, "ahead");
    f.commit(&ahead, "only-here");
    let dirty = cut(&f.plane, &f.ws, &f.repo, "dirty");
    std::fs::write(dirty.join("README.md"), "changed\n").unwrap();
    let ended = task_folder(&f, "ended task", true);
    let running = task_folder(&f, "running task", false);
    // A finished folder linked into by another finished one: both go, the linking one first.
    let shared = task_folder(&f, "shares its install", true);
    std::fs::create_dir_all(shared.path.join("app/node_modules/left-pad")).unwrap();
    let flakes = cut(&f.plane, &f.ws, &f.repo, "flakes");
    std::os::unix::fs::symlink(
        shared.path.join("app/node_modules"),
        flakes.join("app/node_modules"),
    )
    .unwrap();
    // A finished folder linked into by one that stays: it stays too.
    let kept_into = cut(&f.plane, &f.ws, &f.repo, "kept-into");
    std::fs::create_dir_all(kept_into.join("app/node_modules")).unwrap();
    std::os::unix::fs::symlink(
        kept_into.join("app/node_modules"),
        dirty.join("app/node_modules"),
    )
    .unwrap();
    // Two folders gone by hand, git's record left: one whose branch is on its base, one ahead.
    let left = cut(&f.plane, &f.ws, &f.repo, "left");
    std::fs::remove_dir_all(&left).unwrap();
    let left_ahead = cut(&f.plane, &f.ws, &f.repo, "left-ahead");
    f.commit(&left_ahead, "only-in-the-gone-one");
    std::fs::remove_dir_all(&left_ahead).unwrap();
    // A branch whose folder and record are both gone.
    let old = cut(&f.plane, &f.ws, &f.repo, "old");
    git(
        &f.clone,
        &["worktree", "remove", "--force", old.to_str().unwrap()],
    );

    let who = Who::here(None, None, None);
    let mut said = Vec::new();
    let code = prune::prune(
        &Asked {
            ws: &f.ws,
            repo: None,
            dry_run: true,
            keep_branches,
            no_wait: false,
            forge: purlis_core::finished::Forge::none(),
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            records: &purlis_core::sweep::Memory::new().unwrap(),
        },
        &Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |line| said.push(spoken(&line)),
    );
    said.push(format!("code {code}"));
    said.join("\n")
        .replace(&ended.piece, "<ended>")
        .replace(&running.piece, "<running>")
        .replace(&shared.piece, "<shared>")
}

#[test]
fn prune_dry_run_prints_from_swept() {
    purlis_core::unsteered!();
    let said = dry_run_of_the_mixed_workspace(false);
    let before = [
        "workspace: alpha",
        "Would remove api · left, and delete its branch",
        "Would remove api · flakes, and delete its branch",
        "Would remove api · <ended>, and delete its branch",
        "Would remove api · done, and delete its branch",
        "Would remove api · <shared>, and delete its branch",
        "Kept api · ahead: its branch holds commits its base does not have, and whether a merged \
         pull request holds them could not be told (no forge was asked)",
        "Kept api · dirty: it holds uncommitted changes (`README.md`)",
        "Kept api · kept-into: api · dirty links into it",
        "Kept api · left-ahead: its folder is already gone, and only git's record of it is left: \
         `purlis worktree remove api left-ahead` clears it, and its branch holds commits its base \
         does not have, and whether a merged pull request holds them could not be told (no forge \
         was asked)",
        "Kept api · <running>: its task 'running task' has not ended",
        "Would delete branch old of api, whose folder is gone (it is on its base)",
        "Would delete 1 branch whose folder is gone, and keep 0.",
        "Would remove 5 finished folders and keep 5. Nothing was removed.",
        "code 0",
    ];
    assert_eq!(said, before.join("\n"));
}
