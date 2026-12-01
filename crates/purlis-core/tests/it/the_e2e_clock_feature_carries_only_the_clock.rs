// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The core's `e2e-clock` feature carries the effort's test clock and nothing else of
//! `test-support` (R-605, D25.6): phase 4's X0 turns it on in the built app's `e2e` build, so the
//! policy stand-in, the token hook and the widened artifact gate must stay out of it, and
//! `test-support` implies it, so every test that has the one has the clock.
//!
//! Two halves. What each build turns on is Cargo's resolution (`cargo tree`, nothing compiled),
//! read here. What each build then holds is `forge::budget`'s `probe` module: compiled with
//! `e2e-clock` alone it names the clock and fails to build if any of the three is present, and
//! compiled with `test-support` it names all four. CI's `lint` job builds the core with
//! `e2e-clock` alone (`ci.yml`), which this test checks is still there.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The core's own features a build of it alone with `features` turns on, normal and build
/// edges only, so the core's dev-dependency on itself is not counted.
fn core_features(features: &str) -> BTreeSet<String> {
    let out = purlis_core::forklock::output(
        Command::new(env!("CARGO"))
            .args(["tree", "-p", "purlis-core", "-e", "normal,build,features"])
            .args([
                "-i",
                "purlis-core",
                "--offline",
                "--locked",
                "--prefix",
                "none",
            ])
            .args(["--features", features])
            .current_dir(repo()),
    )
    .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "cargo tree --features {features}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("purlis-core feature \"")?;
            Some(rest.split('"').next()?.to_string())
        })
        .collect()
}

#[test]
fn the_e2e_clock_feature_carries_only_the_clock() {
    purlis_core::unsteered!();
    let alone = core_features("e2e-clock");
    assert!(alone.contains("e2e-clock"), "{alone:?}");
    assert!(
        !alone.contains("test-support"),
        "e2e-clock turns on test-support: {alone:?}"
    );
    let tests = core_features("test-support");
    assert!(
        tests.contains("e2e-clock") && tests.contains("test-support"),
        "test-support does not imply e2e-clock: {tests:?}"
    );
    // The half that compiles: the probe is built with e2e-clock alone on every pull request.
    let ci = std::fs::read_to_string(repo().join(".github/workflows/ci.yml")).expect("ci.yml");
    let line = "cargo clippy -p purlis-core --lib --features e2e-clock --locked -- -D warnings";
    assert!(
        ci.lines().any(|l| l.trim() == format!("- run: {line}")),
        "ci.yml no longer builds the core with e2e-clock alone: `{line}`"
    );
}
