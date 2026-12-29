// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Which checks tell of the update they found (#10935). Each test runs in a child with a machine
//! store of its own, since the store and the quiet hours are read from the machine's folder.

use std::path::Path;

use super::*;

/// The machine folder of the child a test runs in; not set in the test run itself.
const CHILD: &str = "PURLIS_TEST_ANNOUNCE_CHILD";

/// Runs the calling test again in a child whose machine folder is a new one. `None` in the test
/// run itself, once the child passed; the machine folder in the child.
fn on_a_machine_of_its_own(test: &str) -> Option<std::path::PathBuf> {
    if let Some(root) = std::env::var_os(CHILD) {
        return Some(root.into());
    }
    let store = tempfile::tempdir().expect("a machine folder");
    purlis_core::testrun::rerun(
        &[&format!("updates::announce::tests::{test}")],
        &[
            (CHILD, store.path().as_os_str()),
            (purlis_core::machine::HOME_VAR, store.path().as_os_str()),
            ("XDG_CONFIG_HOME", std::ffi::OsStr::new("")),
        ],
    );
    None
}

/// Whether a check that found `version` told of it, in an app started for that check alone, so
/// nothing but the machine's folder is carried from one to the next.
fn told(version: &str) -> bool {
    let app = tauri::test::mock_app();
    let mut shown = false;
    announce(app.handle(), version, || shown = true);
    shown
}

/// Sets the quiet hours on the machine at `root`: an hour either side of now, or none.
fn quiet_hours(root: &Path, on: bool) {
    let now = jiff::Zoned::now();
    let at = |hours: i64| {
        let at = &now + jiff::SignedDuration::from_hours(hours);
        format!("{:02}:{:02}", at.hour(), at.minute())
    };
    let layout = serde_json::json!({
        "version": purlis_core::windowprefs::LAYOUT_VERSION,
        "notifications": { "quiet": { "on": on, "from": at(-1), "to": at(1) } },
    });
    std::fs::write(
        root.join(purlis_core::windowprefs::LAYOUT),
        layout.to_string(),
    )
    .expect("the layout file is written");
}

#[test]
fn a_version_is_told_of_once_across_restarts_and_a_newer_one_once_again() {
    if on_a_machine_of_its_own(
        "a_version_is_told_of_once_across_restarts_and_a_newer_one_once_again",
    )
    .is_none()
    {
        return;
    }
    assert!(told("9.0.0"), "the first check that finds it tells");
    assert!(!told("9.0.0"), "a second check that finds it tells nothing");
    assert!(told("9.1.0"), "a newer version is told of");
    assert!(!told("9.1.0"), "and once");
}

#[test]
fn quiet_holds_an_update_back_and_the_first_check_after_it_tells() {
    let Some(root) =
        on_a_machine_of_its_own("quiet_holds_an_update_back_and_the_first_check_after_it_tells")
    else {
        return;
    };
    quiet_hours(&root, true);
    assert!(!told("9.0.0"), "Quiet holds it");
    quiet_hours(&root, false);
    assert!(told("9.0.0"), "what Quiet held was not told, so it is now");
    assert!(!told("9.0.0"));
}

#[test]
fn an_update_is_held_back_while_the_person_is_at_purlis() {
    if on_a_machine_of_its_own("an_update_is_held_back_while_the_person_is_at_purlis").is_none() {
        return;
    }
    // A mock window is never focused, so the person is at a paired phone here: the notifier's one
    // rule of being away asks both.
    crate::asknotify::at_a_phone(true);
    assert!(!told("9.0.0"), "the person is at purlis");
    crate::asknotify::at_a_phone(false);
    assert!(told("9.0.0"));
}
