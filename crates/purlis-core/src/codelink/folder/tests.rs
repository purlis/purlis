// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A task's branch folder against real repositories: the desktop's clone, and the runner's made
//! for it from a bundle, as a start on a pool makes it (#9608).

use std::path::{Path, PathBuf};

use super::*;
use crate::codelink::moving::runs_here;
use crate::codelink::{
    AT_RUNNER, HEADS, bring_home, bundle_branch, ended_runs, give, receive, retire_runs, run_ended,
    sent_to_run,
};
use crate::codelink::{Bundled, take_back};

const WS: &str = "app";
const REPO: &str = "web";
const PIECE: &str = "fix-login-1a2b";
const POOL: &str = "builds";

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn commit(dir: &Path, file: &str) -> String {
    std::fs::write(dir.join(file), file).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            file,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// A desktop project whose clone is on a stale `main`, with a task's branch folder cut from a
/// newer commit; and a runner's project holding nothing.
struct World {
    _dir: tempfile::TempDir,
    scratch: PathBuf,
    desktop: PathBuf,
    runner: PathBuf,
    /// The desktop's clone and the task's folder in it.
    clone: PathBuf,
    tree: PathBuf,
    /// What the task's branch was cut at.
    cut: String,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let desktop = top.join("desktop");
        let runner = top.join("runner");
        let scratch = top.join("scratch");
        let clone = desktop.join("workspaces").join(WS).join(REPO);
        for folder in [&clone, &runner.join("workspaces").join(WS), &scratch] {
            std::fs::create_dir_all(folder).unwrap();
        }
        git(&clone, &["init", "-q", "-b", "main", "."]);
        commit(&clone, "README");
        git(&clone, &["config", "user.name", "Person"]);
        git(&clone, &["config", "user.email", "person@example.invalid"]);
        git(
            &clone,
            &[
                "remote",
                "add",
                "origin",
                "https://token@forge.example.invalid/acme/web.git",
            ],
        );
        // The newer commit is on the task's branch alone: the clone's own stays behind it.
        git(&clone, &["checkout", "-q", "-b", "newer"]);
        let cut = commit(&clone, "newer.txt");
        git(&clone, &["checkout", "-q", "main"]);
        let tree = desktop
            .join("workspaces")
            .join(WS)
            .join(".worktrees")
            .join(REPO)
            .join(PIECE);
        std::fs::create_dir_all(tree.parent().unwrap()).unwrap();
        git(
            &clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                PIECE,
                tree.to_str().unwrap(),
                &cut,
            ],
        );
        World {
            _dir: dir,
            scratch,
            desktop,
            runner,
            clone,
            tree,
            cut,
        }
    }

    fn runner_clone(&self) -> PathBuf {
        self.runner.join("workspaces").join(WS).join(REPO)
    }

    /// The desktop sends the clone's branch, then the task's, as a start on a pool does.
    fn send(&self) -> BranchFolder {
        let (workspace, folder) =
            branch_folder_of(&self.desktop, &self.tree).expect("it stands in a branch folder");
        assert_eq!(workspace, WS);
        for (branch, checkout) in [("main", true), (folder.branch.as_str(), false)] {
            let into = self.scratch.join("send.bundle");
            let sent = bundle_branch(&self.clone, None, branch, &[], &into, &self.scratch).unwrap();
            let bundle = (sent.bundled == Bundled::Wrote).then_some(into.as_path());
            let checkout = checkout.then(|| format!("{HEADS}{branch}"));
            receive(
                &self.runner_clone(),
                bundle,
                &sent.refs,
                checkout.as_deref(),
            )
            .unwrap();
        }
        sent_to_run(&self.clone, POOL, &folder.branch).unwrap();
        folder
    }

    /// The runner's branches, fetched back into the desktop's clone.
    fn fetch(&self) {
        let into = self.scratch.join("back.bundle");
        let (heads, bundled) = give(&self.runner_clone(), &[], &into).unwrap();
        let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
        take_back(&self.clone, POOL, bundle, &heads).unwrap();
    }
}

