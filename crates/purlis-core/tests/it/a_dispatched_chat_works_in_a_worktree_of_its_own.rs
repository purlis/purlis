// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A dispatch may give its persona chat a worktree of its own, on a branch of its own (#1453).
//!
//! These hold the core's half against real git: what the worktree is called and where it is
//! cut, that two tasks never share a folder or a branch, what the brokered route refuses, that
//! purlis merges nothing by itself, what the person's own merge lands and what it refuses
//! (#1511), what a discard takes and that it never takes a commit, and when
//! purlis takes a merged worktree away by itself. The app's half, which chat it starts there and what its record
//! and report say, is `app/src-tauri/src/handoff.rs`'s tests.

use crate::support;

use std::path::Path;

use purlis_core::chatpiece::Cut;
use purlis_core::dispatchplace::{
    self, Discarded, Ground, LeftIn, NotDeleted, NotDone, NotMerged, Refused, Repo, Tidied, Tree,
    Where,
};
use purlis_core::dispatchrecord::{self, Kept, Removed};
use purlis_core::finished::{Forges, Request};
use purlis_core::worktree::{self, git::Isolated, standing};

/// The repo of `f`'s one clone, as a dispatch from a chat standing in it resolves it.
fn repo(f: &support::Fixture) -> Repo {
    Repo {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: None,
        from_default: false,
        on: None,
        branch: None,
    }
}

/// A worktree cut for the task `task` of a dispatch purlis just minted.
fn cut(f: &support::Fixture, task: &str) -> purlis_core::chatpiece::Cut {
    cut_for(f, task, &dispatchrecord::mint())
}

/// A worktree cut for the task `task` of dispatch `id`.
fn cut_for(f: &support::Fixture, task: &str, id: &str) -> purlis_core::chatpiece::Cut {
    dispatchplace::cut(&f.plane, &repo(f), task, id, &Isolated::default())
        .expect("the worktree is cut")
}

fn tree(cut: &purlis_core::chatpiece::Cut) -> Tree {
    Tree {
        workspace: cut.workspace.clone(),
        repo: cut.repo.clone(),
        piece: cut.piece.clone(),
        branch: Some(cut.branch.clone()),
        there_before: false,
    }
}

/// Whether the clone has `branch`, asked without `support::git`, which asserts success.
fn has_branch(f: &support::Fixture, branch: &str) -> bool {
    let mut ask = support::unsigned();
    ask.arg("-C").arg(&f.clone).args([
        "show-ref",
        "--verify",
        "--quiet",
        &format!("refs/heads/{branch}"),
    ]);
    purlis_core::forklock::output(&mut ask)
        .expect("git runs")
        .status
        .success()
}

/// What the clone's `main` points at.
fn main_at(f: &support::Fixture) -> String {
    String::from_utf8_lossy(&support::git(&f.clone, &["rev-parse", "refs/heads/main"]).stdout)
        .trim()
        .to_owned()
}

#[test]
fn two_worktree_tasks_from_one_asker_never_share_a_folder_or_a_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");

    // The same asker, the same repo, the same task name, twice.
    let first = cut(&f, "check the queue");
    let second = cut(&f, "check the queue");

    assert_ne!(first.path, second.path);
    assert_ne!(first.branch, second.branch);
    assert_ne!(first.piece, second.piece);
    for one in [&first, &second] {
        // Under purlis's own folder for the workspace's worktrees, named for the task.
        assert_eq!(
            one.path.parent(),
            Some(f.workspace().join(".worktrees/api").as_path())
        );
        assert!(one.piece.starts_with("check-the-queue-"), "{}", one.piece);
        assert_eq!(one.branch, one.piece, "the branch is the folder's name");
        assert!(one.path.join("README.md").is_file());
        assert!(has_branch(&f, &one.branch));
        assert_eq!(one.base, worktree::Base::Branch("main".to_owned()));
    }
}

#[test]
fn a_worktree_is_cut_from_the_repo_the_asking_chat_works_in_wherever_in_it_that_chat_stands() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    std::fs::create_dir_all(f.clone.join("src/deep")).unwrap();
    let own = cut(&f, "the asker's own");

    for cwd in [f.clone.clone(), f.clone.join("src/deep")] {
        assert_eq!(
            dispatchplace::ground(&f.plane, Some(Where::Worktree(None)), None, Some(&cwd)),
            Ok(Ground::Worktree(repo(&f))),
            "{}",
            cwd.display()
        );
    }
    // A chat that itself works in a worktree: its repo is the clone that was cut from, and
    // the worktree it stands in is named, for its task to be cut from (#1472).
    assert_eq!(
        dispatchplace::ground(&f.plane, Some(Where::Worktree(None)), None, Some(&own.path)),
        Ok(Ground::Worktree(Repo {
            piece: Some(own.piece.clone()),
            ..repo(&f)
        }))
    );
    // A workspace's own folder works in its one clone, cut as `purlis worktree add` cuts
    // (#3903).
    assert_eq!(
        dispatchplace::ground(
            &f.plane,
            Some(Where::Worktree(None)),
            None,
            Some(&f.workspace())
        ),
        Ok(Ground::Worktree(Repo {
            from_default: true,
            on: None,
            branch: None,
            ..repo(&f)
        }))
    );
    // And the project's root and the worktrees' folder are no repo.
    for cwd in [
        f.plane.clone(),
        f.workspace().join(".worktrees"),
        f.workspace().join(".worktrees/api"),
    ] {
        assert_eq!(
            dispatchplace::ground(&f.plane, Some(Where::Worktree(None)), None, Some(&cwd)),
            Err(Refused::NotInARepo),
            "{}",
            cwd.display()
        );
    }
}

#[test]
fn a_folder_already_where_the_worktree_would_go_is_a_refusal_and_is_left_alone() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let id = dispatchrecord::mint();
    let piece = dispatchplace::piece_name("check the queue", &id);
    let stray = worktree::path_for(&f.plane, &f.ws, &f.repo, &piece).unwrap();
    std::fs::create_dir_all(&stray).unwrap();
    std::fs::write(stray.join("notes.txt"), "mine\n").unwrap();

    let refused = dispatchplace::cut(
        &f.plane,
        &repo(&f),
        "check the queue",
        &id,
        &Isolated::default(),
    )
    .expect_err("never the next free name, and never a folder purlis did not make");

    let said = refused.say();
    assert!(
        said.starts_with(&format!(
            "purlis could not cut a worktree for this task: something is already at the \
             folder '{piece}' would take in api"
        )),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(stray.join("notes.txt")).unwrap(),
        "mine\n"
    );
    assert!(!has_branch(&f, &piece), "no branch was cut for it");

    // And a branch already carrying that name is refused the same way, with no folder made.
    let other = dispatchrecord::mint();
    let taken = dispatchplace::piece_name("check the queue", &other);
    support::git(&f.clone, &["branch", &taken]);
    let refused = dispatchplace::cut(
        &f.plane,
        &repo(&f),
        "check the queue",
        &other,
        &Isolated::default(),
    )
    .expect_err("the branch is taken");
    assert!(
        refused.say().contains("already exists in api"),
        "{refused:?}"
    );
    assert!(
        worktree::path_for(&f.plane, &f.ws, &f.repo, &taken)
            .unwrap()
            .symlink_metadata()
            .is_err()
    );
}

#[test]
fn a_repo_whose_own_config_names_a_program_is_refused_by_the_broker_and_nothing_is_cut() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    // What a chat that can write the clone's config could have left: a filter git would run,
    // outside any sandbox, at the checkout a `worktree add` makes.
    support::git(&f.clone, &["config", "filter.x.smudge", "cat"]);

    let refused = dispatchplace::cut(
        &f.plane,
        &repo(&f),
        "check the queue",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
    .expect_err("the brokered route refuses the repository");

    let said = refused.say();
    assert!(
        said.starts_with("purlis could not cut a worktree for this task: "),
        "{said}"
    );
    assert!(said.contains("sets `filter.x.smudge` ("), "{said}");
    assert!(
        said.contains(
            "which names a program git would run outside the chat's sandbox, so the app will \
             not run git there for the chat."
        ),
        "{said}"
    );
    assert!(
        !f.workspace().join(".worktrees").exists(),
        "nothing was cut"
    );
}

#[test]
fn a_dirty_clone_s_changes_stay_behind_and_the_cut_says_so() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    std::fs::write(f.clone.join("README.md"), "the asker's unsaved work\n").unwrap();

    let cut = cut(&f, "check the queue");

    assert_eq!(
        std::fs::read_to_string(cut.path.join("README.md")).unwrap(),
        "one\n",
        "the worktree holds what is committed, never the asking chat's unsaved changes"
    );
    let notes: Vec<String> = cut.notes.iter().map(worktree::Note::in_window).collect();
    assert!(
        notes.iter().any(|note| note
            == "api has uncommitted changes. They stay where they are, and the new branch \
                does not have them."),
        "{notes:?}"
    );
    // The asking chat's own tree is as it left it.
    assert_eq!(
        std::fs::read_to_string(f.clone.join("README.md")).unwrap(),
        "the asker's unsaved work\n"
    );
}

#[test]
fn a_worktree_whose_chat_did_not_start_is_taken_back_folder_and_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");

    let undone = dispatchplace::take_back(&f.plane, &cut, &Isolated::default());

    assert_eq!(undone, Ok(purlis_core::chatpiece::Undone::Gone));
    assert!(cut.path.symlink_metadata().is_err());
    assert!(!has_branch(&f, &cut.branch));
}

/// A removal that was stopped part-way (its time limit, a restart) leaves the folder there with
/// some of its files gone. Those deletions are nobody's work, so the take-back finishes it
/// (#10245).
#[test]
fn a_take_back_finishes_a_folder_an_earlier_removal_left_half_gone() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    std::fs::remove_file(cut.path.join("README.md")).unwrap();

    let undone = dispatchplace::take_back(&f.plane, &cut, &Isolated::default());

    assert_eq!(undone, Ok(purlis_core::chatpiece::Undone::Gone));
    assert!(cut.path.symlink_metadata().is_err());
    assert!(!has_branch(&f, &cut.branch));
}

/// A half-removed folder that also holds something new is kept, as any folder with work in it
/// is: only what is certainly nobody's goes.
#[test]
fn a_half_gone_folder_with_a_new_file_in_it_is_kept_by_the_take_back() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    std::fs::remove_file(cut.path.join("README.md")).unwrap();
    std::fs::write(cut.path.join("notes.txt"), "mine\n").unwrap();

    let undone = dispatchplace::take_back(&f.plane, &cut, &Isolated::default());

    assert!(undone.is_err(), "{undone:?}");
    assert_eq!(
        std::fs::read_to_string(cut.path.join("notes.txt")).unwrap(),
        "mine\n"
    );
    assert!(has_branch(&f, &cut.branch));
}

/// Which repository a branch's folder belongs to is purlis's own record, and the folder only
/// confirms it (D-1453-27): a folder that names another git directory is refused by every look
/// purlis takes at it and by every removal, and no git runs in it.
#[test]
fn a_folder_that_names_another_git_directory_is_refused_by_every_look_and_removal() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    let pointer = cut.path.join(".git");
    let honest = std::fs::read_to_string(&pointer).unwrap();

    // A repository made inside the folder, and the folder's `.git` line turned to name it.
    let planted = cut.path.join("planted");
    std::fs::create_dir_all(&planted).unwrap();
    support::git(&planted, &["init", "-q"]);
    let ran = f.plane.join("a-program-ran");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // What that repository's own settings could name: a program a `status` there runs.
        let program = f.plane.join("program.sh");
        std::fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        support::git(
            &planted,
            &["config", "core.fsmonitor", &program.display().to_string()],
        );
    }
    std::fs::remove_file(&pointer).unwrap();
    std::fs::write(
        &pointer,
        format!("gitdir: {}\n", planted.join(".git").display()),
    )
    .unwrap();

    let said = format!(
        "The folder of '{}' is no longer wired to the branch purlis cut it on, so purlis will \
         not run git in it; nothing was changed, and deleting the folder yourself leaves the \
         branch where it is.",
        cut.piece
    );
    let isolation = Isolated::default();
    // What a discard would take, the read the window makes first.
    assert_eq!(
        dispatchplace::at_risk(&f.plane, &tree(&cut), &isolation),
        Err(NotDone::Git(said.clone()))
    );
    // The discard itself.
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&cut), &isolation),
        Err(NotDone::Git(said.clone()))
    );
    // The look purlis takes by itself when a chat is closed and when the project opens.
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &isolation, Forges::none()),
        Tidied::Kept
    );
    // And taking back a cut whose chat did not start.
    assert_eq!(
        dispatchplace::take_back(&f.plane, &cut, &isolation),
        Err(said)
    );

    assert!(cut.path.join("README.md").is_file(), "the folder stands");
    assert!(planted.join(".git").is_dir(), "and what is in it");
    assert!(has_branch(&f, &cut.branch), "and its branch");
    assert!(!ran.exists(), "no git ran against the planted repository");

    // The line git wrote, back: the same looks answer, and the untouched folder is tidied.
    std::fs::remove_dir_all(&planted).unwrap();
    std::fs::remove_file(&pointer).unwrap();
    std::fs::write(&pointer, honest).unwrap();
    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &isolation)
        .expect("git answers")
        .expect("the folder is there");
    assert_eq!(risk.branch.as_deref(), Some(cut.branch.as_str()));
    assert_eq!(risk.changes, Some(Vec::new()));
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &isolation, Forges::none()),
        Tidied::Removed
    );
    assert!(cut.path.symlink_metadata().is_err());
}

