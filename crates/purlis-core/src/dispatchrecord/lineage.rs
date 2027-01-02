// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one loader of the dispatch records that say who is above a chat** (#10639): what a merge,
//! a push, a tell, a report, a close and a vouch each ask, loaded once and by the store's summary
//! ([`super::ended`]), so it costs the records on the path and the running ones, however many
//! tasks the project has run.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::Path;

use super::{
    ABOVE_MAX_HOPS, Ledger, Mode, Record, above_by, lineage_allows_under, lineage_merges_under,
};
use crate::forge::createdbranches::Owner;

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
    Dispatches::of(root).lineage(chat, hops)
}

/// **The store as one act reads it** (#10655): listed once, and each record opened once, however
/// many chats the act asks about. A merge asks about the chat that pushed the head and about each
/// chat that vouched for it. Nothing is read before the first question. Never kept past the act.
pub struct Dispatches<'a> {
    root: &'a Path,
    ledger: OnceCell<Ledger>,
    /// The records opened by their id, apart from the running ones, which the ledger holds.
    opened: RefCell<HashMap<String, Opened>>,
}

/// What opening one file of the store found.
#[derive(Clone)]
enum Opened {
    Record(Box<Record>),
    /// Its text, which does not read as a record.
    Unread(String),
    /// It could not be opened.
    Not,
}

impl<'a> Dispatches<'a> {
    pub fn of(root: &'a Path) -> Self {
        Self {
            root,
            ledger: OnceCell::new(),
            opened: RefCell::default(),
        }
    }

