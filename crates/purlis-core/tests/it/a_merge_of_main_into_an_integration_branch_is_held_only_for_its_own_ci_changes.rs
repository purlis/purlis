// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge of `main` into an integration branch is held only for the CI changes it makes
//! itself** (#8588), **and only a protected branch vouches for a workflow** (#8715). Such a merge,
//! pushed as a new branch, carries the integration branch's own workflows, which differ from
//! `main`'s, and hundreds of `main`'s files. Where every CI file the tip holds is byte for byte as
//! `main` has it, or as ONE protected branch the tip merged has it on the forge now, none is the
//! push's change, so the push goes on with git, whatever the number of files. It still fails
//! closed: a workflow resolved by hand, a branch the forge does not have or does not protect, two
//! branches' workflows mixed, a protected branch that has moved on since it was merged, and a forge
//! that does not say which branches it protects are all held.
//!
//! What the gate does is followed as `forgewiring` does it: a quarantine on the default branch's
//! tip, the chat's thin pack taken in, and [`check_push_vouched`] with the forge's protected
//! branches as they are when it asks.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use purlis_core::forge::Kind;
use purlis_core::heldact::{
    BaseObjects, PushCheck, Quarantine, check_push_since, check_push_vouched,
};
use purlis_core::mergehold::HeadSha;

use crate::support::git;

/// A workflow both branches have, which each edits its own way.
const SHARED: &str = ".github/workflows/ci.yml";
/// The integration branch's own workflow, which `main` does not have.
const OWN: &str = ".github/workflows/policy-nightly.yml";
/// A workflow only `phase-1`, the second protected integration branch, has.
const PHASE: &str = ".github/workflows/phase-nightly.yml";
/// A workflow `main` added after every other branch was cut.
const GATE: &str = ".github/workflows/gate.yml";
/// How many of `main`'s files the merge carries.
const MAINS_FILES: usize = 300;
/// The branches the forge protects, unless a test says otherwise.
const PROTECTED: &[&str] = &["m75-policy", "phase-1"];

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

    fn advertised_heads(&self, _into: &Path) -> Option<Vec<(String, String)>> {
        Some(self.heads())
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

impl LocalForge {
    fn heads(&self) -> Vec<(String, String)> {
        let out = git(
            &self.path,
            &[
                "for-each-ref",
                "--format=%(refname:short) %(objectname)",
                "refs/heads",
            ],
        );
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, id)| (name.to_owned(), id.to_owned()))
            .collect()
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
    /// `m75-policy`'s tip, protected: its own workflow, and its own edit of the shared one.
    integration: HeadSha,
    /// `phase-1`'s tip, protected: its own workflow, and the shared one as `main` first had it.
    phase: HeadSha,
    /// `stale`'s tip, not protected: cut before `main` changed its workflow and added [`GATE`],
    /// still on the forge and never merged.
    stale: HeadSha,
}

impl Scene {
    /// Every branch tip on the forge, which a thin pack is built against.
    fn known(&self) -> [&HeadSha; 4] {
        [&self.main, &self.integration, &self.phase, &self.stale]
    }
}

fn scene() -> Scene {
    scene_with(0)
}

