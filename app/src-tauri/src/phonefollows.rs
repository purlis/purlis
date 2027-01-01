// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's conversation, sent to the paired phone that follows it** (#10351, ADR 0135), on the
//! window's side: only the window knows the vault values it read, so only it can mask them.
//!
//! For each batch ([`follow`]):
//!
//! 1. What moved after the phone's cursor is taken while the project's ledger is held, or the newest
//!    page to start again from ([`turns::Turns::take_followed`]).
//! 2. The ledger is let go of, and the batch is masked as a read is.
//! 3. Where this process learned a value meanwhile, the batch is let go of and taken again.
//! 4. The chat is asked for again, by the rule a read is held to (`forphone::may_read`), and the
//!    batch is sent.
//!
//! **One batch at a time.** The host answers a batch once the phone's link took it, and until then
//! no other is made: what moves meanwhile stays in the record, and the next batch has each entry
//! once, as it is then. **Only a value learned does not wait for that**: a new start takes the place
//! of a batch masked without it.
//!
//! **There is no timer between the record and the batch**: the record wakes the follow
//! ([`turns::Turns::wake`]), and so does a value learned (`seen::when_remembered`).
//!
//! **It only reads.** Nothing here writes to a chat, answers it or types into it.
//!
//! A conversation where nothing moves still asks whether it is followed ([`ASKS_AGAIN`]), as a
//! screen does (`phonescreens`). So does a batch each time it is made again, as the host takes a
//! window that is silent for long as gone.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use purlis_core::dispatched::turns::{self, Batch, Cursor, TakenToFollow, Wakes};
use purlis_core::secrets::seen;
use purlis_session_protocol::phones::{
    FollowForAPhone, MOST_PAGE_BYTES, MOST_PAGE_ENTRIES, MOST_READ_BYTES, PhoneChatCursor,
    PhoneConversation, PhoneEntry, PhoneRead, bytes_of_text,
};

use crate::phonescreens::{AtWork, Stops, Took};
use crate::planes::Held;

/// The most time one batch is masked in: past it the phone is told to open the chat on the computer.
const MASKED_WITHIN: Duration = Duration::from_secs(5);

/// How often the chat and its run are looked at again while nothing moves.
const LOOKS_AGAIN: Duration = Duration::from_secs(1);

/// How long nothing is sent before the host is asked whether the phone still follows.
const ASKS_AGAIN: Duration = Duration::from_secs(5);

/// How many times a batch is made before the phone is told to open the chat on the computer: each
/// time but the first because this process learned a value meanwhile.
const MADE_AT_MOST: usize = 5;

/// The conversation of a chat a phone follows.
pub(crate) trait Conversation {
    /// Why nothing of it is sent now: none where it may be.
    fn why_not(&self) -> Option<PhoneConversation>;
    /// Has `wakes` called each time it moves.
    fn wakes(&self, wakes: &Wakes);
    /// What a reader at `since` has not read. None where nothing was heard of the chat yet.
    fn takes(&self, since: Option<&Cursor>) -> Option<TakenToFollow>;
    /// Whether the chat began its conversation in this run, so that a record from its start is all
    /// of it.
    fn began_here(&self) -> bool;
    /// What the task `task`, kept as `name`, is named now.
    fn task_named(&self, task: u32, name: String) -> String;
}

/// The conversation of the chat `chat` of a project, as the phone saw it. The project is let go of
/// between looks, so a follow never keeps one open.
pub(crate) struct OfAChat<'a> {
    pub held: Weak<Held>,
    pub chat: u32,
    pub program: &'a str,
    pub run: &'a str,
}

