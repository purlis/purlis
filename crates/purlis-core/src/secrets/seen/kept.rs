// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the app remembers, kept across a restart** (#10390, ADR 0138 as amended 2026-12-26):
//! the digests [`super`] holds, in one file of this machine's data home, read as the app starts.
//! Never a value, or a part of one.
//!
//! `<data>/remembered/values`, 0600, written whole: a seal, then JSON. Both of its keys are
//! derived from the seal's key ([`crate::secrets::seal`]), which only the app reads, from the
//! system keyring. **No chat reads or writes it** (`crate::sandbox`).
//!
//! **Only where the keyring holds an item to the program that made it**, which is macOS
//! ([`OWNERS_MATTER`]). Elsewhere nothing is written, and each start says what came before it is
//! unknown.
//!
//! **Only the last one written is read.** Where more is known, or more is unknown, the file has a new
//! epoch, which an item of the app's own in the keyring names too ([`Epochs`]): a file of another
//! epoch is not used, nor one whose item is not proven the app's. **The item moves on as a value is
//! learned**, before the file does, so a file that is behind is never taken as the last one.
//!
//! **Where it cannot be used it is taken as empty, and says from when** ([`unknown_before`]): a
//! chat begun before that may have drawn a value the masks do not know, so a phone is shown its
//! conversation only. A chat is one of them unless the app saw it begin since ([`began_here`]),
//! whatever time its id has, or the person said at this machine that a phone is shown it whole
//! ([`show_whole`]), which holds until they take it back ([`show_whole_no_more`]) or more becomes
//! unknown.
//!
//! **What is learned is marked until it is written** ([`UNWRITTEN`]): a small file beside this one
//! is there from the moment a value is learned until a write that holds it has landed. A start that
//! finds it reads the file, and says what came before that start is unknown.
//!
//! **It opens on a thread of its own** ([`keep_across_restarts`]), as the keyring may be slow to
//! answer. What the process learns before that stays under the process's own key, and both are
//! searched. The same thread writes what changed, once in [`WRITTEN_EVERY`] at most and a large file
//! less often ([`BYTES_A_SECOND`]), so nothing waits on a write.
//!
//! **What the app knows and the file does not hold** (learned before it was open, or past what is
//! written) is masked until the app quits. The file then says there was more, and the next start
//! says what came before it is unknown.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::{Digest, OfAChat, SHORTEST, Seen, Told};
use crate::secrets::keyhold::OWNERS_MATTER;

/// The folder under purlis's data home.
pub const DIR: &str = "remembered";

/// The file in it.
const FILE: &str = "values";

/// The file beside it that is there while something learned is not written yet. It is empty.
const UNWRITTEN: &str = "unwritten";

/// The version of the file.
const V: u32 = 2;

/// The version before it, which is read too: each chat's line has its own runs whole.
const V_OF_RUNS_APART: u32 = 1;

/// The most bytes the file is read to: more than a full one has ([`DIGESTS_AT_MOST`] and
/// [`TOLD_DIGESTS_AT_MOST`]).
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// The most values kept of those the app read itself. The oldest go first.
const VALUES_AT_MOST: usize = 4096;

/// The most digests written of the values the app read itself: each is 43 bytes of the file.
const DIGESTS_AT_MOST: usize = 128 * 1024;

/// The most digests written of what chats told, each list's counted by itself: as many as all that is kept in
/// memory may have. A value has fewer than two of each of its bytes, as it is looked for as it was told and with
/// its blanks as one, and the rest is for what each list counts as beside its own ([`AN_ENTRY`]).
const TOLD_DIGESTS_AT_MOST: usize = 2 * super::TOLD_AT_MOST + 8 * 1024;

/// How many digests one entry counts as beside its own, for what else is written of it.
const AN_ENTRY: usize = 4;

/// The most lists of before this start kept of the chats that were open: past it two are kept as one.
const FROM_BEFORE_KEPT: usize = 256;

/// The most chats kept by their ids as begun since something became unknown ([`Kept::begun_since`]).
const BEGUN_SINCE_KEPT: usize = 4096;

/// The most chats kept by their ids as shown to a phone whole ([`Kept::shown_whole`]).
const SHOWN_WHOLE_KEPT: usize = 4096;

/// The least time between two writes, but for the one as the app quits.
const WRITTEN_EVERY: Duration = Duration::from_secs(1);

/// The most bytes written a second, over time: after a large file the next write waits longer than
/// [`WRITTEN_EVERY`], some minutes after a full one.
const BYTES_A_SECOND: u64 = 256 * 1024;

/// How long after a write that failed the next is tried.
const TRIED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// **Where it is kept on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **The keyring's item that names the epoch of the last write**, or a test's stand-in for it.
trait Item: Send + Sync {
    /// What it holds now, or none where there is none or it cannot be read.
    fn read(&self) -> Option<String>;
    /// Whether it is proven the app's own, holding `value` ([`crate::secrets::keyhold::owned_here`]).
    fn is_the_apps(&self, value: &str) -> bool;
    /// Makes it anew, the app's own, holding `value`.
    fn make(&self, value: &str) -> io::Result<()>;
    /// Changes it to hold `value`, in its place: there is no moment without it.
    fn change(&self, value: &str) -> io::Result<()>;
}

/// **Which epoch is the last one written**, kept out of the file.
#[derive(Clone)]
struct Epochs {
    item: Arc<dyn Item>,
    /// Whether this process proved the item the app's, or made it.
    the_apps: Arc<AtomicBool>,
}

/// What the item says of an epoch.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// It is the last one.
    Last,
    /// It is the one before, of a file that is behind what was learned since.
    Before,
}

impl Epochs {
    fn of(item: Arc<dyn Item>) -> Self {
        Self {
            item,
            the_apps: Arc::default(),
        }
    }

    /// What the item says of the epoch `token` stands for ([`Keys::token_of`]), where it is the
    /// app's: none where it does not name it.
    fn named(&self, token: &str) -> Option<Named> {
        let names = self.item.read()?;
        let at = names.split(' ').position(|one| one == token)?;
        let the_apps = self.item.is_the_apps(&names);
        self.the_apps.store(the_apps, Ordering::SeqCst);
        the_apps.then_some(if at == 0 { Named::Last } else { Named::Before })
    }