#[test]
fn the_desktop_names_the_branch_folder_its_identity_and_an_origin_with_no_login_in_it() {
    let world = World::new();

    let (workspace, folder) = branch_folder_of(&world.desktop, &world.tree).expect("a folder");

    assert_eq!(workspace, WS);
    assert_eq!(
        folder,
        BranchFolder {
            repo: REPO.into(),
            piece: PIECE.into(),
            branch: PIECE.into(),
            name: Some("Person".into()),
            email: Some("person@example.invalid".into()),
            origin: Some("https://forge.example.invalid/acme/web.git".into()),
            base: None,
        }
    );
    assert_eq!(
        branch_folder_of(&world.desktop, &world.clone),
        None,
        "a clone is no branch folder"
    );
}

#[test]
fn a_runner_checks_the_tasks_branch_out_at_the_commit_the_desktop_cut() {
    let world = World::new();
    let folder = world.send();

    let stood = stand(&world.runner, WS, &folder).expect("it stands there");

    assert_eq!(
        stood,
        world
            .runner
            .join("workspaces")
            .join(WS)
            .join(".worktrees")
            .join(REPO)
            .join(PIECE)
    );
    assert_eq!(git(&stood, &["branch", "--show-current"]), PIECE);
    assert_eq!(git(&stood, &["rev-parse", "HEAD"]), world.cut);
    assert_eq!(git(&stood, &["config", "user.name"]), "Person");
    assert_eq!(
        git(&stood, &["config", "user.email"]),
        "person@example.invalid"
    );
    assert_eq!(
        git(&stood, &["remote", "get-url", "origin"]),
        "https://forge.example.invalid/acme/web.git"
    );
}

#[test]
fn a_runner_records_the_base_the_desktop_cut_the_tasks_branch_from() {
    let world = World::new();
    worktree::record_base(&world.clone, PIECE, "origin/main").unwrap();
    let folder = world.send();
    assert_eq!(folder.base.as_deref(), Some("origin/main"));

    stand(&world.runner, WS, &folder).expect("it stands there");

    assert_eq!(
        worktree::recorded_base(&world.runner_clone(), PIECE).as_deref(),
        Some("origin/main")
    );
}

#[test]
fn a_base_the_chat_moved_its_branch_onto_on_the_runner_is_kept() {
    let world = World::new();
    worktree::record_base(&world.clone, PIECE, "main").unwrap();
    let folder = world.send();
    stand(&world.runner, WS, &folder).expect("it stands there");
    worktree::record_base(&world.runner_clone(), PIECE, "origin/release").unwrap();

    stand(&world.runner, WS, &folder).expect("it stands there again");

    assert_eq!(
        worktree::recorded_base(&world.runner_clone(), PIECE).as_deref(),
        Some("origin/release")
    );
}

#[test]
fn a_base_no_branch_can_be_named_starts_the_chat_without_one() {
    let world = World::new();
    let folder = BranchFolder {
        base: Some("--upload-pack=x".into()),
        ..world.send()
    };

    stand(&world.runner, WS, &folder).expect("it stands there");

    assert_eq!(worktree::recorded_base(&world.runner_clone(), PIECE), None);
}

#[test]
fn a_folder_already_on_the_runner_keeps_the_work_in_it() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let work = commit(&stood, "task.txt");

    let again = stand(&world.runner, WS, &folder).expect("it stands there again");

    assert_eq!(again, stood);
    assert_eq!(git(&again, &["rev-parse", "HEAD"]), work);
}

#[test]
fn a_tasks_commits_come_onto_its_branch_folder_here() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let work = commit(&stood, "task.txt");
    world.fetch();

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), work);
    assert_eq!(git(&world.tree, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(world.tree.join("task.txt")).unwrap(),
        "task.txt"
    );
}

#[test]
fn a_branch_with_work_of_its_own_here_is_left_as_it_is() {
    for own in ["uncommitted", "committed"] {
        let world = World::new();
        let folder = world.send();
        let stood = stand(&world.runner, WS, &folder).expect("it stands there");
        commit(&stood, "task.txt");
        world.fetch();
        let here = if own == "committed" {
            commit(&world.tree, "here.txt")
        } else {
            std::fs::write(world.tree.join("README"), "changed here\n").unwrap();
            world.cut.clone()
        };

        bring_home(&world.clone, &world.scratch, POOL).unwrap();

        assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), here, "{own}");
        assert!(!world.tree.join("task.txt").exists(), "{own}");
    }
}

