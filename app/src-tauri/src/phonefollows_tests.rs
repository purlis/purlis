// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A follow over a real turn record and the real masks, with the test as the host: what is sent,
//! when, and what is made again as a value is learned.
//!
//! What this process remembers is every test's, so a value another test learns may start a phone
//! again at any time: what is held to here is what the phone holds in the end, or what is sent
//! while a batch waits.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use purlis_core::dispatched::Ledger;
use purlis_core::dispatched::turns::{Kind, Masked, SentBy};
use purlis_session_protocol::phones::PhoneEntryKind;

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);
const A_MOMENT: Duration = Duration::from_millis(300);
const CHAT: u32 = 3;
const RUN: &str = "R1";

/// A chat's record, which a test writes to.
#[derive(Default)]
struct Fake {
    ledger: Mutex<Ledger>,
    gone: AtomicBool,
    /// Why none of it is read, while it is not gone.
    kept: Mutex<Option<PhoneConversation>>,
}

impl Fake {
    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Is kept from phones, and wakes nobody.
    fn is_kept(&self, why: Option<PhoneConversation>) {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = why;
    }

    fn answers(&self, text: &str) {
        let kind = Kind::Answered { text: text.into() };
        self.ledger()
            .keep_turns(|turns| turns.keep(CHAT, RUN, 1000, Masked::of(kind)));
    }
}

impl Conversation for Fake {
    fn why_not(&self) -> Option<PhoneConversation> {
        if self.gone.load(Ordering::SeqCst) {
            return Some(PhoneConversation::Gone {});
        }
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.clone()
    }

    fn wakes(&self, wakes: &Wakes) {
        self.ledger().keep_turns(|turns| turns.wake(CHAT, wakes));
    }

    fn takes(&self, since: Option<&Cursor>) -> Option<TakenToFollow> {
        self.ledger().follow_turns(CHAT, RUN, since)
    }

    fn began_here(&self) -> bool {
        true
    }

    fn task_named(&self, task: u32, name: String) -> String {
        format!("{name}, as {task} is named now")
    }
}

#[test]
fn a_task_is_named_as_it_is_when_its_entry_is_sent() {
    let chat = Fake::default();
    let kind = Kind::Task {
        chat: 7,
        name: "steward 7".to_owned(),
        ended: None,
    };
    chat.ledger()
        .keep_turns(|turns| turns.keep(CHAT, RUN, 1000, Masked::of(kind)));
    let phone = Phone::follows(chat);

    let (shown, _) = phone.next();

    let PhoneConversation::Start { entries, .. } = shown else {
        panic!("no start: {shown:?}");
    };
    let named = entries.into_iter().map(|one| match one.kind {
        PhoneEntryKind::Task { name, .. } => name,
        other => panic!("a task, not {other:?}"),
    });
    assert_eq!(named.collect::<Vec<_>>(), ["steward 7, as 7 is named now"]);
}

type Answers = Box<dyn FnOnce(Took) + Send>;

/// A phone that follows a [`Fake`], and its host, until it is dropped.
struct Phone {
    chat: Arc<Fake>,
    following: Arc<Following>,
    sent: mpsc::Receiver<(PhoneConversation, Answers)>,
    /// Each entry the phone holds, by its id, as text.
    holds: std::collections::BTreeMap<u64, String>,
    at: Option<PhoneChatCursor>,
    sending: Option<std::thread::JoinHandle<()>>,
}

fn text_of(entry: &PhoneEntry) -> String {
    match &entry.kind {
        PhoneEntryKind::Answered { text } | PhoneEntryKind::Sent { text, .. } => text.clone(),
        PhoneEntryKind::Withheld {} => "withheld".into(),
        other => panic!("{other:?}"),
    }
}

impl Phone {
    fn follows(chat: Fake) -> Self {
        Self::masked_by(Arc::new(chat), None, |taken, until| taken.masked(until))
    }

