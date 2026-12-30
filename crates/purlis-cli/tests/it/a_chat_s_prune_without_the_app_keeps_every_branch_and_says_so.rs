// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A prune no app brokers records nothing where it may not, and says so** (R-061, R-156,
//! B-11), through the binary, against a real clone:
//!
//! - a chat's prune with no app to broker it (the process names its chat by `PURLIS_CHAT_ULID`
//!   and no app is above it) removes the finished folders by today's path, keeps every branch,
//!   writes no record and prints "Removed {x}. It cannot be restored: the purlis app is not open.
//!   Its branch `<branch>` is kept." for each;
//! - with no data home at all, the person's prune does the same, with "purlis has no data folder
//!   on this machine";
//! - a chat that hides its identity, so it looks like the person's terminal, is refused under its
//!   sandbox: its prune and its `worktree remove` write their record first and the sandbox
//!   stops that write (`StateUnwritable`), or purlis sees the sandbox hold it first and answers
//!   as for a chat with no app; either way nothing is removed. macOS applies the
//!   profile with Seatbelt, Linux with purlis's own wrap; a macOS process that is itself
//!   sandboxed cannot apply one, so there that half says so and passes, and on CI a skip fails;
//! - such a chat starts no task that waits for disk either (#8208, R-264): no command names Start
//!   anyway, and the sandbox stops its write to the record the waiting tasks are kept in.

#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;

