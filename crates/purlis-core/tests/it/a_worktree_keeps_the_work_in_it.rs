// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The guards that decide whether work survives, and the verbs that report what they did.
//!
//! Every test here exists because a mutation of the guard it covers survived the first
//! adversarial sweep: twelve live guards were held by nothing, and `worktree::list` was not
//! executed by the whole crate's suite — a `panic!()` at its top left all eight test binaries
//! green.

use crate::support;

use purlis_core::worktree::{self, Base};

fn cut(f: &support::Fixture, piece: &str) -> worktree::Added {
    worktree::add(&f.plane, &f.ws, &f.repo, piece, None).expect("a piece is cut")
}

// ---------------------------------------------------------------------------------------
// Removal keeps work                                                                      #
// ---------------------------------------------------------------------------------------

#[test]
fn a_piece_with_uncommitted_changes_is_not_removed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    assert!(format!("{refusal}").contains("uncommitted"), "{refusal}");
    assert!(added.path.is_dir(), "and the tree is still there");
}

#[test]
fn a_piece_holding_commits_that_exist_nowhere_else_is_not_removed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    assert!(format!("{refusal}").contains("nowhere else"), "{refusal}");
    assert!(added.path.is_dir());
}

#[test]
fn a_piece_that_is_only_as_far_as_its_base_has_nothing_to_lose_and_goes() {
    purlis_core::unsteered!();
    // "Has no upstream" fires on a piece created a minute ago that has nothing to lose, and a
    // guard that fires on the harmless common case is how `--force` becomes a habit
    // (charter #104). The rule is commits reachable from NO OTHER REF.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    assert!(!added.path.exists());
}

#[test]
fn a_tree_charter_could_not_read_is_not_a_tree_charter_clears_for_deletion() {
    purlis_core::unsteered!();
    // Before charter #917 an unreadable tree fell through to `git worktree remove` as clean:
    // a failed `git status` writes nothing to stdout, and `""` reads as "no changes".
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    std::fs::write(added.path.join(".git"), "gitdir: /nonexistent/nowhere\n").unwrap();

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    let said = format!("{refusal}");
    // The DIRT sentence specifically: with `Dirt::Unknown` folded into `Clean` the removal
    // falls through to the unique-commits guard, which refuses for a different reason — and
    // a test that accepts either cannot tell the two apart.
    assert!(said.contains("uncommitted changes"), "{said}");
    assert!(added.path.exists(), "and nothing was removed");
}

#[test]
fn a_failure_to_read_unique_commits_says_that_and_not_something_else() {
    purlis_core::unsteered!();
    // Its own sentence. "Could not determine whether this holds uncommitted changes" is not
    // what failed, and a guard that stops a deletion for the wrong stated reason sends the
    // operator to look at the wrong thing.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    // A tree that is clean, in a repository git still recognises, whose REF GRAPH cannot be
    // walked: `rev-list --branches` meets a ref naming an object that is not there. Removing
    // `.git/refs` wholesale is too blunt — the repo stops being a repo and an earlier guard
    // answers instead, which is a test proving something other than it claims.
    std::fs::write(
        f.clone.join(".git/refs/heads/broken"),
        "0000000000000000000000000000000000000001\n",
    )
    .unwrap();

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    let said = format!("{refusal}");
    assert!(
        said.contains("exist nowhere else") || said.contains("could not determine"),
        "{said}"
    );
    assert!(added.path.exists());
}

#[test]
fn a_ref_only_the_folder_has_stops_its_removal() {
    purlis_core::unsteered!();
    // git keeps `refs/worktree/*` for one folder and deletes it with that folder; neither its
    // own guard nor a branch counts it (#1472).
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    support::git(&added.path, &["update-ref", "refs/worktree/kept", "HEAD"]);

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    assert!(
        matches!(refusal, worktree::Refusal::OwnState { .. }),
        "{refusal:?}"
    );
    assert!(
        format!("{refusal}").contains("refs/worktree/kept"),
        "{refusal}"
    );
    assert!(added.path.is_dir(), "and the folder is still there");
}

#[test]
fn a_commit_amended_away_does_not_stop_its_removal() {
    purlis_core::unsteered!();
    // Amended in the folder: only the folder's HEAD reflog still reaches the first try. That
    // is everyday work, not the folder's own state, so it stops no removal (#1472). The
    // amended commit is kept by another branch, so nothing else stops it either.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "first try");
    support::git(
        &added.path,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "--amend",
            "-m",
            "second try",
        ],
    );
    support::git(&added.path, &["branch", "kept", "HEAD"]);

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    assert!(!added.path.exists());
}

