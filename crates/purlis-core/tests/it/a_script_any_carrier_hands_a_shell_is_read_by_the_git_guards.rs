// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A script any carrier hands a shell is read by the git guards** (#9254): one reader
//! (`shellwrap::handed_scripts_in`) names every script a line hands a shell, and every guard that
//! reads such a script as a line of its own asks it. Beyond a shell's `-c`, `eval` and the runners
//! #9244 read, that is what a pipe feeds a shell, what `find` runs, what a process or command
//! substitution prints into one, the `-c` of a shell a variable names, `su -c`, more runner
//! spellings, and a program that runs the command after its own words; read where it runs,
//! after a wrapper's own chdir, and inside a function body. The git writes in each are held as
//! the same write written plainly is, in the verdict a sandboxed chat gets from the project's
//! root, its workspace and a branch folder.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made; and a folder outside the project.
struct Project {
    _dir: tempfile::TempDir,
    _elsewhere: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
    outside: PathBuf,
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
        let elsewhere = tempfile::tempdir().expect("a temporary directory");
        let outside = std::fs::canonicalize(elsewhere.path()).expect("the folder resolves");
        Self {
            _dir: dir,
            _elsewhere: elsewhere,
            root,
            workspace,
            clone,
            folder,
            outside,
        }
    }

    /// The three folders a chat's call is made from.
    fn folders(&self) -> Vec<(&'static str, &Path)> {
        vec![
            ("the root", &self.root),
            ("the workspace", &self.workspace),
            ("the branch folder", &self.folder),
        ]
    }

    /// Those three, the clone and a folder outside the project.
    fn every_folder(&self) -> Vec<(&'static str, &Path)> {
        let mut folders = self.folders();
        folders.push(("the clone", &self.clone));
        folders.push(("a folder outside the project", &self.outside));
        folders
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
        self.refused_as_written_plainly_from(&self.folders(), shaped);
    }

    /// [`Self::refused_as_written_plainly`], from each of `folders`.
    fn refused_as_written_plainly_from(
        &self,
        folders: &[(&'static str, &Path)],
        shaped: &[(String, String)],
    ) {
        let mut missed = Vec::new();
        for (cmd, plain) in shaped {
            let mut held = 0;
            for chat in [&self.workspace, &self.folder] {
                for &(name, cwd) in folders {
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
fn a_git_write_a_pipe_feeds_a_shell_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo \"{line}\" | sh",
        "echo \"{line}\" | bash -s",
        "printf '%s\\n' \"{line}\" | sh -",
        "echo \"{line}\" | . /dev/stdin",
        "echo \"{line}\" | parallel",
    ]));
}

#[test]
fn a_git_write_a_find_runs_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "find . -maxdepth 0 -exec sh -c \"{line}\" \\;",
        "find . -maxdepth 0 -exec sh -c '{line}' sh {} +",
        "find . -maxdepth 0 -exec {line} \\;",
        "find . -maxdepth 0 -execdir {line} \\;",
    ]));
}

#[test]
fn a_git_write_handed_on_after_a_wrappers_own_chdir_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "env -C . sh -c \"{line}\"",
        "env --chdir=. sh -c \"{line}\"",
        "env -C . watch \"{line}\"",
    ]));
}

#[test]
fn a_git_write_handed_on_in_a_function_body_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "f() { sh -c \"{line}\"; }; f",
        "f() { watch \"{line}\"; }; f",
        "function f { eval \"{line}\"; }; f",
    ]));
}

/// A move in a function's body moves the shell only where the line calls the function: a
/// definition that is never called is no move of the line's own, so the git write after it
/// still runs where the line does.
#[test]
fn a_move_in_a_function_body_is_no_move_of_the_lines_own() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut shapes = Vec::new();
    for body in [
        "f() { cd /tmp; }",
        "f() { pushd /tmp; }",
        "f() { popd; }",
        "function f { cd /tmp; }",
        "function f() { cd /tmp; }",
        "f() ( cd /tmp )",
        "f() { cd \"$x\"; }",
        "a() { b() { cd /tmp; }; }",
    ] {
        for join in ["; ", " && ", " || ", " | ", " & ", "\n"] {
            shapes.push(format!("{body}{join}{{line}}"));
        }
    }
    shapes.push("f() { cd /tmp; } 2>/dev/null; {line}".to_owned());
    shapes.push("g() { cd \"$1\" && ls; }; {line}".to_owned());
    shapes.push("f() { cd /tmp; }; sh -c \"{line}\"".to_owned());
    let shapes: Vec<&str> = shapes.iter().map(String::as_str).collect();
    p.refused_as_written_plainly_from(&p.every_folder(), &with_each_write(&shapes));
}

