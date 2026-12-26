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
//! **Where it cannot be used it is taken as empty, and says from when** ([`unknown_before`]): a
//! chat begun before that may have drawn a value the masks do not know, so a phone is not shown
//! what it drew.
//!
//! **It opens on a thread of its own** ([`keep_across_restarts`]), as the keyring may be slow to
//! answer. What the process learns before that stays under the process's own key, and both are
//! searched. The same thread writes what changed, so nothing waits on a write.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::{Digest, OfAChat, SHORTEST, Seen, Told, digest};

/// The folder under purlis's data home.
pub const DIR: &str = "remembered";

/// The file in it.
const FILE: &str = "values";

/// The version of the file.
const V: u32 = 1;

/// The most bytes the file is read to: more than a full one has.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// The most values kept of those the app read itself, and the most bytes of them together. The
/// oldest go first.
const VALUES_AT_MOST: usize = 4096;
const VALUE_BYTES_AT_MOST: usize = 512 * 1024;

/// How long after a write that failed the next is tried.
const TRIED_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// **Where it is kept on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// The two keys of the file.
#[derive(Clone)]
struct Keys {
    /// What a value is digested under.
    values: Hmac<Sha256>,
    /// What the file is sealed under, and a vault's name digested.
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

    fn plane(&self, plane: &Path) -> Digest {
        let mut named = b"plane\0".to_vec();
        named.extend(plane.as_os_str().as_encoded_bytes());
        digest(&self.file, &named)
    }

    fn vault(&self, plane: &Path, vault: &str) -> Of {
        let mut named = b"vault\0".to_vec();
        named.extend(plane.as_os_str().as_encoded_bytes());
        named.push(0);
        named.extend(vault.as_bytes());
        Of {
            plane: self.plane(plane),
            vault: digest(&self.file, &named),
        }
    }
}

/// Which vault a value is of.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Of {
    plane: Digest,
    vault: Digest,
}

/// One value the app read or stored, as it is kept.
#[derive(Clone)]
struct Value {
    of: Option<Of>,
    bytes: usize,
    /// The digest of it at each length it is looked for.
    whole: BTreeMap<usize, Digest>,
    /// The digests of its runs of [`super::PIECE`] bytes.
    runs: Vec<Digest>,
}

/// What is kept, open.
#[derive(Clone)]
struct Kept {
    keys: Keys,
    dir: PathBuf,
    /// What is searched. A value no longer written is still here until the app quits.
    seen: Arc<Seen>,
    /// The values the app read, the oldest first, as the next write has them.
    values: Arc<Vec<Value>>,
    /// The time, in milliseconds since 1970, before which a chat may have drawn a value not
    /// known here.
    unknown_before: Option<u64>,
    /// The same for the next start, of what this process knows and the file does not hold.
    unknown_next: Option<u64>,
    /// Whether the file is behind.
    owed: bool,
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_before: Option<u64>,
    values: Vec<ValueLine>,
    chats: Vec<ChatLine>,
}

#[derive(Serialize, Deserialize)]
struct ValueLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vault: Option<String>,
    bytes: usize,
    whole: BTreeMap<usize, String>,
    runs: String,
}

#[derive(Serialize, Deserialize)]
struct ChatLine {
    bytes: usize,
    whole: String,
    short: BTreeMap<usize, String>,
    runs: String,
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
            plane: value.of.map(|of| joined([&of.plane])),
            vault: value.of.map(|of| joined([&of.vault])),
            bytes: value.bytes,
            whole: value
                .whole
                .iter()
                .map(|(length, one)| (*length, joined([one])))
                .collect(),
            runs: joined(&value.runs),
        }
    }

    fn value(self) -> io::Result<Value> {
        let of = match (self.plane, self.vault) {
            (Some(plane), Some(vault)) => Some(Of {
                plane: one_digest(&plane)?,
                vault: one_digest(&vault)?,
            }),
            _ => None,
        };
        let whole = self
            .whole
            .iter()
            .map(|(length, one)| Ok((looked_for(*length)?, one_digest(one)?)))
            .collect::<io::Result<_>>()?;
        Ok(Value {
            of,
            bytes: self.bytes,
            whole,
            runs: parted(&self.runs)?,
        })
    }
}

