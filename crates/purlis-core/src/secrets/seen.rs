// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The vault values this process has read or stored** (#1520): what a store that keeps a
//! chat's words asks before it keeps them, so a value purlis knows to be a secret is never
//! written there, whatever its shape.
//!
//! [`crate::secretshape`] finds a credential by how it looks. A vault value need not look like
//! anything: a database password, a passphrase, a token with no prefix. So every value
//! [`super::cmd::get_value`] reads, and every value [`super::cmd::set_value`] stores, is
//! remembered here for the life of the process, and [`holds`] says whether a text carries one.
//!
//! **Never the value itself.** Each is kept as a keyed digest with its length: HMAC-SHA256 under
//! a key of 32 random bytes made once for the process and never written. A text is asked by
//! digesting each run of its bytes as long as a remembered value, so nothing here can give a
//! value back. Outside the process nothing can test a guess against it but the project's home, the
//! app's other process on this machine, which is given the key with the digests ([`given`]).
//!
//! **It fails closed.** Where no key could be made, a value read cannot be remembered, so from
//! then on every text is said to hold one ([`holds`]). A lock some thread poisoned is still
//! read. What it knows is what this process read since it started, and in the app what it
//! remembered before that ([`keep_across_restarts`]).
//!
//! **What a chat told the app it read is kept apart** ([`Teller`], [`super::tells`]): it is looked for
//! only in what a phone is shown ([`found_for_a_phone`]), so no chat changes a line the window
//! shows the person or keeps. However many values are told, a text is gone over at most
//! [`A_TOLD_PART`] times for them, and what is kept of them has an end: of one chat ([`A_CHAT_TELLS_AT_MOST`]), and
//! of all of them ([`TOLD_AT_MOST`]), past which each chat still has room of its own
//! ([`A_CHATS_OWN`]).
//!
//! **A search holds nothing up**: it goes over what was remembered as it began, with no lock held.
//!
//! **A caller that shows a text masks what it holds** ([`found_in`], #1047): an ask's one line
//! is drawn with each value found in it replaced, so a value the person revealed, copied or
//! stored in this process is not shown back in what a chat asks to run.
//!
//! **A part of a value is known too** ([`pieces_in`], ADR 0139 §2): of each value of [`PIECE`]
//! bytes or more, a digest of each run of that many of its bytes is kept beside its own, under
//! the same key. A terminal draws a value in parts, and cuts one at an edge.
//!
//! **A value shorter than [`SHORTEST`] is not remembered**: three characters or fewer is an
//! ordinary word as often as a secret, and every message holding it would be left out.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use hmac::{Hmac, KeyInit as _, Mac};
use sha2::Sha256;

pub mod given;
mod kept;
mod marked;

#[cfg(test)]
pub(crate) use kept::AS_A_MARK_IS_MADE;
pub(crate) use kept::{folder, make_a_mark};

pub use kept::{
    DIR, began, began_here, is_shown_whole, keep_across_restarts, root, show_whole,
    show_whole_no_more, times_said, unknown_before, write_what_is_owed,
};
#[cfg(any(test, feature = "test-support"))]
pub use kept::{keep_in_for_tests, more_becomes_unknown_for_tests};
pub(crate) use marked::LOST_BESIDE;
#[cfg(any(test, feature = "test-support"))]
pub use marked::starts_again_for_tests;
pub use marked::{
    GoneOn, InDoubt, NotGoneOn, a_list_may_reach_more, any_is_marked, any_is_marked_by_its_id,
    gives_words_unwritten, handed_one_not_masked, handed_one_unwritten,
    handed_one_with_no_id_unwritten, have_no_record, in_doubt, is_closed, is_judged_unwritten,
    is_marked, is_marked_by_its_id, is_open, is_refused_in, key_of_project,
    marked_from_the_next_start_unwritten, marks_are_written, names_any, refused_in,
    some_marks_are_missing, the_person_goes_on, waits_unwritten, would_give_words,
};

/// The shortest value remembered, in bytes.
pub const SHORTEST: usize = 4;

/// How many bytes of a value are enough to be a part of it ([`pieces_in`]).
pub const PIECE: usize = 8;

pub(super) type Digest = [u8; 32];

/// How many bytes together of are that value ([`Teller::tell`]). A shorter value is
/// looked for whole.
pub const A_TOLD_PART: usize = 16;

/// The most bytes of told values kept, of all chats together, but for each one's own
/// ([`A_CHATS_OWN`]).
pub const TOLD_AT_MOST: usize = 512 * 1024;

/// The most bytes of values kept of one chat.
pub const A_CHAT_TELLS_AT_MOST: usize = 128 * 1024;

/// The most different values kept of one chat.
pub const VALUES_A_CHAT_TELLS: usize = 256;

/// The bytes there is room for of each open chat, however much the others told: one value as long
/// as any may be.
pub const A_CHATS_OWN: usize = crate::hookwire::A_VALUE_TOLD_IS_AT_MOST;

/// How many lists of closed chats' values are kept at most, each looked through by itself. Past it two are
/// kept as one ([`Told::keeps_two_as_one`]): a value is let go of only where its bytes have no room.
const CLOSED_KEPT: usize = 64;

/// How many lists are remembered as kept as another ([`Told::merged`]). Of one before those it is not known
/// that it is kept.
const MERGED_KEPT: usize = 4096;

/// What the process remembers: the digests of the values it read, by their length in bytes.
#[derive(Default, Clone)]
struct Seen {
    by_length: Arc<BTreeMap<usize, BTreeSet<Digest>>>,
    /// The digest of each run of [`PIECE`] bytes of each value that has one.
    pieces: Arc<BTreeSet<Digest>>,
    /// A value was read and could not be remembered: every text is then said to hold one.
    blind: bool,
    /// How many times what is remembered has changed ([`generation`]).
    generation: u64,
    /// The values chats told, shared with each search under way.
    told: Arc<Told>,
}

/// The digests of what chats told ([`Teller`]), each chat's apart.
#[derive(Default, Clone)]
struct Told {
    chats: BTreeMap<u64, Arc<OfAChat>>,
    /// Those that closed, [`CLOSED_KEPT`] at most. Their values make room for those of the open ones.
    closed: BTreeSet<u64>,
    /// Those read back from before this start that were not closed ([`kept`]). Their values make
    /// room once no closed one is left to.
    before: BTreeSet<u64>,
    /// Each list let go of that is not settled yet ([`Self::settles`]), by its id.
    gone: Vec<String>,
    /// Each that is kept as another one and is not settled yet, by the ids of the two, in turn.
    merges: Vec<(String, String)>,
    /// Each list that another has whole and that is kept as that one, by their numbers, the newest
    /// [`MERGED_KEPT`].
    merged: BTreeMap<u64, u64>,
}

/// The digests of what one chat told.
#[derive(Default, Clone)]
struct OfAChat {
    /// The id of this list, a random one, by which the chats it reached are kept ([`marked`]).
    list: String,
    /// The bytes of the values taken, each counted once.
    bytes: usize,
    /// Each value as it was told, and its bytes.
    whole: BTreeMap<Digest, usize>,
    /// Each value shorter than [`A_TOLD_PART`], by its length.
    short: BTreeMap<usize, BTreeSet<Digest>>,
    /// Each run of [`A_TOLD_PART`] bytes of every other.
    runs: BTreeSet<Digest>,
}

/// Why a value told was not kept ([`Teller::tell`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotKept {
    /// Its chat told as many as are kept of one.
    ThisChat,
    /// The open chats together told as much as is kept of them.
    Together,
    /// This process has no key to keep a value by.
    NoKey,
}

/// One value to be told, digested before anything is held.
struct Telling {
    bytes: usize,
    whole: Digest,
    short: Option<(usize, Digest)>,
    runs: Vec<Digest>,
}

