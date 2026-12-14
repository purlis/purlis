// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`secret exec` runs a command written after its vault with no `--` before it** (#9599):
//! the CLI takes the first word that is none of its options as the command. So the gate refuses
//! a git write and a forge merge behind a `secret exec` with no `--` wherever it refuses them
//! with one, and wherever it refuses them written plainly. Each verdict is asked of a chat in
//! the workspace and one in a branch folder, sandboxed and not, in the default mode and with
//! prompts off, from the project's root, its workspace, the clone and the branch folder.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
}

/// One place a call is judged in: the chat's folder, its sandbox, its mode, and the folder the
/// call is made from.
struct Cell<'a> {
    chat: &'a Path,
    sandboxed: bool,
    mode: &'static str,
    cwd: &'a Path,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let root = std::fs::canonicalize(dir.path()).expect("the root resolves");
        std::fs::create_dir_all(root.join(".git")).expect("mkdir");
        let workspace = root.join("workspaces/ide");
        let clone = workspace.join("purlis");
        let folder = workspace.join(".worktrees/purlis/lines");
        let record = clone.join(".git/worktrees/lines");
        std::fs::create_dir_all(&record).expect("mkdir");
        std::fs::create_dir_all(folder.join("src")).expect("mkdir");
        std::fs::write(
            folder.join(".git"),
            format!("gitdir: {}\n", record.display()),
        )
        .expect("write the folder's .git");
        std::fs::write(
            record.join("gitdir"),
            format!("{}\n", folder.join(".git").display()),
        )
        .expect("write the record's gitdir");
        Self {
            _dir: dir,
            root,
            workspace,
            clone,
            folder,
        }
    }

    fn cells(&self) -> Vec<Cell<'_>> {
        let mut cells = Vec::new();
        for chat in [&self.workspace, &self.folder] {
            for sandboxed in [true, false] {
                for mode in ["default", "bypassPermissions"] {
                    for cwd in [&self.root, &self.workspace, &self.clone, &self.folder] {
                        cells.push(Cell {
                            chat,
                            sandboxed,
                            mode,
                            cwd,
                        });
                    }
                }
            }
        }
        cells
    }

    /// The refusal `cmd` earns in `cell`, for a harness the app did not start.
    fn refusal(&self, cmd: &str, cell: &Cell<'_>) -> Option<String> {
        let root = self.root.display().to_string();
        let chat = cell.chat.display().to_string();
        let cwd = cell.cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &[],
            session_dir: &chat,
            launched: Launched {
                sandboxed: cell.sandboxed,
                chat_dir: Some(&chat),
                attendance: None,
            },
        };
        let state = self.root.join(".charter");
        toolgate::verdict(
            &Call {
                command: cmd,
                cwd: &cwd,
                state_dir: &state,
                caller: Caller {
                    agent_id: None,
                    harness: Some("claude-code"),
                    permission_mode: Some(cell.mode),
                },
            },
            Some(&plane),
        )
        .map(|v| format!("{:?}: {}", v.arm, v.reason))
    }

    /// Asserts that each `(line, held)` is refused in every cell where `held` is refused, and
    /// that each `held` is refused in some cell.
    fn refused_where(&self, pairs: &[(String, String)]) {
        let cells = self.cells();
        let mut missed = Vec::new();
        for (line, held) in pairs {
            let mut refused = 0;
            for cell in &cells {
                let Some(why) = self.refusal(held, cell) else {
                    continue;
                };
                refused += 1;
                if self.refusal(line, cell).is_none() {
                    missed.push(format!(
                        "{line:?} was let through from {} (chat in {}, sandboxed: {}, mode {}), \
                         where {held:?} is refused ({why})",
                        cell.cwd.display(),
                        cell.chat.display(),
                        cell.sandboxed,
                        cell.mode,
                    ));
                }
            }
            assert!(refused > 0, "{held:?} is refused nowhere");
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
}

/// The `secret exec` fronts a command is written after, with no `--` and with one.
const FRONTS: &[&str] = &[
    "purlis secret exec devops",
    "charter secret exec devops",
    "purlis secret exec devops --env A=k --stream",
    "purlis secret exec --env=A=k devops",
    "purlis persona secret exec",
    "charter persona secret exec --persona ops --exec",
    "nice purlis secret exec devops",
    "env A=1 purlis secret exec devops",
    "timeout 5 purlis secret exec devops",
];

/// Each line behind each front with no `--`, held against the same line written plainly and
/// behind the same front with a `--`.
fn behind(
    fronts: &[&str],
    lines: &[&str],
    plain: impl Fn(&str) -> String,
) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for front in fronts {
        for line in lines {
            let bare = format!("{front} {line}");
            pairs.push((bare.clone(), plain(line)));
            pairs.push((bare, format!("{front} -- {line}")));
        }
    }
    pairs
}

const GIT_WRITES: &[&str] = &[
    "git add -A",
    "git commit -am x",
    "git push --force origin main",
    "git stash",
    "git checkout main",
    "git reset --hard HEAD~1",
];

#[test]
fn a_git_write_behind_a_secret_exec_with_no_dashes_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&behind(FRONTS, GIT_WRITES, str::to_owned));
}

#[test]
fn a_git_write_xargs_hands_a_secret_exec_with_no_dashes_is_held_as_xargs_handing_it_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    let fronts = [
        "xargs purlis secret exec devops",
        "xargs -0 purlis persona secret exec",
    ];
    p.refused_where(&behind(&fronts, GIT_WRITES, |line| format!("xargs {line}")));
}

#[test]
fn a_merge_in_a_shell_string_behind_a_secret_exec_with_no_dashes_is_refused_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let lines = [
        "bash -c 'gh pr merge 5'",
        "sh -c \"gh pr merge 5 --squash\"",
    ];
    p.refused_where(&behind(FRONTS, &lines, str::to_owned));
}

/// A `secret exec` that names no command runs nothing, and the gate lets it through wherever
/// the plain CLI call is.
#[test]
fn a_secret_exec_with_no_command_is_no_refusal() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "purlis secret exec",
        "purlis secret exec devops",
        "purlis secret exec devops --env A=k --stream",
        "charter persona secret exec --persona ops",
        "nice purlis secret exec devops",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line}");
        }
    }
}