    fn masked_by(
        chat: Arc<Fake>,
        since: Option<PhoneChatCursor>,
        mut mask: impl FnMut(TakenToFollow, Instant) -> Batch + Send + 'static,
    ) -> Self {
        let following = Arc::new(Following::default());
        let (tell, sent) = mpsc::channel();
        let sending = {
            let (chat, following) = (Arc::clone(&chat), Arc::clone(&following));
            std::thread::spawn(move || {
                let sends = |shown, came_to: Answers| {
                    let _ = tell.send((shown, came_to));
                };
                follow_masked_by(&*chat, &following, since, &sends, &mut mask);
            })
        };
        Self {
            chat,
            following,
            sent,
            holds: std::collections::BTreeMap::new(),
            at: None,
            sending: Some(sending),
        }
    }

    /// The next batch, which the phone's link has not taken yet.
    fn next(&self) -> (PhoneConversation, Answers) {
        loop {
            let (shown, came_to) = self.sent.recv_timeout(PATIENCE).expect("a batch");
            if shown == (PhoneConversation::Unchanged {}) {
                came_to(Took::Watched);
                continue;
            }
            return (shown, came_to);
        }
    }

    /// Puts `shown` over what the phone holds, as the phone does.
    fn reads(&mut self, shown: PhoneConversation) {
        let (cursor, entries) = match shown {
            PhoneConversation::Start {
                cursor, entries, ..
            } => {
                self.holds.clear();
                (cursor, entries)
            }
            PhoneConversation::Moved { cursor, entries } => (cursor, entries),
            other => panic!("no batch: {other:?}"),
        };
        for entry in &entries {
            self.holds.insert(entry.id, text_of(entry));
        }
        self.at = Some(cursor);
    }

    /// Takes each batch until the phone holds `texts`.
    fn comes_to_hold(&mut self, texts: &[&str]) {
        while self.holds.values().map(String::as_str).collect::<Vec<_>>() != texts {
            let (shown, came_to) = self.next();
            self.reads(shown);
            came_to(Took::Watched);
        }
    }

    fn ended(&mut self) {
        self.sending.take().unwrap().join().unwrap();
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.following.stop();
        if let Some(sending) = self.sending.take() {
            let _ = sending.join();
        }
    }
}

/// A made-up value with no shape of its own, of which no eight bytes stand in another test's.
fn a_value(of: &str) -> String {
    let back: String = of.chars().rev().collect();
    format!("{of}7{back}q{of}")
}

#[test]
fn a_chat_nothing_was_heard_of_is_answered_and_its_first_words_come_as_they_are_heard() {
    let mut phone = Phone::follows(Fake::default());
    let (shown, came_to) = phone.next();
    let PhoneConversation::Start {
        entries,
        from_start,
        ..
    } = &shown
    else {
        panic!("{shown:?}");
    };
    assert!(entries.is_empty() && *from_start);
    came_to(Took::Watched);

    phone.chat.answers("one");
    phone.comes_to_hold(&["one"]);
    phone.chat.answers("two");
    phone.comes_to_hold(&["one", "two"]);
}

#[test]
fn what_moves_while_a_batch_waits_comes_once_and_as_it_is_then() {
    let mut phone = Phone::follows(Fake::default());
    phone.chat.answers("one");
    phone.comes_to_hold(&["one"]);
    let message = Masked::sent("go on".into(), SentBy::Phone, Some("A1".into()));
    let mut entry = None;
    phone.chat.ledger().keep_turns(|turns| {
        entry = turns.sent(CHAT, RUN, 2000, message, Some(1));
    });
    assert!(entry.is_some());
    let (first, came_to) = phone.next();
    for text in ["two", "three", "four"] {
        phone.chat.answers(text);
    }
    phone
        .chat
        .ledger()
        .keep_turns(|turns| turns.phone_read(CHAT, &[1]));
    // Only a new start is made while one waits: what another test learned.
    match phone.sent.recv_timeout(A_MOMENT) {
        Ok((again, took)) => {
            assert!(
                matches!(again, PhoneConversation::Start { .. }),
                "another was made while one waited: {again:?}"
            );
            phone.reads(again);
            took(Took::Watched);
        }
        Err(_) => phone.reads(first),
    }
    came_to(Took::Watched);

    phone.comes_to_hold(&["one", "go on", "two", "three", "four"]);
}

