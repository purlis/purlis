// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-142: the child starts from `current_exe()`** with its mark's id alone, its environment
//! cleared: a spawn spy reads the program and the variables set, and a real start of the same
//! command, whose program prints its environment, shows nothing of this process's.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::FullVolume;
use purlis_core::sweep::Limits;
use purlis_core::sweep::child;
use purlis_core::sweep::queue::{CHILD_PATH, Later as _, Queue, words};

use super::Spy;

#[test]
fn the_deleting_child_starts_from_current_exe_with_a_clean_environment() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let spy = Spy::default();
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mark = super::fresh();
    // A run whose data home is not the one the child finds hands nothing on.
    let elsewhere = tempfile::tempdir().unwrap();
    assert!(
        Queue::here(elsewhere.path(), &room, &clock, &limits)
            .unwrap()
            .is_none()
    );
    let data = child::os_data_home().expect("this account's data home");
    let q = Queue::here(&data, &room, &clock, &limits).unwrap().unwrap();
    let exe = std::env::current_exe().unwrap();
    let plain = q.command(mark, false);
    assert_eq!(
        plain.get_program(),
        exe.as_os_str(),
        "current_exe, by its absolute path"
    );
    assert!(exe.is_absolute());
    assert_eq!(
        words(&plain)[1..],
        [
            OsString::from(child::SUBCOMMAND),
            OsString::from(mark.to_string())
        ]
    );
    let wrapped = words(&q.command(mark, true));
    assert!(
        wrapped.contains(&exe.clone().into_os_string()),
        "{wrapped:?}"
    );

    // Through the spy: the queue starts that command.
    let q = Queue::new(
        &exe,
        Platform::this(),
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    q.later(mark);
    q.pass();
    assert!(spy.started()[0].0.contains(&exe.clone().into_os_string()));

    // A real start, plain, of a program that prints its environment.
    let dir = tempfile::tempdir().unwrap();
    let printer = dir.path().join("print-env");
    std::fs::write(&printer, "#!/bin/sh\nexec /usr/bin/env\n").unwrap();
    std::fs::set_permissions(&printer, std::fs::Permissions::from_mode(0o755)).unwrap();
    let q = Queue::new(
        &printer,
        Platform::this(),
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let out = purlis_core::forklock::output(&mut q.command(mark, false)).unwrap();
    let mut seen: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        // What the shell itself exports to what it runs.
        .filter(|line| {
            !["PWD=", "SHLVL=", "_=", "OLDPWD="]
                .iter()
                .any(|own| line.starts_with(own))
        })
        .collect();
    seen.sort();
    assert_eq!(seen, ["LC_ALL=C".to_owned(), format!("PATH={CHILD_PATH}")]);
}
