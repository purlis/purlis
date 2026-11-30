// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each type of the Repos view's model is defined once, in core** (R-280, C35, D28.1).
//!
//! The app does not mirror them for its bindings: core's own definitions derive
//! `specta::Type` behind the `specta` feature. So no second `struct` or `enum` of any of these
//! names may appear in `purlis-core` or `app/src-tauri`, apart from the types of the same name
//! that mean something else and were there first, each listed in [`HOMONYMS`] by its file.
//! And `notify` stays the app's dependency: the workers that watch are app threads.

use std::path::{Path, PathBuf};

/// Every type design §7.1 names, and the module that holds its one definition. The sweep's
/// `Removal` and `Why`, which the model carries too, are left out: a score of other modules
/// have a type of each name.
const OWNED: &[(&str, &str)] = &[
    ("ReposModel", "src/reposmodel.rs"),
    ("Disk", "src/reposmodel.rs"),
    ("Pressure", "src/reposmodel.rs"),
    ("WaitingTask", "src/reposmodel.rs"),
    ("MergeWatchState", "src/reposmodel.rs"),
    ("Proposal", "src/reposmodel.rs"),
    ("WorkspaceRepos", "src/reposmodel.rs"),
    ("ReadState", "src/reposmodel.rs"),
    ("Totals", "src/reposmodel.rs"),
    ("Counts", "src/reposmodel.rs"),
    ("RepoFolders", "src/reposmodel.rs"),
    ("CloneState", "src/reposmodel.rs"),
    ("RepoHead", "src/reposmodel.rs"),
    ("Checks", "src/reposmodel.rs"),
    ("ForgeState", "src/reposmodel.rs"),
    ("FolderRow", "src/reposmodel.rs"),
    ("RowKind", "src/reposmodel.rs"),
    ("Busy", "src/reposmodel.rs"),
    ("FolderState", "src/reposmodel.rs"),
    ("RowWords", "src/reposmodel.rs"),
    ("WorkingKind", "src/reposmodel.rs"),
    ("NeedsYou", "src/reposmodel.rs"),
    ("Reason", "src/reposmodel.rs"),
    ("ReasonKind", "src/reposmodel.rs"),
    ("Act", "src/reposmodel.rs"),
    ("Owner", "src/reposmodel.rs"),
    ("Commit", "src/reposmodel.rs"),
    ("RequestRef", "src/reposmodel.rs"),
    ("Size", "src/reposmodel.rs"),
    ("DiskNotice", "src/reposmodel.rs"),
    ("RemovedEntry", "src/reposmodel.rs"),
    ("Restore", "src/reposmodel.rs"),
    ("SetAsideNote", "src/reposmodel.rs"),
    ("Because", "src/sweep.rs"),
    ("SetAsideWhy", "src/sweep.rs"),
    ("FailWhy", "src/sweep.rs"),
    ("BranchFate", "src/sweep.rs"),
];