/// A folder whose branch was moved ahead under it with `git update-ref` from the clone, as the
/// steward lands a fix (#8089): the folder still holds the commit it last checked out, and the
/// branch now names a child of it that another branch (`landed`) keeps. Its path and that
/// first commit.
fn moved_ahead_under_it(f: &support::Fixture) -> (std::path::PathBuf, String) {
    moved_ahead_under_it_logging(f, None)
}

/// [`moved_ahead_under_it`], with the clone's `core.logAllRefUpdates` set first: what the
/// folder's HEAD reflog records differs between gits and settings (#8097), and the read must
/// not rest on it.
fn moved_ahead_under_it_logging(
    f: &support::Fixture,
    log_all_ref_updates: Option<&str>,
) -> (std::path::PathBuf, String) {
    if let Some(setting) = log_all_ref_updates {
        support::git(&f.clone, &["config", "core.logAllRefUpdates", setting]);
    }
    let added = cut(f, "piece");
    let sha = |tree: &std::path::Path, rev: &str| {
        String::from_utf8(support::git(tree, &["rev-parse", rev]).stdout)
            .unwrap()
            .trim()
            .to_owned()
    };
    f.commit(&added.path, "landed fix");
    let ahead = sha(&added.path, "HEAD");
    support::git(&added.path, &["reset", "-q", "--hard", "HEAD~1"]);
    let held = sha(&added.path, "HEAD");
    support::git(&f.clone, &["branch", "landed", &ahead]);
    let branch = format!("refs/heads/{}", added.branch);
    support::git(&f.clone, &["update-ref", &branch, &ahead, &held]);
    (added.path, held)
}

#[test]
fn a_folder_whose_branch_was_moved_ahead_under_it_and_holds_no_edit_goes() {
    purlis_core::unsteered!();
    // `git status` reads the moved branch against the folder's index as staged changes,
    // although nothing was edited there and every file is in a commit the branch reaches.
    let f = support::plane_with_clone("thing");
    let (path, _) = moved_ahead_under_it(&f);

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    assert!(!path.exists(), "the folder went");
    let tip = String::from_utf8(support::git(&f.clone, &["rev-parse", "piece"]).stdout).unwrap();
    let landed =
        String::from_utf8(support::git(&f.clone, &["rev-parse", "landed"]).stdout).unwrap();
    assert_eq!(tip, landed, "and the branch stays where it was moved");
}

#[test]
fn a_folder_whose_branch_moved_under_it_reads_as_holding_no_change() {
    purlis_core::unsteered!();
    // The read Tidy and Discard ask before they take a folder away says the same as the
    // removal does.
    let f = support::plane_with_clone("thing");
    moved_ahead_under_it(&f);

    let risk = worktree::standing::at_risk(&f.plane, &f.ws, &f.repo, "piece")
        .unwrap()
        .expect("the folder is there");

    assert_eq!(risk.changes, Some(Vec::new()), "{risk:?}");
}

#[test]
fn a_folder_whose_branch_moved_under_it_reads_as_holding_no_change_with_no_reflog_kept() {
    purlis_core::unsteered!();
    // With `core.logAllRefUpdates` off the folder's HEAD has no reflog at all, and its index
    // is all there is to read.
    let f = support::plane_with_clone("thing");
    moved_ahead_under_it_logging(&f, Some("false"));

    let risk = worktree::standing::at_risk(&f.plane, &f.ws, &f.repo, "piece")
        .unwrap()
        .expect("the folder is there");

    assert_eq!(risk.changes, Some(Vec::new()), "{risk:?}");
}

#[test]
fn a_folder_whose_branch_was_moved_ahead_under_it_goes_with_every_ref_update_logged() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let (path, _) = moved_ahead_under_it_logging(&f, Some("always"));

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    assert!(!path.exists(), "the folder went");
}

#[test]
fn a_folder_whose_branch_moved_under_it_with_a_staged_edit_and_no_reflog_is_not_removed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let (path, _) = moved_ahead_under_it_logging(&f, Some("false"));
    std::fs::write(path.join("staged.txt"), "staged, never committed\n").unwrap();
    support::git(&path, &["add", "staged.txt"]);

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    assert!(
        matches!(refusal, worktree::Refusal::Uncommitted { .. }),
        "{refusal:?}"
    );
    assert!(
        path.join("staged.txt").is_file(),
        "and the edit is still there"
    );
}

