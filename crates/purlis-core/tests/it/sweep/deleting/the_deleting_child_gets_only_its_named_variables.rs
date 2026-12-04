// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-618: the child is passed only `PATH=/usr/bin:/bin:/usr/sbin:/sbin` and `LC_ALL=C`** on
//! macOS and Linux: the variables set on its command are exactly those, and a parent with
//! `GIT_DIR`, `GIT_INDEX_FILE`, `DYLD_INSERT_LIBRARIES`, `LD_PRELOAD` and a `PATH` of its own
//! planted passes none of them. The parent is this test binary run again with those planted
//! (`testrun::rerun`), whose child prints its environment. The Windows case is G1's.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt as _;

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::queue::{CHILD_PATH, Queue};
use purlis_core::sweep::{FullVolume, Limits};

/// The variable that names the printing child to the planted parent.
const PRINTER: &str = "DELETING_CHILD_PRINTER";

const PLANTED: [(&str, &str); 5] = [
    ("GIT_DIR", "/planted/git"),
    ("GIT_INDEX_FILE", "/planted/index"),
    // Empty, so the loader of the planted parent itself loads nothing: what is checked is the
    // name's absence in the child.
    ("DYLD_INSERT_LIBRARIES", ""),
    ("LD_PRELOAD", ""),
    ("PATH", "/planted/bin:/usr/bin:/bin"),
];

/// The lines a shell exports itself to what it runs, which no parent passed.
fn not_the_shell_s(line: &&str) -> bool {
    !["PWD=", "SHLVL=", "_=", "OLDPWD="]
        .iter()
        .any(|own| line.starts_with(own))
}

#[test]
fn the_deleting_child_gets_only_its_named_variables() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let printer = dir.path().join("print-env");
    std::fs::write(&printer, "#!/bin/sh\nexec /usr/bin/env\n").unwrap();
    std::fs::set_permissions(&printer, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut env: Vec<(&str, &OsStr)> = PLANTED
        .iter()
        .map(|(name, value)| (*name, OsStr::new(value)))
        .collect();
    env.push((PRINTER, printer.as_os_str()));
    purlis_core::testrun::rerun(
        &[
            "sweep::deleting::the_deleting_child_gets_only_its_named_variables::the_planted_parent_passes_none_of_its_own",
        ],
        &env,
    );
}

/// The planted parent (run by the test above): its child's environment is the named list.
#[test]
fn the_planted_parent_passes_none_of_its_own() {
    let Some(printer) = std::env::var_os(PRINTER) else {
        return;
    };
    for (name, value) in PLANTED {
        assert_eq!(
            std::env::var(name).as_deref(),
            Ok(value),
            "planted in the parent"
        );
    }
    let limits = Limits::default();
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        std::path::Path::new(&printer),
        Platform::this(),
        &|name| std::env::var_os(name),
        &purlis_core::sweep::queue::Spawned,
        &room,
        &clock,
        &limits,
    );
    let command = q.command(super::fresh(), false);
    let mut set: Vec<String> = command
        .get_envs()
        .map(|(k, v)| {
            format!(
                "{}={}",
                k.to_string_lossy(),
                v.unwrap_or_default().to_string_lossy()
            )
        })
        .collect();
    set.sort();
    assert_eq!(set, ["LC_ALL=C".to_owned(), format!("PATH={CHILD_PATH}")]);
    let mut command = command;
    let out = purlis_core::forklock::output(&mut command).unwrap();
    let printed = String::from_utf8(out.stdout).unwrap();
    for (name, _) in PLANTED {
        assert!(
            !printed
                .lines()
                .any(|line| line.starts_with(&format!("{name}="))
                    && !line.starts_with(&format!("PATH={CHILD_PATH}"))),
            "{name}: {printed}"
        );
    }
    let mut lines: Vec<&str> = printed.lines().filter(not_the_shell_s).collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        ["LC_ALL=C".to_owned(), format!("PATH={CHILD_PATH}")],
        "{printed}"
    );
}