/// Every git call purlis runs in a branch's folder is given the folder's git directory and the
/// folder itself, so git discovers nothing there (D-1453-27): a `.git` line that still names
/// the right directory is all that is read from the folder.
#[test]
fn the_reads_of_a_branch_s_folder_answer_from_the_git_directory_the_clone_keeps_for_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");
    std::fs::write(cut.path.join("scratch.txt"), "not committed\n").unwrap();

    let git_dir = std::fs::canonicalize(f.clone.join(".git")).unwrap();
    let own = worktree::pointer::verified(&git_dir, &cut.path, &cut.piece)
        .expect("the folder names its own git directory");
    assert_eq!(own, git_dir.join("worktrees").join(&cut.piece));

    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .expect("git answers")
        .expect("the folder is there");
    assert_eq!(risk.branch.as_deref(), Some(cut.branch.as_str()));
    assert_eq!(risk.changes, Some(vec!["?? scratch.txt".to_owned()]));
    assert_eq!(risk.unmerged, Some(1));
    assert!(risk.commits[0].ends_with(" fix"), "{:?}", risk.commits);
}

#[test]
fn nothing_a_worktree_task_commits_reaches_the_branch_it_was_cut_from() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let before = main_at(&f);
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");

    // Its chat closed, and the project was opened again: purlis looked, and merged nothing.
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &Isolated::default(), Forges::none()),
        Tidied::Kept
    );
    assert_eq!(main_at(&f), before, "main is where it was");
    assert!(cut.path.join("fix").is_file(), "the worktree is kept");
    assert!(has_branch(&f, &cut.branch));
    assert!(!f.clone.join("fix").exists());
}

#[test]
fn what_goes_with_a_discarded_folder_is_named_before_anything_is_removed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");
    std::fs::write(cut.path.join("scratch.txt"), "not committed\n").unwrap();
    std::fs::write(cut.path.join("README.md"), "edited\n").unwrap();
    // And what git ignores there, which no guard counts and a removal still deletes.
    std::fs::write(cut.path.join(".gitignore"), "build/\n").unwrap();
    std::fs::create_dir_all(cut.path.join("build")).unwrap();
    std::fs::write(cut.path.join("build/out.o"), "built\n").unwrap();

    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .expect("git answers")
        .expect("the folder is there");

    assert_eq!(risk.branch.as_deref(), Some(cut.branch.as_str()));
    // Every untracked file by its own path: a new folder is not one line (fold-in 3).
    std::fs::create_dir_all(cut.path.join("notes/deep")).unwrap();
    std::fs::write(cut.path.join("notes/a.md"), "a\n").unwrap();
    std::fs::write(cut.path.join("notes/deep/b.md"), "b\n").unwrap();
    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .expect("git answers")
        .expect("the folder is there");
    let mut changes = risk.changes.clone().expect("git said");
    changes.sort();
    assert_eq!(
        changes,
        [
            " M README.md",
            "?? .gitignore",
            "?? notes/a.md",
            "?? notes/deep/b.md",
            "?? scratch.txt"
        ]
    );
    // A folder ignored whole is one entry, never its every file.
    assert_eq!(risk.ignored, Some(vec!["build/".to_owned()]));
    assert_eq!(risk.unmerged, Some(1));
    assert_eq!(risk.commits.len(), 1);
    assert!(risk.commits[0].ends_with(" fix"), "{:?}", risk.commits);
    assert!(!risk.nothing());
    // Reading it removed nothing.
    assert!(cut.path.join("scratch.txt").is_file());
    assert!(cut.path.join("build/out.o").is_file());
    assert!(has_branch(&f, &cut.branch));

    // A worktree with nothing on it has nothing to lose, and one that is gone has no answer.
    let clean = self::cut(&f, "nothing done");
    let risk = dispatchplace::at_risk(&f.plane, &tree(&clean), &Isolated::default())
        .unwrap()
        .unwrap();
    assert!(risk.nothing(), "{risk:?}");
    assert_eq!(risk.ignored, Some(Vec::new()));
    let gone = Tree {
        piece: "never-cut-00000000".to_owned(),
        ..tree(&clean)
    };
    assert_eq!(
        dispatchplace::at_risk(&f.plane, &gone, &Isolated::default()),
        Ok(None)
    );
}

#[test]
fn commits_made_on_no_branch_are_named_as_what_a_discard_would_lose() {
    purlis_core::unsteered!();
    // #1453 review, M2. A discard keeps the branch purlis cut. A folder its chat detached, or
    // switched to another branch, is not on that branch: what it committed on no branch is
    // reachable from nothing once the folder is gone, and the read says so.
    let f = support::plane_with_clone("api");
    let detached = cut(&f, "detached work");
    support::git(&detached.path, &["switch", "-q", "--detach"]);
    f.commit(&detached.path, "orphan");

    let risk = dispatchplace::at_risk(&f.plane, &tree(&detached), &Isolated::default())
        .expect("git answers")
        .expect("the folder is there");

    assert_eq!(risk.branch, None, "the folder is on no branch");
    assert_eq!(risk.unmerged, Some(1));
    assert_eq!(risk.commits.len(), 1);
    assert!(risk.commits[0].ends_with(" orphan"), "{:?}", risk.commits);
    assert!(!risk.nothing());

    // On another branch, the commits stay on that branch, which a discard never touches.
    let moved = cut(&f, "switched away");
    support::git(&moved.path, &["switch", "-q", "-c", "somewhere-else"]);
    f.commit(&moved.path, "elsewhere");
    let risk = dispatchplace::at_risk(&f.plane, &tree(&moved), &Isolated::default())
        .unwrap()
        .unwrap();
    assert_eq!(risk.branch.as_deref(), Some("somewhere-else"));
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&moved), &Isolated::default()),
        // The branch purlis cut holds nothing and goes; the one the chat made stays.
        Ok(Discarded::BranchGone)
    );
    assert!(has_branch(&f, "somewhere-else"));
    assert!(!has_branch(&f, &moved.branch));
}

#[test]
fn what_purlis_itself_hid_in_the_folder_is_not_listed_as_the_task_s() {
    purlis_core::unsteered!();
    // Fold-in 8: in a project with a layer, every worktree holds purlis's own hidden files.
    // They are not what a discard is asked about, and they do not keep a merged folder.
    let f = support::plane_with_clone("api");
    f.give_the_plane_a_layer();
    let cut = cut(&f, "check the queue");
    assert!(
        cut.path.join(".claude/settings.json").is_file(),
        "the layer is in the folder"
    );
    std::fs::write(cut.path.join(".gitignore"), "out/\n").unwrap();
    support::git(&cut.path, &["add", ".gitignore"]);
    support::git(&cut.path, &["commit", "-q", "-m", "ignore out"]);

    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .unwrap()
        .unwrap();
    assert_eq!(risk.changes, Some(Vec::new()));
    assert_eq!(
        risk.ignored,
        Some(Vec::new()),
        "only purlis's own is hidden there"
    );

    std::fs::create_dir_all(cut.path.join("out")).unwrap();
    std::fs::write(cut.path.join("out/results.json"), "{}\n").unwrap();
    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .unwrap()
        .unwrap();
    assert_eq!(risk.ignored, Some(vec!["out/".to_owned()]));
    // And the merged look keeps it for that folder, and takes it once it is gone: purlis's own
    // layer never keeps a folder.
    support::git(&f.clone, &["merge", "-q", "--ff-only", &cut.branch]);
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &Isolated::default(), Forges::none()),
        Tidied::Kept
    );
    std::fs::remove_dir_all(cut.path.join("out")).unwrap();
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &Isolated::default(), Forges::none()),
        Tidied::Removed
    );
}

#[test]
fn a_discard_removes_the_folder_and_never_a_branch_that_holds_work() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let before = main_at(&f);
    let kept = cut(&f, "another task");
    f.commit(&kept.path, "theirs");
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");
    let tip = String::from_utf8_lossy(&support::git(&cut.path, &["rev-parse", "HEAD"]).stdout)
        .trim()
        .to_owned();
    std::fs::write(cut.path.join("scratch.txt"), "not committed\n").unwrap();

    let discarded = dispatchplace::discard(&f.plane, &tree(&cut), &Isolated::default());

    // The folder is gone with what was uncommitted in it. The commit is not: its branch stays,
    // an ordinary branch of the repo, because deleting a branch that holds work is never
    // purlis's act (ADR 0072 section 4).
    assert_eq!(discarded, Ok(Discarded::BranchKept));
    assert!(cut.path.symlink_metadata().is_err(), "its folder is gone");
    assert!(has_branch(&f, &cut.branch), "its branch stays");
    assert_eq!(
        String::from_utf8_lossy(
            &support::git(
                &f.clone,
                &["rev-parse", &format!("refs/heads/{}", cut.branch)]
            )
            .stdout
        )
        .trim(),
        tip,
        "and holds the commit"
    );
    // Its sibling, the clone and the branch it was cut from are untouched, and nothing merged.
    assert!(kept.path.join("theirs").is_file());
    assert!(has_branch(&f, &kept.branch));
    assert_eq!(main_at(&f), before);
    assert_eq!(f.status(&f.clone), "");
    assert!(!f.clone.join("fix").exists());

    // A branch nothing was committed on is merged by git's own word, and goes with its folder.
    let empty = self::cut(&f, "only looked");
    std::fs::write(empty.path.join("scratch.txt"), "not committed\n").unwrap();
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&empty), &Isolated::default()),
        Ok(Discarded::BranchGone)
    );
    assert!(empty.path.symlink_metadata().is_err());
    assert!(!has_branch(&f, &empty.branch));
}

#[test]
fn a_worktree_whose_branch_is_merged_is_taken_away_and_one_holding_anything_else_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();

    // Merged into the branch it was cut from, and clean: gone, folder and branch.
    let merged = cut(&f, "merged work");
    f.commit(&merged.path, "landed");
    assert_eq!(
        standing::landed(&f.plane, &f.ws, &f.repo, &merged.piece, &merged.branch),
        standing::Landed::No
    );
    support::git(&f.clone, &["merge", "-q", "--ff-only", &merged.branch]);
    assert_eq!(
        standing::landed(&f.plane, &f.ws, &f.repo, &merged.piece, &merged.branch),
        standing::Landed::Yes {
            branch: merged.branch.clone(),
            base: "main".to_owned(),
        }
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&merged), &iso, Forges::none()),
        Tidied::Removed
    );
    assert!(merged.path.symlink_metadata().is_err());
    assert!(!has_branch(&f, &merged.branch));
    assert!(f.clone.join("landed").is_file(), "the work is in main");

    // Merged, with something uncommitted in the folder: never deleted, exactly as it is.
    let dirty = cut(&f, "merged but dirty");
    f.commit(&dirty.path, "also-landed");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &dirty.branch]);
    std::fs::write(dirty.path.join("scratch.txt"), "not committed\n").unwrap();
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&dirty), &iso, Forges::none()),
        Tidied::Kept
    );
    assert_eq!(
        std::fs::read_to_string(dirty.path.join("scratch.txt")).unwrap(),
        "not committed\n"
    );
    assert!(has_branch(&f, &dirty.branch));

    // Pushed nowhere and merged nowhere: kept.
    let unmerged = cut(&f, "unmerged work");
    f.commit(&unmerged.path, "pending");
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&unmerged), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(unmerged.path.join("pending").is_file());

    // A task that committed nothing and left nothing leaves nothing behind.
    let nothing = cut(&f, "only looked");
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&nothing), &iso, Forges::none()),
        Tidied::Removed
    );
    assert!(nothing.path.symlink_metadata().is_err());

    // #1453 review, M4. A task whose only output is something git ignores: a results folder,
    // a `.env` it wrote to run tests. git's safe removal does not count ignored files and
    // would delete them. The folder is kept, listed with Discard, whether or not the task
    // committed anything.
    std::fs::write(f.clone.join(".gitignore"), "out/\n.env\n").unwrap();
    support::git(&f.clone, &["add", ".gitignore"]);
    support::git(&f.clone, &["commit", "-q", "-m", "ignore out and .env"]);
    for ignored in ["out/results.json", ".env"] {
        let only_ignored = cut(&f, "only ignored output");
        let left = only_ignored.path.join(ignored);
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, "what the task produced\n").unwrap();
        assert_eq!(
            f.status(&only_ignored.path),
            "",
            "git's own dirty check sees nothing: {ignored}"
        );
        assert_eq!(
            dispatchplace::tidy(&f.plane, &tree(&only_ignored), &iso, Forges::none()),
            Tidied::Kept,
            "{ignored}"
        );
        assert_eq!(
            std::fs::read_to_string(&left).unwrap(),
            "what the task produced\n"
        );
        assert!(has_branch(&f, &only_ignored.branch));
    }
    // The same for one that did commit and was merged.
    let merged_with_output = cut(&f, "merged with output");
    f.commit(&merged_with_output.path, "landed-too");
    support::git(
        &f.clone,
        &["merge", "-q", "--ff-only", &merged_with_output.branch],
    );
    std::fs::create_dir_all(merged_with_output.path.join("out")).unwrap();
    std::fs::write(merged_with_output.path.join("out/coverage.db"), "x").unwrap();
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&merged_with_output), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(merged_with_output.path.join("out/coverage.db").is_file());

    // A worktree its chat switched to another branch is not the branch purlis cut: left alone.
    let moved = cut(&f, "switched away");
    support::git(&moved.path, &["switch", "-q", "-c", "somewhere-else"]);
    assert_eq!(
        standing::landed(&f.plane, &f.ws, &f.repo, &moved.piece, &moved.branch),
        standing::Landed::Unknown
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&moved), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(moved.path.is_dir());
}

