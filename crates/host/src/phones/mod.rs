// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The phones paired with this host** (#9758, ADR 0136 §2, §6 and §8): the record of each, and
//! the links they hold now, under one lock.
//!
//! **A phone is its record.** A link is a phone's because the keys it proved are in a phone
//! record, and for no other reason. The record is read again as each action is carried out
//! ([`Phones::while_paired`]).
//!
//! **Removal writes first, then ends.** The record is taken off the disk, then every open link of
//! that phone ends. Admission, each action and removal take the one lock, so a handshake or an
//! action begun before a removal finds no record after it.
//!
//! **One file, [`PHONES`], in this machine's purlis folder**, which every chat's sandbox denies
//! reading and writing. It holds public keys, names and times. A file that cannot be read whole
//! admits nobody and is never written over.
//!
//! **What a phone approves with is in its record too** ([`HeldKey`], ADR 0136 as amended
//! 2026-12-26), and is read again under the same lock as each signed action is carried out
//! ([`Phones::while_held`]). A new key a phone gives waits there ([`PhoneRecord::waiting`]) and
//! signs nothing until the person's press at this computer ([`Phones::settles`]).

pub mod clients;
pub(crate) mod pairing;
pub mod route;
pub(crate) mod serving;
pub(crate) mod view;
pub mod websocket;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use purlis_client_protocol::signed::{self, PhoneKey};
use purlis_client_protocol::{Approves, ApprovesWith, KeyIs, Unlock};
use purlis_session_protocol::hostlink::PublicKey;
use purlis_session_protocol::phones::{
    PairedPhone, PhoneApproves, PhoneUnlock, PhonesNow, WaitingKey,
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::asks::answers::hex;

/// The phone records' file in this machine's purlis folder.
pub const PHONES: &str = "phones.json";

/// The version of [`PHONES`] this host writes.
const VERSION: u32 = 2;

/// The version before there were approval keys, which this host still reads: each of its phones
/// has an old key, and is given a last day.
const BEFORE_APPROVAL_KEYS: u32 = 1;

/// How long an old key works on from when a host first holds it, in seconds: 30 days (ADR 0136 as
/// amended 2026-12-26, §4).
pub(crate) const OLD_KEY_LASTS_SECS: u64 = 30 * 24 * 60 * 60;

/// The most phones paired at once.
pub(crate) const MOST_PHONES: usize = 32;

/// The most links one phone holds at once: past it, its oldest ends.
const MOST_LINKS: usize = 4;

/// The most of [`PHONES`] a host reads: far above [`MOST_PHONES`] records.
const READ_AT_MOST: u64 = 256 * 1024;

/// How many refusals of one phone are written in the event log in each [`REFUSALS_EVERY`],
/// whatever links they came on.
pub(crate) const MOST_REFUSALS: u32 = 10;

const REFUSALS_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// How long a new key waits for the person's press, in seconds: 7 days from when the phone gave it.
pub(crate) const NEW_KEY_WAITS_SECS: u64 = 7 * 24 * 60 * 60;

/// The most new keys one phone gives in any [`NEW_KEYS_WITHIN_SECS`], over all its links and
/// through a restart: a list of phones that holds still long enough to press on.
pub(crate) const MOST_NEW_KEYS: usize = 3;

const NEW_KEYS_WITHIN_SECS: u64 = 60 * 60;

/// The most keys a record says the first giving of: past it, the one given longest ago goes.
const MOST_KEYS_SEEN: usize = 16;

/// The most screens one phone looks at in each [`LOOKS_EVERY`], over all its links: each watch of a
/// screen and each page of history. Far above what a person opens: each asks a window for a view
/// of a terminal.
pub(crate) const MOST_LOOKS: u32 = 30;

/// When each phone's while began, and how many it has had in it, by its device id.
type Paced = HashMap<String, (Instant, u32)>;

/// Whether `device` has had fewer than `most` in this while of `every`, and one more now where it
/// has.
fn may_once_more(
    paced: &Mutex<Paced>,
    device: &str,
    most: u32,
    every: std::time::Duration,
) -> bool {
    let now = Instant::now();
    let mut paced = paced.lock().unwrap_or_else(PoisonError::into_inner);
    paced.retain(|_, (began, _)| now.duration_since(*began) < every);
    let (_, count) = paced.entry(device.to_owned()).or_insert((now, 0));
    let may = *count < most;
    if may {
        *count += 1;
    }
    may
}

const LOOKS_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// The most conversations one phone begins to follow in each [`LOOKS_EVERY`], over all its links
/// (#10351): one for each chat opened, and one for each link that came back.
pub(crate) const MOST_FOLLOWS: u32 = 60;

/// The longest a phone's snooze holds, in seconds (#9757): a week, well past the window's own
/// longest, until tomorrow at 09:00. A later time a phone gives is kept as this.
pub(crate) const LONGEST_SNOOZE_SECS: u64 = 7 * 24 * 60 * 60;

/// What a phone is told whose record is gone.
pub(crate) const NO_LONGER_PAIRED: &str = "this phone is no longer paired with this computer";

/// What a phone is told whose record holds no key it can approve with.
const NO_KEY: &str = "this phone has no key to approve with. Pair it again to answer from it";

/// What a phone is told that signed with another key than the one its record holds.
const KEY_RETIRED: &str = "this is not signed by the key your computer holds for this phone. Open \
                           purlis on this phone and try again";

/// What a phone is told whose old key is past its last day. An app from before approval keys
/// shows these words as they are.
const KEY_PAST_ITS_DAY: &str = "Update purlis on this phone, then pair it again to answer from it";

/// What a phone is told whose key is not taken, as it is `is`.
pub(crate) const fn words_of(is: KeyIs) -> &'static str {
    match is {
        KeyIs::Missing => NO_KEY,
        KeyIs::Retired => KEY_RETIRED,
        KeyIs::PastItsDay => KEY_PAST_ITS_DAY,
    }
}

