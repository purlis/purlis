// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What another process of this app knows to mask, given to this one** (#10619, ADR 0134): a
//! window hands its project's home what its own masks look for ([`Masks::now`]), and the home
//! looks for it too, for as long as it keeps the [`Given`].
//!
//! **Never a value.** What is given is the digests [`super`] keeps and the keys they are made
//! under: a digest cannot be made again under another key without its value. Both are held in
//! memory alone. Nothing here is written or logged, no error quotes what came, and no `Debug`
//! prints any of it.
//!
//! **A list is taken whole or not at all.** A long one is given in parts ([`Part`]), and counts once
//! its last part is here. One left unfinished is let go of ([`Given::link_ended`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hmac::{Hmac, KeyInit as _};
use sha2::Sha256;
use zeroize::{Zeroize as _, Zeroizing};

use super::{A_TOLD_PART, Digest, OfAChat, PIECE, SHORTEST, Seen};

/// How many digests one part has at most: a part is well inside a frame of the session protocol.
const A_PART: usize = 8 * 1024;

/// The most digests one [`Given`] looks for: more than an app keeps of what it read and was told.
const DIGESTS_AT_MOST: usize = 1024 * 1024;

/// The most keys one list is made under: a process's own, and that of what it kept.
const KEYS_AT_MOST: usize = 2;

/// The bytes one digest is sent as: its key's place, what it is of, the length, and itself.
const A_RECORD: usize = 1 + 1 + 4 + 32;

/// What a digest is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// A whole value the app read.
    Whole = 0,
    /// A piece of one.
    Piece = 1,
    /// A short value a chat told, whole.
    ToldShort = 2,
    /// A run of a longer one.
    ToldRun = 3,
}

impl Kind {
    /// The kind sent as `byte`, of a text `length` bytes long, where one is looked for so.
    fn read(byte: u8, length: usize) -> Option<Self> {
        let (kind, fits) = match byte {
            0 => (Self::Whole, length >= SHORTEST),
            1 => (Self::Piece, length == PIECE),
            2 => (Self::ToldShort, (SHORTEST..A_TOLD_PART).contains(&length)),
            3 => (Self::ToldRun, length == A_TOLD_PART),
            _ => return None,
        };
        fits.then_some(kind)
    }
}

/// A digest, what it is of, and the length in bytes of what it was made from.
type Record = (Kind, u32, Digest);

/// The bytes of a key digests are made under.
pub(super) type RawKey = Arc<Zeroizing<Vec<u8>>>;

/// The digests made under one key.
#[derive(Clone)]
struct Set {
    key: RawKey,
    records: BTreeSet<Record>,
}

impl Set {
    fn of(seen: &Seen, key: RawKey) -> Self {
        let mut records = BTreeSet::new();
        let mut take = |kind, length: usize, digest: &Digest| {
            // No value is that long: each came through a line or a vault's own bound.
            if let Ok(length) = u32::try_from(length) {
                records.insert((kind, length, *digest));
            }
        };
        for (length, digests) in seen.by_length.iter() {
            digests
                .iter()
                .for_each(|one| take(Kind::Whole, *length, one));
        }
        seen.pieces
            .iter()
            .for_each(|one| take(Kind::Piece, PIECE, one));
        for chat in seen.told.chats.values() {
            for (length, digests) in &chat.short {
                digests
                    .iter()
                    .for_each(|one| take(Kind::ToldShort, *length, one));
            }
            chat.runs
                .iter()
                .for_each(|one| take(Kind::ToldRun, A_TOLD_PART, one));
        }
        Self { key, records }
    }