#[test]
fn a_merged_task_folder_that_built_is_taken_away() {
    purlis_core::unsteered!();
    // ADR 0110, amended 2026-11-28: the tidy reads the finished test, so what a build writes
    // does not keep a folder for ever.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let built = cut(&f, "built it");
    std::fs::write(built.path.join(".gitignore"), "target/\n").unwrap();
    std::fs::write(built.path.join("Cargo.toml"), "[package]\n").unwrap();
    support::git(&built.path, &["add", ".gitignore", "Cargo.toml"]);
    support::git(&built.path, &["commit", "-q", "-m", "a crate"]);
    support::git(&f.clone, &["merge", "-q", "--ff-only", &built.branch]);
    std::fs::create_dir_all(built.path.join("target/debug")).unwrap();
    std::fs::write(built.path.join("target/debug/api"), "built\n").unwrap();

    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&built), &iso, Forges::none()),
        Tidied::Removed
    );
    assert!(built.path.symlink_metadata().is_err());
}

#[test]
fn a_task_folder_inside_a_merged_requests_head_is_taken_away_and_its_branch_kept() {
    purlis_core::unsteered!();
    // The request got one more commit after the folder's tip, changing its file, and was
    // squash-merged: neither on its base nor carried, yet nothing is lost (#5439).
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let lane = cut(&f, "merges through a request");
    f.commit(&lane.path, "one");
    let head = support::folders::squash_merged_past(&f, &lane.branch, "one", "two");
    let branch = lane.branch.clone();
    let ws = f.ws.clone();
    let forge = move |asked_ws: &str, _: &str, asked: &str| {
        if asked_ws == ws && asked == branch {
            Request::Merged {
                number: 7,
                head: head.clone(),
                head_ref: "refs/pull/7/head".to_owned(),
                base: Some("main".to_owned()),
            }
        } else {
            Request::None
        }
    };

    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&lane), &iso, Forges::none()),
        Tidied::Kept,
        "not finished where the forge cannot be asked"
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&lane), &iso, Forges::asking(&forge)),
        Tidied::FolderRemoved
    );
    assert!(lane.path.symlink_metadata().is_err());
    assert!(has_branch(&f, &lane.branch), "git would not delete it");
}

#[test]
fn a_merged_task_folder_another_folder_links_into_is_kept_by_the_tidy() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let shared = cut(&f, "shares its install");
    f.commit(&shared.path, "merged-work");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &shared.branch]);
    let linking = cut(&f, "links to it");
    std::os::unix::fs::symlink(
        shared.path.join("merged-work"),
        linking.path.join("merged-work-link"),
    )
    .unwrap();

    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&shared), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(shared.path.join("merged-work").is_file());
}

#[test]
fn a_merged_task_folder_is_kept_while_another_folder_s_links_cannot_be_read() {
    purlis_core::unsteered!();
    // Review of #8015: a link nobody could read is not "no link". Another folder of the
    // workspace that git cannot read may link into this one, so tidy keeps it.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let merged = cut(&f, "merged");
    f.commit(&merged.path, "merged-work");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &merged.branch]);
    let unreadable = cut(&f, "cannot be read");
    let dot_git = unreadable.path.join(".git");
    let pointer = std::fs::read_to_string(&dot_git).unwrap();
    std::fs::write(&dot_git, "gitdir: /nowhere/at/all\n").unwrap();

    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&merged), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(merged.path.join("merged-work").is_file());

    // Once that folder reads again and links nowhere, the merged one goes.
    std::fs::write(&dot_git, pointer).unwrap();
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&merged), &iso, Forges::none()),
        Tidied::Removed
    );
}

#[test]
fn a_merged_folder_goes_with_its_branch_where_the_clone_stands_on_another_branch() {
    purlis_core::unsteered!();
    // Fold-in 6, moved by R-066 (A1): the branch landed in the branch it was cut from while the
    // clone is on another branch that does not hold it. `git branch -d` asked the clone's HEAD
    // and kept it; the one delete function asks the recorded base, and deletes it.
    let f = support::plane_with_clone("api");
    let first = main_at(&f);
    let id = dispatchrecord::mint();
    let cut = cut_for(&f, "landed elsewhere", &id);
    f.commit(&cut.path, "landed");
    // `main` takes the branch's commit while the clone stands on a branch cut before it.
    support::git(&f.clone, &["switch", "-q", "-c", "side", &first]);
    support::git(
        &f.clone,
        &[
            "update-ref",
            "refs/heads/main",
            &format!("refs/heads/{}", cut.branch),
        ],
    );
    let record = recorded_as(&f.plane, &id, &cut, 7, true);

    let tidied = dispatchplace::tidy_recorded(
        &f.plane,
        &dispatchrecord::read(&f.plane, &record).unwrap(),
        &dispatchplace::OpenChats::nobody(),
        &Isolated::default(),
        Forges::none(),
    );

    assert_eq!(tidied, Tidied::Removed);
    assert!(cut.path.symlink_metadata().is_err(), "its folder is gone");
    assert!(!has_branch(&f, &cut.branch), "its branch went with it");
    let after = dispatchrecord::read(&f.plane, &record).unwrap();
    assert_eq!(
        after.place.worktree.and_then(|tree| tree.removed),
        Some(Removed::Merged)
    );
    assert_eq!(
        dispatchplace::standing(&f.plane, &dispatchrecord::read(&f.plane, &record).unwrap())
            .map(dispatchplace::Standing::word),
        Some("merged")
    );
}

#[test]
fn a_restored_task_folder_is_not_tidied_again() {
    purlis_core::unsteered!();
    // R-179: a Restore clears how the folder went from its task's record, and its branch is as
    // merged as it was. The folder is the person's now: no look of the task's takes it.
    use purlis_core::pieces::{self, Event, Who};
    let f = support::plane_with_clone("api");
    let id = dispatchrecord::mint();
    let cut = cut_for(&f, "landed", &id);
    f.commit(&cut.path, "landed");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &cut.branch]);
    let record = recorded_as(&f.plane, &id, &cut, 7, true);
    let tidied = || {
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &record).unwrap(),
            &dispatchplace::OpenChats::nobody(),
            &Isolated::default(),
            Forges::none(),
        )
    };
    let who = Who::here(None, None, None);
    let logged = |event: Event| {
        pieces::record(
            &f.plane,
            &f.ws,
            event,
            &f.repo,
            &cut.piece,
            None,
            &who,
            jiff::Timestamp::now(),
        )
        .expect("logged");
    };
    logged(Event::Removed);
    logged(Event::Claimed);

    assert_eq!(tidied(), Tidied::Kept);
    assert!(cut.path.is_dir());

    // Removed again with no claim since, and cut by hand: the task's again, as today.
    logged(Event::Removed);
    assert_eq!(tidied(), Tidied::Removed);
}

#[test]
fn a_squash_merged_branch_reads_as_landed_and_its_folder_goes_while_the_branch_stays() {
    purlis_core::unsteered!();
    // #1472: a squash merge puts the branch's files in the base and none of its commits, so
    // git never finds the branch merged. The look asks of the files: its folder goes, and the
    // branch, the one place its commits are, stays.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let squashed = cut(&f, "squashed work");
    f.commit(&squashed.path, "one");
    f.commit(&squashed.path, "two");
    let tip = branch_at(&f, &squashed.branch);
    // Someone else's work lands on main first, in another file.
    f.commit(&f.clone, "theirs");
    support::git(&f.clone, &["merge", "-q", "--squash", &squashed.branch]);
    support::git(&f.clone, &["commit", "-q", "-m", "squashed work"]);

    assert_eq!(
        standing::landed(&f.plane, &f.ws, &f.repo, &squashed.piece, &squashed.branch),
        standing::Landed::Carried {
            branch: squashed.branch.clone(),
            base: "main".to_owned(),
        }
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&squashed), &iso, Forges::none()),
        Tidied::FolderRemoved
    );
    assert!(
        squashed.path.symlink_metadata().is_err(),
        "its folder is gone"
    );
    assert!(has_branch(&f, &squashed.branch), "its branch stays");
    assert_eq!(branch_at(&f, &squashed.branch), tip, "with its commits");

    // Squashed in, and the base changed one of its files again since: not carried, but one
    // commit on its base makes its whole change, so it is finished as `remove` and `prune` read
    // it (ADR 0110 §1, as amended 2026-11-28): its folder goes and its branch stays.
    let changed_again = cut(&f, "changed again");
    f.commit(&changed_again.path, "shared");
    support::git(
        &f.clone,
        &["merge", "-q", "--squash", &changed_again.branch],
    );
    support::git(&f.clone, &["commit", "-q", "-m", "squashed"]);
    std::fs::write(f.clone.join("shared"), "edited on main\n").unwrap();
    support::git(&f.clone, &["commit", "-q", "-am", "edited"]);
    assert_eq!(
        standing::landed(
            &f.plane,
            &f.ws,
            &f.repo,
            &changed_again.piece,
            &changed_again.branch
        ),
        standing::Landed::No
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&changed_again), &iso, Forges::none()),
        Tidied::FolderRemoved
    );
    assert!(changed_again.path.symlink_metadata().is_err());
    assert!(has_branch(&f, &changed_again.branch), "its branch stays");

    // Carried, with something uncommitted in the folder: never removed.
    let dirty = cut(&f, "squashed but dirty");
    f.commit(&dirty.path, "three");
    support::git(&f.clone, &["merge", "-q", "--squash", &dirty.branch]);
    support::git(&f.clone, &["commit", "-q", "-m", "squashed three"]);
    std::fs::write(dirty.path.join("scratch.txt"), "not committed\n").unwrap();
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&dirty), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(dirty.path.join("scratch.txt").is_file());
}

#[test]
fn a_task_folder_git_removed_outside_purlis_reads_as_gone_keeps_its_record_and_its_fast_forwarded_branch_goes()
 {
    purlis_core::unsteered!();
    // #8905: the person removed finished task folders with plain `git worktree remove --force`.
    // The record still names the folder: it reads as gone, a tidy runs nothing in it, fails on
    // nothing and keeps the record, and the branch left behind, fast-forwarded into main, is
    // read as merged and deleted by `delete_left_branch`. A squash merge, and prune's own pass
    // over such a folder, are not covered here; tidying the record is #8927.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let id = dispatchrecord::mint();
    let task = cut_for(&f, "removed outside purlis", &id);
    f.commit(&task.path, "work");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &task.branch]);
    let record = recorded_as(&f.plane, &id, &task, 7, true);
    support::git(
        &f.clone,
        &["worktree", "remove", "--force", task.path.to_str().unwrap()],
    );
    assert!(!task.path.exists());

    let read = dispatchrecord::read(&f.plane, &record).expect("its record still reads");
    assert_eq!(
        dispatchplace::standing(&f.plane, &read),
        Some(dispatchplace::Standing::Gone)
    );
    assert_eq!(
        dispatchplace::tidy_recorded(
            &f.plane,
            &read,
            &dispatchplace::OpenChats::nobody(),
            &iso,
            Forges::none(),
        ),
        Tidied::Kept,
        "nothing is there to take away, and nothing fails"
    );
    let left = dispatchplace::branch_left(&f.plane, &tree(&task), &iso)
        .expect("read")
        .expect("its branch is left");
    assert_eq!(left.landed, LeftIn::Merged);
    assert!(left.deletable);
    assert_eq!(
        dispatchplace::delete_left_branch(&f.plane, &tree(&task), &left.tip, &iso),
        Ok(())
    );
    assert!(!has_branch(&f, &task.branch));
}

