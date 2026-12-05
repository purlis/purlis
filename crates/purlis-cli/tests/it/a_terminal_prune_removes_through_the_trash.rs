// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's terminal prune removes through the trash, with no app** (A4.2, #8160, R-157,
//! R-622, B-6), through the binary, against a real clone:
//!
//! - **its data home moved** (`$PURLIS_DATA_HOME`, as every test's is): the deleting child
//!   could not find the mark, so no queue starts and each entry is deleted in this process.
//!   The folder goes through the trash all the same, the trash is left empty, and each folder
//!   is said in design §3.6's words;
//! - **its data home the account's own**: the prune hands each entry to the real
//!   `purlis _delete-removed` child and waits for it in the foreground, saying so. The child
//!   finds the data home only as the user database says (B-6), so this half writes in the
//!   account's real data home: it runs on CI, whose accounts are thrown away, or where
//!   `PURLIS_TEST_REAL_DATA_HOME=1` says this account may be written to, and returns early,
//!   saying why, anywhere else. On CI it never skips. It removes only what it made.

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
        project.git(&["init", "-q", "-b", "main", "."]);
        std::fs::write(project.clone.join("README.md"), "one\n").unwrap();
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "one"]);
        project
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.clone)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .envs(IDENTITY)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}: {}", said(&out));
    }

    /// The binary, as the person's terminal runs it: `home` its `$HOME`, `data` its data home
    /// where one is named (none: a fenced build's own, in the project's state), `fence` what it
    /// may act in.
    fn purlis_as(&self, home: &Path, data: Option<&Path>, fence: &str) -> Command {
        let mut command = support::purlis();
        command
            .current_dir(&self.root)
            .env_clear()
            .env("CHARTER_ROOT", &self.root)
            .env("HOME", home)
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env("PATH", "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin")
            .env("USER", "tester")
            .env("NO_COLOR", "1")
            // The machine's store in the test's own tree: with `home` the account's real one,
            // the fence refuses its `~/.config` (it guards the person's store, not the data
            // home the child needs).
            .env(purlis_core::machine::HOME_VAR, self.base.join("config"))
            .env(purlis_core::fence::VAR, fence)
            .envs(IDENTITY);
        if let Some(data) = data {
            command.env(purlis_core::datahome::HOME_VAR, data);
        }
        command
    }

    /// The binary with the test's own data home and home.
    fn purlis(&self) -> Command {
        self.purlis_as(&self.home, Some(&self.data), &self.base.to_string_lossy())
    }

    /// A finished branch folder `name`, cut through the binary on its base.
    fn cut(&self, name: &str) -> PathBuf {
        let out = self
            .purlis()
            .args(["wt", "add", "svc", name, "-w", "alpha"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", said(&out));
        self.root.join("workspaces/alpha/.worktrees/svc").join(name)
    }

    /// Every mark's entry left in the trash places of this project's app state in `data` and
    /// of the project's own state.
    fn trash_entries(&self, data: &Path) -> Vec<PathBuf> {
        let state = purlis_core::appstate::in_data(data, &self.root);
        let project = purlis_core::names::state(&self.root);
        [state.join("trash"), project.join("trash")]
            .iter()
            .flat_map(|trash| std::fs::read_dir(trash).into_iter().flatten().flatten())
            // A mark's entry is a folder; its kept manifest beside it is a file.
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect()
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The design's line for a removal whose branch was kept, its size whatever it is.
fn kept_line(text: &str, piece: &str) -> bool {
    text.lines().any(|line| {
        line.contains(&format!("Removed svc · {piece}"))
            // D24.4's interim words: a shipped build mounts no Repos view yet.
            && line.ends_with(&format!(
                ". Cut it again with `purlis worktree add` on `{piece}`."
            ))
    })
}

#[test]
fn a_terminal_prune_with_its_data_home_moved_deletes_in_this_process() {
    let p = Project::new();
    let one = p.cut("fix-one");
    let out = p
        .purlis()
        .args(["wt", "prune", "--keep-branches", "-w", "alpha"])
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(!one.exists(), "removed: {text}");
    assert!(kept_line(&text, "fix-one"), "{text}");
    assert!(!text.contains("Deleting "), "no child was started: {text}");
    assert!(!text.contains("purlis's trash"), "nothing left: {text}");
    assert_eq!(p.trash_entries(&p.data), Vec::<PathBuf>::new(), "{text}");
}

/// **What this test made in the account's data home, taken away when it ends**, panic or not:
/// the project's app state and its lock, and the data home's folders where they were not there.
struct Made {
    data: PathBuf,
    state: PathBuf,
    created: Vec<PathBuf>,
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.state);
        let _ = std::fs::remove_file(self.state.with_extension("lock"));
        for dir in self.created.iter().rev() {
            // Only where it is empty: what anything else put there stays.
            let _ = std::fs::remove_dir(dir);
        }
        let _ = &self.data;
    }
}

#[test]
fn a_terminal_prune_deletes_through_the_real_child() {
    let on_ci = std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true");
    let asked = std::env::var("PURLIS_TEST_REAL_DATA_HOME").as_deref() == Ok("1");
    if !on_ci && !asked {
        eprintln!(
            "skipped: the deleting child writes in this account's own data home; it runs on CI, \
             or with PURLIS_TEST_REAL_DATA_HOME=1 on an account that may be written to"
        );
        return;
    }
    let Some(data) = purlis_core::sweep::child::os_data_home() else {
        panic!("this account has no home in the user database, so the child finds no data home");
    };
    // `<home>/Library/Application Support/purlis` on macOS, `<home>/.local/share/purlis` on
    // Linux: the `$HOME` that names the same data home to the prune.
    let home = data
        .ancestors()
        .nth(3)
        .expect("a home above it")
        .to_path_buf();
    let p = Project::new();
    let state = purlis_core::appstate::in_data(&data, &p.root);
    // Nothing of this project's is there before it: what it removes is its own.
    assert!(!state.exists(), "{} is there already", state.display());
    let app_state = state.parent().expect("in the data home").to_path_buf();
    let created: Vec<PathBuf> = [data.clone(), app_state]
        .into_iter()
        .filter(|dir| !dir.exists())
        .collect();
    let _made = Made {
        data: data.clone(),
        state: state.clone(),
        created,
    };
    // A finished folder, cut with the account's data home, as the person's terminal would. A
    // fenced build keeps a data home no variable names inside the project's state, so the
    // prune is told the account's own by name; the child is not (its environment is cleared),
    // and finds it only as the user database says (B-6).
    let fence = format!("{}:{}", p.base.display(), data.display());
    let cut = p
        .purlis_as(&home, Some(&data), &fence)
        .args(["wt", "add", "svc", "fix-one", "-w", "alpha"])
        .output()
        .unwrap();
    assert!(cut.status.success(), "{}", said(&cut));
    let one = p.root.join("workspaces/alpha/.worktrees/svc/fix-one");

    let out = p
        .purlis_as(&home, Some(&data), &fence)
        .args(["wt", "prune", "--keep-branches", "-w", "alpha"])
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(!one.exists(), "removed: {text}");
    assert!(kept_line(&text, "fix-one"), "{text}");
    assert!(
        text.contains("Deleting 1 removed folder…"),
        "handed to the child and waited for: {text}"
    );
    assert!(!text.contains("purlis's trash"), "nothing left: {text}");
    assert_eq!(p.trash_entries(&data), Vec::<PathBuf>::new(), "{text}");
}