#[test]
fn a_reader_that_comes_back_is_answered_though_nothing_moved() {
    let mut phone = Phone::follows(Fake::default());
    phone.chat.answers("one");
    phone.comes_to_hold(&["one"]);
    let (chat, at) = (Arc::clone(&phone.chat), phone.at.clone());
    drop(phone);

    let mut again = Phone::masked_by(chat, at, |taken, until| taken.masked(until));

    let (shown, came_to) = again.next();
    assert!(
        matches!(
            shown,
            PhoneConversation::Moved { .. } | PhoneConversation::Start { .. }
        ),
        "{shown:?}"
    );
    came_to(Took::Watched);
    again.chat.answers("two");
    loop {
        let (shown, came_to) = again.next();
        again.reads(shown);
        came_to(Took::Watched);
        if again.holds.values().any(|text| text == "two") {
            break;
        }
    }
}

#[test]
fn a_value_learned_while_a_batch_is_masked_is_masked_in_what_is_sent() {
    let value = a_value("as-it-masks");
    let chat = Arc::new(Fake::default());
    chat.answers(&format!("It is {value}."));
    let learns = value.clone();
    let mut first = true;
    let mut phone = Phone::masked_by(chat, None, move |taken, until| {
        let made = taken.masked(until);
        if std::mem::take(&mut first) {
            // Learned once the masks have looked past it: what they made is vouched for by none.
            seen::remember(&learns);
            return Batch::Learned;
        }
        made
    });

    let (shown, came_to) = phone.next();
    assert!(!serde_json::to_string(&shown).unwrap().contains(&value));
    phone.reads(shown);
    came_to(Took::Watched);
    phone.comes_to_hold(&["It is ***."]);
}

#[test]
fn a_batch_made_again_says_meanwhile_that_the_window_is_at_work() {
    let chat = Arc::new(Fake::default());
    chat.answers("one");
    let mut made = 0;
    let mut phone = Phone::masked_by(chat, None, move |taken, until| {
        made += 1;
        if made < 3 {
            return Batch::Learned;
        }
        taken.masked(until)
    });

    // Said before the batch, so the host does not take a long run for a window that went.
    let (shown, came_to) = phone.sent.recv_timeout(PATIENCE).expect("a word");
    assert_eq!(shown, PhoneConversation::Unchanged {});
    came_to(Took::Watched);
    phone.comes_to_hold(&["one"]);
}

#[test]
fn a_batch_made_again_says_nothing_while_the_one_before_it_is_not_taken() {
    let chat = Arc::new(Fake::default());
    chat.answers("one");
    let again = Arc::new(AtomicBool::new(false));
    let made_again = Arc::new(AtomicBool::new(false));
    let (is_again, notes) = (Arc::clone(&again), Arc::clone(&made_again));
    let phone = Phone::masked_by(chat, None, move |taken, until| {
        if is_again.swap(false, Ordering::SeqCst) {
            notes.store(true, Ordering::SeqCst);
            return Batch::Learned;
        }
        taken.masked(until)
    });
    let (_untaken, _answers_nothing) = phone.next();

    again.store(true, Ordering::SeqCst);
    seen::remember(&a_value("made-again-untaken"));

    // An answer to a word would be taken for the answer to the batch before it.
    loop {
        let (shown, _) = phone.sent.recv_timeout(PATIENCE).expect("a new start");
        assert!(
            matches!(shown, PhoneConversation::Start { .. }),
            "{shown:?}"
        );
        if made_again.load(Ordering::SeqCst) {
            break;
        }
    }
}

#[test]
fn a_value_learned_while_followed_sends_the_newest_page_again_at_once() {
    let value = a_value("while-followed");
    let mut phone = Phone::follows(Fake::default());
    phone.chat.answers(&format!("It is {value}."));
    phone.comes_to_hold(&[&format!("It is {value}.")]);
    phone.chat.answers("a batch the link has not taken");
    let (_untaken, _answers_nothing) = phone.next();

    seen::remember(&value);

    // Not once the batch before it is taken: it never is.
    loop {
        let (shown, _) = phone.next();
        assert!(
            matches!(shown, PhoneConversation::Start { .. }),
            "{shown:?}"
        );
        phone.reads(shown);
        if phone.holds.len() == 2 && phone.holds.values().any(|text| text == "It is ***.") {
            break;
        }
    }
}