impl Telling {
    /// `value`, trimmed, and as a screen's text is searched ([`super::forphone::squeezed`]). A run
    /// of one byte over and over is left out, as it is of [`Seen::remember_pieces`].
    fn of(keyed: &Hmac<Sha256>, value: &str) -> Self {
        let trimmed = value.trim();
        let mut telling = Self {
            bytes: value.len(),
            whole: digest(keyed, value.as_bytes()),
            short: None,
            runs: Vec::new(),
        };
        if trimmed.len() < A_TOLD_PART {
            telling.short = (trimmed.len() >= SHORTEST)
                .then(|| (trimmed.len(), digest(keyed, trimmed.as_bytes())));
            return telling;
        }
        let squeezed = zeroize::Zeroizing::new(super::forphone::squeezed(trimmed).0);
        let again = (squeezed.as_str() != trimmed).then_some(squeezed.as_str());
        for one in std::iter::once(trimmed).chain(again) {
            telling.runs.extend(
                one.as_bytes()
                    .windows(A_TOLD_PART)
                    .filter(|run| run.iter().any(|byte| *byte != run[0]))
                    .map(|run| digest(keyed, run)),
            );
        }
        telling
    }
}

impl Told {
    /// This with `telling`, told by `chat`, kept too, or why it is not. None where it was already.
    ///
    /// **What some chats told leaves each other chat its room**: the values of those that closed and of those
    /// read back from before this start go first ([`Self::in_turn`]), and a chat's first [`A_CHATS_OWN`]
    /// bytes are taken whatever the rest told.
    fn taking(&self, chat: u64, telling: Telling) -> Result<Option<Self>, NotKept> {
        let mine = self.chats.get(&chat).cloned().unwrap_or_default();
        if mine.whole.contains_key(&telling.whole) {
            return Ok(None);
        }
        let bytes = mine.bytes.saturating_add(telling.bytes);
        if mine.whole.len() >= VALUES_A_CHAT_TELLS || bytes > A_CHAT_TELLS_AT_MOST {
            return Err(NotKept::ThisChat);
        }
        let mut next = self.clone();
        next.chats.remove(&chat);
        while next.bytes().saturating_add(bytes) > TOLD_AT_MOST {
            if !next.keeps_two_that_share_as_one() && !next.lets_go_of_one() {
                break;
            }
        }
        if next.bytes().saturating_add(bytes) > TOLD_AT_MOST && bytes > A_CHATS_OWN {
            return Err(NotKept::Together);
        }
        let mut mine = Arc::unwrap_or_clone(mine);
        if mine.list.is_empty() {
            mine.list = crate::reopen::mint();
        }
        mine.bytes = bytes;
        mine.whole.insert(telling.whole, telling.bytes);
        if let Some((length, short)) = telling.short {
            mine.short.entry(length).or_default().insert(short);
        }
        mine.runs.extend(telling.runs);
        next.chats.insert(chat, Arc::new(mine));
        Ok(Some(next))
    }

    /// This once `chat` is closed.
    fn closing(&self, chat: u64) -> Self {
        let mut next = self.clone();
        if next.chats.contains_key(&chat) {
            next.closed.insert(chat);
        }
        for at in next.closed.clone() {
            let newest_first: Vec<u64> = next.chats.keys().rev().copied().collect();
            next.merges_into_one_of(at, &newest_first);
        }
        while next.closed.len() > CLOSED_KEPT && next.keeps_two_as_one(&next.closed.clone()) {}
        next
    }

    /// **The list `at` is kept as one of `others` that has its every value**, where there is such a one:
    /// nothing is let go of by it.
    fn merges_into_one_of(&mut self, at: u64, others: &[u64]) {
        let Some(one) = self.chats.get(&at).cloned() else {
            return;
        };
        let has_it = |other: &&u64| {
            let has = |list: &Arc<OfAChat>| one.whole.keys().all(|it| list.whole.contains_key(it));
            **other != at && self.chats.get(*other).is_some_and(has)
        };
        if let Some(into) = others.iter().find(has_it).copied() {
            self.is_kept_as(at, into);
        }
    }

    /// The list `at` is kept as the list `into` from now on, which has its every value.
    fn is_kept_as(&mut self, at: u64, into: u64) {
        let Some(one) = self.chats.remove(&at) else {
            return;
        };
        self.merges
            .push((one.list.clone(), self.chats[&into].list.clone()));
        self.closed.remove(&at);
        self.before.remove(&at);
        for to in self.merged.values_mut().filter(|to| **to == at) {
            *to = into;
        }
        self.merged.insert(at, into);
        while self.merged.len() > MERGED_KEPT {
            self.merged.pop_first();
        }
    }

    /// **Two lists of `every` are kept as one**, which holds the values of both and has reached the chats of
    /// both: two that follow each other in the order they go ([`Self::in_turn`]) and go for the same reason, the
    /// ones with the fewest bytes together. False where there are no such two.
    fn keeps_two_as_one(&mut self, every: &BTreeSet<u64>) -> bool {
        let every = self.in_turn(every);
        let two = every.windows(2).filter(|two| two[0].0 == two[1].0);
        let two = two.map(|two| (two[0].2, two[1].2));
        let bytes = |(one, other): &(u64, u64)| self.chats[one].bytes + self.chats[other].bytes;
        let Some((at, into)) = two.min_by_key(bytes) else {
            return false;
        };
        self.keeps_as_one(at, into);
        true
    }

    /// The list `at` is kept as the list `into`, which takes what it holds.
    fn keeps_as_one(&mut self, at: u64, into: u64) {
        let one = Arc::clone(&self.chats[&at]);
        if let Some(both) = self.chats.get_mut(&into) {
            Arc::make_mut(both).takes(&one);
        }
        self.is_kept_as(at, into);
    }

    /// **Two lists that have a value in common are kept as one**, so that it takes the room of one: those of
    /// the longest such value, of lists that go for the same reason. False where there are no such two. It comes
    /// before any list is let go of, so a value many chats read makes none go.
    fn keeps_two_that_share_as_one(&mut self) -> bool {
        let every = self.in_turn(&self.closed.union(&self.before).copied().collect());
        let mut had = BTreeMap::new();
        let mut longest: Option<(usize, u64, u64)> = None;
        for (goes, _, at) in every {
            for (value, bytes) in &self.chats[&at].whole {
                let Some(other) = had.insert((goes, *value), at) else {
                    continue;
                };
                if longest.is_none_or(|(most, ..)| *bytes > most) {
                    longest = Some((*bytes, other, at));
                }
            }
        }
        let Some((_, at, into)) = longest else {
            return false;
        };
        self.keeps_as_one(at, into);
        true
    }

    /// `every` list, by its number, in the order they are let go of: first those that reached no chat that is
    /// open, and last those that reached one that is not known ([`marked::goes`]). Of these, those of closed
    /// chats go before those from before this start, and then the one that began to tell first.
    fn in_turn(&self, every: &BTreeSet<u64>) -> Vec<(marked::Goes, bool, u64)> {
        let goes = |at: &u64| {
            let list = &self.chats.get(at)?.list;
            Some((marked::goes(list), self.before.contains(at), *at))
        };
        let mut every: Vec<_> = every.iter().filter_map(goes).collect();
        every.sort_unstable();
        every
    }

    /// Lets go of the list `at`, to be settled ([`Self::settles`]).
    fn lets_go_of(&mut self, at: u64) {
        if let Some(gone) = self.chats.remove(&at) {
            self.gone.push(gone.list.clone());
        }
        self.merged.retain(|_, into| *into != at);
    }

