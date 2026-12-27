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
    /// Each change at its revision, with the first minor version it is news to (#10130).
    changes: VecDeque<(u64, Moved, u16)>,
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
            let gone = Moved::AskGone {
                project: project.clone(),
                ask: ask.clone(),
                by: answered(project, ask),
            };
            moved.push((gone, None));
        }
        for chat in self.chats.keys().filter(|chat| !chats.contains_key(*chat)) {
            moved.push((Moved::ChatGone { chat: chat.clone() }, None));
        }
        for (key, chat) in &chats {
            let was = self.chats.get(key);
            if was != Some(chat) {
                let was = was.map(|was| Moved::Chat(Box::new(was.clone())));
                moved.push((Moved::Chat(Box::new(chat.clone())), was));
            }
        }
        for (key, ask) in &asks {
            let was = self.asks.get(key);
            if was != Some(ask) {
                let was = was.map(|was| Moved::Ask(Box::new(was.clone())));
                moved.push((Moved::Ask(Box::new(ask.clone())), was));
            }
        }
        for chat in self
            .finished
            .keys()
            .filter(|chat| !finished.contains_key(*chat))
        {
            moved.push((Moved::FinishedGone { chat: chat.clone() }, None));
        }
        for (key, one) in &finished {
            if self.finished.get(key) != Some(one) {
                moved.push((Moved::Finished(Box::new(one.clone())), None));
            }
        }
        if marks != self.marks {
            let was = Moved::Marks(self.marks.clone());
            moved.push((Moved::Marks(marks.clone()), Some(was)));
        }
        if projects != self.projects {
            let was = Moved::Projects(self.projects.clone());
            moved.push((Moved::Projects(projects.clone()), Some(was)));
        }
        self.chats = chats;
        self.asks = asks;
        self.finished = finished;
        self.marks = marks;
        self.projects = projects;
        for (one, was) in moved {
            self.moves(one, was.as_ref());
        }
    }

    /// **Every phone lets go of the conversations it keeps** (#10351): one change more, though
    /// nothing the view holds moved.
    pub(crate) fn forgets_conversations(&mut self) {
        self.moves(Moved::ForgetConversations {}, None);
    }

    /// Keeps `one` as the next change, in place of `was` where it replaces an item.
    fn moves(&mut self, one: Moved, was: Option<&Moved>) {
        self.revision += 1;
        let news_from = news_from(&one, was);
        self.changes.push_back((self.revision, one, news_from));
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

    /// Each change after `revision` that is news to a phone of `minor`, in order, or none where
    /// some are no longer kept. A change of only what that phone's version leaves out is not
    /// sent to it again (#10130): to that phone it would be the item it already holds.
    pub(crate) fn since(&self, revision: u64, now: u64, minor: u16) -> Option<Vec<Change>> {
        let oldest = self
            .changes
            .front()
            .map_or(self.revision + 1, |(first, _, _)| *first);
        if revision.saturating_add(1) < oldest {
            return None;
        }
        Some(
            self.changes
                .iter()
                .filter(|(at, _, news_from)| *at > revision && *news_from <= minor)
                .map(|(at, moved, _)| Change {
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
            // Each phone's own, which its link adds.
            approves: None,
        }
    }
}

/// **The first minor version `moved` is news to**, where `was` is the item it replaces (#10130):
/// the lowest that knows the change and to which it is not what `was` already was, as each
/// version is sent it. A chat whose only change is a 1.4 field is news from 1.4 alone.
fn news_from(moved: &Moved, was: Option<&Moved>) -> u16 {
    (0..purlis_client_protocol::VERSION.1)
        .find(|&minor| {
            moved.known_at(minor)
                && was.is_none_or(|was| {
                    was.clone().as_known_at(minor) != moved.clone().as_known_at(minor)
                })
        })
        .unwrap_or(purlis_client_protocol::VERSION.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_chat(chat_state: &str) -> ChatShown {
        ChatShown {
            chat: "01CHAT".into(),
            project: "01PROJECT".into(),
            name: Some("steward 1".into()),
            chat_state: Some(chat_state.into()),
            ..ChatShown::default()
        }
    }

    fn refreshed_with(view: &mut View, chat: ChatShown) {
        view.refreshed(
            vec![chat],
            Vec::new(),
            Vec::new(),
            Marks::default(),
            Vec::new(),
            |_, _| None,
        );
    }

    #[test]
    fn a_chat_whose_only_change_is_a_1_4_field_is_news_to_a_phone_of_1_4_alone() {
        let mut view = View::default();
        refreshed_with(&mut view, a_chat("working"));
        let before = view.revision();

        refreshed_with(&mut view, a_chat("idle"));

        assert_eq!(view.revision(), before + 1, "the change is kept");
        assert_eq!(
            view.since(before, 0, 4).map(|changes| changes.len()),
            Some(1)
        );
        assert_eq!(
            view.since(before, 0, 3).map(|changes| changes.len()),
            Some(0),
            "to a phone of 1.3 it is the chat it holds"
        );
    }

    #[test]
    fn a_chat_that_changed_in_what_1_3_knows_is_news_to_a_phone_of_1_3() {
        let mut view = View::default();
        refreshed_with(&mut view, a_chat("working"));
        let before = view.revision();

        refreshed_with(
            &mut view,
            ChatShown {
                name: Some("steward 2".into()),
                ..a_chat("idle")
            },
        );

        assert_eq!(
            view.since(before, 0, 3).map(|changes| changes.len()),
            Some(1)
        );
    }

    #[test]
    fn word_to_forget_conversations_is_a_change_a_phone_before_1_8_is_not_told_of() {
        let mut view = View::default();
        refreshed_with(&mut view, a_chat("working"));
        let before = view.revision();

        view.forgets_conversations();

        assert_eq!(view.revision(), before + 1);
        let told = view.since(before, 0, 8).expect("the change is kept");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].moved, Moved::ForgetConversations {});
        assert_eq!(view.since(before, 0, 7).map(|told| told.len()), Some(0));
    }

    #[test]
    fn a_new_chat_is_news_to_every_phone() {
        let mut view = View::default();

        refreshed_with(&mut view, a_chat("working"));

        assert_eq!(view.since(0, 0, 0).map(|changes| changes.len()), Some(1));
    }
}