/// Types of the same name that mean something else, by the file they are in (relative to
/// `crates/purlis-core`). A new one is a new name, never a line here.
const HOMONYMS: &[(&str, &str)] = &[
    ("Proposal", "src/loginask.rs"),
    ("Proposal", "../../app/src-tauri/src/proposals.rs"),
    ("Totals", "src/skilluse.rs"),
    ("Counts", "src/forklock/counting.rs"),
    ("Counts", "src/eventlog/chatlog.rs"),
    ("Checks", "src/forge/checks.rs"),
    ("Busy", "src/hookwire.rs"),
    ("Busy", "../../app/src-tauri/src/changes.rs"),
    ("NeedsYou", "../../app/src-tauri/src/browserneedsyou.rs"),
    ("NeedsYou", "../../app/src-tauri/src/skillstudio/needs.rs"),
    ("Reason", "src/prerequisites.rs"),
    ("Reason", "src/loginitem.rs"),
    ("Reason", "src/secrets/ask.rs"),
    ("Reason", "src/state/run.rs"),
    ("Reason", "src/forge/backend.rs"),
    ("Act", "src/fence.rs"),
    ("Act", "src/dispatchgrant.rs"),
    ("Act", "src/piececlaim.rs"),
    ("Act", "src/heldact.rs"),
    ("Act", "src/forge/proxy/said.rs"),
    ("Act", "src/work/log.rs"),
    ("Act", "src/skills/source/policy.rs"),
    ("Act", "src/skills/verbs/set.rs"),
    ("Act", "../../app/src-tauri/src/worklinks.rs"),
    ("Act", "../../app/src-tauri/src/asknotify.rs"),
    ("Act", "../../app/src-tauri/src/stopping.rs"),
    ("Owner", "src/memstore/holding.rs"),
    ("Owner", "src/forge/createdbranches.rs"),
    ("Owner", "src/forge/backend.rs"),
    ("Owner", "src/forge/agentidentity.rs"),
    ("Owner", "../../app/src-tauri/src/skillstudio.rs"),
    ("Owner", "../../app/src-tauri/src/chatbrowsers/takenback.rs"),
    ("Commit", "src/provenance/tests.rs"),
    ("Commit", "src/artifact/discuss.rs"),
    ("Commit", "src/artifact/history.rs"),
    ("Commit", "src/skills/source.rs"),
    ("Restore", "src/hookwire/alive.rs"),
    ("Restore", "src/doctor/tests.rs"),
    ("Restore", "src/worktree/git.rs"),
    ("Restore", "src/forge/gitcredential.rs"),
    ("Restore", "src/forklock/counting.rs"),
    ("Restore", "../../app/src-tauri/src/opener.rs"),
    ("Disk", "src/planeroot.rs"),
    ("Disk", "src/sandbox/grant/tests.rs"),
];

fn rust_files(at: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// Whether `line` defines a `struct` or `enum` named `name`.
fn defines(line: &str, name: &str) -> bool {
    let line = line.trim_start();
    let line = line
        .strip_prefix("pub(crate) ")
        .or_else(|| line.strip_prefix("pub(super) "))
        .or_else(|| line.strip_prefix("pub "))
        .unwrap_or(line);
    ["struct ", "enum "].iter().any(|kind| {
        line.strip_prefix(kind)
            .and_then(|rest| rest.strip_prefix(name))
            .is_some_and(|rest| {
                rest.is_empty() || !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
            })
    })
}

#[test]
fn each_repos_model_type_is_defined_once_in_core() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&core.join("src"), &mut files);
    rust_files(&core.join("../../app/src-tauri/src"), &mut files);
    assert!(files.len() > 100, "the sources are found");
    let named = |file: &Path| {
        let tail = file
            .strip_prefix(core)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| {
                Path::new("../..").join(
                    file.strip_prefix(core.join("../.."))
                        .expect("a file under the repository"),
                )
            });
        tail.to_string_lossy().replace('\\', "/")
    };
    let mut wrong = Vec::new();
    for (name, home) in OWNED {
        let mut at: Vec<String> = Vec::new();
        for file in &files {
            let source = std::fs::read_to_string(file).expect("a readable source");
            let count = source.lines().filter(|line| defines(line, name)).count();
            for _ in 0..count {
                at.push(named(file));
            }
        }
        let homes = at.iter().filter(|f| f.as_str() == *home).count();
        if homes != 1 {
            wrong.push(format!("{name}: {homes} definitions in {home}, not one"));
        }
        for file in at.iter().filter(|f| f.as_str() != *home) {
            if !HOMONYMS.contains(&(name, file.as_str())) {
                wrong.push(format!("{name}: defined again in {file}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "one definition per type (R-280):\n{}",
        wrong.join("\n")
    );
}

#[test]
fn notify_is_not_a_core_dependency() {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
            .expect("core's manifest");
    let table: toml::Table = manifest.parse().expect("core's manifest parses");
    for section in ["dependencies", "build-dependencies", "dev-dependencies"] {
        let deps = table.get(section).and_then(toml::Value::as_table);
        assert!(
            deps.is_none_or(|deps| !deps.contains_key("notify")),
            "notify is the app's dependency, never core's [{section}] (C35)"
        );
    }
}