    /// The item holds `tokens` from now on: that of the last epoch, then those of the epochs the file
    /// may still have. An item known to be the app's is changed in its place, and any other is made
    /// anew first.
    fn keep(&self, tokens: &[String]) -> io::Result<()> {
        let names = tokens.join(" ");
        let kept = if self.the_apps.load(Ordering::SeqCst) {
            self.item.change(&names)
        } else {
            self.item.make(&names)
        };
        self.the_apps.store(kept.is_ok(), Ordering::SeqCst);
        kept
    }
}

/// The keyring's, in an item of the app's own. **Not under the seal's service**, where an item
/// beside the key says something was sealed with it (`seal::read_or_make`), and outside purlis's
/// own prefixes, so the app's one-item writer refuses it.
struct InTheKeyring {
    account: String,
}

/// The service of the epoch's item.
const EPOCH_SERVICE: &str = "purlis-remembered";

impl InTheKeyring {
    /// That of the file in `dir`: an app with another data home has a file and an epoch of its own.
    fn of(dir: &Path) -> Self {
        use sha2::Digest as _;
        let of = Sha256::digest(dir.as_os_str().as_encoded_bytes());
        let account = format!("epoch:{}", crate::extension::hex(&of));
        Self { account }
    }
}

impl Item for InTheKeyring {
    fn read(&self) -> Option<String> {
        ::keyring::Entry::new(EPOCH_SERVICE, &self.account)
            .and_then(|entry| entry.get_password())
            .ok()
    }

    fn is_the_apps(&self, value: &str) -> bool {
        crate::secrets::keyhold::owned_here(EPOCH_SERVICE, &self.account, value).unwrap_or(false)
    }

    fn make(&self, value: &str) -> io::Result<()> {
        crate::secrets::keyhold::make_own(EPOCH_SERVICE, &self.account, value)
            .map(|_| ())
            .map_err(|why| io::Error::other(why.to_string()))
    }

    fn change(&self, value: &str) -> io::Result<()> {
        crate::secrets::keyhold::change_own(EPOCH_SERVICE, &self.account, value)
            .map_err(|why| io::Error::other(why.to_string()))
    }
}

/// An epoch no write had before.
fn an_epoch() -> io::Result<String> {
    let mut made = [0u8; 16];
    getrandom::fill(&mut made).map_err(|_| io::Error::other("no random number could be made"))?;
    Ok(crate::extension::hex(&made))
}

/// The two keys of the file.
#[derive(Clone)]
struct Keys {
    /// What a value is digested under.
    values: Hmac<Sha256>,
    /// The bytes of that key ([`searched_with_its_raw_key`]).
    raw: super::given::RawKey,
    /// What the file is sealed under.
    file: Hmac<Sha256>,
}

impl Keys {
    fn of(values: &[u8], file: &[u8]) -> Option<Self> {
        Some(Self {
            values: Hmac::new_from_slice(values).ok()?,
            raw: Arc::new(zeroize::Zeroizing::new(values.to_vec())),
            file: Hmac::new_from_slice(file).ok()?,
        })
    }

    /// Those of this machine's app: none where the seal's key cannot be read now.
    fn from_the_seal() -> Option<Self> {
        let key = |of: &str| {
            crate::secrets::seal::sealed("remembered-values", "", of).map(zeroize::Zeroizing::new)
        };
        Self::of(
            key("what a value is digested under, v1")?.as_bytes(),
            key("what the file is sealed under, v1")?.as_bytes(),
        )
    }

    fn seal_of(&self, body: &str) -> Hmac<Sha256> {
        let mut mac = self.file.clone();
        mac.update(b"file\0");
        mac.update(body.as_bytes());
        mac
    }

    /// What the keyring's item holds for `epoch`: a digest only the app makes, so the file does not
    /// say what the item is to hold.
    fn token_of(&self, epoch: &str) -> String {
        let mut mac = self.file.clone();
        mac.update(b"epoch\0");
        mac.update(epoch.as_bytes());
        crate::extension::hex(&mac.finalize().into_bytes())
    }
}

/// One value the app read or stored, as it is kept.
#[derive(Clone)]
struct Value {
    /// The digest of it at each length it is looked for.
    whole: BTreeMap<usize, Digest>,
    /// The digests of its runs of [`super::PIECE`] bytes.
    runs: Vec<Digest>,
}

impl Value {
    /// What it counts as of [`DIGESTS_AT_MOST`].
    fn digests(&self) -> usize {
        AN_ENTRY + self.whole.len() + self.runs.len()
    }
}

/// What is kept, open.
#[derive(Clone)]
struct Kept {
    keys: Keys,
    epochs: Epochs,
    /// The epochs the file may have now, the newest last: two while one write takes the place of
    /// another, and none where there is no file that can be used.
    on_disk: Vec<String>,
    /// The epoch of the next write, where the item names it already.
    next: Option<String>,
    /// Whether the keyring did not take the epoch it was last asked to: its item then still names the
    /// file's as the last one, so no file is left there until it takes one.
    not_moved: bool,
    /// Whether the file was to go for that and could not be removed: tried again as the next value is
    /// learned and with each write, and the mark is there meanwhile.
    file_stays: bool,
    /// Whether more is known or unknown than the file says, so that the next write has a new epoch.
    /// One that does not keeps the file's, and asks the keyring nothing.
    behind: bool,
    /// How many bytes the last write of this process had.
    bytes: u64,
    dir: PathBuf,
    /// What is searched. A value no longer written is still here until the app quits.
    seen: Arc<Seen>,
    /// The values the app read, the oldest first, as the next write has them.
    values: Arc<Vec<Value>>,
    /// The time, in milliseconds since 1970, before which a chat may have drawn a value not
    /// known here.
    unknown_before: Option<u64>,
    /// The chats the app saw begin since that time, by their ids, where there is one. Any other is
    /// from before it, whatever time its id has: a clock may have been set anew in between.
    begun_since: BTreeSet<String>,
    /// The chats from before that time a phone is shown whole all the same, by their ids: the person
    /// said so of each ([`show_whole`]).
    shown_whole: BTreeSet<String>,
    /// Whether this process knows more than the file is to hold: what came before the next start
    /// is then unknown to it.
    more_known: bool,
    /// Whether the file is behind.
    owed: bool,
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    epoch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_before: Option<u64>,
    /// The chats the app saw begin since that time.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    begun_since: BTreeSet<String>,
    /// The chats from before it a phone is shown whole, as the person said.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    shown_whole: BTreeSet<String>,
    /// Whether the app knew more than is here as it wrote this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    more_known: bool,
    values: Vec<ValueLine>,
    /// The digest of each run of what the chats told, once however many of them told it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    runs: String,
    chats: Vec<ChatLine>,
}

