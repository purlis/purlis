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
//! **Only the last one written is read.** Each write has an epoch of its own, which the keyring
//! keeps too ([`Epochs`]): a file of another epoch is not used.
//!
//! **Where it cannot be used it is taken as empty, and says from when** ([`unknown_before`]): a
//! chat begun before that may have drawn a value the masks do not know, so a phone is shown its
//! conversation only.
//!
//! **What is learned is marked until it is written** ([`UNWRITTEN`]): a small file beside this one
//! is there from the moment a value is learned until a write that holds it has landed. A start that
//! finds it reads the file, and says what came before that start is unknown.
//!
//! **It opens on a thread of its own** ([`keep_across_restarts`]), as the keyring may be slow to
//! answer. What the process learns before that stays under the process's own key, and both are
//! searched. The same thread writes what changed, once in [`WRITTEN_EVERY`] at most, so nothing
//! waits on a write.
//!
//! **What the app knows and the file does not hold** (learned before it was open, or past what is
//! written) is masked until the app quits. The file then says there was more, and the next start
//! says what came before it is unknown.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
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
const V: u32 = 1;

/// The most bytes the file is read to: more than a full one has ([`DIGESTS_AT_MOST`]).
const MOST_BYTES: u64 = 16 * 1024 * 1024;

/// The most values kept of those the app read itself. The oldest go first.
const VALUES_AT_MOST: usize = 4096;

/// The most digests written of the values the app read itself, and as many again of what chats
/// told: each is 43 bytes of the file, so a full one has about 11 MiB.
const DIGESTS_AT_MOST: usize = 128 * 1024;

/// How many digests one entry counts as beside its own, for what else is written of it.
const AN_ENTRY: usize = 4;

/// The most chats of before this start kept of those that were open: past it the one that began
/// to tell first goes first, and what came before is then unknown.
const FROM_BEFORE_KEPT: usize = 256;

/// The least time between two writes, but for the one as the app quits.
const WRITTEN_EVERY: Duration = Duration::from_secs(1);

/// How long after a write that failed the next is tried.
const TRIED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// **Where it is kept on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **Where the epoch of the last write is kept**, out of the file: the system keyring, or a test's.
trait Epochs: Send + Sync {
    /// The one kept now, or none where there is none or it cannot be read.
    fn kept(&self) -> Option<String>;
    /// Keeps `epoch` in its place.
    fn keep(&self, epoch: &str) -> io::Result<()>;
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

impl Epochs for InTheKeyring {
    fn kept(&self) -> Option<String> {
        ::keyring::Entry::new(EPOCH_SERVICE, &self.account)
            .and_then(|entry| entry.get_password())
            .ok()
    }