/// Only a NAMED function definition is no move of the line's own. An empty array assignment
/// in front of a move (`a=() cd <dir>`) and zsh's anonymous function (`function { cd <dir>; }`)
/// look like a definition's header but move the shell on the spot: the git write after such a
/// move into a branch folder is held from every folder as the plain move and write are.
#[test]
fn a_move_behind_what_only_looks_like_a_definition_is_the_lines_own() {
    purlis_core::unsteered!();
    let p = Project::new();
    let folder = p.folder.display().to_string();
    let shapes = [
        "a=() cd {folder} && {line}",
        "a+=() cd {folder} && {line}",
        "a=() b=() cd {folder} && {line}",
        "{ a=() cd {folder}; } && {line}",
        "! a=() cd {folder} && {line}",
        "a=() pushd {folder} && {line}",
        "a[0]=() cd {folder} && {line}",
        "a=() cd {folder}; {line}",
        "function { cd {folder}; } && {line}",
        "function { cd {folder}; }; {line}",
        "function () { cd {folder}; } && {line}",
        "function () cd {folder}; {line}",
        "function { cd {folder}; } x y && {line}",
        "function { pushd {folder}; }; {line}",
        "function { cd {folder}; }\n{line}",
        "{ function { cd {folder}; } }; {line}",
        "if true; then function { cd {folder}; }; fi; {line}",
        "function f { :; }; function { cd {folder}; } && {line}",
    ];
    // The writes a branch folder's own guard holds there.
    let shaped: Vec<(String, String)> = shapes
        .iter()
        .flat_map(|shape| {
            ["git add -A", "git commit -m x"].map(|line| {
                (
                    shape.replace("{folder}", &folder).replace("{line}", line),
                    format!("cd {folder} && {line}"),
                )
            })
        })
        .collect();
    p.refused_as_written_plainly_from(&p.every_folder(), &shaped);
}

#[test]
fn a_git_write_in_a_string_a_substitution_prints_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "bash -c \"$(echo {line})\"",
        "bash -c \"`echo {line}`\"",
        "eval $(echo {line})",
        "watch \"$(echo {line})\"",
        "eval \"$(printf '%s' '{line}')\"",
    ]));
}

#[test]
fn a_git_write_handed_to_a_shell_a_variable_names_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "$SHELL -c \"{line}\"",
        "\"$SHELL\" -c \"{line}\"",
        "$(which sh) -c \"{line}\"",
        "S=sh; $S -c \"{line}\"",
    ]));
}

#[test]
fn a_git_write_a_process_substitution_prints_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "sh <(echo \"{line}\")",
        "bash <(printf '%s\\n' \"{line}\")",
        "source <(echo \"{line}\")",
        ". <(echo \"{line}\")",
        "bash < <(echo \"{line}\")",
    ]));
}

#[test]
fn a_git_write_su_or_runuser_hands_a_shell_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "su -c \"{line}\"",
        "su user -c \"{line}\"",
        "runuser -c \"{line}\"",
        "runuser -u user -- sh -c \"{line}\"",
    ]));
}

#[test]
fn a_git_write_in_more_runner_spellings_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "watch -s /tmp \"{line}\"",
        "sem \"{line}\"",
        "env_parallel \"{line}\" ::: 1",
        "parallel sh -c ::: \"{line}\"",
        "parallel :::: /dev/null ::: \"{line}\"",
    ]));
}

/// A program that runs the command after it, or a shell string, without being one of the
/// wrappers every guard reads through.
#[test]
fn a_git_write_behind_a_program_that_runs_a_command_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "chronic sh -c \"{line}\"",
        "strace -f -o /dev/null sh -c \"{line}\"",
        "systemd-run --user sh -c \"{line}\"",
        "nsenter -t 1 sh -c \"{line}\"",
        "chroot / sh -c \"{line}\"",
        "screen -dm sh -c \"{line}\"",
        "tmux new-session -d \"{line}\"",
        "npx -c \"{line}\"",
        "npm exec -c \"{line}\"",
        "at now <<< \"{line}\"",
        "echo \"{line}\" | at now",
    ]));
}