    /// Lets go of what one closed chat told, or one from before this start: false where there is none.
    fn lets_go_of_one(&mut self) -> bool {
        let every = self.closed.union(&self.before).copied().collect();
        let Some((_, _, at)) = self.in_turn(&every).first().copied() else {
            return false;
        };
        self.closed.remove(&at);
        self.before.remove(&at);
        self.lets_go_of(at);
        true
    }

    /// Keeps each of [`Self::before`] whose every value another of them has as that one, as those of a
    /// chat taken back that told the same again: the newest is kept.
    fn keeps_each_from_before_once(&mut self) {
        for at in self.before.clone() {
            let newest_first: Vec<u64> = self.before.iter().rev().copied().collect();
            self.merges_into_one_of(at, &newest_first);
        }
    }

    /// The id of every list.
    fn lists(&self) -> impl Iterator<Item = &String> {
        self.chats.values().map(|one| &one.list)
    }

    /// Whether the list `at` is still looked for, by itself or as another's.
    fn keeps(&self, at: u64) -> bool {
        let one = self.merged.get(&at).unwrap_or(&at);
        self.chats.contains_key(one)
    }

    /// **Every list let go of since the last time is settled**, all in one step, before this takes the place of
    /// what was: the chats each reached are marked, and every chat there is where those are not all known
    /// ([`marked::lets_go`]).
    fn settles(&mut self) {
        let merges = std::mem::take(&mut self.merges);
        let gone = std::mem::take(&mut self.gone);
        if !merges.is_empty() || !gone.is_empty() {
            marked::lets_go(&merges, &gone);
        }
    }

    /// The bytes of every value kept.
    fn bytes(&self) -> usize {
        self.chats.values().map(|one| one.bytes).sum()
    }

    /// Where in `text` a told value stands, or [`A_TOLD_PART`] bytes or more of one: `text` is gone
    /// over once for each length shorter than that, and once for every other value together.
    fn found_in(&self, keyed: &Hmac<Sha256>, text: &str) -> Vec<Range<usize>> {
        let short: BTreeSet<usize> = self
            .chats
            .values()
            .flat_map(|one| one.short.keys().copied())
            .collect();
        let long = self.has_runs().then_some(A_TOLD_PART);
        let mut found = Vec::new();
        for length in short.into_iter().chain(long) {
            for (at, run) in text.as_bytes().windows(length).enumerate() {
                let run = digest(keyed, run);
                if self.chats.values().any(|one| one.has(length, &run)) {
                    found.push(at..at + length);
                }
            }
        }
        found
    }

    fn has_runs(&self) -> bool {
        self.chats.values().any(|one| !one.runs.is_empty())
    }

    /// The most bytes a search of a text for a told value has to see together.
    fn longest(&self) -> Option<usize> {
        if self.has_runs() {
            return Some(A_TOLD_PART);
        }
        self.chats
            .values()
            .filter_map(|one| one.short.keys().next_back().copied())
            .max()
    }
}

impl OfAChat {
    /// What `other` holds is here too. A value of both takes no more room than it did.
    fn takes(&mut self, other: &Self) {
        for (value, bytes) in &other.whole {
            if self.whole.insert(*value, *bytes).is_none() {
                self.bytes += bytes;
            }
        }
        for (length, some) in &other.short {
            self.short.entry(*length).or_default().extend(some);
        }
        self.runs.extend(&other.runs);
    }

    /// How many digests are kept of it.
    fn digests(&self) -> usize {
        let short: usize = self.short.values().map(BTreeSet::len).sum();
        self.whole.len() + short + self.runs.len()
    }

    /// Whether `run`, `length` bytes digested, is what is looked for of a value.
    fn has(&self, length: usize, run: &Digest) -> bool {
        if length == A_TOLD_PART {
            self.runs.contains(run)
        } else {
            self.short
                .get(&length)
                .is_some_and(|short| short.contains(run))
        }
    }
}

static SEEN: LazyLock<Mutex<Arc<Seen>>> = LazyLock::new(Mutex::default);

fn held() -> MutexGuard<'static, Arc<Seen>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is remembered now, for one search: nothing is held as it goes.
fn seen() -> Arc<Seen> {
    Arc::clone(&held())
}

/// The process's keyed digest, made once; `None` where no random key could be made.
pub(super) fn keyed() -> Option<&'static Hmac<Sha256>> {
    made().map(|(keyed, _)| keyed)
}

/// The bytes of that key, which leave this process only with what is digested under it, for the
/// project's home ([`given`]).
fn raw_key() -> Option<given::RawKey> {
    made().map(|(_, raw)| Arc::clone(raw))
}

fn made() -> Option<&'static (Hmac<Sha256>, given::RawKey)> {
    static KEYED: OnceLock<Option<(Hmac<Sha256>, given::RawKey)>> = OnceLock::new();
    KEYED
        .get_or_init(|| {
            let mut key = zeroize::Zeroizing::new(vec![0u8; 32]);
            getrandom::fill(key.as_mut_slice()).ok()?;
            Some((Hmac::new_from_slice(&key).ok()?, Arc::new(key)))
        })
        .as_ref()
}

pub(super) fn digest(keyed: &Hmac<Sha256>, bytes: &[u8]) -> Digest {
    #[cfg(test)]
    tests::DIGESTED.set(tests::DIGESTED.get() + 1);
    let mut mac = keyed.clone();
    mac.update(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&mac.finalize().into_bytes());
    out
}

impl Seen {
    /// Remembers `value` under `keyed`; with no key, goes blind instead.
    fn remember(&mut self, keyed: Option<&Hmac<Sha256>>, value: &str) {
        for one in [value, value.trim()] {
            let bytes = one.as_bytes();
            if bytes.len() < SHORTEST {
                continue;
            }
            let changed = match keyed {
                Some(keyed) => Arc::make_mut(&mut self.by_length)
                    .entry(bytes.len())
                    .or_default()
                    .insert(digest(keyed, bytes)),
                None => !std::mem::replace(&mut self.blind, true),
            };
            if changed {
                self.generation = self.generation.wrapping_add(1);
            }
            if let (true, Some(keyed)) = (changed, keyed) {
                self.remember_pieces(keyed, one);
            }
        }
    }

    /// Keeps each run of [`PIECE`] bytes of `value`, as written and as a screen's text is
    /// searched ([`super::forphone::squeezed`]), where a value of several lines has no line ends.
    /// A run of one byte over and over is left out: it is a rule or a gap, and no part of a
    /// value a reader could tell.
    fn remember_pieces(&mut self, keyed: &Hmac<Sha256>, value: &str) {
        let squeezed = zeroize::Zeroizing::new(super::forphone::squeezed(value).0);
        for one in [value, squeezed.as_str()] {
            Arc::make_mut(&mut self.pieces).extend(
                one.as_bytes()
                    .windows(PIECE)
                    .filter(|run| run.iter().any(|byte| *byte != run[0]))
                    .map(|run| digest(keyed, run)),
            );
        }
    }

    /// Where in `text` a part of a remembered value stands ([`pieces_in`]).
    fn pieces_in(&self, keyed: Option<&Hmac<Sha256>>, text: &str) -> Vec<Range<usize>> {
        let whole = || std::iter::once(0..text.len()).filter(|all| !all.is_empty());
        if self.blind {
            return whole().collect();
        }
        if self.pieces.is_empty() {
            return Vec::new();
        }
        let Some(keyed) = keyed else {
            return whole().collect();
        };
        let found = text
            .as_bytes()
            .windows(PIECE)
            .enumerate()
            .filter(|(_, run)| self.pieces.contains(&digest(keyed, run)))
            .map(|(at, _)| at..at + PIECE)
            .collect();
        joined(found, text)
    }

