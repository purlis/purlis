// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_core::catalogue::chats::{self, Asked};
use purlis_core::hookwire::{Answer, Ask, ChatsAsk};

use super::*;

fn plane(name: &str) -> PlaneId {
    serde_json::from_value(serde_json::json!(name)).expect("a plane id")
}

#[test]
fn a_chat_that_closed_no_longer_says_when_it_last_moved() {
    let plane = plane("a-plane-whose-chat-closes");
    moved(&plane, 4);
    assert!(last_moved(&plane, 4).is_some());
    closed(&plane, 4);
    assert_eq!(last_moved(&plane, 4), None);
}

#[test]
fn a_project_that_closed_no_longer_holds_its_drawn_records() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join("workspaces").join("alpha")).expect("a workspace");
    std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").expect("the project");
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let id = planes.open(&root);
    let held = planes.held(&id).expect("held");
    let history = Asked {
        history: true,
        limit: chats::HISTORY_DEFAULT,
    };
    crate::homefacts::listed(&held, &id, "alpha", history);
    let drawn = || {
        drawings()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .by_plane
            .contains_key(&id)
    };
    assert!(drawn(), "history drew the project's records");
    drop(held);
    planes.close(&id).expect("it closes");
    assert!(!drawn(), "and let go of them when it closed");
}

#[test]
fn an_answer_begun_before_its_project_closed_does_not_hold_its_records_again() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join("workspaces").join("alpha")).expect("a workspace");
    let plane = PlaneId::for_tests(&root);
    let begun = closes_of(&plane);
    project_closed(&plane);
    let records = with_records(&plane, &root, begun, <[_]>::len);
    assert_eq!(records, 0);
    let drawn = drawings()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .by_plane
        .contains_key(&plane);
    assert!(!drawn, "the closed project's records are not held again");
    // An answer begun after the close holds them, as one for an open project does.
    with_records(&plane, &root, closes_of(&plane), <[_]>::len);
    assert!(
        drawings()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .by_plane
            .contains_key(&plane)
    );
}

/// A project the app holds, with a shell chat at its root. It opens a terminal and the
/// project's hook socket, which a sandboxed chat may not: CI runs it.
fn a_held_chat_at_the_root() -> (tempfile::TempDir, std::sync::Arc<Held>, PlaneId, u32) {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join("workspaces").join("alpha")).expect("a workspace");
    std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").expect("the project");
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let id = planes.open(&root);
    let held = planes.held(&id).expect("held");
    let chat = purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "sleep 5".to_owned()],
        name: "sh".to_owned(),
        ..Default::default()
    };
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let session = held.chats().start(&chat, size).expect("it runs");
    (dir, held, id, session)
}

#[test]
fn the_chats_tool_refuses_a_chat_the_window_does_not_have_open_and_one_at_the_root() {
    let (_dir, held, plane, session) = a_held_chat_at_the_root();
    let asked = |chat| {
        let ask = Ask::Chats(ChatsAsk {
            chat,
            history: false,
            limit: None,
        });
        crate::homefacts::answer(&held, &plane, &ask, &|| true)
    };
    assert_eq!(asked(session + 100), None, "a chat it does not have open");
    let Some(Answer::No { why }) = asked(session) else {
        panic!("a chat at the root is refused");
    };
    assert!(why.contains("project's root"), "{why}");
    // A workspace's answer leaves the root's chat out.
    let history = Asked {
        history: true,
        limit: 50,
    };
    let data = crate::homefacts::listed(&held, &plane, "alpha", history);
    assert_eq!(data["chats"], serde_json::json!([]));
}
