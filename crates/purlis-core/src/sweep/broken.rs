// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! DO NOT MERGE: the one rule broken on purpose, set by the test that must see it.

use std::sync::Mutex;

static BROKEN: Mutex<&str> = Mutex::new("");

/// Breaks `rule` for the rest of this process, which runs one test.
pub fn now(rule: &'static str) {
    *BROKEN.lock().unwrap() = rule;
}

/// Whether `rule` is broken.
pub fn is(rule: &str) -> bool {
    *BROKEN.lock().unwrap() == rule
}