#[test]
fn a_folder_whose_branch_moved_under_it_with_an_edit_in_it_is_not_removed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let (path, _) = moved_ahead_under_it(&f);
    std::fs::write(path.join("README.md"), "edited by hand\n").unwrap();

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    match &refusal {
        worktree::Refusal::Uncommitted { changes, .. } => {
            assert!(
                changes.iter().any(|c| c.ends_with("README.md")),
                "{changes:?}"
            );
        }
        other => panic!("refused for another reason: {other:?}"),
    }
    assert!(path.is_dir(), "and the folder is still there");
}

#[test]
fn a_folder_whose_branch_moved_under_it_with_a_staged_edit_in_it_is_not_removed() {
    purlis_core::unsteered!();
    // A staged edit lives only in the folder's index: the index no longer reads as the commit
    // the folder last checked out, so none of what `git status` says is set aside.
    let f = support::plane_with_clone("thing");
    let (path, _) = moved_ahead_under_it(&f);
    std::fs::write(path.join("staged.txt"), "staged, never committed\n").unwrap();
    support::git(&path, &["add", "staged.txt"]);

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    match &refusal {
        worktree::Refusal::Uncommitted { changes, .. } => {
            assert!(
                changes.iter().any(|c| c.ends_with("staged.txt")),
                "{changes:?}"
            );
        }
        other => panic!("refused for another reason: {other:?}"),
    }
    assert!(
        path.join("staged.txt").is_file(),
        "and the edit is still there"
    );
}

#[test]
fn a_folder_whose_branch_was_moved_to_a_commit_not_after_its_own_is_not_removed() {
    purlis_core::unsteered!();
    // Moved to a commit that does not hold the folder's own: its files are in no commit the
    // branch reaches, so the difference is still the folder's to lose.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "only here");
    support::git(&f.clone, &["branch", "kept", &added.branch]);
    let branch = format!("refs/heads/{}", added.branch);
    support::git(&f.clone, &["update-ref", &branch, "main"]);

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap_err();

    assert!(
        matches!(refusal, worktree::Refusal::Uncommitted { .. }),
        "{refusal:?}"
    );
    assert!(added.path.is_dir());
}

#[test]
fn forcing_is_how_the_operator_says_to_discard_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", true, false).unwrap();

    assert!(!added.path.exists());
}

#[test]
fn removing_a_piece_keeps_its_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");

    worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    let branches =
        String::from_utf8(support::git(&f.clone, &["branch", "--list", "piece"]).stdout).unwrap();
    assert!(
        branches.contains("piece"),
        "a branch costs nothing; a deleted one costs a reflog hunt"
    );
}

// ---------------------------------------------------------------------------------------
// `list` — which nothing in the suite used to execute at all                              #
// ---------------------------------------------------------------------------------------

#[test]
fn a_workspace_lists_its_own_pieces_and_no_others() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    cut(&f, "mine");
    // git reports the clone itself, and any worktree registered anywhere on the machine.
    let elsewhere = tempfile::tempdir().unwrap();
    support::git(
        &f.clone,
        &[
            "worktree",
            "add",
            "-q",
            &elsewhere.path().join("theirs").display().to_string(),
            "-b",
            "theirs",
        ],
    );

    let listed = worktree::list(&f.plane, &f.ws, &f.repo).unwrap();

    let names: Vec<&str> = listed.iter().map(|p| p.piece.as_str()).collect();
    assert_eq!(names, ["mine"], "only what is under this workspace's root");
    assert_eq!(listed[0].branch.as_deref(), Some("mine"));
}

#[test]
fn a_repo_name_that_walks_out_never_reaches_git_through_list() {
    purlis_core::unsteered!();
    // `list` and `clone_dir` are public entry points that did not go through `path_for`, so
    // `repo` was joined straight on: `list(plane, ws, "../beta/repo")` ran git in another
    // workspace's clone.
    let f = support::plane_with_clone("thing");

    for bad in ["../beta/repo", "..", "a/b", "/etc"] {
        assert!(
            worktree::list(&f.plane, &f.ws, bad).is_err(),
            "repo {bad:?} must not be listed"
        );
    }
}

#[test]
fn a_registration_whose_directory_is_gone_is_cleared_without_pretending_to_check_a_tree() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    std::fs::remove_dir_all(&added.path).unwrap();

    let removed = worktree::remove(&f.plane, &f.ws, &f.repo, "piece", false, false).unwrap();

    assert!(removed.was_stale);
    assert!(worktree::list(&f.plane, &f.ws, &f.repo).unwrap().is_empty());
}

// ---------------------------------------------------------------------------------------
// What `add` records, and what `merge` does with it                                       #
// ---------------------------------------------------------------------------------------