/// What a phone is told that gives a key again whose wait is over.
const WAITED_TOO_LONG: &str = "this key waited too long for a press on your computer. Make a new \
                               one on this phone";

/// What was wrong with a phone's key, where `why` is what [`words_of`] says of it: an action's
/// outcome is kept in its words alone, and no other refusal has these.
pub(crate) fn key_is(why: &str) -> Option<KeyIs> {
    [KeyIs::Missing, KeyIs::Retired, KeyIs::PastItsDay]
        .into_iter()
        .find(|is| words_of(*is) == why)
}

/// **What a phone's signatures are taken by.** Each key is a P-256 public key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HeldKey {
    /// A key that works only with the phone's Face ID or Touch ID.
    ApprovalKey { key: String, unlock: Unlock },
    /// The key of a phone paired before there were approval keys, until `until`.
    OldKey { key: String, until: u64 },
    /// It had an old key, whose last day was `until`.
    PastItsDay { until: u64 },
    /// None: the phone is reading only.
    Nothing {},
}

impl HeldKey {
    /// An old key first held at `now`.
    pub(crate) fn old(key: String, now: u64) -> Self {
        Self::OldKey {
            key,
            until: now.saturating_add(OLD_KEY_LASTS_SECS),
        }
    }

    /// The key it holds, whether or not it is still taken.
    fn key(&self) -> Option<&str> {
        match self {
            Self::ApprovalKey { key, .. } | Self::OldKey { key, .. } => Some(key),
            Self::PastItsDay { .. } | Self::Nothing {} => None,
        }
    }

    /// The key a signature is taken by at `now`, or why there is none.
    fn taken(&self, now: u64) -> Result<&str, KeyIs> {
        match self {
            Self::ApprovalKey { key, .. } => Ok(key),
            Self::OldKey { key, until } if now < *until => Ok(key),
            Self::OldKey { .. } | Self::PastItsDay { .. } => Err(KeyIs::PastItsDay),
            Self::Nothing {} => Err(KeyIs::Missing),
        }
    }
}

/// A new approval key that waits for the person's press at this computer. It signs nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NewKey {
    pub(crate) key: String,
    pub(crate) unlock: Unlock,
    /// When the phone gave it.
    pub(crate) given_at: u64,
}

impl NewKey {
    /// Whether it still waits at `now`.
    fn waits(&self, now: u64) -> bool {
        still_waits(self.given_at, now)
    }
}

/// Whether a new key first given at `given_at` still waits at `now`.
fn still_waits(given_at: u64, now: u64) -> bool {
    now < given_at.saturating_add(NEW_KEY_WAITS_SECS)
}

/// **What a phone gave of new keys**, kept so that neither a restart nor a second giving of one
/// key starts its hour or its wait again. No key is in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Gave {
    /// When it gave its last keys, at most [`MOST_NEW_KEYS`].
    at: Vec<u64>,
    /// When it first gave each key it gave, by the key's hash. The record remembers the 16 first
    /// given last ([`MOST_KEYS_SEEN`]), and drops the oldest for another.
    first: Vec<FirstGiven>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FirstGiven {
    /// The key's name ([`signed::key_name`]).
    key: String,
    at: u64,
}

impl Gave {
    fn nothing(&self) -> bool {
        *self == Self::default()
    }