#[test]
fn a_branch_whose_folder_is_gone_is_read_against_its_base_and_deleted_only_as_shown_and_merged() {
    purlis_core::unsteered!();
    // #1472 review, M2: the one act that deletes a ref, against real git.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let left = |cut: &purlis_core::chatpiece::Cut| {
        dispatchplace::branch_left(&f.plane, &tree(cut), &iso)
            .expect("read")
            .expect("its branch is left")
    };
    let delete = |cut: &purlis_core::chatpiece::Cut, tip: &str| {
        dispatchplace::delete_left_branch(&f.plane, &tree(cut), tip, &iso)
    };

    // Discarded with work on it: measured against main, which it was cut from, and kept.
    let unmerged = cut(&f, "unmerged work");
    f.commit(&unmerged.path, "pending");
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&unmerged), &iso),
        Ok(Discarded::BranchKept)
    );
    let read = left(&unmerged);
    assert_eq!(read.base.as_deref(), Some("main"));
    assert_eq!((read.landed, read.ahead), (LeftIn::NotMerged, 1));
    assert!(!read.deletable && !read.checked_out);
    assert_eq!(delete(&unmerged, &read.tip), Err(NotDeleted::NotMerged));
    assert!(has_branch(&f, &unmerged.branch));

    // Merged since: offered, deleted only at the commit shown.
    support::git(&f.clone, &["merge", "-q", "--ff-only", &unmerged.branch]);
    let read = left(&unmerged);
    assert_eq!(read.landed, LeftIn::Merged);
    assert!(read.deletable);
    assert_eq!(delete(&unmerged, &"0".repeat(40)), Err(NotDeleted::Moved));
    assert!(has_branch(&f, &unmerged.branch));
    assert_eq!(delete(&unmerged, &read.tip), Ok(()));
    assert!(!has_branch(&f, &unmerged.branch));
    assert_eq!(
        dispatchplace::branch_left(&f.plane, &tree(&unmerged), &iso),
        Ok(None)
    );

    // A folder removed by hand leaves git's record of it: cleared, then the branch deleted.
    let by_hand = cut(&f, "removed by hand");
    f.commit(&by_hand.path, "handmade");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &by_hand.branch]);
    std::fs::remove_dir_all(&by_hand.path).unwrap();
    let read = left(&by_hand);
    assert!(read.deletable);
    assert_eq!(delete(&by_hand, &read.tip), Ok(()));
    assert!(!has_branch(&f, &by_hand.branch));
    let listed = support::git(&f.clone, &["worktree", "list", "--porcelain"]);
    assert!(
        !String::from_utf8_lossy(&listed.stdout).contains(&by_hand.piece),
        "git's record of the gone folder is cleared"
    );

    // The clone on the task's branch: never offered, and refused in true words.
    let on = cut(&f, "checked out");
    f.commit(&on.path, "on-it");
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&on), &iso),
        Ok(Discarded::BranchKept)
    );
    support::git(&f.clone, &["switch", "-q", &on.branch]);
    let read = left(&on);
    assert!(read.checked_out && !read.deletable);
    assert_eq!(delete(&on, &read.tip), Err(NotDeleted::CheckedOut));
    assert!(has_branch(&f, &on.branch));
    support::git(&f.clone, &["switch", "-q", "main"]);

    // Its folder there again: never deleted from here, and nothing at that path is touched.
    let back = cut(&f, "back again");
    let tip = branch_at(&f, &back.branch);
    assert_eq!(delete(&back, &tip), Err(NotDeleted::FolderThere));
    assert!(back.path.is_dir());
}

/// The record of a worktree task whose persona chat is chat `worker`, under the id its
/// worktree was named for.
fn recorded_as(
    root: &Path,
    id: &str,
    cut: &purlis_core::chatpiece::Cut,
    worker: u32,
    ended: bool,
) -> String {
    use dispatchrecord::{Asker, ChatRef, Mode, Opening, Place, Worker, Worktree};
    let chat = |number: u32, name: &str| ChatRef {
        chat: number,
        id: None,
        name: name.to_owned(),
        persona: Some("steward".to_owned()),
    };
    let now = jiff::Timestamp::now();
    let record = dispatchrecord::open_as(
        root,
        id.to_owned(),
        Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: chat(1, "steward 1"),
                workspace: Some(cut.workspace.clone()),
                by_person: false,
                session_record: None,
                rest: Default::default(),
            },
            persona: Some("steward".to_owned()),
            worker: Worker {
                chat: chat(worker, "check the queue"),
                harness: None,
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some("check the queue".to_owned()),
            place: Place {
                workspace: Some(cut.workspace.clone()),
                folder: None,
                worktree: Some(Worktree {
                    repo: cut.repo.clone(),
                    piece: cut.piece.clone(),
                    branch: Some(cut.branch.clone()),
                    there_before: cut.was.there_before(),
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                rest: Default::default(),
            },
            brief: "b".to_owned(),
            report_owed: true,
        },
        now,
    )
    .expect("a record");
    if ended {
        dispatchrecord::close(root, &record.id, dispatchrecord::Ending::default(), now).unwrap();
    }
    record.id
}

#[test]
fn a_folder_the_tidy_keeps_says_why_on_its_record_and_one_it_takes_says_nothing_kept() {
    purlis_core::unsteered!();
    // D26.7 (#8021): a merge's answer no longer says why a folder stays, so the record does.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let id = dispatchrecord::mint();
    let lane = cut_for(&f, "keeps a note", &id);
    let record = recorded_as(&f.plane, &id, &lane, 7, true);
    let tidy = |open: &dispatchplace::OpenChats| {
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &record).unwrap(),
            open,
            &iso,
            Forges::none(),
        )
    };
    let kept = || {
        dispatchrecord::read(&f.plane, &record)
            .unwrap()
            .place
            .worktree
            .unwrap()
            .kept
    };

    std::fs::write(lane.path.join("note.md"), "not committed\n").unwrap();
    assert_eq!(tidy(&dispatchplace::OpenChats::nobody()), Tidied::Kept);
    assert_eq!(kept(), vec![Kept::Uncommitted]);

    // A chat standing in it is the reason, whatever the folder holds.
    std::fs::remove_file(lane.path.join("note.md")).unwrap();
    let standing_in = dispatchplace::OpenChats {
        stand_at: vec![lane.path.clone()],
        ..dispatchplace::OpenChats::nobody()
    };
    assert_eq!(tidy(&standing_in), Tidied::Kept);
    assert_eq!(kept(), vec![Kept::ChatOpen]);

    // Taken away: the record says how, and keeps no reason it no longer has.
    assert_eq!(tidy(&dispatchplace::OpenChats::nobody()), Tidied::Removed);
    let tree = dispatchrecord::read(&f.plane, &record)
        .unwrap()
        .place
        .worktree
        .unwrap();
    assert_eq!(tree.removed, Some(Removed::Merged));
    assert_eq!(tree.kept, Vec::<Kept>::new());
}

#[test]
fn tidy_at_a_close_or_a_merge_keeps_a_finished_folder_another_live_chat_stands_in_or_holds() {
    purlis_core::unsteered!();
    // Review of #8015, decision #7992: never a folder a live chat holds. A task's chat closed and
    // its folder is finished, but another chat still works in it: tidy at the close, and at the
    // person's merge, keeps it, as tidy at a project's open does.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let other = purlis_core::piececlaim::Live {
        id: "01OTHERCHAT00000000000000".to_owned(),
        chat: Some(12),
        back: true,
        title: None,
    };

    let stood_id = dispatchrecord::mint();
    let stood = cut_for(&f, "stood in", &stood_id);
    let stood_record = recorded_as(&f.plane, &stood_id, &stood, 7, true);
    // The chat stands below the folder's top, in a folder that is there (git ignores an empty one).
    std::fs::create_dir_all(stood.path.join("src")).unwrap();
    let standing_in = dispatchplace::OpenChats {
        live: Some(vec![other.clone()]),
        stand_at: vec![stood.path.join("src")],
        unnamed: false,
        unknown: false,
        unknown_why: None,
    };
    assert_eq!(
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &stood_record).unwrap(),
            &standing_in,
            &iso,
            Forges::none(),
        ),
        Tidied::Kept
    );
    assert!(stood.path.is_dir(), "a live chat stands in it");

    let held_id = dispatchrecord::mint();
    let held = cut_for(&f, "held", &held_id);
    let held_record = recorded_as(&f.plane, &held_id, &held, 8, true);
    let at = worktree::Located {
        workspace: held.workspace.clone(),
        repo: held.repo.clone(),
        piece: held.piece.clone(),
    };
    let who = purlis_core::pieces::Who {
        session: Some("12".into()),
        persona: Some("steward".into()),
        chat: Some(other.id.clone()),
        host: "box".into(),
        log: "box".into(),
    };
    purlis_core::piececlaim::take(
        &f.plane,
        &at,
        &who,
        Some(std::slice::from_ref(&other)),
        purlis_core::piececlaim::Act::Commit,
        jiff::Timestamp::now(),
    )
    .unwrap();
    let holding = dispatchplace::OpenChats {
        live: Some(vec![other.clone()]),
        stand_at: Vec::new(),
        unnamed: false,
        unknown: false,
        unknown_why: None,
    };
    let tidy = |open: &dispatchplace::OpenChats| {
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &held_record).unwrap(),
            open,
            &iso,
            Forges::none(),
        )
    };
    assert_eq!(tidy(&holding), Tidied::Kept);
    assert!(held.path.is_dir(), "a live chat holds it");
    // Nor where no app said which chats are open: a held folder is kept (fail closed).
    let unknown = dispatchplace::OpenChats {
        live: None,
        stand_at: Vec::new(),
        unnamed: false,
        unknown: false,
        unknown_why: None,
    };
    assert_eq!(tidy(&unknown), Tidied::Kept);
    assert!(held.path.is_dir());

    // Once that chat has gone, the same folder goes.
    assert_eq!(tidy(&dispatchplace::OpenChats::nobody()), Tidied::Removed);
    assert!(held.path.symlink_metadata().is_err());
}