#[test]
fn a_cut_entry_is_withheld_after_a_value_is_learned() {
    let mut phone = Phone::follows(Fake::default());
    phone.chat.answers(&"plain words ".repeat(1000));
    let (shown, came_to) = phone.next();
    phone.reads(shown);
    came_to(Took::Watched);

    seen::remember(&a_value("after-a-cut"));

    phone.comes_to_hold(&["withheld"]);
}

#[test]
fn nothing_is_masked_while_the_ledger_is_held() {
    let chat = Arc::new(Fake::default());
    chat.answers("one");
    let free = Arc::new(AtomicBool::new(false));
    let (looks, noted) = (Arc::clone(&chat), Arc::clone(&free));
    let mut phone = Phone::masked_by(chat, None, move |taken, until| {
        let is_free = looks.ledger.try_lock().is_ok();
        noted.store(is_free, Ordering::SeqCst);
        taken.masked(until)
    });
    phone.comes_to_hold(&["one"]);
    assert!(free.load(Ordering::SeqCst));
}

#[test]
fn a_chat_that_may_no_longer_be_read_is_sent_no_more() {
    let mut phone = Phone::follows(Fake::default());
    phone.chat.answers("one");
    phone.comes_to_hold(&["one"]);

    phone.chat.gone.store(true, Ordering::SeqCst);
    phone.chat.answers("two");

    // None of what moved since, and the follow is over.
    let (shown, _) = phone.next();
    assert_eq!(shown, PhoneConversation::Gone {});
    phone.ended();
    assert!(phone.sent.try_recv().is_err());
}

#[test]
fn a_batch_that_cannot_be_masked_in_time_is_opened_on_the_computer_until_the_next_moves() {
    let chat = Arc::new(Fake::default());
    chat.answers("one");
    let slow = Arc::new(AtomicBool::new(true));
    let is_slow = Arc::clone(&slow);
    let mut phone = Phone::masked_by(chat, None, move |taken, until| {
        if is_slow.load(Ordering::SeqCst) {
            return Batch::TooSlow;
        }
        taken.masked(until)
    });
    let (shown, came_to) = phone.next();
    assert_eq!(
        shown,
        PhoneConversation::OpenOnYourComputer { waits: false }
    );
    came_to(Took::Watched);

    slow.store(false, Ordering::SeqCst);
    phone.chat.answers("two");

    let (shown, came_to) = phone.next();
    assert!(
        matches!(shown, PhoneConversation::Start { .. }),
        "the phone holds nothing of it: {shown:?}"
    );
    phone.reads(shown);
    came_to(Took::Watched);
    phone.comes_to_hold(&["one", "two"]);
}

/// #10619: whether it may be shown soon is said anew each time that changes, though nothing of the chat moves.
#[test]
fn a_chat_that_waits_is_said_to_be_refused_once_it_is_and_comes_by_itself_once_it_is_read() {
    let kept = |waits| PhoneConversation::OpenOnYourComputer { waits };
    let chat = Fake::default();
    chat.answers("one");
    chat.is_kept(Some(kept(true)));
    let mut phone = Phone::follows(chat);
    let told = |phone: &Phone, waits| {
        let (shown, came_to) = phone.next();
        assert_eq!(shown, kept(waits));
        came_to(Took::Watched);
    };
    told(&phone, true);

    phone.chat.is_kept(Some(kept(false)));
    told(&phone, false);
    phone.chat.is_kept(Some(kept(true)));
    told(&phone, true);

    phone.chat.is_kept(None);
    phone.comes_to_hold(&["one"]);
}

#[test]
fn a_window_told_that_nobody_follows_sends_no_more() {
    let mut phone = Phone::follows(Fake::default());
    let (_, came_to) = phone.next();
    came_to(Took::NotWatched);
    phone.ended();
}

#[test]
fn a_batch_the_host_did_not_take_ends_the_follow_and_says_so() {
    let mut phone = Phone::follows(Fake::default());
    let (_, came_to) = phone.next();
    came_to(Took::Failed);
    let (shown, _) = phone.next();
    assert!(
        matches!(shown, PhoneConversation::Refused { .. }),
        "{shown:?}"
    );
    phone.ended();
}
