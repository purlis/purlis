// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No chat, link or command line can read or change the answer about Usage data** (#10706, ADR
//! 0083 as amended 2026-12-27).
//!
//! 1. Its commands are on the list only the window runs, so no link serves them.
//! 2. No Rust source outside the crate, the core and the app names it: the `purlis` binary is also
//!    a chat's MCP server and the link handler. This reads text, so it is a tripwire for an honest
//!    mistake; a chat's sandbox denies the files themselves, to read and to write.
//! 3. The app names it in its own module, and where it starts, opens a project, hears a chat
//!    and pairs a phone, and nowhere else.
//! 4. The core names it where a step of setting up is refused, which only tells a fact (#10710):
//!    the window's process alone hears one.
//! 5. The service and its address are named in one file, and its key is read as the build is made and
//!    never as it runs (#10712). So no setting, extension or variable can name another.

use std::path::Path;

use purlis_session_protocol::ui;

use super::seven_unsafe_blocks::rust_files;

/// Where each name may be written, from the repository's root.
const MAY_NAME_IT: &[&str] = &[
    "crates/usage-data/",
    "crates/purlis-core/src/lib.rs",
    "crates/purlis-core/src/updates.rs",
    // It denies a chat the files.
    "crates/purlis-core/src/sandbox.rs",
    "crates/purlis-core/src/usagedata.rs",
    "crates/purlis-core/src/usagedata/tests.rs",
    // Where a step of setting up is refused.
    "crates/purlis-core/src/createproject.rs",
    "crates/purlis-core/src/createproject/tests.rs",
    "crates/purlis-core/src/firstrun.rs",
    "crates/purlis-core/src/forge/accounts.rs",
    "crates/purlis-core/src/forge/device.rs",
    "crates/purlis-core/src/forge/pkce.rs",
    "crates/purlis-core/src/getproject.rs",
    "crates/purlis-core/src/getproject/tests.rs",
    "crates/purlis-core/src/start.rs",
    "crates/purlis-core/src/worktree/git/presence.rs",
    "crates/purlis-core/tests/it/",
    "app/src-tauri/src/handoff/tests.rs",
    "app/src-tauri/src/handoff/tests/from_a_phone.rs",
    // Tests of the lines that tell a use (#11042).
    "app/src-tauri/src/browsers/hosted/tests.rs",
    "app/src-tauri/src/handoff/tests/turn_record.rs",
    "app/src-tauri/src/planes/tests/what_is_used_from_elsewhere.rs",
    "app/src-tauri/src/ipc_commands.rs",
    "app/src-tauri/src/lib.rs",
    "app/src-tauri/src/phones.rs",
    "app/src-tauri/src/planes.rs",
    "app/src-tauri/src/planes/tests.rs",
    "app/src-tauri/src/planes/tests/what_was_used_today.rs",
    // It lists each command that names a project by the file it is in, and tells nothing.
    "app/src-tauri/src/settings/tests/window_checks.rs",
    "app/src-tauri/src/usagedata.rs",
];

#[test]
fn its_commands_are_the_windows_and_no_link_serves_one() {
    purlis_core::unsteered!();
    for command in [
        "usage_data",
        "answer_usage_data",
        "changes_looked_at",
        "got_stuck",
    ] {
        assert!(ui::window_only(command), "{command}");
        assert!(!ui::SERVED_ON_A_LINK.contains(&command), "{command}");
    }
}

#[test]
fn nothing_but_the_window_names_usage_data() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for tree in ["crates", "app/src-tauri"] {
        rust_files(&root.join(tree), &mut files);
    }
    assert!(files.len() > 500, "the walk found {} files", files.len());
    let mut cli = 0;
    for file in files {
        let at = file
            .strip_prefix(&root)
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        cli += usize::from(at.starts_with("crates/purlis-cli/"));
        if MAY_NAME_IT.iter().any(|may| at.starts_with(may)) {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a Rust file");
        for name in ["usagedata", "usage_data::"] {
            assert!(!text.contains(name), "{at} names {name}");
        }
    }
    assert!(cli > 10, "the walk missed the purlis binary");
}