const IDENTITY: [(&str, &str); 6] = [
    ("GIT_AUTHOR_NAME", "Tester"),
    ("GIT_AUTHOR_EMAIL", "t@e.invalid"),
    ("GIT_COMMITTER_NAME", "Tester"),
    ("GIT_COMMITTER_EMAIL", "t@e.invalid"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

/// A project with one workspace, `alpha`, holding one clone, `svc`, and a data home of its own.
struct Project {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    home: PathBuf,
    data: PathBuf,
    clone: PathBuf,
}

impl Project {
    fn new() -> Project {
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let root = base.join("plane");
        let home = base.join("home");
        let data = base.join("data");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(home.join(".gitconfig"), "[commit]\n\tgpgsign = false\n").unwrap();
        let clone = root.join("workspaces/alpha/svc");
        std::fs::create_dir_all(&clone).unwrap();
        std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
        let project = Project {
            _tmp: tmp,
            base,
            root,
            home,
            data,
            clone,
        };
        project.git(&project.clone, &["init", "-q", "-b", "main", "."]);
        std::fs::write(project.clone.join("README.md"), "one\n").unwrap();
        project.git(&project.clone, &["add", "-A"]);
        project.git(&project.clone, &["commit", "-q", "-m", "one"]);
        project
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .envs(IDENTITY)
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The binary, as the person's terminal runs it, its data home `data`.
    fn purlis_with(&self, data: &Path, extra: &[(&str, &str)]) -> Command {
        let mut command = support::purlis();
        command
            .current_dir(&self.root)
            .env_clear()
            .env("CHARTER_ROOT", &self.root)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env("PATH", "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin")
            .env("USER", "tester")
            .env("NO_COLOR", "1")
            .env(purlis_core::datahome::HOME_VAR, data)
            // Fenced to this test's own folder, wherever the temporary folder is.
            .env(purlis_core::fence::VAR, &self.base)
            .envs(IDENTITY)
            .envs(extra.iter().copied());
        command
    }

    /// A finished branch folder `name`, cut through the binary on its base.
    fn cut(&self, name: &str) -> PathBuf {
        let out = self
            .purlis_with(&self.data, &[])
            .args(["wt", "add", "svc", name, "-w", "alpha"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", said(&out));
        self.root.join("workspaces/alpha/.worktrees/svc").join(name)
    }

    fn has_branch(&self, branch: &str) -> bool {
        Command::new("git")
            .args(["rev-parse", "--verify", &format!("refs/heads/{branch}")])
            .current_dir(&self.clone)
            .output()
            .unwrap()
            .status
            .success()
    }

    /// Every `removing` folder under the project and its data home: none means no mark was
    /// written.
    fn marks_written(&self) -> bool {
        fn any(at: &Path) -> bool {
            std::fs::read_dir(at).is_ok_and(|entries| {
                entries.flatten().any(|e| {
                    let path = e.path();
                    e.file_name() == "removing"
                        || (e.file_type().is_ok_and(|t| t.is_dir()) && any(&path))
                })
            })
        }
        any(&self.base)
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_chat_s_prune_without_the_app_keeps_every_branch_and_says_so() {
    const CHAT: (&str, &str) = ("PURLIS_CHAT_ULID", "01K6Z3V9QJ8M4T2W7XB5RC0DEF");
    for (case, sentence) in [
        ("a chat", "the purlis app is not open"),
        ("no data home", "purlis has no data folder on this machine"),
        (
            "a chat with no data home",
            "purlis has no data folder on this machine",
        ),
    ] {
        let p = Project::new();
        let one = p.cut("fix-one");
        let two = p.cut("fix-two");
        let chat: &[(&str, &str)] = if case.starts_with("a chat") {
            &[CHAT]
        } else {
            &[]
        };
        // A data home inside a git work tree is no data home (ADR 0075 §6).
        let inside = p.clone.join("data-home");
        std::fs::create_dir_all(&inside).unwrap();
        let data = if case.contains("no data home") {
            &inside
        } else {
            &p.data
        };
        let out = p
            .purlis_with(data, chat)
            .args(["wt", "prune", "-w", "alpha"])
            .output()
            .unwrap();
        let text = said(&out);
        assert!(out.status.success(), "{case}: {text}");
        assert!(!one.exists() && !two.exists(), "{case}: removed: {text}");
        for branch in ["fix-one", "fix-two"] {
            assert!(p.has_branch(branch), "{case}: {branch} kept: {text}");
            let line = format!(
                "Removed svc · {branch}. It cannot be restored: {sentence}. Its branch \
                 `{branch}` is kept."
            );
            assert!(text.contains(&line), "{case}: {line}\n{text}");
        }
        assert!(!p.marks_written(), "{case}: no record written");
    }
}

/// The profile purlis compiles for a wrapped chat in `p`'s project whose data home is `p`'s:
/// the floor's, which lets a chat write almost anywhere, so it is the app state's own denial
/// that holds it.
fn floor_profile(p: &Project) -> String {
    use purlis_core::sandbox::{self, Machine, Os, seatbelt};
    let data = p.data.display().to_string();
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[(purlis_core::datahome::HOME_VAR, data.as_str())]),
        home: Some(p.home.clone()),
        os: if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        },
    };
    let denied = sandbox::Denied::of(&p.root, &machine);
    seatbelt::floor_profile(&denied.paths, &[], &seatbelt::Own::default(), &[], None)
        .expect("a profile")
}

/// `command` run inside `profile`, or `None` where this process cannot apply one. Its
/// environment is set inside the sandbox by `/usr/bin/env -i`, since the Linux wrap starts only
/// with the environment it builds itself.
fn inside(profile: &str, command: &mut Command) -> Option<Output> {
    let mut words: Vec<std::ffi::OsString> = vec!["-i".into()];
    for (key, value) in command.get_envs() {
        if let Some(value) = value {
            let mut word = key.to_owned();
            word.push("=");
            word.push(value);
            words.push(word);
        }
    }
    words.push(command.get_program().to_owned());
    words.extend(command.get_args().map(ToOwned::to_owned));
    let cwd = command.get_current_dir().map(Path::to_path_buf);
    let out = if cfg!(target_os = "macos") {
        let can = Command::new("/usr/bin/sandbox-exec")
            .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
            .status()
            .is_ok_and(|s| s.success());
        if !can {
            assert!(
                std::env::var_os("CI").is_none(),
                "this process cannot apply a Seatbelt profile on CI"
            );
            eprintln!("skipped: this process is sandboxed, so it cannot apply a profile");
            return None;
        }
        let mut wrapped = Command::new("/usr/bin/sandbox-exec");
        wrapped
            .args(["-p", profile, "/usr/bin/env"])
            .args(&words)
            .env_clear();
        if let Some(cwd) = &cwd {
            wrapped.current_dir(cwd);
        }
        wrapped.output().expect("sandbox-exec runs")
    } else {
        let line = purlis_linux_sandbox::line(
            profile,
            "/usr/bin/env".to_owned(),
            words
                .iter()
                .map(|w| w.to_string_lossy().into_owned())
                .collect(),
        );
        let mut wrapped = support::purlis();
        wrapped
            .args(line)
            .env_clear()
            .envs(purlis_linux_sandbox::carried::carried(std::env::vars_os()));
        if let Some(cwd) = &cwd {
            wrapped.current_dir(cwd);
        }
        wrapped.output().expect("the wrap runs")
    };
    Some(out)
}

#[test]
fn a_chat_that_hides_its_identity_gains_nothing() {
    let p = Project::new();
    let one = p.cut("fix-one");
    let profile = floor_profile(&p);
    for args in [
        &["wt", "prune", "-w", "alpha"][..],
        &["wt", "remove", "svc", "fix-one", "-w", "alpha"][..],
    ] {
        // No chat identity at all: the terminal's path.
        let mut command = p.purlis_with(&p.data, &[]);
        command.args(args);
        let Some(out) = inside(&profile, &mut command) else {
            return;
        };
        let text = said(&out);
        assert!(!out.status.success(), "{args:?}: {text}");
        // Refused before anything moves: by its record, which the sandbox will not let it
        // write (StateUnwritable); or earlier still, where purlis sees the sandbox hold it,
        // as a chat with no app, or as a sandboxed chat's removal (Linux's wrap). It gains
        // nothing whichever refuses it.
        assert!(
            text.contains("purlis could not write its own records: ")
                || text.contains(purlis_core::hookwire::reach::NO_APP_ANSWERED)
                || text.contains("a sandboxed chat does not remove"),
            "{args:?}: {text}"
        );
        assert!(one.is_dir(), "{args:?}: nothing removed");
        assert!(p.has_branch("fix-one"), "{args:?}: no branch touched");
        assert!(
            p.git(&p.clone, &["worktree", "list"]).contains("fix-one"),
            "{args:?}: git's registration in place"
        );
    }
}

#[test]
fn a_chat_that_hides_its_identity_cannot_start_a_waiting_task() {
    let p = Project::new();
    let kept = p.root.join(".charter").join(purlis_core::reopen::IN_STATE);
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    // A record that says a task waits: what a chat would change to start it.
    let record = r#"{"schema":1,"chats":[],"dealt":7,"waiting_for_disk":[{"number":7}]}"#;
    std::fs::write(&kept, record).unwrap();
    let profile = floor_profile(&p);
    for args in [
        &["dispatch", "start-anyway", "7"][..],
        &["dispatch", "start", "7", "--anyway"][..],
        &["task-start-anyway", "7"][..],
        &["task_start_anyway", "7"][..],
    ] {
        let mut command = p.purlis_with(&p.data, &[]);
        command.args(args);
        let Some(out) = inside(&profile, &mut command) else {
            return;
        };
        assert!(!out.status.success(), "{args:?}: {}", said(&out));
    }
    // Nor by hand: its write to that record is stopped.
    let mut by_hand = Command::new("/bin/sh");
    by_hand
        .args(["-c", "printf x > \"$1\"", "sh"])
        .arg(&kept)
        .current_dir(&p.root);
    let Some(out) = inside(&profile, &mut by_hand) else {
        return;
    };
    assert!(
        !out.status.success(),
        "the write was let through: {}",
        said(&out)
    );
    assert_eq!(
        std::fs::read_to_string(&kept).unwrap(),
        record,
        "the tasks that wait are as they were"
    );
    assert!(
        !p.root.join("workspaces/alpha/.worktrees").exists(),
        "nothing was cut"
    );
}
