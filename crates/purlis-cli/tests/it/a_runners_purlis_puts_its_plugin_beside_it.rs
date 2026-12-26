// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis bridge --place-plugin`** (#10416): a runner's purlis, installed as one version of
//! several (`<config>/server/<version>/purlis`), writes the plugin it was built with beside itself,
//! where its host looks for what it arms a chat with. How it is written, and what it replaces, is
//! `purlis_core::runnerinstall::plugin`'s, whose tests hold each case.
#![cfg(unix)]

use crate::support;

use std::path::Path;
use std::process::{Output, Stdio};

use purlis_core::runnerinstall::{BINARY, SERVER_DIR, plugin};

/// `binary bridge --place-plugin`, with `home` as its home and config home.
fn run(binary: &Path, home: &Path) -> Output {
    support::command(binary)
        .args(["bridge", "--place-plugin"])
        .current_dir(home)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("PURLIS_CONFIG_HOME", home)
        .env("TMPDIR", std::env::temp_dir())
        .env("NO_COLOR", "1")
        .env("CHARTER_NO_BACKGROUND_CHECKS", "1")
        .stdin(Stdio::null())
        .output()
        .expect("purlis runs")
}

#[test]
fn an_installed_version_puts_the_plugin_it_was_built_with_beside_itself() {
    let home = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(home.path()).unwrap();
    let version = purlis_core::machine::dir(&home)
        .join(SERVER_DIR)
        .join("1.0.0");
    std::fs::create_dir_all(&version).unwrap();
    let binary = version.join(BINARY);
    if std::fs::hard_link(support::PURLIS, &binary).is_err() {
        std::fs::copy(support::PURLIS, &binary).unwrap();
    }

    let output = run(&binary, &home);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        purlis_core::plugin_install::bundle_beside(&binary),
        Some(version.join(plugin::FOLDER)),
        "its host finds it"
    );
    for (path, text) in plugin::FILES {
        let there = std::fs::read_to_string(version.join(plugin::FOLDER).join(path));
        assert_eq!(&there.unwrap(), text, "{path}");
    }
}

#[test]
fn a_purlis_not_installed_as_a_version_places_no_plugin_and_says_so() {
    let home = tempfile::tempdir().unwrap();
    let output = run(Path::new(support::PURLIS), home.path());
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(said.contains("isn't installed as a version"), "{said}");
}
