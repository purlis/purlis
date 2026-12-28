// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// #10603: it is said in the host's log, and holds the chat's hook token and its sentinel.
#[test]
fn what_does_not_read_back_is_told_without_a_word_of_it() {
    let sentinel = "purlis-sentinel-0123";
    let left = serde_json::to_vec(&serde_json::json!({ "begun": sentinel })).unwrap();
    let mut whole = (left.len() as u64).to_le_bytes().to_vec();
    whole.extend_from_slice(&left);

    let why = read(&whole).err().expect("it is not what a host writes");

    assert!(!why.contains(sentinel), "it says the sentinel");
    assert_eq!(why, "what was written down of it does not read back whole");
}
