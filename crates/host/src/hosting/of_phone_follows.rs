// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The conversation a paired phone follows** (#10351, ADR 0135), relayed as a screen is
//! (`of_phone_feeds`).
//!
//! **One batch at a time**: the window's batch is answered only once the phone's link has taken it
//! ([`Hosting::phone_conversation`]), and the window makes no other until then. So a slow link holds
//! one batch here, and the next has each entry once, as it is by then. Only a new start, or word that
//! nothing can be sent, takes the place of a batch not taken.
//!
//! **Where a window learned a value to mask, no batch waiting here is sent any more**
//! ([`Hosting::forget_phone_conversations`]): it was made without that value, or may have been. The
//! phone follows again from nothing as it hears of it, and until then only a new start is sent.
//!
//! A chat's last words come before word that it is gone: that waits behind a batch not taken, and
//! the window has a moment to send what the chat said last.

use std::time::Duration;

use purlis_client_protocol::{ChatCursor, Followed, MOST_PAGE_BYTES, MOST_PAGE_ENTRIES};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{
    FollowForAPhone, PhoneChatCursor, PhoneConversation, PhoneEntry, bytes_of_text,
};
use purlis_session_protocol::session::{self, Answer, Pushed, Refusal};
use tokio::time::Instant;

use super::Hosting;
use super::of_phone_feeds::{Fed, Feeds, Instead, PhoneFeeds, Watching};
use super::of_phone_reads::entry_for_a_phone;

/// What a phone is told where no window sends the conversation, or it fell silent.
const NO_WINDOW: &str = "no purlis window that can send this chat as it happens is open on your \
                         computer";

/// What a phone is told of a program that is no chat.
const NO_CHAT: &str = "only a chat has a conversation, and this is no chat";

/// What a phone is told where a window sent more than one batch may hold.
const TOO_MUCH: &str = "this chat's window sent more than a phone is sent at once";

impl Fed for Followed {
    const LAST_WORDS: Option<Duration> = Some(Duration::from_secs(1));

    fn no_window() -> Self {
        Self::Refused {
            why: NO_WINDOW.to_owned(),
        }
    }

    fn gone() -> Self {
        Self::Gone {}
    }

    fn is_the_last(&self) -> bool {
        matches!(self, Self::Refused { .. } | Self::Gone {})
    }

    fn goes_behind(&self) -> bool {
        matches!(self, Self::Gone {})
    }

    fn ends(number: u64) -> Pushed {
        Pushed::UnfollowForAPhone { follow: number }
    }

    fn feeds(all: &mut PhoneFeeds) -> &mut Feeds<Self> {
        &mut all.follows
    }
}

impl Hosting {
    /// **The phone `device` follows the conversation of the chat `chat` in its run `run`**, from
    /// `since` where its window can go on from it.
    pub(crate) fn follow_for_a_phone(
        &self,
        device: &str,
        chat: &str,
        run: &str,
        since: Option<ChatCursor>,
    ) -> Watching<Followed> {
        let since = since.map(|since| PhoneChatCursor {
            epoch: since.epoch,
            count: since.count,
        });
        self.fed_by_a_window(
            device,
            chat,
            run,
            Instead {
                no_chat: Followed::Refused {
                    why: NO_CHAT.to_owned(),
                },
                no_window: Followed::no_window(),
            },
            |one| one.follows,
            |asked| {
                Pushed::FollowForAPhone(FollowForAPhone {
                    follow: asked.number,
                    project: asked.project.to_owned(),
                    chat: asked.chat,
                    program: chat.to_owned(),
                    run: run.to_owned(),
                    by: format!("{}:{device}", Scope::Phone.word()),
                    since: since.clone(),
                })
            },
        )
    }

