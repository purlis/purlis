// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A first send cut at depth 1, against real repositories (#9929, ADR 0078 as amended
//! 2026-12-19): the desktop's clone with a history behind its tip, and a runner's repository
//! made for it.

use std::path::{Path, PathBuf};

use super::super::*;
use super::MOST_SHALLOW;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn git_fails(dir: &Path, args: &[&str]) -> bool {
    !crate::testgit::run(dir, args).ok()
}

/// A commit in `dir` with `file` holding `text`, by a test's own identity, never signed.
fn commit(dir: &Path, file: &str, text: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            text,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

struct World {
    _dir: tempfile::TempDir,
    top: PathBuf,
    desktop: PathBuf,
    project: PathBuf,
}

impl World {
    /// A desktop clone on `fix`, three commits deep, the oldest holding a file the tip no longer
    /// has.
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let desktop = top.join("desktop/workspaces/app/web");
        std::fs::create_dir_all(&desktop).unwrap();
        git(&desktop, &["init", "-q", "-b", "main", "."]);
        commit(&desktop, "old.txt", "only in history\n");
        git(&desktop, &["rm", "-q", "old.txt"]);
        commit(&desktop, "README", "one\n");
        git(&desktop, &["checkout", "-q", "-b", "fix"]);
        commit(&desktop, "fix.txt", "fixed\n");
        let project = top.join("runner/projects/01J9PRJCT00000000000000000");
        std::fs::create_dir_all(&project).unwrap();
        World {
            _dir: dir,
            top,
            desktop,
            project,
        }
    }

    fn runner(&self) -> PathBuf {
        repo_in(&self.project, "workspaces/app/web").unwrap()
    }

    fn scratch(&self, name: &str) -> PathBuf {
        let scratch = self.top.join("scratch").join(name);
        std::fs::create_dir_all(&scratch).unwrap();
        scratch
    }

    /// The desktop's bundle of `fix`, cut as `cut` says, leaving out `have`.
    fn cut(&self, have: &[String], cut: Cut) -> (Sent, PathBuf) {
        let scratch = self.scratch("send");
        let into = scratch.join("fix.bundle");
        let sent =
            bundle_branch_cut(&self.desktop, None, "fix", have, &into, &scratch, cut).unwrap();
        (sent, into)
    }

    fn tip(&self) -> String {
        git(&self.desktop, &["rev-parse", "fix"])
    }

    fn shallow_file(&self) -> PathBuf {
        self.runner().join(".git/shallow")
    }
}

fn sent_bundle(sent: &Sent, into: &Path) -> Option<PathBuf> {
    (sent.bundled == Bundled::Wrote).then(|| into.to_path_buf())
}

#[test]
fn a_send_that_stands_on_nothing_is_the_tip_alone_and_names_it_as_cut() {
    let world = World::new();

    let (sent, _) = world.cut(&[], Cut::Tips);

    assert_eq!(sent.shallow, [world.tip()]);
    assert_eq!(sent.bundled, Bundled::Wrote);
}

#[test]
fn a_cut_tip_reaches_the_runner_as_a_shallow_clone_with_its_files_whole() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();

    let held = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        Some("refs/heads/fix"),
        &sent.shallow,
    )
    .unwrap();

    assert!(held.iter().any(|one| one.oid == world.tip()));
    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "1");
    assert_eq!(
        std::fs::read_to_string(runner.join("fix.txt")).unwrap(),
        "fixed\n"
    );
    assert!(
        git_fails(&runner, &["cat-file", "-e", "HEAD~1"]),
        "no history went"
    );
}

#[test]
fn a_cut_bundle_is_smaller_than_the_whole_history() {
    let world = World::new();
    let (_, tips) = world.cut(&[], Cut::Tips);
    let tips = std::fs::metadata(&tips).unwrap().len();
    let (whole, into) = world.cut(&[], Cut::Whole);

    assert_eq!(whole.shallow, Vec::<String>::new());
    assert!(std::fs::metadata(&into).unwrap().len() > tips);
}

#[test]
fn a_send_that_stands_on_what_the_runner_holds_is_not_cut() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    let held = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    let next = commit(&world.desktop, "fix.txt", "fixed again\n");

    let have: Vec<String> = held.into_iter().map(|one| one.oid).collect();
    let (sent, into) = world.cut(&have, Cut::Tips);

    assert_eq!(sent.shallow, Vec::<String>::new());
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-parse", "fix"]), next);
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "2");
}

#[test]
fn a_cut_bundle_taken_without_its_cut_named_is_refused_and_nothing_moves() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &[],
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(git_fails(
        &runner,
        &["rev-parse", "--verify", "--quiet", "fix"]
    ));
    assert!(!world.shallow_file().exists());
}

#[test]
fn a_cut_the_bundle_does_not_carry_is_refused_and_the_shallow_file_is_put_back() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    let elsewhere = git(&world.desktop, &["rev-parse", "main"]);

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &[elsewhere],
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(!world.shallow_file().exists(), "the file is as it was");
    assert!(!runner.join(".git/shallow.lock").exists());
}