    /// Whether `text` holds a remembered value; true for every text once blind, or where a
    /// value was remembered and no key is at hand.
    fn holds(&self, keyed: Option<&Hmac<Sha256>>, text: &str) -> bool {
        if self.blind {
            return true;
        }
        if self.by_length.is_empty() {
            return false;
        }
        let Some(keyed) = keyed else {
            return true;
        };
        let bytes = text.as_bytes();
        self.by_length.iter().any(|(length, digests)| {
            bytes
                .windows(*length)
                .any(|run| digests.contains(&digest(keyed, run)))
        })
    }

    /// The most bytes a search of a text has to see together ([`longest`]).
    fn longest(&self) -> Option<usize> {
        let remembered = self.by_length.keys().next_back().copied();
        remembered.max(self.told.longest())
    }

    /// Whether `value` is remembered ([`knows`]).
    fn knows(&self, keyed: Option<&Hmac<Sha256>>, value: &str) -> bool {
        self.blind
            || keyed.is_some_and(|keyed| {
                self.by_length
                    .get(&value.len())
                    .is_some_and(|digests| digests.contains(&digest(keyed, value.as_bytes())))
            })
    }

    /// Where in `text` a value remembered or told stands ([`found_for_a_phone`]).
    fn found_for_a_phone(&self, keyed: Option<&Hmac<Sha256>>, text: &str) -> Vec<Range<usize>> {
        let mut found = self.found_in(keyed, text);
        if !self.blind
            && let Some(keyed) = keyed
        {
            found.extend(self.told.found_in(keyed, text));
        }
        joined(found, text)
    }

    /// Where in `text` a remembered value stands ([`found_in`]); the whole of a text that is
    /// not empty once blind, or where a value was remembered and no key is at hand.
    fn found_in(&self, keyed: Option<&Hmac<Sha256>>, text: &str) -> Vec<Range<usize>> {
        let whole = || -> Vec<Range<usize>> {
            (!text.is_empty())
                .then_some(0..text.len())
                .into_iter()
                .collect()
        };
        if self.blind {
            return whole();
        }
        if self.by_length.is_empty() {
            return Vec::new();
        }
        let Some(keyed) = keyed else {
            return whole();
        };
        let bytes = text.as_bytes();
        let mut found: Vec<Range<usize>> = Vec::new();
        for (length, digests) in self.by_length.iter() {
            for (at, run) in bytes.windows(*length).enumerate() {
                if digests.contains(&digest(keyed, run)) {
                    found.push(at..at + length);
                }
            }
        }
        joined(found, text)
    }
}

/// `found` in order, each run of spans that overlap or touch joined into one, and each widened
/// to fall between characters of `text`. A value's bytes stand between characters wherever
/// they are found, so the widening changes nothing a digest did not get wrong.
fn joined(mut found: Vec<Range<usize>>, text: &str) -> Vec<Range<usize>> {
    found.sort_by_key(|span| (span.start, span.end));
    let mut joined: Vec<Range<usize>> = Vec::new();
    for mut span in found {
        while !text.is_char_boundary(span.start) {
            span.start -= 1;
        }
        while !text.is_char_boundary(span.end) {
            span.end += 1;
        }
        match joined.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => joined.push(span),
        }
    }
    joined
}

/// **Remembers `value`, read from or stored in a vault**: from now on [`holds`] finds it in any
/// text, as written and with the white space around it trimmed, which a value read from a file
/// often carries.
pub fn remember(value: &str) {
    let changed = kept::remember(value).unwrap_or_else(|| {
        given::read_too(value, || {
            let mut held = held();
            let seen = Arc::make_mut(&mut held);
            let before = seen.generation;
            seen.remember(keyed(), value);
            seen.generation != before
        })
    });
    if changed {
        told_remembered();
    }
}

/// [`remember`] in a process that could make no key: it is blind from then on, so only a test that
/// has the process to itself calls this.
#[cfg(test)]
pub(crate) fn remember_with_no_key(value: &str) {
    Arc::make_mut(&mut held()).remember(None, value);
}

/// **Whether `value` itself is one [`remember`] was given**: the whole of it, byte for byte. True of
/// any value once one could not be remembered.
pub fn knows(value: &str) -> bool {
    seen().knows(keyed(), value)
        || others()
            .iter()
            .any(|(seen, key)| seen.knows(Some(key), value))
}

/// What is searched beside what this process learned, each under its own key: what is kept across a
/// restart ([`kept`]), and what another process of the app gave this one ([`given`]).
fn others() -> Vec<(Arc<Seen>, Hmac<Sha256>)> {
    let mut others = given::searched();
    others.extend(kept::searched());
    others
}

/// **One chat, as it tells this process the values its commands read from a vault**
/// ([`super::tells`]). Once this is let go of the chat is closed: what it told is kept while there
/// is room and no more than `CLOSED_KEPT` closed chats' are, and goes before any open chat's.
#[derive(Debug)]
pub struct Teller(u64);