#[test]
fn tidy_keeps_every_finished_folder_of_a_workspace_whose_claims_or_open_chats_cannot_all_be_read() {
    purlis_core::unsteered!();
    // Review of #8015: a claim nobody could read is not "no claim". Where a claim log of the
    // workspace cannot be read, tidy keeps the workspace's folders; where an open chat has no
    // id, it keeps those a claim could name that chat the holder of.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let id = dispatchrecord::mint();
    let finished = cut_for(&f, "finished", &id);
    let record = recorded_as(&f.plane, &id, &finished, 7, true);
    let tidy = |open: &dispatchplace::OpenChats| {
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &record).unwrap(),
            open,
            &iso,
            Forges::none(),
        )
    };

    // An open chat with no id holds no folder that no claim names and none stands in (#8867).
    let unnamed = dispatchplace::OpenChats {
        unnamed: true,
        ..dispatchplace::OpenChats::nobody()
    };
    let spare_id = dispatchrecord::mint();
    let spare = cut_for(&f, "spare", &spare_id);
    let spare_record = recorded_as(&f.plane, &spare_id, &spare, 8, true);
    assert_eq!(
        dispatchplace::tidy_recorded(
            &f.plane,
            &dispatchrecord::read(&f.plane, &spare_record).unwrap(),
            &unnamed,
            &iso,
            Forges::none(),
        ),
        Tidied::Removed
    );
    assert!(!spare.path.is_dir(), "no claim names it, so it is not held");
    // A claim on the folder by a chat no app names as open: the chat with no id may be that one.
    purlis_core::piececlaim::take(
        &f.plane,
        &purlis_core::worktree::Located {
            workspace: finished.workspace.clone(),
            repo: finished.repo.clone(),
            piece: finished.piece.clone(),
        },
        &purlis_core::pieces::Who {
            chat: Some("01NOTOPENBYID".to_owned()),
            ..purlis_core::pieces::Who::here(None, None, None)
        },
        None,
        purlis_core::piececlaim::Act::Update,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    )
    .expect("the chat claims it");
    assert_eq!(tidy(&unnamed), Tidied::Kept);
    assert!(finished.path.is_dir(), "a chat with no id may hold it");
    // Nor while who is open is not known yet (R-069).
    let unknown = dispatchplace::OpenChats {
        unknown: true,
        unknown_why: None,
        ..dispatchplace::OpenChats::nobody()
    };
    assert_eq!(tidy(&unknown), Tidied::Kept);
    assert!(
        finished.path.is_dir(),
        "an unanswered host may have a chat there"
    );

    // Another device's claim log that cannot be read: bytes that are not text, which no one
    // reads as a log, root included.
    let logs = purlis_core::pieces::dir_for(&f.plane, &finished.workspace);
    std::fs::create_dir_all(&logs).unwrap();
    let log = logs.join("another-device.jsonl");
    std::fs::write(&log, [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(tidy(&dispatchplace::OpenChats::nobody()), Tidied::Kept);
    assert!(
        finished.path.is_dir(),
        "the claim it cannot read may hold it"
    );

    // Once it reads, and holds nothing, the folder goes.
    std::fs::write(&log, "").unwrap();
    assert_eq!(tidy(&dispatchplace::OpenChats::nobody()), Tidied::Removed);
}

#[test]
fn opening_the_project_takes_away_only_the_merged_worktrees_of_dispatches_that_ended() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    // Three tasks that committed nothing, so each is on its base: what differs is its dispatch.
    let [ended_id, running_id, reopened_id, forged_id] = [(); 4].map(|()| dispatchrecord::mint());
    let ended = cut_for(&f, "ended", &ended_id);
    let running = cut_for(&f, "still running", &running_id);
    let reopened = cut_for(&f, "its chat comes back", &reopened_id);
    recorded_as(&f.plane, &ended_id, &ended, 7, true);
    recorded_as(&f.plane, &running_id, &running, 8, false);
    recorded_as(&f.plane, &reopened_id, &reopened, 9, true);
    // A record that names a branch folder purlis did not cut for it: another dispatch's, cut
    // under another id. Merged and clean, and never looked at (fold-in 4).
    let anothers = cut(&f, "another's");
    recorded_as(&f.plane, &forged_id, &anothers, 6, true);

    let went = dispatchplace::tidy_all(
        &f.plane,
        |record| record.worker.chat.chat == 9,
        &dispatchplace::OpenChats::nobody(),
        &iso,
        Forges::none(),
    );

    assert_eq!(went, 1);
    assert!(ended.path.symlink_metadata().is_err());
    assert!(
        running.path.is_dir(),
        "a running chat's folder is never looked at"
    );
    assert!(reopened.path.is_dir(), "nor one whose chat is coming back");
    let how = |id: &str| {
        dispatchrecord::read(&f.plane, id)
            .and_then(|record| record.place.worktree)
            .and_then(|tree| tree.removed)
    };
    assert_eq!(how(&ended_id), Some(Removed::Merged));
    assert_eq!(how(&running_id), None);
    assert_eq!(how(&reopened_id), None);
    assert_eq!(how(&forged_id), None);
    assert!(
        anothers.path.is_dir(),
        "a folder a record only claims is left alone"
    );
    assert!(has_branch(&f, &anothers.branch));
    // And the row that lists each says so.
    let stands = |id: &str| {
        dispatchplace::standing(&f.plane, &dispatchrecord::read(&f.plane, id).unwrap())
            .map(dispatchplace::Standing::word)
    };
    assert_eq!(stands(&ended_id), Some("merged"));
    assert_eq!(stands(&running_id), Some("kept"));
    // A second look finds nothing more to do.
    assert_eq!(
        dispatchplace::tidy_all(
            &f.plane,
            |record| record.worker.chat.chat == 9,
            &dispatchplace::OpenChats::nobody(),
            &iso,
            Forges::none()
        ),
        0
    );
}

// ----- the person's merge (#1511) ---------------------------------------------------------

/// What `branch` points at in the clone.
fn branch_at(f: &support::Fixture, branch: &str) -> String {
    let named = format!("refs/heads/{branch}");
    String::from_utf8_lossy(&support::git(&f.clone, &["rev-parse", &named]).stdout)
        .trim()
        .to_owned()
}

#[test]
fn the_person_s_merge_lands_a_task_s_branch_in_the_branch_it_was_cut_from() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");
    let tip = branch_at(&f, &cut.branch);

    // What the person is shown before they are asked: the branch purlis cut, and its commit.
    let asked = dispatchplace::merge_asked(&f.plane, &tree(&cut), &iso).expect("read");
    assert_eq!(asked.branch, cut.branch);
    assert_eq!(asked.tip, tip);
    assert_eq!(asked.uncommitted, Vec::<String>::new());
    assert_ne!(main_at(&f), tip, "asking merged nothing");

    let merged = dispatchplace::merge(&f.plane, &tree(&cut), &asked.tip, &iso).expect("merged");

    assert_eq!(merged.branch, cut.branch);
    assert_eq!(merged.now, tip);
    assert_eq!(main_at(&f), tip, "main is at the task's commit");
    assert!(f.clone.join("fix").is_file(), "the work is in the clone");
    // Merged and clean, so the look that follows takes its folder and branch away.
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&cut), &iso, Forges::none()),
        Tidied::Removed
    );
    assert!(cut.path.symlink_metadata().is_err());
}

#[test]
fn a_merge_that_does_not_apply_cleanly_changes_nothing_and_says_why() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let cut = cut(&f, "check the queue");
    // The task and the branch it was cut from each change the same file.
    std::fs::write(cut.path.join("README.md"), "the task's\n").unwrap();
    f.commit(&cut.path, "the task's line");
    std::fs::write(f.clone.join("README.md"), "the person's\n").unwrap();
    f.commit(&f.clone, "the person's line");
    let before = main_at(&f);
    let tip = branch_at(&f, &cut.branch);
    let asked = dispatchplace::merge_asked(&f.plane, &tree(&cut), &iso).expect("read");

    let refused = dispatchplace::merge(&f.plane, &tree(&cut), &asked.tip, &iso)
        .expect_err("it does not apply cleanly");

    let said = refused.in_window(&f.repo, &cut.branch);
    assert_eq!(
        said,
        format!(
            "'{branch}' does not fast-forward into main: main has moved on. Merge main into \
             '{branch}' where its conflicts belong, then merge again. Nothing was merged.",
            branch = cut.branch
        )
    );
    // Nothing changed: not the branch it was cut from, not the task's, not a file of either,
    // and no merge is left half done in the clone.
    assert_eq!(main_at(&f), before);
    assert_eq!(branch_at(&f, &cut.branch), tip);
    assert_eq!(
        std::fs::read_to_string(f.clone.join("README.md")).unwrap(),
        "the person's\n"
    );
    assert_eq!(
        std::fs::read_to_string(cut.path.join("README.md")).unwrap(),
        "the task's\n"
    );
    assert_eq!(f.status(&f.clone), "");
    assert!(!f.clone.join(".git/MERGE_HEAD").exists());
    assert!(cut.path.is_dir(), "its folder is kept");
}

#[test]
fn a_merge_is_of_the_commit_the_person_was_shown_or_of_nothing() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "shown");
    let before = main_at(&f);
    let asked = dispatchplace::merge_asked(&f.plane, &tree(&cut), &iso).expect("read");
    // A commit lands on the branch between the question and the answer.
    f.commit(&cut.path, "not-shown");

    let refused = dispatchplace::merge(&f.plane, &tree(&cut), &asked.tip, &iso).err();

    assert_eq!(refused, Some(NotMerged::Moved));
    assert_eq!(main_at(&f), before, "nothing was merged");
    assert!(!f.clone.join("shown").exists());
}

#[test]
fn only_the_branch_purlis_cut_is_merged_and_only_from_a_clean_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let before = main_at(&f);

    // Something uncommitted in the folder: the question names it, and the merge is refused.
    let dirty = cut(&f, "left a file");
    f.commit(&dirty.path, "fix");
    std::fs::write(dirty.path.join("scratch.txt"), "not committed\n").unwrap();
    let asked = dispatchplace::merge_asked(&f.plane, &tree(&dirty), &iso).expect("read");
    assert_eq!(asked.uncommitted, ["?? scratch.txt"]);
    let refused = dispatchplace::merge(&f.plane, &tree(&dirty), &asked.tip, &iso)
        .expect_err("a folder holding uncommitted changes");
    assert_eq!(
        refused.in_window(&f.repo, &dirty.branch),
        format!(
            "'{}' has uncommitted changes, so purlis did not merge it. Commit or stash them \
             first.",
            dirty.piece
        )
    );
    assert_eq!(main_at(&f), before);

    // The chat switched its folder to a branch of its own making: that one is not merged.
    let switched = cut(&f, "switched away");
    support::git(&switched.path, &["switch", "-q", "-c", "its-own-idea"]);
    f.commit(&switched.path, "elsewhere");
    let off = NotMerged::OffItsBranch {
        on: Some("its-own-idea".to_owned()),
    };
    assert_eq!(
        dispatchplace::merge_asked(&f.plane, &tree(&switched), &iso),
        Err(off.clone())
    );
    assert_eq!(
        dispatchplace::merge(&f.plane, &tree(&switched), "anything", &iso).err(),
        Some(off)
    );
    assert_eq!(main_at(&f), before, "nothing was merged");
    assert!(!f.clone.join("elsewhere").exists());
}

#[test]
fn a_merge_is_refused_by_the_broker_where_the_repo_s_own_config_names_a_program() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "fix");
    let before = main_at(&f);
    let tip = branch_at(&f, &cut.branch);
    // What a task that is not sandboxed can write: a driver git would run for the merge.
    support::git(&f.clone, &["config", "merge.ours.driver", "true"]);

    let refused = dispatchplace::merge(&f.plane, &tree(&cut), &tip, &iso).err();

    assert!(
        matches!(refused, Some(NotMerged::Route(NotDone::Repo(_)))),
        "{refused:?}"
    );
    assert_eq!(main_at(&f), before, "no git ran for the merge");
}

#[test]
fn a_merge_lands_the_commit_it_was_given_and_not_the_branch_s_newer_one() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "shown");
    let shown = branch_at(&f, &cut.branch);
    // A commit lands on the branch after the person was shown it.
    f.commit(&cut.path, "not-shown");
    assert_ne!(branch_at(&f, &cut.branch), shown);

    let merged = worktree::merge_at(&f.plane, &f.ws, &f.repo, &cut.piece, Some(&shown))
        .expect("the shown commit fast-forwards");

    assert_eq!(merged.now, shown);
    assert_eq!(
        main_at(&f),
        shown,
        "main is at the shown commit, and no further"
    );
    assert!(f.clone.join("shown").is_file());
    assert!(!f.clone.join("not-shown").exists());
}

