// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The guards read these lines as a shell does**, in the verdict a sandboxed chat gets from
//! the project's root, its workspace and a branch folder.
//!
//! Each command here is held against the same write written plainly in the same folder.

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

    /// The verdict's refusal of `cmd`, run in `cwd`, for the chat the app started in `chat`,
    /// sandboxed or not, in `mode`.
    fn refusal_for(
        &self,
        cmd: &str,
        cwd: &Path,
        chat: &Path,
        (sandboxed, mode): (bool, &str),
    ) -> Option<String> {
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
                    permission_mode: Some(mode),
                },
            },
            Some(&plane),
        )
        .map(|v| v.reason)
    }

    /// The default mode's refusal, for the chat started in the workspace.
    fn refusal(&self, cmd: &str, cwd: &Path) -> Option<String> {
        self.refusal_for(cmd, cwd, &self.workspace, (true, "default"))
    }

    /// Asserts that each of `shaped`, a write a shell runs, is refused in every folder, for a
    /// chat in the workspace and one in the branch folder, sandboxed in the default mode and
    /// with prompts off and unsandboxed, where the same write written plainly is; and that
    /// there is such a place.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        for (cmd, plain) in shaped {
            let mut held = 0;
            for chat in [&self.workspace, &self.folder] {
                for mode in [
                    (true, "default"),
                    (true, "bypassPermissions"),
                    (false, "default"),
                ] {
                    for (name, cwd) in self.folders() {
                        if self.refusal_for(plain, cwd, chat, mode).is_none() {
                            continue;
                        }
                        held += 1;
                        assert!(
                            self.refusal_for(cmd, cwd, chat, mode).is_some(),
                            "{cmd:?} was let through from {name} (chat in {}, {mode:?}), \
                             where {plain:?} is refused",
                            chat.display()
                        );
                    }
                }
            }
            assert!(held > 0, "{plain:?} is refused nowhere");
        }
    }
}

/// The git writes each line carries.
const WRITES: &[&str] = &["add -A", "push --force origin main", "checkout b"];

/// Each line, with each write, held against `git <write>`.
fn with_each_write(shape: impl Fn(&str) -> String) -> Vec<(String, String)> {
    WRITES
        .iter()
        .map(|words| (shape(&format!("git {words}")), format!("git {words}")))
        .collect()
}

#[test]
fn these_lines_are_read_as_a_shell_does_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    for comment in ["ls # c \\", "# \\", "ls #\\"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{comment}\n{line}\nE\n)\" | bash")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("cat <<'E' | sh\n{comment}\n{line}\nE")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| format!("{comment}\n{line}")));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_two() {
    purlis_core::unsteered!();
    let p = Project::new();
    for end in ["\\", "\\\\\\"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{line} {end}\nE\n)\" | bash")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("cat <<'E' | bash\n{line} {end}\nE")
        }));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_three() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shapes = [
        ("G=git\n{line}", "$G {w}"),
        ("G=git; {line}", "\"$G\" {w}"),
        ("G=git\n{line}", "${G} {w}"),
        ("G=git\n{line}", "env $G {w}"),
        ("G=git\n{line}", "command $G {w}"),
        ("G=git\n{line}", "exec $G {w}"),
        ("G=git\n{line}", "( $G {w} )"),
        ("G=git\n{line}", "x=1 $G {w}"),
        ("G=git\ncat <<'E' > f\nx\nE\n{line}", "$G {w}"),
        ("G=git\necho \"$(cat <<'E'\nx\nE\n)\"\n{line}", "$G {w}"),
        ("G=git\nbash <<E\n{line}\nE", "$G {w}"),
        ("bash <<'E'\nG=git\n{line}\nE", "command $G {w}"),
        ("{line}", "$(echo git) {w}"),
        ("{line}", "\"$(echo git)\" {w}"),
        ("{line}", "`echo git` {w}"),
        ("{line}", "env $(printf git) {w}"),
        ("{line}", "$(echo a b git) {w}"),
        ("ls\n{line}", "$(echo git) {w}"),
        ("cat <<'E' > f\nx\nE\n{line}", "`echo git` {w}"),
        ("bash <<E\n{line}\nE", "$(echo git) {w}"),
    ];
    for (around, form) in shapes {
        p.refused_as_written_plainly(
            &WRITES
                .iter()
                .map(|w| {
                    (
                        around.replace("{line}", &form.replace("{w}", w)),
                        format!("git {w}"),
                    )
                })
                .collect::<Vec<_>>(),
        );
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_four() {
    purlis_core::unsteered!();
    let p = Project::new();
    for odd in ["\"", "(", "$(", "y=$(true", ")"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"`cat <<'E'\n{line}\nE\n{odd}\n`\" | bash")
        }));
    }
    for more in ["x", "a b"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{line}\nE\n)\n{more}\n)\" | sh")
        }));
    }
    for header in ["cat <<-'E' # )", "cat <<'E' #)"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$({header}\n{line}\nE\n)\" |\nbash")
        }));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_five() {
    purlis_core::unsteered!();
    let p = Project::new();
    for after in ["; echo done", " && echo done", ";"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<-'E' # )\n{line}\nE\n)\" |\nbash{after}")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"`cat <<'E'\n{line}\nE\ny=$(true\n`\" | bash{after}")
        }));
    }
}

/// Everyday lines still pass from every folder.
#[test]
fn everyday_lines_still_pass_from_every_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "x=$(cat <<'EOF'\ndon't merge yet \\\n# a note \\\nEOF\n)",
        "MSG=$(cat <<EOF\nit's (now) fixed\n\\$HOME is read once\nEOF\n)\necho \"$MSG\"",
        "node <<'JS'\nconst s = `it's ${1}`;\n// git push \\\nconsole.log(s, 'git');\nJS",
        "cat <<'EOF' > notes.md\n- run $G add -A \\\nEOF",
        "$EDITOR notes.md",
        "\"$PYTHON\" -m pytest -q",
        "ls # a comment \\\necho done",
        "echo \"$(cat <<'E'\nhello\nE\n)\" | wc -l",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(p.refusal(cmd, cwd), None, "{cmd:?} from {name}");
        }
    }
}
