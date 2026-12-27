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
use crate::dispatchrecord::Record;
use crate::reopen::Chat;

/// The lineage root of chat `id` in the project at `root`, whose open chats are `open`. `None`
/// where the app's records do not say.
pub fn read(root: &Path, open: &[Chat], id: &str) -> Option<String> {
    // A store that does not read is not one that says no chat has closed.
    let closed = crate::chatrecords::every_strictly(root)?;
    let mut kept = Kept {
        open,
        closed: &closed,
        records: &[],
        unread: &[],
    };
    // Nearly always on the chat's own record: the dispatch records are read only for a walk.
    if let Some(found) = kept.root_of(id) {
        return Some(found);
    }
    let records = crate::dispatchrecord::list(root);
    let unread = crate::dispatchrecord::unread(root);
    kept.records = &records;
    kept.unread = &unread;
    kept.root_of(id)
}

/// `named`, the lineage root a closed chat's record names, where the app still knows it for one:
/// for a chat started again from that record, whose root is copied and not looked for ([`read`]).
pub fn standing(root: &Path, open: &[Chat], named: &str) -> Option<String> {
    let closed = crate::chatrecords::every_strictly(root)?;
    Kept {
        open,
        closed: &closed,
        records: &[],
        unread: &[],
    }
    .standing(named)
}

/// What the app keeps of a project's chats and dispatches.
struct Kept<'a> {
    open: &'a [Chat],
    closed: &'a [ChatRecord],
    records: &'a [Record],
    unread: &'a [(String, String)],
}

impl<'a> Kept<'a> {
    fn root_of(&self, id: &str) -> Option<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut at = id;
        while !seen.contains(&at) {
            seen.push(at);
            if let Some(chat) = self.chat(at) {
                if let Some(root) = chat.lineage_root() {
                    return self.standing(root);
                }
                // It came from another chat, and which lineage that was in is not known. Who
                // asked for this one says nothing of it.
                if chat.identity.root.is_some() || chat.identity.resumed_from.is_some() {
                    return None;
                }
            }
            at = self.asker_of(at)?;
        }
        None
    }

    /// `root`, as a chat's record names it, where the chat of that id is open or its closed
    /// record is kept, and says it is one. A chat resumed or reopened before roots were carried
    /// gave what it dispatched its own id, and a copied project gives its open chats new ids and
    /// leaves the old ones in its closed chats' records, so **a chat nothing is known of is no
    /// root**.
    fn standing(&self, root: &str) -> Option<String> {
        let chat = self.chat(root)?;
        if chat.from.is_some() {
            return None;
        }
        chat.lineage_root().map(str::to_owned)
    }

    fn chat(&self, id: &str) -> Option<&'a Chat> {
        self.open
            .iter()
            .find(|chat| chat.identity.id.as_deref() == Some(id))
            .or_else(|| crate::chatrecords::of_id(self.closed, id)?.chat.as_ref())
    }

    /// The one chat every dispatch that chat `id` worked names as its asker. `None` where there
    /// is none, where they disagree, and where a record that names the chat does not read.
    fn asker_of(&self, id: &str) -> Option<&'a str> {
        if self.unread.iter().any(|(_, text)| text.contains(id)) {
            return None;
        }
        let mut asker = None;
        for record in self
            .records
            .iter()
            .filter(|record| record.worker.chat.id.as_deref() == Some(id))
        {
            let Some(by) = record.asker.chat.id.as_deref() else {
                continue;
            };
            if asker.is_some_and(|other| other != by) {
                return None;
            }
            asker = Some(by);
        }
        asker
    }
}

#[cfg(test)]
#[path = "lineageroot_tests.rs"]
mod tests;
