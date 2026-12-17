// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`secret exec` runs a command written after its vault with no `--` before it** (#9599):
//! the CLI takes the first word that is none of its options as the command. So the gate refuses
//! a git write and a forge merge behind a `secret exec` with no `--` wherever it refuses them
//! with one, and wherever it refuses them written plainly. Each verdict is asked of a chat in
//! the workspace and one in a branch folder, sandboxed and not, in the default mode and with
//! prompts off, from the project's root, its workspace, the clone and the branch folder.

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
        Self {
            _dir: dir,
            root,
            workspace,
            clone,
            folder,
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
            forges: &[],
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

/// The `secret exec` fronts a command is written after, with no `--` and with one.
const FRONTS: &[&str] = &[
    "purlis secret exec devops",
    "charter secret exec devops",
    "purlis secret exec devops --env A=k --stream",
    "purlis secret exec --env=A=k devops",
    "purlis persona secret exec",
    "charter persona secret exec --persona ops --exec",
    "nice purlis secret exec devops",
    "env A=1 purlis secret exec devops",
    "timeout 5 purlis secret exec devops",
];

/// Each line behind each front with no `--`, held against the same line written plainly and
/// behind the same front with a `--`.
fn behind(
    fronts: &[&str],
    lines: &[&str],
    plain: impl Fn(&str) -> String,
) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for front in fronts {
        for line in lines {
            let bare = format!("{front} {line}");
            pairs.push((bare.clone(), plain(line)));
            pairs.push((bare, format!("{front} -- {line}")));
        }
    }
    pairs
}

const GIT_WRITES: &[&str] = &[
    "git add -A",
    "git commit -am x",
    "git push --force origin main",
    "git stash",
    "git checkout main",
    "git reset --hard HEAD~1",
];

#[test]
fn a_git_write_behind_a_secret_exec_with_no_dashes_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&behind(FRONTS, GIT_WRITES, str::to_owned));
}

#[test]
fn a_git_write_xargs_hands_a_secret_exec_with_no_dashes_is_held_as_xargs_handing_it_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    let fronts = [
        "xargs purlis secret exec devops",
        "xargs -0 purlis persona secret exec",
    ];
    p.refused_where(&behind(&fronts, GIT_WRITES, |line| format!("xargs {line}")));
}

#[test]
fn a_merge_in_a_shell_string_behind_a_secret_exec_with_no_dashes_is_refused_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let lines = [
        "bash -c 'gh pr merge 5'",
        "sh -c \"gh pr merge 5 --squash\"",
    ];
    p.refused_where(&behind(FRONTS, &lines, str::to_owned));
}

/// A `secret exec` that names no command runs nothing, and the gate lets it through wherever
/// the plain CLI call is.
#[test]
fn a_secret_exec_with_no_command_is_no_refusal() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "purlis secret exec",
        "purlis secret exec devops",
        "purlis secret exec devops --env A=k --stream",
        "charter persona secret exec --persona ops",
        "nice purlis secret exec devops",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line}");
        }
    }
}

/// `secret exec` fronts with a plain word placed before a `--`. The CLI peels off everything
/// after the line's FIRST `--` before its parser runs, and runs that in place of whatever the
/// parser took as the command (`split_exec`), so the plain word before the `--` never runs.
const FRONTS_WITH_A_WORD: &[&str] = &[
    "purlis secret exec devops ls",
    "charter secret exec devops ls",
    "purlis secret exec devops --env A=k ls",
    "purlis secret exec --env=A=k devops echo hi",
    "purlis persona secret exec ls",
    "purlis persona secret exec --persona ops ls",
    "nice purlis secret exec devops ls",
    "purlis secret exec devops true --",
];

/// Each line after `-- ` behind each front, held against the same line written plainly and
/// behind a `secret exec` whose `--` comes straight after its vault.
fn after_the_first_dashes(
    fronts: &[&str],
    lines: &[&str],
    plain: impl Fn(&str) -> String,
) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for front in fronts {
        for line in lines {
            let written = format!("{front} -- {line}");
            pairs.push((written.clone(), plain(line)));
            pairs.push((written, format!("purlis secret exec devops -- {line}")));
        }
    }
    pairs
}

#[test]
fn a_git_write_after_a_secret_execs_first_dashes_is_held_whatever_word_came_before_them() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&after_the_first_dashes(
        FRONTS_WITH_A_WORD,
        GIT_WRITES,
        str::to_owned,
    ));
}

