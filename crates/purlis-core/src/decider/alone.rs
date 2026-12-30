// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a home masks that no window knows yet, and how the next window takes it** (#10619, ADR
//! 0134).
//!
//! A chat may read a value while no window is there. The home masks it, and keeps what it is looked
//! for by ([`Alone`]) until a window takes that as one list, whole or not at all: the window is
//! told that there is one ([`Offer`]), asks for its parts, and says once it keeps them ([`Took`]).
//! Digests alone, in memory alone, as what a window gives its home is. **Each window there takes it
//! itself**: what one of them has the other does not.
//!
//! **What no window can be given** is what its chat is marked for ([`Alone::to_mark`]): a window marks
//! that chat for good, and says so.
//!
//! **A mark on the disk says that a home has either** ([`Mark`]): an empty file, there before the line
//! that told the value is answered, until a window took the list or marked the chat. A host that starts
//! and finds it relies on no masks, as no process knows what the last one did.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::secrets::seen::given::{
    A_PART, FromAHome, List, Masks, Part, learns_under, take_from_a_home,
};

/// The mark's name in the folder of what the app remembers.
const FILE: &str = "not-handed-over";

/// The name of the list that has the home's own key and nothing else ([`Masks::of_the_key`]).
pub const THE_KEY: &str = "the-key";

/// The most digests a home keeps for a window to take.
const DIGESTS_AT_MOST: usize = 256 * 1024;

/// The most parts a list of a home's has, so the most a window asks for.
const PARTS_AT_MOST: usize = DIGESTS_AT_MOST.div_ceil(A_PART);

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

/// A list there is to take, and what it is of.
struct Offered {
    list: List,
    values: Values,
    /// Each link there whose window took it.
    by: BTreeSet<u64>,
}

/// Chats a window is still to mark, for values it can't be given.
struct ToMark {
    chats: BTreeSet<Chat>,
    /// How many times the mark was made for them.
    marks: usize,
    /// One of them closed with nothing to know it by, so no window can mark it.
    stays: bool,
}

/// **What one home knows alone.**
#[derive(Default)]
pub(super) struct Alone {
    /// What the next list has.
    next: Values,
    /// Each list some window there has still to take, the oldest first.
    offered: Vec<Offered>,
    /// Each chat that read a value no window can be given.
    never: BTreeSet<Chat>,
    /// Those of them no window said it marked.
    to_mark: Vec<ToMark>,
}

impl Alone {
    /// `chat` read a value that is looked for by `masks`, for which the mark was made: none, or more
    /// than there is room for, and no window is given it.
    pub(super) fn learns(&mut self, chat: Chat, masks: Option<Masks>) {
        let offered = self.offered.iter().map(|one| one.values.masks.digests());
        let kept = offered.sum::<usize>() + self.next.masks.digests();
        let room = DIGESTS_AT_MOST.saturating_sub(kept);
        match masks.filter(|masks| masks.digests() <= room) {
            Some(masks) => {
                self.next.masks = std::mem::take(&mut self.next.masks).with(masks);
                self.next.chats.insert(chat);
                self.next.marks += 1;
            }
            None => self.is_given_to_none(BTreeSet::from([chat]), 1),
        }
    }

    /// `chats` read values no window can be given, for which the mark was made `marks` times.
    fn is_given_to_none(&mut self, chats: BTreeSet<Chat>, marks: usize) {
        self.never.extend(chats.iter().cloned());
        self.to_mark.push(ToMark {
            stays: chats.is_empty(),
            chats,
            marks,
        });
    }

    /// The list the window on `link` is to take now, where there is one: the same until it takes it.
    pub(super) fn offers(&mut self, link: u64) -> Option<Offer> {
        let is_to_take = |one: &&Offered| !one.by.contains(&link);
        if !self.offered.iter().any(|one| is_to_take(&one)) && self.next.marks > 0 {
            let values = std::mem::take(&mut self.next);
            self.offered.push(Offered {
                list: values.masks.as_a_list(None),
                values,
                by: BTreeSet::new(),
            });
        }
        self.offered.iter().find(is_to_take).map(|one| Offer {
            list: one.list.name.clone(),
            parts: one.list.parts.len(),
        })
    }

    /// Part `at` of the list `name`, where there is that one to take.
    pub(super) fn part(&self, name: &str, at: usize) -> Option<Part> {
        let one = self.offered.iter().find(|one| one.list.name == name)?;
        one.list.parts.get(at).cloned()
    }

    /// The window on `link` said `took` of a list, with the windows on `there` there: how many of the
    /// marks made for it are done with. **The first that takes it is enough for those**, as a process
    /// other than this one has it then; the list stays for the others.
    pub(super) fn took(&mut self, link: u64, took: &Took, there: &BTreeSet<u64>) -> usize {
        let is_it = |one: &Offered| one.list.name == took.list;
        let Some(at) = self.offered.iter().position(is_it) else {
            return 0;
        };
        if took.refused {
            // One that took it before has what this one has not.
            let values = self.offered.remove(at).values;
            self.is_given_to_none(values.chats, values.marks);
            return 0;
        }
        self.offered[at].by.insert(link);
        let marks = std::mem::take(&mut self.offered[at].values.marks);
        self.are_there(there);
        marks
    }

