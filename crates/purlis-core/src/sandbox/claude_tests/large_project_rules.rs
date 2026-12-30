// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! How long the deny rules of a chat in a large project are (#11065). Claude Code's auto mode checks
//! no action of a chat whose permission rules pass about 1 MB in all, and the person is asked about
//! every one, so purlis's rules stay far below that and do not grow with the project's workspaces,
//! clones, branch folders, personas and vaults. And none of them is dropped for it: every path the
//! sandbox denies a command is still kept from the Read and Edit tools.

use std::path::{Path, PathBuf};

use super::super::{Decided, Form, Level, Machine, claude, decide};
use super::{PROJECT, listed, machine};
use crate::harness::Harness;

/// The clones in each workspace of the project laid out here, and the branch folders of each clone.
const CLONES: usize = 3;
const BRANCH_FOLDERS: usize = 3;

/// The settings of a chat in the first workspace of a project of `workspaces` workspaces, as many
/// personas and as many vaults, whose manifest is `manifest`.
fn settings_in_a_project_of(workspaces: usize, manifest: &str, base: &Path) -> claude::Settings {
    let (root, home) = (base.join("project"), base.join("home"));
    let vaults = root.join(crate::names::STATE_DIR.write).join("vaults");
    let folder = |path: PathBuf| -> PathBuf {
        std::fs::create_dir_all(&path).expect("a folder");
        path
    };
    folder(home.clone());
    folder(vaults.clone());
    std::fs::write(root.join(crate::names::PLANE_MANIFEST.write), manifest).expect("the manifest");
    for n in 0..workspaces {
        let workspace = folder(root.join(format!("workspaces/workspace-{n:03}")));
        std::fs::write(workspace.join("workspace.json"), "{}").expect("its manifest");
        for repo in 0..CLONES {
            let git = folder(workspace.join(format!("repos/service-{repo}/.git")));
            std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").expect("a clone");
            for piece in 0..BRANCH_FOLDERS {
                let record = folder(git.join(format!("worktrees/p{piece}")));
                std::fs::write(record.join("commondir"), "../..\n").expect("its clone");
                std::fs::write(record.join("HEAD"), "ref: refs/heads/p\n").expect("its head");
                let piece = folder(workspace.join(format!(".worktrees/service-{repo}/p{piece}")));
                std::fs::write(
                    piece.join(".git"),
                    format!("gitdir: {}\n", record.display()),
                )
                .expect("a branch folder");
            }
        }
        folder(root.join(format!("personas/persona-{n:03}")));
        std::fs::write(vaults.join(format!("vault-{n:03}.json")), "{}").expect("a vault");
    }
    let on_this_mac = Machine {
        home: Some(home),
        ..machine()
    };
    let decided = decide(
        Harness::ClaudeCode,
        &root,
        &on_this_mac,
        &|_| true,
        None,
        None,
    );
    let Ok(Some(Decided::Sandboxed(applied))) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    let chat = root.join("workspaces/workspace-000/repos/service-0");
    let Form::ClaudeCode(settings) = applied.form_in(Some(&chat)) else {
        panic!("compiled for Claude Code");
    };
    settings
}

/// Each level, and the manifest of a project whose chats start there.
const LEVELS: [(Level, &str); 2] = [(Level::Full, PROJECT), (Level::Floor, "schema = 1\n")];

/// The bytes of the deny rules, each in its quotes and with its comma.
fn text_of(settings: &claude::Settings) -> usize {
    settings.deny.iter().map(|rule| rule.len() + 3).sum()
}

#[test]
fn a_chats_deny_rules_stay_short_however_large_its_project_grows() {
    for (level, manifest) in LEVELS {
        let [small, large] = [2, 60].map(|workspaces| {
            let dir = tempfile::tempdir().expect("a folder");
            let base = dir.path().canonicalize().expect("resolved");
            settings_in_a_project_of(workspaces, manifest, &base)
        });
        println!(
            "{level:?}: {} rules, {} bytes, a sandbox of {} bytes; in a small project {} rules, {} bytes",
            large.deny.len(),
            text_of(&large),
            large.sandbox.to_string().len(),
            small.deny.len(),
            text_of(&small),
        );
        assert!(
            text_of(&large) <= claude::MOST_DENY_TEXT,
            "{level:?}: {} bytes",
            text_of(&large)
        );
        assert_eq!(
            large.deny.len(),
            small.deny.len(),
            "{level:?}: the rules grew with the project"
        );
    }
}

/// What the rules above leave out is held by the ones kept: each path the sandbox denies a command,
/// spelled as it is and in capitals, is kept from the Edit tool, and one it may not read from the
/// Read tool, with what is below it.
#[test]
fn every_path_the_sandbox_denies_in_a_large_project_is_kept_from_the_tools() {
    for (level, manifest) in LEVELS {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("resolved");
        let settings = settings_in_a_project_of(12, manifest, &base);
        for (tool, list) in [("Read", "denyRead"), ("Edit", "denyWrite")] {
            // A name a glob holds is tried in a folder made up for it. One read against the chat's
            // folder is a rule of the same words, and has no path of its own to try.
            let paths: Vec<String> = listed(&settings, list)
                .iter()
                .map(|path| claude::uncased(path))
                .filter(|path| path.starts_with('/'))
                .map(|path| {
                    path.trim_end_matches("/**")
                        .replace("**", "some/where")
                        .replace('*', "any")
                })
                .collect();
            assert!(paths.len() > 10, "{level:?} {list}: {paths:?}");
            let open = settings.not_kept(
                tool,
                paths
                    .iter()
                    .flat_map(|path| [path.clone(), path.to_uppercase(), format!("{path}/below")]),
            );
            assert!(open.is_empty(), "{level:?} {tool}: {open:?}");
        }
    }
}

/// A rule goes only where another of the same tool holds its path: one beside it, one whose glob
/// stops a folder short, and one with a pattern character of its own all stay.
#[test]
fn only_a_rule_another_one_holds_is_left_out() {
    let once = |rules: &[&str]| {
        claude::each_held_once(rules.iter().map(|rule| (*rule).to_owned()).collect())
    };
    assert_eq!(
        once(&[
            "Edit(//p/held)",
            "Edit(//p/held)",
            "Edit(//p/Held/below)",
            "Edit(//p/held-beside)",
            "Edit(//p/a/leaf)",
            "Edit(//p/*/leaf)",
            "Edit(//p/a/b/leaf)",
            "Edit(//**/name)",
            "Edit(//q/name/x)",
            "Edit(//q/names)",
            "Edit(**/relative)",
            "Edit(//q/relative)",
            "Edit(//p/{a,b}/**/x)",
            "Edit(//p/a/x)",
            "Edit(//p/held/[z])",
        ]),
        [
            "Edit(//p/held)",
            "Edit(//p/held-beside)",
            "Edit(//p/*/leaf)",
            "Edit(//p/a/b/leaf)",
            "Edit(//**/name)",
            "Edit(//q/names)",
            "Edit(**/relative)",
            "Edit(//q/relative)",
            "Edit(//p/{a,b}/**/x)",
            "Edit(//p/a/x)",
            "Edit(//p/held/[z])",
        ]
    );
}