    /// The project whose store this is.
    pub fn root(&self) -> &'a Path {
        self.root
    }

    /// [`lineage_of`], from this one reading.
    pub fn lineage(&self, chat: &str, hops: usize) -> Lineage {
        let ledger = self.ledger.get_or_init(|| super::ledger(self.root));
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
            loaded.keep(id, self.opened(id, || unread(self.root, id)));
        }
        let mut climbed = vec![chat.to_owned()];
        while climbed.len() <= loaded.hops {
            let at = &climbed[climbed.len() - 1];
            for id in ledger.ended_worked_by_id(at) {
                let read = || match super::read(self.root, id) {
                    Some(record) => Opened::Record(Box::new(record)),
                    None => unread(self.root, id),
                };
                loaded.keep(id, self.opened(id, read));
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

    /// What `open` finds of record `id`, asked once.
    fn opened(&self, id: &str, open: impl FnOnce() -> Opened) -> Opened {
        self.opened
            .borrow_mut()
            .entry(id.to_owned())
            .or_insert_with(open)
            .clone()
    }

    /// [`link_on`], from this one reading.
    pub fn link_on(&self, parent: &str, child: &str, branch: &str) -> Link {
        self.link(parent, child, branch, false)
    }

    /// [`link_to`], from this one reading.
    pub fn link_to(&self, parent: &str, owner: &Owner, branch: &str) -> Link {
        self.link(parent, &owner.chat, branch, owner.was_given_it())
    }

    fn link(&self, parent: &str, child: &str, branch: &str, given: bool) -> Link {
        let allowed = |link| match link {
            Link::Task(_) if !crate::enforcement::lineage_in_force(self.root) => Link::Denied,
            link => link,
        };
        let near = self.lineage(child, 1);
        let link = match near.link_on(parent, branch) {
            // The records further up are opened only for a chat that may be there.
            Link::Unsaid if !near.above(parent) => {
                let far = self.lineage(child, ABOVE_MAX_HOPS);
                let with_the_key = allowed(far.link_beyond(parent, branch, given));
                if far.above(parent) && !crate::enforcement::merge_lineage_in_force(self.root) {
                    Link::MoreThanOneStep {
                        name: far.name(),
                        the_key_alone: matches!(with_the_key, Link::Task(_)),
                    }
                } else {
                    with_the_key
                }
            }
            link => allowed(link),
        };
        let named = |name| open_name(self.root, child).or(name);
        match link {
            Link::AnotherPersona { name } => Link::AnotherPersona { name: named(name) },
            Link::NotAbove { name } => Link::NotAbove { name: named(name) },
            Link::Unread { name } => Link::Unread { name: named(name) },
            Link::MoreThanOneStep {
                name,
                the_key_alone,
            } => Link::MoreThanOneStep {
                name: named(name),
                the_key_alone,
            },
            link => link,
        }
    }
}

/// The text of record `id`'s file, which does not read as a record, or that it could not be opened.
fn unread(root: &Path, id: &str) -> Opened {
    super::raw(root, id).map_or(Opened::Not, Opened::Unread)
}

impl Lineage {
    fn keep(&mut self, id: &str, opened: Opened) {
        match opened {
            Opened::Record(record) => self.records.push(*record),
            Opened::Unread(text) => self.unread.push((id.to_owned(), text)),
            Opened::Not => self.whole = false,
        }
    }

    /// Whether chat `a` is above the chat this was loaded for, in at most the steps it was loaded
    /// for: [`super::above`]'s answer over the whole store.
    pub fn above(&self, a: &str) -> bool {
        self.whole
            && above_by(
                &self.records,
                &self.links(),
                &self.unread,
                a,
                &self.chat,
                self.hops,
            )
    }

    /// The worker and the asking chat of every dispatch in the store.
    fn links(&self) -> Vec<(&str, &str)> {
        self.links
            .iter()
            .map(|(worker, asker)| (worker.as_str(), asker.as_str()))
            .collect()
    }

    /// Whether every file of the store was read or opened, and none that does not read as a record
    /// names the chat this was loaded for or leaves unsaid which chat worked it: whether
    /// [`Self::above`]'s *no* is what the store says, and not only what it could not.
    pub fn reads(&self) -> bool {
        self.whole
            && !self
                .unread
                .iter()
                .any(|(_, text)| super::may_be_worked_by(text, &self.chat))
    }

    /// Every dispatch the chat this was loaded for worked; `None` where the store does not say
    /// ([`Self::reads`]).
    pub(crate) fn worked(&self) -> Option<Vec<&Record>> {
        self.reads()
            .then(|| super::worked_in(&self.records, &self.chat).collect())
    }

    /// **Whether no dispatch in the store started the chat this was loaded for**, and the store says
    /// so whole ([`Self::reads`]).
    pub fn started_by_no_dispatch(&self) -> bool {
        self.reads() && super::worked_in(&self.records, &self.chat).next().is_none()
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

    /// What the dispatch that gave the chat this was loaded for its task calls it, where one did.
    pub fn name(&self) -> Option<String> {
        super::worked_in(&self.records, &self.chat)
            .last()
            .map(|record| record.worker.chat.name.clone())
    }

    /// **The plain asking-chat chain** (#10649): the chat that asked for this one, the chat that
    /// asked for that one, and so on, nearest first, whatever kind of dispatch each was. It finds
    /// whom to tell, and says nothing of who may do anything ([`Self::above`] does).
    pub fn asked_by(&self) -> Vec<Asked> {
        let mut chain: Vec<Asked> = Vec::new();
        while chain.len() < self.hops {
            let at = chain.last().map_or(self.chat.as_str(), |one| &one.id);
            let asker = super::worked_in(&self.records, at).find_map(|record| {
                Some(Asked {
                    id: record.asker.chat.id.clone()?,
                    name: record.asker.chat.name.clone(),
                })
            });
            match asker {
                Some(asker)
                    if asker.id != self.chat && chain.iter().all(|one| one.id != asker.id) =>
                {
                    chain.push(asker);
                }
                _ => break,
            }
        }
        chain
    }

    /// **Which open chat this one, a task waiting on its request, still waits for a fix from**
    /// (#10649): its asking chat, or one that may wake it ([`Self::above`]). `open` says whether
    /// the chat of an id is open.
    ///
    /// **A record that did not read ends nothing**: where one may name this chat or a chat on
    /// the way up, the answer is [`WaitsFor::NotKnown`].
    pub fn waits_for(&self, open: impl Fn(&str) -> bool) -> WaitsFor {
        let chain = self.asked_by();
        let named = |text: &str| {
            super::may_be_worked_by(text, &self.chat)
                || chain.iter().any(|one| text.contains(&one.id))
        };
        let Some(asker) = chain.first() else {
            return WaitsFor::NotKnown;
        };
        if !self.whole || self.unread.iter().any(|(_, text)| named(text)) {
            return WaitsFor::NotKnown;
        }
        if open(&asker.id) {
            return WaitsFor::ItsAskingChat;
        }
        let still: Vec<&Asked> = chain.iter().filter(|one| open(&one.id)).collect();
        match still.iter().find(|one| self.above(&one.id)) {
            Some(may_wake) => WaitsFor::ChatAbove((*may_wake).clone()),
            None => WaitsFor::Nobody {
                tell: still.first().map(|one| (*one).clone()),
            },
        }
    }

    /// Whether the chat this was loaded for is a task of chat `parent` on `branch`, the branch
    /// purlis cut for it, and whether it has ended. `None` is no link.
    ///
    /// **`parent` must be above it too** ([`Self::above`]): a task the person gave from
    /// `parent`'s tab, or one a second chat gave as well, is not `parent`'s, to merge or to take
    /// up (#10651).
    pub fn task_on(&self, parent: &str, branch: &str) -> Option<TaskOn> {
        if !self.above(parent) {
            return None;
        }
        let (records, unread, chat) = (&self.records, &self.unread, &self.chat);
        if lineage_allows_under(self.whole, records, unread, parent, chat, branch) {
            Some(TaskOn::Ended)
        } else if lineage_merges_under(self.whole, records, unread, parent, chat, branch) {
            Some(TaskOn::Running)
        } else {
            None
        }
    }

    /// **How `parent` stands to the chat this was loaded for, one step below it, on `branch`**:
    /// [`Self::task_on`], and where there is no such link, why, as far as the records show it
    /// plainly. Whether lineage is allowed is its caller's to ask ([`Dispatches::link_on`]).
    fn link_on(&self, parent: &str, branch: &str) -> Link {
        if let Some(task) = self.task_on(parent, branch) {
            return Link::Task(task);
        }
        let chat = self.chat.as_str();
        if !self.reads() {
            return Link::Unread { name: self.name() };
        }
        // A file that names `parent`, or the chat that asked for this one, may be a step between
        // them.
        let between = self.asked_by();
        let doubted =
            |text: &str| text.contains(parent) || between.iter().any(|one| text.contains(&one.id));
        if self.unread.iter().any(|(_, text)| doubted(text)) {
            return Link::Unsaid;
        }
        let worked: Vec<&Record> = super::worked_in(&self.records, chat).collect();
        let by_parent = |r: &Record| r.asker.chat.id.as_deref() == Some(parent);
        if self.above(parent) && worked.iter().any(|r| by_parent(r)) {
            // Cut for one of its tasks, while another runs: not a branch nobody cut.
            let cut = worked
                .iter()
                .any(|r| super::is_task_on(r, parent, chat, branch));
            return if cut { Link::Unsaid } else { Link::NotCut };
        }
        let name = || worked.last().map(|r| r.worker.chat.name.clone());
        let as_another = |r: &Record| {
            r.mode == Mode::Task
                && super::sound(r)
                && by_parent(r)
                && r.asker.chat.persona.is_some()
                && r.persona.is_some()
                && r.asker.chat.persona != r.persona
        };
        if !worked.is_empty() && worked.iter().all(|r| as_another(r)) {
            return Link::AnotherPersona { name: name() };
        }
        if super::comes_back(&self.links(), chat, &[parent]) {
            return Link::Unsaid;
        }
        Link::NotAbove { name: name() }
    }

    /// **How `parent` stands to the chat this was loaded for at any distance it was loaded for**,
    /// with `[merge_lineage]` in force (#10500). The conditions in their order: `parent` is above
    /// it; `branch` is the one purlis cut for the task its own asking chat gave it, **and was not
    /// there before**, or was `given` to it; and that task's records say whether it runs. One step
    /// below, the branch may have been there ([`Self::link_on`]).
    fn link_beyond(&self, parent: &str, branch: &str, given: bool) -> Link {
        let chat = self.chat.as_str();
        if !self.above(parent) {
            let chain = self.asked_by();
            let on_the_way = |text: &str| {
                super::may_be_worked_by(text, chat)
                    || chain
                        .iter()
                        .take_while(|one| one.id != parent)
                        .any(|one| text.contains(&one.id))
            };
            return if !self.whole || self.unread.iter().any(|(_, text)| on_the_way(text)) {
                Link::Unread { name: self.name() }
            } else {
                Link::Unsaid
            };
        }
        let Some(asker) = self.asker() else {
            return Link::Unsaid;
        };
        let cut = super::worked_in(&self.records, chat).any(|r| {
            super::is_task_on(r, asker, chat, branch)
                && (given || r.place.worktree.as_ref().is_some_and(|w| !w.there_before))
        });
        if !cut {
            return Link::NotCut;
        }
        self.task_on(asker, branch).map_or(Link::Unsaid, Link::Task)
    }
}

/// **How a chat stands to the chat that last pushed a branch** ([`link_on`]). Only [`Self::Task`]
/// lets anything through: the rest say why a merge is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Its own task, one step below it, on the branch purlis cut for that task; and with
    /// `[merge_lineage]` in force a task any step below it.
    Task(TaskOn),
    /// A task below it, on a branch purlis did not cut for that task.
    NotCut,
    /// It is above that chat by more than one step, and `[merge_lineage]` is not in force.
    /// `the_key_alone` where a merge of that branch would be [`Self::Task`] if it were.
    MoreThanOneStep {
        name: Option<String>,
        the_key_alone: bool,
    },
    /// [`Self::Task`] but for `[policy] lineage`, which is denied.
    Denied,
    /// A dispatch record that says who is above that chat does not read, or could not be opened.
    Unread { name: Option<String> },
    /// It gave that chat its task, as another persona. `name` is what the person calls it.
    AnotherPersona { name: Option<String> },
    /// No dispatch leads from it to that chat, at any distance.
    NotAbove { name: Option<String> },
    /// None of these plainly: a dispatch of another kind links them, say, or more than
    /// [`ABOVE_MAX_HOPS`] steps.
    Unsaid,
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

/// **How chat `parent` stands to chat `child`, which last pushed `branch`**: what a merge asks, and
/// a merge alone. One step below it, [`task_on`]'s answer. Further below, as far as
/// [`ABOVE_MAX_HOPS`], only with the project's `[merge_lineage]` in force
/// ([`crate::enforcement::merge_lineage_in_force`]).
///
/// Where it is no task of its, the first of these that is why (R-256): whose the head is, then the
/// branch, then whether lineage is allowed. A chat is named as the person named it, where it is
/// open; else by its record.
pub fn link_on(project: &Path, parent: &str, child: &str, branch: &str) -> Link {
    Dispatches::of(project).link_on(parent, child, branch)
}

/// **[`link_on`] of `owner`, the head owner of `branch`** as the record of created branches names
/// it: what a merge asks. A branch given to that very chat counts as cut for it, though it was there
/// before its task (#10672).
pub fn link_to(project: &Path, parent: &str, owner: &Owner, branch: &str) -> Link {
    Dispatches::of(project).link_to(parent, owner, branch)
}

/// What the person calls chat `chat` of `project`, where it is open.
fn open_name(project: &Path, chat: &str) -> Option<String> {
    crate::reopen::read_strictly(project)
        .ok()??
        .chats
        .into_iter()
        .find(|open| open.identity.id.as_deref() == Some(chat))
        .map(|open| open.name)
}
