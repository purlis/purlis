// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this window keeps for `purlis.chats`** (#6235) beside its record of the open chats
//! ([`crate::homefacts`]), which the core lists them from ([`purlis_core::decider::listed`]). A
//! page asks for the list through the artifact's port, and a chat through the `chats` tool over
//! its hook socket.
//!
//! **When a chat last moved** is this process's own note of the board's moves ([`moved`]),
//! held in memory and never written, and let go of when the chat closes ([`closed`]): a chat
//! that has not moved since the app started says none.
//!
//! **History is read from the dispatch records once they change** ([`Drawing`]), not at each
//! move of a board, and what it drew is let go of when the project closes
//! ([`project_closed`]).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use purlis_core::dispatchrecord::Drawing;

use crate::planes::{Held, PlaneId};

/// When each chat last moved on its board, by project and number, in seconds since 1970.
fn last_moves() -> &'static Mutex<HashMap<(PlaneId, u32), i64>> {
    static LAST: OnceLock<Mutex<HashMap<(PlaneId, u32), i64>>> = OnceLock::new();
    LAST.get_or_init(Mutex::default)
}

/// What history drew, and how often each project closed since the app started.
#[derive(Default)]
struct Drawings {
    /// Each open project's dispatch records, as history last drew them.
    by_plane: HashMap<PlaneId, Drawing>,
    /// How many times each project closed: an answer begun before a close holds nothing for
    /// it after ([`with_records`]).
    closes: HashMap<PlaneId, u64>,
}

fn drawings() -> &'static Mutex<Drawings> {
    static DRAWN: OnceLock<Mutex<Drawings>> = OnceLock::new();
    DRAWN.get_or_init(Mutex::default)
}

/// How many times project `plane` has closed: what an answer notes as it begins.
fn closes_of(plane: &PlaneId) -> u64 {
    drawings()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .closes
        .get(plane)
        .copied()
        .unwrap_or(0)
}

/// **When an answer of a project's chats began**: what says whether the project closed since.
pub(crate) struct Begun(u64);

impl Begun {
    /// An answer of project `plane` begins now.
    pub(crate) fn of(plane: &PlaneId) -> Self {
        Self(closes_of(plane))
    }

    /// `with` project `plane`'s dispatch records, as history lists them ([`with_records`]).
    pub(crate) fn with_records(
        &self,
        plane: &PlaneId,
        root: &std::path::Path,
        with: &mut dyn FnMut(&[purlis_core::dispatchrecord::Record]),
    ) {
        with_records(plane, root, self.0, with);
    }
}

/// **`f` of project `plane`'s dispatch records**, drawn again only where they changed. An
/// answer `begun` before the project last closed draws them for itself and holds nothing, so
/// what [`project_closed`] let go of is not held again.
fn with_records<R>(
    plane: &PlaneId,
    root: &std::path::Path,
    begun: u64,
    f: impl FnOnce(&[purlis_core::dispatchrecord::Record]) -> R,
) -> R {
    let mut drawings = drawings()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if drawings.closes.get(plane).copied().unwrap_or(0) == begun {
        f(&drawings
            .by_plane
            .entry(plane.clone())
            .or_default()
            .drawn(root)
            .records)
    } else {
        drop(drawings);
        f(&Drawing::default().drawn(root).records)
    }
}

/// **Chat `session` of `plane` moved on its board now.**
pub fn moved(plane: &PlaneId, session: u32) {
    let now = jiff::Timestamp::now().as_second();
    last_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert((plane.clone(), session), now);
}

/// **Chat `session` of `plane` closed**: when it last moved is let go of, so a number given
/// to another chat later starts with none.
pub fn closed(plane: &PlaneId, session: u32) {
    last_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(plane.clone(), session));
}

/// **Project `plane` closed**: its dispatch records, as history last drew them, are let go of.
pub fn project_closed(plane: &PlaneId) {
    let mut drawings = drawings()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    drawings.by_plane.remove(plane);
    *drawings.closes.entry(plane.clone()).or_default() += 1;
}

/// When chat `session` of `plane` last moved on its board, where it has since the app started.
pub(crate) fn last_moved(plane: &PlaneId, session: u32) -> Option<i64> {
    last_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&(plane.clone(), session))
        .copied()
}

/// **The workspaces whose chats a move of chat `session` may change**: its own, and that of
/// the chat it came from, whose tasks at work it is counted in. `None` where it is not open
/// (it closed): any workspace's may.
pub fn moved_in(held: &Held, session: u32) -> Option<Vec<String>> {
    let chats = held.chats();
    let own = chats.workspace_of(session)?;
    let above = chats
        .handed_from(session)
        .and_then(|from| match from.workspace {
            purlis_core::active::Place::Workspace(name) => Some(name),
            purlis_core::active::Place::PlaneRoot => None,
        });
    Some(own.into_iter().chain(above).collect())
}

#[cfg(test)]
mod tests {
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
}
