// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10108: a runner's clone holds its tip alone (#10022), and the app's fetch before a chat's
//! cut (#8356) asks the forge only for the base the cut starts from and the branch it makes, at
//! their tips, as an update and a push do since #10067.
//!
//! git sends a shallow clone the whole history of every ref that does not descend from what it
//! holds. A plain fetch of each remote asks for every branch, so on a forge with many branches
//! it asked for nearly the whole repository, and `purlis worktree add` on a pool took longer than
//! git's 120 s.

use crate::support;

use std::path::{Path, PathBuf};

const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";

/// How many branches of the forge the cut does not read.
const UNRELATED: usize = 12;

fn out(dir: &Path, args: &[&str]) -> String {
    String::from_utf8(support::git(dir, args).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

fn holds(clone: &Path, commit: &str) -> bool {
    support::git_tried(clone, &["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .status
        .success()
}

fn commit_in(dir: &Path, file: &str) -> String {
    std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
    support::git(dir, &["add", file]);
    support::git(dir, &["commit", "-q", "-m", file]);
    out(dir, &["rev-parse", "HEAD"])
}

/// The forge the clone is cut from, and what of it the cut must not ask for.
struct Forge {
    _dir: tempfile::TempDir,
    /// A working copy that pushes to the forge.
    theirs: PathBuf,
    /// The forge's first commit, below the tip the clone is cut to.
    root: String,
    /// The tip of each branch the cut does not read, each parting from `main` below its tip.
    unrelated: Vec<String>,
}

/// A forge with some history under `main` and [`UNRELATED`] branches parting from it below
/// `main`'s tip, and `f`'s clone made again as a runner's: `main`'s tip alone, its history cut
/// below it, and `origin` fetching every branch, as a clone's remote does by default.
fn a_tip_only_clone(f: &support::Fixture) -> Forge {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let bare = base.join("forge.git");
    support::git(&base, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    let url = format!("file://{}", bare.display());
    let theirs = base.join("theirs");
    support::git(&base, &["clone", "-q", &url, theirs.to_str().unwrap()]);
    support::git(&theirs, &["checkout", "-q", "-b", "main"]);
    let root = commit_in(&theirs, "first.txt");
    for n in 0..4 {
        commit_in(&theirs, &format!("history-{n}.txt"));
    }
    support::git(&theirs, &["push", "-q", "origin", "main"]);
    let unrelated = (0..UNRELATED)
        .map(|n| {
            let name = format!("someone-else-{n}");
            support::git(&theirs, &["checkout", "-q", "-b", &name, "main~2"]);
            let tip = commit_in(&theirs, &format!("{name}.txt"));
            support::git(&theirs, &["push", "-q", "origin", &name]);
            tip
        })
        .collect();
    support::git(&theirs, &["checkout", "-q", "main"]);

    std::fs::remove_dir_all(&f.clone).unwrap();
    let parent = f.clone.parent().unwrap();
    support::git(
        parent,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "main",
            &url,
            f.clone.to_str().unwrap(),
        ],
    );
    // `--depth` fetches one branch from then on: a runner's clone fetches them all.
    support::git(&f.clone, &["remote", "set-branches", "origin", "*"]);
    assert_eq!(
        out(&f.clone, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert!(!holds(&f.clone, &root), "the clone is cut below main's tip");
    Forge {
        _dir: dir,
        theirs,
        root,
        unrelated,
    }
}

/// The app's cut of branch `branch` from `base` for this chat, as the broker answers it.
fn brokered_cut(f: &support::Fixture, branch: &str, base: &str) -> purlis_core::hookwire::Answer {
    purlis_core::gitbroker::answer(
        &f.plane,
        &purlis_core::gitbroker::Asker {
            chat: 7,
            cwd: Some(f.plane.join("workspaces").join(&f.ws)),
            persona: Some("builder".to_owned()),
            harnessed: true,
            unsandboxed: false,
            open: purlis_core::gitbroker::Open::FromAsker,
            roots_git_held: false,
            confined: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: Some(CHAT.to_owned()),
            live: None,
        },
        &purlis_core::hookwire::GitAsk {
            chat: 7,
            workspace: f.ws.clone(),
            alive: false,
            work: purlis_core::hookwire::GitWork::WorktreeCut {
                repo: f.repo.clone(),
                piece: "mine".to_owned(),
                branch: Some(branch.to_owned()),
                base: Some(base.to_owned()),
            },
        },
        &purlis_core::worktree::git::Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::now(),
    )
}

fn was_cut(answer: &purlis_core::hookwire::Answer) -> bool {
    matches!(answer, purlis_core::hookwire::Answer::Said { code: 0, .. })
}

#[test]
fn a_chat_s_cut_in_a_tip_only_clone_fetches_its_base_and_its_branch_and_no_other_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = a_tip_only_clone(&f);
    // Main moves on the forge after the clone was cut: the cut starts from where it is now.
    let main = commit_in(&forge.theirs, "newer.txt");
    support::git(&forge.theirs, &["push", "-q", "origin", "main"]);

    let answer = brokered_cut(&f, "fresh-name", "main");

    assert!(was_cut(&answer), "{answer:?}");
    let folder = f
        .plane
        .join("workspaces")
        .join(&f.ws)
        .join(".worktrees")
        .join(&f.repo)
        .join("mine");
    assert_eq!(out(&folder, &["rev-parse", "HEAD"]), main, "{answer:?}");
    assert_eq!(out(&f.clone, &["rev-parse", "origin/main"]), main);
    assert!(
        !holds(&f.clone, &forge.root),
        "the cut's fetch brought the history the clone was cut without"
    );
    let brought = forge
        .unrelated
        .iter()
        .filter(|tip| holds(&f.clone, tip))
        .count();
    assert_eq!(
        brought, 0,
        "the cut's fetch brought {brought} of {UNRELATED} branches it does not read"
    );
}

/// #8356 holds in a tip-only clone: the cut still asks the forge for its own branch's name, so
/// a name the forge has is refused though the clone never saw it.
#[test]
fn a_chat_s_cut_in_a_tip_only_clone_of_a_name_the_forge_has_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = a_tip_only_clone(&f);
    support::git(&forge.theirs, &["push", "-q", "origin", "main:theirs-pr"]);

    let answer = brokered_cut(&f, "theirs-pr", "main");

    assert!(
        !was_cut(&answer),
        "the cut took a name the forge has: {answer:?}"
    );
}