impl ChatLine {
    fn of(chat: &OfAChat) -> Self {
        Self {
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
    /// `started`.
    fn read(keys: Keys, dir: &Path, started: u64) -> Self {
        let mut kept = Self {
            keys,
            dir: dir.to_path_buf(),
            seen: Arc::default(),
            values: Arc::default(),
            unknown_before: None,
            unknown_next: None,
            owed: false,
        };
        if let Err(why) = kept.take_the_file() {
            if why.kind() != io::ErrorKind::NotFound {
                tracing::warn!(
                    "purlis: what it remembered of vault values before this start was not read, \
                     so a phone is shown less of the chats from before ({why})"
                );
            }
            kept.unknown_before = Some(started).filter(|_| false);
            kept.owed = true;
        }
        kept
    }

    fn take_the_file(&mut self) -> io::Result<()> {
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
        let values = file
            .values
            .into_iter()
            .map(ValueLine::value)
            .collect::<io::Result<Vec<_>>>()?;
        // Each counts as closed: a chat taken back tells under a new teller.
        let mut told = Told::default();
        for (at, chat) in (0..).zip(file.chats) {
            told.chats.insert(at, Arc::new(chat.chat()?));
            told.closed.insert(at);
        }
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
        Ok(())
    }

    /// The file written as what is kept now.
    fn write(&self) -> io::Result<()> {
        let body = serde_json::to_string(&File {
            v: V,
            unknown_before: self.unknown_before.max(self.unknown_next),
            values: self.values.iter().map(ValueLine::of).collect(),
            chats: self
                .seen
                .told
                .chats
                .values()
                .map(|chat| ChatLine::of(chat))
                .collect(),
        })
        .map_err(io::Error::other)?;
        let seal = BASE64.encode(self.keys.seal_of(&body).finalize().into_bytes());
        crate::rewrite::create_dir_all(&self.dir)?;
        crate::rewrite::replace(
            &self.dir,
            &self.dir.join("not-kept-yet"),
            format!("{seal}\n{body}").as_bytes(),
            crate::rewrite::Mode::Private,
        )
    }

    /// Remembers `value`, of the vault `of` of a plane: whether the masks know more by it.
    fn remember(&mut self, value: &str, of: Option<(&Path, &str)>, now: u64) -> bool {
        let mut alone = Seen::default();
        alone.remember(Some(&self.keys.values), value);
        let whole: BTreeMap<usize, Digest> = alone
            .by_length
            .iter()
            .flat_map(|(length, digests)| digests.iter().map(|one| (*length, *one)))
            .collect();
        let of = of.map(|(plane, vault)| self.keys.vault(plane, vault));
        if whole.is_empty()
            || self
                .values
                .iter()
                .any(|one| one.of == of && one.whole == whole)
        {
            return false;
        }
        let value = Value {
            of,
            bytes: value.len(),
            whole,
            runs: alone.pieces.iter().copied().collect(),
        };
        let more = learned(Arc::make_mut(&mut self.seen), &value);
        let values = Arc::make_mut(&mut self.values);
        values.push(value);
        let mut bytes: usize = values.iter().map(|one| one.bytes).sum();
        let mut gone = 0;
        while values.len() - gone > VALUES_AT_MOST || bytes > VALUE_BYTES_AT_MOST {
            bytes -= values[gone].bytes;
            gone += 1;
        }
        if gone > 0 {
            values.drain(..gone);
            self.unknown_next = Some(now);
        }
        self.owed = true;
        more
    }

    /// Lets go of the values of each vault `goes` says, in the file alone.
    fn let_go(&mut self, goes: impl Fn(&Of) -> bool) {
        let stays = |one: &Value| !one.of.as_ref().is_some_and(&goes);
        if !self.values.iter().all(stays) {
            Arc::make_mut(&mut self.values).retain(stays);
            self.owed = true;
        }
    }

    /// Lets go of what is kept of `plane`'s vault `vault`.
    fn vault_removed(&mut self, plane: &Path, vault: &str) {
        let removed = self.keys.vault(plane, vault);
        self.let_go(|of| *of == removed);
    }

    /// Lets go of what is kept of any vault of `plane` but `vaults`.
    fn only_vaults(&mut self, plane: &Path, vaults: &[String]) {
        let there: Vec<Of> = vaults
            .iter()
            .map(|vault| self.keys.vault(plane, vault))
            .collect();
        let plane = self.keys.plane(plane);
        self.let_go(|of| of.plane == plane && !there.contains(of));
    }

    /// What chats told is `next` from now on.
    fn now_told(&mut self, next: Told) {
        let seen = Arc::make_mut(&mut self.seen);
        seen.generation = seen.generation.wrapping_add(1);
        seen.told = Arc::new(next);
        self.owed = true;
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
    /// Until it is open: the time before which nothing is known, where the app keeps one.
    unknown_until_open: Option<u64>,
    /// When a value was last learned that only the process's own key knows.
    missed: Option<u64>,
    /// The vaults of each plane opened before the file was.
    vaults: Vec<(PathBuf, Vec<String>)>,
}

impl State {
    const NEW: Self = Self {
        kept: None,
        unknown_until_open: None,
        missed: None,
        vaults: Vec::new(),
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
    let started = now_ms();
    state().unknown_until_open = Some(started);
    let Some(data) =
        crate::datahome::root().filter(|data| crate::datahome::refusal(data).is_none())
    else {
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
            open(keys, &data.join(DIR), started);
            loop {
                wait_until_behind();
                if !write_what_is_owed() {
                    std::thread::sleep(TRIED_AGAIN_AFTER);
                }
            }
        });
    if let Err(why) = kept {
        tracing::warn!("purlis: what it remembers of vault values is not kept ({why})");
    }
}

fn wait_until_behind() {
    let mut held = state();
    while !held.kept.as_ref().is_some_and(|kept| kept.owed) {
        held = BEHIND.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Opens the file in `dir`, for an app that started at `started`.
fn open(keys: Keys, dir: &Path, started: u64) {
    let mut kept = Kept::read(keys, dir, started);
    {
        let mut held = state();
        kept.unknown_next = held.missed;
        kept.owed |= held.missed.is_some();
        for (plane, vaults) in std::mem::take(&mut held.vaults) {
            kept.only_vaults(&plane, &vaults);
        }
        held.kept = Some(kept);
    }
    super::told_remembered();
}

/// **Writes what changed since the last write**, on this thread: what the app does as it quits.
/// Whether the file is as it should be. Where it could not be written it is deleted, so no start
/// takes an old one as whole.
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
    let Err(why) = owed.write() else {
        return true;
    };
    let _ = std::fs::remove_file(owed.dir.join(FILE));
    if let Some(kept) = state().kept.as_mut() {
        kept.owed = true;
    }
    tracing::warn!("purlis: what it remembers of vault values was not written ({why})");
    false
}

/// **The time, in milliseconds since 1970, before which a chat may have drawn a value the masks do
/// not know**: none where all the app remembered is known, or where this process keeps no file.
pub fn unknown_before() -> Option<u64> {
    let held = state();
    match &held.kept {
        Some(kept) => kept.unknown_before,
        None => held.unknown_until_open,
    }
}

/// **`vault` of the project at `plane` was removed**: what is kept of it goes from the file. It is
/// masked until the app quits.
pub fn vault_removed(plane: &Path, vault: &str) {
    changed(|kept| kept.vault_removed(plane, vault));
}

/// **The project of `ctx` is open, with the vaults it has now**: what is kept of any other vault of
/// it goes from the file, as one a `purlis` command removed. Nothing goes where they cannot be
/// read.
pub fn vaults_there(ctx: &crate::secrets::Ctx) {
    use crate::secrets::registry;
    let Ok(doc) = registry::load_registry(ctx) else {
        return;
    };
    let vaults: Vec<String> = registry::vaults(&doc).keys().cloned().collect();
    if changed(|kept| kept.only_vaults(&ctx.root, &vaults)).is_none() {
        let mut held = state();
        if held.unknown_until_open.is_some() {
            held.vaults.push((ctx.root.clone(), vaults));
        }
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
pub(super) fn remember(value: &str, of: Option<(&Path, &str)>) -> Option<bool> {
    let more = changed(|kept| kept.remember(value, of, now_ms()));
    if more.is_none() && value.len() >= SHORTEST {
        missed();
    }
    more
}

/// A value was learned that the file will not hold.
pub(super) fn missed() {
    let now = now_ms();
    let mut held = state();
    held.missed = Some(now);
    // Opened meanwhile.
    if let Some(kept) = held.kept.as_mut() {
        kept.unknown_next = Some(now);
        kept.owed = true;
        BEHIND.notify_all();
    }
}

/// What is kept, to be searched, and the key it is searched by.
pub(super) fn searched() -> Option<(Arc<Seen>, Hmac<Sha256>)> {
    let held = state();
    let kept = held.kept.as_ref()?;
    Some((Arc::clone(&kept.seen), kept.keys.values.clone()))
}

/// What chats told is `next` from now on, in what is kept.
pub(super) fn now_told(next: Told) {
    changed(|kept| kept.now_told(next));
}

/// Writes what is owed and lets go of the file, as the app's end does.
#[cfg(test)]
fn quits() {
    write_what_is_owed();
    *state() = State::NEW;
}

#[cfg(test)]
mod tests;
