// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who tells the person of a merge the forge route carried without them** (#10662): the app, as
//! one Update in the project's Inbox. What it says is the core's ([`mergeending::update`]); here
//! its chats are named and it is kept.

use std::sync::{Arc, Weak};

use purlis_core::enforcement::CarriedMerge;
use purlis_core::forge::mergeending::{self, MergeEnding, Names};
use purlis_core::forge::mergestance::{MergeTeller, TellsNobody};

use crate::planes::Held;

/// The teller of the project `held`, or of none the app holds open, whose merges all wait for the
/// person.
pub fn teller_of(held: Option<&Arc<Held>>) -> Arc<dyn MergeTeller> {
    match held {
        Some(held) => Arc::new(InTheInbox(Arc::downgrade(held))),
        None => Arc::new(TellsNobody),
    }
}

/// The Inbox of a project, while the app holds it open.
struct InTheInbox(Weak<Held>);

impl MergeTeller for InTheInbox {
    fn can_tell(&self) -> bool {
        self.0.upgrade().is_some_and(|held| held.can_keep_updates())
    }

    fn tell(
        &self,
        chat: &str,
        merge: &CarriedMerge<'_>,
        pushed_by: Option<&str>,
        ending: &MergeEnding,
    ) -> bool {
        let Some(held) = self.0.upgrade() else {
            return false;
        };
        let named = |id: &str| name_of(&held, id);
        let names = Names {
            chat: named(chat),
            pushed_by: pushed_by.and_then(named),
            vouched_by: merge.voucher.and_then(named),
        };
        held.tell_question_update(mergeending::update(
            merge,
            &names,
            ending,
            held.chats().session_of_id(chat),
            crate::sandboxing::now_secs(),
        ))
    }
}

/// What the window calls the chat of lasting id `id`, or called it when it ended or closed.
fn name_of(held: &Held, id: &str) -> Option<String> {
    use purlis_core::chatlookup::{Found, by_id_in};
    held.chats()
        .shown_name_of(id)
        .or_else(|| match by_id_in(held.root(), id, &[]) {
            Found::Ended(ended) => Some(
                ended
                    .closed
                    .map_or(ended.record.worker.chat.name, |closed| closed.title),
            ),
            Found::Closed(closed) => Some(closed.title),
            Found::Open { .. } | Found::Restarted { .. } | Found::NoChat => None,
        })
}
