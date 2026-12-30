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
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hmac::{Hmac, KeyInit as _};
use sha2::Sha256;
use zeroize::{Zeroize as _, Zeroizing};

use super::{A_TOLD_PART, Digest, OfAChat, PIECE, SHORTEST, Seen};

/// How many digests one part has at most: a part is well inside a frame of the session protocol.
pub(crate) const A_PART: usize = 8 * 1024;

/// The most digests one [`Given`] looks for: more than an app keeps of what it read and was told.
const DIGESTS_AT_MOST: usize = 1024 * 1024;

/// The most keys one list is made under: a process's own, its home's ([`learns_under`]), that of what it
/// kept, and those of the homes it took a list from ([`KEYS_TAKEN_AT_MOST`]).
const KEYS_AT_MOST: usize = 8;

/// The most keys what homes gave this process is made under: past it no more is taken.
const KEYS_TAKEN_AT_MOST: usize = 5;

/// The most digests of what chats told kept under a home's key ([`learns_under`]).
const TOLD_UNDER_AT_MOST: usize = 256 * 1024;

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
    /// Whether it is the key of what the app keeps across a restart, so the app can keep these too.
    is_the_files: bool,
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
        Self {
            key,
            is_the_files: false,
            records,
        }
    }

    /// What is looked for of `value`, which a chat told, under `key`.
    fn of_a_told(value: &str, key: RawKey, is_the_files: bool) -> Option<Self> {
        let keyed = Hmac::new_from_slice(&key).ok()?;
        let telling = super::Telling::of(&keyed, value);
        let long = u32::try_from(A_TOLD_PART).ok()?;
        let mut records: BTreeSet<Record> = telling
            .runs
            .iter()
            .map(|run| (Kind::ToldRun, long, *run))
            .collect();
        if let Some((length, digest)) = telling.short {
            records.insert((Kind::ToldShort, u32::try_from(length).ok()?, digest));
        }
        Some(Self {
            key,
            is_the_files,
            records,
        })
    }

    /// It, as what one chat told: none where it has more than that.
    fn told(&self) -> Option<OfAChat> {
        let keyed = Hmac::new_from_slice(&self.key).ok()?;
        let mut every = Vec::with_capacity(self.records.len() * 32);
        self.records
            .iter()
            .for_each(|(_, _, one)| every.extend(one));
        // Stands for its values: which of them were told whole is not said.
        let whole = super::digest(&keyed, &every);
        let mut told = OfAChat {
            whole: BTreeSet::from([whole]),
            ..OfAChat::default()
        };
        for (kind, length, digest) in &self.records {
            let length = usize::try_from(*length).ok()?;
            let is_new = match kind {
                Kind::ToldShort => told.short.entry(length).or_default().insert(*digest),
                Kind::ToldRun => told.runs.insert(*digest),
                Kind::Whole | Kind::Piece => return None,
            };
            // As much as the shortest value with these runs has.
            told.bytes += match kind {
                Kind::ToldRun => 1,
                _ if is_new => length,
                _ => 0,
            };
        }
        Some(told)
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
    /// Which of the keys is that of what the app keeps across a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    the_files: Option<usize>,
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
    /// **This process's own key, and nothing made under it**: what a home gives a window that gave it its
    /// masks, for [`learns_under`]. None where there is no key.
    pub(crate) fn of_the_key() -> Option<Self> {
        let set = Set {
            key: super::raw_key()?,
            is_the_files: false,
            records: BTreeSet::new(),
        };
        Some(Self { sets: vec![set] })
    }

    /// **What this process's masks look for now**: none once a value could not be remembered, as no
    /// list then says what they know.
    pub fn now() -> Option<Self> {
        // Both at once: what is learned between the two would be in neither.
        let (own, under) = {
            let under = under();
            match &*under {
                Some(under) => (Arc::clone(&under.before), Some(under.set())),
                None => (super::seen(), None),
            }
        };
        if super::seen().blind {
            return None;
        }
        let own = super::raw_key().map(|key| (own, key));
        let Some(own) = own else {
            // No key was ever made: nothing is known, unless something could not be kept for it.
            return (!super::seen().blind).then(|| TAKEN.masks().unwrap_or_default());
        };
        let kept = super::kept::searched_with_its_raw_key();
        let mut masks = Self::of(
            std::iter::once(&own)
                .chain(&kept)
                .map(|(seen, key)| (&**seen, Arc::clone(key))),
        )?;
        if let Some((_, key)) = &kept {
            for set in &mut masks.sets {
                set.is_the_files = set.key == *key;
            }
        }
        // Under its own key there may be nothing, and that is then no key of the list's.
        masks
            .sets
            .retain(|set| set.is_the_files || !set.records.is_empty());
        if let Some(under) = under {
            masks = masks.with(Self { sets: vec![under] });
        }
        // A home that comes after the one that gave it does not know it.
        Some(match TAKEN.masks() {
            Some(taken) => masks.with(taken),
            None => masks,
        })
    }

    /// **What is looked for of `value`, which a chat told a process that no window took it from**:
    /// under `files`, the key of what the app keeps ([`Given::the_files_key`]), or, where that is not
    /// known, under this process's own. None where there is no key.
    pub(crate) fn of_a_told(value: &str, files: Option<RawKey>) -> Option<Self> {
        let is_the_files = files.is_some();
        let key = files.or_else(super::raw_key)?;
        let set = Set::of_a_told(value, key, is_the_files)?;
        Some(Self { sets: vec![set] })
    }

    /// Whether it is of values chats told alone, as all is that a home learns with no window.
    fn is_of_told_alone(&self) -> bool {
        let every = self.sets.iter().flat_map(|set| &set.records);
        let mut kinds = every.map(|(kind, _, _)| kind);
        kinds.all(|kind| matches!(kind, Kind::ToldShort | Kind::ToldRun))
    }

    /// Whether `other` has all of it.
    fn is_all_in(&self, other: &Self) -> bool {
        self.without(other).is_empty()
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
                is_the_files: set.is_the_files,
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
                the_files: self.sets.iter().position(|set| set.is_the_files),
                keys: keys.iter().map(|key| (**key).clone()).collect(),
                records: BASE64.encode(&*bytes),
            }
        });
        List {
            parts: parts.collect(),
            name,
        }
    }

    pub(crate) fn digests(&self) -> usize {
        self.sets.iter().map(|set| set.records.len()).sum()
    }

    /// This, and all of `more`.
    #[must_use]
    pub(crate) fn with(mut self, more: Self) -> Self {
        for set in more.sets {
            match self.sets.iter_mut().find(|one| one.key == set.key) {
                Some(same) => {
                    same.is_the_files |= set.is_the_files;
                    same.records.extend(set.records);
                }
                None => self.sets.push(set),
            }
        }
        self
    }
}