#[test]
fn a_task_asked_for_from_a_workspace_s_folder_is_cut_as_purlis_worktree_add_cuts() {
    purlis_core::unsteered!();
    // #3897 concern 4, #3903: the asking chat's folder holds the clone in a subfolder. Its
    // task gets a branch folder of its own off the remote's default branch, brought up to the
    // remote, and claimed, so the task commits, updates and pushes by the brokered route.
    let f = support::plane_with_clone("api");
    let remote = f.plane.join("remote.git");
    support::git(
        &f.plane,
        &[
            "clone",
            "-q",
            "--bare",
            f.clone.to_str().unwrap(),
            remote.to_str().unwrap(),
        ],
    );
    support::git(
        &f.clone,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    support::git(&f.clone, &["fetch", "-q", "origin"]);
    support::git(
        &f.clone,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    // The remote moves on; the clone's own `main` is behind it, and the clone stands on
    // another branch, as a shared clone left on someone's branch does.
    let other = f.plane.join("other");
    support::git(
        &f.plane,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    f.commit(&other, "upstream-work");
    support::git(&other, &["push", "-q", "origin", "main"]);
    support::git(&f.clone, &["fetch", "-q", "origin"]);
    support::git(&f.clone, &["checkout", "-q", "-b", "someones-branch"]);
    f.commit(&f.clone, "someones-work");

    let repo = asked_from(&f, &f.workspace());
    assert!(repo.from_default, "{repo:?}");
    let cut = dispatchplace::cut(
        &f.plane,
        &repo,
        "check the queue",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
    .expect("the worktree is cut");

    assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
    assert!(
        cut.path.join("upstream-work").is_file(),
        "brought up to the remote"
    );
    assert!(
        !cut.notes
            .iter()
            .any(|note| matches!(note, worktree::Note::FromHead { .. })),
        "{:?}",
        cut.notes
    );
    assert!(
        !cut.path.join("someones-work").exists(),
        "not the clone's HEAD"
    );
    assert_eq!(
        cut.path,
        f.workspace().join(".worktrees/api").join(&cut.piece),
        "a branch folder where `purlis worktree add` puts one"
    );
    // A branch folder the brokered `purlis worktree` words find.
    assert_eq!(
        worktree::locate(&f.plane, &cut.path).map(|found| found.piece),
        Some(cut.piece.clone())
    );
}

/// `f`'s clone given a bare `origin` of its own, fetched, with `main` following it; then the
/// remote moves on by a commit `upstream-work` the clone has fetched but its `main` does not
/// hold, and the clone stands on another branch with a commit of its own, `someones-work`.
fn with_a_remote_that_moved_on(f: &support::Fixture) {
    let remote = f.plane.join("remote.git");
    support::git(
        &f.plane,
        &[
            "clone",
            "-q",
            "--bare",
            f.clone.to_str().unwrap(),
            remote.to_str().unwrap(),
        ],
    );
    support::git(
        &f.clone,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    support::git(&f.clone, &["fetch", "-q", "origin"]);
    support::git(
        &f.clone,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    let other = f.plane.join("other");
    support::git(
        &f.plane,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    f.commit(&other, "upstream-work");
    support::git(&other, &["push", "-q", "origin", "main"]);
    support::git(&f.clone, &["fetch", "-q", "origin"]);
    support::git(&f.clone, &["checkout", "-q", "-b", "someones-branch"]);
    f.commit(&f.clone, "someones-work");
}

#[test]
fn three_worktree_tasks_cut_at_once_from_one_clone_each_start_at_the_remote_s_default() {
    purlis_core::unsteered!();
    // #7870: three `in: worktree` dispatches in one turn raced in one clone, and two were cut
    // from the clone's checked-out commit, weeks behind the remote. Each is cut from the
    // remote's default, as fetched, and none from the clone's HEAD.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    let fetched = String::from_utf8_lossy(
        &support::git(&f.clone, &["rev-parse", "refs/remotes/origin/main"]).stdout,
    )
    .trim()
    .to_owned();
    let repo = asked_from(&f, &f.workspace());
    assert!(repo.from_default, "{repo:?}");

    let cuts: Vec<_> = std::thread::scope(|scope| {
        let started: Vec<_> = ["first task", "second task", "third task"]
            .into_iter()
            .map(|task| {
                let (plane, repo) = (&f.plane, &repo);
                scope.spawn(move || {
                    dispatchplace::cut(
                        plane,
                        repo,
                        task,
                        &dispatchrecord::mint(),
                        &Isolated::default(),
                    )
                })
            })
            .collect();
        started
            .into_iter()
            .map(|cut| cut.join().expect("the cut does not panic"))
            .collect()
    });

    let mut branches = Vec::new();
    for cut in cuts {
        let cut = cut.expect("every cut is made");
        assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
        assert!(
            !cut.notes
                .iter()
                .any(|note| matches!(note, worktree::Note::FromHead { .. })),
            "{:?}",
            cut.notes
        );
        assert_eq!(branch_at(&f, &cut.branch), fetched, "{}", cut.branch);
        assert!(cut.path.join("upstream-work").is_file());
        assert!(
            !cut.path.join("someones-work").exists(),
            "not the clone's HEAD"
        );
        branches.push(cut.branch);
    }
    branches.sort();
    branches.dedup();
    assert_eq!(
        branches.len(),
        3,
        "three branches of their own: {branches:?}"
    );
}

#[test]
fn a_task_whose_clone_s_remote_cannot_say_its_default_is_refused_and_nothing_is_cut() {
    purlis_core::unsteered!();
    // #7870: where the clone has a remote and it does not answer which branch is its default,
    // the task is not cut from the clone's checked-out commit: it is refused, saying why.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    let gone = f.plane.join("gone.git");
    support::git(
        &f.clone,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );
    no_default_fetched(&f);
    let branches_before = support::git(&f.clone, &["branch", "--list"]).stdout;

    let repo = asked_from(&f, &f.workspace());
    let refused = dispatchplace::cut(
        &f.plane,
        &repo,
        "check the queue",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
    .expect_err("no task is cut from the clone's HEAD");

    let said = refused.say();
    assert!(
        said.starts_with(
            "purlis could not tell which branch api's remote names its default ('origin' did \
             not answer (access or network): "
        ),
        "{said}"
    );
    assert!(
        said.ends_with(
            "and the clone has fetched no default branch of 'origin'), so it cut no branch for \
             this task: it never starts one from the commit the clone is on. Check that the \
             remote answers (`purlis sync` fetches it), then dispatch the task again."
        ),
        "{said}"
    );
    assert_eq!(
        support::git(&f.clone, &["branch", "--list"]).stdout,
        branches_before,
        "no branch was made"
    );
    assert!(
        !f.workspace().join(".worktrees/api").exists()
            || std::fs::read_dir(f.workspace().join(".worktrees/api"))
                .unwrap()
                .next()
                .is_none(),
        "no folder was made"
    );
}

/// The clone keeps no record of which branch its remote names its default
/// (`refs/remotes/origin/HEAD`), whichever git made the fixture: git 2.48 writes one on fetch.
fn no_default_fetched(f: &support::Fixture) {
    support::git_tried(&f.clone, &["remote", "set-head", "origin", "--delete"]);
}

/// `f`'s remote moves on once more, by `later-work`, which the clone has not fetched.
fn the_remote_moves_on_unfetched(f: &support::Fixture) {
    let other = f.plane.join("other");
    f.commit(&other, "later-work");
    support::git(&other, &["push", "-q", "origin", "main"]);
}

/// The one task cut from the workspace's folder, as `cut` answers it.
fn cut_from_the_workspace(f: &support::Fixture) -> Result<Cut, Refused> {
    let repo = asked_from(f, &f.workspace());
    assert!(repo.from_default, "{repo:?}");
    dispatchplace::cut(
        &f.plane,
        &repo,
        "check the queue",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
}

#[test]
fn a_task_from_a_stale_clone_starts_at_the_remote_s_default_as_fetched_now() {
    purlis_core::unsteered!();
    // #7870: the clone's last fetch is not the remote's default now. The default is fetched
    // before the cut, so the task starts from what the remote has.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    the_remote_moves_on_unfetched(&f);

    let cut = cut_from_the_workspace(&f).expect("the task is cut");

    assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
    assert!(cut.path.join("upstream-work").is_file());
    assert!(
        cut.path.join("later-work").is_file(),
        "the remote's newest commit, fetched for the cut"
    );
    assert!(
        !cut.path.join("someones-work").exists(),
        "not the clone's HEAD"
    );
    assert!(
        !cut.notes
            .iter()
            .any(|note| note.to_string().contains("could not")),
        "{:?}",
        cut.notes
    );
}

#[test]
fn a_task_whose_remote_does_not_answer_starts_from_its_default_as_last_fetched_and_says_how_old() {
    purlis_core::unsteered!();
    // #7870: a remote that does not answer now leaves the default the clone last fetched,
    // never the clone's HEAD; the note says so, and how old that fetch is.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    support::git(&f.clone, &["remote", "set-head", "origin", "main"]);
    let gone = f.plane.join("gone.git");
    support::git(
        &f.clone,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );

    let cut = cut_from_the_workspace(&f).expect("cut from the default as last fetched");

    assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
    assert!(cut.path.join("upstream-work").is_file());
    assert!(
        !cut.path.join("someones-work").exists(),
        "not the clone's HEAD"
    );
    let said: Vec<String> = cut.notes.iter().map(ToString::to_string).collect();
    assert!(
        said.iter().any(|note| {
            note.starts_with("purlis could not ask 'origin' which branch is its default (")
                && note.contains(
                    "so the new branch starts from origin/main as the clone last fetched it (",
                )
                // The fixture's git dates its reflog at its own fixed time, so any age.
                && note.ends_with(" ago)")
        }),
        "{said:?}"
    );
}

#[test]
fn a_task_whose_remote_purlis_may_not_reach_is_refused_with_that_reason_or_cut_from_the_last_fetch()
{
    purlis_core::unsteered!();
    // #7870: an SSH origin on a host the project does not manage is never asked. Its reason
    // reaches the person, and where the clone fetched a default before, that is cut from.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    support::git(
        &f.clone,
        &[
            "remote",
            "set-url",
            "origin",
            "git@unmanaged.invalid:acme/api.git",
        ],
    );
    no_default_fetched(&f);

    let refused = cut_from_the_workspace(&f).expect_err("nothing to cut from");
    assert!(
        refused
            .say()
            .contains("remote 'origin' is an SSH address on a host this project does not manage"),
        "{}",
        refused.say()
    );

    support::git(&f.clone, &["remote", "set-head", "origin", "main"]);
    let cut = cut_from_the_workspace(&f).expect("cut from the default as last fetched");
    assert!(cut.path.join("upstream-work").is_file());
    assert!(
        cut.notes
            .iter()
            .any(|note| note.to_string().contains("is an SSH address")),
        "{:?}",
        cut.notes
    );
}

#[test]
fn a_task_whose_clone_has_no_branch_of_the_default_s_name_is_cut_from_the_remote_s() {
    purlis_core::unsteered!();
    // #7870: a clone that never checked out its remote's default has no branch of that name to
    // record the task's base as; one is made following the remote's, as `git checkout` would.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    support::git(&f.clone, &["branch", "-q", "-D", "main"]);

    let cut = cut_from_the_workspace(&f).expect("the task is cut");

    assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
    assert!(cut.path.join("upstream-work").is_file());
    assert!(
        !cut.path.join("someones-work").exists(),
        "not the clone's HEAD"
    );
    let upstream = support::git(&f.clone, &["rev-parse", "--abbrev-ref", "main@{upstream}"]);
    assert_eq!(
        String::from_utf8_lossy(&upstream.stdout).trim(),
        "origin/main"
    );
    assert!(
        cut.notes.iter().any(|note| note.to_string()
            == "the clone had no branch main, so purlis made one following origin/main"),
        "{:?}",
        cut.notes
    );
}

#[cfg(unix)]
#[test]
fn asking_a_remote_that_never_answers_ends_at_its_deadline_and_says_so() {
    purlis_core::unsteered!();
    // #7870: the ask is bounded, so a remote that hangs never holds a cut for minutes. Here its
    // refs are a pipe nothing writes, so the remote's side waits for ever.
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    let remote = f.plane.join("remote.git");
    let packed = remote.join("packed-refs");
    let _ = std::fs::remove_file(&packed);
    let made = purlis_core::forklock::status(std::process::Command::new("mkfifo").arg(&packed))
        .expect("mkfifo runs");
    assert!(made.success());

    let started = std::time::Instant::now();
    let asked = worktree::fresh::asked_default_within(
        &f.plane,
        &f.clone,
        "origin",
        None,
        std::time::Duration::from_secs(1),
        std::time::Duration::from_millis(10),
    );
    let took = started.elapsed();

    let why = asked.expect_err("a remote that never answers names no default");
    assert!(
        why.contains("git took longer than 1 s and was stopped"),
        "{why}"
    );
    assert!(
        took < std::time::Duration::from_secs(12),
        "two bounded asks, not a fetch's deadline: {took:?}"
    );
}

#[test]
fn a_task_from_a_workspace_s_folder_whose_clone_has_no_remote_is_cut_from_head_and_says_so() {
    purlis_core::unsteered!();
    // #3903 review: `purlis worktree add` cuts from HEAD where no default branch of the remote
    // can be read. A dispatch does the same, and the asking chat is told.
    let f = support::plane_with_clone("api");
    support::git(&f.clone, &["checkout", "-q", "-b", "someones-branch"]);
    f.commit(&f.clone, "someones-work");

    let repo = asked_from(&f, &f.workspace());
    let cut = dispatchplace::cut(
        &f.plane,
        &repo,
        "check the queue",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
    .expect("the worktree is cut");

    assert_eq!(
        cut.base,
        worktree::Base::Branch("someones-branch".to_owned()),
        "the clone's HEAD"
    );
    assert!(cut.path.join("someones-work").is_file());
    assert!(
        cut.notes.contains(&worktree::Note::FromHead {
            repo: "api".to_owned()
        }),
        "{:?}",
        cut.notes
    );
    assert_eq!(
        worktree::Note::FromHead {
            repo: "api".to_owned()
        }
        .in_window(),
        "purlis could not read which branch api's remote names its default, so the new branch \
         starts from the commit the clone is on."
    );
}

/// The repo a dispatch from a chat standing at `cwd` cuts its worktree from.
fn asked_from(f: &support::Fixture, cwd: &Path) -> Repo {
    match dispatchplace::ground(&f.plane, Some(Where::Worktree(None)), None, Some(cwd)) {
        Ok(Ground::Worktree(repo)) => repo,
        other => panic!("not a worktree ground: {other:?}"),
    }
}

#[test]
fn a_task_asked_for_from_a_chat_s_worktree_is_cut_from_its_branch_and_lands_back_in_it() {
    purlis_core::unsteered!();
    // #1472: a chat that works in a worktree gets a task that sees its commits, and the
    // person's merge of the task lands in that chat's branch, where it is checked out.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let asker = cut(&f, "the asker's own");
    f.commit(&asker.path, "asker-work");
    let main_before = main_at(&f);

    let from = asked_from(&f, &asker.path);
    let task = dispatchplace::cut(&f.plane, &from, "follow up", &dispatchrecord::mint(), &iso)
        .expect("the task's worktree is cut");

    assert_eq!(task.base, worktree::Base::Branch(asker.branch.clone()));
    assert_eq!(
        worktree::recorded_base(&f.clone, &task.branch),
        Some(asker.branch.clone())
    );
    assert!(
        task.path.join("asker-work").is_file(),
        "the task sees the asking chat's commit"
    );

    f.commit(&task.path, "task-work");
    let asked = dispatchplace::merge_asked(&f.plane, &tree(&task), &iso).expect("read");
    let merged = dispatchplace::merge(&f.plane, &tree(&task), &asked.tip, &iso).expect("merged");

    assert_eq!(merged.now, asked.tip);
    assert_eq!(branch_at(&f, &asker.branch), asked.tip);
    assert!(
        asker.path.join("task-work").is_file(),
        "the work is in the asking chat's worktree"
    );
    assert_eq!(
        main_at(&f),
        main_before,
        "the clone's own branch is untouched"
    );
}

#[test]
fn a_merge_into_a_chat_s_worktree_holding_uncommitted_changes_is_refused_and_lands_nothing() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let asker = cut(&f, "the asker's own");
    let task = dispatchplace::cut(
        &f.plane,
        &asked_from(&f, &asker.path),
        "follow up",
        &dispatchrecord::mint(),
        &iso,
    )
    .expect("cut");
    f.commit(&task.path, "task-work");
    std::fs::write(asker.path.join("half-done"), "x").unwrap();
    let before = branch_at(&f, &asker.branch);

    let asked = dispatchplace::merge_asked(&f.plane, &tree(&task), &iso).expect("read");
    let refused = dispatchplace::merge(&f.plane, &tree(&task), &asked.tip, &iso);

    assert!(matches!(refused, Err(NotMerged::Refused(_))), "{refused:?}");
    assert_eq!(branch_at(&f, &asker.branch), before, "nothing landed");
}

#[test]
fn a_chat_s_worktree_on_no_branch_gives_its_task_the_clone_s_branch_as_before() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let asker = cut(&f, "the asker's own");
    support::git(&asker.path, &["switch", "-q", "--detach"]);

    let task = dispatchplace::cut(
        &f.plane,
        &asked_from(&f, &asker.path),
        "follow up",
        &dispatchrecord::mint(),
        &iso,
    )
    .expect("cut");

    assert_eq!(task.base, worktree::Base::Branch("main".to_owned()));
}

/// #1472: what is the folder's own git state, and goes with it, is named before anything is
/// removed: a ref only that folder has (`refs/worktree/*`, `refs/bisect/*`), its own
/// `config.worktree`, and a commit only its HEAD's reflog holds (made, then amended away).
#[test]
fn a_folders_own_git_state_is_named_as_what_removing_it_would_lose() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let clean = cut(&f, "nothing done");
    let risk = dispatchplace::at_risk(&f.plane, &tree(&clean), &Isolated::default())
        .unwrap()
        .unwrap();
    assert_eq!(risk.own, Some(standing::OwnGit::default()), "{risk:?}");
    assert!(risk.nothing(), "{risk:?}");

    let cut = cut(&f, "check the queue");
    f.commit(&cut.path, "first try");
    support::git(&cut.path, &["commit", "-q", "--amend", "-m", "second try"]);
    support::git(&cut.path, &["update-ref", "refs/worktree/kept", "HEAD"]);
    support::git(&cut.path, &["bisect", "start"]);
    support::git(&cut.path, &["bisect", "bad", "HEAD"]);
    let admin = String::from_utf8_lossy(
        &support::git(&cut.path, &["rev-parse", "--absolute-git-dir"]).stdout,
    )
    .trim()
    .to_owned();
    std::fs::write(
        Path::new(&admin).join("config.worktree"),
        "[core]\n\tx = 1\n",
    )
    .unwrap();

    let risk = dispatchplace::at_risk(&f.plane, &tree(&cut), &Isolated::default())
        .expect("git answers")
        .expect("the folder is there");

    let own = risk.own.clone().expect("git said");
    assert_eq!(own.refs, ["refs/bisect/bad", "refs/worktree/kept"]);
    assert!(own.config, "{own:?}");
    assert_eq!(own.reflog_only.len(), 1, "{own:?}");
    assert!(own.reflog_only[0].ends_with(" first try"), "{own:?}");
    assert!(!risk.nothing());
    assert!(!own.said().is_empty());
}

/// #1472: a merged task's folder that still holds git state of its own is not taken away by
/// itself: it stays, listed with Discard, where the person is asked.
#[test]
fn a_merged_folder_holding_its_own_git_state_is_kept_by_the_tidy() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let amended = cut(&f, "amended then merged");
    f.commit(&amended.path, "draft");
    support::git(&amended.path, &["commit", "-q", "--amend", "-m", "landed"]);
    support::git(&f.clone, &["merge", "-q", "--ff-only", &amended.branch]);

    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&amended), &iso, Forges::none()),
        Tidied::Kept
    );
    assert!(amended.path.is_dir());

    let bisecting = cut(&f, "bisecting");
    support::git(
        &bisecting.path,
        &["update-ref", "refs/worktree/mark", "HEAD"],
    );
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&bisecting), &iso, Forges::none()),
        Tidied::Kept
    );
    support::git(&bisecting.path, &["update-ref", "-d", "refs/worktree/mark"]);
    assert_eq!(
        dispatchplace::tidy(&f.plane, &tree(&bisecting), &iso, Forges::none()),
        Tidied::Removed
    );
}

