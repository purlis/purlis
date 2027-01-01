// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! How long the deny rules of a chat in a large project are (#11065). Claude Code's auto mode checks
//! no action of a chat whose permission rules pass about 1 MB in all, and the person is asked about
//! every one, so purlis's rules stay far below that and do not grow with the project's workspaces,
//! clones, branch folders, personas and vaults. And none of them is dropped for it: every path the
//! sandbox denies a command is still kept from the Read and Edit tools.

use std::path::{Path, PathBuf};

use super::super::grant::{Grants, TEST_HARNESS_TEMP, What};
use super::super::{
    Decided, Form, Level, Machine, Made, Person, claude, decide_granted, local, longest_reads_here,
};
use super::{PROJECT, listed, machine};
use crate::harness::Harness;
use crate::hoststart::read_here_in;

/// The clones in each workspace of the project laid out here, and the branch folders of each clone.
const CLONES: usize = 3;
const BRANCH_FOLDERS: usize = 3;

/// `path`, a folder made with those above it.
fn folder(path: PathBuf) -> PathBuf {
    std::fs::create_dir_all(&path).expect("a folder");
    path
}

/// A clone at `at` with a submodule in its `library` folder: its git folder.
fn clone_at(at: &Path) -> PathBuf {
    let git = folder(at.join(".git"));
    std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").expect("a clone");
    submodule_in(at, &git);
    git
}

/// A submodule in the `library` folder of the repository at `at`, whose git folder is `git`.
fn submodule_in(at: &Path, git: &Path) {
    let module = folder(git.join("modules/library"));
    std::fs::write(module.join("HEAD"), "ref: refs/heads/main\n").expect("its submodule");
    let library = folder(at.join("library"));
    std::fs::write(library.join(".git"), "gitdir: ../.git/modules/library\n")
        .expect("the submodule's folder");
}

/// A branch folder at `at` of the repository whose git folder is `git`. Its record names it back in
/// `gitdir`, as git's own does: git takes one without that for left over, and deletes it.
fn branch_folder_at(at: PathBuf, git: &Path) {
    let name = at.file_name().expect("its name");
    let record = folder(git.join("worktrees").join(name));
    let dot_git = format!("{}\n", at.join(".git").display());
    std::fs::write(record.join("gitdir"), dot_git).expect("its folder");
    std::fs::write(record.join("commondir"), "../..\n").expect("its clone");
    std::fs::write(record.join("HEAD"), "ref: refs/heads/p\n").expect("its head");
    let gitdir = format!("gitdir: {}\n", record.display());
    std::fs::write(folder(at).join(".git"), gitdir).expect("a branch folder");
}

/// The project at `root` as a repository with its manifest, `manifest`, committed: what a project that is
/// a repository says of its sandbox is read there, and not from its folder. The commit starts none of
/// git's maintenance, which goes on after it and would tidy the project's git folder as it is laid out.
fn committed(root: &Path, manifest: &str) {
    let name = crate::names::PLANE_MANIFEST.write;
    std::fs::write(root.join(name), manifest).expect("the manifest");
    let git = |args: &[&str]| {
        let ran = crate::testgit::run(root, args);
        assert!(ran.ok(), "{ran:?}");
    };
    git(&["init", "-q"]);
    git(&["add", name]);
    git(&[
        "-c",
        "gc.auto=0",
        "-c",
        "maintenance.auto=false",
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "start",
    ]);
}

/// Whether `rule` is on a submodule's `.git` file, which has a rule of its own: a submodule is at any
/// depth of its clone, and a glob for `.git` there would hold the clone's git folder whole.
fn is_a_submodules(rule: &str) -> bool {
    rule.ends_with("/library/.git)")
}