#[derive(Serialize, Deserialize)]
struct ValueLine {
    whole: BTreeMap<usize, String>,
    runs: String,
}

#[derive(Serialize, Deserialize)]
struct ChatLine {
    /// Whether it was closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
    /// The id of this list. An app that kept none wrote none, and which chats it reached is not known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    list: String,
    bytes: usize,
    whole: String,
    /// The bytes of each value of `whole`, in turn. An app from before wrote none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sizes: Vec<usize>,
    short: BTreeMap<usize, String>,
    /// Where each of its runs stands in the file's ([`placed`]). In a file of [`V_OF_RUNS_APART`] the digests
    /// themselves.
    runs: String,
}

/// What of the file is of what chats told.
struct ChatLines {
    lines: Vec<ChatLine>,
    /// Each run of theirs, once.
    runs: String,
    /// Whether a list was left out.
    left_out: bool,
}

/// **The lines of what chats told**, in the order they began to tell, within [`TOLD_DIGESTS_AT_MOST`]:
/// those of the open chats first, then of those of before this start, then of the closed, the
/// newest of each first. None is left out but where the open chats told more than is kept of all together.
fn chat_lines(told: &Told) -> ChatLines {
    let mut chats: Vec<(&u64, &Arc<OfAChat>)> = told.chats.iter().collect();
    chats.sort_by_key(|(at, _)| {
        (
            told.closed.contains(at),
            told.before.contains(at),
            Reverse(**at),
        )
    });
    let mut room = TOLD_DIGESTS_AT_MOST;
    let mut written = BTreeMap::new();
    let mut left_out = false;
    for (at, chat) in chats {
        match room.checked_sub(AN_ENTRY + chat.digests()) {
            Some(left) => {
                room = left;
                written.insert(*at, chat);
            }
            None => left_out = true,
        }
    }
    let runs: BTreeSet<&Digest> = written.values().flat_map(|chat| &chat.runs).collect();
    let places: BTreeMap<&Digest, u32> = runs.iter().copied().zip(0..).collect();
    let line =
        |(at, chat): (&u64, &&Arc<OfAChat>)| ChatLine::of(chat, told.closed.contains(at), &places);
    ChatLines {
        lines: written.iter().map(line).collect(),
        runs: joined(runs.iter().copied()),
        left_out,
    }
}

/// `places` of a file's runs joined, 4 bytes each.
fn placed(places: impl IntoIterator<Item = u32>) -> String {
    let bytes: Vec<u8> = places.into_iter().flat_map(u32::to_le_bytes).collect();
    BASE64.encode(bytes)
}

/// The runs at the places [`placed`] wrote as `text`, of a file's `runs`.
fn at_places(text: &str, runs: &[Digest]) -> io::Result<BTreeSet<Digest>> {
    let bytes = BASE64.decode(text).map_err(io::Error::other)?;
    let (places, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(io::Error::other("a place is cut short"));
    }
    let at = |place: &[u8; 4]| {
        let place = usize::try_from(u32::from_le_bytes(*place)).ok()?;
        runs.get(place).copied()
    };
    places
        .iter()
        .map(|place| at(place).ok_or_else(|| io::Error::other("a run is not there")))
        .collect()
}

/// `digests` joined, as the file has them.
fn joined<'a>(digests: impl IntoIterator<Item = &'a Digest>) -> String {
    let bytes: Vec<u8> = digests.into_iter().flatten().copied().collect();
    BASE64.encode(bytes)
}

/// The digests [`joined`] wrote as `text`.
fn parted(text: &str) -> io::Result<Vec<Digest>> {
    let bytes = BASE64.decode(text).map_err(io::Error::other)?;
    let (digests, rest) = bytes.as_chunks::<32>();
    if !rest.is_empty() {
        return Err(io::Error::other("a digest is cut short"));
    }
    Ok(digests.to_vec())
}

/// The one digest `text` is.
fn one_digest(text: &str) -> io::Result<Digest> {
    match parted(text)?.as_slice() {
        [one] => Ok(*one),
        _ => Err(io::Error::other("one digest was expected")),
    }
}

/// The digests `text` is, as a set.
fn a_set(text: &str) -> io::Result<BTreeSet<Digest>> {
    Ok(parted(text)?.into_iter().collect())
}

/// `length`, where a value may be looked for at it.
fn looked_for(length: usize) -> io::Result<usize> {
    if length < SHORTEST {
        return Err(io::Error::other("a value is too short"));
    }
    Ok(length)
}

impl ValueLine {
    fn of(value: &Value) -> Self {
        Self {
            whole: value
                .whole
                .iter()
                .map(|(length, one)| (*length, joined([one])))
                .collect(),
            runs: joined(&value.runs),
        }
    }

    fn value(self) -> io::Result<Value> {
        let whole = self
            .whole
            .iter()
            .map(|(length, one)| Ok((looked_for(*length)?, one_digest(one)?)))
            .collect::<io::Result<_>>()?;
        Ok(Value {
            whole,
            runs: parted(&self.runs)?,
        })
    }
}

impl ChatLine {
    /// That of `chat`, whose runs are at `places` of the file's.
    fn of(chat: &OfAChat, closed: bool, places: &BTreeMap<&Digest, u32>) -> Self {
        Self {
            closed,
            list: chat.list.clone(),
            bytes: chat.bytes,
            whole: joined(chat.whole.keys()),
            sizes: chat.whole.values().copied().collect(),
            short: chat
                .short
                .iter()
                .map(|(length, some)| (*length, joined(some)))
                .collect(),
            runs: placed(chat.runs.iter().filter_map(|run| places.get(run).copied())),
        }
    }

    /// The bytes of each of `many` values. Where the line does not say, as an app from before wrote it, they
    /// are taken as all alike.
    fn sizes(&self, many: usize) -> io::Result<Vec<usize>> {
        if self.sizes.len() == many {
            return Ok(self.sizes.clone());
        }
        if !self.sizes.is_empty() {
            return Err(io::Error::other("a value has no size"));
        }
        let each = self.bytes / many;
        let mut sizes = vec![each; many];
        sizes[0] += self.bytes - each * many;
        Ok(sizes)
    }