impl Part {
    /// Whether it is of the list `name`.
    pub(crate) fn is_of(&self, name: &str) -> bool {
        self.list == name
    }

    /// How many digests it has.
    #[cfg(test)]
    pub(crate) fn digests(&self) -> usize {
        self.read().map_or(0, |masks| masks.digests())
    }

    /// The masks `parts` are a list of, each in its place: none where one is missing or cannot be read.
    pub fn whole(parts: &[Self]) -> Option<Masks> {
        let mut state = State::default();
        let mut whole = None;
        for part in parts {
            whole = state.takes(0, part, DIGESTS_AT_MOST).ok()?;
        }
        whole
    }

    /// What it holds, or none where it cannot be read.
    fn read(&self) -> Option<Masks> {
        if self.at >= self.of || self.keys.len() > KEYS_AT_MOST {
            return None;
        }
        let mut sets = Vec::with_capacity(self.keys.len());
        for (at, key) in self.keys.iter().enumerate() {
            sets.push(Set {
                is_the_files: self.the_files == Some(at),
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
    /// that this one has not: what its giver let go of since, or another giver knew.
    Whole,
    /// As [`Self::Whole`], but there was no room for that: it is looked for no more.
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
            // A chat may repeat what the window has let go of since, or what the one before it knew.
            if let Some((_, before)) = &state.now {
                let both = whole.clone().with(before.without(&whole));
                // However many keys: a home outlives many windows, and each may bring one of its own for
                // what it learned before it had its home's.
                if both.digests() <= self.most {
                    whole = both;
                } else {
                    taken = Taken::WholeWithLess;
                }
            }
            self.looks_for(&mut state, part.list.clone(), whole)
                .ok_or(NotTaken::NotRead)?;
        }
        super::told_remembered();
        Ok(taken)
    }

    /// `whole`, the list `name`, is looked for from now on: none, with nothing changed, where it cannot
    /// be.
    fn looks_for(&self, state: &mut State, name: String, whole: Masks) -> Option<()> {
        let searched: Option<_> = whole.sets.iter().map(Set::searched).collect();
        let searched = searched?;
        state.now = Some((name, whole));
        all().insert(self.number, Arc::new(searched));
        GENERATION.fetch_add(1, Ordering::SeqCst);
        Some(())
    }

    /// `more` is looked for too: false, with nothing changed, where there is no room for it.
    fn adds(&self, more: Masks) -> bool {
        let mut state = self.state();
        let now = state.now.as_ref().map(|(_, masks)| masks.clone());
        let now = now.unwrap_or_default();
        if more.is_all_in(&now) {
            return true;
        }
        let both = now.with(more);
        both.digests() <= self.most
            && both.sets.len() <= KEYS_TAKEN_AT_MOST
            && self.looks_for(&mut state, String::new(), both).is_some()
    }

    /// The key of what the giver keeps across a restart, where it gave what is made under it.
    pub(crate) fn the_files_key(&self) -> Option<RawKey> {
        let state = self.state();
        let (_, masks) = state.now.as_ref()?;
        let set = masks.sets.iter().find(|set| set.is_the_files)?;
        Some(Arc::clone(&set.key))
    }

    /// All that is looked for now.
    fn masks(&self) -> Option<Masks> {
        self.state().now.as_ref().map(|(_, masks)| masks.clone())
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

/// **What this process learned under the key of a home** ([`learns_under`]), to be given: what is searched
/// here is under its own, as ever.
struct Under {
    key: RawKey,
    keyed: Hmac<Sha256>,
    /// What it had learned by then, which is given under its own.
    before: Arc<Seen>,
    /// What it read since.
    read: Seen,
    /// What is looked for of what its chats told since. What a chat that closed told stays.
    told: BTreeSet<Record>,
}

impl Under {
    fn set(&self) -> Set {
        let mut set = Set::of(&self.read, Arc::clone(&self.key));
        set.records.extend(&self.told);
        set
    }
}

static UNDER: Mutex<Option<Under>> = Mutex::new(None);

fn under() -> MutexGuard<'static, Option<Under>> {
    UNDER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **What this window learns from now on is given under the key of its home**, which `masks` has and
/// nothing else ([`Masks::of_the_key`]). So the windows a home sees come and go give it their values under
/// one key, and the same value of two of them is one. Whether it is: the first home's stays.
pub fn learns_under(masks: &Masks) -> bool {
    let [set] = masks.sets.as_slice() else {
        return false;
    };
    let mut under = under();
    if !set.records.is_empty() || under.is_some() {
        return false;
    }
    let Ok(keyed) = Hmac::new_from_slice(&set.key) else {
        return false;
    };
    *under = Some(Under {
        key: Arc::clone(&set.key),
        keyed,
        before: super::seen(),
        read: Seen::default(),
        told: BTreeSet::new(),
    });
    true
}

/// Has this process remember `value` by `remember`, which says whether it is new, and keeps it to be given
/// where it is ([`learns_under`]).
pub(super) fn read_too(value: &str, remember: impl FnOnce() -> bool) -> bool {
    let mut under = under();
    let is_new = remember();
    if let Some(under) = under.as_mut().filter(|_| is_new) {
        under.read.remember(Some(&under.keyed), value);
    }
    is_new
}

/// [`read_too`], of what a chat told, which `remember` keeps.
pub(super) fn told_too(value: &str, remember: impl FnOnce()) {
    let mut held = under();
    remember();
    let Some(under) = held.as_mut() else {
        return;
    };
    if let Some(set) = Set::of_a_told(value, Arc::clone(&under.key), false) {
        under.told.extend(set.records);
    }
    if under.told.len() > TOLD_UNDER_AT_MOST {
        // All it still looks for is given under its own key then.
        *held = None;
    }
}

/// What homes gave this process that the file of what it remembers does not hold, looked for until it
/// ends.
static TAKEN: LazyLock<Given> = LazyLock::new(Given::default);

/// What taking what a home alone knew came to ([`take_from_a_home`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromAHome {
    /// This process knows it as it does what its own chats told it, and so does the next one of this app.
    Kept,
    /// This process knows it, and the next one does not: it is not on the disk, as nothing is there where
    /// what is remembered is not kept, or it is made under another key.
    KeptForNow,
    /// It is looked for, but not written yet: to be taken again.
    NotWritten,
    /// It cannot be taken.
    Refused,
}

/// **This process, a window, knows `masks` from now on**, which a home alone knew: what values a chat
/// told it with no window there are looked for by. Kept across a restart where what is remembered is
/// ([`super::kept`]) and it is made under that key.
pub fn take_from_a_home(masks: &Masks) -> FromAHome {
    if !masks.is_of_told_alone() {
        return FromAHome::Refused;
    }
    let mut rest = Masks::default();
    for set in &masks.sets {
        let told = set
            .told()
            .is_some_and(|told| super::kept::takes_told(&set.key, told));
        if !told {
            rest.sets.push(set.clone());
        }
    }
    let is_for_now = !rest.is_empty();
    if is_for_now {
        if !TAKEN.adds(rest) {
            return FromAHome::Refused;
        }
        super::kept::missed();
    }
    super::kept::settles();
    super::told_remembered();
    if !super::kept::write_what_is_owed() {
        FromAHome::NotWritten
    } else if is_for_now {
        FromAHome::KeptForNow
    } else {
        FromAHome::Kept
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