    /// **The window's link `link` sends `shown` to the phone that follows as `follow`** (1.127):
    /// answered once the phone's link has taken it, or another took its place. Refused where that
    /// link feeds no such follow, so its window stops, and where a batch of changes would lose one
    /// not taken yet.
    pub(super) async fn phone_conversation(
        &self,
        link: u64,
        follow: u64,
        shown: PhoneConversation,
    ) -> Result<Answer, Refusal> {
        let taken = {
            let mut state = self.state();
            let fed = &mut state.phone_feeds.follows.fed;
            let Some(one) = fed.get_mut(&follow).filter(|one| one.link == link) else {
                return Err(Refusal {
                    code: session::NOT_WATCHED.into(),
                    why: "no phone follows this conversation any more".into(),
                    data: None,
                });
            };
            one.heard = Instant::now();
            let Some(shown) = for_a_phone(shown) else {
                return Ok(Answer::Done);
            };
            // The phone lacks what these go on from, and follows again.
            if matches!(shown, Followed::Moved { .. }) && one.place.lacks() {
                return Ok(Answer::Done);
            }
            let over = shown.is_the_last();
            let taken = if matches!(shown, Followed::Moved { .. }) {
                one.place.put_next(shown).ok_or_else(|| Refusal {
                    code: session::NOT_ALLOWED.into(),
                    why: "the batch before this one is not taken yet, and this would lose it"
                        .into(),
                    data: None,
                })?
            } else {
                one.place.put(shown)
            };
            if over {
                fed.remove(&follow);
                return Ok(Answer::Done);
            }
            taken
        };
        // It ends as what waits is taken, replaced, or dropped with its follow.
        let _ = taken.await;
        Ok(Answer::Done)
    }

    /// **A window learned a value to mask** (1.127): every phone is told, in the snapshot's own
    /// stream, to let go of the conversations it keeps. What waits for a phone's link goes before
    /// that is told, so the phone never has a batch made without the value after it.
    pub(super) async fn forget_phone_conversations(&self) -> Result<Answer, Refusal> {
        for place in self.state().phone_feeds.follows.places() {
            place.lets_go(|shown| matches!(shown, Followed::Start { .. } | Followed::Moved { .. }));
        }
        if let Some(phones) = self.phones() {
            phones
                .view
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .forgets_conversations();
            self.state().asks.wakes();
        }
        Ok(Answer::Done)
    }
}

/// A cursor, in the client protocol's words.
pub(super) fn cursor_for_a_phone(cursor: PhoneChatCursor) -> ChatCursor {
    ChatCursor {
        epoch: cursor.epoch,
        count: cursor.count,
    }
}

/// What the window sent, in the client protocol's words: more than one batch may hold ends the
/// follow. None where nothing moved, of which the phone is told nothing.
fn for_a_phone(shown: PhoneConversation) -> Option<Followed> {
    let too_much = |entries: &[PhoneEntry]| {
        entries.len() > MOST_PAGE_ENTRIES || bytes_of_text(entries) > MOST_PAGE_BYTES
    };
    let entries_for = |entries: Vec<PhoneEntry>| entries.into_iter().map(entry_for_a_phone);
    Some(match shown {
        PhoneConversation::Unchanged {} => return None,
        PhoneConversation::Start { entries, .. } | PhoneConversation::Moved { entries, .. }
            if too_much(&entries) =>
        {
            Followed::Refused {
                why: TOO_MUCH.to_owned(),
            }
        }
        PhoneConversation::Start {
            cursor,
            entries,
            earlier,
            from_start,
        } => Followed::Start {
            cursor: cursor_for_a_phone(cursor),
            entries: entries_for(entries).collect(),
            earlier,
            from_start,
        },
        PhoneConversation::Moved { cursor, entries } => Followed::Moved {
            cursor: cursor_for_a_phone(cursor),
            entries: entries_for(entries).collect(),
        },
        PhoneConversation::OpenOnYourComputer { waits } => Followed::OpenOnYourComputer { waits },
        PhoneConversation::Refused { why } => Followed::Refused { why },
        PhoneConversation::Gone {} => Followed::Gone {},
    })
}