    /// What it says, with the `runs` of its file: none in one of [`V_OF_RUNS_APART`].
    fn chat(self, runs: Option<&[Digest]>) -> io::Result<OfAChat> {
        let whole = parted(&self.whole)?;
        let sizes = self.sizes(whole.len())?;
        let short = self
            .short
            .iter()
            .map(|(length, some)| Ok((looked_for(*length)?, a_set(some)?)))
            .collect::<io::Result<_>>()?;
        Ok(OfAChat {
            list: Some(self.list)
                .filter(|list| !list.is_empty())
                .unwrap_or_else(crate::reopen::mint),
            bytes: self.bytes,
            whole: whole.into_iter().zip(sizes).collect(),
            short,
            runs: match runs {
                Some(runs) => at_places(&self.runs, runs)?,
                None => a_set(&self.runs)?,
            },
        })
    }
}

/// The keyring's item as it is to move on, and the mark with it ([`Kept::to_move_on`]): what that
/// takes of what is kept, so nothing is held while the keyring is asked.
struct MovesOn {
    keys: Keys,
    epochs: Epochs,
    on_disk: Vec<String>,
    dir: PathBuf,
}

impl MovesOn {
    /// The item names an epoch made now, and then the mark is made: that epoch, or why the keyring did
    /// not take it. **The item is first**, so an app stopped between the two leaves a file that is not
    /// the last one and has no mark, which the next start takes as empty.
    fn done(&self) -> io::Result<String> {
        let moved = an_epoch().and_then(|made| {
            let tokens: Vec<String> = std::iter::once(&made)
                .chain(&self.on_disk)
                .map(|epoch| self.keys.token_of(epoch))
                .collect();
            self.epochs.keep(&tokens).map(|()| made)
        });
        mark_unwritten(&self.dir);
        moved
    }
}

/// A write that begins ([`Kept::begins_a_write`]).
struct Begun {
    epoch: String,
    /// Whether that is another than the file has.
    is_new: bool,
}

impl Kept {
    /// What the file in `dir` holds: nothing where it cannot be used, and then unknown before
    /// `started`. Unknown before it too where the last run ended with something `unwritten`.
    fn read(keys: Keys, epochs: Epochs, dir: &Path, started: u64, unwritten: bool) -> Self {
        let mut kept = Self {
            keys,
            epochs,
            on_disk: Vec::new(),
            next: None,
            not_moved: false,
            file_stays: false,
            behind: true,
            bytes: 0,
            dir: dir.to_path_buf(),
            seen: Arc::default(),
            values: Arc::default(),
            unknown_before: None,
            begun_since: BTreeSet::new(),
            shown_whole: BTreeSet::new(),
            more_known: false,
            owed: false,
        };
        let more_known = kept.take_the_file(unwritten).unwrap_or_else(|why| {
            if why.kind() != io::ErrorKind::NotFound {
                tracing::warn!(
                    "purlis: what it remembered of vault values before this start was not read, \
                     so a phone is shown less of the chats from before ({why})"
                );
            }
            true
        });
        if more_known || unwritten {
            kept.is_unknown_before(started);
        }
        kept
    }