#[test]
fn a_forge_merge_or_release_after_a_secret_execs_first_dashes_is_refused_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let lines = [
        "gh pr merge 5",
        "sh -c 'gh pr merge 5'",
        "gh release create v1",
    ];
    p.refused_where(&after_the_first_dashes(
        FRONTS_WITH_A_WORD,
        &lines,
        str::to_owned,
    ));
}

#[test]
fn a_heredoc_shell_after_a_secret_execs_first_dashes_is_read_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let script = "bash <<'EOF'\ngit add -A\nEOF";
    p.refused_where(&after_the_first_dashes(
        &[
            "purlis secret exec devops ls",
            "nice purlis secret exec devops ls",
        ],
        &[script],
        str::to_owned,
    ));
}

#[test]
fn a_git_write_xargs_hands_a_secret_exec_after_its_first_dashes_is_held_as_xargs_handing_it_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&after_the_first_dashes(
        &["xargs purlis secret exec devops ls"],
        GIT_WRITES,
        |line| format!("xargs {line}"),
    ));
}

/// A git write before the first `--` is no command the CLI runs: what follows the `--` is.
#[test]
fn a_git_write_before_a_secret_execs_first_dashes_is_no_refusal() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "purlis secret exec devops git add -A -- ls",
        "purlis secret exec devops git push origin --tags -- ls",
        "charter persona secret exec git add -A -- ls",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line}");
        }
    }
}

/// `xargs` appends its input to the command it runs, so a `secret exec` that names no command
/// runs what the input says, `--` or not: it is read as `xargs env` is, a command `xargs` builds
/// from its input.
#[test]
fn a_secret_exec_with_no_command_behind_xargs_is_held_as_xargs_env_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for input in ["gh pr merge 5", "git add -A"] {
        for runner in ["xargs", "parallel"] {
            for front in [
                "purlis secret exec devops --",
                "purlis secret exec devops",
                "purlis persona secret exec --",
                "purlis persona secret exec",
                "purlis secret exec",
                "nice purlis secret exec devops --env A=k",
            ] {
                pairs.push((
                    format!("echo '{input}' | {runner} {front}"),
                    format!("echo '{input}' | {runner} env"),
                ));
            }
        }
    }
    p.refused_where(&pairs);
}

/// A substitution in the vault slot whose output holds the `--`: the CLI runs what follows it,
/// and the guard reads the separator wherever it falls among the words.
#[test]
fn a_substitution_in_the_vault_slot_that_prints_the_dashes_is_read_through_them() {
    purlis_core::unsteered!();
    let p = Project::new();
    let line = "purlis secret exec $(echo v -- git add -A)".to_owned();
    p.refused_where(&[
        (line.clone(), "git add -A".to_owned()),
        (line, "purlis secret exec v -- git add -A".to_owned()),
    ]);
}

/// `xargs` appends its input to a `secret exec` whose command was placed with no `--`, and the
/// CLI runs what follows the first `--` it is then handed: a separator the input brings makes
/// the input the command. It is read as `xargs env` is, a command `xargs` builds from its input
/// (#9636).
#[test]
fn a_separator_xargs_hands_a_secret_exec_placed_without_one_is_held_as_xargs_env_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for input in ["gh pr merge 5", "git add -A"] {
        for runner in ["xargs", "parallel"] {
            for front in [
                "purlis secret exec devops ls",
                "charter secret exec devops echo hi",
                "purlis secret exec devops --env A=k ls",
                "purlis persona secret exec ls",
                "nice purlis secret exec devops ls",
            ] {
                pairs.push((
                    format!("echo '-- {input}' | {runner} {front}"),
                    format!("echo '{input}' | {runner} env"),
                ));
            }
        }
    }
    p.refused_where(&pairs);
}

/// A first word the shell may expand to nothing, behind a `secret exec`, leaves the next word
/// the program, as it does behind `nice` (#9636).
#[test]
fn a_word_that_may_expand_to_nothing_behind_a_secret_exec_is_read_as_behind_nice() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for front in [
        "purlis secret exec devops --",
        "purlis secret exec devops",
        "charter secret exec devops --env A=k",
        "purlis secret exec devops ls --",
    ] {
        // Each such line is read once per way its words may fill in, so each word goes with
        // one write: that keeps the test inside CI's five minutes.
        for (word, write) in [
            ("$E", "git add -A"),
            ("${E}", "git push --force origin main"),
        ] {
            pairs.push((
                format!("{front} {word} {write}"),
                format!("nice {word} {write}"),
            ));
        }
    }
    p.refused_where(&pairs);
}

