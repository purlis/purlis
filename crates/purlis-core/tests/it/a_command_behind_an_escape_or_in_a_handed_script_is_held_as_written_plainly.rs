// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Two places a command runs that the gate did not read** (#9631), each refused wherever the
//! command written plainly is:
//!
//! - a command substitution whose `$` is live though an escaped character stands earlier in its
//!   word (`\"$( … )`, a backtick after `\"`, `a\ $( … )`, `\\$( … )`): the shell runs it, and
//!   the walk read its `(` as a plain parenthesis;
//! - a forge credential command (an SSH URL, an SSH override, a signing flag, `ssh` to a forge)
//!   in a script a segment hands a shell (`sh -c`, `eval`, a here-string, a runner's string) or
//!   in a substitution in double quotes, which the credential arm never read.
//!
//! Each verdict is asked of a chat in the workspace and one in a branch folder, sandboxed and
//! not, in the default mode and with prompts off, from the project's root, its workspace, the
//! clone and the branch folder.

use std::path::{Path, PathBuf};

use purlis_core::forge::Forge;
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
    forges: Vec<Forge>,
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
        let forges = purlis_core::forge::known_ordered(&root);
        Self {
            _dir: dir,
            root,
            workspace,
            clone,
            folder,
            forges,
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
            forges: &self.forges,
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

/// Each `{}` in `shapes` filled with each of `lines`, held against the line written plainly.
fn filled(shapes: &[&str], lines: &[&str]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for shape in shapes {
        for line in lines {
            pairs.push((shape.replace("{}", line), (*line).to_owned()));
        }
    }
    pairs
}

/// Commands some arm refuses written plainly: a branch move, git writes, and the credential
/// arm's shapes.
const COMMANDS: &[&str] = &[
    "git checkout -b x",
    "git commit -am x",
    "ssh -T git@github.com",
    "git push git@github.com:o/r.git",
];

#[test]
fn a_substitution_after_an_escaped_character_in_its_word_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo \\\"$({})\\\"",
            "echo \\\"`{}`\\\"",
            "echo a\\ $({})",
            "echo \\\\$({})",
            "echo a\\$$({})",
            "x=\"$(echo \\\"`{}`\\\")\"",
            ": \"$(echo \\\"$({})\\\")\"",
        ],
        COMMANDS,
    ));
}

#[test]
fn an_escaped_dollar_opens_no_substitution() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "echo \\$(git checkout -b x)",
        "echo a\\\\\\$(git checkout -b x)",
    ] {
        for cell in p.cells() {
            assert_eq!(
                p.refusal(line, &cell),
                None,
                "{line:?} prints its text and runs nothing, but was refused from {}",
                cell.cwd.display()
            );
        }
    }
}

/// The credential arm's shapes, each refused written plainly.
const CREDENTIAL: &[&str] = &[
    "ssh -T git@github.com",
    "git clone git@github.com:o/r.git",
    "git push git@github.com:o/r.git",
    "GIT_SSH_COMMAND=x git fetch",
    "git -c core.sshCommand=x fetch",
    "git commit -S -m x",
];

#[test]
fn a_credential_command_in_a_script_handed_to_a_shell_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "sh -c '{}'",
            "bash -c \"{}\"",
            "eval '{}'",
            "eval {}",
            "sh <<< '{}'",
            "timeout 5 sh -c '{}'",
            "sh -c 'sh -c \"{}\"'",
            "sh -c 'echo ${x:-a b}; {}'",
            "echo \"$({})\"",
        ],
        CREDENTIAL,
    ));
}
