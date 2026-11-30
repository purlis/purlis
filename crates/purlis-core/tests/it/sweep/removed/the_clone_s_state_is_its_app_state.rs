// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`<state>` is the clone's app state** (R-011): `<data>/app-state/<clone key>/`, named by the
//! project's `plane::CloneKey` as app state names it; there is none before the app state is made.
//! The sandbox's half (a chat's write under it is denied, its read allowed) is
//! `a_chat_cannot_write_under_the_clone_s_app_state`, in purlis-cli, which runs it for real.

use purlis_core::sweep::removed;

#[test]
fn the_clone_s_state_is_its_app_state() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    assert_eq!(removed::state(&root), None, "nothing is made by asking");
    let made = purlis_core::appstate::made(&root).expect("the app state");
    let state = removed::state(&root).expect("now there is one");
    assert_eq!(state, made);
    assert_eq!(
        state.file_name().unwrap().to_str().unwrap(),
        purlis_core::plane::CloneKey::of(&root).as_str()
    );
    assert_eq!(
        state.parent().unwrap().file_name().unwrap(),
        purlis_core::appstate::DIR
    );
    assert_eq!(
        removed::Removed::at(&state).folder(),
        state.join("removed-folders")
    );
}
