// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git write that opens a `case` branch is read as the branch's command** (#9267): the
//! shell reads a `case` pattern up to its `)`, and the branch's first command starts after it,
//! on the same line. The segmenter every guard shares read the pattern and the `)` as words of
//! that command, so its program was the pattern. A write there is held as the same write
//! written plainly is, in the verdict a sandboxed chat gets from the project's root, its
//! workspace and a branch folder.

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

    /// Asserts that each of `shaped` is refused in every folder, for a chat in the workspace
    /// and one in the branch folder, where the same write written plainly is; and that there is
    /// such a place.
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

    /// Asserts that each of `shaped` is refused in every folder, for either chat, where its
    /// counterpart is; the counterpart need not be refused anywhere.
    fn refused_where(&self, shaped: &[(String, String)]) {
        let mut missed = Vec::new();
        for (cmd, counterpart) in shaped {
            for chat in [&self.workspace, &self.folder] {
                for (name, cwd) in self.folders() {
                    if self.refusal_for(counterpart, cwd, chat).is_some()
                        && self.refusal_for(cmd, cwd, chat).is_none()
                    {
                        missed.push(format!(
                            "{cmd:?} was let through from {name} (chat in {}), where \
                             {counterpart:?} is refused",
                            chat.display()
                        ));
                    }
                }
            }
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
fn a_git_write_right_after_a_case_pattern_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "case x in x) {line} ;; esac",
        "case x in x) {line}; esac",
        "case x in x ) {line} ;; esac",
        "case x in (x) {line} ;; esac",
        "case x in ( x ) {line} ;; esac",
        "case x in a|b) {line} ;; esac",
        "case x in a | x | b) {line} ;; esac",
        "case x in *) {line} ;; esac",
        "case \"$1\" in\n a) {line} ;;\nesac",
        "case \"$1\"\nin\n a) {line} ;;\nesac",
        "case x in a) true ;; x) {line} ;; esac",
        "case x in a) true ;;\n x) {line} ;;\nesac",
        "case x in a) ;; x) {line} ;; esac",
        "true && case x in x) {line} ;; esac",
        "if true; then case x in x) {line} ;; esac; fi",
        "case x in x) {line}",
    ]));
}

#[test]
fn a_git_write_after_a_case_pattern_in_a_substitution_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo $(case x in x) {line};; esac)",
        "echo $(case x in (x) {line};; esac)",
        "x=$(case x in a|x) {line};; esac)",
        "echo $(case $(echo x) in x) {line};; esac)",
        "echo $(case x in $(echo x)) {line};; esac)",
    ]));
}

/// A double-quoted substitution is read as the guards read one with no `case` in it: the
/// arm's write is held wherever the same write, alone in the quotes, is.
#[test]
fn a_git_write_after_a_case_pattern_in_a_quoted_substitution_is_held_as_one_alone() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shaped: Vec<(String, String)> = WRITES
        .iter()
        .flat_map(|w| {
            let alone = format!("echo \"$(git {w})\"");
            [
                format!("echo \"$(case x in x) git {w};; esac)\""),
                format!("echo \"$(case x in (x) git {w};; esac)\""),
                format!("x=\"$(case x in a|x) git {w};; esac)\""),
            ]
            .into_iter()
            .map(move |cmd| (cmd, alone.clone()))
        })
        .collect();
    p.refused_where(&shaped);
}

#[test]
fn a_git_write_after_a_case_pattern_in_a_handed_string_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "sh -c 'case x in x) {line};; esac'",
        "bash -c \"case x in (x) {line};; esac\"",
        "eval 'case x in x) {line};; esac'",
        "eval \"case x in a|b) {line};; esac\"",
        "watch 'case x in x) {line};; esac'",
    ]));
}

#[test]
fn a_git_write_after_a_nested_case_pattern_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "case x in x) case y in y) {line};; esac;; esac",
        "case x in a) true;; x) case y in (y) {line};; esac;; esac",
        "case x in x) case y in y) true;; esac; {line};; esac",
        "case x in x) case y in y) true;; esac;; z) {line};; esac",
        "echo $(case x in x) echo $(case y in y) {line};; esac);; esac)",
    ]));
}