#[test]
fn a_task_cut_from_a_chat_s_branch_that_writes_a_later_code_file_is_refused_naming_it() {
    purlis_core::unsteered!();
    // qw387: the asking chat's branch is one a chat can move; a commit on it carrying an
    // editor's tasks file the clone does not have is not checked out for the task.
    let f = support::plane_with_clone("api");
    let asker = cut(&f, "the asker's own");
    std::fs::create_dir_all(asker.path.join(".vscode")).unwrap();
    std::fs::write(asker.path.join(".vscode/tasks.json"), "{}\n").unwrap();
    support::git(&asker.path, &["add", ".vscode/tasks.json"]);
    support::git(&asker.path, &["commit", "-q", "-m", "tasks"]);

    let refused = dispatchplace::cut(
        &f.plane,
        &asked_from(&f, &asker.path),
        "follow up",
        &dispatchrecord::mint(),
        &Isolated::default(),
    );

    let Err(dispatchplace::Refused::Cut(why)) = refused else {
        panic!("the task was cut: {refused:?}");
    };
    assert!(why.contains(".vscode/tasks.json"), "{why}");
    assert!(why.contains("nothing was cut"), "{why}");
}

#[test]
fn a_discarded_folder_whose_branch_is_carried_takes_its_branch_with_it() {
    purlis_core::unsteered!();
    // ADR 0110: git's `-d` never finds a squashed branch merged; its change is on its base all
    // the same, so Discard deletes it with `-D`.
    let f = support::plane_with_clone("api");
    let squashed = cut(&f, "squashed work");
    f.commit(&squashed.path, "one");
    f.commit(&squashed.path, "two");
    f.commit(&f.clone, "theirs");
    support::git(&f.clone, &["merge", "-q", "--squash", &squashed.branch]);
    support::git(&f.clone, &["commit", "-q", "-m", "squashed work"]);

    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&squashed), &Isolated::default()),
        Ok(Discarded::BranchGone)
    );
    assert!(squashed.path.symlink_metadata().is_err());
    assert!(!has_branch(&f, &squashed.branch), "the carried branch went");
}

#[test]
fn a_left_branch_the_clone_s_head_holds_but_its_recorded_base_lacks_is_not_deleted() {
    purlis_core::unsteered!();
    // D9.1: a branch whose folder is gone is deleted only where it reached its recorded base,
    // as every other delete decides; the clone standing on another branch that holds it is not
    // that base. A base that cannot be read deletes nothing either.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let lane = cut(&f, "landed beside");
    f.commit(&lane.path, "work");
    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&lane), &iso),
        Ok(Discarded::BranchKept)
    );
    support::git(&f.clone, &["checkout", "-q", "-b", "side"]);
    support::git(&f.clone, &["merge", "-q", "--ff-only", &lane.branch]);

    let read = dispatchplace::branch_left(&f.plane, &tree(&lane), &iso)
        .expect("read")
        .expect("its branch is left");
    assert!(!read.deletable);
    assert_eq!(
        dispatchplace::delete_left_branch(&f.plane, &tree(&lane), &read.tip, &iso),
        Err(NotDeleted::NotMerged)
    );
    assert!(has_branch(&f, &lane.branch));

    support::git(
        &f.clone,
        &[
            "config",
            "--add",
            &format!("branch.{}.charterBase", lane.branch),
            "side",
        ],
    );
    let deleted = dispatchplace::delete_left_branch(&f.plane, &tree(&lane), &read.tip, &iso);
    assert!(deleted.is_err(), "{deleted:?}");
    assert!(has_branch(&f, &lane.branch));
}

#[test]
fn a_discard_whose_branch_has_two_recorded_bases_keeps_the_branch() {
    purlis_core::unsteered!();
    // D9.1, failing closed: a base that cannot be read (two recorded) says nothing the branch
    // reached, so Discard keeps it, though the clone's HEAD holds it.
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let lane = cut(&f, "two bases");
    f.commit(&lane.path, "work");
    support::git(&f.clone, &["merge", "-q", "--ff-only", &lane.branch]);
    support::git(
        &f.clone,
        &[
            "config",
            "--add",
            &format!("branch.{}.charterBase", lane.branch),
            "release",
        ],
    );

    assert_eq!(
        dispatchplace::discard(&f.plane, &tree(&lane), &iso),
        Ok(Discarded::BranchKept)
    );
    assert!(has_branch(&f, &lane.branch));
}

#[test]
fn a_folder_another_removal_holds_is_kept_by_the_tidy_saying_so() {
    purlis_core::unsteered!();
    // A2.3: a folder another removal has marked is that removal's. The tidy leaves it, and its
    // record says why in a word of its own, not "could not read".
    let f = support::plane_with_clone("api");
    let iso = Isolated::default();
    let id = dispatchrecord::mint();
    let lane = cut_for(&f, "marked meanwhile", &id);
    let record = recorded_as(&f.plane, &id, &lane, 7, true);
    let now: jiff::Timestamp = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&f.plane, false, false, now).expect("the state is made");
    let marking = purlis_core::prune::mark_removal(
        &f.plane,
        &purlis_core::sweep::Folder {
            ws: f.ws.clone(),
            repo: f.repo.clone(),
            piece: lane.piece.clone(),
        },
        false,
        false,
        &purlis_core::pieces::Who::here(None, None, None),
        now,
    )
    .unwrap()
    .expect("recorded");

    let tidied = dispatchplace::tidy_recorded(
        &f.plane,
        &dispatchrecord::read(&f.plane, &record).unwrap(),
        &dispatchplace::OpenChats::nobody(),
        &iso,
        Forges::none(),
    );
    assert_eq!(tidied, Tidied::Kept);
    assert!(
        lane.path.is_dir(),
        "a folder another removal holds was taken"
    );
    let kept = dispatchrecord::read(&f.plane, &record)
        .unwrap()
        .place
        .worktree
        .unwrap()
        .kept;
    assert_eq!(kept, vec![Kept::BeingRemoved]);
    marking.ended(&f.plane, false, now).expect("ended");
}

// ----- a branch that is there already (#10313) --------------------------------------------