    fn keep(&self, epoch: &str) -> io::Result<()> {
        crate::secrets::keyhold::make_own(EPOCH_SERVICE, &self.account, epoch)
            .map(|_| ())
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
    /// What the file is sealed under.
    file: Hmac<Sha256>,
}

impl Keys {
    fn of(values: &[u8], file: &[u8]) -> Option<Self> {
        Some(Self {
            values: Hmac::new_from_slice(values).ok()?,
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
    epochs: Arc<dyn Epochs>,
    dir: PathBuf,
    /// What is searched. A value no longer written is still here until the app quits.
    seen: Arc<Seen>,
    /// The values the app read, the oldest first, as the next write has them.
    values: Arc<Vec<Value>>,
    /// The time, in milliseconds since 1970, before which a chat may have drawn a value not
    /// known here.
    unknown_before: Option<u64>,
    /// Whether this process knows more than the file is to hold: what came before the next start
    /// is then unknown to it.
    more_known: bool,
    /// Whether the file is behind.
    owed: bool,
    /// How many times something was learned that the file did not hold: what a write is of.
    learned: u64,
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    epoch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_before: Option<u64>,
    /// Whether the app knew more than is here as it wrote this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    more_known: bool,
    values: Vec<ValueLine>,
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
    bytes: usize,
    whole: String,
    short: BTreeMap<usize, String>,
    runs: String,
}

/// **The lines of what chats told**, in the order they began to tell, within [`DIGESTS_AT_MOST`]:
/// those of the open chats first, then of those of before this start, then of the closed, the
/// newest of each first. And whether one of a chat not closed was left out.
fn chat_lines(told: &Told) -> (Vec<ChatLine>, bool) {
    let mut chats: Vec<(&u64, &Arc<OfAChat>)> = told.chats.iter().collect();
    chats.sort_by_key(|(at, _)| {
        (
            told.closed.contains(at),
            told.before.contains(at),
            Reverse(**at),
        )
    });
    let mut room = DIGESTS_AT_MOST;
    let mut lines = BTreeMap::new();
    let mut left_out = false;
    for (at, chat) in chats {
        let closed = told.closed.contains(at);
        match room.checked_sub(AN_ENTRY + chat.digests()) {
            Some(left) => {
                room = left;
                lines.insert(*at, ChatLine::of(chat, closed));
            }
            None => left_out |= !closed,
        }
    }
    (lines.into_values().collect(), left_out)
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
    fn of(chat: &OfAChat, closed: bool) -> Self {
        Self {
            closed,
            bytes: chat.bytes,
            whole: joined(&chat.whole),
            short: chat
                .short
                .iter()
                .map(|(length, some)| (*length, joined(some)))
                .collect(),
            runs: joined(&chat.runs),
        }
    }

    fn chat(self) -> io::Result<OfAChat> {
        let short = self
            .short
            .iter()
            .map(|(length, some)| Ok((looked_for(*length)?, a_set(some)?)))
            .collect::<io::Result<_>>()?;
        Ok(OfAChat {
            bytes: self.bytes,
            whole: a_set(&self.whole)?,
            short,
            runs: a_set(&self.runs)?,
        })
    }
}

impl Kept {
    /// What the file in `dir` holds: nothing where it cannot be used, and then unknown before
    /// `started`. Unknown before it too where the last run ended with something `unwritten`.
    fn read(
        keys: Keys,
        epochs: Arc<dyn Epochs>,
        dir: &Path,
        started: u64,
        unwritten: bool,
    ) -> Self {
        let mut kept = Self {
            keys,
            epochs,
            dir: dir.to_path_buf(),
            seen: Arc::default(),
            values: Arc::default(),
            unknown_before: None,
            more_known: false,
            owed: false,
            learned: 0,
        };
        let more_known = kept.take_the_file().unwrap_or_else(|why| {
            if why.kind() != io::ErrorKind::NotFound {
                tracing::warn!(
                    "purlis: what it remembered of vault values before this start was not read, \
                     so a phone is shown less of the chats from before ({why})"
                );
            }
            true
        });
        if more_known || unwritten {
            kept.unknown_before = Some(started);
            kept.owed = true;
        }
        kept
    }

    /// Takes what the file holds, and says whether the app knew more as it wrote it.
    fn take_the_file(&mut self) -> io::Result<bool> {
        let path = self.dir.join(FILE);
        if std::fs::symlink_metadata(&path)?.len() > MOST_BYTES {
            return Err(io::Error::other("the file is too large"));
        }
        let text = String::from_utf8(crate::contain::read_no_link(&self.dir, &path)?)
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
        if file.v != V {
            return Err(io::Error::other(format!("it is of version {}", file.v)));
        }
        if self.epochs.kept() != Some(file.epoch) {
            return Err(io::Error::other("it is not the last one written"));
        }
        let values = file
            .values
            .into_iter()
            .map(ValueLine::value)
            .collect::<io::Result<Vec<_>>>()?;
        // A chat taken back tells under a new teller, so none of these is open here: one that was
        // is kept apart from the closed, as its screen may still be shown.
        let mut told = Told::default();
        for (at, chat) in (0..).zip(file.chats) {
            if chat.closed {
                told.closed.insert(at);
            } else {
                told.before.insert(at);
            }
            told.chats.insert(at, Arc::new(chat.chat()?));
        }
        told.keeps_each_from_before_once();
        while told.before.len() > FROM_BEFORE_KEPT {
            told.lets_go_of_one_from_before();
        }
        let unknown_now = (told.lost > 0).then(now_ms);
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
        self.unknown_before = file.unknown_before.max(unknown_now);
        self.owed = unknown_now.is_some();
        Ok(file.more_known)
    }

    /// The file written as what is kept now, under an epoch of its own, which the keyring keeps
    /// first: a file from before is not used from then on, though this write goes no further.
    fn write(&self) -> io::Result<()> {
        let epoch = an_epoch()?;
        self.epochs.keep(&epoch)?;
        let (chats, left_out) = chat_lines(&self.seen.told);
        let body = serde_json::to_string(&File {
            v: V,
            epoch,
            unknown_before: self.unknown_before,
            more_known: self.more_known || left_out,
            values: self.values.iter().map(ValueLine::of).collect(),
            chats,
        })
        .map_err(io::Error::other)?;
        let seal = BASE64.encode(self.keys.seal_of(&body).finalize().into_bytes());
        crate::rewrite::create_dir_all(&self.dir)?;
        crate::rewrite::replace(
            &self.dir,
            &self.dir.join(FILE),
            format!("{seal}\n{body}").as_bytes(),
            crate::rewrite::Mode::Private,
        )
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

    /// Something was learned that the file does not hold: marked so until it does.
    fn is_learned(&mut self) {
        self.learned += 1;
        self.owed = true;
        mark_unwritten(&self.dir);
    }

    /// What chats told is `next` from now on, with a value more in it where one was `learned`.
    /// Where what a chat of before this start told was let go of, what came before is unknown.
    fn now_told(&mut self, next: Told, learned: bool, now: u64) {
        if next.lost != self.seen.told.lost {
            self.unknown_before = self.unknown_before.max(Some(now));
        }
        let seen = Arc::make_mut(&mut self.seen);
        seen.generation = seen.generation.wrapping_add(1);
        seen.told = Arc::new(next);
        self.owed = true;
        if learned {
            self.is_learned();
        }
    }
}

/// **Marks that something learned is not in the file of `dir` yet** ([`UNWRITTEN`]). Where the mark
/// cannot be made the file goes, which says as much to the next start.
fn mark_unwritten(dir: &Path) {
    let marked =
        crate::rewrite::create_dir_all(dir).and_then(|()| {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(UNWRITTEN))
            {
                Err(why) if why.kind() != io::ErrorKind::AlreadyExists => Err(why),
                _ => Ok(()),
            }
        });
    if marked.is_err() {
        let _ = std::fs::remove_file(dir.join(FILE));
    }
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
}

impl State {
    const NEW: Self = Self {
        kept: None,
        unknown_until_open: None,
        missed: false,
        dir: None,
        unwritten: false,
    };
}

static STATE: Mutex<State> = Mutex::new(State::NEW);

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

/// **Keeps what this process remembers across a restart**, from now on: called once, by the app,
/// as it starts, and before it opens a project. In a fenced build it does nothing.
pub fn keep_across_restarts() {
    if crate::fence::FENCED {
        return;
    }
    let data = crate::datahome::root().filter(|data| crate::datahome::refusal(data).is_none());
    let Some((dir, started)) = begins(OWNERS_MATTER, data.map(|data| data.join(DIR))) else {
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
            open(keys, Arc::new(InTheKeyring::of(&dir)), &dir, started);
            let mut last: Option<Instant> = None;
            loop {
                wait_until_behind();
                std::thread::sleep(pause_before_a_write(last.map(|last| last.elapsed())));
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

/// How long to wait before a write, where the last one was `since` ago.
fn pause_before_a_write(since: Option<Duration>) -> Duration {
    since.map_or(Duration::ZERO, |since| WRITTEN_EVERY.saturating_sub(since))
}

fn wait_until_behind() {
    let mut held = state();
    while !held.kept.as_ref().is_some_and(|kept| kept.owed) {
        held = BEHIND.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Opens the file in `dir`, for an app that started at `started`.
fn open(keys: Keys, epochs: Arc<dyn Epochs>, dir: &Path, started: u64) {
    let unwritten = state().unwritten;
    let mut kept = Kept::read(keys, epochs, dir, started, unwritten);
    {
        let mut held = state();
        kept.more_known = held.missed;
        kept.owed |= held.missed;
        held.kept = Some(kept);
    }
    super::told_remembered();
}

/// **Writes what changed since the last write**, on this thread: what the app does as it quits.
/// Whether the file is as it should be. What was learned stays marked ([`UNWRITTEN`]) until a write
/// that holds it has landed.
pub fn write_what_is_owed() -> bool {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let owed = {
        let mut held = state();
        let Some(kept) = held.kept.as_mut().filter(|kept| kept.owed) else {
            return true;
        };
        kept.owed = false;
        kept.clone()
    };
    let written = owed.write();
    if let Some(kept) = state().kept.as_mut() {
        match written {
            // Nothing was learned as it was written.
            Ok(()) if kept.learned == owed.learned => {
                let _ = std::fs::remove_file(owed.dir.join(UNWRITTEN));
            }
            Ok(()) => {}
            Err(_) => kept.owed = true,
        }
    }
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
    more
}

/// A value was learned that the file will not hold: marked so until the file says so too.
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

/// What is kept, to be searched, and the key it is searched by.
pub(super) fn searched() -> Option<(Arc<Seen>, Hmac<Sha256>)> {
    let held = state();
    let kept = held.kept.as_ref()?;
    Some((Arc::clone(&kept.seen), kept.keys.values.clone()))
}

/// What chats told is `next` from now on, in what is kept, with a value more in it where one was
/// `learned`.
pub(super) fn now_told(next: Told, learned: bool) {
    changed(|kept| kept.now_told(next, learned, now_ms()));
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