impl Conversation for OfAChat<'_> {
    fn why_not(&self) -> Option<PhoneConversation> {
        let Some(held) = self.held.upgrade() else {
            return Some(PhoneConversation::Gone {});
        };
        if !held.is_the_chat_a_phone_saw(self.chat, self.program) {
            return Some(PhoneConversation::Gone {});
        }
        crate::phonereads::not_read(held.chats(), self.chat, self.run).map(|read| match read {
            PhoneRead::Gone {} => PhoneConversation::Gone {},
            PhoneRead::OpenOnYourComputer { waits, .. } => {
                PhoneConversation::OpenOnYourComputer { waits }
            }
            _ => PhoneConversation::OpenOnYourComputer { waits: false },
        })
    }

    fn wakes(&self, wakes: &Wakes) {
        if let Some(held) = self.held.upgrade() {
            held.tasks()
                .ledger()
                .keep_turns(|turns| turns.wake(self.chat, wakes));
        }
    }

    fn takes(&self, since: Option<&Cursor>) -> Option<TakenToFollow> {
        let held = self.held.upgrade()?;
        // The ledger is let go of as this answers: the batch is masked after it.
        held.tasks()
            .ledger()
            .follow_turns(self.chat, self.run, since)
    }

    fn began_here(&self) -> bool {
        self.held
            .upgrade()
            .is_some_and(|held| held.chats().began_its_conversation_here(self.chat))
    }

    fn task_named(&self, task: u32, name: String) -> String {
        match self.held.upgrade() {
            Some(held) => crate::phonereads::task_named(held.chats(), task, name),
            None => purlis_core::secrets::forphone::MASK.to_owned(),
        }
    }
}

/// What woke a follow, and what of its batches the host has answered.
#[derive(Default)]
struct Woken {
    moved: bool,
    learned: bool,
    stopped: bool,
    failed: bool,
    /// The number of the last batch sent, and of the newest the host has answered.
    sent: u64,
    answered: u64,
}

impl Woken {
    /// Whether the host still holds the last batch, or has not answered it.
    fn waits(&self) -> bool {
        self.answered < self.sent
    }
}

/// What a wait came to.
enum Woke {
    /// Nobody follows any more.
    Stopped,
    /// The host did not take a batch.
    Failed,
    /// Something moved, or a value was learned.
    Moved,
    /// Nothing did for a while.
    Nothing,
}

/// **One follow at work**: stopped from any thread.
#[derive(Default)]
pub(crate) struct Following {
    woken: Mutex<Woken>,
    came: Condvar,
}

impl Following {
    fn woken(&self) -> MutexGuard<'_, Woken> {
        self.woken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note(&self, what: impl FnOnce(&mut Woken)) {
        what(&mut self.woken());
        self.came.notify_all();
    }

    /// What the host made of batch `number`.
    fn answered(&self, number: u64, took: Took) {
        self.note(|woken| {
            woken.answered = woken.answered.max(number);
            match took {
                Took::Watched => {}
                Took::NotWatched => woken.stopped = true,
                Took::Failed => woken.failed = true,
            }
        });
    }

    fn waits_for_an_answer(&self) -> bool {
        self.woken().waits()
    }