    /// The windows there now are those on `there`: a list that one took and each of them has is let go of.
    pub(super) fn are_there(&mut self, there: &BTreeSet<u64>) {
        self.offered
            .retain(|one| one.by.is_empty() || !there.is_subset(&one.by));
    }

    /// A window marked `chats` for good: how many of the marks made for them are done with.
    pub(super) fn are_marked(&mut self, chats: &[Chat]) -> usize {
        let mut done = 0;
        self.to_mark.retain_mut(|one| {
            one.chats.retain(|chat| !chats.contains(chat));
            let is_over = one.chats.is_empty() && !one.stays;
            if is_over {
                done += one.marks;
            }
            !is_over
        });
        done
    }

    /// Each chat a window is still to mark for good.
    pub(super) fn to_mark(&self) -> BTreeSet<Chat> {
        let every = self.to_mark.iter().flat_map(|one| &one.chats);
        every.cloned().collect()
    }

    /// Each chat that read one the window on `link` is still to take.
    pub(super) fn to_come(&self, link: u64) -> BTreeSet<Chat> {
        let its = self.offered.iter().filter(|one| !one.by.contains(&link));
        let offered = its.flat_map(|one| &one.values.chats);
        offered.chain(&self.next.chats).cloned().collect()
    }

    /// Each chat that read one no window is given: named to each that comes, as each has marks of its own.
    pub(super) fn never(&self) -> &BTreeSet<Chat> {
        &self.never
    }

    /// A chat known by its number `chat` alone closed: the next chat may have that number.
    pub(super) fn closes(&mut self, chat: u32) {
        let it = (chat, None);
        self.never.remove(&it);
        self.next.chats.remove(&it);
        for one in &mut self.offered {
            one.values.chats.remove(&it);
        }
        for one in &mut self.to_mark {
            one.stays |= one.chats.remove(&it);
        }
    }

    /// How many marks were made for what no window took, or marked its chat for.
    pub(super) fn marks(&self) -> usize {
        let offered = self.offered.iter().map(|one| one.values.marks);
        let to_mark = self.to_mark.iter().map(|one| one.marks);
        self.next.marks + offered.sum::<usize>() + to_mark.sum::<usize>()
    }
}

/// **Whether a value is known to a home alone, on the disk**, of every project the process holds.
///
/// **The disk is waited for with nothing held that a window's answer waits on.**
#[derive(Debug, Default)]
pub(super) struct Mark {
    state: Mutex<Marked>,
    /// Held as the file is made or removed.
    on_disk: Mutex<()>,
}

#[derive(Debug, Default)]
struct Marked {
    kept: Kept,
    /// How many values the homes there are have for a window to take.
    alone: usize,
    /// It was there as this process started, or a home ended with such a value: nothing here knows it.
    is_of_one_gone: bool,
}

impl Marked {
    /// Whether the file is to be there.
    fn is_needed(&self) -> bool {
        self.alone > 0 || self.is_of_one_gone
    }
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

    fn changes_the_disk(&self) -> MutexGuard<'_, ()> {
        self.on_disk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A home learned a value no window took: whether the disk says so as this returns.
    pub(super) fn makes(&self) -> bool {
        let dir = {
            let mut state = self.state();
            // Counted first, so none that is done with another removes it from here on.
            state.alone += 1;
            match &state.kept {
                Kept::No => return true,
                Kept::In(dir) => dir.clone(),
                Kept::Nowhere => return false,
            }
        };
        let _one_at_a_time = self.changes_the_disk();
        crate::secrets::seen::make_a_mark(&dir, FILE).is_ok()
    }

    /// A window took `marks` of them, or marked their chats. Called with nothing held.
    pub(super) fn is_done_with(&self, marks: usize) {
        if marks == 0 {
            return;
        }
        {
            let mut state = self.state();
            state.alone = state.alone.saturating_sub(marks);
            if state.is_needed() {
                return;
            }
        }
        let _one_at_a_time = self.changes_the_disk();
        let dir = {
            let state = self.state();
            // Another may have been counted meanwhile, and is made after this.
            match &state.kept {
                Kept::In(dir) if !state.is_needed() => dir.clone(),
                _ => return,
            }
        };
        // One that stays costs the next start its trust, and nothing else.
        let _ = std::fs::remove_file(dir.join(FILE));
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

/// **What this window learns from now on is given its home under that home's own key**
/// ([`learns_under`]), which a window that gave it its masks is given: false where it gives none, as one
/// from before does, or where another home's is in use.
pub fn takes_the_key(asks_for: AsksFor<'_>) -> bool {
    let part = asks_for(THE_KEY, 0).ok();
    let key = part.and_then(|part| Part::whole(&[part]));
    key.is_some_and(|key| learns_under(&key))
}

/// This process, as a window does.
pub fn here(masks: &Masks) -> FromAHome {
    take_from_a_home(masks)
}

/// **Takes the list `offer` names**, and answers what the home is told of it: none where it is to be
/// taken again later, as the home did not give all of it or it is not kept yet. One said to have more
/// parts than a home's has is refused with none asked for.
pub fn takes(offer: &Offer, asks_for: AsksFor<'_>, keeps: Keeps<'_>) -> Option<Took> {
    if offer.parts > PARTS_AT_MOST {
        return Some(Took {
            list: offer.list.clone(),
            refused: true,
        });
    }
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
