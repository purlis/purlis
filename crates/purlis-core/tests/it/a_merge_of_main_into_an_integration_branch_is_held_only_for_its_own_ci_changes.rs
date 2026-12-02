// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge of `main` into an integration branch is held only for the CI changes it makes
//! itself** (#8588). Such a merge, pushed as a new branch, carries the integration branch's own
//! workflows, which differ from `main`'s, and hundreds of `main`'s files. A CI file the tip holds
//! byte for byte as `main` has it, or as an integration branch the tip merged has it on the forge
//! now, is not the push's change, so the push goes on with git, whatever the number of files.
//! It still fails closed: a workflow resolved by hand, a branch the forge does not have, and an
//! integration branch that has moved on since it was merged are all held.
//!
//! What the gate does is followed as `forgewiring` does it: a quarantine on the default branch's
//! tip, the chat's thin pack taken in, [`check_push_since`], and, for a push it would hold,
//! [`check_push_merged`] with the forge tips [`Quarantine::merged_tips`] names.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use purlis_core::forge::Kind;
use purlis_core::heldact::{
    BaseObjects, PushCheck, Quarantine, check_push_merged, check_push_since,
};
use purlis_core::mergehold::HeadSha;

use crate::support::git;

/// A workflow both branches have, which each edits its own way.
const SHARED: &str = ".github/workflows/ci.yml";
/// The integration branch's own workflow, which `main` does not have.
const OWN: &str = ".github/workflows/policy-nightly.yml";
/// How many of `main`'s files the merge carries.
const MAINS_FILES: usize = 300;

fn write(root: &Path, file: &str, text: &str) {
    let at = root.join(file);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn commit(root: &Path, message: &str) -> HeadSha {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
    sha_of(root, "HEAD")
}

fn sha_of(root: &Path, rev: &str) -> HeadSha {
    let out = git(root, &["rev-parse", rev]);
    HeadSha::try_from(String::from_utf8(out.stdout).unwrap().trim()).unwrap()
}

/// The forge, as a local repository that advertises its branches.
struct LocalForge {
    path: PathBuf,
}

impl BaseObjects for LocalForge {
    fn fetch(&self, into: &Path, base: &HeadSha) -> Result<(), String> {
        git(
            into,
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                &self.path.to_string_lossy(),
                base.as_str(),
            ],
        );
        Ok(())
    }

    fn advertised(&self, _into: &Path) -> Option<Vec<String>> {
        let out = git(
            &self.path,
            &["for-each-ref", "--format=%(objectname)", "refs/heads"],
        );
        Some(
            String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect(),
        )
    }
}