/// [`scene`], with `extra` more workflows of `m75-policy`'s own, with long names.
fn scene_with(extra: usize) -> Scene {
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
    // A branch of its own work, never merged: its tip is in no other branch.
    git(&forge, &["checkout", "-q", "-b", "stale"]);
    write(&forge, "src/stale.txt", "stale work\n");
    let stale = commit(&forge, "stale work");
    git(&forge, &["checkout", "-q", "-b", "phase-1", "main"]);
    write(&forge, PHASE, "name: phase\non: schedule\njobs: {}\n");
    let phase = commit(&forge, "the second integration branch's own workflow");
    git(&forge, &["checkout", "-q", "-b", "m75-policy", "main"]);
    write(&forge, OWN, "name: nightly\non: schedule\njobs: {}\n");
    write(&forge, SHARED, "name: ci\non: push\njobs: { policy: {} }\n");
    for n in 0..extra {
        write(
            &forge,
            &format!(".github/workflows/policy-{n:03}-a-workflow-with-a-long-name.yml"),
            &format!("name: policy {n}\non: push\njobs: {{}}\n"),
        );
    }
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
    write(&forge, GATE, "name: gate\non: push\njobs: {}\n");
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
        phase,
        stale,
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

/// The tips of `names` on the forge as it is now, as `HeldForge::protected_tips` reads them; `None`
/// is a forge that did not say.
fn protected_on(s: &Scene, names: Option<&[&str]>) -> Result<Vec<HeadSha>, String> {
    let names = names.ok_or_else(|| "the forge did not answer".to_owned())?;
    Ok(names.iter().map(|name| sha_of(&s.forge, name)).collect())
}

/// The protected tips the tip merged, and the gate's verdict, as `forgewiring` reads a push that
/// makes a new branch, with [`PROTECTED`] protected.
fn through_the_gate(s: &Scene, tip: &HeadSha) -> (Vec<HeadSha>, PushCheck) {
    through_the_gate_protecting(s, tip, Some(PROTECTED))
}

fn through_the_gate_protecting(
    s: &Scene,
    tip: &HeadSha,
    protected: Option<&[&str]>,
) -> (Vec<HeadSha>, PushCheck) {
    let forge = LocalForge {
        path: s.forge.clone(),
    };
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &s.main, &forge).expect("it opens");
    let pack = pack_of(&s.chat, tip, &s.known());
    quarantine
        .take_in_known(&pack, tip, &s.main, &forge)
        .expect("it takes in");
    let merged = quarantine.merged_tips(
        &protected_on(s, protected).unwrap_or_default(),
        &s.main,
        tip,
    );
    let checked = check_push_vouched(Kind::GitHub, None, &quarantine, &s.main, None, tip, || {
        protected_on(s, protected)
    });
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
            // Vouched for all or not at all: the ask names every CI file the push changes.
            assert_eq!(diff.files, vec![SHARED.to_owned(), OWN.to_owned()]);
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
        (_, PushCheck::Hold(diff)) => {
            assert_eq!(diff.files, vec![SHARED.to_owned(), OWN.to_owned()]);
        }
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

/// The chat records `branch` as merged into `from` without taking anything of it (`git merge -s
/// ours`), then sets each of `files` to `branch`'s version, deleting it where `branch` lacks it.
fn take_files_of(s: &Scene, from: &str, branch: &str, files: &[&str]) -> HeadSha {
    git(&s.chat, &["checkout", "-q", "-B", "sync", from]);
    git(
        &s.chat,
        &[
            "merge",
            "-q",
            "-s",
            "ours",
            "--no-edit",
            &format!("origin/{branch}"),
        ],
    );
    for file in files {
        let had = crate::support::git_tried(
            &s.chat,
            &["cat-file", "-e", &format!("origin/{branch}:{file}")],
        );
        if had.status.success() {
            git(
                &s.chat,
                &["checkout", &format!("origin/{branch}"), "--", file],
            );
        } else {
            git(&s.chat, &["rm", "-q", "--", file]);
        }
    }
    git(&s.chat, &["add", "-A"]);
    git(
        &s.chat,
        &["commit", "-q", "-m", "workflows as the branch had them"],
    );
    sha_of(&s.chat, "HEAD")
}

#[test]
fn a_stale_unprotected_branch_merged_in_does_not_vouch_for_its_older_workflow() {
    purlis_core::unsteered!();
    let s = scene();
    // main's workflow put back as it was before main fixed it, with the stale branch merged so
    // that its tip is in the push's history.
    let tip = take_files_of(&s, "origin/main", "stale", &[SHARED]);
    match through_the_gate(&s, &tip) {
        (merged, PushCheck::Hold(diff)) => {
            assert!(merged.is_empty(), "{merged:?}");
            assert_eq!(diff.files, vec![SHARED.to_owned()]);
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn a_workflow_deleted_as_a_stale_unprotected_branch_lacks_it_is_held() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = take_files_of(&s, "origin/main", "stale", &[GATE]);
    match through_the_gate(&s, &tip) {
        (_, PushCheck::Hold(diff)) => assert_eq!(diff.files, vec![GATE.to_owned()]),
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn workflows_taken_from_two_protected_branches_at_once_are_held() {
    purlis_core::unsteered!();
    let s = scene();
    // The shared and own workflows as m75-policy has them, and phase-1's own workflow too: each
    // file is one protected branch's, and no branch has them all.
    let merged = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    let tip = take_files_of(&s, merged.as_str(), "phase-1", &[PHASE]);
    match through_the_gate(&s, &tip) {
        (merged, PushCheck::Hold(diff)) => {
            assert_eq!(merged.len(), 2, "{merged:?}");
            assert_eq!(
                diff.files,
                vec![SHARED.to_owned(), PHASE.to_owned(), OWN.to_owned()]
            );
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn a_merge_with_more_ci_paths_than_the_ask_names_all_of_one_protected_branch_passes() {
    purlis_core::unsteered!();
    let s = scene_with(80);
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    // Alone, the plain check refuses it for the length of its paths, before any is vouched for.
    let alone = quarantine_free_check(&s, &tip);
    assert!(
        matches!(&alone, PushCheck::Refuse(why) if why.contains("longer than purlis shows")),
        "{alone:?}"
    );
    let (merged, checked) = through_the_gate(&s, &tip);
    assert_eq!(merged, vec![s.integration.clone()]);
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_forge_that_does_not_say_which_branches_it_protects_vouches_for_nothing() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    match through_the_gate_protecting(&s, &tip, None) {
        (_, PushCheck::Hold(diff)) => {
            assert_eq!(diff.files, vec![SHARED.to_owned(), OWN.to_owned()]);
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn an_integration_branch_the_forge_does_not_protect_vouches_for_nothing() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    match through_the_gate_protecting(&s, &tip, Some(&["phase-1"])) {
        (merged, PushCheck::Hold(diff)) => {
            assert!(merged.is_empty(), "{merged:?}");
            assert_eq!(diff.files, vec![SHARED.to_owned(), OWN.to_owned()]);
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
    let pack = pack_of(&s.chat, tip, &s.known());
    quarantine
        .take_in_known(&pack, tip, &s.main, &forge)
        .expect("it takes in");
    check_push_since(Kind::GitHub, None, &quarantine.trees(), &s.main, None, tip)
}

/// **The integration branch a held push merged, as the ask offers it for protecting** (#8747), as
/// `forgewiring` reads it for a push of the new branch `sync`.
fn offered(s: &Scene, tip: &HeadSha) -> Option<String> {
    let forge = LocalForge {
        path: s.forge.clone(),
    };
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &s.main, &forge).expect("it opens");
    let pack = pack_of(&s.chat, tip, &s.known());
    quarantine
        .take_in_known(&pack, tip, &s.main, &forge)
        .expect("it takes in");
    quarantine.integration_branch(&forge, &s.main, tip, "sync")
}

#[test]
fn a_held_merge_of_main_names_the_integration_branch_it_merged_for_protecting() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    // Held where nothing is protected, and the branch the ask offers to protect is the one merged.
    let (_, checked) = through_the_gate_protecting(&s, &tip, Some(&[]));
    assert!(matches!(checked, PushCheck::Hold(_)), "{checked:?}");
    assert_eq!(offered(&s, &tip), Some("m75-policy".to_owned()));
}

#[test]
fn an_older_branch_the_integration_branch_merged_is_not_the_one_named() {
    purlis_core::unsteered!();
    let s = scene();
    // A task branch merged into m75-policy earlier, still on the forge.
    git(
        &s.forge,
        &["checkout", "-q", "-b", "old-task", "m75-policy"],
    );
    write(&s.forge, "src/old-task.txt", "a task's work\n");
    commit(&s.forge, "a task's work");
    git(&s.forge, &["checkout", "-q", "m75-policy"]);
    git(
        &s.forge,
        &["merge", "-q", "--no-ff", "--no-edit", "old-task"],
    );
    git(&s.forge, &["checkout", "-q", "main"]);
    git(&s.chat, &["fetch", "-q", "origin"]);
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |_| {});
    let forge = LocalForge {
        path: s.forge.clone(),
    };
    let known: Vec<HeadSha> = forge
        .heads()
        .iter()
        .map(|(_, id)| HeadSha::try_from(id.as_str()).unwrap())
        .collect();
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &s.main, &forge).expect("it opens");
    let pack = pack_of(&s.chat, &tip, &known.iter().collect::<Vec<_>>());
    quarantine
        .take_in_known(&pack, &tip, &s.main, &forge)
        .expect("it takes in");
    assert_eq!(
        quarantine.integration_branch(&forge, &s.main, &tip, "sync"),
        Some("m75-policy".to_owned())
    );
}

#[test]
fn a_push_that_merged_two_integration_branches_names_none() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = merge_main_into(&s, "origin/m75-policy", "ours", |chat| {
        let _ = crate::support::git_tried(chat, &["merge", "-q", "--no-edit", "origin/phase-1"]);
    });
    assert_eq!(offered(&s, &tip), None);
}

#[test]
fn a_push_of_main_s_own_history_names_none() {
    purlis_core::unsteered!();
    let s = scene();
    git(&s.chat, &["checkout", "-q", "-B", "sync", "origin/main"]);
    write(&s.chat, "src/new.txt", "new\n");
    let tip = commit(&s.chat, "a change on main");
    assert_eq!(offered(&s, &tip), None);
}
