// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which build of purlis this is** (#10478): what the window and its session host say to each
//! other as they link, so each knows whether the other is the same build.
//!
//! The version is the one a release stamps every binary with, a dev build's `<version>-dev.<run>`
//! included. The commit comes from `main.rs`, which is compiled for every commit anyway: read
//! here, it would have this whole library compiled again for each one in CI. A build made by hand
//! knows no commit, so two of them of one version read as the same build.

use std::sync::OnceLock;

use purlis_session_protocol::version::Build;

static COMMIT: OnceLock<&'static str> = OnceLock::new();

/// The commit this binary was built from, where its build knew one. Said once, first thing in
/// `main`: a second is let go of.
pub fn built_from(commit: Option<&'static str>) {
    if let Some(commit) = commit.filter(|commit| !commit.is_empty()) {
        let _ = COMMIT.set(commit);
    }
}

/// This build, as its window and its session host say it.
pub fn here() -> Build {
    Build {
        version: purlis_core::adopt::release_version().to_owned(),
        commit: COMMIT.get().map(|&commit| commit.to_owned()),
    }
}