/// A word the shell fills in, after a `secret exec`'s command word, may be the `--` the CLI
/// runs what follows: a variable, a brace, a quoted substitution (#9636).
#[test]
fn a_shell_filled_separator_after_a_secret_execs_command_word_is_read_as_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for front in [
        "purlis secret exec devops ls",
        "charter secret exec devops --env A=k echo hi",
        "purlis persona secret exec ls",
        "nice purlis secret exec devops ls",
    ] {
        for word in [
            "$D",
            "\"$D\"",
            "${D}",
            "-$D",
            "-$E-",
            "-${E}-",
            "\"$(echo --)\"",
            "\"`echo --`\"",
            "{x,--}",
        ] {
            for write in [
                "git add -A",
                "git push --force origin main",
                "git reset --hard HEAD~1",
            ] {
                pairs.push((format!("{front} {word} {write}"), (*write).to_owned()));
            }
        }
    }
    for line in [
        "purlis secret exec devops ls {--,git,add,-A}",
        "purlis secret exec devops ls $D git add -A -- ls",
    ] {
        pairs.push((line.to_owned(), "git add -A".to_owned()));
    }
    p.refused_where(&pairs);
}

/// A word that holds an expansion beside text other than dashes is never the separator.
#[test]
fn a_filled_word_with_other_text_behind_a_secret_exec_is_no_separator() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "purlis secret exec devops curl -H \"Authorization: Bearer $T\" https://x",
        "purlis secret exec devops ls a$D git add -A",
        "purlis secret exec devops echo \"x-$D\" git add -A",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line}");
        }
    }
}

/// Whether the gate refuses `cmd` or the merge hold takes it, in a chat the app started:
/// attended and not, in the default mode and with prompts off, from the branch folder.
fn in_an_app_started_chat(p: &Project, cmd: &str) -> Vec<bool> {
    use purlis_core::dispatchunattended::Attendance;
    let root = p.root.display().to_string();
    let chat = p.workspace.display().to_string();
    let cwd = p.folder.display().to_string();
    let state = p.root.join(".charter");
    let held = purlis_core::mergehold::held(cmd).is_some();
    let mut refused_or_held = Vec::new();
    for fact in [Attendance::Attended, Attendance::Unattended] {
        let ask = move || fact;
        for mode in ["default", "bypassPermissions"] {
            let plane = Plane {
                root: &root,
                forges: &[],
                session_dir: &chat,
                launched: Launched {
                    sandboxed: true,
                    chat_dir: Some(&chat),
                    attendance: Some(toolgate::Attending(&ask)),
                },
            };
            let refused = toolgate::verdict(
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
            .is_some();
            refused_or_held.push(refused || held);
        }
    }
    refused_or_held
}

/// Set on the child [`the_merge_tests_run_with_a_stand_in_cli_on_path`] starts.
const STAND_IN_CLI: &str = "SECRET_EXEC_MERGE_TESTS_STAND_IN_CLI";

/// The floor reads the CLI's words only where `PATH` finds the CLI, and a CI runner has none,
/// where every merge below is unread whether the merge hold reads the filled `--` or not
/// (#9636 round 3). So the merge tests run in a child with a stand-in named like the CLI first
/// on a `PATH` that holds nothing else of this machine's.
#[cfg(unix)]
#[test]
fn the_merge_tests_run_with_a_stand_in_cli_on_path() {
    purlis_core::unsteered!();
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("a temporary directory");
    let bin = std::fs::canonicalize(dir.path()).expect("the folder resolves");
    for name in ["purlis", "charter"] {
        let stand_in = bin.join(name);
        std::fs::write(&stand_in, "#!/bin/sh\nexit 0\n").expect("write the stand-in");
        std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755))
            .expect("make the stand-in runnable");
    }
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let here = "a_command_secret_exec_runs_without_dashes_is_read_as_its_program";
    purlis_core::testrun::rerun(
        &[
            &format!("{here}::a_merge_behind_a_shell_filled_separator_is_held_as_written_plainly"),
            &format!(
                "{here}::a_merge_behind_a_shell_filled_separator_in_a_shell_string_is_held_as_written_plainly"
            ),
        ],
        &[
            ("PATH", std::ffi::OsStr::new(&path)),
            (STAND_IN_CLI, bin.as_os_str()),
        ],
    );
}