impl Default for Teller {
    fn default() -> Self {
        // Past the number of any chat read back from before a restart, which began to tell first.
        static NEXT: AtomicU64 = AtomicU64::new(1 << 32);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Teller {
    /// **Takes `value`**: from now on [`found_for_a_phone`] finds it, trimmed, and any
    /// [`A_TOLD_PART`] bytes together of it. Otherwise why it is not kept.
    pub fn tell(&self, value: &str) -> Result<(), NotKept> {
        self.tell_read_by(value, None)
    }

    /// [`Self::tell`], of a value that the chat of the lasting id `reader` read: as it is let go of, that
    /// chat and those its words went to are marked, and no other. With no id, every chat there is then is.
    pub fn tell_read_by(&self, value: &str, reader: Option<&str>) -> Result<(), NotKept> {
        if keyed().is_some() && knows(value) {
            kept::settles();
            return Ok(());
        }
        self.tells(value, reader)
    }

    /// [`Self::tell`], with `value` kept as told by this one also where the process has it already:
    /// it is then looked for as long as [`keeps_all_of`] says that this one's are.
    pub fn tell_as_its_own(&self, value: &str) -> Result<(), NotKept> {
        self.tells(value, None)
    }

    /// `told` with `telling` in this one's list, which `reader` read: none where it was there.
    fn told_in(
        &self,
        told: &Told,
        telling: Telling,
        reader: Option<&str>,
    ) -> Result<Option<Told>, NotKept> {
        let next = told.taking(self.0, telling)?;
        if let Some(one) = next.as_ref().unwrap_or(told).chats.get(&self.0) {
            marked::is_told(&one.list, reader, !told.chats.contains_key(&self.0));
        }
        Ok(next)
    }

    fn tells(&self, value: &str, reader: Option<&str>) -> Result<(), NotKept> {
        let own = keyed().ok_or(NotKept::NoKey)?;
        let changed = if let Some((_, key)) = kept::searched() {
            let telling = Telling::of(&key, value);
            let _one_at_a_time = changing();
            let next = self.told_in(&told_kept(), telling, reader)?;
            next.map(|next| kept::now_told(next, true)).is_some()
        } else {
            let telling = Telling::of(own, value);
            let _one_at_a_time = changing();
            let next = self.told_in(&seen().told, telling, reader)?;
            let changed = next.is_some();
            if let Some(next) = next {
                let next = settled(next);
                given::told_too(value, || takes_its_place(next));
                kept::missed();
            }
            changed
        };
        // With nothing held, as the keyring may take its time.
        kept::settles();
        if changed {
            told_remembered();
        }
        Ok(())
    }
}

impl Teller {
    /// Its number among all, by which it is asked after once it is gone ([`keeps_all_of`]).
    pub fn number(&self) -> u64 {
        self.0
    }
}

/// **Whether all that each [`Teller`] of `numbers` told is still looked for**, one that closed among
/// them: what one told is let go of for room, and nothing else says so.
pub fn keeps_all_of(numbers: &BTreeSet<u64>) -> bool {
    let (own, kept) = (seen(), told_kept());
    let keeps = |one: &u64| own.told.keeps(*one) || kept.keeps(*one);
    numbers.iter().all(keeps)
}

/// **What the app remembers is known from now on**, or it keeps none: of a list that is not there no more is
/// to be known.
fn it_is_known_what_is_kept() {
    let _one_at_a_time = changing();
    let (own, kept) = (seen(), told_kept());
    marked::keeps_only(&own.told.lists().chain(kept.lists()).cloned().collect());
}

/// How many lists there are of which not every chat they reached is known, for a test of what makes one so.
#[cfg(any(test, feature = "test-support"))]
pub fn lists_not_known_for_tests() -> usize {
    let (own, kept) = (seen(), told_kept());
    let lists: BTreeSet<&String> = own.told.lists().chain(kept.lists()).collect();
    let is_so = |list: &&&String| marked::goes(list) == marked::Goes::Last;
    lists.iter().filter(is_so).count()
}

impl Drop for Teller {
    fn drop(&mut self) {
        let _one_at_a_time = changing();
        let next = seen().told.closing(self.0);
        now_told(next);
        let kept = told_kept();
        if kept.chats.contains_key(&self.0) {
            kept::now_told(kept.closing(self.0), false);
        }
    }
}

/// What chats told, of what is kept across a restart.
fn told_kept() -> Arc<Told> {
    kept::searched()
        .map(|(kept, _)| Arc::clone(&kept.told))
        .unwrap_or_default()
}

/// Held while what chats told is changed, so what is remembered is held only as the new takes the
/// place of the old, and never as it is made.
fn changing() -> MutexGuard<'static, ()> {
    static CHANGING: Mutex<()> = Mutex::new(());
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What chats told is `next` from now on.
fn now_told(next: Told) {
    takes_its_place(settled(next));
}

/// `next`, with what is let go of by it settled ([`Told::settles`]): before it takes the place of what was,
/// and with nothing held that a search waits for, as the disk is waited for.
fn settled(mut next: Told) -> Told {
    next.settles();
    next
}

/// What chats told is `next`, which is [`settled`]. What it was is let go of with nothing held.
fn takes_its_place(next: Told) {
    let next = Arc::new(next);
    let was = {
        let mut held = held();
        let seen = Arc::make_mut(&mut held);
        seen.generation = seen.generation.wrapping_add(1);
        std::mem::replace(&mut seen.told, next)
    };
    drop(was);
}

/// **[`found_in`], with every value a chat told found too** ([`Teller::tell`]): for what a phone is shown
/// and nothing else.
pub fn found_for_a_phone(text: &str) -> Vec<Range<usize>> {
    found_by(text, Seen::found_for_a_phone)
}

/// A search of a text, under a key.
type Find = fn(&Seen, Option<&Hmac<Sha256>>, &str) -> Vec<Range<usize>>;

/// Where `find` finds something in `text`, in what this process learned and in what else is searched
/// ([`others`]).
fn found_by(text: &str, find: Find) -> Vec<Range<usize>> {
    let mut found = find(&seen(), keyed(), text);
    let others = others();
    if others.is_empty() {
        return found;
    }
    for (seen, key) in &others {
        found.extend(find(seen, Some(key), text));
    }
    joined(found, text)
}

/// What is told each time what [`remember`] holds changes ([`when_remembered`]).
pub type Remembered = Arc<dyn Fn() + Send + Sync>;

/// Those told when what is remembered changes, each for as long as its owner keeps it.
static TOLD: Mutex<Vec<Weak<dyn Fn() + Send + Sync>>> = Mutex::new(Vec::new());

fn tellers() -> MutexGuard<'static, Vec<Weak<dyn Fn() + Send + Sync>>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **`told` is called each time what [`remember`] holds changes**, on the thread that
/// remembered it, after it has, and with no lock of this module held: a store that kept a
/// chat's words masked before the value was known masks them again then, not only when they are
/// next read (the review of #4905). Told only while the caller keeps `told`; held here weakly.
pub fn when_remembered(told: &Remembered) {
    tellers().push(Arc::downgrade(told));
}

fn told_remembered() {
    let live: Vec<Remembered> = {
        let mut tellers = tellers();
        tellers.retain(|one| one.strong_count() > 0);
        tellers.iter().filter_map(Weak::upgrade).collect()
    };
    for one in live {
        one();
    }
}

/// **Whether `text` holds a value [`remember`] was given**, anywhere in it, byte for byte. True
/// for every text once a value could not be remembered.
pub fn holds(text: &str) -> bool {
    seen().holds(keyed(), text)
        || others()
            .iter()
            .any(|(seen, key)| seen.holds(Some(key), text))
}

/// **How many times what [`remember`] holds has changed**: a caller that keeps what it worked
/// out from [`holds`] or [`found_in`] keeps it only while this stays the same.
pub fn generation() -> u64 {
    let kept = kept::searched().map_or(0, |(kept, _)| kept.generation);
    seen()
        .generation
        .wrapping_add(kept)
        .wrapping_add(given::generation())
}

/// **The length in bytes of the longest value [`remember`] holds**, or of what is looked for of one
/// a chat told ([`Teller::tell`]) where that is longer: `None` while there is none, and `usize::MAX` once a
/// value could not be remembered, as any length could then be one.
pub fn longest() -> Option<usize> {
    let seen = seen();
    if seen.blind {
        return Some(usize::MAX);
    }
    let others = others().iter().filter_map(|(seen, _)| seen.longest()).max();
    seen.longest().max(others)
}

/// **Where in `text` a value [`remember`] was given stands**: each stretch of its bytes, in
/// order, those that overlap or touch joined into one, for a caller that masks them (#1047).
/// Once a value could not be remembered it is the whole of every text that is not empty, as
/// [`holds`] is then true of every text.
pub fn found_in(text: &str) -> Vec<Range<usize>> {
    found_by(text, Seen::found_in)
}

/// **Where in `text` [`PIECE`] bytes or more of a value [`remember`] was given stand together**,
/// as [`found_in`] says where a whole one does: for a caller that shows a text a value may be
/// drawn in only in part. The whole of a text once a value could not be remembered.
pub fn pieces_in(text: &str) -> Vec<Range<usize>> {
    found_by(text, Seen::pieces_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The store is the process's, so each test remembers values no other test uses.

    std::thread_local! {
        /// How many digests this thread made.
        pub(super) static DIGESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Has a chat of its own, open for as long as the test runs, tell `value`.
    fn tell(value: &str) -> bool {
        let teller = Teller::default();
        let kept = teller.tell(value).is_ok();
        std::mem::forget(teller);
        kept
    }

    /// A value of `bytes` bytes, unlike that of any other `at`.
    fn telling(at: usize, bytes: usize) -> Telling {
        Telling {
            bytes,
            whole: digest(keyed().unwrap(), &at.to_le_bytes()),
            short: None,
            runs: Vec::new(),
        }
    }

    /// What is kept once chats 1 to 4 told as much as is kept of all chats together.
    fn full() -> Told {
        (1..=4).fold(Told::default(), |told, chat: u8| {
            told.taking(
                u64::from(chat),
                telling(usize::from(chat), A_CHAT_TELLS_AT_MOST),
            )
            .unwrap()
            .unwrap()
        })
    }

    #[test]
    fn a_told_value_is_found_for_a_phone_and_changes_no_other_text() {
        let value = "told-by-a-chat-Rm4 and its words";
        assert!(tell(value));
        assert!(tell(value), "another chat tells it too");
        assert!(!knows(value), "it is none this process read");
        let text = format!("run {value} now");
        let at = 4..4 + value.len();
        assert_eq!(found_for_a_phone(&text), std::slice::from_ref(&at));
        assert!(!holds(&text));
        assert!(found_in(&text).is_empty());
        assert!(pieces_in(&text).is_empty());
        assert_eq!(super::super::mcpstart::masked(&text), text);
        // One shorter than the part that is looked for is found whole.
        assert!(tell(" sh0rt-Wq7\n"));
        let found = found_for_a_phone("a sh0rt-Wq7 b");
        assert_eq!(found, std::slice::from_ref(&(2..11)));
    }

    #[test]
    fn a_text_that_shares_a_few_words_with_a_told_value_is_shown() {
        let shared = "status: running";
        assert!(shared.len() > PIECE && shared.len() < A_TOLD_PART);
        assert!(tell(&format!("Tk6/{shared}/Tk7 until told")));
        let text = format!("[x] {shared} for 2m");
        assert!(found_for_a_phone(&text).is_empty());
        assert!(pieces_in(&text).is_empty());
        let found = found_for_a_phone(&format!("[x] {shared}/Tk7"));
        assert_eq!(found, std::slice::from_ref(&(4..23)));
    }

    #[test]
    fn a_text_is_gone_over_no_more_often_for_many_told_values_than_for_a_few() {
        let teller = Teller::default();
        for length in 4_usize..260 {
            let value: String = (0..length)
                .map(|at| char::from(b'a' + u8::try_from((at * at + length) % 26).unwrap()))
                .collect();
            assert_eq!(teller.tell(&value), Ok(()));
        }
        let text = "0123456789 ".repeat(400);
        // Of the values of this process, only those told: other tests remember some of their own.
        let told = Arc::clone(&seen().told);
        DIGESTED.set(0);
        assert!(told.found_in(keyed().unwrap(), &text).is_empty());
        let most = text.len() * A_TOLD_PART;
        assert!(DIGESTED.get() <= most, "{} digests", DIGESTED.get());
        assert!(longest().is_some_and(|longest| longest >= A_TOLD_PART));
    }

    #[test]
    fn a_chat_tells_so_many_values_and_so_many_bytes_and_another_chat_its_own() {
        let mut told = Told::default();
        for at in 0..VALUES_A_CHAT_TELLS {
            told = told.taking(1, telling(at, 20)).unwrap().unwrap();
        }
        let one_more = |told: &Told, chat, bytes| told.taking(chat, telling(1000, bytes)).err();
        assert_eq!(one_more(&told, 1, 20), Some(NotKept::ThisChat));
        assert!(
            told.taking(1, telling(0, 20)).unwrap().is_none(),
            "it has it"
        );
        told = told
            .taking(2, telling(0, A_CHAT_TELLS_AT_MOST))
            .unwrap()
            .unwrap();
        assert_eq!(one_more(&told, 2, 1), Some(NotKept::ThisChat));
        assert_eq!(one_more(&told, 3, 20), None);
    }

    #[test]
    fn what_some_chats_told_leaves_every_other_chat_room_of_its_own() {
        let mut told = full();
        assert_eq!(told.bytes(), TOLD_AT_MOST);
        for chat in 5..9 {
            told = told
                .taking(chat, telling(1, A_CHATS_OWN))
                .expect("a chat has room of its own")
                .unwrap();
            assert_eq!(
                told.taking(chat, telling(2, 1)).err(),
                Some(NotKept::Together)
            );
        }
        assert_eq!(told.chats.len(), 8, "no open chat's values are let go of");
    }

    #[test]
    fn what_a_closed_chat_told_makes_room_for_an_open_one() {
        let told = full().closing(2);
        assert!(told.chats.contains_key(&2), "nothing needs its room yet");
        let told = told
            .taking(5, telling(1, A_CHAT_TELLS_AT_MOST))
            .expect("the closed chat's room is free")
            .unwrap();
        assert_eq!(told.chats.keys().copied().collect::<Vec<_>>(), [1, 3, 4, 5]);
        assert_eq!(told.bytes(), TOLD_AT_MOST);
        // And of many closed ones that told little there are only so many lists, which hold what each told.
        let many = (0..100).fold(Told::default(), |told, chat| {
            closed(&told, chat, chat as usize)
        });
        assert_eq!(many.chats.len(), CLOSED_KEPT);
        assert_eq!((many.gone.len(), many.merges.len()), (0, 100 - CLOSED_KEPT));
        assert_eq!(many.bytes(), 100 * 20);
        for at in 0..100 {
            let whole = telling(at, 20).whole;
            assert!(
                many.chats
                    .values()
                    .any(|one| one.whole.contains_key(&whole)),
                "{at}"
            );
            assert!(many.keeps(at as u64), "{at}");
        }
    }

    /// A value that many chats read takes the room of one, however many of their lists are kept as one.
    #[test]
    fn a_value_two_lists_have_is_counted_once_as_they_are_kept_as_one() {
        let of = |every: &[(usize, usize)]| {
            let mut one = OfAChat::default();
            for (value, bytes) in every {
                one.whole.insert(telling(*value, *bytes).whole, *bytes);
                one.bytes += bytes;
            }
            one
        };
        let mut both = of(&[(1, 4096), (2, 50)]);

        both.takes(&of(&[(1, 4096), (3, 60)]));

        assert_eq!((both.bytes, both.whole.len()), (4096 + 50 + 60, 3));
    }

    /// #10619: each of a hundred tasks reads one long value they all read, and one of its own.
    #[test]
    fn a_long_value_many_closed_chats_read_makes_no_list_go() {
        const SHARED: usize = 12 * 1024;
        let mut many = Told::default();
        for chat in 1..=100u8 {
            for (value, bytes) in [(0, SHARED), (usize::from(chat), 50)] {
                many = many
                    .taking(chat.into(), telling(value, bytes))
                    .ok()
                    .flatten()
                    .unwrap();
            }
            many = many.closing(chat.into());
        }

        assert_eq!(many.gone.len(), 0);
        for (value, bytes) in (0..=100).map(|at| (at, if at == 0 { SHARED } else { 50 })) {
            let whole = telling(value, bytes).whole;
            let mut every = many.chats.values();
            assert!(every.any(|one| one.whole.contains_key(&whole)), "{value}");
        }
    }

    /// Of a list kept as another so long ago it is not known any more, which is never said to be kept.
    #[test]
    fn so_many_lists_are_remembered_as_kept_as_another_and_no_more() {
        let mut told = closed(&Told::default(), 9_000, 1);
        told.merged = (0..MERGED_KEPT as u64).map(|at| (at, 9_000)).collect();
        assert!(told.keeps(0));

        let told = closed(&told, 9_001, 1);

        assert_eq!(told.merged.len(), MERGED_KEPT);
        assert!(!told.keeps(0) && told.keeps(1) && told.keeps(9_000) && told.keeps(9_001));
    }

    /// Those with the least room, of two that go for the same reason: so no chat is marked by another's list
    /// sooner than by its own.
    #[test]
    fn two_lists_are_kept_as_one_only_where_they_go_for_the_same_reason() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        starts_again_for_tests(Some(dir.path().to_path_buf()));
        let mut told = Told::default();
        let every: [(u64, usize, bool); 5] = [
            (0, 20, false),
            (1, 20, true),
            (2, 50, false),
            (3, 90, false),
            (4, 20, true),
        ];
        for (at, bytes, is_read_by_an_open_one) in every {
            let value = usize::try_from(at).unwrap();
            told = told
                .taking(at, telling(value, bytes))
                .unwrap()
                .unwrap()
                .closing(at);
            let reader = crate::reopen::mint();
            if is_read_by_an_open_one {
                is_open(&reader);
            }
            marked::is_told(&told.chats[&at].list, Some(&reader), true);
        }

        for left in [vec![0, 2, 3, 4], vec![2, 3, 4], vec![3, 4]] {
            assert!(told.keeps_two_as_one(&told.closed.clone()));
            told.settles();
            assert_eq!(told.closed.iter().copied().collect::<Vec<_>>(), left);
        }
        assert!(
            !told.keeps_two_as_one(&told.closed.clone()),
            "one is open's"
        );
        assert!(told.lets_go_of_one());
        assert_eq!(
            told.closed.iter().copied().collect::<Vec<_>>(),
            [4],
            "it goes last"
        );
        assert!(!any_is_marked());
        told.settles();
        assert!(any_is_marked());
    }

    /// `told` once chat `chat` told the value `value` and closed.
    fn closed(told: &Told, chat: u64, value: usize) -> Told {
        let next = told.taking(chat, telling(value, 20)).unwrap().unwrap();
        next.closing(chat)
    }

    #[test]
    fn closed_chats_that_told_the_same_are_kept_as_one_and_each_is_asked_after() {
        let told = (0..100).fold(Told::default(), |told, chat| closed(&told, chat, 1));

        assert_eq!((told.chats.len(), told.gone.len()), (1, 0));
        assert_eq!(told.merges.len(), 99, "each is kept as the next");
        let last = &told.chats.values().next().unwrap().list;
        assert_eq!(told.merges.last().map(|(_, into)| into), Some(last));
        assert!((0..100).all(|chat| told.keeps(chat)));

        // Let go of, none of them is kept.
        let mut none = told.clone();
        assert!(none.lets_go_of_one());
        assert!((0..100).all(|chat| !none.keeps(chat)));
        assert_eq!(none.gone, std::slice::from_ref(last));
    }

    /// The values of the open chats take the room of every closed one in one step.
    #[test]
    fn one_value_that_pushes_out_several_closed_chats_values_marks_the_chats_of_each() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        starts_again_for_tests(Some(dir.path().to_path_buf()));
        let mut told = Told::default();
        let mut reached = Vec::new();
        for at in 0..3 {
            let [reader, asked, last] = std::array::from_fn(|_| crate::reopen::mint());
            told = closed(&told, at, usize::try_from(at).unwrap());
            marked::is_told(&told.chats[&at].list, Some(&reader), true);
            assert!(!gives_words_unwritten(
                std::slice::from_ref(&reader),
                true,
                &asked
            ));
            assert!(!gives_words_unwritten(
                std::slice::from_ref(&asked),
                true,
                &last
            ));
            reached.extend([reader, asked, last]);
        }
        for at in 10..13 {
            let much = telling(usize::try_from(at).unwrap(), A_CHAT_TELLS_AT_MOST);
            told = told.taking(at, much).unwrap().unwrap();
        }
        assert_eq!(told.gone.len(), 0);

        told = told
            .taking(13, telling(13, A_CHAT_TELLS_AT_MOST))
            .unwrap()
            .unwrap();
        assert_eq!(told.gone.len(), 3);
        told.settles();

        assert!(reached.iter().all(|id| is_marked(id)));
        assert!(
            !is_marked(&crate::reopen::mint()),
            "it is known whom each reached"
        );
    }

    #[test]
    fn a_closed_chats_values_let_go_of_mark_the_chats_that_may_repeat_them_and_no_other() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        kept::starts_with_no_file_for_tests();
        starts_again_for_tests(Some(dir.path().to_path_buf()));
        let [first, asked, last, other] = std::array::from_fn(|_| crate::reopen::mint());
        began_here(&other);
        let since = unknown_before();
        let tells = |at: usize, id: &str| {
            let told =
                Teller::default().tell_read_by(&format!("told-by-closed-chat-{at}"), Some(id));
            assert_eq!(told, Ok(()));
        };
        let gives = |from: &String, to: &String| {
            assert!(!gives_words_unwritten(std::slice::from_ref(from), true, to));
        };

        // The first one's words go to another, and that one's to a third.
        tells(0, &first);
        gives(&first, &asked);
        gives(&asked, &last);
        gives(&other, &crate::reopen::mint());
        for at in 1..2 * CLOSED_KEPT {
            tells(at, &crate::reopen::mint());
        }
        assert!(!any_is_marked(), "there is room for each");
        takes_all_the_room();

        for one in [&first, &asked, &last] {
            assert!(is_marked(one));
        }
        assert!(!is_marked(&other));
        assert_eq!(unknown_before(), since, "it is known who may repeat it");
        // Words that were on their way as it was let go of.
        let late = crate::reopen::mint();
        assert!(gives_words_unwritten(&[first], true, &late));
        assert!(is_marked(&late));
    }

    /// Closed chats tell so much that what any other closed one told is let go of.
    fn takes_all_the_room() {
        for at in 0..TOLD_AT_MOST / A_CHAT_TELLS_AT_MOST {
            // One byte over and over, so there is no part of it to look for.
            let much = "z".repeat(A_CHAT_TELLS_AT_MOST - at);
            assert_eq!(Teller::default().tell(&much), Ok(()));
        }
    }

    #[test]
    fn a_closed_chats_values_let_go_of_mark_every_chat_there_is_where_its_id_is_not_known() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        kept::starts_with_no_file_for_tests();
        starts_again_for_tests(Some(dir.path().to_path_buf()));
        let of_now = crate::reopen::mint();
        began_here(&of_now);
        assert_eq!(Teller::default().tell("told-by-a-closed-chat-Ge4"), Ok(()));
        show_whole(&of_now);
        let since = unknown_before();
        assert!(!is_marked(&of_now));

        takes_all_the_room();

        assert!(found_for_a_phone("told-by-a-closed-chat-Ge4").is_empty());
        assert!(is_marked(&of_now), "it may have been given it");
        // What the person said of a chat from before stays, and says nothing of this.
        assert_eq!((unknown_before(), is_shown_whole(&of_now)), (since, true));
        let after = crate::reopen::mint();
        began_here(&after);
        assert!(!is_marked(&after));
        // Nor do the others of that kind that were there before it began mark it.
        takes_all_the_room();
        assert!(!is_marked(&after));
        // One told since does, as it may have read that.
        assert_eq!(
            Teller::default().tell(&"y".repeat(A_CHAT_TELLS_AT_MOST)),
            Ok(())
        );
        assert!(is_marked(&after));
        let last = crate::reopen::mint();
        began_here(&last);
        assert!(!is_marked(&last));
    }