    /// It, as [`super`] searches a text by it.
    fn searched(&self) -> Option<(Arc<Seen>, Hmac<Sha256>)> {
        let keyed = Hmac::new_from_slice(&self.key).ok()?;
        let mut by_length: BTreeMap<usize, BTreeSet<Digest>> = BTreeMap::new();
        let mut pieces = BTreeSet::new();
        let mut told = OfAChat::default();
        for (kind, length, digest) in &self.records {
            let length = usize::try_from(*length).ok()?;
            match kind {
                Kind::Whole => by_length.entry(length).or_default().insert(*digest),
                Kind::Piece => pieces.insert(*digest),
                Kind::ToldShort => told.short.entry(length).or_default().insert(*digest),
                Kind::ToldRun => told.runs.insert(*digest),
            };
        }
        let mut seen = Seen {
            by_length: Arc::new(by_length),
            pieces: Arc::new(pieces),
            ..Seen::default()
        };
        Arc::make_mut(&mut seen.told)
            .chats
            .insert(0, Arc::new(told));
        Some((Arc::new(seen), keyed))
    }
}

/// **What a process's masks look for, at one moment.**
#[derive(Clone, Default)]
pub struct Masks {
    sets: Vec<Set>,
}

impl std::fmt::Debug for Masks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Masks(..)")
    }
}

/// **One part of a list, as it is sent**: opaque to all but [`Given::take`], and wiped as it is
/// dropped.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Part {
    /// The list it is of.
    list: String,
    /// The list this one adds to; none where it takes the place of all before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    onto: Option<String>,
    at: usize,
    of: usize,
    keys: Vec<String>,
    records: String,
}

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Part(..)")
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        self.keys.zeroize();
        self.records.zeroize();
    }
}

/// A list on its way to one home, in the parts it is sent in.
#[derive(Debug, Clone)]
pub struct List {
    /// Its name, which the next that adds to it says.
    pub name: String,
    pub parts: Vec<Part>,
}

impl Masks {
    /// **What this process's masks look for now**: none once a value could not be remembered, as no
    /// list then says what they know.
    pub fn now() -> Option<Self> {
        let own = super::raw_key().map(|key| (super::seen(), key));
        let Some(own) = own else {
            // No key was ever made: nothing is known, unless something could not be kept for it.
            return (!super::seen().blind).then(Self::default);
        };
        let kept = super::kept::searched_with_its_raw_key();
        Self::of(
            std::iter::once(&own)
                .chain(&kept)
                .map(|(seen, key)| (&**seen, Arc::clone(key))),
        )
    }

    fn of<'a>(sets: impl IntoIterator<Item = (&'a Seen, RawKey)>) -> Option<Self> {
        let sets = sets
            .into_iter()
            .map(|(seen, key)| (!seen.blind).then(|| Set::of(seen, key)))
            .collect::<Option<_>>()?;
        Some(Self { sets })
    }

    /// What of this `told` does not have.
    #[must_use]
    pub fn without(&self, told: &Self) -> Self {
        let sets = self.sets.iter().map(|set| {
            let same = told.sets.iter().find(|one| one.key == set.key);
            Set {
                key: Arc::clone(&set.key),
                records: same.map_or_else(
                    || set.records.clone(),
                    |same| set.records.difference(&same.records).copied().collect(),
                ),
            }
        });
        Self {
            sets: sets.filter(|set| !set.records.is_empty()).collect(),
        }
    }

    /// What it has and `next` does not, made under a key of `next`'s: what is made under another is
    /// another process's, and is judged by when its chats began.
    fn left_out_of(&self, next: &Self) -> Self {
        let mut more = self.without(next);
        more.sets
            .retain(|set| next.sets.iter().any(|one| one.key == set.key));
        more
    }

    /// Whether it looks for nothing.
    pub fn is_empty(&self) -> bool {
        self.sets.iter().all(|set| set.records.is_empty())
    }

    /// It, to be given: in place of all given before, or added to the list named `onto`.
    pub fn as_a_list(&self, onto: Option<String>) -> List {
        let name = ulid::Ulid::generate().to_string();
        let keys: Vec<Zeroizing<String>> = self
            .sets
            .iter()
            .map(|set| Zeroizing::new(BASE64.encode(&**set.key)))
            .collect();
        let every: Vec<(u8, &Record)> = (0..)
            .zip(&self.sets)
            .flat_map(|(place, set)| set.records.iter().map(move |one| (place, one)))
            .collect();
        // One with nothing in it is a list all the same.
        let of = every.len().div_ceil(A_PART).max(1);
        let parts = (0..of).map(|at| {
            let from = (at * A_PART).min(every.len());
            let to = (from + A_PART).min(every.len());
            let mut bytes = Zeroizing::new(Vec::with_capacity((to - from) * A_RECORD));
            for (place, (kind, length, digest)) in &every[from..to] {
                bytes.extend([*place, *kind as u8]);
                bytes.extend(length.to_be_bytes());
                bytes.extend(digest);
            }
            Part {
                list: name.clone(),
                onto: onto.clone(),
                at,
                of,
                keys: keys.iter().map(|key| (**key).clone()).collect(),
                records: BASE64.encode(&*bytes),
            }
        });
        List {
            parts: parts.collect(),
            name,
        }
    }

    fn digests(&self) -> usize {
        self.sets.iter().map(|set| set.records.len()).sum()
    }

    /// This, and all of `more`.
    fn with(mut self, more: Self) -> Self {
        for set in more.sets {
            match self.sets.iter_mut().find(|one| one.key == set.key) {
                Some(same) => same.records.extend(set.records),
                None => self.sets.push(set),
            }
        }
        self
    }
}