    /// Takes what the file holds, and says whether the app knew more as it wrote it. One that is behind
    /// what was learned since is taken where it is said to be, by the mark ([`UNWRITTEN`]).
    fn take_the_file(&mut self, unwritten: bool) -> io::Result<bool> {
        let path = self.dir.join(FILE);
        let file = crate::contain::open_no_link(&self.dir, &path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("it is not a plain file"));
        }
        let text = String::from_utf8(read_at_most(file, MOST_BYTES)?)
            .map_err(|_| io::Error::other("the file is not text"))?;
        let (seal, body) = text
            .split_once('\n')
            .ok_or_else(|| io::Error::other("the file has no seal"))?;
        let seal = BASE64.decode(seal).map_err(io::Error::other)?;
        self.keys
            .seal_of(body)
            .verify_slice(&seal)
            .map_err(|_| io::Error::other("its seal does not hold"))?;
        let file: File = serde_json::from_str(body)?;
        if file.v != V && file.v != V_OF_RUNS_APART {
            return Err(io::Error::other(format!("it is of version {}", file.v)));
        }
        match self.epochs.named(&self.keys.token_of(&file.epoch)) {
            Some(Named::Last) => {}
            Some(Named::Before) if unwritten => {}
            _ => return Err(io::Error::other("it is not the last one written")),
        }
        let values = file
            .values
            .into_iter()
            .map(ValueLine::value)
            .collect::<io::Result<Vec<_>>>()?;
        let runs = (file.v == V).then(|| parted(&file.runs)).transpose()?;
        // A chat taken back tells under a new teller, so none of these is open here: one that was
        // is kept apart from the closed, as its screen may still be shown.
        let mut told = Told::default();
        for (at, chat) in (0..).zip(file.chats) {
            if chat.closed {
                told.closed.insert(at);
            } else {
                told.before.insert(at);
            }
            told.chats.insert(at, Arc::new(chat.chat(runs.as_deref())?));
        }
        told.keeps_each_from_before_once();
        while told.before.len() > FROM_BEFORE_KEPT && told.keeps_two_as_one(&told.before.clone()) {}
        // It says nothing of any other list, so what is told meanwhile is as it was.
        told.settles();
        let mut seen = Seen {
            told: Arc::new(told),
            generation: 1,
            ..Seen::default()
        };
        for value in &values {
            learned(&mut seen, value);
        }
        self.seen = Arc::new(seen);
        self.values = Arc::new(values);
        self.unknown_before = file.unknown_before;
        self.begun_since = file.begun_since;
        self.shown_whole = file.shown_whole;
        self.on_disk = vec![file.epoch];
        self.behind = false;
        Ok(file.more_known)
    }

    /// What came before `at` is unknown from now on, and no chat is known to have begun since. What the
    /// person said of a chat was said of less, so it goes too.
    fn is_unknown_before(&mut self, at: u64) {
        self.unknown_before = self.unknown_before.max(Some(at));
        self.begun_since.clear();
        self.shown_whole.clear();
        self.behind = true;
        self.owed = true;
        is_said_anew();
    }

    /// Chat `id` begins, which is kept while something from before is unknown. A file without it says
    /// less of the chat and never more, so it needs no new epoch.
    fn begins(&mut self, id: String) {
        if self.unknown_before.is_none() || !self.begun_since.insert(id) {
            return;
        }
        while self.begun_since.len() > BEGUN_SINCE_KEPT {
            self.begun_since.pop_first();
        }
        self.owed = true;
    }

    /// The person lets a phone be shown chat `id` whole, which is kept while something from before is
    /// unknown. A file without it says less of the chat and never more, so it needs no new epoch.
    fn shows_whole(&mut self, id: String) {
        if self.unknown_before.is_none() || !self.shown_whole.insert(id) {
            return;
        }
        while self.shown_whole.len() > SHOWN_WHOLE_KEPT {
            self.shown_whole.pop_first();
        }
        self.owed = true;
    }

    /// The person lets a phone be shown chat `id` whole no more. A file that still has it says more of
    /// the chat, so it is behind until it is written, as with a value learned: the caller [`settles`].
    fn shows_whole_no_more(&mut self, id: &str) {
        if self.shown_whole.remove(id) {
            self.is_learned();
        }
    }

    /// What is to be done before what was learned counts as learned, or a write begins: none where the
    /// item names the next epoch, or needs to name none. A keyring that did not take one is asked
    /// `again` by the next write alone.
    fn to_move_on(&self, again: bool) -> Option<MovesOn> {
        let named = !self.behind || self.next.is_some();
        if named || (self.not_moved && !again) {
            return None;
        }
        Some(MovesOn {
            keys: self.keys.clone(),
            epochs: self.epochs.clone(),
            on_disk: self.on_disk.clone(),
            dir: self.dir.clone(),
        })
    }

    /// The keyring answered ([`MovesOn::done`]). **Where it did not take the epoch the file goes**: its
    /// item would let the next start take that one as the last. All of it is known here still, and is
    /// written once the keyring takes one.
    fn moved_on(&mut self, answered: io::Result<String>) -> io::Result<()> {
        self.not_moved = answered.is_err();
        self.file_stays = false;
        if self.not_moved {
            self.lets_go_of_the_file();
        }
        self.next = Some(answered?);
        Ok(())
    }

    /// The file is not there from now on, which the next start takes as an empty one. Where it cannot be
    /// removed it stays marked, and a write is owed, which tries again.
    fn lets_go_of_the_file(&mut self) {
        let gone = match std::fs::remove_file(self.dir.join(FILE)) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            _ => sync_folder(&self.dir),
        };
        self.file_stays = gone.is_err();
        self.owed |= self.file_stays;
    }

    /// The epoch of a write that begins now. **Where more is known or unknown than the file says it is
    /// a new one**, which the keyring names already ([`Self::to_move_on`]). A write that only says that
    /// a chat closed or began keeps the file's.
    fn begins_a_write(&mut self) -> io::Result<Begun> {
        if !self.behind
            && let Some(epoch) = self.on_disk.last()
        {
            return Ok(Begun {
                epoch: epoch.clone(),
                is_new: false,
            });
        }
        let epoch = self
            .next
            .take()
            .ok_or_else(|| io::Error::other("the keyring names no epoch for it"))?;
        // What is learned from here on is not in this write.
        self.behind = false;
        self.on_disk.push(epoch.clone());
        Ok(Begun {
            epoch,
            is_new: true,
        })
    }

    /// The file written as what is kept now, under `epoch` ([`Self::begins_a_write`]): how many bytes
    /// it has.
    fn write(&self, epoch: &str) -> io::Result<u64> {
        let told = chat_lines(&self.seen.told);
        let body = serde_json::to_string(&File {
            v: V,
            epoch: epoch.to_owned(),
            unknown_before: self.unknown_before,
            begun_since: self.begun_since.clone(),
            shown_whole: self.shown_whole.clone(),
            more_known: self.more_known || told.left_out,
            values: self.values.iter().map(ValueLine::of).collect(),
            runs: told.runs,
            chats: told.lines,
        })
        .map_err(io::Error::other)?;
        let seal = BASE64.encode(self.keys.seal_of(&body).finalize().into_bytes());
        let text = format!("{seal}\n{body}");
        crate::rewrite::create_dir_all(&self.dir)?;
        crate::rewrite::replace(
            &self.dir,
            &self.dir.join(FILE),
            text.as_bytes(),
            crate::rewrite::Mode::Private,
        )?;
        Ok(text.len() as u64)
    }

    /// `begun` landed with `bytes` bytes: whether nothing more was known or unknown as it was written.
    fn landed(&mut self, begun: Begun, bytes: u64) -> bool {
        self.bytes = bytes;
        self.on_disk = vec![begun.epoch];
        if self.not_moved {
            // Something was learned meanwhile that the item says nothing of.
            self.lets_go_of_the_file();
        }
        !self.behind
    }

    /// `begun` did not land, or is not known to have: the file is as it was or of that epoch, and the
    /// next write has one of its own. Of several that did not land the newest alone is held to.
    fn did_not_land(&mut self, begun: &Begun) {
        self.owed = true;
        if begun.is_new {
            self.behind = true;
            if self.on_disk.len() > 2 {
                self.on_disk.remove(1);
            }
        }
        if self.not_moved {
            // It may be there all the same, under an epoch the item names as the last one.
            self.lets_go_of_the_file();
        }
    }

    /// Remembers `value`: whether the masks know more by it.
    fn remember(&mut self, value: &str) -> bool {
        let mut alone = Seen::default();
        alone.remember(Some(&self.keys.values), value);
        let whole: BTreeMap<usize, Digest> = alone
            .by_length
            .iter()
            .flat_map(|(length, digests)| digests.iter().map(|one| (*length, *one)))
            .collect();
        if whole.is_empty() || self.values.iter().any(|one| one.whole == whole) {
            return false;
        }
        let value = Value {
            whole,
            runs: alone.pieces.iter().copied().collect(),
        };
        let more = learned(Arc::make_mut(&mut self.seen), &value);
        if value.digests() > DIGESTS_AT_MOST {
            // It alone is more than is written, so it takes no other's place.
            if more {
                self.more_known = true;
                self.is_learned();
            }
            return more;
        }
        let values = Arc::make_mut(&mut self.values);
        values.push(value);
        let mut digests: usize = values.iter().map(Value::digests).sum();
        let mut gone = 0;
        while values.len() - gone > VALUES_AT_MOST || digests > DIGESTS_AT_MOST {
            digests -= values[gone].digests();
            gone += 1;
        }
        if gone > 0 {
            values.drain(..gone);
            self.more_known = true;
        }
        self.is_learned();
        more
    }

    /// Something was learned that the file does not hold: it is behind until it does. The masks know it
    /// from here on, and the caller has it once the item and the mark say so too ([`settles`]).
    fn is_learned(&mut self) {
        self.owed = true;
        self.behind = true;
    }

    /// What chats told is `next` from now on, with a value more in it where one was `learned`.
    /// `next` is settled ([`Told::settles`]).
    fn now_told(&mut self, next: Told, learned: bool) {
        let seen = Arc::make_mut(&mut self.seen);
        seen.generation = seen.generation.wrapping_add(1);
        seen.told = Arc::new(next);
        self.owed = true;
        if learned {
            self.is_learned();
        }
    }
}

