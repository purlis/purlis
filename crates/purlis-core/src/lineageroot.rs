// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lineage root of a chat, open or closed, by its id** (#10640): what a chat started from
//! it by Resume or Reopen carries ([`crate::reopen::CarriedRoot`]).
//!
//! An open chat's root is on its own record ([`crate::reopen::Chat::lineage_root`]), and so is a
//! closed one's while its record is kept ([`crate::chatrecords`]). A task dispatched before roots
//! were kept has none on either: its root is that of the chat that asked for it, found by the
//! dispatch records ([`crate::dispatchrecord`]), hop by hop.
//!
//! **That walk is not [`crate::dispatchrecord::above`].** It takes every dispatch, whatever its
//! mode, persona or workspace and whoever pressed for it, because each of them is in its asking
//! chat's lineage. It answers which lineage, never who is above whom.
//!
//! **It fails closed: what the app's records do not show plainly is no root.** A chat with no
//! root is never one of another lineage.

use std::path::Path;

use crate::chatrecords::ChatRecord;
use crate::dispatchrecord::Dispatches;
use crate::reopen::{Chat, Mode};

/// The lineage root of chat `id` in the project at `root`, whose open chats are `open`. `None`
/// where the app's records do not say.
pub fn read(root: &Path, open: &[Chat], id: &str) -> Option<String> {
    Kept::read(root, open)?.root_of(&Dispatches::of(root), id)
}

/// `named`, the lineage root a closed chat's record names, where the app still knows it for one:
/// for a chat started again from that record, whose root is copied and not looked for ([`read`]).
pub fn standing(root: &Path, open: &[Chat], named: &str) -> Option<String> {
    Kept::read(root, open)?.standing(named)
}

/// **Whether chat `id` works for a task**: it is one, started by a dispatch that waits on its
/// report, or a handoff opened by one, however far up (`guards.issues`). A chat the person
/// started, and a handoff of theirs, are not. Read from the app's own records of the project at
/// `root`, whose open chats are `open`; a chat above that has ended is read from its kept record.
///
/// **What the records do not show is a yes**: a chat they do not hold, and a handoff whose asker
/// is not named or not found, or ended and was itself started by a dispatch. A task is told by
/// its own record alone, so no ended or unknown parent changes it.
pub fn works_for_a_task(root: &Path, open: &[Chat], id: &str) -> bool {
    // A store of closed chats that does not read leaves only the open ones, and the rest unknown.
    let kept = Kept::read(root, open).unwrap_or(Kept {
        open,
        closed: Vec::new(),
    });
    let mut seen: Vec<&str> = Vec::new();
    let mut at = id;
    while !seen.contains(&at) {
        seen.push(at);
        let Some(chat) = kept.chat(at) else {
            return true;
        };
        let Some(from) = chat.from.as_ref() else {
            // A closed chat's record keeps that a dispatch started it and not which kind
            // ([`crate::chatrecords::for_a_reopen`]), so an ended asker of that sort may have
            // been a task. The chat asking, and an asker still open, are ones the person
            // reopened: theirs.
            let open = open
                .iter()
                .any(|one| one.identity.id.as_deref() == Some(at));
            return at != id && !open && chat.reopened.is_some();
        };
        if from.mode == Mode::Task {
            return true;
        }
        // A handoff the person started from a chat's tab is theirs, whatever that chat is.
        if from.by_person {
            return false;
        }
        match from.id.as_deref() {
            Some(asker) => at = asker,
            None => return true,
        }
    }
    true
}

/// **What the app keeps of a project's chats**, open and closed, for an act that asks after
/// several of them (#10660): the store of closed ones is read once, and never kept past the act.
pub struct Kept<'a> {
    open: &'a [Chat],
    closed: Vec<ChatRecord>,
}

impl<'a> Kept<'a> {
    /// Of the project at `root`, whose open chats are `open`. `None` where the store of closed
    /// ones does not read, which is never one that says no chat has closed.
    pub fn read(root: &Path, open: &'a [Chat]) -> Option<Self> {
        Some(Self {
            open,
            closed: crate::chatrecords::every_strictly(root)?,
        })
    }

    /// [`read`], with the project's dispatch records as `dispatches` reads them.
    pub fn root_of(&self, dispatches: &Dispatches<'_>, id: &str) -> Option<String> {
        let mut seen: Vec<String> = Vec::new();
        let mut at = id.to_owned();
        while !seen.contains(&at) {
            if let Some(chat) = self.chat(&at) {
                if let Some(root) = chat.lineage_root() {
                    return self.standing(root);
                }
                // It came from another chat, and which lineage that was in is not known. Who
                // asked for this one says nothing of it.
                if chat.identity.root.is_some() || chat.identity.resumed_from.is_some() {
                    return None;
                }
            }
            // Nearly every chat has its root on its own record: the dispatch records are read only
            // here, one step up, and none is an answer where any of them could not be opened.
            let asker = dispatches.lineage(&at, 1).asker()?.to_owned();
            seen.push(std::mem::replace(&mut at, asker));
        }
        None
    }

    /// `root`, as a chat's record names it, where the chat of that id is open or its closed
    /// record is kept, and **that chat's own root is itself**. A chat resumed or reopened before
    /// roots were carried gave what it dispatched its own id, and a copied project gives its open
    /// chats new ids and leaves the old ones in its closed chats' records, so a chat nothing is
    /// known of is no root, and nor is one that names another.
    fn standing(&self, root: &str) -> Option<String> {
        let chat = self.chat(root)?;
        (chat.from.is_none() && chat.lineage_root() == Some(root)).then(|| root.to_owned())
    }

    /// Chat `id`, open or as it closed.
    pub fn chat(&self, id: &str) -> Option<&Chat> {
        self.open
            .iter()
            .find(|chat| chat.identity.id.as_deref() == Some(id))
            .or_else(|| self.closed(id)?.chat.as_ref())
    }

    /// The record of chat `id`'s close, where no chat goes on from it under another id. A chat
    /// reopened keeps its id and the record of its close stays, so in a copy of the project, where
    /// the open one is given a new id, that record names the original (#10655).
    fn closed(&self, id: &str) -> Option<&ChatRecord> {
        let record = crate::chatrecords::of_id(&self.closed, id)?;
        let since = self.closed.iter().filter_map(|closed| closed.chat.as_ref());
        let goes_on = self
            .open
            .iter()
            .chain(since)
            .any(|chat| goes_on_under_another_id(chat, record));
        (!goes_on).then_some(record)
    }
}

/// **Whether `chat` is the chat `record` is of, under an id it was given since.** By the ids it had
/// before its project was copied ([`crate::reopen::Identity::copied_from`]); or, in a copy an older
/// build made, which wrote none, by the conversation it is in, unless it says it resumed another
/// chat's. Never by its number, which may be dealt again once the chat that had it closes (#6740).
fn goes_on_under_another_id(chat: &Chat, record: &ChatRecord) -> bool {
    if chat.identity.id.as_deref() == Some(record.id.as_str()) {
        return false;
    }
    let its_conversation = record.chat.as_ref().and_then(|was| was.resume.as_ref());
    chat.identity.copied_from.contains(&record.id)
        || (chat.identity.resumed_from.is_none()
            && its_conversation.is_some()
            && chat.resume.as_ref() == its_conversation)
}

#[cfg(test)]
#[path = "lineageroot_tests.rs"]
mod tests;