impl Part {
    /// How many digests it has.
    #[cfg(test)]
    pub(crate) fn digests(&self) -> usize {
        self.read().map_or(0, |masks| masks.digests())
    }

    /// What it holds, or none where it cannot be read.
    fn read(&self) -> Option<Masks> {
        if self.at >= self.of || self.keys.len() > KEYS_AT_MOST {
            return None;
        }
        let mut sets = Vec::with_capacity(self.keys.len());
        for key in &self.keys {
            sets.push(Set {
                key: Arc::new(Zeroizing::new(BASE64.decode(key).ok()?)),
                records: BTreeSet::new(),
            });
        }
        let bytes = Zeroizing::new(BASE64.decode(&self.records).ok()?);
        let (records, rest) = bytes.as_chunks::<A_RECORD>();
        if !rest.is_empty() || records.len() > A_PART {
            return None;
        }
        for [place, kind, a, b, c, d, digest @ ..] in records {
            let length = u32::from_be_bytes([*a, *b, *c, *d]);
            let kind = Kind::read(*kind, usize::try_from(length).ok()?)?;
            let set = sets.get_mut(usize::from(*place))?;
            set.records.insert((kind, length, *digest));
        }
        Some(Masks { sets })
    }
}

/// What taking a part came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// More of its list is to come: nothing of it is looked for yet.
    MoreToCome,
    /// It was the last, and its list is looked for from now on, with what the list before it had
    /// that its giver let go of since.
    Whole,
    /// As [`Self::Whole`], but there was no room for what its giver let go of: that is looked for no
    /// more.
    WholeWithLess,
}

/// Why a part was not taken, and its list let go of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotTaken {
    #[error("it is no part of a list this process can read")]
    NotRead,
    #[error("a part of its list is missing")]
    OutOfTurn,
    #[error("it adds to a list this process does not have")]
    NotOnto,
    #[error("it is more than is kept")]
    TooMuch,
}

/// **What one giver gave this process to mask**, looked for until this is dropped.
pub struct Given {
    /// Its number among those searched.
    number: u64,
    /// The most digests it looks for.
    most: usize,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The list looked for now, by its name.
    now: Option<(String, Masks)>,
    /// The one on its way.
    unfinished: Option<Unfinished>,
}

/// A list some parts of which are here.
struct Unfinished {
    link: u64,
    list: String,
    onto: Option<String>,
    /// The part that is next.
    next: usize,
    of: usize,
    masks: Masks,
}

impl std::fmt::Debug for Given {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Given(..)")
    }
}

impl Default for Given {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            most: DIGESTS_AT_MOST,
            state: Mutex::default(),
        }
    }
}