/// All of `from`, or an error once it has more than `most` bytes: no more than one past them is read.
fn read_at_most(from: impl io::Read, most: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(io::Error::other("the file is too large"));
    }
    Ok(bytes)
}

/// **Marks that something learned is not in the file of `dir` yet** ([`UNWRITTEN`]), on the disk as
/// this returns. Where the mark cannot be made so the file goes, which says as much to the next start.
fn mark_unwritten(dir: &Path) {
    if make_the_mark(dir).is_err() {
        // The mark too, so the next value learned makes it again.
        let _ = std::fs::remove_file(dir.join(UNWRITTEN));
        let _ = std::fs::remove_file(dir.join(FILE));
        let _ = sync_folder(dir);
    }
}

/// Makes the mark. One that is there was synced as it was made, so this waits on the disk once for each
/// write of the file at most.
fn make_the_mark(dir: &Path) -> io::Result<()> {
    make_a_mark(dir, UNWRITTEN)
}

#[cfg(test)]
std::thread_local! {
    /// What this test's thread does as a mark is made on the disk.
    pub(crate) static AS_A_MARK_IS_MADE: std::cell::RefCell<Option<Box<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Makes the empty file `name` in `dir`, and syncs it, its folder, and the folder that one is new in.
pub(crate) fn make_a_mark(dir: &Path, name: &str) -> io::Result<()> {
    let is_new = !dir.is_dir();
    crate::rewrite::create_dir_all(dir)?;
    let path = dir.join(name);
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path);
    let mark = match made {
        Err(why) if why.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        made => made?,
    };
    mark.sync_all()?;
    #[cfg(test)]
    {
        tests::synced(&path);
        AS_A_MARK_IS_MADE.with_borrow(|does| {
            if let Some(does) = does {
                does();
            }
        });
    }
    sync_folder(dir)?;
    match dir.parent() {
        Some(parent) if is_new => sync_folder(parent),
        _ => Ok(()),
    }
}

/// The names in `dir` are on the disk. Only Unix syncs a folder, and only macOS keeps the file.
fn sync_folder(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(test)]
    tests::synced(dir);
    let _ = dir;
    Ok(())
}

/// `value` put into what `seen` searches: whether it was not there.
fn learned(seen: &mut Seen, value: &Value) -> bool {
    let by_length = Arc::make_mut(&mut seen.by_length);
    let mut more = false;
    for (length, one) in &value.whole {
        more |= by_length.entry(*length).or_default().insert(*one);
    }
    Arc::make_mut(&mut seen.pieces).extend(&value.runs);
    if more {
        seen.generation = seen.generation.wrapping_add(1);
    }
    more
}

/// What this process knows of the file.
struct State {
    kept: Option<Kept>,
    /// Until it is open, and for good where none is kept: the time before which nothing is known.
    unknown_until_open: Option<u64>,
    /// Whether a value was learned that only the process's own key knows.
    missed: bool,
    /// The file's folder, where this process keeps one.
    dir: Option<PathBuf>,
    /// Whether the last run ended with something learned and not written.
    unwritten: bool,
    /// The chats that began in this process until the file is open, by their ids.
    began_here: BTreeSet<String>,
    /// The chats the person said a phone is shown whole, until the file is open.
    shown_whole: BTreeSet<String>,
}

impl State {
    const NEW: Self = Self {
        kept: None,
        unknown_until_open: None,
        missed: false,
        dir: None,
        unwritten: false,
        began_here: BTreeSet::new(),
        shown_whole: BTreeSet::new(),
    };
}

static STATE: Mutex<State> = Mutex::new(State::NEW);

/// How often what the person said of the chats changed ([`times_said`]).
static SAID: AtomicU64 = AtomicU64::new(0);

/// What the person said of the chats is another from here on. Called once it is. Also before a mark goes with
/// its chat's record, as what such a chat goes on from is looked up again then ([`super::have_no_record`]).
pub(super) fn is_said_anew() {
    SAID.fetch_add(1, Ordering::SeqCst);
}

/// **How often the chats a phone is shown whole changed**, by the person or as more became unknown.
/// What is worked out from [`is_shown_whole`] is out of date once this has moved since before it was.
pub fn times_said() -> u64 {
    SAID.load(Ordering::SeqCst)
}

/// Told where the file is behind.
static BEHIND: Condvar = Condvar::new();

/// What is known of the file. **Nothing is logged while it is held**: a log line is searched for
/// values first, which takes it too.
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time now, in milliseconds since 1970. A clock before that says nothing of when a chat
/// began, so it is read as the end of time.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|since| u64::try_from(since.as_millis()).ok())
        .unwrap_or(u64::MAX)
}

/// The folder of this machine's app, where its data home may be written to.
pub(crate) fn folder() -> Option<PathBuf> {
    let data = crate::datahome::root().filter(|data| crate::datahome::refusal(data).is_none());
    data.map(|data| data.join(DIR))
}

