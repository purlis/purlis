// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! git run on the forge's own repositories, reading no configuration but what it is given.

use std::path::Path;
use std::process::Command;

/// Where the forge looks for `git`: this process's own `PATH`, as the test that started it has
/// it, so the git a test runs and the forge's are one.
pub(crate) fn path() -> std::ffi::OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

/// What a git run printed, and whether it ended well.
pub(crate) struct Ran {
    pub(crate) ok: bool,
    pub(crate) out: String,
    pub(crate) err: String,
}

/// `git <args>` on the bare repository `git_dir`, objects read from `alternates` too where it is
/// not empty.
pub(crate) fn run(git_dir: &Path, alternates: &str, args: &[&str]) -> Ran {
    let mut git = Command::new("git");
    git.arg("--git-dir")
        .arg(git_dir)
        .args(args)
        .env_clear()
        .env("PATH", path())
        .env("HOME", git_dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid");
    if !alternates.is_empty() {
        git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alternates);
    }
    match purlis_core::forklock::output(&mut git) {
        Ok(out) => Ran {
            ok: out.status.success(),
            out: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(why) => Ran {
            ok: false,
            out: String::new(),
            err: why.to_string(),
        },
    }
}

/// [`run`], that must end well: the forge's own set-up has no failure to report but a panic.
pub(crate) fn must(git_dir: &Path, args: &[&str]) -> String {
    let ran = run(git_dir, "", args);
    assert!(ran.ok, "git {args:?} on {}: {}", git_dir.display(), ran.err);
    ran.out
}
