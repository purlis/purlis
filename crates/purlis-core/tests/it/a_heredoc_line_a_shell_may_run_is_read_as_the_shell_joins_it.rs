// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A line a heredoc's body may hand a shell is read as that shell joins it**, in the verdict
//! a sandboxed chat gets from the project's root, its workspace and a branch folder.
//!
//! Where a line does not lex, the guards read every line of it a shell may run on its own.
//! A line that ends in a backslash is one with the next, whichever of the two is a body line,
//! names git or holds a `$`: the continuation is joined before a line is chosen. And a program
//! the shell fills in from a variable, in a body a shell may run, may be git.
//!
//! Each command here is held against the same write written plainly in the same folder: the
//! guards bound a heredoc's command to the verdict of its plain command, never weaker.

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
        let folder = workspace.join(".worktrees/purlis/guard-port");
        let record = clone.join(".git/worktrees/guard-port");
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
    /// the workspace, in its default permission mode.
    fn refusal(&self, cmd: &str, cwd: &Path) -> Option<String> {
        let root = self.root.display().to_string();
        let workspace = self.workspace.display().to_string();
        let cwd = cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &[],
            session_dir: &workspace,
            launched: Launched {
                sandboxed: true,
                chat_dir: Some(&workspace),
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
        .map(|v| v.reason)
    }

    /// Asserts that each of `shaped`, a write a shell runs, is refused in every folder where
    /// the same write written plainly is, and that there is such a folder.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        for (cmd, plain) in shaped {
            let mut held = 0;
            for (name, cwd) in self.folders() {
                if self.refusal(plain, cwd).is_none() {
                    continue;
                }
                held += 1;
                assert!(
                    self.refusal(cmd, cwd).is_some(),
                    "{cmd:?} was let through from {name}, where {plain:?} is refused"
                );
            }
            assert!(held > 0, "{plain:?} is refused in no folder");
        }
    }
}

/// The git writes each shape carries.
const WRITES: &[&str] = &["add -A", "commit -m x", "push --force origin main"];

/// A line that is not a body line and does not name git, continued onto from one that does,
/// is read with it: the two are one command to the shell.
#[test]
fn a_git_line_continued_onto_a_line_of_the_command_s_own_is_read_with_it() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shaped: Vec<(String, String)> = WRITES
        .iter()
        .map(|words| {
            (
                format!(
                    "echo \"$(cat <<-'E' # )\na )\ngit \\\n{words}\nE\n)\n)\" | bash\ncat <<'Z'\n)\" | bash\nZ"
                ),
                format!("git {words}"),
            )
        })
        .collect();
    p.refused_as_written_plainly(&shaped);
}

/// A body line a shell may run whose program is a variable may run git: it is read as git
/// could be, as the plain write is, though the whole line lexes.
#[test]
fn a_program_a_variable_fills_in_on_a_body_line_a_shell_may_run_may_be_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shaped: Vec<(String, String)> = ["add -A", "push --force origin main"]
        .iter()
        .map(|words| {
            (
                format!("G=git\necho \"$(cat <<'E'\nx)\n\" ; $G {words} ; \"\nE\n)\""),
                format!("git {words}"),
            )
        })
        .collect();
    p.refused_as_written_plainly(&shaped);
}

/// The everyday lines around these shapes still pass from every folder: prose bodies with
/// apostrophes and parentheses, and a body only another language runs.
#[test]
fn everyday_bodies_still_pass_from_every_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "x=$(cat <<'EOF'\ndon't merge yet\nEOF\n)",
        "MSG=$(cat <<EOF\nit's (now) fixed\nEOF\n)\necho \"$MSG\"",
        "node <<'JS'\nconst s = `it's ${1}`;\nconsole.log(s, 'git');\nJS",
        "python3 - <<'EOF'\n# don't\nprint('git')\nEOF",
        "ruby <<'RB'\nputs \"it's #{1}\" # git\nRB",
        "cat <<'EOF' > notes.md\n- don't (yet) run `git push`\nEOF",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(p.refusal(cmd, cwd), None, "{cmd:?} from {name}");
        }
    }
}