#[test]
fn a_branch_never_sent_to_run_is_not_moved_by_a_fetch() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    commit(&stood, "task.txt");
    world.fetch();
    git(
        &world.clone,
        &["update-ref", "-d", &format!("{AT_RUNNER}{POOL}/{PIECE}")],
    );

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), world.cut);
}

#[test]
fn commits_that_change_what_runs_here_wait_under_the_pools_name() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let work = commit(&stood, ".envrc");
    world.fetch();

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), world.cut);
    assert!(!world.tree.join(".envrc").exists());
    assert_eq!(
        git(&world.clone, &["rev-parse", &format!("{POOL}/{PIECE}")]),
        work
    );
}

#[test]
fn a_change_only_staged_here_keeps_the_branch_where_it_is() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    commit(&stood, "task.txt");
    world.fetch();
    git(&world.tree, &["rm", "-q", "--cached", "newer.txt"]);

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), world.cut);
    assert!(
        git(&world.tree, &["status", "--porcelain"]).contains("D  newer.txt"),
        "what was staged still is"
    );
}

#[test]
fn a_branch_no_folder_here_is_on_is_not_moved() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    commit(&stood, "task.txt");
    world.fetch();
    git(&world.tree, &["checkout", "-q", "--detach"]);

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.clone, &["rev-parse", PIECE]), world.cut);
}

#[test]
fn a_branch_whose_folder_will_not_take_the_commits_holds_no_other_back() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let work = commit(&stood, "task.txt");
    // A branch sorted before the task's, whose folder has a file the runner's commit adds.
    let other = "a-first-1a2b";
    let second = world.tree.with_file_name(other);
    git(
        &world.clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            other,
            second.to_str().unwrap(),
            &world.cut,
        ],
    );
    sent_to_run(&world.clone, POOL, other).unwrap();
    std::fs::create_dir_all(world.clone.join(".git/info")).unwrap();
    std::fs::write(world.clone.join(".git/info/exclude"), "clash.txt\n").unwrap();
    std::fs::write(second.join("clash.txt"), "mine\n").unwrap();
    git(&world.runner_clone(), &["branch", other, &world.cut]);
    let there = world.scratch.join("there");
    git(
        &world.runner_clone(),
        &["worktree", "add", "-q", there.to_str().unwrap(), other],
    );
    commit(&there, "clash.txt");
    world.fetch();

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), work);
    assert_eq!(
        std::fs::read_to_string(second.join("clash.txt")).unwrap(),
        "mine\n"
    );
}

#[test]
fn a_folder_left_on_another_branch_starts_no_chat() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    git(&stood, &["checkout", "-q", "-b", "elsewhere"]);

    let why = stand(&world.runner, WS, &folder).expect_err("not on its branch");

    assert!(why.contains(PIECE), "{why}");
}

#[test]
fn a_branch_an_earlier_task_s_folder_is_still_on_starts_no_chat_and_says_what_to_do() {
    // #10313: two tasks may name one branch, and a pool's runner keeps the first one's folder.
    let world = World::new();
    let folder = world.send();
    let first = stand(&world.runner, WS, &folder).expect("it stands there");
    let work = commit(&first, "task.txt");

    let second = BranchFolder {
        piece: "again-3c4d".into(),
        ..folder
    };
    let why = stand(&world.runner, WS, &second).expect_err("the branch is taken");

    assert!(
        why.contains(PIECE) && why.contains("this computer"),
        "{why}"
    );
    assert_eq!(git(&first, &["rev-parse", "HEAD"]), work, "left as it was");
}

/// An earlier task's folder that is gone holds nothing, whatever git still has on record of it
/// (#10472).
#[test]
fn a_branch_whose_earlier_folder_is_gone_is_checked_out_again() {
    let world = World::new();
    let folder = world.send();
    let first = stand(&world.runner, WS, &folder).expect("it stands there");
    std::fs::remove_dir_all(&first).unwrap();

    let second = BranchFolder {
        piece: "again-3c4d".into(),
        ..folder
    };
    let stood = stand(&world.runner, WS, &second).expect("the branch is free");

    assert_ne!(stood, first);
    assert_eq!(git(&stood, &["rev-parse", "HEAD"]), world.cut);
}

