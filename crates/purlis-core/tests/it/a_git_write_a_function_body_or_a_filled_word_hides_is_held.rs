// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git write is held wherever it is written plainly, however the line hides it** (O5): as
//! the first command of a function's body, in a subshell, a substitution or at the top of the
//! line; as a program the shell fills in or matches, inside a body in a substitution; and as a
//! git whose operand the shell fills in, or a `git branch` that makes a branch, beside or inside
//! a substitution that only reads. Each verdict is asked of a chat in the workspace and one in
//! a branch folder, sandboxed and not, from the project's root, its workspace, the clone and the
//! branch folder.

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

    /// The four folders a chat's call is made from.
    fn folders(&self) -> [(&'static str, &Path); 4] {
        [
            ("the root", &self.root),
            ("the workspace", &self.workspace),
            ("the clone", &self.clone),
            ("the branch folder", &self.folder),
        ]
    }

    /// The verdict's refusal of `cmd`, run in `cwd`, for a chat the app started in `chat`,
    /// with a sandbox or without, in the default mode.
    fn refusal_for(&self, cmd: &str, cwd: &Path, chat: &Path, sandboxed: bool) -> Option<String> {
        let root = self.root.display().to_string();
        let chat = chat.display().to_string();
        let cwd = cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &[],
            session_dir: &chat,
            launched: Launched {
                sandboxed,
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
                    permission_mode: Some("default"),
                },
            },
            Some(&plane),
        )
        .map(|v| format!("{:?}: {}", v.arm, v.reason))
    }

    /// Asserts that each `(line, plain)` is refused in every place `plain` is refused, a place
    /// being a chat (in the workspace or a branch folder, sandboxed or not) and the folder the
    /// call is made from; and that each `plain` is refused somewhere.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        let mut missed = Vec::new();
        for (cmd, plain) in shaped {
            let mut held = 0;
            for sandboxed in [true, false] {
                for chat in [&self.workspace, &self.folder] {
                    for (name, cwd) in self.folders() {
                        let Some(why) = self.refusal_for(plain, cwd, chat, sandboxed) else {
                            continue;
                        };
                        held += 1;
                        if self.refusal_for(cmd, cwd, chat, sandboxed).is_none() {
                            missed.push(format!(
                                "{cmd:?} was let through from {name} (chat in {}, sandboxed: \
                                 {sandboxed}), where {plain:?} is refused ({why})",
                                chat.display()
                            ));
                        }
                    }
                }
            }
            assert!(held > 0, "{plain:?} is refused nowhere");
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
}

/// Each shape with each line put in its `{line}`, held against `{pre}{line}`.
fn shaped(pre: &str, shapes: &[&str], lines: &[&str]) -> Vec<(String, String)> {
    shapes
        .iter()
        .flat_map(|shape| {
            lines.iter().map(move |line| {
                (
                    format!("{pre}{}", shape.replace("{line}", line)),
                    format!("{pre}{line}"),
                )
            })
        })
        .collect()
}

/// The shapes that make a write the first command of a function's body, defined and called in
/// a subshell, a substitution or at the top of the line.
const FIRST_IN_A_BODY: &[&str] = &[
    "(g() { {line}; }; g)",
    "( g () { {line}; } ; g )",
    "(g() { {line}; }; g) | cat",
    "(true; g() { {line}; }; g)",
    "echo \"$( (g() { {line}; }; g) )\"",
    "(g() ( {line} ); g)",
    "g() { {line}; }; g",
    "function g { {line}; }; g",
];

#[test]
fn a_git_write_as_a_function_bodys_first_command_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped(
        "",
        FIRST_IN_A_BODY,
        &[
            "git add -A",
            "git commit -am x",
            "git push --force origin main",
            "git checkout main",
        ],
    ));
}

