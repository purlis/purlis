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
use purlis_session_protocol::hostlink::PublicKey;
use purlis_session_protocol::phones::{PairedPhone, PhonesNow};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::asks::answers::hex;

/// The phone records' file in this machine's purlis folder.
pub const PHONES: &str = "phones.json";

/// The version of [`PHONES`] this host writes, and the only one it reads.
const VERSION: u32 = 1;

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

/// The most screens one phone looks at in each [`LOOKS_EVERY`], over all its links: each watch of a
/// screen and each page of history. Far above what a person opens: each asks a window for a view
/// of a terminal.
pub(crate) const MOST_LOOKS: u32 = 30;

/// When each phone's minute began, and how many it has had in it, by its device id.
type Paced = HashMap<String, (Instant, u32)>;

/// Whether `device` has had fewer than `most` in this minute, and one more now where it has.
fn may_once_more(paced: &Mutex<Paced>, device: &str, most: u32) -> bool {
    let now = Instant::now();
    let mut paced = paced.lock().unwrap_or_else(PoisonError::into_inner);
    paced.retain(|_, (began, _)| now.duration_since(*began) < LOOKS_EVERY);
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
    /// Its P-256 signing key, which signs only after the phone's unlock.
    pub(crate) signing_key: String,
    pub(crate) paired_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_seen: Option<u64>,
}

impl PhoneRecord {
    fn keys(&self) -> [&str; 3] {
        [&self.link_key, &self.device_key, &self.signing_key]
    }

    /// Whether any key of `other` is one of this phone's.
    fn shares_a_key_with(&self, other: &Self) -> bool {
        self.keys().iter().any(|key| other.keys().contains(key))
    }
}

#[derive(Serialize, Deserialize)]
struct Written {
    version: u32,
    phones: Vec<PhoneRecord>,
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
    /// The phones kept in `folder` for the machine whose device id is `home`.
    pub(crate) fn kept_in(folder: &Path, home: &str) -> Self {
        let records = read(&folder.join(PHONES));
        if let Err(why) = &records {
            crate::say(&format!(
                "the paired phones could not be read ({why}), so no phone is let in"
            ));
        }
        Self::with(Some(folder.to_path_buf()), home, records)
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
            })
            .collect();
        Ok(PhonesNow {
            phones,
            route: None,
            pairing: None,
        })
    }

    /// **Keeps the record of a phone just paired**, durably, or says why not with nothing kept:
    /// one whose device id or any key is in a record already, or one past [`MOST_PHONES`].
    pub(crate) fn add(&self, record: PhoneRecord) -> Result<(), String> {
        let mut state = self.state();
        let mut records = state.records.clone()?;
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
        Ok(())
    }

    /// **Takes the phone `device` out**: its record off the disk first, then each of its links
    /// ended. Whether there was one; or why its record could not be deleted, with nothing done.
    pub(crate) fn remove(&self, device: &str) -> Result<bool, String> {
        let mut state = self.state();
        let mut records = state.records.clone()?;
        let before = records.len();
        records.retain(|one| one.device != device);
        if records.len() == before {
            return Ok(false);
        }
        self.write(&records)?;
        state.records = Ok(records);
        for link in state.links.iter().filter(|link| link.device == device) {
            link.ends.send_replace(true);
        }
        Ok(true)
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

    /// The signing key of the phone `device`, while it is paired.
    pub(crate) fn signing_key(&self, device: &str) -> Option<PhoneKey> {
        let state = self.state();
        let record = state
            .records
            .as_ref()
            .ok()?
            .iter()
            .find(|one| one.device == device)?;
        key(&record.signing_key)
    }

    /// **Does `work` while the phone `device` is paired**, under the lock removal takes: none of
    /// it, where the phone is paired no more.
    pub(crate) fn while_paired<T>(&self, device: &str, work: impl FnOnce() -> T) -> Option<T> {
        let state = self.state();
        let paired = state
            .records
            .as_ref()
            .is_ok_and(|all| all.iter().any(|one| one.device == device));
        paired.then(work)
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
        may_once_more(&self.looks, device, MOST_LOOKS)
    }

    /// **Whether the phone `device` may begin to follow one more conversation now**, which it then
    /// has: no more than [`MOST_FOLLOWS`] in a minute, whatever links it asks on.
    pub(crate) fn may_follow(&self, device: &str) -> bool {
        may_once_more(&self.follows, device, MOST_FOLLOWS)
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
    read(&folder.join(PHONES)).map_or_else(
        |_| Vec::new(),
        |all| all.into_iter().map(|one| one.name).collect(),
    )
}

/// The records at `path`: none where there is no file, and an error for one this host did not
/// write whole.
fn read(path: &Path) -> Result<Vec<PhoneRecord>, String> {
    let said = match purlis_same_user::read_private_file_at_most(path, READ_AT_MOST) {
        Ok(said) => said,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(format!("{}: {why}", path.display())),
    };
    let not_ours = || format!("{} is not as purlis writes it", path.display());
    let written: Written = serde_json::from_str(&said).map_err(|_| not_ours())?;
    if written.version != VERSION {
        return Err(not_ours());
    }
    Ok(written.phones)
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