#[test]
fn a_name_the_file_system_reads_as_one_that_runs_here_is_one_that_runs_here() {
    // The long s and the Kelvin sign open as `s` and `k` where names ignore case.
    for name in [
        "package.j\u{17f}on",
        "Ma\u{212a}efile",
        "build.r\u{17f}",
        "a/.vs\u{212a}ode/x",
    ] {
        let name = name.replace("vs\u{212a}ode", "v\u{17f}code");
        assert!(runs_here(&name), "{name}");
    }
    assert!(!runs_here("src/main.rs"));
}

#[test]
fn commits_that_delete_what_runs_here_wait_too() {
    let world = World::new();
    commit(&world.tree, ".envrc");
    let base = git(&world.tree, &["rev-parse", "HEAD"]);
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    git(&stood, &["rm", "-q", ".envrc"]);
    commit(&stood, "task.txt");
    world.fetch();

    bring_home(&world.clone, &world.scratch, POOL).unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), base);
    assert!(world.tree.join(".envrc").exists());
}

#[test]
fn a_branch_sent_to_one_pool_is_not_moved_by_a_fetch_from_another() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    commit(&stood, "task.txt");
    let into = world.scratch.join("back.bundle");
    let (heads, bundled) = give(&world.runner_clone(), &[], &into).unwrap();
    let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
    take_back(&world.clone, "other", bundle, &heads).unwrap();

    bring_home(&world.clone, &world.scratch, "other").unwrap();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), world.cut);
}

#[test]
fn once_the_tasks_chat_ends_one_more_fetch_brings_its_branch_and_no_later_one() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let first = commit(&stood, "task.txt");
    run_ended(&world.desktop, &world.tree).unwrap();
    world.fetch_whole();
    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), first);

    commit(&stood, "later.txt");
    world.fetch_whole();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), first);
}

#[test]
fn one_runners_answer_alone_leaves_an_ended_task_its_one_move() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    run_ended(&world.desktop, &world.tree).unwrap();
    // A draining runner's answer, with nothing new in it: the pool's own has yet to say.
    world.fetch();
    bring_home(&world.clone, &world.scratch, POOL).unwrap();
    let work = commit(&stood, "task.txt");
    world.fetch_whole();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), work);
}

#[test]
fn a_task_ended_with_its_folder_off_its_branch_is_still_moved_only_once_more() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let first = commit(&stood, "task.txt");
    git(&world.tree, &["checkout", "-q", "--detach"]);
    run_ended(&world.desktop, &world.tree).unwrap();
    git(&world.tree, &["checkout", "-q", PIECE]);
    world.fetch_whole();
    commit(&stood, "later.txt");
    world.fetch_whole();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), first);
}

impl World {
    /// A fetch that asked every runner of the pool, as the window makes it: what is owed is
    /// listed before it asks, and spent after it.
    fn fetch_whole(&self) {
        let owed = ended_runs(&self.clone, POOL).unwrap();
        self.fetch();
        bring_home(&self.clone, &self.scratch, POOL).unwrap();
        retire_runs(&self.clone, &owed);
    }
}

#[test]
fn an_owed_move_is_spent_by_the_next_fetch_even_where_nothing_moved() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    run_ended(&world.desktop, &world.tree).unwrap();
    world.fetch_whole();
    commit(&stood, "later.txt");

    world.fetch_whole();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), world.cut);
}

#[test]
fn a_chat_that_ends_while_a_fetch_runs_keeps_its_owed_move() {
    let world = World::new();
    let folder = world.send();
    let stood = stand(&world.runner, WS, &folder).expect("it stands there");
    let owed = ended_runs(&world.clone, POOL).unwrap();
    run_ended(&world.desktop, &world.tree).unwrap();
    retire_runs(&world.clone, &owed);
    let work = commit(&stood, "task.txt");

    world.fetch_whole();

    assert_eq!(git(&world.tree, &["rev-parse", "HEAD"]), work);
}

#[test]
fn a_capital_sharp_s_reads_as_the_two_letters_it_opens_as() {
    assert!(runs_here("a/.vs\u{1e9e}/x") == runs_here("a/.vsss/x"));
    let lower: String = "\u{1e9e}".chars().flat_map(char::to_lowercase).collect();
    assert_eq!(lower, "\u{df}");
}
