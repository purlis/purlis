// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a home masks that no window knows yet, and how the next window takes it** (#10619, ADR
//! 0134).
//!
//! A chat may read a value while no window is there. The home masks it, and keeps what it is looked
//! for by ([`Alone`]) until a window takes that as one list, whole or not at all: the window is
//! told that there is one ([`Offer`]), asks for its parts, and says once it keeps them ([`Took`]).
//! Digests alone, in memory alone, as what a window gives its home is.
//!
//! **A mark on the disk says that a home has such a list** ([`Mark`]): an empty file, there before the
//! line that told the value is answered. A host that starts and finds it relies on no masks, as
//! no process knows what the last one did.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::secrets::seen::given::{FromAHome, List, Masks, Part, take_from_a_home};

/// The mark's name in the folder of what the app remembers.
const FILE: &str = "not-handed-over";

/// The most digests a home keeps for a window to take.
const DIGESTS_AT_MOST: usize = 256 * 1024;

/// A chat, by its number and its id.
pub(super) type Chat = (u32, Option<String>);

/// **A list a home has for a window to take.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Offer {
    pub list: String,
    /// How many parts it has.
    pub parts: usize,
}

/// **What a window made of the list a home offered.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Took {
    pub list: String,
    /// It cannot take it, so its chats may repeat what the window does not know from then on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
}

/// Values no window took, with the chats that read them.
#[derive(Default)]
struct Values {
    masks: Masks,
    chats: BTreeSet<Chat>,
    /// How many times the mark was made for them.
    marks: usize,
}

/// **What one home knows alone.**
#[derive(Default)]
pub(super) struct Alone {
    /// What the next list has.
    next: Values,
    /// The list there is to take, and what it is of.
    offered: Option<(List, Values)>,
    /// Each chat that read a value no window can be given.
    never: BTreeSet<Chat>,
    /// How many times the mark was made for those: they are never handed over.
    marks_that_stay: usize,
}

impl Alone {
    /// `chat` read a value that is looked for by `masks`, for which the mark was made: none, or more
    /// than there is room for, and no window is given it.
    pub(super) fn learns(&mut self, chat: Chat, masks: Option<Masks>) {
        let room = DIGESTS_AT_MOST.saturating_sub(self.next.masks.digests());
        match masks.filter(|masks| masks.digests() <= room) {
            Some(masks) => {
                self.next.masks = std::mem::take(&mut self.next.masks).with(masks);
                self.next.chats.insert(chat);
                self.next.marks += 1;
            }
            None => {
                self.never.insert(chat);
                self.marks_that_stay += 1;
            }
        }
    }

    /// The list a window is to take now, where there is one: the same until one takes it.
    pub(super) fn offers(&mut self) -> Option<Offer> {
        if self.offered.is_none() && self.next.marks > 0 {
            let values = std::mem::take(&mut self.next);
            self.offered = Some((values.masks.as_a_list(None), values));
        }
        self.offered.as_ref().map(|(list, _)| Offer {
            list: list.name.clone(),
            parts: list.parts.len(),
        })
    }

    /// Part `at` of the list `name`, where that is the one offered.
    pub(super) fn part(&self, name: &str, at: usize) -> Option<Part> {
        let (list, _) = self.offered.as_ref()?;
        (list.name == name)
            .then(|| list.parts.get(at).cloned())
            .flatten()
    }

    /// A window said `took` of the list: how many of the marks made for it are done with.
    pub(super) fn took(&mut self, took: &Took) -> usize {
        let is_it = |offered: &mut (List, Values)| offered.0.name == took.list;
        let Some((_, values)) = self.offered.take_if(is_it) else {
            return 0;
        };
        if took.refused {
            self.never.extend(values.chats);
            self.marks_that_stay += values.marks;
            return 0;
        }
        values.marks
    }

    /// Each chat that read one a window is still to take.
    pub(super) fn to_come(&self) -> BTreeSet<Chat> {
        let offered = self.offered.iter().flat_map(|(_, values)| &values.chats);
        offered.chain(&self.next.chats).cloned().collect()
    }

    /// Each chat that read one no window is given.
    pub(super) fn never(&self) -> &BTreeSet<Chat> {
        &self.never
    }

    /// A chat known by its number `chat` alone closed: the next chat may have that number.
    pub(super) fn closes(&mut self, chat: u32) {
        let it = (chat, None);
        self.never.remove(&it);
        self.next.chats.remove(&it);
        if let Some((_, values)) = &mut self.offered {
            values.chats.remove(&it);
        }
    }

