// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10067: a runner's clone holds its tip alone (#10022), and a branch folder in it is fetched
//! and pushed without asking the forge for the history it was cut without.
//!
//! git sends a shallow clone the whole history of every ref that does not descend from what it
//! holds. A plain fetch of the remote asks for every branch, so on a forge with many branches it
//! asked for nearly the whole repository, and `purlis worktree update --fetch-only` on a pool
//! took longer than git's 120 s.

use super::*;

/// The commit of the first history of the forge, and of a branch of it that parts from `main`
/// below the tip the clone is cut to: a ref that does not descend from what the clone holds.
struct Below {
    root: String,
    side: String,
}

/// The forge with some history under `main` and a branch `old-side` that parts from it below
/// `main`'s tip, and the world's clone made again as a runner's: `main`'s tip alone, its history
/// cut below it, and `origin` fetching every branch, as a clone's remote does by default.
fn a_shallow_tip(w: &World) -> Below {
    let root = out(&w.theirs, &["rev-parse", "HEAD"]);
    for n in 0..4 {
        w.they_commit(&format!("history-{n}.txt"), "history\n");
    }
    git(&w.theirs, &["checkout", "-q", "-b", "old-side", "HEAD~2"]);
    commit_in(&w.theirs, "side.txt", "side\n");
    git(&w.theirs, &["push", "-q", "origin", "HEAD:old-side"]);
    let side = out(&w.theirs, &["rev-parse", "HEAD"]);
    git(&w.theirs, &["checkout", "-q", "main"]);

    std::fs::remove_dir_all(&w.clone).unwrap();
    let url = format!("file://{}", w.forge.display());
    let parent = w.clone.parent().unwrap();
    git(
        parent,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "main",
            &url,
            w.clone.to_str().unwrap(),
        ],
    );
    // `--depth` fetches one branch from then on: a runner's clone fetches them all.
    git(&w.clone, &["remote", "set-branches", "origin", "*"]);
    assert_eq!(
        out(&w.clone, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert!(!holds(&w.clone, &root), "the clone is cut below main's tip");
    Below { root, side }
}

#[test]
fn a_branch_folder_in_a_tip_alone_fetches_its_base_and_pushes_without_the_history_below_it() {
    purlis_core::unsteered!();
    let w = world();
    let below = a_shallow_tip(&w);
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    w.they_commit("newer.txt", "newer\n");
    let theirs = forge_has(&w, "main");

    let (code, said) = update(&w, "p1", &UpdateStep::FetchOnly, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "origin/main"]), theirs);
    assert!(
        !holds(&w.clone, &below.root),
        "the fetch brought the history the clone was cut without"
    );
    assert!(
        !holds(&w.clone, &below.side),
        "the fetch brought a branch the folder does not read"
    );

    commit_in(&piece, "mine.txt", "mine\n");
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
    assert!(
        !holds(&w.clone, &below.root),
        "the push's fetch brought the history the clone was cut without"
    );
}

/// The clone cut to `tip` alone, as a runner's is after a first send of a branch folder (#10022):
/// `tip` in its `shallow` file, no branch but the folder's, and nothing below `tip` held.
fn cut_to(w: &World, tip: &str) {
    git(&w.clone, &["checkout", "-q", "--detach", tip]);
    for gone in ["refs/heads/main", "refs/remotes/origin/main"] {
        git(&w.clone, &["update-ref", "-d", gone]);
    }
    std::fs::write(w.clone.join(".git").join("shallow"), format!("{tip}\n")).unwrap();
    git(&w.clone, &["reflog", "expire", "--expire=now", "--all"]);
    git(&w.clone, &["gc", "-q", "--prune=now"]);
}

#[test]
fn a_tip_one_commit_ahead_of_an_older_main_is_rebased_onto_main_moved_since_and_pushed() {
    purlis_core::unsteered!();
    let w = world();
    for n in 0..3 {
        w.they_commit(&format!("history-{n}.txt"), "history\n");
    }
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    let older_main = out(&piece, &["rev-parse", "HEAD"]);
    commit_in(&piece, "mine.txt", "mine\n");
    let tip = out(&piece, &["rev-parse", "HEAD"]);
    cut_to(&w, &tip);
    assert!(
        !holds(&w.clone, &older_main),
        "the clone holds the tip alone"
    );
    // Main moves since, in a file the tip has too: replaying the tip as though it stood on
    // nothing would conflict on it.
    w.they_commit("shared.txt", "a\nb\nc\nmoved on main\n");
    let main = forge_has(&w, "main");

    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD^"]), main, "{said}");
    assert_eq!(
        out(&piece, &["log", "--format=%s", &format!("{main}..HEAD")]),
        "mine.txt",
        "only the folder's own commit is replayed"
    );
    assert!(
        std::fs::read_to_string(piece.join("shared.txt"))
            .unwrap()
            .contains("moved on main")
    );

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
    assert_eq!(out(&w.forge, &["rev-parse", "p1^"]), main);
}

