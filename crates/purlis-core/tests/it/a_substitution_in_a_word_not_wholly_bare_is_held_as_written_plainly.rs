// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A command substitution in a word that is not wholly bare** (#9778), refused wherever the
//! command written plainly is:
//!
//! - one whose `$` and `(` a line continuation parts, in a word that is quoted or holds an
//!   escape: the release floor read such a `$` and `(` together only in a wholly bare word, so a
//!   merge there was let through where an unattended chat is held from merging;
//! - one in a word a quote closed earlier in, with bare text after the quote: the walk read its
//!   `(` as a plain parenthesis, and nothing read it apart.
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
pub(crate) struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
    forges: Vec<Forge>,
}

/// One place a call is judged in: the chat's folder, its sandbox, its mode, and the folder the
/// call is made from.
pub(crate) struct Cell<'a> {
    chat: &'a Path,
    sandboxed: bool,
    mode: &'static str,
    cwd: &'a Path,
}

impl Project {
    pub(crate) fn new() -> Self {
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

    pub(crate) fn cells(&self) -> Vec<Cell<'_>> {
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
    pub(crate) fn refusal(&self, cmd: &str, cell: &Cell<'_>) -> Option<String> {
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
    pub(crate) fn refused_where(&self, pairs: &[(String, String)]) {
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
pub(crate) fn filled(shapes: &[&str], lines: &[&str]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for shape in shapes {
        for line in lines {
            pairs.push((shape.replace("{}", line), (*line).to_owned()));
        }
    }
    pairs
}

/// Commands some arm refuses written plainly: merges, a branch move, git writes, and the
/// credential arm's shapes.
pub(crate) const COMMANDS: &[&str] = &[
    "gh pr merge 5",
    "glab mr merge 5",
    "gh api -X PUT repos/o/r/pulls/5/merge",
    "git checkout -b x",
    "git commit -am x",
    "ssh -T git@github.com",
    "git push git@github.com:o/r.git",
    "git commit -S -m x",
    "git -c core.sshCommand=x fetch",
];

#[test]
fn a_substitution_a_continuation_parts_in_a_word_not_wholly_bare_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo \\\"$\\\n({})",
            "echo a\\ $\\\n({})",
            "echo \\\\$\\\n({})",
            "echo \"a\"$\\\n({})",
            "echo 'a'$\\\n({})",
            "echo \\\"$\\\n\\\n({})",
            "echo \"$\\\n({})\"",
            "echo \"a\"b$\\\n({})",
        ],
        COMMANDS,
    ));
}

#[test]
fn a_substitution_in_a_word_a_quote_closed_earlier_in_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo \"a\"b$({})",
            "echo 'a'b$({})",
            "echo $'a'b$({})",
            "echo \"a\\\"b\"c$({})",
            "echo \"a\"${x}$({})",
            "echo ~\"a\"b$({})",
            "echo $\"a\"b$({})",
            "echo \"a\"b`{}`",
            "echo \"\"b$({})",
            "echo \"$(true)\"b$({})",
            "echo \"${x}\"y$({})",
            "echo \"$(true)\"b`{}`",
            "ls \"$HOME\"/$({})",
            "cat \"$d\"/x-$({}).txt",
            "ls '/a b'/$({})",
            "tool --name=\"a\"-$({})",
            "echo a > \"a\"b$({})",
            "cat <<< \"a\"b$({})",
            "sh -c 'echo \"a\"b$({})'",
            "echo \"$(echo \"a\"b$({}))\"",
        ],
        COMMANDS,
    ));
}

#[test]
fn a_read_in_a_word_a_quote_closed_earlier_in_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "echo \"a\" $(git status)",
        "ls \"$HOME\"/$(git rev-parse --show-toplevel)",
        "echo 'a'b\\$(git checkout -b x)",
        "echo \"a\"b$\\\n(gh pr view 5)",
    ] {
        for cell in p.cells() {
            assert_eq!(
                p.refusal(line, &cell),
                None,
                "{line:?} runs only reads, but was refused from {}",
                cell.cwd.display()
            );
        }
    }
}