    #[test]
    fn a_teller_let_go_of_is_a_closed_chat() {
        let teller = Teller::default();
        assert_eq!(teller.tell("told-and-closed-Fd8 it was"), Ok(()));
        let chat = teller.0;
        assert!(!seen().told.closed.contains(&chat));
        drop(teller);
        assert!(seen().told.closed.contains(&chat));
        assert!(!found_for_a_phone("told-and-closed-Fd8 it was").is_empty());
    }

    #[test]
    fn a_value_is_told_while_a_text_is_searched() {
        let searching = seen();
        assert!(tell("told-during-a-search-Jx2"));
        assert!(
            searching
                .found_for_a_phone(keyed(), "told-during-a-search-Jx2")
                .is_empty(),
            "a search goes over what there was as it began"
        );
        assert!(!found_for_a_phone("told-during-a-search-Jx2").is_empty());
    }

    #[test]
    fn a_remembered_value_is_found_anywhere_in_a_text_and_nothing_else_is() {
        remember("plain words vault value 7f3a");
        assert!(holds(
            "the password is plain words vault value 7f3a, use it"
        ));
        assert!(holds("plain words vault value 7f3a"));
        assert!(!holds("plain words vault value 7f3"));
        assert!(!holds("plain words vault value 7f3b"));
    }

