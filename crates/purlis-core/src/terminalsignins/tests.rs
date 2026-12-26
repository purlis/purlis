// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0
//! When a sign-in in a terminal keeps its pool's runner, and when it does not (#10428).

use super::*;

fn files(config: &Path) -> usize {
    std::fs::read_dir(folder(config)).map_or(0, Iterator::count)
}

#[test]
fn a_sign_in_in_a_terminal_counts_on_its_own_pool_until_it_ends() {
    let config = tempfile::tempdir().unwrap();
    assert!(!running_on(config.path(), "builds"));

    let first = begin(config.path(), "builds").unwrap();
    let second = begin(config.path(), "builds").unwrap();
    assert!(running_on(config.path(), "builds"));
    assert!(!running_on(config.path(), "build"));
    assert!(!running_on(config.path(), "builds-2"));

    drop(first);
    assert!(running_on(config.path(), "builds"), "the other one runs");
    drop(second);
    assert!(!running_on(config.path(), "builds"));
    assert_eq!(files(config.path()), 0);
}

/// A killed process lets go of its lock and leaves its file.
#[test]
fn what_a_killed_sign_in_left_counts_for_nothing_and_goes() {
    let config = tempfile::tempdir().unwrap();
    let running = begin(config.path(), "builds").unwrap();
    running.held.unlock().unwrap();

    assert!(!running_on(config.path(), "builds"));
    assert_eq!(files(config.path()), 0);
}

#[test]
fn a_sign_in_left_at_its_prompt_counts_no_longer_than_the_pools_longest() {
    let config = tempfile::tempdir().unwrap();
    let running = begin(config.path(), "builds").unwrap();
    let longest = crate::runners::longest_login_of(config.path(), "builds");
    let began = |ago: Duration| {
        running
            .held
            .set_modified(std::time::SystemTime::now() - ago)
            .unwrap();
    };

    began(longest - Duration::from_secs(60));
    assert!(running_on(config.path(), "builds"));
    began(longest + Duration::from_secs(60));
    assert!(!running_on(config.path(), "builds"));
    running.login_starts();
    assert!(
        running_on(config.path(), "builds"),
        "counted from its login"
    );
}

#[test]
fn a_name_no_pool_has_is_refused() {
    let config = tempfile::tempdir().unwrap();
    for name in ["", "../up", "a@b", "Builds"] {
        assert!(begin(config.path(), name).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn its_folder_and_file_are_this_users_alone() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let running = begin(config.path(), "builds").unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder(config.path())), 0o700);
    assert_eq!(mode(&running.file), 0o600);
}
