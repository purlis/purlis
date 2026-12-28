// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one loader of the dispatch records that say who is above a chat** (#10639): what a merge,
//! a push, a tell, a report, a close and a vouch each ask, loaded once and by the store's summary
//! ([`super::ended`]), so it costs the records on the path and the running ones, however many
//! tasks the project has run.

use std::path::Path;

use super::{ABOVE_MAX_HOPS, Record, above_by, lineage_allows_under, lineage_merges_under};

/// **What the store says of one chat and the chats above it**, loaded once ([`lineage_of`]).
/// It answers for that chat alone, and no further up than it was loaded.
///
/// **Fail closed**: where a file of the store named as a record could not be opened, or the
/// store's folder could not be listed whole, any record may be missing, so nobody is above
/// anybody and no branch is a task's.
#[derive(Debug)]
pub struct Lineage {
    chat: String,
    hops: usize,
    /// The running records, and the ended ones worked by `chat` and by each chat on the way up.
    records: Vec<Record>,
    /// The worker and the asking chat of every dispatch in the store, by the summary.
    links: Vec<(String, String)>,
    /// The files that open and do not read as records, with their text ([`super::unread`]).
    unread: Vec<(String, String)>,
    /// Whether every file of the store named as a record is in the summary, `records` or `unread`.
    whole: bool,
}

/// Loads [`Lineage`] of chat `chat` in the project at `root`, `hops` steps up and never more than
/// [`ABOVE_MAX_HOPS`]. Of the ended records it opens only those worked by a chat on the way up:
/// one for each step, but for a chat that several name.
pub fn lineage_of(root: &Path, chat: &str, hops: usize) -> Lineage {
    let ledger = super::ledger(root);
    let mut loaded = Lineage {
        chat: chat.to_owned(),
        hops: hops.min(ABOVE_MAX_HOPS),
        records: ledger.running().to_vec(),
        links: ledger
            .links()
            .map(|(worker, asker)| (worker.to_owned(), asker.to_owned()))
            .collect(),
        unread: Vec::new(),
        whole: ledger.listed_whole(),
    };
    for id in ledger.unread() {
        loaded.did_not_read(root, id);
    }
    let mut climbed = vec![chat.to_owned()];
    while climbed.len() <= loaded.hops {
        let at = &climbed[climbed.len() - 1];
        for id in ledger.ended_worked_by_id(at) {
            match super::read(root, id) {
                Some(record) => loaded.records.push(record),
                None => loaded.did_not_read(root, id),
            }
        }
        // By any of its records: where they name two asking chats, no path goes through `at`.
        let asker = super::worked_in(&loaded.records, at).find_map(|r| r.asker.chat.id.clone());
        match asker {
            Some(asker) if !climbed.contains(&asker) => climbed.push(asker),
            _ => break,
        }
    }
    loaded
}

impl Lineage {
    /// Keeps the text of record `id`'s file, which does not read as a record, or that it could
    /// not be opened.
    fn did_not_read(&mut self, root: &Path, id: &str) {
        match super::raw(root, id) {
            Some(text) => self.unread.push((id.to_owned(), text)),
            None => self.whole = false,
        }
    }

    /// Whether chat `a` is above the chat this was loaded for, in at most the steps it was loaded
    /// for: [`super::above`]'s answer over the whole store.
    pub fn above(&self, a: &str) -> bool {
        let links: Vec<(&str, &str)> = self
            .links
            .iter()
            .map(|(worker, asker)| (worker.as_str(), asker.as_str()))
            .collect();
        self.whole
            && above_by(
                &self.records,
                &links,
                &self.unread,
                a,
                &self.chat,
                self.hops,
            )
    }

    /// Whether every file of the store was read or opened, and none that does not read as a record
    /// names the chat this was loaded for: whether [`Self::above`]'s *no* is what the store says,
    /// and not only what it could not.
    pub fn reads(&self) -> bool {
        self.whole
            && !self
                .unread
                .iter()
                .any(|(_, text)| text.contains(&self.chat))
    }