    /// How many marks were made for what no window took.
    pub(super) fn marks(&self) -> usize {
        let offered = self.offered.as_ref().map_or(0, |(_, values)| values.marks);
        self.next.marks + offered + self.marks_that_stay
    }
}

/// **Whether a value is known to a home alone, on the disk**, of every project the process holds.
#[derive(Debug, Default)]
pub(super) struct Mark {
    state: Mutex<Marked>,
}

#[derive(Debug, Default)]
struct Marked {
    kept: Kept,
    /// How many values the homes there are have for a window to take.
    alone: usize,
    /// It was there as this process started, or a home ended with such a value: nothing here knows it.
    is_of_one_gone: bool,
}

/// Where the mark is.
#[derive(Debug, Default)]
enum Kept {
    /// Nowhere: this process says nothing to the next.
    #[default]
    No,
    /// In this folder.
    In(PathBuf),
    /// Nowhere there is, though it is to be kept.
    Nowhere,
}

impl Mark {
    fn state(&self) -> MutexGuard<'_, Marked> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The mark is in `dir` from now on, where one from before may be. Said once: again, nothing
    /// changes.
    pub(super) fn is_kept_in(&self, dir: Option<PathBuf>) {
        let mut state = self.state();
        if !matches!(state.kept, Kept::No) {
            return;
        }
        state.kept = match dir {
            Some(dir) => {
                // One that cannot be looked for may be there.
                let found = std::fs::symlink_metadata(dir.join(FILE));
                let none = found.is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound);
                state.is_of_one_gone |= !none;
                Kept::In(dir)
            }
            None => Kept::Nowhere,
        };
    }

    /// A home learned a value no window took: whether the disk says so as this returns.
    pub(super) fn makes(&self) -> bool {
        let mut state = self.state();
        state.alone += 1;
        match &state.kept {
            Kept::No => true,
            Kept::In(dir) => crate::secrets::seen::make_a_mark(dir, FILE).is_ok(),
            Kept::Nowhere => false,
        }
    }

    /// A window took `marks` of them.
    pub(super) fn is_done_with(&self, marks: usize) {
        if marks == 0 {
            return;
        }
        let mut state = self.state();
        state.alone = state.alone.saturating_sub(marks);
        if state.alone == 0
            && !state.is_of_one_gone
            && let Kept::In(dir) = &state.kept
        {
            // One that stays costs the next start its trust, and nothing else.
            let _ = std::fs::remove_file(dir.join(FILE));
        }
    }

    /// A home ends with `marks` of them that no window took.
    pub(super) fn is_left_with(&self, marks: usize) {
        if marks > 0 {
            let mut state = self.state();
            state.alone = state.alone.saturating_sub(marks);
            state.is_of_one_gone = true;
        }
    }

    /// Whether a value may be known to no process there is.
    pub(super) fn is_of_one_gone(&self) -> bool {
        self.state().is_of_one_gone
    }
}

/// Asks the home for one part of a list, by the list's name and the part's place.
pub type AsksFor<'a> = &'a dyn Fn(&str, usize) -> Result<Part, String>;

/// Keeps what a home knew alone, in this process.
pub type Keeps<'a> = &'a dyn Fn(&Masks) -> FromAHome;

/// This process, as a window does.
pub fn here(masks: &Masks) -> FromAHome {
    take_from_a_home(masks)
}

/// **Takes the list `offer` names**, and answers what the home is told of it: none where it is to be
/// taken again later, as the home did not give all of it or it is not kept yet.
pub fn takes(offer: &Offer, asks_for: AsksFor<'_>, keeps: Keeps<'_>) -> Option<Took> {
    let mut parts = Vec::new();
    for at in 0..offer.parts {
        parts.push(asks_for(&offer.list, at).ok()?);
    }
    let whole = Part::whole(&parts).filter(|_| parts.iter().all(|one| one.is_of(&offer.list)));
    let refused = match whole.map_or(FromAHome::Refused, |masks| keeps(&masks)) {
        FromAHome::Kept => false,
        FromAHome::Refused => true,
        FromAHome::NotWritten => return None,
    };
    Some(Took {
        list: offer.list.clone(),
        refused,
    })
}

#[cfg(test)]
#[path = "alone_tests.rs"]
mod tests;