    #[test]
    fn a_value_is_known_whole_and_a_text_that_holds_it_is_not() {
        let value = "known-whole-vault-value-3d18";
        assert!(!knows(value));
        remember(value);
        assert!(knows(value));
        assert!(!knows(&value[1..]));
        assert!(!knows(&format!("{value} ")));
    }

    #[test]
    fn a_value_read_with_white_space_around_it_is_found_without_it() {
        remember("  trimmed-vault-value-41c9\n");
        assert!(holds("it is trimmed-vault-value-41c9 here"));
    }

    #[test]
    fn a_value_is_found_beside_text_in_any_script() {
        remember("ключ-хранилища-9d2e");
        assert!(holds("значение: ключ-хранилища-9d2e."));
    }

    #[test]
    fn a_value_shorter_than_the_shortest_is_not_remembered() {
        remember("q7z");
        assert!(!holds("q7z"));
    }

    #[test]
    fn each_place_a_remembered_value_stands_is_found_and_touching_ones_are_joined() {
        remember("spans-vault-value-a1");
        remember("value-a1-and-more-b2");
        let text = "x spans-vault-value-a1 y spans-vault-value-a1-and-more-b2 z";
        let found = found_in(text);
        assert_eq!(
            found
                .iter()
                .map(|span| &text[span.clone()])
                .collect::<Vec<_>>(),
            ["spans-vault-value-a1", "spans-vault-value-a1-and-more-b2"]
        );
        assert!(found_in("nothing of the kind").is_empty());
        // Beside text in another script, each span still falls between characters.
        remember("ключ-пролёта-5c0f");
        let text = "значение: ключ-пролёта-5c0f.";
        assert_eq!(
            found_in(text)
                .iter()
                .map(|span| &text[span.clone()])
                .collect::<Vec<_>>(),
            ["ключ-пролёта-5c0f"]
        );
    }

