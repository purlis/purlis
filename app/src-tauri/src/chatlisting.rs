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
mod tests;