    /// The key named `key` is given at `now`: when it was first, or why it is not taken. One not
    /// taken does not count to the phone's keys in the hour.
    fn one_more(&mut self, key: String, now: u64) -> Result<u64, &'static str> {
        let first = self.first.iter().find(|one| one.key == key);
        let first_at = first.map(|one| one.at);
        if first_at.is_some_and(|at| !still_waits(at, now)) {
            return Err(WAITED_TOO_LONG);
        }
        // By the difference either way, so a clock set back holds no phone up for longer.
        self.at.retain(|at| at.abs_diff(now) < NEW_KEYS_WITHIN_SECS);
        if self.at.len() >= MOST_NEW_KEYS {
            return Err("this phone made too many new keys in an hour. Wait, and try again");
        }
        self.at.push(now);
        if let Some(at) = first_at {
            return Ok(at);
        }
        if self.first.len() >= MOST_KEYS_SEEN {
            self.first.remove(0);
        }
        self.first.push(FirstGiven { key, at: now });
        Ok(now)
    }
}

/// What ran out in a phone's record, whose device id it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RanOut {
    /// Its old key's last day is over.
    OldKey(String),
    /// Its new key waited too long.
    Wait(String),
}

/// Why an action of a phone's is not carried out, as its record is read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotHeld {
    /// It is paired no more.
    NotPaired,
    /// The key it was signed with is taken no more.
    Key(KeyIs),
}

/// The key a phone's signature is checked by.
pub(crate) struct SigningKey {
    /// It, as its record has it.
    pub(crate) written: String,
    pub(crate) key: PhoneKey,
    /// Whether it is an approval key, which may have taken an old key's place.
    pub(crate) is_approval: bool,
}

/// **One phone's record** (ADR 0136 §8). Each key is in lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PhoneRecord {
    /// The id this host gave it, a ULID.
    pub(crate) device: String,
    /// The name it gave itself, on one line with nothing hidden in it.
    pub(crate) name: String,
    /// Its X25519 key, which its link's handshake proves.
    pub(crate) link_key: String,
    /// Its P-256 device key, which signs each link's handshake.
    pub(crate) device_key: String,
    /// What its actions are signed with.
    pub(crate) approves: HeldKey,
    /// The new key it gave, until the person's press.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) waiting: Option<NewKey>,
    /// What it gave of new keys.
    #[serde(default, skip_serializing_if = "Gave::nothing")]
    pub(crate) gave: Gave,
    pub(crate) paired_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_seen: Option<u64>,
}

impl PhoneRecord {
    /// Every key it holds, the one that waits too.
    fn keys(&self) -> impl Iterator<Item = &str> {
        [self.link_key.as_str(), &self.device_key]
            .into_iter()
            .chain(self.approves.key())
            .chain(self.waiting.as_ref().map(|new| new.key.as_str()))
    }

    fn holds(&self, key: &str) -> bool {
        self.keys().any(|one| one == key)
    }

    /// Whether any key of `other` is one of this phone's.
    fn shares_a_key_with(&self, other: &Self) -> bool {
        other.keys().any(|key| self.holds(key))
    }
}

#[derive(Serialize, Deserialize)]
struct Written {
    version: u32,
    phones: Vec<PhoneRecord>,
}

/// The version alone, which says how the rest is read.
#[derive(Deserialize)]
struct OfVersion {
    version: u32,
}

/// What [`BEFORE_APPROVAL_KEYS`] held.
#[derive(Deserialize)]
struct WrittenBefore {
    phones: Vec<RecordBefore>,
}

#[derive(Deserialize)]
struct RecordBefore {
    device: String,
    name: String,
    link_key: String,
    device_key: String,
    signing_key: String,
    paired_at: u64,
    #[serde(default)]
    last_seen: Option<u64>,
}

impl RecordBefore {
    /// This record as it is held from `now` on: its key is an old one.
    fn held_from(self, now: u64) -> PhoneRecord {
        PhoneRecord {
            device: self.device,
            name: self.name,
            link_key: self.link_key,
            device_key: self.device_key,
            approves: HeldKey::old(self.signing_key, now),
            waiting: None,
            gave: Gave::default(),
            paired_at: self.paired_at,
            last_seen: self.last_seen,
        }
    }
}

const fn unlock_shown(unlock: Unlock) -> PhoneUnlock {
    match unlock {
        Unlock::Face => PhoneUnlock::Face,
        Unlock::Touch => PhoneUnlock::Touch,
    }
}

/// What the key `written` is named by where no key is said.
fn name_of(written: &str) -> Option<String> {
    key(written).map(|key| signed::key_name(&key))
}

/// **What a link's handshake proved, and what its phone then signed** (ADR 0136 §3).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Proved<'a> {
    /// The X25519 public key the other end proved it holds.
    pub(crate) link_key: &'a [u8],
    /// The handshake's hash.
    pub(crate) hash: &'a [u8],
    /// The device key's signature over that hash ([`signed::link_bytes`]), in DER.
    pub(crate) signature: &'a [u8],
}

/// One link a phone holds.
struct Link {
    number: u64,
    device: String,
    /// Told once the link is to end.
    ends: watch::Sender<bool>,
}

struct State {
    /// The records, or why they cannot be read.
    records: Result<Vec<PhoneRecord>, String>,
    links: Vec<Link>,
    linked: u64,
    /// Set as the route lets nobody in: no link is admitted until it does again.
    closed: bool,
}

