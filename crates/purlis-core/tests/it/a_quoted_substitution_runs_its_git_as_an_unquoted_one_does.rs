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

/// A string handed to a shell in double quotes, its quotes and `$` escaped, is the script the
/// shell runs, and a substitution in double quotes in that script runs as it does on a line of
/// its own (#9265).
#[test]
fn a_git_write_in_a_quoted_substitution_inside_a_handed_string_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "sh -c \"echo \\\"\\$({line})\\\"\"",
        "sh -c \"x=\\\"\\$({line})\\\"\"",
        "bash -c \"echo \\\"\\$({line})\\\"\"",
        "watch \"echo \\\"\\$({line})\\\"\"",
        "sh -c \"echo \\$({line})\"",
        "sh -c \"echo \\`{line}\\`\"",
    ]));
}

/// What the substitution scanner could misread is read as the shell reads it, or, where it
/// cannot tell, refused unread on a line that names git: a backtick's body, a `$((` that is no
/// arithmetic, a `#` a backslash keeps in its word, a shift in arithmetic, a `case` that is a
/// word, a substitution left open, and an unquoted one glued to a quoted word (#9265).
#[test]
fn a_git_write_where_the_scanner_could_misread_the_line_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo `echo \"$({line})\"`",
        "echo `echo \"${x:-$({line})}\"`",
        "echo `echo \"\\`{line}\\`\"`",
        "echo \"$(echo `echo \"$({line})\"`)\"",
        "echo \"$(({line}) ; (true))\"",
        "echo \"$(({line}) | (cat))\"",
        "x=\"$(({line}) && (true))\"",
        "echo \\ # \"$({line})\"",
        "echo \\;# \"$({line})\"",
        "echo \\(# \"$({line})\"",
        "echo a\\\n#\"$({line})\"",
        "echo \"$(echo \\ #; {line})\"",
        "echo $((1<<2))\necho \"$({line})\"",
        "(( x = 1 << 2 ))\necho \"$({line})\"",
        "echo \"$(echo $((1<<2))\n{line})\"",
        "echo \"$(echo $(date) case in x; {line})\"",
        "echo \"$({line}\ncase)\"",
        "echo \"a \\\\\"$({line})",
        "echo \"a\"$({line})",
        "echo 'a'$({line})",
        "echo \"a\"`{line}`",
    ]));
}

/// A substitution that prints git alone, or no word the line spells, is read as what it is:
/// the program it names is judged exactly, and a script it reads from a file or the network is
/// not taken for git because its path names `.git` or `github` (#9265).
#[test]
fn a_substitution_that_names_git_only_in_a_path_or_prints_git_alone_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "sh -c \"$(curl -fsSL https://raw.githubusercontent.com/o/r/main/install.sh)\"",
        "bash -c \"$(cat .github/scripts/setup.sh)\"",
        "eval \"$(cat .git/hooks/env)\"",
        "$(which git) status",
        "\"$(command -v git)\" log -1",
        "$(echo git) log --oneline -3",
        "echo \"# $(git rev-parse HEAD)\"",
        "echo $((1<<2)); git status",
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

/// The compounds that hold a command inside a substitution: a function, a loop, a process
/// substitution, each in an assignment's value or a quoted argument, and a `case` in a quoted
/// one. (A `case` in an unquoted substitution is refused before the arms read it, since where
/// such a substitution ends is not certain.)
const COMPOUNDS_IN_A_SUBSTITUTION: &[&str] = &[
    "x=$(function g { {line}; }; g); echo \"$x\"",
    "x=$(g() { {line}; }; g); echo \"$x\"",
    "echo \"$(case a in a) {line};; esac)\"",
    "x=$(for i in 1; do {line}; done); echo \"$x\"",
    "echo \"$(for i in 1 2; do {line}; done)\"",
    "x=$(while false; do :; done; {line}); echo \"$x\"",
    "x=$(cat <({line})); echo \"$x\"",
];

/// A git read held in a compound other than a function inside a substitution is let through,
/// as the same read held in the same compound outside one is, in every folder and for a chat in the workspace and in
/// a branch folder (O5: a compound inside a substitution was over-refused).
#[test]
fn a_git_read_in_a_compound_inside_a_substitution_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut refused = Vec::new();
    for shape in COMPOUNDS_IN_A_SUBSTITUTION {
        for read in [
            "git status --short",
            "git log -1 --oneline",
            "git show --stat --oneline HEAD",
            "git branch --list",
            "git rev-parse --show-toplevel",
        ] {
            let cmd = shape.replace("{line}", read);
            // A function's body is not read (O5, round 5): a read in one is refused, in
            // `a_git_write_a_function_body_or_a_filled_word_hides_is_held`.
            if cmd.contains("g()") || cmd.contains("function ") {
                continue;
            }
            for chat in [&p.workspace, &p.folder] {
                for (name, cwd) in p.folders() {
                    if let Some(why) = p.refusal_for(&cmd, cwd, chat) {
                        refused.push(format!(
                            "{cmd:?} from {name} (chat in {}): {why}",
                            chat.display()
                        ));
                    }
                }
            }
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// The same compounds holding a git write inside a substitution are held wherever the write
/// written plainly is, a `case` in an assignment's value among them.
#[test]
fn a_git_write_in_a_compound_inside_a_substitution_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(COMPOUNDS_IN_A_SUBSTITUTION));
    p.refused_as_written_plainly(&with_each_write(&[
        "x=$(case a in a) {line};; esac); echo \"$x\"",
    ]));
}

/// A function defined with `name()` inside a substitution is read to its body: its `)` does not
/// close the substitution, so a branch move in the body is held as one written plainly.
#[test]
fn a_branch_move_in_a_function_defined_inside_a_substitution_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let moves = [(
        "echo $(g() { git checkout b; }; g)".to_string(),
        "git checkout b".to_string(),
    )];
    p.refused_as_written_plainly(&moves);
}
