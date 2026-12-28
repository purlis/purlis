// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No chat, link or command line can read or change the answer about Usage data** (#10706, ADR
//! 0083 as amended 2026-12-27).
//!
//! 1. Its two commands are on the list only the window runs, so no link serves them.
//! 2. No Rust source outside the crate, the core and the app names it: the `purlis` binary is also
//!    a chat's MCP server and the link handler. This reads text, so it is a tripwire for an honest
//!    mistake; a chat's sandbox denies the files themselves, to read and to write.
//! 3. The app names it in its own module, and where it starts and hears a chat, and nowhere else.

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
    "crates/purlis-core/tests/it/",
    "app/src-tauri/src/ipc_commands.rs",
    "app/src-tauri/src/lib.rs",
    "app/src-tauri/src/planes.rs",
    "app/src-tauri/src/planes/tests.rs",
    "app/src-tauri/src/usagedata.rs",
];

#[test]
fn both_commands_are_the_windows_and_no_link_serves_one() {
    purlis_core::unsteered!();
    for command in ["usage_data", "answer_usage_data"] {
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