/// **Keeps what this process remembers across a restart**, from now on: called once, by the app,
/// as it starts, and before it opens a project. In a fenced build it does nothing.
pub fn keep_across_restarts() {
    if crate::fence::FENCED {
        return;
    }
    let dir = folder();
    // On every platform: it holds no value, and no digest of one.
    super::marked::starts(dir.clone());
    let Some((dir, started)) = begins(OWNERS_MATTER, dir) else {
        super::it_is_known_what_is_kept();
        return;
    };
    let kept = std::thread::Builder::new()
        .name("purlis-remembered".into())
        .spawn(move || {
            let mut tries = 0;
            let keys = loop {
                if let Some(keys) = Keys::from_the_seal() {
                    break keys;
                }
                tries += 1;
                std::thread::sleep(crate::secrets::seal::backoff(tries));
            };
            let epochs = Epochs::of(Arc::new(InTheKeyring::of(&dir)));
            open(keys, epochs, &dir, started);
            let mut last: Option<Instant> = None;
            loop {
                wait_until_behind();
                let bytes = state().kept.as_ref().map_or(0, |kept| kept.bytes);
                std::thread::sleep(pause_before_a_write(last.map(|last| last.elapsed()), bytes));
                last = Some(Instant::now());
                if !write_what_is_owed() {
                    std::thread::sleep(TRIED_AGAIN_AFTER);
                }
            }
        });
    if let Err(why) = kept {
        tracing::warn!("purlis: what it remembers of vault values is not kept ({why})");
    }
}

/// **The app starts, and would keep the file in `dir`**: where it does, and when it started. It does
/// only where the keyring holds an item to the program that made it (`held_to_the_app`), as the
/// file's keys and its epoch are there. Until it is open, and for good where none is kept, what came
/// before this start is unknown.
fn begins(held_to_the_app: bool, dir: Option<PathBuf>) -> Option<(PathBuf, u64)> {
    let started = now_ms();
    let dir = dir.filter(|_| held_to_the_app);
    let mut held = state();
    held.unknown_until_open = Some(started);
    held.unwritten = dir
        .as_ref()
        .is_some_and(|dir| std::fs::symlink_metadata(dir.join(UNWRITTEN)).is_ok());
    held.dir.clone_from(&dir);
    dir.map(|dir| (dir, started))
}

/// How long to wait before a write, where the last one was `since` ago and had `bytes` bytes.
fn pause_before_a_write(since: Option<Duration>, bytes: u64) -> Duration {
    let apart = WRITTEN_EVERY.max(Duration::from_secs(bytes / BYTES_A_SECOND));
    since.map_or(Duration::ZERO, |since| apart.saturating_sub(since))
}

