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
//! a key of 32 random bytes made once for the process and kept nowhere else. A text is asked by
//! digesting each run of its bytes as long as a remembered value, so nothing here can give a
//! value back, and nothing outside the process can test a guess against it.
//!
//! **It fails closed.** Where no key could be made, a value read cannot be remembered, so from
//! then on every text is said to hold one ([`holds`]). A lock some thread poisoned is still
//! read. What it knows is what this process read since it started.
//!
//! **What a chat told the app it read is kept apart** ([`tell`], [`super::tells`]): it is looked for
//! only in what a phone is shown ([`found_for_a_phone`]), so no chat changes a line the window
//! shows the person or keeps. However many values are told, a text is gone over at most
//! [`A_TOLD_PART`] times for them, and what is kept of them has an end ([`TOLD_AT_MOST`]).
//!
//! **A search holds nothing up**: it goes over what was remembered as it began, with no lock held.
//!
//! **A caller that shows a text masks what it holds** ([`found_in`], #1047): an ask's one line
//! is drawn with each value found in it replaced, so a value the person revealed, copied or
//! stored in this process is not shown back in what a chat asks to run.
//!
//! **A part of a value is known too** ([`pieces_in`], ADR 0139 §2): of each value of [`PIECE`]
//! bytes or more, a digest of each run of that many of its bytes is kept beside its own, under
//! the same key and in memory only. A terminal draws a value in parts, and cuts one at an edge.
//!
//! **A value shorter than [`SHORTEST`] is not remembered**: three characters or fewer is an
//! ordinary word as often as a secret, and every message holding it would be left out.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use hmac::{Hmac, KeyInit as _, Mac};
use sha2::Sha256;

/// The shortest value remembered, in bytes.
pub const SHORTEST: usize = 4;

/// How many bytes of a value are enough to be a part of it ([`pieces_in`]).
pub const PIECE: usize = 8;

pub(super) type Digest = [u8; 32];

/// How many bytes together of a value a chat told are that value ([`tell`]). A shorter value is
/// looked for whole.
pub const A_TOLD_PART: usize = 16;

/// The most bytes of told values kept, of all chats together ([`tell`]).
pub const TOLD_AT_MOST: usize = 512 * 1024;

/// What the process remembers: the digests of the values it read, by their length in bytes.
#[derive(Default, Clone)]
struct Seen {
    by_length: BTreeMap<usize, BTreeSet<Digest>>,
    /// The digest of each run of [`PIECE`] bytes of each value that has one.
    pieces: BTreeSet<Digest>,
    /// A value was read and could not be remembered: every text is then said to hold one.
    blind: bool,
    /// How many times what is remembered has changed ([`generation`]).
    generation: u64,
    /// The values chats told, shared with each search under way.
    told: Arc<Told>,
}

/// The digests of what chats told ([`tell`]).
#[derive(Default, Clone)]
struct Told {
    /// The bytes of the values taken.
    bytes: usize,
    /// Each value as it was told.
    whole: BTreeSet<Digest>,
    /// Each value shorter than [`A_TOLD_PART`], by its length.
    short: BTreeMap<usize, BTreeSet<Digest>>,
    /// Each run of [`A_TOLD_PART`] bytes of every other.
    runs: BTreeSet<Digest>,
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
    /// Takes `telling`, or none of it where that is more than [`TOLD_AT_MOST`] bytes.
    fn takes(&mut self, telling: Telling) -> bool {
        if self.bytes.saturating_add(telling.bytes) > TOLD_AT_MOST {
            return false;
        }
        if self.whole.insert(telling.whole) {
            self.bytes += telling.bytes;
            if let Some((length, short)) = telling.short {
                self.short.entry(length).or_default().insert(short);
            }
            self.runs.extend(telling.runs);
        }
        true
    }

    /// Where in `text` a told value stands, or [`A_TOLD_PART`] bytes or more of one: `text` is gone
    /// over once for each length shorter than that, and once for every other value together.
    fn found_in(&self, keyed: &Hmac<Sha256>, text: &str) -> Vec<Range<usize>> {
        let runs = (!self.runs.is_empty()).then_some((&A_TOLD_PART, &self.runs));
        let mut found = Vec::new();
        for (length, digests) in self.short.iter().chain(runs) {
            for (at, run) in text.as_bytes().windows(*length).enumerate() {
                if digests.contains(&digest(keyed, run)) {
                    found.push(at..at + length);
                }
            }
        }
        found
    }