/// Every Rust file that holds `word`, in any case, from the repository's root.
fn files_naming(word: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for tree in ["crates", "app/src-tauri", "ios"] {
        rust_files(&root.join(tree), &mut files);
    }
    let mut naming: Vec<String> = files
        .iter()
        .filter(|file| {
            let text = std::fs::read_to_string(file).expect("a Rust file");
            text.to_lowercase().contains(&word.to_lowercase())
        })
        .map(|file| {
            let at = file.strip_prefix(&root).expect("under the root");
            at.to_string_lossy().replace('\\', "/")
        })
        .collect();
    naming.sort();
    naming
}

/// Another service is another adapter and one line of the core: nothing that tells a fact changes.
#[test]
fn the_service_is_named_where_it_is_chosen_and_nowhere_a_fact_is_told() {
    purlis_core::unsteered!();
    assert_eq!(
        files_naming(concat!("post", "hog")),
        [
            "crates/purlis-core/src/usagedata.rs",
            "crates/purlis-core/src/usagedata/tests.rs",
            // This list.
            "crates/purlis-core/tests/it/usage_data_is_answered_in_the_window_alone.rs",
            "crates/usage-data/build/key.rs",
            "crates/usage-data/src/lib.rs",
            "crates/usage-data/src/posthog.rs",
            "crates/usage-data/tests/it/a_build_given_the_key_needs_a_finished_notice.rs",
            "crates/usage-data/tests/it/main.rs",
            "crates/usage-data/tests/it/posthog_receives_these_bytes.rs",
            // The iPhone app chooses it for itself (#10713).
            "ios/bridge/src/usage_data.rs",
            "ios/bridge/src/usage_data_tests.rs",
        ]
    );
    assert_eq!(
        files_naming(concat!("i.post", "hog.com")),
        [
            "crates/usage-data/src/posthog.rs",
            "crates/usage-data/tests/it/posthog_receives_these_bytes.rs",
            "ios/bridge/src/usage_data_tests.rs",
        ]
    );
}

#[test]
fn the_key_is_read_as_the_build_is_made_and_never_as_it_runs() {
    purlis_core::unsteered!();
    let key = concat!("PURLIS_USAGE_DATA", "_KEY");
    assert_eq!(
        files_naming(key),
        [
            "crates/purlis-core/src/usagedata.rs",
            // It holds which step of a release may read the key.
            "crates/release-manifest/tests/it/a_dev_build_compiles_before_the_gate_and_signs_after_it.rs",
            // It stops a build, of either app; it ships in none.
            "crates/usage-data/build.rs",
            "crates/usage-data/build/key.rs",
            "ios/bridge/src/usage_data.rs",
        ]
    );
    for app in [
        include_str!("../../src/usagedata.rs"),
        include_str!("../../../../ios/bridge/src/usage_data.rs"),
    ] {
        assert_eq!(app.matches(key).count(), 1);
        assert!(app.contains(&format!("option_env!(\"{key}\")")));
        for at_run_time in ["env::var", "envvar::", "std::env::args"] {
            assert!(!app.contains(at_run_time), "{at_run_time}");
        }
    }
}

/// What hears of a blocked step is set by the app as it starts, and by nothing else: a chat's own
/// tools, a session host and a runner run the same refusals and tell no one (#10710).
#[test]
fn only_the_app_hears_of_a_blocked_setup_step() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for tree in ["crates", "app/src-tauri/src"] {
        rust_files(&root.join(tree), &mut files);
    }
    let setting: Vec<String> = files
        .iter()
        .filter(|file| {
            let text = std::fs::read_to_string(file).expect("a Rust file");
            text.contains(concat!("telling_of_blocked", "_steps("))
        })
        .map(|file| {
            let at = file.strip_prefix(&root).expect("under the root");
            at.to_string_lossy().replace('\\', "/")
        })
        .collect();
    assert_eq!(
        setting,
        [
            "crates/purlis-core/src/usagedata.rs",
            "app/src-tauri/src/lib.rs"
        ]
    );
}