impl State {
    fn record(&self, device: &str) -> Option<&PhoneRecord> {
        let records = self.records.as_ref().ok()?;
        records.iter().find(|one| one.device == device)
    }

    /// Whether the phone `device` is paired, and the key `signed_by`, where one signed, is the one
    /// taken for it at `now`.
    fn held(&self, device: &str, signed_by: Option<&str>, now: u64) -> Result<(), NotHeld> {
        let record = self.record(device).ok_or(NotHeld::NotPaired)?;
        let Some(signed_by) = signed_by else {
            return Ok(());
        };
        match record.approves.taken(now) {
            Ok(key) if key == signed_by => Ok(()),
            Ok(_) => Err(NotHeld::Key(KeyIs::Retired)),
            Err(is) => Err(NotHeld::Key(is)),
        }
    }

    fn ends_links_of(&self, device: &str) {
        for link in self.links.iter().filter(|link| link.device == device) {
            link.ends.send_replace(true);
        }
    }
}

/// **The phones of this host**, and the one lock admission, each action and removal take. It is
/// taken before the host's own state where both are, never after.
pub(crate) struct Phones {
    /// This machine's purlis folder; none for a host kept in memory only (a test's).
    folder: Option<PathBuf>,
    /// This machine's device id, which every signature names.
    home: String,
    state: Mutex<State>,
    /// The refusals of each phone.
    refusals: Mutex<HashMap<String, Refusals>>,
    /// When the minute each phone looks at screens in began, and how many it has looked at.
    looks: Mutex<Paced>,
    /// The same, of the conversations it began to follow.
    follows: Mutex<Paced>,
    /// What every phone is shown, and its revisions.
    pub(crate) view: Mutex<view::View>,
}

/// One phone's refusals since `began`.
struct Refusals {
    began: Instant,
    written: u32,
    unwritten: u32,
}

/// **A phone's link, admitted**: it ends as this is dropped, and is told to end as the phone is
/// removed.
pub(crate) struct Linked {
    phones: Arc<Phones>,
    pub(crate) device: String,
    number: u64,
    ended: watch::Receiver<bool>,
}

impl Linked {
    /// Waits until this link is to end: its phone was removed, or the route was turned off.
    pub(crate) async fn ended(&self) {
        let mut ended = self.ended.clone();
        let _ = ended.wait_for(|ended| *ended).await;
    }
}

impl Drop for Linked {
    fn drop(&mut self) {
        self.phones
            .state()
            .links
            .retain(|link| link.number != self.number);
    }
}

impl Phones {
    /// The phones kept in `folder` for the machine whose device id is `home`, read at `now`.
    /// Records from before approval keys are written again at once, each with its key's last day,
    /// so a later start gives no day anew. Where that write fails they count as not read, and no
    /// phone is let in: a day that was not kept would start again with each start.
    pub(crate) fn kept_in(folder: &Path, home: &str, now: u64) -> Self {
        let (records, before) = match read(&folder.join(PHONES), now) {
            Ok(read) => (Ok(read.records), read.before_approval_keys),
            Err(why) => {
                crate::say(&format!(
                    "the paired phones could not be read ({why}), so no phone is let in"
                ));
                (Err(why), false)
            }
        };
        let phones = Self::with(Some(folder.to_path_buf()), home, records);
        if before {
            let mut state = phones.state();
            if let Ok(records) = &state.records
                && let Err(why) = phones.write(records)
            {
                crate::say(&format!(
                    "the last day of the paired phones' keys was not kept ({why}), so no phone is \
                     let in"
                ));
                state.records = Err(why);
            }
        }
        phones
    }

    /// Phones kept in memory only.
    #[cfg(test)]
    pub(crate) fn in_memory(home: &str) -> Self {
        Self::with(None, home, Ok(Vec::new()))
    }

    fn with(
        folder: Option<PathBuf>,
        home: &str,
        records: Result<Vec<PhoneRecord>, String>,
    ) -> Self {
        Self {
            folder,
            home: home.to_owned(),
            state: Mutex::new(State {
                records,
                links: Vec::new(),
                linked: 0,
                closed: false,
            }),
            refusals: Mutex::default(),
            looks: Mutex::default(),
            follows: Mutex::default(),
            view: Mutex::default(),
        }
    }

    /// This machine's device id.
    pub(crate) fn home(&self) -> &str {
        &self.home
    }

