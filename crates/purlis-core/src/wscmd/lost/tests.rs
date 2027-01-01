// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every way of removing a clone against every kind of work** (#11201), with real git: each
//! pair refuses and names the work, and each harmless clone goes without a word.

use std::path::{Path, PathBuf};

use crate::repocmd::Say;
use crate::wscmd::{self, remove::Removal};

/// A project with one workspace `beta`, and the remote its clone `svc` was made from: all of it
/// in one temporary folder, which every path below is checked to be in.
struct World {
    dir: tempfile::TempDir,
}

impl World {
    /// `svc` cloned from a remote whose `main` holds one commit.
    fn new() -> Self {
        let world = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(world.at("project/workspaces/beta")).unwrap();
        std::fs::write(world.at("project/charter.toml"), "").unwrap();
        world.remote("remote.git", "seed");
        world.cloned("remote.git", "project/workspaces/beta/svc");
        world
    }

    fn at(&self, below: &str) -> PathBuf {
        let path = self.dir.path().join(below);
        assert!(
            path.starts_with(self.dir.path()) && !below.contains(".."),
            "{below} is not in the test's own folder"
        );
        path
    }

    fn root(&self) -> PathBuf {
        self.at("project")
    }

    fn clone(&self) -> PathBuf {
        self.at("project/workspaces/beta/svc")
    }

    /// A bare repository `name` holding one commit on `main`, pushed from a folder `seed`.
    fn remote(&self, name: &str, seed: &str) {
        let (bare, seed) = (self.at(name), self.at(seed));
        for folder in [&bare, &seed] {
            std::fs::create_dir_all(folder).unwrap();
        }
        git(&bare, &["init", "-q", "--bare", "-b", "main"]);
        git(&seed, &["init", "-q", "-b", "main"]);
        identity(&seed);
        commit(&seed, "README.md");
        git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&seed, &["push", "-q", "origin", "main"]);
    }

    fn cloned(&self, remote: &str, to: &str) {
        let (remote, to) = (self.at(remote), self.at(to));
        git(
            self.dir.path(),
            &[
                "clone",
                "-q",
                remote.to_str().unwrap(),
                to.to_str().unwrap(),
            ],
        );
        identity(&to);
    }

    /// What the remote's `main` gains: `file`, committed in `seed` and pushed.
    fn lands(&self, file: &str) {
        let seed = self.at("seed");
        std::fs::write(seed.join(file), format!("{file}\n")).unwrap();
        git(&seed, &["add", "-A"]);
        // Its own words, so it is never the very commit a branch made in the same second.
        git(&seed, &["commit", "-qm", &format!("{file} (#1)")]);
        git(&seed, &["push", "-q", "origin", "main"]);
    }
}

fn git(at: &Path, argv: &[&str]) -> String {
    let run = crate::testgit::run(at, argv);
    assert!(run.ok(), "git {argv:?} failed: {}", run.err);
    run.out.trim().to_owned()
}

fn identity(at: &Path) {
    git(at, &["config", "user.email", "t@example.com"]);
    git(at, &["config", "user.name", "T"]);
}

/// One commit in `at`, adding `file`.
fn commit(at: &Path, file: &str) {
    std::fs::write(at.join(file), format!("{file}\n")).unwrap();
    git(at, &["add", "-A"]);
    git(at, &["commit", "-qm", file]);
}

fn commits(at: &Path, files: &[&str]) {
    for file in files {
        commit(at, file);
    }
}

/// An act that deletes a clone.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// `purlis workspace remove`, and Delete workspace in the window.
    Workspace,
    /// A repo taken out of a workspace, in the window.
    Repo,
}

const WAYS: [Way; 2] = [Way::Workspace, Way::Repo];

impl Way {
    fn run(self, root: &Path) -> (Removal, Vec<String>) {
        let mut said = Vec::new();
        let mut say = |line: Say| said.push(line.to_string());
        let done = match self {
            Way::Workspace => wscmd::remove::remove(root, "beta", false, &mut say),
            Way::Repo => wscmd::drop::drop_repo(root, "beta", "svc", &mut say),
        };
        (done, said)
    }
}

