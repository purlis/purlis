// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The weekly count is turned off by the person, in the window, and apart from Usage data**
//! (#10709, ADR 0083 as amended 2027-01-01).
//!
//! 1. Its commands are on the list only the window runs, so no link serves them, and no source of
//!    the `purlis` binary, which is also a chat's MCP server, names the switch.
//! 2. A chat's sandbox denies writing the whole folder the switch is kept in
//!    (`sandbox/tests.rs`, `a_chat_never_writes_the_approvals_a_person_gave`).
//! 3. Neither the switch nor the answer about Usage data moves the other.
//!
//! That a check reads no weekly file while it is off is the app's to show
//! (`app/src-tauri/src/updates.rs`).

use std::path::Path;
use std::sync::Arc;

use jiff::Timestamp;
use purlis_core::updates::{set_weekly_count, weekly_count_on};
use purlis_core::usagedata::recording::Recording;
use purlis_core::usagedata::{About, Build, Channel, Device, Os, Terms, UsageData, answer, open};
use purlis_session_protocol::ui;

use super::seven_unsafe_blocks::rust_files;

#[test]
fn its_commands_are_the_windows_and_no_link_serves_one() {
    purlis_core::unsteered!();
    for command in ["weekly_count", "set_weekly_count"] {
        assert!(ui::window_only(command), "{command}");
        assert!(!ui::SERVED_ON_A_LINK.contains(&command), "{command}");
    }
}

#[test]
fn nothing_but_the_core_and_the_window_names_the_switch() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    let mut cli = 0;
    for file in files {
        let at = file
            .strip_prefix(&root)
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        cli += usize::from(at.starts_with("crates/purlis-cli/"));
        if at.starts_with("crates/purlis-core/") || at == "crates/session-protocol/src/ui.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a Rust file");
        for name in [
            "set_weekly_count",
            "weekly_count_on",
            "weekly_off",
            "weeklyOff",
        ] {
            assert!(!text.contains(name), "{at} names {name}");
        }
    }
    assert!(cli > 10, "the walk missed the purlis binary");
}

fn usage_data(root: &Path) -> UsageData {
    let build = Build {
        recipient: Arc::new(Recording::new(Terms {
            company: "Example Company",
            recipient: "a recording",
            notice: 1,
        })),
        about: About {
            version: "0.5.2".parse().expect("a version"),
            channel: Channel::Stable,
            os: Os::Linux,
            os_version: None,
            device: Device::Computer,
            internal: false,
        },
    };
    open(root, Some(build), false).expect("opened")
}

#[test]
fn neither_the_switch_nor_the_answer_about_usage_data_moves_the_other() {
    purlis_core::unsteered!();
    let home = tempfile::tempdir().expect("a config home");
    let root = home.path();
    let data = usage_data(root);
    let now = Timestamp::now();
    let answered = || {
        let held = data.standing(now).expect("it reads");
        held.answer.map(|said| said.yes)
    };

    set_weekly_count(root, false).expect("turned off");
    assert_eq!(answered(), None, "turning the count off answered for them");

    for yes in [true, false] {
        for on in [true, false] {
            set_weekly_count(root, on).expect("kept");
            answer(&data, root, yes, now).expect("kept");
            assert_eq!(weekly_count_on(root), Ok(on), "an answer of {yes} moved it");
            set_weekly_count(root, !on).expect("kept");
            assert_eq!(answered(), Some(yes), "the switch moved the answer");
        }
    }
}

/// A store that cannot be read says so, and is not read as on.
#[cfg(unix)]
#[test]
fn a_switch_that_cannot_be_read_is_not_taken_as_on() {
    purlis_core::unsteered!();
    let home = tempfile::tempdir().expect("a config home");
    set_weekly_count(home.path(), false).expect("turned off");
    let file = purlis_core::machine::file(home.path());
    let moved = home.path().join("elsewhere.json");
    std::fs::rename(&file, &moved).expect("moved");
    std::os::unix::fs::symlink(&moved, &file).expect("a link");

    let why = weekly_count_on(home.path()).expect_err("a link is not read");
    assert!(why.starts_with("purlis could not read"), "{why}");
    assert!(set_weekly_count(home.path(), true).is_err());
}