fn wait_until_behind() {
    let mut held = state();
    while !held.kept.as_ref().is_some_and(|kept| kept.owed) {
        held = BEHIND.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Opens the file in `dir`, for an app that started at `started`.
fn open(keys: Keys, epochs: Epochs, dir: &Path, started: u64) {
    let unwritten = state().unwritten;
    let mut kept = Kept::read(keys, epochs, dir, started, unwritten);
    {
        let mut held = state();
        if held.missed {
            kept.more_known = true;
            kept.is_learned();
        }
        for id in std::mem::take(&mut held.began_here) {
            kept.begins(id);
        }
        for id in std::mem::take(&mut held.shown_whole) {
            kept.shows_whole(id);
        }
        held.kept = Some(kept);
        is_said_anew();
    }
    super::it_is_known_what_is_kept();
    settles();
    super::told_remembered();
}

/// **What was learned counts as learned once this returns**: the keyring's item has moved on and the
/// mark is on the disk, or the keyring did not take it and there is no file. Called after each value
/// learned, by one that was known already too, as another thread may still be waiting for the keyring
/// with it. The masks wait for none of this.
pub(super) fn settles() {
    if let Some(kept) = state().kept.as_mut().filter(|kept| kept.file_stays) {
        mark_unwritten(&kept.dir);
        kept.lets_go_of_the_file();
    }
    // Why it did not move is said by the write that asks again.
    let _ = moves_on(false);
}

/// Moves the keyring's item on where it is to be ([`Kept::to_move_on`]). **What is known is not held
/// as the keyring is asked**: it may wait for the person, and each mask takes that.
fn moves_on(again: bool) -> io::Result<()> {
    static MOVING: Mutex<()> = Mutex::new(());
    let to_move_on = || {
        let held = state();
        held.kept.as_ref().and_then(|kept| kept.to_move_on(again))
    };
    if to_move_on().is_none() {
        return Ok(());
    }
    let _one_at_a_time = MOVING.lock().unwrap_or_else(PoisonError::into_inner);
    // Another may have moved it while this waited.
    let Some(moving) = to_move_on() else {
        return Ok(());
    };
    let answered = moving.done();
    let mut held = state();
    held.kept
        .as_mut()
        .map_or(Ok(()), |kept| kept.moved_on(answered))
}

/// **Writes what changed since the last write**, on this thread: what the app does as it quits.
/// Whether the file is as it should be. What was learned stays marked ([`UNWRITTEN`]) until a write
/// that holds it has landed.
pub fn write_what_is_owed() -> bool {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let begun = loop {
        {
            let mut held = state();
            let Some(kept) = held.kept.as_mut().filter(|kept| kept.owed) else {
                return true;
            };
            if kept.to_move_on(true).is_none() {
                let begun = kept.begins_a_write();
                kept.owed = begun.is_err();
                break begun.map(|begun| (begun, kept.clone()));
            }
        }
        // It is still owed where the keyring does not take it.
        if let Err(why) = moves_on(true) {
            break Err(why);
        }
    };
    let written = begun.and_then(|(begun, owed)| {
        let written = owed.write(&begun.epoch);
        if let Some(kept) = state().kept.as_mut() {
            match &written {
                // Nothing was learned as it was written.
                Ok(bytes) => {
                    if kept.landed(begun, *bytes) {
                        let _ = std::fs::remove_file(owed.dir.join(UNWRITTEN));
                    }
                }
                Err(_) => kept.did_not_land(&begun),
            }
        }
        written
    });
    let Err(why) = written else {
        return true;
    };
    tracing::warn!("purlis: what it remembers of vault values was not written ({why})");
    false
}

/// **The time, in milliseconds since 1970, before which a chat may have drawn a value the masks do
/// not know**: none where all the app remembered is known, and in a process that is not the app.
pub fn unknown_before() -> Option<u64> {
    let held = state();
    match &held.kept {
        Some(kept) => kept.unknown_before,
        None => held.unknown_until_open,
    }
}

/// **Chat `id` begins in this process**: the app sees it begin, so it is no chat from before what is
/// unknown now, in this run or a later one.
pub fn began_here(id: &str) {
    super::marked::begins(id);
    let mut held = state();
    if let Some(kept) = held.kept.as_mut() {
        kept.begins(id.to_owned());
        if kept.owed {
            BEHIND.notify_all();
        }
    } else {
        held.began_here.insert(id.to_owned());
    }
}

/// **When chat `id` began**, in milliseconds since 1970, to be held against [`unknown_before`]. That
/// it began since is known by the app's having seen it ([`began_here`]), and never by the time its id
/// has: any other chat is from before, and answers 0. None where the id has no time.
pub fn began(id: &str) -> Option<u64> {
    let at = crate::eventlog::written_at_ms(id)?;
    let held = state();
    let (unknown, since) = match &held.kept {
        Some(kept) => (kept.unknown_before, &kept.begun_since),
        // Where no file is kept, what the app saw begin is told apart all the same.
        None => (Some(held.unknown_until_open.unwrap_or(0)), &held.began_here),
    };
    Some(match unknown {
        Some(unknown) if since.contains(id) => at.max(unknown),
        Some(_) => 0,
        None => at,
    })
}

/// **The person lets a phone be shown chat `id` whole**, though it is from before what is unknown now
/// (#10585): what it showed then may hold a value the masks do not know. It holds in later runs too,
/// until more becomes unknown than was as they said it.
pub fn show_whole(id: &str) {
    let mut held = state();
    if let Some(kept) = held.kept.as_mut() {
        kept.shows_whole(id.to_owned());
        if kept.owed {
            BEHIND.notify_all();
        }
    } else {
        held.shown_whole.insert(id.to_owned());
    }
    is_said_anew();
}

/// **The person lets a phone be shown chat `id` whole no more** ([`show_whole`]): it is as it was
/// before they said so, in later runs too, also where this one ends before the file is written.
pub fn show_whole_no_more(id: &str) {
    {
        let mut held = state();
        if let Some(kept) = held.kept.as_mut() {
            kept.shows_whole_no_more(id);
            if kept.owed {
                BEHIND.notify_all();
            }
        } else {
            held.shown_whole.remove(id);
        }
        is_said_anew();
    }
    settles();
}

/// Whether the person lets a phone be shown chat `id` whole ([`show_whole`]).
pub fn is_shown_whole(id: &str) -> bool {
    let held = state();
    match &held.kept {
        Some(kept) => kept.shown_whole.contains(id),
        None => held.shown_whole.contains(id),
    }
}

/// `change` made to what is kept, and the writer told; `None` where the file is not open.
fn changed<T>(change: impl FnOnce(&mut Kept) -> T) -> Option<T> {
    let mut held = state();
    let answer = held.kept.as_mut().map(change);
    if held.kept.as_ref().is_some_and(|kept| kept.owed) {
        BEHIND.notify_all();
    }
    answer
}

/// Remembers `value` in what is kept: whether the masks know more by it, or `None` where the file
/// is not open and the process's own memory takes it.
pub(super) fn remember(value: &str) -> Option<bool> {
    let more = changed(|kept| kept.remember(value));
    if more.is_none() && value.len() >= SHORTEST {
        missed();
    }
    settles();
    more
}

/// A value was learned that the file will not hold: marked so until the file says so too. The caller
/// [`settles`] it.
pub(super) fn missed() {
    let mut held = state();
    held.missed = true;
    // Opened meanwhile.
    if let Some(kept) = held.kept.as_mut() {
        kept.more_known = true;
        kept.is_learned();
        BEHIND.notify_all();
    } else if let Some(dir) = &held.dir {
        mark_unwritten(dir);
    }
}

/// The app starts, and keeps no file.
#[cfg(test)]
pub(super) fn starts_with_no_file_for_tests() {
    begins(true, None);
}

/// What is kept, to be searched, and the key it is searched by.
pub(super) fn searched() -> Option<(Arc<Seen>, Hmac<Sha256>)> {
    let held = state();
    let kept = held.kept.as_ref()?;
    Some((Arc::clone(&kept.seen), kept.keys.values.clone()))
}

/// What is kept, and the bytes of the key it is digested under, to be given to the project's home
/// ([`super::given`]).
pub(super) fn searched_with_its_raw_key() -> Option<(Arc<Seen>, super::given::RawKey)> {
    let held = state();
    let kept = held.kept.as_ref()?;
    Some((Arc::clone(&kept.seen), Arc::clone(&kept.keys.raw)))
}

/// What chats told is `next` from now on, in what is kept, with a value more in it where one was
/// `learned`, which the caller [`settles`].
pub(super) fn now_told(mut next: Told, learned: bool) {
    // With nothing of this held, as the disk is waited for.
    next.settles();
    changed(|kept| kept.now_told(next, learned));
}

/// **Keeps what this process remembers in `dir`**, as an app does that starts with no file there: for
/// a test elsewhere that has the process to itself (`testrun::has_the_process_to_itself`).
#[cfg(any(test, feature = "test-support"))]
pub fn keep_in_for_tests(dir: &Path) {
    #[derive(Default)]
    struct InMemory(Mutex<Option<String>>);
    impl InMemory {
        fn holds(&self) -> MutexGuard<'_, Option<String>> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }
    impl Item for InMemory {
        fn read(&self) -> Option<String> {
            self.holds().clone()
        }
        fn is_the_apps(&self, value: &str) -> bool {
            self.holds().as_deref() == Some(value)
        }
        fn make(&self, value: &str) -> io::Result<()> {
            self.change(value)
        }
        fn change(&self, value: &str) -> io::Result<()> {
            *self.holds() = Some(value.to_owned());
            Ok(())
        }
    }
    let keys = Keys::of(b"a test's values", b"a test's file");
    if let (Some(keys), Some((dir, started))) = (keys, begins(true, Some(dir.join(DIR)))) {
        let epochs = Epochs::of(Arc::new(InMemory::default()));
        open(keys, epochs, &dir, started);
    }
}

/// **What came before `at` becomes unknown** while the app runs, as where it lets go of what a chat
/// told: for a test elsewhere, after [`keep_in_for_tests`].
#[cfg(any(test, feature = "test-support"))]
pub fn more_becomes_unknown_for_tests(at: u64) {
    changed(|kept| kept.is_unknown_before(at));
}

/// Writes what is owed and lets go of the file, as the app's end does.
#[cfg(test)]
fn quits() {
    write_what_is_owed();
    is_stopped();
}

/// Lets go of the file with nothing written, as an app that is stopped does.
#[cfg(test)]
fn is_stopped() {
    *state() = State::NEW;
}

#[cfg(test)]
mod tests;