    /// The phones, as the person is shown them.
    pub(crate) fn now(&self) -> Result<PhonesNow, String> {
        let state = self.state();
        let mut links: HashMap<&str, usize> = HashMap::new();
        for link in &state.links {
            *links.entry(&link.device).or_default() += 1;
        }
        let phones = state
            .records
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .map(|one| PairedPhone {
                device: one.device.clone(),
                name: one.name.clone(),
                paired_at: one.paired_at,
                last_seen: one.last_seen,
                linked: links.contains_key(one.device.as_str()),
                approves: Some(match &one.approves {
                    HeldKey::ApprovalKey { unlock, .. } => PhoneApproves::ApprovalKey {
                        unlock: unlock_shown(*unlock),
                    },
                    HeldKey::OldKey { until, .. } => PhoneApproves::OldKey { until: *until },
                    HeldKey::PastItsDay { .. } | HeldKey::Nothing {} => PhoneApproves::Nothing,
                }),
                waiting_key: one.waiting.as_ref().and_then(|new| {
                    Some(WaitingKey {
                        key: name_of(&new.key)?,
                        unlock: unlock_shown(new.unlock),
                        given_at: new.given_at,
                    })
                }),
            })
            .collect();
        Ok(PhonesNow {
            phones,
            route: None,
            pairing: None,
        })
    }

    /// [`Self::pairs`] a phone that was none before.
    #[cfg(test)]
    pub(crate) fn add(&self, record: PhoneRecord) -> Result<(), String> {
        self.pairs(record, None).map(drop)
    }

    /// **Keeps the record of a phone just paired**, durably, or says why not with nothing kept:
    /// one whose device id or any key is in a record already, or one past [`MOST_PHONES`]. Where
    /// it `replaces` a phone, that one's record goes in the same write and its links end, and an
    /// old key has that one's last day where it was earlier. What it comes to is the phone it
    /// replaced, where that was still paired.
    pub(crate) fn pairs(
        &self,
        mut record: PhoneRecord,
        replaces: Option<&str>,
    ) -> Result<Option<String>, String> {
        let mut state = self.state();
        let mut records = state.records.clone()?;
        let before = records.len();
        if let HeldKey::OldKey { until, .. } = &mut record.approves
            && let Some(
                HeldKey::OldKey { until: earlier, .. } | HeldKey::PastItsDay { until: earlier },
            ) = records
                .iter()
                .find(|one| Some(one.device.as_str()) == replaces)
                .map(|one| &one.approves)
        {
            *until = (*until).min(*earlier);
        }
        records.retain(|one| Some(one.device.as_str()) != replaces);
        let replaced = replaces.filter(|_| records.len() < before);
        if records
            .iter()
            .any(|one| one.device == record.device || one.shares_a_key_with(&record))
        {
            return Err("this phone is paired already".to_owned());
        }
        if records.len() >= MOST_PHONES {
            return Err(format!(
                "{MOST_PHONES} phones are paired, which is the most. Remove one first"
            ));
        }
        records.push(record);
        self.write(&records)?;
        state.records = Ok(records);
        if let Some(replaced) = replaced {
            state.ends_links_of(replaced);
        }
        Ok(replaced.map(str::to_owned))
    }

    /// **Takes the phone `device` out**: its record off the disk first, then each of its links
    /// ended. Whether there was one; or why its record could not be deleted, with nothing done.
    pub(crate) fn remove(&self, device: &str) -> Result<bool, String> {
        self.takes_out(&mut self.state(), device)
    }

    /// [`Self::remove`], as the phone itself asked in an action the key `signed_by` signed, while
    /// that key is taken.
    pub(crate) fn remove_itself(
        &self,
        device: &str,
        signed_by: Option<&str>,
        now: u64,
    ) -> Result<Result<bool, String>, NotHeld> {
        let mut state = self.state();
        state.held(device, signed_by, now)?;
        Ok(self.takes_out(&mut state, device))
    }

    fn takes_out(&self, state: &mut State, device: &str) -> Result<bool, String> {
        let mut records = state.records.clone()?;
        let before = records.len();
        records.retain(|one| one.device != device);
        if records.len() == before {
            return Ok(false);
        }
        self.write(&records)?;
        state.records = Ok(records);
        state.ends_links_of(device);
        Ok(true)
    }

    /// Changes the record of `device` by `change` and writes it, durably, before anyone reads it
    /// changed. Whether `change` changed it; or why it could not be written, with nothing changed.
    fn changes(
        &self,
        state: &mut State,
        device: &str,
        change: impl FnOnce(&mut PhoneRecord) -> bool,
    ) -> Result<bool, String> {
        let mut records = state.records.clone()?;
        let changed = records
            .iter_mut()
            .find(|one| one.device == device)
            .is_some_and(change);
        if changed {
            self.write(&records)?;
            state.records = Ok(records);
        }
        Ok(changed)
    }