    /// The most bytes a search of a text for a told value has to see together.
    fn longest(&self) -> Option<usize> {
        if self.runs.is_empty() {
            self.short.keys().next_back().copied()
        } else {
            Some(A_TOLD_PART)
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
    static KEYED: OnceLock<Option<Hmac<Sha256>>> = OnceLock::new();
    KEYED
        .get_or_init(|| {
            let mut key = zeroize::Zeroizing::new([0u8; 32]);
            getrandom::fill(key.as_mut()).ok()?;
            Hmac::<Sha256>::new_from_slice(key.as_ref()).ok()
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
                Some(keyed) => self
                    .by_length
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
            self.pieces.extend(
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

    /// Whether `value` is remembered ([`knows`]).
    fn knows(&self, keyed: Option<&Hmac<Sha256>>, value: &str) -> bool {
        self.blind
            || keyed.is_some_and(|keyed| {
                let value = (value.len(), digest(keyed, value.as_bytes()));
                self.told.whole.contains(&value.1)
                    || self
                        .by_length
                        .get(&value.0)
                        .is_some_and(|digests| digests.contains(&value.1))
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
        for (length, digests) in &self.by_length {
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
    let changed = {
        let mut held = held();
        let seen = Arc::make_mut(&mut held);
        let before = seen.generation;
        seen.remember(keyed(), value);
        seen.generation != before
    };
    if changed {
        told_remembered();
    }
}

/// **Whether `value` itself is one [`remember`] or [`tell`] was given**: the whole of it, byte for
/// byte. True of any value once one could not be remembered.
pub fn knows(value: &str) -> bool {
    seen().knows(keyed(), value)
}

/// **Takes `value`, which a command in a chat read from a vault** ([`super::tells`]): from now on
/// [`found_for_a_phone`] finds it, trimmed, and any [`A_TOLD_PART`] bytes together of it. Whether it
/// was taken: not once [`TOLD_AT_MOST`] bytes are, or where this process has no key to keep it by.
pub fn tell(value: &str) -> bool {
    let Some(keyed) = keyed() else {
        return false;
    };
    if seen().knows(Some(keyed), value) {
        return true;
    }
    let telling = Telling::of(keyed, value);
    let taken = {
        let mut held = held();
        let seen = Arc::make_mut(&mut held);
        let taken = Arc::make_mut(&mut seen.told).takes(telling);
        if taken {
            seen.generation = seen.generation.wrapping_add(1);
        }
        taken
    };
    if taken {
        told_remembered();
    }
    taken
}

/// **[`found_in`], with every value a chat told found too** ([`tell`]): for what a phone is shown
/// and nothing else.
pub fn found_for_a_phone(text: &str) -> Vec<Range<usize>> {
    seen().found_for_a_phone(keyed(), text)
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
}

/// **How many times what [`remember`] holds has changed**: a caller that keeps what it worked
/// out from [`holds`] or [`found_in`] keeps it only while this stays the same.
pub fn generation() -> u64 {
    seen().generation
}

/// **The length in bytes of the longest value [`remember`] holds**, or of what is looked for of one
/// a chat told ([`tell`]) where that is longer: `None` while there is none, and `usize::MAX` once a
/// value could not be remembered, as any length could then be one.
pub fn longest() -> Option<usize> {
    let seen = seen();
    if seen.blind {
        return Some(usize::MAX);
    }
    let remembered = seen.by_length.keys().next_back().copied();
    remembered.max(seen.told.longest())
}

/// **Where in `text` a value [`remember`] was given stands**: each stretch of its bytes, in
/// order, those that overlap or touch joined into one, for a caller that masks them (#1047).
/// Once a value could not be remembered it is the whole of every text that is not empty, as
/// [`holds`] is then true of every text.
pub fn found_in(text: &str) -> Vec<Range<usize>> {
    seen().found_in(keyed(), text)
}

/// **Where in `text` [`PIECE`] bytes or more of a value [`remember`] was given stand together**,
/// as [`found_in`] says where a whole one does: for a caller that shows a text a value may be
/// drawn in only in part. The whole of a text once a value could not be remembered.
pub fn pieces_in(text: &str) -> Vec<Range<usize>> {
    seen().pieces_in(keyed(), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The store is the process's, so each test remembers values no other test uses.

    std::thread_local! {
        /// How many digests this thread made.
        pub(super) static DIGESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_told_value_is_found_for_a_phone_and_changes_no_other_text() {
        let value = "told-by-a-chat-Rm4 and its words";
        assert!(tell(value));
        assert!(tell(value), "told again, it is taken as it was");
        assert!(knows(value));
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
        for length in 4_usize..260 {
            let value: String = (0..length)
                .map(|at| char::from(b'a' + u8::try_from((at * at + length) % 26).unwrap()))
                .collect();
            assert!(tell(&value));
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
    fn told_values_are_kept_up_to_a_bound_and_none_past_it() {
        let keyed = keyed().unwrap();
        let one = |at: usize| format!("{at:08}-{}", "Qz5 told ".repeat(900));
        // All but the room of three is taken already.
        let mut told = Told {
            bytes: TOLD_AT_MOST - 3 * one(0).len(),
            ..Told::default()
        };
        let mut taken = 0;
        while told.takes(Telling::of(keyed, &one(taken))) {
            taken += 1;
            assert!(taken < 10, "there is no end to it");
        }
        assert_eq!((taken, told.bytes), (3, TOLD_AT_MOST));
        assert!(!told.found_in(keyed, &one(0)).is_empty());
        assert!(!told.takes(Telling::of(keyed, "one more")));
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