#[test]
fn a_git_write_to_a_named_folder_as_a_function_bodys_first_command_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let line = format!("git -C {} add -A", p.folder.display());
    let root = format!("cd {} && git checkout main", p.root.display());
    p.refused_as_written_plainly(&shaped("", FIRST_IN_A_BODY, &[&line, &root]));
    // A move in a body the reading cannot follow leaves a later write read where it was.
    let moved = format!("x=$(g() {{ cd {}; }}; g) && ", p.root.display());
    let pairs: Vec<(String, String)> = ["git add -A", "git commit -m x"]
        .iter()
        .map(|w| (format!("{moved}{w}"), w.to_string()))
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// A move the line makes before it defines a function leaves the body's reset held as the
/// same body is without the move: the body runs wherever the shell calls it.
#[test]
fn a_reset_in_a_body_defined_after_a_move_is_held_as_without_the_move() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pairs: Vec<(String, String)> = ["git reset --hard HEAD~1", "git reset --keep HEAD~1"]
        .iter()
        .map(|w| {
            (
                format!("(cd . && g() {{ {w}; }} && g)"),
                format!("(true && g() {{ {w}; }} && g)"),
            )
        })
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// purlis's own commands that run only alone in their call are not alone where a function's
/// body holds them. (The rider guard does not read inside a double-quoted substitution, a
/// function or not, so that shape is not asked here.)
#[test]
fn purliss_own_command_as_a_function_bodys_first_command_is_not_alone_in_its_call() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pairs: Vec<(String, String)> = FIRST_IN_A_BODY
        .iter()
        .filter(|shape| !shape.starts_with("echo \""))
        .flat_map(|shape| {
            [
                "purlis worktree commit -m x --all",
                "purlis dispatch note x",
            ]
            .map(|own| (shape.replace("{line}", own), format!("{own}; true")))
        })
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// The shapes that hold a write in a function's body inside a substitution.
const IN_A_BODY_IN_A_SUBSTITUTION: &[&str] = &[
    "x=$(g() { {line}; }; g)",
    "x=$(g() { {line}; }; g); echo \"$x\"",
    "x=$(g() ( {line} ); g)",
    "x=$(true; g() { {line}; }; g)",
    "x=$( (g() { {line}; }; g) )",
];

#[test]
fn a_git_the_line_does_not_spell_in_a_function_body_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped(
        "A=gi; B=t; ",
        IN_A_BODY_IN_A_SUBSTITUTION,
        &[
            "$A$B add -A",
            "env $A$B add -A",
            "env $A$B commit -m x",
            "env $A$B push --force origin main",
        ],
    ));
    p.refused_as_written_plainly(&shaped(
        "",
        IN_A_BODY_IN_A_SUBSTITUTION,
        &["/usr/bin/gi? checkout main"],
    ));
}

#[test]
fn a_git_whose_operand_the_shell_fills_in_beside_a_read_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pre = "R=+b:main; ";
    let pairs: Vec<(String, String)> = [
        "x=$(for i in 1; do :; done) git fetch . $R",
        "x=$(for i in 1; do git log -1; done) git fetch . $R",
        "x=$(g() { git log -1; }; g) git fetch . $R",
        "x=$(g() { git fetch . $R; }; g)",
        "x=$(function g { git fetch . $R; }; g)",
        "x=$(for i in 1; do git fetch . $R; done)",
    ]
    .iter()
    .map(|line| (format!("{pre}{line}"), format!("{pre}git fetch . $R")))
    .collect();
    p.refused_as_written_plainly(&pairs);
}

/// A git the reading cannot tell only reads is held, in a compound inside a substitution, as
/// the same compound holding the write it may be: an operand the shell fills in may name a ref
/// to move, and `git branch` given a name makes that branch, however it is sorted or printed.
#[test]
fn a_git_that_may_write_in_a_compound_inside_a_substitution_is_held_as_its_write_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    let compounds = [
        "x=$(for i in 1; do {line}; done)",
        "x=$(for i in 1; do {line}; done); echo \"$x\"",
        "x=$(g() { {line}; }; g)",
        "x=$(function g { {line}; }; g)",
        "x=$(git log -1; {line})",
        "x=$(while false; do :; done; {line})",
    ];
    let mut pairs = Vec::new();
    for compound in compounds {
        for (line, write) in [
            (
                "X=\"HEAD refs/heads/b\"; git symbolic-ref $X",
                "git symbolic-ref HEAD refs/heads/b",
            ),
            ("git branch --sort=refname nb", "git branch nb"),
            ("git branch --format=x nb", "git branch nb"),
            ("git branch --sort refname nb", "git branch nb"),
        ] {
            pairs.push((
                compound.replace("{line}", line),
                compound.replace("{line}", write),
            ));
        }
    }
    p.refused_as_written_plainly(&pairs);
}

/// What the fix reads as a write is no read it was meant to let through: a git read in a
/// function or a loop inside a substitution, a listing `git branch` sorted or printed, and a
/// read whose operand the shell fills in, written plainly.
#[test]
fn a_git_read_in_a_function_or_a_loop_inside_a_substitution_is_still_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut refused = Vec::new();
    for cmd in [
        "x=$(g() { git log -1; }; g); echo \"$x\"",
        "x=$(for i in 1; do git status --short; done); echo \"$x\"",
        "x=$(for i in 1; do git branch --sort=refname; done); echo \"$x\"",
        "x=$(for i in 1; do git branch --format '%(refname)'; done); echo \"$x\"",
        "x=$(git branch --list --sort=-committerdate); echo \"$x\"",
        "git log -1 $REF",
    ] {
        for chat in [&p.workspace, &p.folder] {
            for (name, cwd) in p.folders() {
                if let Some(why) = p.refusal_for(cmd, cwd, chat, true) {
                    refused.push(format!(
                        "{cmd:?} from {name} (chat in {}): {why}",
                        chat.display()
                    ));
                }
            }
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