    /// **Holds `new` as the key the phone `device` waits with** (ADR 0136 as amended 2026-12-26,
    /// §4), in place of one that waited before, as the phone asked at `now` in an action the key
    /// `signed_by` signed, while that key is taken. It is durable, and signs nothing. Refused where
    /// any record holds the key already, waiting or not, and past [`MOST_NEW_KEYS`] in an hour. One
    /// the phone gave before waits from when it first did.
    pub(crate) fn waits_with(
        &self,
        device: &str,
        signed_by: Option<&str>,
        now: u64,
        new: &PhoneKey,
        unlock: Unlock,
    ) -> Result<Result<(), String>, NotHeld> {
        let key = hex(&new.written());
        let mut state = self.state();
        state.held(device, signed_by, now)?;
        let in_use = state
            .records
            .as_ref()
            .is_ok_and(|all| all.iter().any(|one| one.holds(&key)));
        if in_use {
            return Ok(Err("this key is in use already".to_owned()));
        }
        let mut refused = None;
        let held = self.changes(&mut state, device, |one| {
            let given_at = match one.gave.one_more(signed::key_name(new), now) {
                Ok(given_at) => given_at,
                Err(why) => {
                    refused = Some(why);
                    return false;
                }
            };
            one.waiting = Some(NewKey {
                key,
                unlock,
                given_at,
            });
            true
        });
        Ok(match (held, refused) {
            (Err(why), _) => Err(why),
            (Ok(_), Some(why)) => Err(why.to_owned()),
            (Ok(_), None) => Ok(()),
        })
    }

    /// **The person's press on the key named `name` that the phone `device` waits with**: where
    /// `use_it`, it takes the old key's place in one write, and otherwise it is dropped and the old
    /// key stands. Whether that phone still waited with that key at `now`.
    pub(crate) fn settles(
        &self,
        device: &str,
        name: &str,
        use_it: bool,
        now: u64,
    ) -> Result<bool, String> {
        self.changes(&mut self.state(), device, |one| {
            let Some(new) = one
                .waiting
                .take_if(|new| new.waits(now) && name_of(&new.key).as_deref() == Some(name))
            else {
                return false;
            };
            if use_it {
                one.approves = HeldKey::ApprovalKey {
                    key: new.key,
                    unlock: new.unlock,
                };
            }
            true
        })
    }

    /// **Forgets the key named `name` of the phone `device`**, which says that it is gone: the one
    /// that waits, or the approval key, and never another. An old key ends by its last day or by
    /// the press alone, since nothing signs this word. Whether it held it.
    pub(crate) fn forgets_a_key(&self, device: &str, name: &str) -> Result<bool, String> {
        self.changes(&mut self.state(), device, |one| {
            let is_named = |key: &str| name_of(key).as_deref() == Some(name);
            if one.waiting.take_if(|new| is_named(&new.key)).is_some() {
                return true;
            }
            let held = matches!(&one.approves, HeldKey::ApprovalKey { key, .. } if is_named(key));
            if held {
                one.approves = HeldKey::Nothing {};
            }
            held
        })
    }

    /// Whether a phone holds an old key past its last day, or a new one that waited too long.
    pub(crate) fn any_ran_out(&self, now: u64) -> bool {
        self.state().records.as_ref().is_ok_and(|all| {
            all.iter().any(|one| {
                matches!(one.approves, HeldKey::OldKey { until, .. } if until <= now)
                    || one.waiting.as_ref().is_some_and(|new| !new.waits(now))
            })
        })
    }

    /// **Deletes each old key past its last day and each new one that waited too long**, and says
    /// whose. None of them was taken from that moment on already. One the disk still holds, as it
    /// could not be written, is said, and is deleted with the next write.
    pub(crate) fn ends_what_ran_out(&self, now: u64) -> Vec<RanOut> {
        let mut state = self.state();
        let Ok(records) = state.records.as_mut() else {
            return Vec::new();
        };
        let mut ended = Vec::new();
        for one in records.iter_mut() {
            if let HeldKey::OldKey { until, .. } = one.approves
                && until <= now
            {
                one.approves = HeldKey::PastItsDay { until };
                ended.push(RanOut::OldKey(one.device.clone()));
            }
            if one.waiting.take_if(|new| !new.waits(now)).is_some() {
                ended.push(RanOut::Wait(one.device.clone()));
            }
        }
        if ended.is_empty() {
            return ended;
        }
        let records = records.clone();
        if let Err(why) = self.write(&records) {
            crate::say(&format!(
                "a phone's key that ran out was not deleted ({why})"
            ));
        }
        ended
    }

    /// What the phone `device` approves with at `now`, as it is shown it.
    pub(crate) fn approves(&self, device: &str, now: u64) -> Option<Approves> {
        let state = self.state();
        let record = state.record(device)?;
        let with = match (&record.approves, record.approves.taken(now)) {
            (HeldKey::OldKey { until, .. }, Ok(_)) => ApprovesWith::OldKey { until: *until },
            (_, Ok(key)) => ApprovesWith::ApprovalKey { key: name_of(key)? },
            (_, Err(_)) => ApprovesWith::Nothing {},
        };
        Some(Approves {
            with,
            waiting: record
                .waiting
                .as_ref()
                .filter(|new| new.waits(now))
                .and_then(|new| name_of(&new.key)),
        })
    }