/// A case: what it is, how the world comes to it, and what is said of it.
type Case = (&'static str, fn(&World), &'static [&'static str]);

/// Every pair of a way and a case, and each that did not refuse naming exactly the work.
fn unnamed(cases: &[Case]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (case, made, names) in cases {
        for way in WAYS {
            let world = World::new();
            made(&world);
            let (done, said) = way.run(&world.root());
            let named: Vec<&str> = done.refused_over.iter().map(|r| r.said.as_str()).collect();
            let as_expected = named.len() == names.len()
                && names.iter().all(|name| {
                    named.iter().any(|said| said.starts_with(name))
                        && said.iter().any(|line| line.contains(name))
                });
            if done.code != 2 || !as_expected || !world.clone().exists() {
                wrong.push(format!(
                    "{way:?}, {case}: exit {}, named {named:?}, the clone {}",
                    done.code,
                    if world.clone().exists() {
                        "kept"
                    } else {
                        "DELETED"
                    }
                ));
            }
        }
    }
    wrong
}

/// Every pair of a way and a case that was refused, or not removed.
fn cried_wolf(cases: &[Case]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (case, made, _) in cases {
        for way in WAYS {
            let world = World::new();
            made(&world);
            let (done, said) = way.run(&world.root());
            if done.code != 0 || world.clone().exists() {
                wrong.push(format!("{way:?}, {case}: exit {}, {said:?}", done.code));
            }
        }
    }
    wrong
}

#[test]
fn every_way_of_removing_a_clone_refuses_over_every_kind_of_work_and_names_it() {
    let cases: &[Case] = &[
        (
            "a changed file",
            |w| std::fs::write(w.clone().join("README.md"), "changed\n").unwrap(),
            &["svc: uncommitted changes"],
        ),
        (
            "a new file",
            |w| std::fs::write(w.clone().join("new.txt"), "new\n").unwrap(),
            &["svc: uncommitted changes"],
        ),
        (
            "ahead of its upstream",
            |w| commit(&w.clone(), "a"),
            &["svc: 1 commit on main that no remote branch here has"],
        ),
        (
            "a branch with no upstream",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix-login"]);
                commits(&w.clone(), &["a", "b", "c"]);
            },
            &["svc: 3 commits on fix-login that no remote branch here has"],
        ),
        (
            "another branch than the one checked out",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix-login"]);
                commits(&w.clone(), &["a", "b", "c"]);
                git(&w.clone(), &["switch", "-q", "main"]);
            },
            &["svc: 3 commits on fix-login that no remote branch here has"],
        ),
        (
            "two stashes",
            |w| {
                for text in ["one\n", "two\n"] {
                    std::fs::write(w.clone().join("README.md"), text).unwrap();
                    git(&w.clone(), &["stash", "-q"]);
                }
            },
            &["svc: 2 stashes"],
        ),
        (
            "a detached HEAD",
            |w| {
                git(&w.clone(), &["switch", "-q", "--detach"]);
                commit(&w.clone(), "a");
            },
            &["svc: 1 commit on no branch that no remote branch here has"],
        ),
        (
            "uncommitted work and a branch, both",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix-login"]);
                commit(&w.clone(), "a");
                std::fs::write(w.clone().join("new.txt"), "new\n").unwrap();
            },
            &[
                "svc: uncommitted changes",
                "svc: 1 commit on fix-login that no remote branch here has",
            ],
        ),
        (
            // The way there by safe steps: a chat's folder is discarded, and its branch kept
            // because it holds work.
            "a branch kept when its folder went",
            |w| {
                let folder = w.at("project/workspaces/beta/.worktrees/svc/task");
                let named = folder.to_str().unwrap();
                git(&w.clone(), &["worktree", "add", "-q", "-b", "task", named]);
                commit(&folder, "a");
                git(&w.clone(), &["worktree", "remove", named]);
            },
            &["svc: 1 commit on task that no remote branch here has"],
        ),
    ];
    let wrong = unnamed(cases);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_clone_git_cannot_read_is_kept_by_every_way_of_removing_it() {
    // charter#917: what could not be read is never "nothing". A repo's own removal stops as it
    // lists the branch folders, before the guard, so what the two share is asked here.
    // And where the project is a repository, git does not climb to it and answer for that one.
    for project_is_a_repository in [false, true] {
        for way in WAYS {
            let world = World::new();
            if project_is_a_repository {
                std::fs::write(world.root().join(".gitignore"), "workspaces/\n").unwrap();
                git(&world.root(), &["init", "-q", "-b", "main"]);
                identity(&world.root());
                git(&world.root(), &["add", "-A"]);
                git(&world.root(), &["commit", "-qm", "the project"]);
                let url = "https://example.com/project.git";
                git(&world.root(), &["remote", "add", "origin", url]);
                let main = "refs/remotes/origin/main";
                git(&world.root(), &["update-ref", main, "HEAD"]);
            }
            std::fs::write(world.clone().join(".git/HEAD"), "not a head\n").unwrap();
            let (done, said) = way.run(&world.root());
            let case = format!("{way:?}, {project_is_a_repository}: {said:?}");
            assert_ne!(done.code, 0, "{case}");
            assert!(said[0].contains("svc"), "{case}");
            assert!(world.clone().exists(), "{case}");
        }
    }
}