#[test]
fn a_piece_records_the_branch_it_was_cut_from() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");

    assert_eq!(added.base, Base::Branch("main".into()));
    let recorded = support::git(
        &f.clone,
        &["config", "--get-all", "branch.piece.charterBase"],
    );
    assert_eq!(String::from_utf8(recorded.stdout).unwrap().trim(), "main");
}

#[test]
fn a_piece_cut_from_a_detached_head_records_the_commit_rather_than_nothing() {
    purlis_core::unsteered!();
    // The spec says the sha is recorded so `merge` can say what happened at cut time. Without
    // it, `merge` blamed the wrong cause — "a piece cut by the Python charter has no such
    // record" — for a piece this code cut a minute earlier.
    let f = support::plane_with_clone("thing");
    support::git(&f.clone, &["checkout", "-q", "--detach"]);

    let added = cut(&f, "piece");

    assert!(matches!(added.base, Base::Detached(_)), "{:?}", added.base);
    let recorded = support::git(
        &f.clone,
        &["config", "--get-all", "branch.piece.charterBase"],
    );
    let recorded = String::from_utf8(recorded.stdout).unwrap();
    assert!(recorded.trim().starts_with("detached:"), "{recorded:?}");

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();
    let said = format!("{refusal}");
    assert!(said.contains("detached HEAD"), "{said}");
    assert!(
        !said.contains("Python charter"),
        "it must not blame a cause charter can see is wrong: {said}"
    );
}

#[test]
fn a_branch_that_already_exists_is_refused_and_named() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    support::git(&f.clone, &["branch", "taken"]);

    let refusal = worktree::add(&f.plane, &f.ws, &f.repo, "taken", None).unwrap_err();

    let said = format!("{refusal}");
    assert!(said.contains("branch 'taken' already exists"), "{said}");
    assert!(said.contains("Pick another piece name"), "{said}");
}

#[test]
fn a_name_git_will_not_accept_is_refused_because_git_said_so() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");

    let refusal = worktree::add(&f.plane, &f.ws, &f.repo, "piece", Some("a..b")).unwrap_err();

    assert!(format!("{refusal}").contains("not a name git"), "{refusal}");
}

#[test]
fn a_piece_that_fast_forwards_lands_in_the_clone() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");

    let merged = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap();

    let head = String::from_utf8(support::git(&f.clone, &["rev-parse", "HEAD"]).stdout).unwrap();
    assert_eq!(head.trim(), merged.now);
    assert_ne!(merged.now, merged.was, "the clone's HEAD moved");
}

#[test]
fn a_merge_that_would_land_nothing_is_not_reported_as_a_merge() {
    purlis_core::unsteered!();
    // git says "Already up to date" at exit 0. Charter reporting that as a successful merge
    // is the lie the `@` case produced one level down.
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(
        format!("{refusal}").contains("nothing to land"),
        "{refusal}"
    );
}

#[test]
fn a_piece_that_does_not_fast_forward_is_refused_with_the_repair_in_the_worktree() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "theirs");
    f.commit(&f.clone, "mine");
    let before = String::from_utf8(support::git(&f.clone, &["rev-parse", "HEAD"]).stdout).unwrap();

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    let said = format!("{refusal}");
    assert!(said.contains("does not fast-forward"), "{said}");
    assert!(
        said.contains(&added.path.display().to_string()),
        "the repair runs where the conflicts belong: {said}"
    );
    let after = String::from_utf8(support::git(&f.clone, &["rev-parse", "HEAD"]).stdout).unwrap();
    assert_eq!(before, after, "and the clone's HEAD did not move");
}

#[test]
fn two_recorded_bases_are_a_refusal_and_not_a_last_one_wins() {
    purlis_core::unsteered!();
    // `.git/config` is writable by anything in the clone, and `git config --get` returns the
    // LAST value at exit 0 with no warning.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");
    support::git(
        &f.clone,
        &["config", "--add", "branch.piece.charterBase", "evil"],
    );

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(format!("{refusal}").contains("more than one"), "{refusal}");
}

#[test]
fn a_piece_with_no_recorded_base_says_so_rather_than_calling_it_foreign() {
    purlis_core::unsteered!();
    // Python charter records no charterBase, so every Python-cut piece is in this state for
    // the whole cutover.
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");
    support::git(
        &f.clone,
        &["config", "--unset-all", "branch.piece.charterBase"],
    );

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    let said = format!("{refusal}");
    assert!(said.contains("was not recorded"), "{said}");
    assert!(!said.contains("did not cut"), "{said}");
}