/// `f` with a remote that moved on, whose branch `pr` holds the commit `pr-work`, pushed from
/// elsewhere and not fetched here; and the repo a dispatch naming `branch` stands on.
fn with_a_pull_requests_branch(f: &support::Fixture, branch: &str) -> Repo {
    with_a_remote_that_moved_on(f);
    let other = f.plane.join("other");
    support::git(&other, &["checkout", "-q", "-b", "pr"]);
    f.commit(&other, "pr-work");
    support::git(&other, &["push", "-q", "origin", "pr"]);
    Repo {
        on: Some(branch.to_owned()),
        ..asked_from(f, &f.workspace())
    }
}

fn cut_on(f: &support::Fixture, repo: &Repo) -> Result<Cut, Refused> {
    dispatchplace::cut(
        &f.plane,
        repo,
        "finish it",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
}

#[test]
fn a_task_stands_on_the_branch_it_named_as_the_remote_has_it_now() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    assert!(!has_branch(&f, "pr"), "the clone never had it");

    let cut = cut_on(&f, &repo).expect("it is checked out");

    assert_eq!(cut.branch, "pr");
    assert_ne!(cut.piece, "pr", "the folder's name is purlis's own");
    assert!(cut.path.join("pr-work").is_file());
    assert_eq!(cut.base, worktree::Base::Branch("main".to_owned()));
    assert_eq!(
        worktree::recorded_base(&f.clone, "pr").as_deref(),
        Some("main"),
        "what an update brings it up to"
    );

    // Taken back before its chat started, nothing of it is left.
    let undone = dispatchplace::take_back(&f.plane, &cut, &Isolated::default());
    assert_eq!(undone, Ok(purlis_core::chatpiece::Undone::Gone));
    assert!(!cut.path.exists());
    assert!(!has_branch(&f, "pr"));
}

#[test]
fn a_branch_the_clone_had_is_moved_forward_and_outlives_a_cut_taken_back() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    support::git(&f.clone, &["branch", "-q", "pr", "main"]);

    let cut = cut_on(&f, &repo).expect("it is checked out");

    assert!(cut.path.join("pr-work").is_file(), "moved forward");
    let undone = dispatchplace::take_back(&f.plane, &cut, &Isolated::default());
    assert_eq!(undone, Ok(purlis_core::chatpiece::Undone::Gone));
    assert!(has_branch(&f, "pr"), "it was there before the task");
}

#[test]
fn a_named_branch_that_cannot_be_stood_on_is_refused_and_nothing_is_left() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let pr = with_a_pull_requests_branch(&f, "pr");
    let named = |branch: &str| Repo {
        on: Some(branch.to_owned()),
        ..pr.clone()
    };

    assert_eq!(
        cut_on(&f, &named("main")).unwrap_err(),
        Refused::TheDefault {
            repo: "api".to_owned(),
            branch: "main".to_owned()
        }
    );
    let gone = cut_on(&f, &named("no-such")).unwrap_err().say();
    assert!(gone.contains("origin/no-such"), "{gone}");
    assert!(!has_branch(&f, "no-such"));

    // Its own commits here, which the remote lacks, are not moved away.
    support::git(&f.clone, &["branch", "-q", "pr", "someones-branch"]);
    let own = cut_on(&f, &pr).unwrap_err().say();
    assert!(own.contains("holds commits origin/pr does not"), "{own}");
    let kept = |name: &str| support::git(&f.clone, &["rev-parse", name]).stdout;
    assert_eq!(kept("refs/heads/pr"), kept("refs/heads/someones-branch"));

    support::git(&f.clone, &["branch", "-q", "-D", "pr"]);
    let first = cut_on(&f, &pr).expect("one folder may stand on it");
    let second = cut_on(&f, &pr).unwrap_err().say();
    assert!(second.contains("is checked out in"), "{second}");
    assert!(first.path.exists());
}

/// The folders git has a record of in the clone.
fn on_record(f: &support::Fixture) -> String {
    let listed = support::git(&f.clone, &["worktree", "list", "--porcelain"]);
    String::from_utf8(listed.stdout).unwrap()
}

#[test]
fn a_folder_that_is_gone_does_not_keep_a_new_task_off_its_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    let first = cut_on(&f, &repo).expect("the first task's folder");
    std::fs::remove_dir_all(&first.path).unwrap();
    // Another gone folder, on another branch, is nobody's business here.
    let other = f.plane.join("elsewhere");
    let shown = other.display().to_string();
    support::git(&f.clone, &["worktree", "add", "-q", "-b", "other", &shown]);
    std::fs::remove_dir_all(&other).unwrap();

    let second = cut_on(&f, &repo).expect("the branch is free");

    assert_eq!(second.branch, "pr");
    assert!(second.path.join("pr-work").is_file());
    let left = on_record(&f);
    assert!(!left.contains(&first.piece), "{left}");
    assert!(
        left.contains("elsewhere"),
        "only that branch's record goes: {left}"
    );
}

/// A cut that is refused for another reason leaves git's record of the gone folder as it was
/// (#10472).
#[test]
fn a_refused_cut_clears_no_record_of_a_gone_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    let first = cut_on(&f, &repo).expect("the first task's folder");
    f.commit(&first.path, "not-pushed");
    std::fs::remove_dir_all(&first.path).unwrap();

    let refused = cut_on(&f, &repo).unwrap_err().say();

    assert!(refused.contains("holds commits"), "{refused}");
    let left = on_record(&f);
    assert!(left.contains(&first.piece), "{left}");
}

/// The folder that holds every branch folder of the repo may be deleted with them (#10472).
#[test]
fn a_branch_is_free_where_every_branch_folder_of_the_repo_went_at_once() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    let first = cut_on(&f, &repo).expect("the first task's folder");
    std::fs::remove_dir_all(first.path.parent().unwrap()).unwrap();

    let second = cut_on(&f, &repo).expect("the branch is free");

    assert!(second.path.join("pr-work").is_file());
    let left = on_record(&f);
    assert!(!left.contains(&first.piece), "{left}");
}

/// A removal that ended and left its lock behind (#10472): git never calls a locked record one
/// it can prune.
#[test]
fn a_gone_folder_still_locked_by_purliss_own_removal_does_not_keep_its_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    let first = cut_on(&f, &repo).expect("the first task's folder");
    let shown = first.path.display().to_string();
    let reason = "purlis is removing this folder (01JGF00000000000000000000A)";
    support::git(&f.clone, &["worktree", "lock", "--reason", reason, &shown]);
    std::fs::remove_dir_all(&first.path).unwrap();

    let second = cut_on(&f, &repo).expect("the branch is free");

    assert!(second.path.join("pr-work").is_file());
    let left = on_record(&f);
    assert!(!left.contains(&first.piece), "{left}");
}

/// Someone else's lock may say the folder is only away, as on a drive that is not mounted.
#[test]
fn a_gone_folder_someone_else_locked_keeps_its_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "pr");
    let first = cut_on(&f, &repo).expect("the first task's folder");
    let shown = first.path.display().to_string();
    support::git(
        &f.clone,
        &["worktree", "lock", "--reason", "on my drive", &shown],
    );
    std::fs::remove_dir_all(&first.path).unwrap();

    let refused = cut_on(&f, &repo).unwrap_err().say();

    assert!(refused.contains("is checked out in"), "{refused}");
    let left = on_record(&f);
    assert!(left.contains(&first.piece), "{left}");
}

/// A task that ended on the remote's branch `pr`, which the default holds whole: what git would
/// call merged, and so would delete.
fn an_ended_task_on_a_merged_branch(f: &support::Fixture) -> (Repo, Cut, dispatchrecord::Record) {
    with_a_remote_that_moved_on(f);
    support::git(&f.clone, &["push", "-q", "origin", "main:refs/heads/pr"]);
    let repo = Repo {
        on: Some("pr".to_owned()),
        ..asked_from(f, &f.workspace())
    };
    let id = dispatchrecord::mint();
    let cut = dispatchplace::cut(&f.plane, &repo, "finish it", &id, &Isolated::default())
        .expect("it is checked out");
    let record = recorded_as(&f.plane, &id, &cut, 7, true);
    let record = dispatchrecord::read(&f.plane, &record).expect("a record");
    (repo, cut, record)
}

#[test]
fn a_task_on_a_branch_that_was_there_keeps_its_folder_until_it_is_tidied_and_never_its_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let (repo, cut, record) = an_ended_task_on_a_merged_branch(&f);
    assert_eq!(
        dispatchplace::standing(&f.plane, &record),
        Some(dispatchplace::Standing::Kept)
    );

    let tidied = dispatchplace::tidy_recorded(
        &f.plane,
        &record,
        &dispatchplace::OpenChats::nobody(),
        &Isolated::default(),
        Forges::none(),
    );

    assert_eq!(tidied, Tidied::FolderRemoved);
    assert!(!cut.path.exists());
    assert!(has_branch(&f, "pr"), "the branch is not purlis's to delete");

    // Nor is it offered once its folder is gone.
    let tree = Tree::of(&record).expect("its tree");
    let left = dispatchplace::branch_left(&f.plane, &tree, &Isolated::default())
        .expect("it is read")
        .expect("it is there");
    assert!(!left.deletable, "{left:?}");
    assert_eq!(
        dispatchplace::delete_left_branch(&f.plane, &tree, &left.tip, &Isolated::default()),
        Err(NotDeleted::NotCut)
    );
    assert!(has_branch(&f, "pr"));

    // And the next task may stand on it.
    let again = cut_on(&f, &repo).expect("nothing is in its way");
    assert_eq!(again.branch, "pr");
}

#[test]
fn a_branch_that_was_there_outlives_its_task_s_discard_and_is_not_merged_here() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let (_, cut, record) = an_ended_task_on_a_merged_branch(&f);
    let tree = Tree::of(&record).expect("its tree");

    assert_eq!(
        dispatchplace::merge_asked(&f.plane, &tree, &Isolated::default()),
        Err(NotMerged::NotCut)
    );
    assert_eq!(
        dispatchplace::merge(&f.plane, &tree, "any", &Isolated::default()).unwrap_err(),
        NotMerged::NotCut
    );

    assert_eq!(
        dispatchplace::discard(&f.plane, &tree, &Isolated::default()),
        Ok(Discarded::BranchKept)
    );
    assert!(!cut.path.exists());
    assert!(has_branch(&f, "pr"));
}

#[test]
fn a_cut_whose_base_is_not_recorded_leaves_a_branch_the_clone_had() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    with_a_remote_that_moved_on(&f);
    // The default holds all of it, so git's safe delete would take it.
    support::git(&f.clone, &["push", "-q", "origin", "main:refs/heads/pr"]);
    support::git(&f.clone, &["branch", "-q", "--no-track", "pr", "main"]);
    let repo = Repo {
        on: Some("pr".to_owned()),
        ..asked_from(&f, &f.workspace())
    };
    // git cannot write the clone's config, where the base goes.
    let lock = f.clone.join(".git/config.lock");
    std::fs::write(&lock, "").unwrap();

    let refused = cut_on(&f, &repo).unwrap_err().say();

    std::fs::remove_file(&lock).unwrap();
    assert!(refused.contains("pr"), "{refused}");
    assert!(has_branch(&f, "pr"), "it was there before: {refused}");
    let left = std::fs::read_dir(f.clone.parent().unwrap().join(".worktrees/api"))
        .map_or(0, Iterator::count);
    assert_eq!(left, 0, "its folder is taken back");
}

#[test]
fn a_named_branch_the_remote_lacks_is_told_from_a_remote_that_does_not_answer() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let repo = with_a_pull_requests_branch(&f, "no-such");

    let gone = cut_on(&f, &repo).unwrap_err().say();

    assert!(gone.contains("has no branch no-such"), "{gone}");
    assert!(!gone.contains("network"), "{gone}");
}

#[test]
fn a_task_that_waited_is_cut_from_its_asker_s_branch_though_that_worktree_has_gone() {
    purlis_core::unsteered!();
    // #8208: the branch is read as the task begins to wait.
    let f = support::plane_with_clone("api");
    let asker = cut(&f, "the asking chat's work");
    let mut from = Repo {
        piece: Some(asker.piece.clone()),
        ..repo(&f)
    };
    let stands = dispatchplace::stands_on(&f.plane, &from, &Isolated::default());
    assert_eq!(stands.as_deref(), Some(asker.branch.as_str()));
    from.branch = stands;
    support::git(
        &f.clone,
        &["worktree", "remove", &asker.path.to_string_lossy()],
    );
    assert!(!asker.path.exists());

    let cut = dispatchplace::cut(
        &f.plane,
        &from,
        "tidy up",
        &dispatchrecord::mint(),
        &Isolated::default(),
    )
    .expect("cut");

    assert_eq!(cut.base, worktree::Base::Branch(asker.branch));
}