#[test]
fn a_clone_that_loses_nothing_goes_without_a_word() {
    // charter#104: a guard that fires on the harmless common case teaches people to force.
    let cases: &[Case] = &[
        ("as it was cloned", |_| {}, &[]),
        (
            "a branch with no commit of its own",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fresh"]);
            },
            &[],
        ),
        (
            "a branch pushed with no upstream set",
            |w| {
                git(&w.clone(), &["switch", "-qc", "sent"]);
                commit(&w.clone(), "a");
                git(&w.clone(), &["push", "-q", "origin", "sent"]);
                git(&w.clone(), &["switch", "-q", "main"]);
            },
            &[],
        ),
        (
            "a detached HEAD on a pushed commit",
            |w| {
                git(&w.clone(), &["switch", "-q", "--detach"]);
            },
            &[],
        ),
        (
            "a fresh repository without commits",
            |w| {
                std::fs::remove_dir_all(w.clone()).unwrap();
                std::fs::create_dir_all(w.clone()).unwrap();
                git(&w.clone(), &["init", "-q", "-b", "main"]);
            },
            &[],
        ),
    ];
    let wrong = cried_wolf(cases);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A branch `fix-login` in the clone with one commit for each of `files`, pushed, and `main`
/// checked out again.
fn a_sent_branch(w: &World, files: &[&str]) {
    git(&w.clone(), &["switch", "-qc", "fix-login"]);
    commits(&w.clone(), files);
    git(&w.clone(), &["push", "-q", "-u", "origin", "fix-login"]);
    git(&w.clone(), &["switch", "-q", "main"]);
}

/// The remote's branch gone, and the clone told: what a forge does as it merges.
fn gone_from_the_remote(w: &World, branch: &str) {
    git(&w.at("remote.git"), &["branch", "-qD", branch]);
    git(&w.clone(), &["fetch", "-q", "--prune", "origin"]);
}

/// The clone's `sub`, a submodule of another remote, sent to the clone's own remote.
fn with_a_submodule(w: &World) -> PathBuf {
    w.remote("sub.git", "sub-seed");
    w.cloned("sub.git", "project/workspaces/beta/svc/sub");
    let (clone, sub) = (w.clone(), w.clone().join("sub"));
    let module = clone.join(".git/modules/sub");
    std::fs::create_dir_all(clone.join(".git/modules")).unwrap();
    std::fs::rename(sub.join(".git"), &module).unwrap();
    std::fs::write(sub.join(".git"), "gitdir: ../.git/modules/sub\n").unwrap();
    git(&sub, &["config", "core.worktree", "../../../sub"]);
    std::fs::write(
        clone.join(".gitmodules"),
        "[submodule \"sub\"]\n\tpath = sub\n\turl = ../sub.git\n",
    )
    .unwrap();
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-qm", "a submodule"]);
    git(&clone, &["push", "-q", "origin", "main"]);
    sub
}

