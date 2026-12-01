// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One function gives a chat's chain floor, and every judgement made for a chat takes it**
//! (#7729; ADR 0125 as amended 2026-11-26): `purlis_core::reopen::chain_floor`, none once the
//! person's Accept lifted the chain. A site that read `HandedFrom::policy` itself would keep
//! a floor the press lifted, and tell the chat two things at once.

use std::path::Path;

use crate::seven_unsafe_blocks::rust_files;

/// The file that holds the one reader, and writes the record to disk.
const THE_ONE_READER: &str = "crates/purlis-core/src/reopen.rs";

/// Whether `line` applies a dispatch record's chain policy itself: reads `from.policy` as a
/// value, rather than asking `chain_floor`.
fn reads_the_chain_policy(line: &str) -> bool {
    [
        "from.policy.as_deref()",
        "from.policy.clone()",
        "from.policy)",
    ]
    .iter()
    .any(|read| line.contains(read))
}

#[test]
fn the_guard_sees_each_way_a_site_reads_the_chain_policy() {
    purlis_core::unsteered!();
    assert!(reads_the_chain_policy(
        "    .for_chat(asking.from.as_ref().and_then(|from| from.policy.as_deref()));"
    ));
    assert!(reads_the_chain_policy(
        "policy: chat.from.as_ref().and_then(|from| from.policy.clone()),"
    ));
    assert!(reads_the_chain_policy(
        "held.chats().handed_from(chat).and_then(|from| from.policy)"
    ));
    assert!(!reads_the_chain_policy(
        "policy: purlis_core::reopen::chain_floor(chat.from.as_ref()).map(str::to_owned),"
    ));
}

#[test]
fn no_site_but_chain_floor_reads_a_chats_chain_policy() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("app/src-tauri/src"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());
    let this = Path::new(file!()).file_name().expect("this file's name");
    let mut found = Vec::new();
    for file in &files {
        if file.file_name() == Some(this) {
            continue;
        }
        let at = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let at = at.trim_start_matches("./");
        if at == THE_ONE_READER {
            continue;
        }
        let text = std::fs::read_to_string(file).expect("a Rust file");
        for (number, line) in text.lines().enumerate() {
            if reads_the_chain_policy(line) {
                found.push(format!("{at}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "each of these reads a chat's chain policy itself; take `purlis_core::reopen::chain_floor` \
         (or the app's `Chats::chain_floor`) instead:\n{}",
        found.join("\n")
    );
}