/// The settings of a chat in the first workspace of a project of `workspaces` workspaces, as many
/// personas and as many vaults, whose manifest is `manifest`. The project is a repository itself, with a
/// submodule and a branch folder of its own, and keeps one more vault outside it and one in a file named
/// as a workspace's manifest is, so each kind of path a glob holds in every workspace is held at the
/// project's root too. The chat was granted a folder with clones of its own. The app
/// holds a tool's folder and program, and listens on a socket.
fn settings_in_a_project_of(workspaces: usize, manifest: &str, base: &Path) -> claude::Settings {
    let (root, home) = (base.join("project"), base.join("home"));
    let vaults = root.join(crate::names::STATE_DIR.write).join("vaults");
    folder(home.clone());
    folder(vaults.clone());
    committed(&root, manifest);
    let git = root.join(".git");
    submodule_in(&root, &git);
    branch_folder_at(root.join(".worktrees/service-1/p1"), &git);
    let at_the_root = root.join(super::super::WORKSPACE_MANIFEST);
    std::fs::write(&at_the_root, "{}").expect("a vault at the root");
    let outside = folder(base.join("outside")).join("team.json");
    std::fs::write(&outside, "{}").expect("a vault outside the project");
    let registry = serde_json::json!({
        "vaults": {
            "team": { "provider": "plain-file", "config": { "file": outside } },
            "root": { "provider": "plain-file", "config": { "file": at_the_root } },
        }
    });
    std::fs::write(root.join("vaults.json"), registry.to_string()).expect("the registry");
    let granted = folder(base.join("granted"));
    for repo in 0..CLONES {
        clone_at(&granted.join(format!("own-{repo}")));
    }
    TEST_HARNESS_TEMP.with(|roots| roots.set(&[]));
    local::list_grantable(&root, &granted).expect("listed");
    let mut chat = Grants::default();
    chat.add(&What::Write(granted.clone()));
    for n in 0..workspaces {
        let workspace = folder(root.join(format!("workspaces/workspace-{n:03}")));
        std::fs::write(workspace.join("workspace.json"), "{}").expect("its manifest");
        for repo in 0..CLONES {
            let git = clone_at(&workspace.join(format!("repos/service-{repo}")));
            for piece in 0..BRANCH_FOLDERS {
                let piece = workspace.join(format!(".worktrees/service-{repo}/p{piece}"));
                branch_folder_at(piece, &git);
            }
        }
        folder(root.join(format!("personas/persona-{n:03}")));
        std::fs::write(vaults.join(format!("vault-{n:03}.json")), "{}").expect("a vault");
    }
    let on_this_mac = Machine {
        home: Some(home.clone()),
        ..machine()
    };
    let decided = decide_granted(
        Harness::ClaudeCode,
        &root,
        &on_this_mac,
        &|_| true,
        &Person {
            opt_out: None,
            level_as: None,
            made: &Made::Window,
        },
        None,
        &chat,
    );
    let Ok(Some(Decided::Sandboxed(applied))) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    let full = manifest == PROJECT;
    assert_eq!(
        applied.level(),
        if full { Level::Full } else { Level::Floor }
    );
    let at = root.join("workspaces/workspace-000/repos/service-0");
    let Form::ClaudeCode(settings) = applied.form_in(Some(&at)) else {
        panic!("compiled for Claude Code");
    };
    // Each is in the settings, so its rules are counted below.
    assert!(settings.keeps("Read", &outside), "the vault outside");
    let writes = listed(&settings, "allowWrite");
    assert!(
        !full || writes.contains(&granted.display().to_string()),
        "{writes:?}"
    );
    settings
        .holding(&[home.join("tools/bin"), home.join("tools/purlis")])
        .reporting_on(Some(&base.join("run/hooks.sock")))
}

/// `settings` with the longest-named read-here folder a chat may have, in the home at `base`.
fn with_a_read_here_folder(settings: &claude::Settings, base: &Path) -> claude::Settings {
    let spool = read_here_in(&base.join("home/Library/Application Support"));
    settings.spooling_reads_here(Some(&longest_reads_here(&spool)))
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
            let settings = settings_in_a_project_of(workspaces, manifest, &base);
            println!(
                "{level:?}, {workspaces} workspaces, no read-here folder: {} bytes",
                text_of(&settings)
            );
            with_a_read_here_folder(&settings, &base)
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
        let shared = |settings: &claude::Settings| {
            let rules = settings.deny.iter();
            rules.filter(|rule| !is_a_submodules(rule)).count()
        };
        assert_eq!(
            shared(&large),
            shared(&small),
            "{level:?}: the rules grew with the project"
        );
    }
}

/// The project's own branch folder is one git keeps. git's maintenance deleted its record while a large
/// project was still being laid out, and the rule on its `.git` went with it, in some runs only.
#[test]
fn git_keeps_the_projects_own_branch_folder() {
    let dir = tempfile::tempdir().expect("a folder");
    let base = dir.path().canonicalize().expect("resolved");
    settings_in_a_project_of(1, PROJECT, &base);
    let root = base.join("project");
    let record = root.join(".git/worktrees/p1");
    let once_laid_out = record.is_dir();
    let pruned = crate::testgit::run(&root, &["worktree", "prune", "--verbose"]);
    assert!(pruned.ok(), "{pruned:?}");
    let kept = (once_laid_out, record.is_dir());
    assert_eq!(kept, (true, true), "laid out, and tidied: {pruned:?}");
}

/// A project kept in a folder that is itself named `workspaces` is held in its own workspaces, and no
/// project beside it is. Each path tried beside it has its like at the project's root, held there, which
/// a glob in the nearest folder named `workspaces` would hold in every project beside it.
#[test]
fn a_project_in_a_folder_named_workspaces_leaves_the_projects_beside_it_alone() {
    let dir = tempfile::tempdir().expect("a folder");
    let base = folder(
        dir.path()
            .canonicalize()
            .expect("resolved")
            .join("workspaces"),
    );
    let settings = settings_in_a_project_of(2, PROJECT, &base);
    let clone = base.join("project/workspaces/workspace-001/repos/service-1");
    for held in [
        base.join("project/.git/config"),
        base.join("project/.git/modules/library/config"),
        base.join("project/workspace.json"),
        base.join("project/.worktrees/service-1/p1/.git"),
        clone.join(".git/config"),
        clone.join(".git/modules/library/config"),
        clone.join("library/.git"),
        base.join("project/workspaces/workspace-001/workspace.json"),
        base.join("project/workspaces/workspace-001/.worktrees/service-1/p1/.git"),
    ] {
        assert!(settings.keeps("Edit", &held), "{} is open", held.display());
    }
    let held: Vec<_> = [
        "beside/.git/config",
        "beside/.git/modules/library/config",
        "beside/workspace.json",
        "beside/.worktrees/service-1/p1/.git",
    ]
    .into_iter()
    .map(|open| (open, settings.keeping("Edit", &base.join(open))))
    .filter(|(_, by)| !by.is_empty())
    .collect();
    assert!(held.is_empty(), "held beside it, and by what: {held:#?}");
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