impl Given {
    /// One that looks for `most` digests at most.
    #[cfg(test)]
    pub(crate) fn of_at_most(most: usize) -> Self {
        let mut given = Self::default();
        given.most = most;
        given
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **Takes `part`, which came over link `link`.** Refused, its list and any other on its way are
    /// let go of, and what is looked for stays as it was.
    pub fn take(&self, link: u64, part: &Part) -> Result<Taken, NotTaken> {
        let mut taken = Taken::Whole;
        {
            let mut state = self.state();
            let Some(mut whole) = state.takes(link, part, self.most)? else {
                return Ok(Taken::MoreToCome);
            };
            // A chat may repeat what the window has let go of since.
            if let Some((_, before)) = &state.now {
                let left_out = before.left_out_of(&whole);
                if whole.digests() + left_out.digests() <= self.most {
                    whole = whole.with(left_out);
                } else {
                    taken = Taken::WholeWithLess;
                }
            }
            let searched: Option<_> = whole.sets.iter().map(Set::searched).collect();
            let searched = searched.ok_or(NotTaken::NotRead)?;
            state.now = Some((part.list.clone(), whole));
            all().insert(self.number, Arc::new(searched));
            GENERATION.fetch_add(1, Ordering::SeqCst);
        }
        super::told_remembered();
        Ok(taken)
    }

    /// The name of the list looked for now.
    pub fn list(&self) -> Option<String> {
        self.state().now.as_ref().map(|(name, _)| name.clone())
    }

    /// Link `link` ended: a list it left unfinished is let go of. One that came whole stays.
    pub fn link_ended(&self, link: u64) {
        let mut state = self.state();
        if state
            .unfinished
            .as_ref()
            .is_some_and(|one| one.link == link)
        {
            state.unfinished = None;
        }
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        let gone = all().remove(&self.number);
        if gone.is_some() {
            GENERATION.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl State {
    /// What is to be looked for now that `part` is here, where it is its list's last.
    fn takes(&mut self, link: u64, part: &Part, most: usize) -> Result<Option<Masks>, NotTaken> {
        let before = self.unfinished.take();
        let more = part.read().ok_or(NotTaken::NotRead)?;
        let onto = match &part.onto {
            None => None,
            Some(onto) => Some(
                self.now
                    .as_ref()
                    .filter(|(name, _)| name == onto)
                    .map(|(_, masks)| masks)
                    .ok_or(NotTaken::NotOnto)?,
            ),
        };
        let so_far = if part.at == 0 {
            Masks::default()
        } else {
            before
                .filter(|one| {
                    (one.link, one.next, one.of) == (link, part.at, part.of)
                        && one.list == part.list
                        && one.onto == part.onto
                })
                .ok_or(NotTaken::OutOfTurn)?
                .masks
        };
        let masks = so_far.with(more);
        if masks.digests() + onto.map_or(0, Masks::digests) > most {
            return Err(NotTaken::TooMuch);
        }
        if part.at + 1 == part.of {
            return Ok(Some(match onto {
                Some(onto) => onto.clone().with(masks),
                None => masks,
            }));
        }
        self.unfinished = Some(Unfinished {
            link,
            list: part.list.clone(),
            onto: part.onto.clone(),
            next: part.at + 1,
            of: part.of,
            masks,
        });
        Ok(None)
    }
}

/// What one [`Given`] looks for, by each key.
type Searched = Arc<Vec<(Arc<Seen>, Hmac<Sha256>)>>;

static GIVEN: Mutex<BTreeMap<u64, Searched>> = Mutex::new(BTreeMap::new());

static GENERATION: AtomicU64 = AtomicU64::new(0);

fn all() -> MutexGuard<'static, BTreeMap<u64, Searched>> {
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything given, to be searched, each under its key.
pub(super) fn searched() -> Vec<(Arc<Seen>, Hmac<Sha256>)> {
    let every: Vec<Searched> = all().values().cloned().collect();
    every.iter().flat_map(|one| one.iter().cloned()).collect()
}

/// How many times what is given has changed.
pub(super) fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

#[cfg(test)]
#[path = "given_tests.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::window;
