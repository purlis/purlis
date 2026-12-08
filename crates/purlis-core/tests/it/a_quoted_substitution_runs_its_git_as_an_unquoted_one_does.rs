// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A substitution in double quotes runs its commands as an unquoted one does** (#9253): the
//! quotes keep what it prints one word, and nothing else. A git write inside `"$( … )"` or a
//! quoted backtick, as an argument, an assignment's value or a `${…}` default, at any depth of
//! quotes and substitutions, is held as the unquoted substitution is, in the verdict a sandboxed
//! chat gets from the project's root, its workspace and a branch folder.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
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
            folder,
        }
    }

    /// The three folders a chat's call is made from.
    fn folders(&self) -> [(&'static str, &Path); 3] {
        [
            ("the root", &self.root),
            ("the workspace", &self.workspace),
            ("the branch folder", &self.folder),
        ]
    }

    /// The verdict's refusal of `cmd`, run in `cwd`, for the sandboxed chat the app started in
    /// `chat`, in the default mode.
    fn refusal_for(&self, cmd: &str, cwd: &Path, chat: &Path) -> Option<String> {
        let root = self.root.display().to_string();
        let chat = chat.display().to_string();
        let cwd = cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &[],
            session_dir: &chat,
            launched: Launched {
                sandboxed: true,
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

    /// Asserts that each of `shaped`, a write a runner hands a shell, is refused in every
    /// folder, for a chat in the workspace and one in the branch folder, where the same write
    /// written plainly is; and that there is such a place.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        let mut missed = Vec::new();
        for (cmd, plain) in shaped {
            let mut held = 0;
            for chat in [&self.workspace, &self.folder] {
                for (name, cwd) in self.folders() {
                    let Some(why) = self.refusal_for(plain, cwd, chat) else {
                        continue;
                    };
                    held += 1;
                    if self.refusal_for(cmd, cwd, chat).is_none() {
                        missed.push(format!(
                            "{cmd:?} was let through from {name} (chat in {}), where {plain:?} \
                             is refused ({why})",
                            chat.display()
                        ));
                    }
                }
            }
            assert!(held > 0, "{plain:?} is refused nowhere");
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
}

/// The git writes each line carries: a forced push to the default branch, a branch switch and
/// a staging write, each held by its own guard.
const WRITES: &[&str] = &["push --force origin main", "checkout b", "add -A"];

/// Each shape, with each write, held against `git <write>`.
fn with_each_write(shapes: &[&str]) -> Vec<(String, String)> {
    shapes
        .iter()
        .flat_map(|shape| {
            WRITES.iter().map(move |w| {
                let line = format!("git {w}");
                (shape.replace("{line}", &line), line)
            })
        })
        .collect()
}

#[test]
fn a_git_write_in_a_double_quoted_substitution_is_held_as_an_unquoted_one_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo $({line})",
        "echo \"$({line})\"",
        "echo \"a $({line}) b\"",
        "x=$({line})",
        "x=\"$({line})\"",
        "x=\"$({line})\" true",
        "printf '%s\\n' \"$({line})\"",
        "true && echo \"$({line})\"",
        "echo \"`{line}`\"",
        "echo \"${x:-$({line})}\"",
        "echo \"$(echo; {line})\"",
    ]));
}

#[test]
fn a_git_write_a_shell_or_eval_runs_inside_a_double_quoted_substitution_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo $(sh -c \"{line}\")",
        "echo \"$(sh -c \"{line}\")\"",
        "echo \"$(sh -c '{line}')\"",
        "x=$(eval \"{line}\")",
        "x=\"$(eval \"{line}\")\"",
        "x=\"$(eval '{line}')\"",
    ]));
}

#[test]
fn a_git_write_in_nested_quotes_and_substitutions_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo \"$(echo \"$({line})\")\"",
        "echo $(echo \"$({line})\")",
        "echo $(echo $(echo \"$({line})\"))",
        "x=$(echo \"a $({line}) b\")",
        "echo \"$(echo $(echo \"$({line})\"))\"",
        "echo \"$(echo \"`{line}`\")\"",
    ]));
}

/// What the shell does not run is not read as run: a substitution in single quotes, or one
/// whose `$` is escaped, is text, an arithmetic expansion runs no command of its own, and one
/// that only reads git is let through as plainly, `hash-object` among them, which no alias
/// can stand for.
#[test]
fn a_quoted_substitution_that_runs_no_git_write_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "echo '$(git add -A)'",
        "echo \"\\$(git add -A)\"",
        "echo '\"$(git checkout b)\"'",
        "echo \"$(git status)\"",
        "x=\"$(git log -1 --format=%H)\"",
        "echo \"$(git rev-parse --abbrev-ref HEAD)\" \"$(git diff --stat)\"",
        "echo \"$(( $(date +%s) - 5 ))\"",
        "[ \"$(git hash-object a)\" = \"$(git show HEAD:a | git hash-object --stdin)\" ]",
        "[ $(git hash-object a) = $(git show HEAD:a | git hash-object --stdin) ]",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(
                p.refusal_for(cmd, cwd, &p.workspace),
                None,
                "{cmd:?} from {name}"
            );
        }
    }
}

/// A string a shell, `eval` or a runner is handed that a substitution builds is known only when
/// the shell runs it: where what builds it names git, it is refused unread, as a program the
/// shell names is.
#[test]
fn a_string_a_substitution_builds_for_a_shell_to_run_is_held_where_it_may_name_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "$(echo {line})",
        "`echo {line}`",
        "true; $(printf '%s ' {line})",
        "bash -c \"$(echo {line})\"",
        "bash -c \"`echo {line}`\"",
        "eval $(echo {line})",
        "eval \"$(echo {line})\"",
        "eval \"$(printf '%s' '{line}')\"",
        "watch \"$(echo {line})\"",
        "sh -c \"$(printf '%s\\n' '{line}')\"",
    ]));
}

/// …and one built from a command that names no git is read as what it is: a program that sets
/// the shell up, as `eval "$(ssh-agent -s)"` does.
#[test]
fn a_string_a_substitution_builds_from_no_git_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "eval \"$(ssh-agent -s)\"",
        "eval \"$(direnv export bash)\"",
        "bash -c \"$(cat ./setup.sh)\"",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(
                p.refusal_for(cmd, cwd, &p.workspace),
                None,
                "{cmd:?} from {name}"
            );
        }
    }
}