#[test]
fn work_that_is_harder_to_see_is_named_too() {
    let cases: &[Case] = &[
        (
            "a repository with no remote: its commits exist only here",
            |w| {
                git(&w.clone(), &["remote", "remove", "origin"]);
            },
            &["svc: 1 commit on main that no remote branch here has"],
        ),
        (
            "a branch whose remote branch was deleted unmerged",
            |w| {
                a_sent_branch(w, &["a", "b"]);
                gone_from_the_remote(w, "fix-login");
            },
            &["svc: 2 commits on fix-login that no remote branch here has"],
        ),
        (
            "a squash-merged branch with a commit made since",
            |w| {
                a_sent_branch(w, &["a"]);
                w.lands("a");
                gone_from_the_remote(w, "fix-login");
                git(&w.clone(), &["switch", "-q", "fix-login"]);
                commit(&w.clone(), "since");
            },
            &["svc: 2 commits on fix-login that no remote branch here has"],
        ),
        (
            "work made and then reverted, which changes nothing now",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix-login"]);
                commit(&w.clone(), "a");
                git(&w.clone(), &["revert", "--no-edit", "HEAD"]);
            },
            &["svc: 2 commits on fix-login that no remote branch here has"],
        ),
        (
            "a commit in a submodule",
            |w| {
                let sub = with_a_submodule(w);
                commit(&sub, "a");
                git(&w.clone(), &["add", "-A"]);
                git(&w.clone(), &["commit", "-qm", "the submodule moved"]);
                git(&w.clone(), &["push", "-q", "origin", "main"]);
            },
            &["svc/sub: 1 commit on main that no remote branch here has"],
        ),
        (
            "a changed file in a submodule",
            |w| {
                let sub = with_a_submodule(w);
                std::fs::write(sub.join("README.md"), "changed\n").unwrap();
            },
            &["svc/sub: uncommitted changes"],
        ),
        (
            // purlis keeps it as a remote-tracking ref, and no remote has it.
            "a branch that came back from a runner",
            |w| {
                git(&w.clone(), &["switch", "-qc", "there"]);
                commit(&w.clone(), "a");
                git(
                    &w.clone(),
                    &["update-ref", "refs/remotes/builds/fix", "HEAD"],
                );
                git(&w.clone(), &["switch", "-q", "main"]);
                git(&w.clone(), &["branch", "-qD", "there"]);
            },
            &["svc: 1 commit on builds/fix that no remote branch here has"],
        ),
        (
            "a branch that is here and at a runner",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix"]);
                commit(&w.clone(), "a");
                git(
                    &w.clone(),
                    &["update-ref", "refs/remotes/builds/fix", "HEAD"],
                );
            },
            &["svc: 1 commit on fix that no remote branch here has"],
        ),
        (
            "a branch kept from a runner pool forgotten since",
            |w| {
                git(&w.clone(), &["switch", "-qc", "there"]);
                commit(&w.clone(), "a");
                let kept = format!(
                    "{}builds/01ARZ3NDEKTSV4RRFFQ69G5FAV/fix",
                    crate::codelink::LEFT
                );
                git(&w.clone(), &["update-ref", &kept, "HEAD"]);
                git(&w.clone(), &["switch", "-q", "main"]);
                git(&w.clone(), &["branch", "-qD", "there"]);
            },
            &["svc: 1 commit on builds/fix that no remote branch here has"],
        ),
        (
            // `new` is on the remote whole, and it rewrote what `old` below it holds.
            "a branch under a squash-merged one that rewrote it",
            |w| {
                git(&w.clone(), &["switch", "-qc", "old"]);
                std::fs::write(w.clone().join("a"), "the first way\n").unwrap();
                git(&w.clone(), &["add", "-A"]);
                git(&w.clone(), &["commit", "-qm", "the first way"]);
                git(&w.clone(), &["switch", "-qc", "new"]);
                std::fs::write(w.clone().join("a"), "a\n").unwrap();
                git(&w.clone(), &["commit", "-qam", "another way"]);
                git(&w.clone(), &["switch", "-q", "main"]);
                w.lands("a");
                git(&w.clone(), &["fetch", "-q", "origin"]);
                git(&w.clone(), &["remote", "set-head", "origin", "main"]);
            },
            &["svc: 1 commit on old that no remote branch here has"],
        ),
        (
            "changes a paused rebase set aside",
            |w| {
                let paused = w.clone().join(".git/rebase-merge");
                std::fs::create_dir_all(&paused).unwrap();
                let head = git(&w.clone(), &["rev-parse", "HEAD"]);
                std::fs::write(paused.join("autostash"), format!("{head}\n")).unwrap();
            },
            &["svc: 1 stash"],
        ),
        (
            "a branch whose file has a name git will not take",
            |w| {
                let head = git(&w.clone(), &["rev-parse", "HEAD"]);
                let at = w.clone().join(".git/refs/heads/fix 2");
                std::fs::write(at, format!("{head}\n")).unwrap();
            },
            &["svc: could not be read"],
        ),
        (
            "a branch git cannot read",
            |w| std::fs::write(w.clone().join(".git/refs/heads/torn"), "garbage\n").unwrap(),
            &["svc: could not be read"],
        ),
        (
            "a branch whose commit is not there",
            |w| {
                let nowhere = format!("{}\n", "1".repeat(40));
                std::fs::write(w.clone().join(".git/refs/heads/torn"), nowhere).unwrap();
            },
            &["svc: could not be read"],
        ),
        (
            // Said once, by the branch that holds them all.
            "a branch stacked on another",
            |w| {
                git(&w.clone(), &["switch", "-qc", "below"]);
                commit(&w.clone(), "a");
                git(&w.clone(), &["switch", "-qc", "above"]);
                commit(&w.clone(), "b");
            },
            &["svc: 2 commits on above that no remote branch here has"],
        ),
        (
            "more branches than a list is read through",
            |w| {
                for nth in 1..=9 {
                    let branch = format!("lane-{nth}");
                    git(&w.clone(), &["switch", "-qc", &branch, "main"]);
                    commits(&w.clone(), &[&format!("{nth}a"), &format!("{nth}b")]);
                }
                git(&w.clone(), &["switch", "-q", "main"]);
            },
            &[
                "svc: 2 commits on lane-1 that no remote branch here has",
                "svc: 2 commits on lane-2 that no remote branch here has",
                "svc: 2 commits on lane-3 that no remote branch here has",
                "svc: 2 commits on lane-4 that no remote branch here has",
                "svc: 2 commits on lane-5 that no remote branch here has",
                "svc: 8 commits on 4 more branches that no remote branch here has",
            ],
        ),
    ];
    let wrong = unnamed(cases);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn work_the_remote_has_under_other_commits_is_not_cried_over() {
    let cases: &[Case] = &[
        (
            "a squash-merged branch, deleted there and pruned here",
            |w| {
                a_sent_branch(w, &["a", "b"]);
                let seed = w.at("seed");
                for file in ["a", "b"] {
                    std::fs::write(seed.join(file), format!("{file}\n")).unwrap();
                }
                git(&seed, &["add", "-A"]);
                git(&seed, &["commit", "-qm", "both (#1)"]);
                git(&seed, &["push", "-q", "origin", "main"]);
                gone_from_the_remote(w, "fix-login");
                git(&w.clone(), &["remote", "set-head", "origin", "main"]);
            },
            &[],
        ),
        (
            "the same, and its file changed there again since",
            |w| {
                a_sent_branch(w, &["a"]);
                w.lands("a");
                let seed = w.at("seed");
                std::fs::write(seed.join("a"), "changed since\n").unwrap();
                git(&seed, &["commit", "-qam", "later"]);
                git(&seed, &["push", "-q", "origin", "main"]);
                gone_from_the_remote(w, "fix-login");
                git(&w.clone(), &["remote", "set-head", "origin", "main"]);
            },
            &[],
        ),
        (
            "a branch sent as one commit",
            |w| {
                git(&w.clone(), &["switch", "-qc", "fix-login"]);
                commits(&w.clone(), &["a", "b"]);
                let one = git(
                    &w.clone(),
                    &["commit-tree", "HEAD^{tree}", "-p", "main", "-m", "one"],
                );
                let to = format!("{one}:refs/heads/fix-login");
                git(&w.clone(), &["push", "-q", "origin", &to]);
            },
            &[],
        ),
        (
            "a clone whose remote renamed its default branch",
            |w| {
                git(
                    &w.clone(),
                    &[
                        "symbolic-ref",
                        "refs/remotes/origin/HEAD",
                        "refs/remotes/origin/gone",
                    ],
                );
            },
            &[],
        ),
        (
            "a runner's branch whose commit is on the remote",
            |w| {
                git(
                    &w.clone(),
                    &["update-ref", "refs/remotes/builds/main", "HEAD"],
                );
            },
            &[],
        ),
        (
            "a submodule whose commit is pushed",
            |w| {
                with_a_submodule(w);
            },
            &[],
        ),
        (
            "a shallow clone, fetched again as shallow",
            |w| {
                let remote = format!("file://{}", w.at("remote.git").display());
                std::fs::remove_dir_all(w.clone()).unwrap();
                let clone = w.clone();
                let to = clone.to_str().unwrap();
                git(&w.root(), &["clone", "-q", "--depth", "1", &remote, to]);
                w.lands("a");
                w.lands("b");
                git(&w.clone(), &["fetch", "-q", "--depth", "1", "origin"]);
            },
            &[],
        ),
    ];
    let wrong = cried_wolf(cases);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn named(done: &Removal) -> Vec<String> {
    done.refused_over.iter().map(|r| r.said.clone()).collect()
}

/// A git that does as the real one, but for `verb`, where it runs `instead`.
fn a_git_that_fails(world: &World, verb: &str, instead: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let at = world.at("a-git");
    let real = crate::worktree::git::real_binary();
    std::fs::write(
        &at,
        format!(
            "#!/bin/sh\nfor word in \"$@\"; do\n  [ \"$word\" = {verb} ] && {{ {instead}; }}\n\
             done\nexec '{}' \"$@\"\n",
            real.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    at
}

#[test]
fn a_git_that_fails_part_way_is_said_and_never_read_as_nothing() {
    for verb in ["for-each-ref", "rev-list"] {
        for way in WAYS {
            let world = World::new();
            let failing = a_git_that_fails(&world, verb, "echo 'fatal: torn' >&2; exit 128");
            let (done, said) =
                crate::worktree::git::with_stand_in(&failing, || way.run(&world.root()));
            assert_eq!(done.code, 2, "{verb}, {way:?}: {said:?}");
            assert_eq!(named(&done), ["svc: could not be read — fatal: torn"]);
            assert!(world.clone().exists());
        }
    }
}

fn over(root: &Path, discard: wscmd::remove::Discard<'_>) -> (Removal, Vec<String>) {
    let mut said = Vec::new();
    let mut say = |line: Say| said.push(line.to_string());
    let done = wscmd::remove::remove_discarding(root, "beta", discard, &mut say);
    (done, said)
}

#[test]
fn a_branch_open_in_a_folder_is_named_by_that_folder_and_one_on_no_branch_too() {
    let world = World::new();
    let below = "project/workspaces/beta/.worktrees/svc";
    let (task, loose, far) = (
        world.at(&format!("{below}/task")),
        world.at(&format!("{below}/loose")),
        world.at("far"),
    );
    let path = |at: &PathBuf| at.to_str().unwrap().to_owned();
    git(
        &world.clone(),
        &["worktree", "add", "-q", "-b", "task", &path(&task)],
    );
    git(
        &world.clone(),
        &["worktree", "add", "-q", "--detach", &path(&loose)],
    );
    git(
        &world.clone(),
        &["worktree", "add", "-q", "--detach", &path(&far)],
    );
    // `task`'s commit is on another local branch as well, which goes with the clone too.
    commit(&task, "a");
    git(&world.clone(), &["branch", "zz-copy", "task"]);
    commits(&loose, &["b", "c"]);
    commit(&far, "d");

    let (done, _) = over(&world.root(), wscmd::remove::Discard::Nothing);

    let mut names = named(&done);
    names.sort();
    assert_eq!(
        names,
        [
            "svc/loose: 2 commits on no branch that no remote branch here has",
            "svc/task: 1 commit on task that no remote branch here has",
            "svc: 1 commit on no branch that no remote branch here has",
        ]
    );
}

#[test]
fn work_made_after_the_person_was_asked_stops_the_removal_they_said_yes_to() {
    use wscmd::remove::Discard;
    let world = World::new();
    commit(&world.clone(), "a");
    let (asked, _) = over(&world.root(), Discard::Nothing);
    let shown = named(&asked);
    assert_eq!(
        shown,
        ["svc: 1 commit on main that no remote branch here has"]
    );

    commit(&world.clone(), "b");
    let (again, said) = over(&world.root(), Discard::Shown(&shown));

    assert_eq!(again.code, 2, "{said:?}");
    assert!(world.clone().exists());
    let now = named(&again);
    assert_eq!(
        now,
        ["svc: 2 commits on main that no remote branch here has"]
    );
    assert!(said[0].contains("changed after you were asked"), "{said:?}");

    let (gone, said) = over(&world.root(), Discard::Shown(&now));
    assert_eq!(gone.code, 0, "{said:?}");
    assert!(!world.clone().exists());
}

#[test]
fn a_forced_removal_names_what_goes() {
    let world = World::new();
    commit(&world.clone(), "a");
    let (done, said) = over(&world.root(), wscmd::remove::Discard::Everything);
    assert_eq!(done.code, 0, "{said:?}");
    assert_eq!(
        said[0],
        "! Discarding work with 'beta': svc: 1 commit on main that no remote branch here has."
    );
}

/// Every line the guard says of the workspace, sorted.
fn at_risk(world: &World) -> Vec<String> {
    let found = wscmd::work_at_risk(&world.root(), "beta");
    let mut said: Vec<String> = found.into_iter().map(|risk| risk.said).collect();
    said.sort();
    said
}

/// The workspace's repo is `repos/svc` from now on, which holds nothing of its own: `svc` beside
/// it is no clone of the workspace's, and neither is `repos/memory`, a name purlis keeps.
fn with_a_repo_of_the_same_name_in_repos(w: &World) {
    let repos = "project/workspaces/beta/repos";
    std::fs::create_dir_all(w.at(repos)).unwrap();
    w.cloned("remote.git", &format!("{repos}/svc"));
    w.cloned("remote.git", &format!("{repos}/memory"));
}

#[test]
fn a_repository_that_is_no_clone_of_the_workspace_is_read_all_the_same() {
    let world = World::new();
    with_a_repo_of_the_same_name_in_repos(&world);
    assert_eq!(at_risk(&world), [""; 0]);

    let world = World::new();
    let task = world.at("project/workspaces/beta/.worktrees/svc/task");
    let path = task.to_str().unwrap();
    git(
        &world.clone(),
        &["worktree", "add", "-q", "-b", "task", path],
    );
    commit(&task, "a");
    git(&world.clone(), &["switch", "-qc", "fix-login"]);
    commit(&world.clone(), "b");
    std::fs::write(world.clone().join("README.md"), "changed\n").unwrap();
    with_a_repo_of_the_same_name_in_repos(&world);
    commit(&world.at("project/workspaces/beta/repos/memory"), "c");

    let (done, said) = over(&world.root(), wscmd::remove::Discard::Nothing);

    assert_eq!(done.code, 2, "{said:?}");
    assert!(world.clone().exists());
    let mut names = named(&done);
    names.sort();
    assert_eq!(
        names,
        [
            "repos/memory: 1 commit on main that no remote branch here has",
            "svc beside repos/svc: 1 commit on fix-login that no remote branch here has",
            "svc beside repos/svc: uncommitted changes",
            "svc/task: 1 commit on task that no remote branch here has",
            // purlis runs git in a folder below `.worktrees/svc` only where it was cut from
            // `repos/svc`, so what is uncommitted in this one is not known.
            "svc/task: could not be checked for uncommitted changes",
        ]
    );
}

#[test]
fn a_folder_of_the_workspace_that_cannot_be_looked_in_is_named() {
    use std::os::unix::fs::PermissionsExt as _;
    let set = |at: &Path, mode| {
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for locked in ["repos", "svc"] {
        let world = World::new();
        let at = world.at(&format!("project/workspaces/beta/{locked}"));
        std::fs::create_dir_all(&at).unwrap();
        set(&at, 0o000);
        // A person who may read anything is refused nothing, so there is nothing to ask.
        let asks = std::fs::read_dir(&at).is_err();

        let (done, said) = over(&world.root(), wscmd::remove::Discard::Nothing);

        set(&at, 0o755);
        if asks {
            assert_eq!(done.code, 2, "{locked}: {said:?}");
            let names = named(&done);
            let line = format!("{locked}: could not be read");
            assert!(
                names.iter().any(|said| said.starts_with(&line)),
                "{names:?}"
            );
            assert!(world.clone().exists());
        }
    }
}

#[test]
fn a_remote_that_goes_with_the_clone_holds_nothing_for_it() {
    for way in WAYS {
        let world = World::new();
        let hub = world.at("project/workspaces/beta/hub.git");
        let (remote, to) = (world.at("remote.git"), hub.to_str().unwrap());
        let from = remote.to_str().unwrap();
        git(&world.root(), &["clone", "-q", "--bare", from, to]);
        git(&world.clone(), &["remote", "set-url", "origin", to]);

        let (done, said) = way.run(&world.root());

        match way {
            Way::Workspace => {
                assert_eq!(done.code, 2, "{said:?}");
                let line = "svc: 1 commit on main that no remote branch here has";
                assert_eq!(named(&done), [line]);
                assert!(world.clone().exists() && hub.exists());
            }
            // Only the clone goes, and the remote beside it stays.
            Way::Repo => assert_eq!(done.code, 0, "{said:?}"),
        }
    }
}

#[test]
fn one_question_and_one_press_remove_a_workspace_with_more_merged_branches_than_are_looked_for() {
    // Each reading looks for 50 (#11208). Were the press to look for the next 50, the list it is
    // held against would be another one, and it would be refused over nothing new.
    use wscmd::remove::Discard;
    let world = World::new();
    let (clone, seed) = (world.clone(), world.at("seed"));
    for nth in 1..=110 {
        let lane = format!("lane-{nth:03}");
        git(&clone, &["switch", "-qc", &lane, "main"]);
        commit(&clone, &lane);
        std::fs::copy(clone.join(&lane), seed.join(&lane)).unwrap();
    }
    git(&clone, &["switch", "-q", "main"]);
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-qm", "all of them (#1)"]);
    git(&seed, &["push", "-q", "origin", "main"]);
    git(&clone, &["fetch", "-q", "origin"]);
    git(&clone, &["remote", "set-head", "origin", "main"]);

    let (asked, said) = over(&world.root(), Discard::Nothing);
    let shown = named(&asked);
    // More are left than one more reading would look for.
    let left: usize = shown
        .iter()
        .filter_map(|line| line.split(' ').nth(1)?.parse::<usize>().ok())
        .sum();
    assert!(asked.code == 2 && left > 50, "{said:?}");

    let (gone, said) = over(&world.root(), Discard::Shown(&shown));

    assert_eq!(gone.code, 0, "{said:?}");
    assert!(!clone.exists());
}

/// `fix-login` squash-merged and so not named, and `wip` with a commit of its own; with what the
/// person was shown.
fn asked_over_wip_beside_a_merged_branch(w: &World) -> Vec<String> {
    a_sent_branch(w, &["a"]);
    w.lands("a");
    gone_from_the_remote(w, "fix-login");
    git(&w.clone(), &["remote", "set-head", "origin", "main"]);
    git(&w.clone(), &["switch", "-qc", "wip"]);
    commit(&w.clone(), "b");
    let (asked, _) = over(&w.root(), wscmd::remove::Discard::Nothing);
    let shown = named(&asked);
    assert_eq!(
        shown,
        ["svc: 1 commit on wip that no remote branch here has"]
    );
    shown
}

#[test]
fn a_fetch_between_the_question_and_the_press_does_not_refuse_the_press() {
    let world = World::new();
    let shown = asked_over_wip_beside_a_merged_branch(&world);
    // The remote's `main` is another commit now, with what `fix-login` changed in its history.
    std::fs::write(world.at("seed/a"), "changed since\n").unwrap();
    git(&world.at("seed"), &["commit", "-qam", "later"]);
    git(&world.at("seed"), &["push", "-q", "origin", "main"]);
    git(&world.clone(), &["fetch", "-q", "origin"]);

    let (gone, said) = over(&world.root(), wscmd::remove::Discard::Shown(&shown));

    assert_eq!(gone.code, 0, "{said:?}");
}

#[test]
fn a_merged_branch_committed_to_after_the_question_refuses_the_press() {
    let world = World::new();
    let shown = asked_over_wip_beside_a_merged_branch(&world);
    git(&world.clone(), &["switch", "-q", "fix-login"]);
    commit(&world.clone(), "since");

    let (again, said) = over(&world.root(), wscmd::remove::Discard::Shown(&shown));

    assert_eq!(again.code, 2, "{said:?}");
    assert!(world.clone().exists());
    let mut names = named(&again);
    names.sort();
    assert_eq!(
        names,
        [
            "svc: 1 commit on wip that no remote branch here has",
            "svc: 2 commits on fix-login that no remote branch here has",
        ]
    );
}

#[test]
fn a_branch_once_shown_to_be_on_the_remote_is_not_named_by_a_slower_reading() {
    // Else a busy machine refuses for ever: each press would find another line (#11208).
    let world = World::new();
    a_sent_branch(&world, &["a"]);
    world.lands("a");
    gone_from_the_remote(&world, "fix-login");
    git(&world.clone(), &["remote", "set-head", "origin", "main"]);
    let failing = a_git_that_fails(&world, "diff", "exit 128");
    let slower = || crate::worktree::git::with_stand_in(&failing, || at_risk(&world));
    let line = "svc: 1 commit on fix-login that no remote branch here has";
    assert_eq!(slower(), [line], "the proof needs git's answer");

    assert_eq!(at_risk(&world), [""; 0]);

    assert_eq!(slower(), [""; 0]);
}
