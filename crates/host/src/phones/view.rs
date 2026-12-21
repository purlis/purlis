// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What every phone is shown, and the revision it is at** (#9758, ADR 0135 §2 and §3): one view
//! for all of them, derived from what the host holds now and kept in memory only.
//!
//! The view is compared with what the host holds whenever that may have moved
//! ([`View::refreshed`]), and each difference is one change at the next revision. A phone that
//! comes back names the last revision it holds and is sent the changes since, or a new snapshot
//! where they are no longer here.

use std::collections::{BTreeMap, VecDeque};

use purlis_client_protocol::{
    AskShown, Change, ChatShown, Cursor, FinishedShown, Marks, Moved, ProjectShown, Snapshot,
};

/// The most changes kept for a phone that comes back.
const MOST_CHANGES: usize = 512;

type AskKey = (String, String);

pub(crate) struct View {
    /// Made anew each time the host starts.
    epoch: String,
    revision: u64,
    chats: BTreeMap<String, ChatShown>,
    asks: BTreeMap<AskKey, AskShown>,
    /// Each chat that finished a turn, by its id (#9913).
    finished: BTreeMap<String, FinishedShown>,
    marks: Marks,
    /// Each project a window shows, by its id (#10098).
    projects: Vec<ProjectShown>,
    changes: VecDeque<(u64, Moved)>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            epoch: ulid::Ulid::generate().to_string(),
            revision: 0,
            chats: BTreeMap::new(),
            asks: BTreeMap::new(),
            finished: BTreeMap::new(),
            marks: Marks::default(),
            projects: Vec::new(),
            changes: VecDeque::new(),
        }
    }
}

impl View {
    /// The life of the host this view was made in.
    pub(crate) fn epoch(&self) -> &str {
        &self.epoch
    }

    /// **Brings the view to what the host holds now**, with the finished work, the person's
    /// marks (#9913) and the projects (#10098) the windows said, `answered` saying who answered
    /// an ask that waits no more, where anyone did.
    pub(crate) fn refreshed(
        &mut self,
        chats: Vec<ChatShown>,
        asks: Vec<AskShown>,
        finished: Vec<FinishedShown>,
        marks: Marks,
        mut projects: Vec<ProjectShown>,
        answered: impl Fn(&str, &str) -> Option<String>,
    ) {
        projects.sort_by(|a, b| a.project.cmp(&b.project));
        let finished: BTreeMap<String, FinishedShown> = finished
            .into_iter()
            .map(|one| (one.chat.clone(), one))
            .collect();
        let chats: BTreeMap<String, ChatShown> = chats
            .into_iter()
            .map(|chat| (chat.chat.clone(), chat))
            .collect();
        let asks: BTreeMap<AskKey, AskShown> = asks
            .into_iter()
            .map(|ask| ((ask.project.clone(), ask.ask.clone()), ask))
            .collect();
        let mut moved = Vec::new();
        for ((project, ask), _) in self.asks.iter().filter(|(key, _)| !asks.contains_key(*key)) {
            moved.push(Moved::AskGone {
                project: project.clone(),
                ask: ask.clone(),
                by: answered(project, ask),
            });
        }
        for chat in self.chats.keys().filter(|chat| !chats.contains_key(*chat)) {
            moved.push(Moved::ChatGone { chat: chat.clone() });
        }
        for (key, chat) in &chats {
            if self.chats.get(key) != Some(chat) {
                moved.push(Moved::Chat(Box::new(chat.clone())));
            }
        }
        for (key, ask) in &asks {
            if self.asks.get(key) != Some(ask) {
                moved.push(Moved::Ask(Box::new(ask.clone())));
            }
        }
        for chat in self
            .finished
            .keys()
            .filter(|chat| !finished.contains_key(*chat))
        {
            moved.push(Moved::FinishedGone { chat: chat.clone() });
        }
        for (key, one) in &finished {
            if self.finished.get(key) != Some(one) {
                moved.push(Moved::Finished(Box::new(one.clone())));
            }
        }
        if marks != self.marks {
            moved.push(Moved::Marks(marks.clone()));
        }
        if projects != self.projects {
            moved.push(Moved::Projects(projects.clone()));
        }
        self.chats = chats;
        self.asks = asks;
        self.finished = finished;
        self.marks = marks;
        self.projects = projects;
        for one in moved {
            self.revision += 1;
            self.changes.push_back((self.revision, one));
        }
        while self.changes.len() > MOST_CHANGES {
            self.changes.pop_front();
        }
    }

    /// The revision it is at.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// The revision `cursor` is at, where a phone of the home `home` may continue from it.
    pub(crate) fn continues(&self, home: &str, cursor: &Cursor) -> Option<u64> {
        (cursor.home == home && cursor.epoch == self.epoch && cursor.revision <= self.revision)
            .then_some(cursor.revision)
    }

    /// Each change after `revision`, in order, or none where some are no longer kept.
    pub(crate) fn since(&self, revision: u64, now: u64) -> Option<Vec<Change>> {
        let oldest = self
            .changes
            .front()
            .map_or(self.revision + 1, |(first, _)| *first);
        if revision.saturating_add(1) < oldest {
            return None;
        }
        Some(
            self.changes
                .iter()
                .filter(|(at, _)| *at > revision)
                .map(|(at, moved)| Change {
                    epoch: self.epoch.clone(),
                    revision: *at,
                    now,
                    moved: moved.clone(),
                })
                .collect(),
        )
    }

    /// The home's time, with nothing moved.
    pub(crate) fn nothing(&self, now: u64) -> Change {
        Change {
            epoch: self.epoch.clone(),
            revision: self.revision,
            now,
            moved: Moved::Nothing {},
        }
    }

    /// Every item at the revision it is at, from the home `home`, named `home_name` where it has
    /// a name, whose store of outcomes is `store`.
    pub(crate) fn snapshot(
        &self,
        home: &str,
        home_name: Option<&str>,
        store: &str,
        now: u64,
    ) -> Snapshot {
        Snapshot {
            home: home.to_owned(),
            store: store.to_owned(),
            epoch: self.epoch.clone(),
            revision: self.revision,
            now,
            chats: self.chats.values().cloned().collect(),
            asks: self.asks.values().cloned().collect(),
            finished: {
                let mut finished: Vec<FinishedShown> = self.finished.values().cloned().collect();
                finished.sort_by_key(|a| std::cmp::Reverse(a.at));
                finished
            },
            marks: self.marks.clone(),
            projects: self.projects.clone(),
            home_name: home_name.map(str::to_owned),
        }
    }
}
