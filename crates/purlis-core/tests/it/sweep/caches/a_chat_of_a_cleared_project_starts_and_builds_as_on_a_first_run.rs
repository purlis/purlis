// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **#10751's fourth box**: what a chat's start makes and hands its tools after its project's caches
//! went is what a first start did, and cargo builds with it.

use std::path::{Path, PathBuf};

use purlis_core::sandbox::caches::{CacheHome, home_of};
use purlis_core::sandbox::{Denied, Machine, Os};
use purlis_core::secrets::Env;

use super::Bench;

/// Every folder and file in `home`, by its path there.
fn holds(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = vec![home.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path.clone());
            }
            found.push(path.strip_prefix(home).unwrap().to_path_buf());
        }
    }
    found.sort();
    found
}

/// cargo, building the crate at `at` afresh with what a chat's start hands it.
fn builds(home: &CacheHome, at: &Path) -> bool {
    let _ = std::fs::remove_dir_all(at.join("target"));
    let mut cargo = std::process::Command::new(env!("CARGO"));
    cargo
        .args(["build", "--offline", "--quiet"])
        .current_dir(at)
        .env("CARGO_TARGET_DIR", at.join("target"))
        .env_remove("RUSTC_WRAPPER");
    for (key, value) in &home.env {
        cargo.env(key, value);
    }
    purlis_core::forklock::output(&mut cargo)
        .unwrap()
        .status
        .success()
}

#[test]
fn a_chat_of_a_cleared_project_starts_and_builds_as_on_a_first_run() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.base.join("projects/shop");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(
        project.join("Cargo.toml"),
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let machine = Machine {
        env: Env::of(&[("PURLIS_DATA_HOME", bench.data.to_str().unwrap())]),
        home: Some(bench.base.join("home")),
        os: Os::Linux,
    };
    let start = || {
        let home = home_of(&machine, &project, &Denied::default()).expect("a cache home");
        home.prepare().expect("the chat starts");
        home
    };
    let first = start();
    assert_eq!(first.root, bench.home(&project), "the home the sweep reads");
    let made = holds(&first.root);
    assert!(builds(&first, &project));

    bench.started(&project, 31);
    assert_eq!(bench.look(), std::slice::from_ref(&project));
    assert!(!first.root.exists());

    let again = start();
    assert_eq!(again, first);
    assert_eq!(holds(&again.root), made);
    assert!(builds(&again, &project));
}
