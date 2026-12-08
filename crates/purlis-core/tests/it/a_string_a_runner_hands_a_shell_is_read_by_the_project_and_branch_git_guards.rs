// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A string a runner hands a shell is read by the project and branch git guards** (#9244): `watch` runs its words
//! through `sh -c` unless told `-x`, `flock -c` and `script -c` run a string, and GNU parallel
//! runs its template (or each `:::` input, with no template) through a shell. The git writes in
//! that string are held as the same write written plainly is, as `eval`'s words are, in the
//! verdict a sandboxed chat gets from the project's root, its workspace and a branch folder.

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
fn a_git_write_in_the_string_watch_hands_sh_c_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "watch {line}",
        "watch \"{line}\"",
        "watch '{line}'",
        "watch -n 5 \"{line}\"",
        "watch -d -- \"{line}\"",
        "watch a=1 d=\"x; {line}\"",
        "watch a=1 d='x; {line}'",
        "watch \"$(cat <<'E'\n{line}\nE\n)\"",
        "watch $(cat <<'E'\n{line}\nE\n)",
    ]));
}

#[test]
fn a_git_write_in_the_string_flock_c_hands_sh_c_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "flock /tmp/l -c \"{line}\"",
        "flock -c '{line}' /tmp/l",
        "flock /tmp/l --command \"echo; {line}\"",
        "flock /tmp/l -c \"a=1 d=x; {line}\"",
        "flock /tmp/l -c \"$(cat <<'E'\n{line}\nE\n)\"",
    ]));
}

#[test]
fn a_git_write_in_the_string_script_c_hands_sh_c_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "script -q -c \"{line}\" /dev/null",
        "script -qc '{line}' /dev/null",
        "script --command \"echo; {line}\" /dev/null",
        "script -q -c \"a=1 d=x; {line}\" /dev/null",
        "script -q -c \"$(cat <<'E'\n{line}\nE\n)\" /dev/null",
    ]));
}

#[test]
fn a_git_write_in_the_template_or_inputs_parallel_hands_a_shell_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "parallel \"{line}\" ::: 1",
        "parallel '{line}; echo {}' ::: 1",
        "parallel a=1 d=\"x; {line}\" ::: 1",
        "parallel \"$(cat <<'E'\n{line}\nE\n)\" ::: 1",
        "parallel ::: \"{line}\"",
        "parallel ::: \"echo\" \"{line}\"",
    ]));
}

/// The arms that missed a runner's string missed a shell's `-c` script and `eval`'s words too:
/// each is read the same way, as a line of its own from where the segment runs.
#[test]
fn a_git_write_in_a_shells_string_or_evals_words_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "bash -c \"{line}\"",
        "sh -c 'echo; {line}'",
        "zsh -c \"{line}\"",
        "eval \"{line}\"",
        "eval '{line}'",
        "bash <<< \"{line}\"",
        "true && sh -c \"{line}\"",
        "sh -c \"sh -c '{line}'\"",
    ]));
}

/// `eval` takes a leading `--` as the end of its options (#9236), so the words after it are the
/// script it runs, and the new reader reads them as a line of their own.
#[test]
fn a_git_write_in_evals_words_after_a_double_dash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "eval -- \"{line}\"",
        "eval -- '{line}'",
    ]));
}

/// A string read in place runs where the walk has reached: a move before it is followed, and a
/// write it names in a folder no guard holds is let through.
#[test]
fn a_string_is_read_from_where_the_shell_has_moved() {
    purlis_core::unsteered!();
    let p = Project::new();
    let elsewhere = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(elsewhere.path().join(".git")).expect("mkdir");
    let away = std::fs::canonicalize(elsewhere.path()).expect("resolves");
    for cmd in [
        format!("cd {} && watch \"git add -A\"", away.display()),
        format!("cd {} && sh -c 'git add -A'", away.display()),
        "watch \"git status\"".to_owned(),
        "flock /tmp/l -c 'git log -1'".to_owned(),
        "parallel 'git show {}' ::: HEAD".to_owned(),
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(
                p.refusal_for(&cmd, cwd, &p.workspace),
                None,
                "{cmd:?} from {name}"
            );
        }
    }
}