    /// Waits until a batch is to be made: a value learned waits for nothing, and what moved for the
    /// last batch to be taken.
    fn waits(&self) -> Woke {
        let until = Instant::now() + LOOKS_AGAIN;
        let mut woken = self.woken();
        loop {
            if woken.stopped {
                return Woke::Stopped;
            }
            if woken.failed {
                return Woke::Failed;
            }
            if woken.learned || (woken.moved && !woken.waits()) {
                woken.learned = false;
                woken.moved = false;
                return Woke::Moved;
            }
            let now = Instant::now();
            if now >= until {
                return Woke::Nothing;
            }
            woken = self
                .came
                .wait_timeout(woken, until - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// `shown`, sent by `sends` as the next batch.
    fn sends(self: &Arc<Self>, sends: &Sends<'_>, shown: PhoneConversation) {
        let number = {
            let mut woken = self.woken();
            woken.sent += 1;
            woken.sent
        };
        let following = Arc::clone(self);
        sends(
            shown,
            Box::new(move |took| following.answered(number, took)),
        );
    }
}

impl Stops for Following {
    /// Nobody follows any more.
    fn stop(&self) {
        self.note(|woken| woken.stopped = true);
    }
}

/// Begins to send a batch, and says once what the host made of it: once the phone's link took it.
pub(crate) type Sends<'a> = dyn Fn(PhoneConversation, Box<dyn FnOnce(Took) + Send>) + 'a;

/// What one batch came to.
enum Made {
    /// What to send, where the phone then is, and whether it says anything new.
    Batch {
        shown: PhoneConversation,
        at: Option<Cursor>,
        starts: bool,
        moved: bool,
    },
    /// It could not be masked for sure.
    Withheld,
}

/// **Sends `conversation` to the phone that follows it, from `since`, until it is stopped** or the
/// host says nobody follows. A batch the host could not take ends it, and the host is told so.
pub(crate) fn follow(
    conversation: &dyn Conversation,
    following: &Arc<Following>,
    since: Option<PhoneChatCursor>,
    sends: &Sends<'_>,
) {
    follow_masked_by(
        conversation,
        following,
        since,
        sends,
        &mut |taken, until| taken.masked(until),
    );
}

/// [`follow`], each batch masked by `mask`.
fn follow_masked_by(
    conversation: &dyn Conversation,
    following: &Arc<Following>,
    since: Option<PhoneChatCursor>,
    sends: &Sends<'_>,
    mask: &mut dyn FnMut(TakenToFollow, Instant) -> Batch,
) {
    let wakes: Wakes = {
        let following = Arc::downgrade(following);
        Arc::new(move || {
            if let Some(following) = following.upgrade() {
                following.note(|woken| woken.moved = true);
            }
        })
    };
    conversation.wakes(&wakes);
    let learned: seen::Remembered = {
        let following = Arc::downgrade(following);
        Arc::new(move || {
            if let Some(following) = following.upgrade() {
                following.note(|woken| woken.learned = true);
            }
        })
    };
    seen::when_remembered(&learned);
    let mut at = since.map(|since| Cursor {
        epoch: since.epoch,
        count: since.count,
    });
    // Why the chat is only on the computer, where that was last sent.
    let mut withheld: Option<PhoneConversation> = None;
    // A follow is always answered, if only by nothing having moved.
    let mut answered = false;
    let mut knew = seen::generation();
    let mut asked = Instant::now();
    following.note(|woken| woken.moved = true);
    loop {
        match following.waits() {
            Woke::Stopped => return,
            Woke::Failed => {
                sends(
                    PhoneConversation::Refused {
                        why: NOT_TAKEN.to_owned(),
                    },
                    Box::new(|_| {}),
                );
                return;
            }
            Woke::Moved => {}
            // A value no longer remembered moves it too, and tells nobody.
            Woke::Nothing if seen::generation() != knew => {}
            Woke::Nothing if says_another(conversation.why_not().as_ref(), withheld.as_ref()) => {}
            Woke::Nothing => {
                if asked.elapsed() >= ASKS_AGAIN && !following.waits_for_an_answer() {
                    following.sends(sends, PhoneConversation::Unchanged {});
                    asked = Instant::now();
                }
                continue;
            }
        }
        knew = seen::generation();
        let made = makes(conversation, at.as_ref(), mask, &|| {
            // The host's answer to this would be taken for the answer to a batch before it, and
            // while that waits on the phone's link the host counts no silence.
            if !following.waits_for_an_answer() {
                following.sends(sends, PhoneConversation::Unchanged {});
            }
        });
        // Asked as the batch is ready, so none is sent of a chat no phone reads by then.
        if let Some(why) = conversation.why_not() {
            if why == (PhoneConversation::Gone {}) {
                following.sends(sends, why);
                return;
            }
            if withheld.as_ref() != Some(&why) {
                following.sends(sends, why.clone());
                (at, withheld, answered) = (None, Some(why), true);
                asked = Instant::now();
            }
            continue;
        }
        match made {
            Made::Withheld => {
                let why = PhoneConversation::OpenOnYourComputer { waits: false };
                if withheld.as_ref() != Some(&why) {
                    following.sends(sends, why.clone());
                    asked = Instant::now();
                }
                // The phone holds nothing of it now.
                (at, withheld, answered) = (None, Some(why), true);
            }
            // It would take the place of nothing, and lose the batch the link has not taken.
            Made::Batch { starts: false, .. } if following.waits_for_an_answer() => {
                following.note(|woken| woken.moved = true);
            }
            Made::Batch { moved: false, .. } if answered && withheld.is_none() => {}
            Made::Batch {
                shown, at: then, ..
            } => {
                following.sends(sends, shown);
                (at, withheld, answered) = (then, None, true);
                asked = Instant::now();
            }
        }
    }
}

/// Whether a phone that was last told `said` of a chat is to be told another thing, though nothing of the chat
/// moved: `why` is why none of it is read now. One that waited is read as soon as nothing keeps it.
fn says_another(why: Option<&PhoneConversation>, said: Option<&PhoneConversation>) -> bool {
    match why {
        Some(_) => why != said,
        None => said == Some(&PhoneConversation::OpenOnYourComputer { waits: true }),
    }
}

/// What the phone is told where the host did not take a batch.
const NOT_TAKEN: &str = "purlis's window on your computer could not send this chat";

/// The next batch for a reader at `since`, taken and masked: made again where this process learned a
/// value meanwhile, at most [`MADE_AT_MOST`] times. `at_work` is called before each time but the
/// first: all of them may take longer than the host waits for a word from a window.
fn makes(
    conversation: &dyn Conversation,
    since: Option<&Cursor>,
    mask: &mut dyn FnMut(TakenToFollow, Instant) -> Batch,
    at_work: &dyn Fn(),
) -> Made {
    for _ in 0..MADE_AT_MOST {
        let Some(taken) = conversation.takes(since) else {
            return nothing_heard(conversation, since);
        };
        match mask(taken, Instant::now() + MASKED_WITHIN) {
            Batch::Whole(followed) => return batch(conversation, followed),
            Batch::Learned => at_work(),
            Batch::TooSlow => return Made::Withheld,
        }
    }
    Made::Withheld
}

/// A start with no entries, for a chat nothing was heard of yet. Its cursor names no record, so what
/// is heard first starts the phone again.
fn nothing_heard(conversation: &dyn Conversation, since: Option<&Cursor>) -> Made {
    let none = Cursor {
        epoch: String::new(),
        count: 0,
    };
    Made::Batch {
        shown: PhoneConversation::Start {
            cursor: cursor_told(&none),
            entries: Vec::new(),
            earlier: None,
            from_start: conversation.began_here(),
        },
        starts: true,
        moved: since != Some(&none),
        at: Some(none),
    }
}

/// `followed` as the host is sent it.
fn batch(conversation: &dyn Conversation, followed: turns::Followed) -> Made {
    let turns::Followed { starts, read } = followed;
    let mut entries: Vec<PhoneEntry> = read
        .entries
        .into_iter()
        .map(|one| crate::phonereads::entry(one, &|task, name| conversation.task_named(task, name)))
        .collect();
    let cursor = cursor_told(&read.cursor);
    let moved = starts || !entries.is_empty();
    let shown = if starts {
        let mut earlier = read.earlier;
        // A mask may be longer than what it hides: the oldest are read by page then.
        while entries.len() > 1 && !fits(&entries) {
            entries.remove(0);
            earlier = entries.first().map(|entry| entry.id);
        }
        PhoneConversation::Start {
            cursor,
            entries,
            earlier,
            from_start: read.from_start && conversation.began_here(),
        }
    } else if fits(&entries) {
        PhoneConversation::Moved { cursor, entries }
    } else {
        return Made::Withheld;
    };
    Made::Batch {
        shown,
        at: Some(read.cursor),
        starts,
        moved,
    }
}

/// Whether `entries` are no more than the host takes as one batch.
fn fits(entries: &[PhoneEntry]) -> bool {
    entries.len() <= MOST_PAGE_ENTRIES
        && bytes_of_text(entries) <= MOST_PAGE_BYTES
        && serde_json::to_string(entries).is_ok_and(|json| json.len() <= MOST_READ_BYTES)
}

/// A record's cursor, as the session protocol says it.
pub(crate) fn cursor_told(cursor: &Cursor) -> PhoneChatCursor {
    PhoneChatCursor {
        epoch: cursor.epoch.clone(),
        count: cursor.count,
    }
}

impl AtWork<Following> {
    /// The follow `follow` begins.
    pub(crate) fn begins(&mut self, follow: &FollowForAPhone) -> Arc<Following> {
        self.adds(follow.follow)
    }
}

#[cfg(test)]
#[path = "phonefollows_tests.rs"]
mod tests;
