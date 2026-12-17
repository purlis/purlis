// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What "Ask <persona>…" is told of the places its task could work** (#9733, #3912), in one
//! answer: whether the persona works on a branch of its own by default, and whether one can be
//! cut where the asking chat works. The window reads no folder and guesses none of it, so what
//! the dialog offers is what the core would do ([`purlis_core::dispatchplace`]).

use purlis_core::dispatchplace::{self, BranchThere};

use crate::planes::{Held, PlaneId, Planes};

/// Whether a branch of its own can be cut somewhere, and from which repo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskBranch {
    /// The repos a branch can be cut from, by their clones' names: with two or more, the
    /// person says which.
    pub repos: Vec<String>,
    /// The repo the asking chat itself works in, whose branch is cut from where it stands.
    pub stands_in: Option<String>,
    /// Why no branch can be cut there, in the window's words.
    pub refused: Option<String>,
}

impl From<BranchThere> for AskBranch {
    fn from(there: BranchThere) -> Self {
        Self {
            repos: there.repos,
            stands_in: there.stands_in,
            refused: there.refused.map(|refused| refused.in_window()),
        }
    }
}

/// What the "Ask <persona>…" dialog is told of where its task could work.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskPlaces {
    /// Whether the persona works on a branch of its own unless the person chooses otherwise
    /// (`dispatch-isolation: worktree`).
    pub isolates: bool,
    /// A branch of its own where the asking chat works.
    pub branch: AskBranch,
}

/// [`AskPlaces`] for `persona`, asked from chat `session`'s tab.
pub(crate) fn places(held: &Held, session: u32, persona: &str) -> Result<AskPlaces, String> {
    let root = held.root();
    let asking = held
        .chats()
        .recorded_chat(session)
        .ok_or_else(|| format!("chat {session} is not one this app has open"))?;
    Ok(AskPlaces {
        isolates: dispatchplace::isolates(root, persona),
        branch: dispatchplace::branch_here(root, asking.cwd.as_deref()).into(),
    })
}

/// What **Ask <persona>…** from chat `session`'s tab is told of where the task could work:
/// whether `persona` works on a branch of its own by default, and whether one can be cut. It
/// starts nothing and changes nothing.
///
/// Off the window's thread: it reads the persona's definition and the workspace's folders.
#[tauri::command]
#[specta::specta]
pub(crate) async fn ask_places(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    persona: String,
) -> Result<AskPlaces, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "ask_places",
        "reading where the task could work",
        move || places(&held, session, &persona),
    )
    .await
}