/// What these carriers hand on is read, not refused on sight: a read, or a write in a folder no
/// guard holds, is let through.
#[test]
fn what_is_handed_on_is_read_where_it_runs() {
    purlis_core::unsteered!();
    let p = Project::new();
    let elsewhere = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(elsewhere.path().join(".git")).expect("mkdir");
    let away = std::fs::canonicalize(elsewhere.path()).expect("resolves");
    let away = away.display();
    for cmd in [
        format!("env -C {away} sh -c 'git add -A'"),
        format!("env -C {away} watch 'git add -A'"),
        "echo 'git status' | sh".to_owned(),
        "find . -maxdepth 0 -exec git log -1 \\;".to_owned(),
        "find . -maxdepth 0 -exec sh -c 'git status' \\;".to_owned(),
        "f() { sh -c 'git status'; }; f".to_owned(),
        "$SHELL -c 'git status'".to_owned(),
        "sh <(echo 'git log -1')".to_owned(),
        "bash -c \"$(echo git status)\"".to_owned(),
        "sh -c \"cd $(git rev-parse --show-toplevel) && ls\"".to_owned(),
        "su -c 'git status'".to_owned(),
        "sem 'git status'".to_owned(),
        "chronic sh -c 'git diff'".to_owned(),
        "tmux new-session -d 'git log'".to_owned(),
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

/// What a substitution prints is read when its words are double-quoted too: the quotes are gone
/// from what it prints.
#[test]
fn a_git_write_a_substitution_prints_from_double_quotes_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "bash -c \"$(echo \"{line}\")\"",
        "sh <<< \"$(echo \"{line}\")\"",
        "su -c \"$(echo \"{line}\")\"",
        "chronic sh -c \"$(echo \"{line}\")\"",
        "find . -maxdepth 0 -exec sh -c \"$(echo \"{line}\")\" \\;",
        "bash -c \"$(printf '%s' \"{line}\")\"",
        "bash -c \"$(printf \"{line}\")\"",
        "bash -c \"$(echo \"{line}\" | cat)\"",
        "bash -c \"$(echo true; echo \"{line}\")\"",
    ]));
}

/// Any program with a shell among its words may run that shell's script: the class, not a list
/// of runners.
#[test]
fn a_git_write_handed_to_a_shell_behind_any_program_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "taskset 1 sh -c \"{line}\"",
        "uv run sh -c \"{line}\"",
        "poetry run bash -c \"{line}\"",
        "pnpm exec sh -c \"{line}\"",
        "bundle exec sh -c \"{line}\"",
        "direnv exec . sh -c \"{line}\"",
        "nix develop -c sh -c \"{line}\"",
        "op run -- sh -c \"{line}\"",
        "fakeroot sh -c \"{line}\"",
        "firejail --quiet sh -c \"{line}\"",
        "setpriv --reuid=1 sh -c \"{line}\"",
        "valgrind -q sh -c \"{line}\"",
        "numactl -N 0 sh -c \"{line}\"",
        "dumb-init sh -c \"{line}\"",
        "tini -- sh -c \"{line}\"",
        "gosu user sh -c \"{line}\"",
        "some-new-runner --flag value zsh -c \"{line}\"",
    ]));
}

/// A shell a variable names reads what a pipe or a here-string feeds it as its script.
#[test]
fn a_git_write_fed_to_a_shell_a_variable_names_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&[
        "echo \"{line}\" | $SHELL",
        "$SHELL <<< \"{line}\"",
    ]));
}

/// A script handed on in a folder the shell fills in is read as if it ran in the project: one
/// with a git that writes is refused, one that only reads, or only mentions git, runs.
#[test]
fn a_script_handed_on_in_a_folder_the_shell_fills_in_is_read_for_a_git_that_writes() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&with_each_write(&["env -C \"$d\" sh -c \"{line}\""]));
    for cmd in [
        "env -C \"$d\" sh -c \"git status\"",
        "env -C \"$d\" sh -c \"cat .gitignore\"",
        "env -C \"$d\" sh -c \"ls .github\"",
        "env -C \"$d\" sh -c \"git log -1 && git diff\"",
    ] {
        for (name, cwd) in p.folders() {
            for chat in [&p.workspace, &p.folder] {
                assert_eq!(
                    p.refusal_for(cmd, cwd, chat),
                    None,
                    "{cmd:?} from {name} (chat in {})",
                    chat.display()
                );
            }
        }
    }
}