/// A pull request's branch `p1`, pushed, in a clone cut as a runner's is for a chat on it
/// (#10313): the branch's tip alone, no remote-tracking branch, and no record of its base. The
/// forge's `main` has moved on since. Answers the folder and `main`'s commit.
fn a_pull_requests_branch_on_a_runner(w: &World) -> (std::path::PathBuf, String) {
    for n in 0..3 {
        w.they_commit(&format!("history-{n}.txt"), "history\n");
    }
    let (code, cut) = add(w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");
    let (code, said) = push(w, "p1");
    assert_eq!(code, 0, "{said}");
    cut_to(w, &out(&piece, &["rev-parse", "HEAD"]));
    git(&w.clone, &["update-ref", "-d", "refs/remotes/origin/p1"]);
    git(&w.clone, &["config", "--unset", "branch.p1.charterBase"]);
    w.they_commit("newer.txt", "newer\n");
    assert_eq!(
        out(&w.clone, &["for-each-ref", "refs/remotes"]),
        "",
        "the clone starts with no branch of the remote's"
    );
    (piece, forge_has(w, "main"))
}

#[test]
fn a_fetch_alone_in_a_tip_with_no_recorded_base_brings_the_remotes_default_and_says_so() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, main) = a_pull_requests_branch_on_a_runner(&w);

    let (code, said) = update(&w, "p1", &UpdateStep::FetchOnly, &Reach::default());

    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "origin/main"]), main);
    assert_eq!(
        out(&piece, &["rev-parse", "origin/p1"]),
        forge_has(&w, "p1")
    );
    for fetched in ["origin/main", "origin/p1"] {
        assert!(said.contains(fetched), "{said}");
    }
}

#[test]
fn a_tip_alone_merges_the_remotes_main_named_as_the_remotes_and_pushes_without_force() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, main) = a_pull_requests_branch_on_a_runner(&w);
    let before = forge_has(&w, "p1");
    let merge = UpdateStep::Merge {
        base: Some("origin/main".to_owned()),
        take_base_baselines: false,
    };

    let (code, said) = update(&w, "p1", &merge, &Reach::default());

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["log", "-1", "--format=%P"]),
        format!("{before} {main}"),
        "the branch as it was pushed, and main, are the merge's two parents"
    );
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

/// A value purlis's scan refuses, spelled so this file holds none.
fn a_token() -> String {
    format!("ghp_{}", "aB3dE5gH7".repeat(4))
}

/// **#10175: a push from a clone cut to its tip reads only the commits the remote lacks**,
/// measured against `main` as the push fetches it. `main` has moved on since the clone was cut,
/// so the push's fetch of `main`'s tip alone holds nothing the folder's branch reaches, and the
/// scan walked the branch down to the commit the clone was cut at, which a cut clone shows as a
/// root: every file the forge already had, read as added. On a runner that took longer than git
/// may, and a value the forge has had all along stopped the push.
#[test]
fn a_push_from_a_tip_alone_reads_only_what_the_forge_lacks_once_main_has_moved_on() {
    purlis_core::unsteered!();
    let w = world();
    w.they_commit("old.env", &format!("TOKEN={}\n", a_token()));
    a_shallow_tip(&w);
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    let cut_at = out(&piece, &["rev-parse", "HEAD"]);
    // The premise: the folder is cut at a commit the clone holds as its edge, a root to git,
    // whose files hold the value the forge already has.
    assert!(
        std::fs::read_to_string(w.clone.join(".git").join("shallow"))
            .unwrap()
            .contains(&cut_at),
        "the folder's base is not the clone's edge"
    );
    assert!(piece.join("old.env").exists());
    w.they_commit("newer.txt", "newer\n");
    commit_in(&piece, "one.txt", "one\n");
    commit_in(&piece, "two.txt", "two\n");

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}