/// Whether this is the child [`the_merge_tests_run_with_a_stand_in_cli_on_path`] started, with
/// its stand-in the CLI `PATH` finds.
fn with_the_stand_in_on_path() -> bool {
    let Some(bin) = std::env::var_os(STAND_IN_CLI) else {
        return false;
    };
    let found = std::env::split_paths(&std::env::var_os("PATH").expect("PATH is set"))
        .find(|dir| dir.join("purlis").is_file());
    assert_eq!(
        found.as_deref(),
        Some(Path::new(&bin)),
        "the stand-in is first"
    );
    true
}

/// A merge behind a word the shell may fill in as a `secret exec`'s `--` is held as the merge
/// written plainly is, so a chat the app started is refused it, or asks for it, as it is the
/// merge itself (#9636, round 2). Run by [`the_merge_tests_run_with_a_stand_in_cli_on_path`].
#[test]
fn a_merge_behind_a_shell_filled_separator_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    if !with_the_stand_in_on_path() {
        return;
    }
    let p = Project::new();
    let mut missed = Vec::new();
    for word in ["$D", "\"$D\"", "{x,--}", "\"$(echo --)\""] {
        for merge in [
            "gh pr merge 5",
            "gh pr merge 5 --auto",
            "glab mr merge 5",
            "purlis change land",
            "gh api -X PUT repos/o/r/pulls/5/merge",
        ] {
            let line = format!("purlis secret exec devops ls {word} {merge}");
            let plain = purlis_core::mergehold::held(merge);
            assert!(plain.is_some(), "{merge:?} is held");
            let held = purlis_core::mergehold::held(&line);
            if held != plain {
                missed.push(format!(
                    "{line:?} is held as {held:?}, where {merge:?} is held as {plain:?}"
                ));
            }
            let cells = in_an_app_started_chat(&p, &line);
            if cells.iter().any(|refused_or_held| !refused_or_held) {
                missed.push(format!("{line:?} in a chat the app started: {cells:?}"));
            }
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// The `secret exec` verb spelled with a quote or an escape is the verb the shell runs, and a
/// word that may be the `--` after it is read as one (#9636, round 2).
#[test]
fn a_shell_filled_separator_behind_a_quoted_or_escaped_verb_is_read_as_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for front in [
        "purlis secret ex''ec devops ls",
        "purlis secret ex\"ec\" devops ls",
        "purlis secret e\\xec devops ls",
    ] {
        for word in ["$D", "{x,--}"] {
            pairs.push((
                format!("{front} {word} git add -A"),
                "git add -A".to_owned(),
            ));
        }
    }
    p.refused_where(&pairs);
}

/// A glob may match a file named `--`, which the shell then hands the CLI as its separator
/// (#9636, round 2).
#[test]
fn a_glob_after_a_secret_execs_command_word_is_read_as_a_separator() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for word in ["-?", "??", "*", "[-][-]", "-*"] {
        pairs.push((
            format!("purlis secret exec devops ls {word} git add -A"),
            "git add -A".to_owned(),
        ));
    }
    pairs.push((
        ": > ./--; purlis secret exec devops ls * git add -A".to_owned(),
        "git add -A".to_owned(),
    ));
    p.refused_where(&pairs);
}

/// A `secret exec` with a word that may be its `--`, in a text the line hands a shell to run
/// (a `-c` string, `eval`, a here-string, `watch`) or in a substitution in double quotes, is
/// read there as it is on the line itself (#9636, round 2).
#[test]
fn a_shell_filled_separator_in_a_text_handed_to_a_shell_is_read_as_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    let inner = "purlis secret exec devops ls $D git add -A";
    let escaped = "purlis secret exec devops ls \\$D git add -A";
    let braced = "purlis secret exec devops ls {x,--} git add -A";
    let lines = [
        format!("bash -c '{inner}'"),
        format!("bash -c \"{escaped}\""),
        format!("D=-- sh -c '{inner}'"),
        format!("sh -c \"{braced}\""),
        format!("timeout 5 sh -c '{inner}'"),
        format!("eval '{inner}'"),
        format!("eval \"{escaped}\""),
        format!("bash <<< '{inner}'"),
        format!("watch '{inner}'"),
        format!("echo \"$({inner})\""),
        format!("x=\"$({inner})\""),
        format!("echo \"a $({braced}) b\""),
    ];
    let pairs: Vec<(String, String)> = lines
        .iter()
        .map(|line| (line.clone(), "git add -A".to_owned()))
        .collect();
    p.refused_where(&pairs);
}

