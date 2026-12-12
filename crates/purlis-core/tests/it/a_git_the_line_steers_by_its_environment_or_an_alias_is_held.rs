// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git the line steers by its environment or an alias is held as written plainly** (O6):
//! a git read whose `GIT_…`, pager or config environment, an alias, zsh's `=git`, a trap, a
//! computed program or `chdir` makes it write is refused wherever the write is, and so is a git
//! read in a function body on a line that sets such a thing behind a precommand modifier, a
//! redirection, `always`, `eval` or another function. Each verdict is asked of a chat in the
//! workspace and one in a branch folder, sandboxed and not, from the project's root, its
//! workspace, the clone and the branch folder.
//! refusal; a git read in a body is no write only strictly, and is then read as before.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane, Verdict};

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
        self.verdict(cmd, cwd, chat, sandboxed)
            .map(|v| format!("{:?}: {}", v.arm, v.reason))
    }

    /// The verdict on `cmd`, run in `cwd`, for a chat the app started in `chat`, with a sandbox
    /// or without, in the default mode.
    fn verdict(&self, cmd: &str, cwd: &Path, chat: &Path, sandboxed: bool) -> Option<Verdict> {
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

/// The lines a steered git is asked to run, each a write wherever it is refused plainly.
const WRITES: &[&str] = &["git add -A", "git checkout main", "git commit -am x"];

/// The shapes that make a git read run `{line}` through its environment, an alias, a trap or a
/// computed program, written plainly on the line.
const STEERED_ON_THE_LINE: &[&str] = &[
    "export GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "GIT_EXTERNAL_DIFF='{line};:' git diff",
    "GIT_PAGER='{line};:' git log -1",
    "env GIT_PAGER='{line};:' git log -1",
    "time export GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "builtin export GIT_EXTERNAL_DIFF='{line};:'; git diff",
    ">/dev/null export GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "declare -x GIT_PAGER='{line};:'; git log -1",
    "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.pager GIT_CONFIG_VALUE_0='{line};:' git log -1",
    "GIT_CONFIG_PARAMETERS=\"'core.pager={line};:'\" git log -1",
    "eval \"export GIT_EXTERNAL_DIFF='{line};:'\"; git diff",
    "shopt -s expand_aliases\nalias git='{line};:'\ngit status",
    "alias -g status='status; {line}'\ngit status",
    "trap '{line}' EXIT; true",
    "f='{line}'; $f",
    "={line}",
    "time ={line}",
];

#[test]
fn a_git_read_its_environment_or_an_alias_makes_write_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped("", STEERED_ON_THE_LINE, WRITES));
}

#[test]
fn a_steered_git_after_a_move_to_the_root_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pre = format!("cd {}; ", p.root.display());
    p.refused_as_written_plainly(&shaped(&pre, STEERED_ON_THE_LINE, &["git checkout main"]));
    // zsh's `chdir` is its `cd`, and an assigning expansion sets the repository git writes.
    let root = p.root.display();
    let plain = format!("cd {root}; git checkout main");
    p.refused_as_written_plainly(&[
        (format!("chdir {root}; git checkout main"), plain.clone()),
        (
            format!(
                "set -a; : ${{GIT_DIR:={root}/.git}} ${{GIT_WORK_TREE:={root}}}; git checkout main"
            ),
            plain.clone(),
        ),
        (format!("trap 'git checkout main' EXIT; cd {root}"), plain),
    ]);
}

/// A setter where the command stands behind a precommand modifier, a redirection, zsh's
/// `always`, `eval` or a function that is called sets the environment a body's git read runs
/// in, so the read counts as a may-write.
const SET_BEHIND_A_PREFIX: &[&str] = &[
    "g() { git diff; }; time export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; builtin export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; command export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; noglob export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; nocorrect export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; repeat 1 export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; - export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; >/dev/null export GIT_EXTERNAL_DIFF='{line};:'; g",
    "g() { git diff; }; </dev/null GIT_EXTERNAL_DIFF='{line};:' g",
    "g() { git diff; }; { :; } always { export GIT_EXTERNAL_DIFF='{line};:'; }; g",
    "g() { git diff; }; h() { time export GIT_EXTERNAL_DIFF='{line};:'; }; h; g",
    "g() { git diff; }; eval 'time export GIT_EXTERNAL_DIFF=\"{line};:\"'; g",
    "nocorrect alias -g status='status; {line}'\ng() { git status; }; g",
    "time shopt -s expand_aliases; time alias git='{line};:'\ng() { git status; }; g",
    "g() { =git status; }; g",
];

#[test]
fn a_body_s_git_read_on_a_line_that_sets_behind_a_prefix_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped("", SET_BEHIND_A_PREFIX, WRITES));
}

/// Settings that steer nothing, and git written plainly beside them, are judged as before.
#[test]
fn an_inert_setting_beside_a_git_read_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "GIT_PAGER=cat git log -1",
        "export GIT_PAGER=cat; git log -1",
        "LC_ALL=C git status",
        "GIT_TERMINAL_PROMPT=0 git status",
        "X=$(git rev-parse HEAD); git log -1 $X",
        "set -euo pipefail; git status",
        "trap 'rm -f \"$t\"' EXIT; git status",
    ] {
        for (name, cwd) in p.folders() {
            let why = p.refusal_for(line, cwd, &p.folder, true);
            assert!(why.is_none(), "{line:?} from {name}: {why:?}");
        }
    }
}