    /// **Admits a link whose handshake proved `proved`**, where a phone record holds its link key
    /// and the signature is that phone's device key's over the hash. None for any other, and for a
    /// record removed since the handshake began.
    pub(crate) fn admit(self: &Arc<Self>, proved: &Proved<'_>, now: u64) -> Option<Linked> {
        let link_key = hex(proved.link_key);
        let mut state = self.state();
        if state.closed {
            return None;
        }
        let record = state
            .records
            .as_mut()
            .ok()?
            .iter_mut()
            .find(|one| one.link_key == link_key)?;
        if !key(&record.device_key)?.signed(&signed::link_bytes(proved.hash), proved.signature) {
            return None;
        }
        record.last_seen = Some(now);
        let device = record.device.clone();
        let mut held = state.links.iter().filter(|link| link.device == device);
        if held.clone().count() >= MOST_LINKS
            && let Some(oldest) = held.next()
        {
            oldest.ends.send_replace(true);
        }
        state.linked += 1;
        let number = state.linked;
        let (ends, ended) = watch::channel(false);
        state.links.push(Link {
            number,
            device: device.clone(),
            ends,
        });
        Some(Linked {
            phones: Arc::clone(self),
            device,
            number,
            ended,
        })
    }

    /// Whether a phone record holds the link key `key`.
    pub(crate) fn knows(&self, key: &PublicKey) -> bool {
        let key = hex(key.as_bytes());
        self.state()
            .records
            .as_ref()
            .is_ok_and(|all| all.iter().any(|one| one.link_key == key))
    }

    /// Whether a paired phone has a key of `record`'s; also where the records cannot be read.
    pub(crate) fn holds_a_key_of(&self, record: &PhoneRecord) -> bool {
        self.state().records.as_ref().map_or(true, |all| {
            all.iter().any(|one| one.shares_a_key_with(record))
        })
    }

    /// Whether `signature`, in DER, is over `bytes` by the device key of the phone `device`: what a
    /// phone that pairs again proves it was. One this host holds no more has nothing to replace,
    /// so any is taken for it.
    pub(crate) fn was(&self, device: &str, bytes: &[u8], signature: &[u8]) -> bool {
        self.state()
            .record(device)
            .is_none_or(|one| key(&one.device_key).is_some_and(|key| key.signed(bytes, signature)))
    }

    /// Whether any phone is paired.
    pub(crate) fn any(&self) -> bool {
        self.state()
            .records
            .as_ref()
            .is_ok_and(|all| !all.is_empty())
    }

    /// This machine's purlis folder, where its phones are kept.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The route listens: paired phones are let in.
    pub(crate) fn lets_in(&self) {
        self.state().closed = false;
    }

    /// **The route listens no more**: every phone's link ends, and none is admitted until it
    /// listens again, so a handshake begun before this ends with nothing.
    pub(crate) fn end_every_link(&self) {
        let mut state = self.state();
        state.closed = true;
        for link in &state.links {
            link.ends.send_replace(true);
        }
    }

    /// Writes when each phone was last linked: called off the runtime as a link begins and ends.
    /// What cannot be written is said, and the next link tries again.
    pub(crate) fn keep_last_seen(&self, device: &str, now: u64) {
        let mut state = self.state();
        let Ok(records) = state.records.as_mut() else {
            return;
        };
        let Some(record) = records.iter_mut().find(|one| one.device == device) else {
            return;
        };
        record.last_seen = Some(now);
        let records = records.clone();
        if let Err(why) = self.write(&records) {
            crate::say(&format!(
                "when a phone was last linked was not kept ({why})"
            ));
        }
    }

    /// The key the signatures of the phone `device` are taken by at `now`, or why there is none.
    pub(crate) fn signing_key(&self, device: &str, now: u64) -> Result<SigningKey, NotHeld> {
        let state = self.state();
        let record = state.record(device).ok_or(NotHeld::NotPaired)?;
        let written = record.approves.taken(now).map_err(NotHeld::Key)?;
        Ok(SigningKey {
            key: key(written).ok_or(NotHeld::Key(KeyIs::Missing))?,
            written: written.to_owned(),
            is_approval: matches!(record.approves, HeldKey::ApprovalKey { .. }),
        })
    }

    /// **Does `work` while the phone `device` is paired**, under the lock removal takes: none of
    /// it, where the phone is paired no more.
    pub(crate) fn while_paired<T>(&self, device: &str, work: impl FnOnce() -> T) -> Option<T> {
        self.while_held(device, None, 0, work).ok()
    }