/// A merge in such a text is held as the merge written plainly in the same text is: as one
/// that names no request purlis can ask about (#9636, rounds 2 and 3). Run by
/// [`the_merge_tests_run_with_a_stand_in_cli_on_path`].
#[test]
fn a_merge_behind_a_shell_filled_separator_in_a_shell_string_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    if !with_the_stand_in_on_path() {
        return;
    }
    let mut missed = Vec::new();
    for (line, plain) in [
        (
            "bash -c 'purlis secret exec devops ls $D gh pr merge 5'",
            "bash -c 'gh pr merge 5'",
        ),
        (
            "sh -c \"purlis secret exec devops ls {x,--} gh pr merge 5\"",
            "sh -c \"gh pr merge 5\"",
        ),
        (
            "watch 'purlis secret exec devops ls $D gh pr merge 5'",
            "watch 'gh pr merge 5'",
        ),
        (
            "bash <<< 'purlis secret exec devops ls $D gh pr merge 5'",
            "bash <<< 'gh pr merge 5'",
        ),
        (
            "echo \"$(purlis secret exec devops ls {x,--} gh pr merge 5)\"",
            "echo \"$(gh pr merge 5)\"",
        ),
        (
            "x=\"$(purlis secret exec devops ls $D gh pr merge 5)\"",
            "x=\"$(gh pr merge 5)\"",
        ),
    ] {
        let plain_held = purlis_core::mergehold::held(plain);
        assert!(plain_held.is_some(), "{plain:?} is held");
        let held = purlis_core::mergehold::held(line);
        if held != plain_held {
            missed.push(format!(
                "{line:?} is held as {held:?}, where {plain:?} is held as {plain_held:?}"
            ));
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// The spellings of `--` that the shell hands a program as `--` (#9663).
const QUOTED_DASHES: &[&str] = &["'--'", "\"--\"", "\\--", "-''-"];

/// A text a heredoc in a substitution hands the runner in front of it, which runs it.
const HANDED_A_GIT_WRITE: &str = "\"$(cat <<'EOF'\ngit add -A\nEOF\n)\"";

/// **A `--` the shell unquotes is the CLI's `--`** (#9663): `secret exec` runs what follows
/// it, so a runner there runs the text a heredoc hands it, as it does after a `--` written
/// plainly, and not the word before it.
#[test]
fn a_runner_after_a_secret_execs_quoted_dashes_is_held_as_after_dashes_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for front in [
        "purlis secret exec devops ls",
        "purlis persona secret exec --persona ops echo hi",
    ] {
        for dashes in QUOTED_DASHES {
            for runner in ["watch", "su -c", "ssh h", "script -c"] {
                pairs.push((
                    format!("{front} {dashes} {runner} {HANDED_A_GIT_WRITE}"),
                    format!("{front} -- {runner} {HANDED_A_GIT_WRITE}"),
                ));
            }
        }
    }
    p.refused_where(&pairs);
}

/// **A verb word the shell unquotes is the CLI's verb** (#9663): `'secret' exec` and
/// `ex''ec` reach the CLI as `secret exec`.
#[test]
fn a_secret_exec_whose_verb_is_quoted_is_held_as_the_verb_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pairs: Vec<(String, String)> = [
        "purlis 'secret' exec devops",
        "purlis \"secret\" ex''ec devops",
        "purlis 'persona' secret exec --persona ops",
        "purlis persona secret e\\xec",
    ]
    .iter()
    .map(|front| {
        (
            format!("{front} -- watch {HANDED_A_GIT_WRITE}"),
            format!("purlis secret exec devops -- watch {HANDED_A_GIT_WRITE}"),
        )
    })
    .collect();
    p.refused_where(&pairs);
}