#[test]
fn a_clone_that_is_not_on_the_recorded_base_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");
    support::git(&f.clone, &["switch", "-q", "-c", "elsewhere"]);

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    let said = format!("{refusal}");
    assert!(said.contains("cut from 'main'"), "{said}");
    assert!(said.contains("switch main"), "{said}");
}

#[test]
fn a_dirty_clone_is_refused_because_a_merge_writes_into_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let added = cut(&f, "piece");
    f.commit(&added.path, "work");
    std::fs::write(f.clone.join("README.md"), "changed\n").unwrap();

    let refusal = worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(format!("{refusal}").contains("uncommitted"), "{refusal}");
}

// ---------------------------------------------------------------------------------------
// The plane's own shape                                                                   #
// ---------------------------------------------------------------------------------------

#[test]
fn a_plane_that_relocates_its_worktree_root_is_refused_by_name_in_every_verb() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");
    std::fs::write(
        f.plane.join("charter.toml"),
        "schema = 1\n[plane]\nworktrees = \"../charter.worktrees\"\n",
    )
    .unwrap();

    for said in [
        format!(
            "{}",
            worktree::add(&f.plane, &f.ws, &f.repo, "other", None).unwrap_err()
        ),
        format!("{}", worktree::list(&f.plane, &f.ws, &f.repo).unwrap_err()),
        format!(
            "{}",
            worktree::remove(&f.plane, &f.ws, &f.repo, "piece", true, false).unwrap_err()
        ),
        format!(
            "{}",
            worktree::merge(&f.plane, &f.ws, &f.repo, "piece").unwrap_err()
        ),
    ] {
        assert!(said.contains("[plane] worktrees"), "{said}");
        assert!(said.contains("unset"), "the repair is named: {said}");
    }
}

#[test]
fn a_directory_that_is_not_a_git_repository_is_refused_with_the_repair() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    std::fs::create_dir_all(f.workspace().join("notarepo")).unwrap();

    let refusal = worktree::add(&f.plane, &f.ws, "notarepo", "piece", None).unwrap_err();

    assert!(
        format!("{refusal}").contains("not a git repository"),
        "{refusal}"
    );
}

#[test]
fn a_workspace_that_is_a_committed_symlink_out_of_the_plane_cuts_nothing() {
    purlis_core::unsteered!();
    // charter #442: a committed `workspaces/<legal-name> -> elsewhere` travels to every
    // machine that clones the plane. Canonicalising the workspace directory would follow it
    // and move the whole boundary with it — the worktree would be checked out outside the
    // plane while the operator is told it is inside.
    let f = support::plane_with_clone("thing");
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("thing")).unwrap();
    support::git(
        &outside.path().join("thing"),
        &["init", "-q", "-b", "main", "."],
    );
    let ghost = f.plane.join("workspaces").join("ghost");
    std::os::unix::fs::symlink(outside.path(), &ghost).unwrap();

    let refusal = worktree::add(&f.plane, "ghost", "thing", "piece", None).unwrap_err();

    assert!(
        !outside.path().join(".worktrees").exists(),
        "nothing was created outside the plane: {refusal}"
    );
}

#[test]
fn a_piece_that_never_existed_is_no_such_piece_even_beside_a_stale_one() {
    purlis_core::unsteered!();
    // Only the stale registration of THIS piece is pruned. The red light for a mutation that
    // takes any stale registration, or any piece of that name, for the one asked about.
    let f = support::plane_with_clone("thing");
    let gone = cut(&f, "gone");
    std::fs::remove_dir_all(&gone.path).unwrap();

    let refusal = worktree::remove(&f.plane, &f.ws, &f.repo, "ghost", false, false).unwrap_err();

    assert!(
        matches!(refusal, worktree::Refusal::NoSuchPiece { .. }),
        "{refusal}"
    );
    let still = worktree::list(&f.plane, &f.ws, &f.repo).unwrap();
    assert!(
        still
            .iter()
            .any(|p| p.piece == "gone" && p.prunable.is_some()),
        "and the other piece's registration is untouched: {still:?}"
    );
}

#[test]
fn a_live_piece_with_no_layer_is_listed_as_unwired() {
    purlis_core::unsteered!();
    // A plane with nothing to carry writes no record, so the piece has none: it is live and
    // it is not wired. The red light for a mutation that reads "live" alone as wired.
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");

    let pieces = worktree::list(&f.plane, &f.ws, &f.repo).unwrap();

    let row = pieces.iter().find(|p| p.piece == "piece").unwrap();
    assert!(row.prunable.is_none());
    assert!(!row.wired, "{row:?}");
}