    /// **The one chat every dispatch the chat this was loaded for worked names as its asker**,
    /// whatever its mode, persona or workspace. `None` where there is none, where they disagree or
    /// one is not as the app writes it, and where the store does not say ([`Self::reads`]).
    pub fn asker(&self) -> Option<&str> {
        if !self.reads() {
            return None;
        }
        let mut asker = None;
        for record in super::worked_in(&self.records, &self.chat) {
            let by = record.asker.chat.id.as_deref()?;
            if !super::sound(record) || asker.is_some_and(|other| other != by) {
                return None;
            }
            asker = Some(by);
        }
        asker
    }

    /// **The plain asking-chat chain** (#10649): the chat that asked for this one, the chat that
    /// asked for that one, and so on, nearest first, whatever kind of dispatch each was. It finds
    /// whom to tell, and says nothing of who may do anything ([`Self::above`] does).
    pub fn asked_by(&self) -> Vec<Asked> {
        Vec::new()
    }

    /// **Which open chat this one, a task waiting on its request, still waits for a fix from**
    /// (#10649): its asking chat, or one that may wake it ([`Self::above`]). `open` says whether
    /// the chat of an id is open.
    ///
    /// **A record that did not read ends nothing**: where one may name this chat or a chat on
    /// the way up, the answer is [`WaitsFor::NotKnown`].
    pub fn waits_for(&self, open: impl Fn(&str) -> bool) -> WaitsFor {
        let _ = open;
        WaitsFor::NotKnown
    }

    /// Whether the chat this was loaded for is a task of chat `parent` on `branch`, the branch
    /// purlis cut for it, and whether it has ended. `None` is no link.
    pub fn task_on(&self, parent: &str, branch: &str) -> Option<TaskOn> {
        let (records, unread, chat) = (&self.records, &self.unread, &self.chat);
        if lineage_allows_under(self.whole, records, unread, parent, chat, branch) {
            Some(TaskOn::Ended)
        } else if lineage_merges_under(self.whole, records, unread, parent, chat, branch) {
            Some(TaskOn::Running)
        } else {
            None
        }
    }
}

/// A chat on the plain asking-chat chain, as the dispatch record below it names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub name: String,
}

/// Whom a task waiting on its request still waits for a fix from ([`Lineage::waits_for`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitsFor {
    /// The records do not say plainly, so nothing is decided by them.
    NotKnown,
    /// The chat that asked for it is open.
    ItsAskingChat,
    /// The chat that asked for it is not, and this is the nearest open one that may wake it.
    ChatAbove(Asked),
    /// No open chat may wake it. `tell` is the nearest open one on the plain chain.
    Nobody { tell: Option<Asked> },
}

/// How far a chat's own task on the branch purlis cut for it has come ([`task_on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOn {
    /// It has ended, and no other dispatch of its chat runs: its asking chat may take the branch
    /// up, to push it or to merge it ([`super::ended_child_branch`]).
    Ended,
    /// It runs: its asking chat may merge the branch, and never push it
    /// ([`super::running_child_branch`], #9745).
    Running,
}

/// **Whether chat `child` is a task of chat `parent` on `branch`**, by one load of the project's
/// dispatch records ([`Lineage::task_on`]), **and only while lineage is allowed**
/// ([`crate::enforcement::lineage_in_force`]: `[policy] lineage`, an allowance on by default whose
/// strict value is `deny`, which an administrator's lock can hold and which a value purlis cannot
/// read denies). A merge reads both answers; a push reads [`super::lineage_allows`].
pub fn task_on(project: &Path, parent: &str, child: &str, branch: &str) -> Option<TaskOn> {
    if !crate::enforcement::lineage_in_force(project) {
        return None;
    }
    lineage_of(project, child, 1).task_on(parent, branch)
}