/// **An option whose value is `--`, with no `secret exec` in front**: a quoted `--` is read as
/// the `--` written plainly, whatever the runner makes of it as its option's value (#9663).
#[test]
fn a_shell_after_an_options_quoted_dashes_value_is_held_as_after_dashes_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for runner in ["watch -n", "nice -n", "timeout", "parallel -j"] {
        for dashes in QUOTED_DASHES {
            pairs.push((
                format!("{runner} {dashes} sh -c {HANDED_A_GIT_WRITE}"),
                format!("{runner} -- sh -c {HANDED_A_GIT_WRITE}"),
            ));
        }
    }
    p.refused_where(&pairs);
}

/// `secret exec`'s options spelled with quotes or a backslash, each with the option written
/// plainly: the shell hands the CLI the bare option (#9663).
const QUOTED_OPTIONS: &[(&str, &str, &str)] = &[
    ("purlis secret exec devops", r"-\-env A=b", "--env A=b"),
    ("purlis secret exec devops", "--en''v A=b", "--env A=b"),
    ("purlis secret exec devops", r#"-"-env" A=b"#, "--env A=b"),
    ("purlis secret exec devops", "--env'' A=b", "--env A=b"),
    ("purlis secret exec devops", "--en''v=A=b", "--env=A=b"),
    ("purlis secret exec devops", "-''-env=A=b", "--env=A=b"),
    ("purlis secret exec devops", r"--str\eam", "--stream"),
    ("purlis secret exec devops", r"--e\xec", "--exec"),
    ("purlis secret exec devops", r"--f\ile A=b", "--file A=b"),
    ("purlis secret exec devops", "--dot''env x", "--dotenv x"),
    ("purlis secret exec devops", "--argv''0 x", "--argv0 x"),
    ("purlis secret exec devops", r"-\h", "-h"),
    (
        "purlis persona secret exec",
        r"--pers\ona ops",
        "--persona ops",
    ),
    (
        "purlis persona secret exec",
        "-''-persona ops",
        "--persona ops",
    ),
    (
        "purlis persona secret exec",
        "--persona''=ops",
        "--persona=ops",
    ),
    (
        "purlis persona secret exec",
        "--persona ops --en''v A=b",
        "--persona ops --env A=b",
    ),
];

/// **An option of `secret exec` the shell unquotes is the CLI's option** (#9663): the runner
/// after it, and its value, runs the text a heredoc hands it, as after the option written
/// plainly.
#[test]
fn a_runner_after_a_secret_execs_quoted_option_is_held_as_after_the_option_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for (front, quoted, plain) in QUOTED_OPTIONS {
        for runner in ["watch", "su -c", "ssh h", "script -c"] {
            pairs.push((
                format!("{front} {quoted} {runner} {HANDED_A_GIT_WRITE}"),
                format!("{front} {plain} {runner} {HANDED_A_GIT_WRITE}"),
            ));
        }
    }
    p.refused_where(&pairs);
}

/// A wrapper's option that takes a value, spelled with quotes or a backslash, and written
/// plainly.
const QUOTED_WRAPPER_OPTIONS: &[(&str, &str)] = &[
    (r#"sudo -"u" root"#, "sudo -u root"),
    (r"sudo -\u root", "sudo -u root"),
    ("sudo -''u root", "sudo -u root"),
    (r#"nice -"n" 5"#, "nice -n 5"),
    (r"nice -\n 5", "nice -n 5"),
    (r#"timeout -"s" KILL 5"#, "timeout -s KILL 5"),
    (r"timeout -\s KILL 5", "timeout -s KILL 5"),
    (r#"env -"u" X"#, "env -u X"),
    (r"env -\u X", "env -u X"),
    (r#"stdbuf -"o" L"#, "stdbuf -o L"),
    (r"flock -\w 5 f", "flock -w 5 f"),
    (r#"exec -"a" x"#, "exec -a x"),
];

/// **A wrapper's option the shell unquotes takes its value as written plainly** (#9663): the
/// runner after the value runs the text a heredoc hands it, and the value is not taken for
/// the program. Alone, and behind a `secret exec`'s `--`.
#[test]
fn a_runner_after_a_wrappers_quoted_option_is_held_as_after_the_option_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for front in ["", "purlis secret exec devops -- "] {
        for (quoted, plain) in QUOTED_WRAPPER_OPTIONS {
            for runner in ["watch", "su -c", "ssh h"] {
                pairs.push((
                    format!("{front}{quoted} {runner} {HANDED_A_GIT_WRITE}"),
                    format!("{front}{plain} {runner} {HANDED_A_GIT_WRITE}"),
                ));
            }
        }
    }
    p.refused_where(&pairs);
}