#[test]
fn more_cut_commits_than_a_send_may_name_are_refused_before_anything_is_written() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let many: Vec<String> = (0..=MOST_SHALLOW).map(|n| format!("{n:040x}")).collect();

    let refused = receive_cut(
        &world.runner(),
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &many,
    );

    assert!(
        matches!(refused, Err(Refused::NotAllowed(_))),
        "{refused:?}"
    );
    assert!(!world.shallow_file().exists());
}

#[test]
fn a_cut_commit_that_is_not_a_full_name_is_refused() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);

    let refused = receive_cut(
        &world.runner(),
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &["HEAD".to_owned()],
    );

    assert!(
        matches!(refused, Err(Refused::NotAllowed(_))),
        "{refused:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_shallow_file_is_replaced_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere");
    std::fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, world.shallow_file()).unwrap();

    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();

    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "kept\n");
    let file = std::fs::symlink_metadata(world.shallow_file()).unwrap();
    assert!(file.is_file(), "a file of its own now");
}

/// A git folder that is a link is never written through: what it names keeps its own shallow file.
#[cfg(unix)]
#[test]
fn a_git_folder_that_is_a_link_is_refused_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere.git");
    std::fs::rename(runner.join(".git"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, runner.join(".git")).unwrap();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(
        !elsewhere.join("shallow").exists(),
        "nothing written through it"
    );
    assert!(!elsewhere.join("shallow.lock").exists());
}

/// A link planted in place of git's lock is never written through, and the take is refused.
#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_shallow_lock_is_refused_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere");
    std::fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, runner.join(".git/shallow.lock")).unwrap();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "kept\n");
}

/// #9929: **a whole send to a runner that holds the tip cut fills its history in**: once what a
/// cut commit stands on is held, the commit is no longer recorded as cut.
#[test]
fn a_whole_send_to_a_runner_that_holds_the_tip_cut_fills_its_history_in() {
    let world = World::new();
    let runner = world.runner();
    // The runner holds `main` cut, one commit deep of its two.
    let scratch = world.scratch("main");
    let into = scratch.join("main.bundle");
    let sent = bundle_branch_cut(
        &world.desktop,
        None,
        "main",
        &[],
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-list", "--count", "main"]), "1");
    // Then `fix` whole, on `main`, with all that `main` stands on.
    let scratch = world.scratch("whole");
    let whole = scratch.join("whole.bundle");
    let sent = bundle_branch_cut(
        &world.desktop,
        None,
        "fix",
        &[],
        &whole,
        &scratch,
        Cut::Whole,
    )
    .unwrap();
    assert!(sent.shallow.is_empty());

    receive(
        &runner,
        sent_bundle(&sent, &whole).as_deref(),
        &sent.refs,
        None,
    )
    .unwrap();

    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "false"
    );
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "3");
}

#[test]
fn a_runner_commit_on_a_cut_tip_comes_home_though_the_branch_here_moved_back() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        Some("refs/heads/fix"),
        &sent.shallow,
    )
    .unwrap();
    note_sent(&world.desktop, "builds", &sent.refs).unwrap();
    let made_there = commit(&runner, "fix.txt", "done on the runner\n");
    // The branch here no longer reaches what was sent: only the note does.
    git(&world.desktop, &["reset", "-q", "--hard", "main"]);

    let scratch = world.scratch("fetch");
    let kept = fetch_back(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();

    assert!(
        kept.iter()
            .any(|one| one.name == "refs/remotes/builds/fix" && one.oid == made_there),
        "{kept:?}"
    );
}

/// #9931: **a runner whose code came from the forge gives its commits back as one sent over the
/// link does**: the clone took the tip from the quarantine at a forge ref, cut at depth 1, the
/// branch was moved onto it with no bundle, and a commit made there on it comes home.
#[cfg(unix)]
#[test]
fn a_commit_on_code_that_came_from_the_forge_comes_home() {
    let world = World::new();
    let tip = world.tip();
    let runner = world.runner();
    // The quarantine's bundle of the tip, cut at depth 1, as its held ref.
    let held = format!("{}{tip}", super::super::quarantine::HELD);
    git(&world.desktop, &["update-ref", &held, &tip]);
    let scratch = world.scratch("forge");
    let into = scratch.join("forge.bundle");
    let (bundled, cut) = super::bundle_as(
        &world.desktop,
        &[held.as_str()],
        &[],
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    git(&world.desktop, &["update-ref", "-d", &held]);
    assert_eq!(bundled, Bundled::Wrote);
    let upstream = Ref {
        name: format!("{}upstream", super::super::quarantine::FORGE),
        oid: tip.clone(),
    };
    receive_forge(&runner, Some(&into), &[(upstream, held)], &cut).unwrap();
    // The send over the link carries nothing: the branch is moved onto what came.
    let branch = Ref {
        name: "refs/heads/fix".into(),
        oid: tip.clone(),
    };
    receive(
        &runner,
        None,
        std::slice::from_ref(&branch),
        Some("refs/heads/fix"),
    )
    .unwrap();
    note_sent(&world.desktop, "builds", &[branch]).unwrap();
    let made_there = commit(&runner, "fix.txt", "done on the runner\n");

    let scratch = world.scratch("fetch");
    let kept = fetch_back_with_turns(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();

    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert!(
        kept.iter()
            .any(|one| one.name == "refs/remotes/builds/fix" && one.oid == made_there),
        "{kept:?}"
    );
}