    /// **Does `work` while the phone `device` is paired and the key `signed_by` is still the one
    /// taken for it**, under the lock that removal, the press and a key's end take. Where nothing
    /// signed, the pairing alone is read.
    pub(crate) fn while_held<T>(
        &self,
        device: &str,
        signed_by: Option<&str>,
        now: u64,
        work: impl FnOnce() -> T,
    ) -> Result<T, NotHeld> {
        let state = self.state();
        state.held(device, signed_by, now)?;
        Ok(work())
    }

    /// **Whether one more refusal of `device` is written in the event log**, so no phone fills it:
    /// with how many before it were not, or none past [`MOST_REFUSALS`] of one minute.
    pub(crate) fn writes_a_refusal(&self, device: &str) -> Option<u32> {
        let now = Instant::now();
        let mut refusals = self.refusals.lock().unwrap_or_else(PoisonError::into_inner);
        let one = refusals.entry(device.to_owned()).or_insert(Refusals {
            began: now,
            written: 0,
            unwritten: 0,
        });
        if now.duration_since(one.began) >= REFUSALS_EVERY {
            (one.began, one.written) = (now, 0);
        }
        if one.written >= MOST_REFUSALS {
            one.unwritten = one.unwritten.saturating_add(1);
            return None;
        }
        one.written += 1;
        Some(std::mem::take(&mut one.unwritten))
    }

    /// **Whether the phone `device` may look at one more screen now**, which it then has: no more
    /// than [`MOST_LOOKS`] in a minute, whatever links it asks on.
    pub(crate) fn may_look(&self, device: &str) -> bool {
        may_once_more(&self.looks, device, MOST_LOOKS, LOOKS_EVERY)
    }

    /// **Whether the phone `device` may begin to follow one more conversation now**, which it then
    /// has: no more than [`MOST_FOLLOWS`] in a minute, whatever links it asks on.
    pub(crate) fn may_follow(&self, device: &str) -> bool {
        may_once_more(&self.follows, device, MOST_FOLLOWS, LOOKS_EVERY)
    }

    fn write(&self, phones: &[PhoneRecord]) -> Result<(), String> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let written = Written {
            version: VERSION,
            phones: phones.to_vec(),
        };
        let mut said = serde_json::to_vec_pretty(&written).map_err(|why| why.to_string())?;
        said.push(b'\n');
        purlis_same_user::PrivateDirectory::open(folder)
            .and_then(|folder| folder.replace_file(PHONES, &said))
            .map_err(|why| {
                format!(
                    "{} could not be written: {why}",
                    folder.join(PHONES).display()
                )
            })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The names of the phones paired on the machine whose purlis folder is `folder`, for what keeps
/// its host running as a login item. None where there are none, or none that can be read.
pub fn names_kept_in(folder: &Path) -> Vec<String> {
    // The names alone: no day of a key is read here, and nothing is written.
    read(&folder.join(PHONES), 0).map_or_else(
        |_| Vec::new(),
        |all| all.records.into_iter().map(|one| one.name).collect(),
    )
}

/// The records of a file, and whether it is one from before approval keys.
#[derive(Default)]
struct Read {
    records: Vec<PhoneRecord>,
    before_approval_keys: bool,
}

/// The records at `path`, read at `now`: none where there is no file, and an error for one no
/// purlis this host knows wrote whole.
fn read(path: &Path, now: u64) -> Result<Read, String> {
    let said = match purlis_same_user::read_private_file_at_most(path, READ_AT_MOST) {
        Ok(said) => said,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Read::default()),
        Err(why) => return Err(format!("{}: {why}", path.display())),
    };
    let not_ours = || format!("{} is not as purlis writes it", path.display());
    let OfVersion { version } = serde_json::from_str(&said).map_err(|_| not_ours())?;
    match version {
        VERSION => {
            let written: Written = serde_json::from_str(&said).map_err(|_| not_ours())?;
            Ok(Read {
                records: written.phones,
                before_approval_keys: false,
            })
        }
        BEFORE_APPROVAL_KEYS => {
            let written: WrittenBefore = serde_json::from_str(&said).map_err(|_| not_ours())?;
            Ok(Read {
                records: written
                    .phones
                    .into_iter()
                    .map(|one| one.held_from(now))
                    .collect(),
                before_approval_keys: true,
            })
        }
        _ => Err(not_ours()),
    }
}

fn key(written: &str) -> Option<PhoneKey> {
    PhoneKey::read(&from_hex(written)?)
}

/// The bytes `said` is in lowercase hex.
pub(crate) fn from_hex(said: &str) -> Option<Vec<u8>> {
    let digit = |one: u8| match one {
        b'0'..=b'9' => Some(one - b'0'),
        b'a'..=b'f' => Some(one - b'a' + 10),
        _ => None,
    };
    let (pairs, []) = said.as_bytes().as_chunks::<2>() else {
        return None;
    };
    pairs
        .iter()
        .map(|[high, low]| Some((digit(*high)? << 4) | digit(*low)?))
        .collect()
}

#[cfg(test)]
mod tests;
