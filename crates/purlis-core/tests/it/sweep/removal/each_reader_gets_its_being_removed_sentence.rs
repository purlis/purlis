// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each reader gets its being-removed sentence** (A2.3, R-130, D24.4): a chat is told what
//! is happening, that nothing can be written, and to work on a new branch, and is sent to Repos
//! only once the Repos view is mounted; the window, where a start reaches a folder being
//! removed, is told to start the chat on a new branch. Word for word from the spec's Window
//! copy rows.

use purlis_core::sweep::{self, BeingRemoved};

use super::super::super::support;
use super::folder;

/// What a chat is told before the Repos view is mounted (D24.4).
const TO_A_CHAT: &str = "purlis is removing this folder: its work is merged, or kept on its \
     branch. Nothing can be written here now. Work on a new branch.";

/// The clause that follows it once the view is mounted.
const RESTORE: &str = " If you need this folder, ask the person to restore it from Repos.";

/// What the window says where a start reaches a folder being removed.
const IN_WINDOW: &str = "purlis is removing this folder. Start the chat on a new branch.";

#[test]
fn each_reader_gets_its_being_removed_sentence() {
    let f = support::plane_with_clone("api");
    let removed = BeingRemoved {
        folder: folder(&f, "done"),
    };
    {
        let _unmounted = sweep::view_mounted_for_a_test(false);
        assert_eq!(removed.to_a_chat(), TO_A_CHAT);
        assert!(!removed.to_a_chat().contains("Repos"));
        // A chat's refusal names the folder, then says the sentence.
        assert_eq!(
            removed.refusal(),
            format!("api's branch folder 'done': {TO_A_CHAT}")
        );
    }
    {
        let _mounted = sweep::view_mounted_for_a_test(true);
        assert_eq!(removed.to_a_chat(), format!("{TO_A_CHAT}{RESTORE}"));
    }
    // The window's sentence names no Repos, mounted or not.
    for mounted in [false, true] {
        let _view = sweep::view_mounted_for_a_test(mounted);
        assert_eq!(removed.in_window(), IN_WINDOW);
    }
}