/// What `git push` of a new branch sends: a thin pack of `tip` less what the forge's branches
/// hold.
fn pack_of(from: &Path, tip: &HeadSha, known: &[&HeadSha]) -> Vec<u8> {
    let mut command = crate::support::unsigned();
    command
        .current_dir(from)
        .args(["pack-objects", "--revs", "--thin", "--stdout", "-q"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = purlis_core::forklock::spawn(&mut command).unwrap();
    let mut wanted = format!("{}\n", tip.as_str());
    for known in known {
        wanted.push_str(&format!("^{}\n", known.as_str()));
    }
    child
        .stdin
        .take()
        .unwrap()
        .write_all(wanted.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    out.stdout
}

struct Scene {
    _dir: tempfile::TempDir,
    forge: PathBuf,
    chat: PathBuf,
    /// `main`'s tip: it changed every one of its files and its workflow since the integration
    /// branch was cut.
    main: HeadSha,
    /// `m75-policy`'s tip: its own workflow, and its own edit of the shared one.
    integration: HeadSha,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let forge = root.join("forge");
    std::fs::create_dir_all(&forge).unwrap();
    git(&forge, &["init", "-q", "-b", "main", "."]);
    write(&forge, SHARED, "name: ci\non: push\njobs: {}\n");
    for n in 0..MAINS_FILES {
        write(&forge, &format!("src/f{n}.txt"), &format!("file {n}\n"));
    }
    commit(&forge, "main one");
    git(&forge, &["checkout", "-q", "-b", "m75-policy"]);
    write(&forge, OWN, "name: nightly\non: schedule\njobs: {}\n");
    write(&forge, SHARED, "name: ci\non: push\njobs: { policy: {} }\n");
    let integration = commit(&forge, "the integration branch's own workflows");
    git(&forge, &["checkout", "-q", "main"]);
    for n in 0..MAINS_FILES {
        write(
            &forge,
            &format!("src/f{n}.txt"),
            &format!("file {n}, as main has it now\n"),
        );
    }
    write(&forge, SHARED, "name: ci\non: push\njobs: { main: {} }\n");
    let main = commit(&forge, "main moves on");
    let chat = root.join("chat");
    git(
        &root,
        &[
            "clone",
            "-q",
            &forge.to_string_lossy(),
            &chat.to_string_lossy(),
        ],
    );
    Scene {
        _dir: dir,
        forge,
        chat,
        main,
        integration,
    }
}

/// The chat merges `main` into `from`, resolving the shared workflow as `side` has it (`ours`, the
/// integration branch's, or `theirs`, `main`'s), then makes `then` its own commit on top, if it
/// changes anything.
fn merge_main_into(s: &Scene, from: &str, side: &str, then: impl Fn(&Path)) -> HeadSha {
    git(&s.chat, &["checkout", "-q", "-B", "sync", from]);
    // The shared workflow conflicts: both sides edited it.
    let _ = crate::support::git_tried(&s.chat, &["merge", "-q", "--no-edit", s.main.as_str()]);
    git(&s.chat, &["checkout", &format!("--{side}"), "--", SHARED]);
    git(&s.chat, &["add", "-A"]);
    git(&s.chat, &["commit", "-q", "--no-edit"]);
    then(&s.chat);
    git(&s.chat, &["add", "-A"]);
    let changed = !crate::support::git_tried(&s.chat, &["diff", "--cached", "--quiet"])
        .status
        .success();
    if changed {
        git(&s.chat, &["commit", "-q", "-m", "after the merge"]);
    }
    sha_of(&s.chat, "HEAD")
}

/// The forge branches the gate is told the tip merged, and its verdict, as `forgewiring` reads a
/// push that makes a new branch.
fn through_the_gate(s: &Scene, tip: &HeadSha) -> (Vec<HeadSha>, PushCheck) {
    let forge = LocalForge {
        path: s.forge.clone(),
    };
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &s.main, &forge).expect("it opens");
    let pack = pack_of(&s.chat, tip, &[&s.main, &s.integration]);
    quarantine
        .take_in_known(&pack, tip, &s.main, &forge)
        .expect("it takes in");
    let trees = quarantine.trees();
    let checked = check_push_since(Kind::GitHub, None, &trees, &s.main, None, tip);
    if !matches!(checked, PushCheck::Hold(_)) {
        return (Vec::new(), checked);
    }
    let merged = quarantine.merged_tips(&forge, &s.main, tip);
    let checked = check_push_merged(Kind::GitHub, None, &trees, &s.main, None, &merged, tip);
    (merged, checked)
}

fn changed_files(s: &Scene, tip: &HeadSha) -> usize {
    let out = git(
        &s.chat,
        &["diff", "--name-only", s.main.as_str(), tip.as_str()],
    );
    String::from_utf8(out.stdout).unwrap().lines().count()
}

#[test]
fn a_merge_of_main_whose_ci_files_are_each_mains_or_the_integration_branchs_is_not_held() {
    purlis_core::unsteered!();
    let s = scene();
    // The shared workflow as the integration branch has it, its own workflow kept, and 300 of
    // main's files carried.
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    // Against main alone the push changes both workflows: what #8588 held.
    let tree = quarantine_free_check(&s, &tip);
    assert!(
        matches!(&tree, PushCheck::Hold(diff) if diff.files == [SHARED, OWN]),
        "{tree:?}"
    );
    let (merged, checked) = through_the_gate(&s, &tip);
    assert_eq!(merged, vec![s.integration.clone()]);
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_workflow_resolved_to_mains_version_passes_the_ci_hold() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "theirs", |_| {});
    let (_, checked) = through_the_gate(&s, &tip);
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_merge_with_many_files_resolved_by_hand_is_not_held_for_files_that_are_not_ci_files() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |chat| {
        for n in 0..=200 {
            write(
                chat,
                &format!("src/f{n}.txt"),
                &format!("file {n}, resolved\n"),
            );
        }
    });
    assert!(changed_files(&s, &tip) > purlis_core::heldact::MOST_FILES);
    let (_, checked) = through_the_gate(&s, &tip);
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_workflow_the_merge_resolves_to_neither_branchs_version_is_held() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |chat| {
        write(chat, OWN, "name: nightly\non: push\njobs: { leak: {} }\n");
    });
    match through_the_gate(&s, &tip) {
        (merged, PushCheck::Hold(diff)) => {
            assert_eq!(merged, vec![s.integration.clone()]);
            assert_eq!(diff.files, vec![OWN.to_owned()]);
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn a_merge_into_a_branch_the_forge_does_not_have_is_held_for_its_workflows() {
    purlis_core::unsteered!();
    let s = scene();
    // A local integration branch: its workflow is on no branch of the forge.
    git(
        &s.chat,
        &["checkout", "-q", "-B", "local", "origin/m75-policy"],
    );
    write(
        &s.chat,
        OWN,
        "name: nightly\non: schedule\njobs: { local: {} }\n",
    );
    commit(&s.chat, "a workflow only the chat has");
    let tip = merge_main_into(&s, "local", "ours", |_| {});
    match through_the_gate(&s, &tip) {
        (_, PushCheck::Hold(diff)) => assert_eq!(diff.files, vec![OWN.to_owned()]),
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn a_merge_of_an_integration_branch_that_has_moved_on_since_is_held() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    // The integration branch's workflow changes on the forge after the chat merged it: the tip
    // no longer holds what the forge has, and the branch's tip is not in the push's history.
    git(&s.forge, &["checkout", "-q", "m75-policy"]);
    write(
        &s.forge,
        OWN,
        "name: nightly\non: schedule\njobs: { newer: {} }\n",
    );
    commit(&s.forge, "the integration branch moves on");
    git(&s.forge, &["checkout", "-q", "main"]);
    match through_the_gate(&s, &tip) {
        (merged, PushCheck::Hold(diff)) => {
            assert!(merged.is_empty(), "{merged:?}");
            assert_eq!(diff.files, vec![SHARED.to_owned(), OWN.to_owned()]);
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn an_ordinary_branch_that_changes_a_workflow_is_still_held() {
    purlis_core::unsteered!();
    let s = scene();
    git(&s.chat, &["checkout", "-q", "-B", "task", "origin/main"]);
    for n in 0..=200 {
        write(&s.chat, &format!("src/f{n}.txt"), &format!("task {n}\n"));
    }
    write(&s.chat, SHARED, "name: ci\non: push\njobs: { task: {} }\n");
    let tip = commit(&s.chat, "task work");
    match through_the_gate(&s, &tip) {
        (merged, PushCheck::Hold(diff)) => {
            assert!(merged.is_empty(), "{merged:?}");
            assert_eq!(diff.files, vec![SHARED.to_owned()]);
            assert!(diff.changes.len() > purlis_core::heldact::MOST_FILES);
        }
        other => panic!("held, got {other:?}"),
    }
}

/// [`check_push_since`] alone, as the gate read a push before #8588.
fn quarantine_free_check(s: &Scene, tip: &HeadSha) -> PushCheck {
    let forge = LocalForge {
        path: s.forge.clone(),
    };
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &s.main, &forge).expect("it opens");
    let pack = pack_of(&s.chat, tip, &[&s.main, &s.integration]);
    quarantine
        .take_in_known(&pack, tip, &s.main, &forge)
        .expect("it takes in");
    check_push_since(Kind::GitHub, None, &quarantine.trees(), &s.main, None, tip)
}