    #[test]
    fn eight_bytes_of_a_value_are_a_part_of_it_and_seven_are_not() {
        remember("Kx9-part-vault-Qw7z2");
        let text = "ends in vault-Qw7z2";
        assert!(!holds(text), "the value is not there whole");
        let found = pieces_in(text);
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], "vault-Qw7z2");
        assert!(pieces_in("starts Kx9-par").is_empty());
        assert!(pieces_in("starts Kx9-part").len() == 1);
    }

    #[test]
    fn a_part_of_a_value_of_several_lines_is_found_over_its_line_end() {
        remember("first-Hq3\n  second-Vb8-line");
        assert_eq!(pieces_in("Hq3second").len(), 1);
    }

    #[test]
    fn a_run_of_one_byte_is_no_part_of_a_value() {
        remember("Zt4----------------Zt5-ruled");
        assert!(pieces_in("----------------").is_empty());
        assert_eq!(pieces_in("Zt4-----").len(), 1);
    }

    #[test]
    fn with_no_key_every_text_holds_a_part_of_a_value() {
        let mut alone = Seen::default();
        alone.remember(None, "a value no key could digest");
        let whole = 0..9;
        assert_eq!(
            alone.pieces_in(None, "any words"),
            std::slice::from_ref(&whole)
        );
        assert!(alone.pieces_in(None, "").is_empty());
    }

    #[test]
    fn remembering_a_new_value_moves_the_generation_and_the_longest_counts_it() {
        let before = generation();
        let value = format!("{}-{}", "generation value", "x".repeat(300));
        remember(&value);
        assert_ne!(generation(), before);
        assert!(longest().is_some_and(|longest| longest >= value.len()));
        // A value held already changes nothing, asked of a store no other test shares.
        let mut alone = Seen::default();
        alone.remember(keyed(), &value);
        alone.remember(keyed(), &value);
        assert_eq!(alone.generation, 1);
    }

    #[test]
    fn a_value_a_chat_tells_moves_the_generation_once() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let value = "told-and-counted-Vd3 and its words";
        let before = generation();
        let teller = Teller::default();
        assert_eq!(teller.tell(value), Ok(()));
        assert!(!found_for_a_phone(value).is_empty());
        assert_eq!(generation(), before + 1);
        // Told again it changes nothing.
        assert_eq!(teller.tell(value), Ok(()));
        assert_eq!(generation(), before + 1);
    }

    #[test]
    fn a_chat_that_closes_moves_the_generation_also_as_two_lists_are_kept_as_one() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let value = |at: usize| format!("told-by-closed-chat-{at:03}-Hn8");
        for at in 0..=CLOSED_KEPT + 1 {
            let teller = Teller::default();
            assert_eq!(teller.tell(&value(at)), Ok(()));
            let before = generation();
            drop(teller);
            assert_eq!(generation(), before + 1, "as chat {at} closed");
        }
        assert_eq!(seen().told.chats.len(), CLOSED_KEPT);
        for at in 0..=CLOSED_KEPT + 1 {
            assert!(!found_for_a_phone(&value(at)).is_empty(), "{at}");
        }
    }

    #[test]
    fn a_closed_chats_values_let_go_of_for_an_open_ones_move_the_generation() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let closed = "told-by-a-closed-chat-Jc5";
        let teller = Teller::default();
        assert_eq!(teller.tell(closed), Ok(()));
        drop(teller);
        let open: Vec<Teller> = (0..TOLD_AT_MOST / A_CHAT_TELLS_AT_MOST)
            .map(|_| Teller::default())
            .collect();
        let (last, others) = open.split_last().unwrap();
        // One byte over and over, so there is no part of it to look for.
        let long = "z".repeat(A_CHAT_TELLS_AT_MOST);
        for teller in others {
            assert_eq!(teller.tell(&long), Ok(()));
        }
        assert!(!found_for_a_phone(closed).is_empty());
        let before = generation();
        assert_eq!(last.tell(&long), Ok(()));
        assert!(found_for_a_phone(closed).is_empty(), "it is kept still");
        assert_eq!(generation(), before + 1);
    }

    #[test]
    fn a_value_that_could_not_be_remembered_moves_the_generation_once() {
        if !crate::testrun::has_the_process_to_itself() {
            return;
        }
        let text = "any words at all";
        assert!(found_for_a_phone(text).is_empty());
        let before = generation();
        remember_with_no_key("a value no key could digest");
        assert!(!found_for_a_phone(text).is_empty(), "it is not blind");
        assert_eq!(generation(), before + 1);
        // Blind already, it changes nothing more.
        remember_with_no_key("another value no key could digest");
        assert_eq!(generation(), before + 1);
    }

    #[test]
    fn a_new_value_is_told_to_whoever_keeps_asking_and_to_no_one_who_let_go() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let heard = Arc::new(AtomicUsize::new(0));
        let told: Remembered = {
            let heard = Arc::clone(&heard);
            Arc::new(move || {
                heard.fetch_add(1, Ordering::SeqCst);
            })
        };
        when_remembered(&told);
        let value = "a value told when remembered 4905";
        remember(value);
        // Other tests remember values of their own meanwhile, so this counts at least once.
        let once = heard.load(Ordering::SeqCst);
        assert!(once >= 1);
        drop(told);
        remember("a value remembered once it is let go of 4905");
        assert_eq!(heard.load(Ordering::SeqCst), once);
    }

    #[test]
    fn with_no_key_the_whole_of_every_text_is_where_a_value_stands() {
        let mut alone = Seen::default();
        assert!(alone.found_in(None, "nothing remembered yet").is_empty());
        alone.remember(None, "a value no key could digest");
        let text = "any words at all";
        let found = alone.found_in(None, text);
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], text);
        // Nothing stands in no text.
        assert!(alone.found_in(None, "").is_empty());
    }

    #[test]
    fn with_no_key_a_value_read_makes_every_text_said_to_hold_one() {
        let mut alone = Seen::default();
        assert!(!alone.holds(None, "nothing remembered yet"));
        // Shorter than the shortest: nothing to remember, so nothing to go blind over.
        alone.remember(None, "q7z");
        assert!(!alone.holds(None, "nothing remembered yet"));
        alone.remember(None, "a value no key could digest");
        assert!(alone.holds(None, "any words at all"));
        assert!(alone.holds(None, ""));
    }
}