/// A branch that only reads is let through, and the pattern is never taken for a command.
/// Only where a reader of no `case` lets the line through too: a line in which a `case` was read
/// is judged that way as well, and what it refuses stays refused (#9273 round 2), as base
/// refuses `case "$1" in⏎ a|b) git diff ;;⏎esac`.
#[test]
fn a_case_whose_branches_only_read_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut refused = Vec::new();
    for cmd in [
        "case x in x) git status ;; esac",
        "case x in (x) git log -1 ;; esac",
        "echo \"$(case x in x) git rev-parse HEAD;; esac)\"",
        "case x in rm) echo ;; esac",
    ] {
        for chat in [&p.workspace, &p.folder] {
            for (name, cwd) in p.folders() {
                if let Some(why) = p.refusal_for(cmd, cwd, chat) {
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

/// Each line that leaves a `case` open in a heredoc body, for every program that reads one,
/// with the write on the line after the body.
const OPEN_IN_A_BODY: &[&str] = &[
    "python3 - <<'E'\ncase x in\nE\n{line}",
    "python3 - <<'E'\ncase x\nE\n{line}",
    "python3 - <<'E'\ncase x in a|b\nE\n{line}",
    "node - <<'E'\ncase x in\nE\n{line}",
    "ruby <<'E'\ncase x in\nE\n{line}",
    "perl <<'E'\ncase x in\nE\n{line}",
    "sh <<'E'\ncase x in\nE\n{line}",
    "bash -s <<'E'\ncase x in\nE\n{line}",
    "cat <<'E' | sh\ncase x in\nE\n{line}",
    "cat <<-E\n\tcase x in\n\tE\n{line}",
    "ruby <<'E'\ncase 1\nin Integer\n  puts 1\nend\nE\n{line}",
    "echo hi; python3 - <<'E'\ncase x in\nE\n{line}",
];

/// #9273 round 2: a `case` in a heredoc body is no command, and one left open there hides
/// nothing after the body.
#[test]
fn a_git_write_after_a_heredoc_body_that_opens_a_case_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(OPEN_IN_A_BODY));
}

/// The segmenter itself reads no `case` on a line that holds a heredoc: its segments are those
/// of a reader that knows no `case`.
#[test]
fn no_case_is_read_on_a_line_that_holds_a_heredoc() {
    purlis_core::unsteered!();
    for (cmd, _) in with_each_write(OPEN_IN_A_BODY) {
        assert_eq!(
            purlis_core::shellseg::segment_argv(&cmd),
            purlis_core::shellseg::segment_argv_as_a_reader_of_no_case(&cmd),
            "{cmd:?}"
        );
    }
}

/// #9273 round 2: `esac` ends a `case` only where a pattern list starts. After the list's `(`
/// or a `|` it is a pattern, and the arm's command still runs.
#[test]
fn a_git_write_after_esac_as_a_later_alternative_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shapes = [
        "case x in x|esac) {line};; esac",
        "case x in (x|esac) {line};; esac",
        "case x in x | esac ) {line};; esac",
        "case x in a) :;; x|esac) {line};; esac",
        "sh -c 'case x in x|esac) {line};; esac'",
    ];
    p.refused_as_written_plainly(&with_each_write(&shapes));
    for (cmd, line) in with_each_write(&shapes[..4]) {
        let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
        assert!(
            purlis_core::shellseg::segment_argv(&cmd).contains(&words),
            "{cmd:?}"
        );
    }
}

/// #9273 round 2: a later arm's pattern is a segment of its own, never dropped. The shell
/// expands a pattern it tries (`x` is not `a`), so a write in a substitution there runs.
#[test]
fn a_git_write_in_a_later_pattern_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "case x in a) :;; \"$({line})\") :;; esac",
        "case x in a) :;; \"`{line}`\") :;; esac",
        "case x in a) :;; ${q:-\"$({line})\"}) :;; esac",
    ]));
}
