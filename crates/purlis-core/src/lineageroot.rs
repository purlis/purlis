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
use crate::reopen::Chat;

/// The lineage root of chat `id` in the project at `root`, whose open chats are `open`. `None`
/// where the app's records do not say.
pub fn read(root: &Path, open: &[Chat], id: &str) -> Option<String> {
    read_in(&Dispatches::of(root), open, id)
}

/// [`read`], with the project's dispatch records as `dispatches` reads them.
pub fn read_in(dispatches: &Dispatches<'_>, open: &[Chat], id: &str) -> Option<String> {
    kept(dispatches.root(), open)?.root_of(dispatches, id)
}

/// `named`, the lineage root a closed chat's record names, where the app still knows it for one:
/// for a chat started again from that record, whose root is copied and not looked for ([`read`]).
pub fn standing(root: &Path, open: &[Chat], named: &str) -> Option<String> {
    kept(root, open)?.standing(named)
}

/// What the app keeps of the project at `root`'s chats. `None` where the store of closed ones does
/// not read, which is never one that says no chat has closed.
fn kept<'a>(root: &Path, open: &'a [Chat]) -> Option<Kept<'a>> {
    Some(Kept {
        open,
        closed: crate::chatrecords::every_strictly(root)?,
    })
}

struct Kept<'a> {
    open: &'a [Chat],
    closed: Vec<ChatRecord>,
}

impl Kept<'_> {
    fn root_of(&self, dispatches: &Dispatches<'_>, id: &str) -> Option<String> {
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

    fn chat(&self, id: &str) -> Option<&Chat> {
        self.open
            .iter()
            .find(|chat| chat.identity.id.as_deref() == Some(id))
            .or_else(|| self.closed(id)?.chat.as_ref())
    }

    /// The record of chat `id`'s close, where no open chat goes on from it under another id. A
    /// chat reopened keeps its id and the record of its close stays, so in a copy of the project,
    /// where the open one is given a new id, that record names the original (#10655). They are one
    /// chat by its number, which the project deals once.
    fn closed(&self, id: &str) -> Option<&ChatRecord> {
        let record = crate::chatrecords::of_id(&self.closed, id)?;
        let goes_on = self.open.iter().any(|chat| {
            chat.number == Some(record.number) || chat.earlier.contains(&record.number)
        });
        (!goes_on).then_some(record)
    }
}

#[cfg(test)]
#[path = "lineageroot_tests.rs"]
mod tests;
