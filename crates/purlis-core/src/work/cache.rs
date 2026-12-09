// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge item cache (FW-7, FI7): what each forge repo's items said when they were last
//! read, kept in purlis's data home so the Work view reads them offline and never from the
//! plane.
//!
//! One file per repo (a GitHub repo, a GitLab project, or a GitLab group for its epics), named
//! by the SHA-256 of its [`Place`], so no name a forge gives reaches a path:
//! `<data>/item-cache/<hash>.json` ([`root`]). Each holds the fields the Work view draws and
//! nothing more: no body, no comment. See `docs/plane-format.md`, `item-cache/<hash>.json`.
//!
//! - **An upsert per page** ([`ItemCache::upsert`]): a later page replaces the items it names,
//!   by key, and keeps every other one, so a poll that asks only for what changed since the
//!   repo's cursor never loses the rest. An answer older than the one held, by `updated_at`,
//!   is not taken.
//! - **A cursor per repo**: what the next poll asks from (the forge's "changed since"
//!   timestamp, or its own cursor), written with the page that reached it, so it survives a
//!   reopen. A page with no cursor keeps the one held.
//! - **Whole or not at all**: each write is a temp file renamed over the old one
//!   ([`crate::rewrite::replace`]).
//! - **Bounded**: at most [`MOST_ITEMS`] items a repo. Past it, the closed items changed
//!   longest ago go first, then the open ones. A file past [`MOST_BYTES`], of another version,
//!   of another place, or that is a link reads as empty: it is rebuilt by the next fill.
//!
//! One writer, the app's fill (W3a); a read is a snapshot ([`Held`]) the [`Tracker`] trait
//! answers from, as `Tracker::item` asks.

use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Kind, Milestone, State, Tracker, TrackerKey, WorkItem};

/// The folder of [`root`], in a data home.
pub const DIR: &str = "item-cache";

/// The version of the file this cache writes and reads.
const V: u32 = 1;

/// The most items a repo's file keeps: the first fill's bound (open items and those closed in
/// the last 90 days, at most 5 pages of 100 a poll) many times over.
pub const MOST_ITEMS: usize = 5_000;

/// The most of a file read: [`MOST_ITEMS`] items of some 3 KiB each.
pub const MOST_BYTES: usize = 16 * 1024 * 1024;

/// **Where the item cache is kept on `machine`**: `item-cache` in purlis's data home, beside
/// the forge repos' object caches ([`crate::forgewire::object_cache_root`]).
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **A repo whose items are cached**: the tracker, the host and the path every key of its
/// items begins with, `github:github.com/acme/api`. A GitLab group's epics are a place of
/// their own, `gitlab:gitlab.com/acme`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Place(String);

impl Place {
    /// The place `key`'s item lives in; `None` for a key that is no forge's (a todo, an
    /// extension's).
    pub fn of(key: &TrackerKey) -> Option<Place> {
        key.host()?;
        let (place, _number) = key.as_str().rsplit_once(['#', '&'])?;
        Some(Place(place.to_string()))
    }

    /// A GitHub repo, `path` as `owner/repo`.
    pub fn github(host: &str, path: &str) -> Result<Place, String> {
        Self::of_valid(&TrackerKey::github(host, path, 1)?)
    }

    /// A GitLab project, `path` as its full namespace path.
    pub fn gitlab(host: &str, path: &str) -> Result<Place, String> {
        Self::of_valid(&TrackerKey::gitlab_issue(host, path, 1)?)
    }

    /// A GitLab group, for its epics.
    pub fn gitlab_group(host: &str, group: &str) -> Result<Place, String> {
        Self::of_valid(&TrackerKey::gitlab_epic(host, group, 1)?)
    }

    fn of_valid(key: &TrackerKey) -> Result<Place, String> {
        Place::of(key).ok_or_else(|| format!("{key} names no forge repo"))
    }

    /// The place as its items' keys begin.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// **One item as the cache holds it**: the fields the Work view draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cached {
    #[serde(with = "key_text")]
    pub key: TrackerKey,
    pub title: String,
    #[serde(with = "state_word")]
    pub state: State,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub milestone: Option<CachedMilestone>,
    #[serde(default)]
    pub assignees: Vec<String>,
    /// When the forge last changed it, as it says.
    pub updated_at: Timestamp,
    /// Its page on the forge.
    pub url: String,
}

/// An item's milestone, as the cache holds it: its title and due day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedMilestone {
    pub title: String,
    #[serde(default)]
    pub due: Option<jiff::civil::Date>,
}

impl Cached {
    /// `item` as the cache holds it, last changed at `updated_at`: what a forge's listing
    /// answers ([`crate::forge::WorkItems::list`]).
    pub fn of(item: WorkItem, updated_at: Timestamp) -> Cached {
        Cached {
            key: item.key,
            title: item.title,
            state: item.state,
            labels: item.labels,
            milestone: item.milestone.map(|m| CachedMilestone {
                title: m.title,
                due: m.due,
            }),
            assignees: item.assignees,
            updated_at,
            url: item.url,
        }
    }

    /// The item in the neutral model. An epic's key is GitLab's `&`; any other is an issue.
    pub fn work_item(&self) -> WorkItem {
        let kind = if self.key.locator().contains('&') {
            Kind::Epic
        } else {
            Kind::Issue
        };
        let mut item = WorkItem::new(self.key.clone(), kind, self.title.clone());
        item.url.clone_from(&self.url);
        item.state = self.state;
        item.labels.clone_from(&self.labels);
        item.assignees.clone_from(&self.assignees);
        item.milestone = self.milestone.as_ref().map(|m| Milestone {
            forge_ref: None,
            title: m.title.clone(),
            due: m.due,
        });
        item
    }
}

/// The file, as written.
#[derive(Debug, Serialize, Deserialize)]
struct File {
    v: u32,
    place: Place,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    items: Vec<Cached>,
}

/// **What the cache holds for one repo**, read once: its items by key and its cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    items: Vec<Cached>,
    cursor: Option<String>,
}

impl Held {
    /// The repo's items, by key.
    pub fn items(&self) -> &[Cached] {
        &self.items
    }

    /// What the next poll asks from; `None` before the first fill.
    pub fn cursor(&self) -> Option<&str> {
        self.cursor.as_deref()
    }
}

impl Tracker for Held {
    fn item(&self, key: &TrackerKey) -> Option<WorkItem> {
        self.items
            .iter()
            .find(|cached| &cached.key == key)
            .map(Cached::work_item)
    }
}

/// One change of a file at a time in this process: each upsert reads, changes and writes.
static WRITING: Mutex<()> = Mutex::new(());

/// **The item cache in `dir`**: nothing is made on disk until the first upsert.
#[derive(Debug, Clone)]
pub struct ItemCache {
    dir: PathBuf,
    most: usize,
}

impl ItemCache {
    /// The cache in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> ItemCache {
        ItemCache {
            dir: dir.into(),
            most: MOST_ITEMS,
        }
    }

    /// The same cache with a bound of the caller's own in place of [`MOST_ITEMS`]: for a test.
    pub fn holding_at_most(self, most: usize) -> ItemCache {
        ItemCache { most, ..self }
    }

    /// The file `place`'s items are kept in.
    pub fn file_of(&self, place: &Place) -> PathBuf {
        let name: String = Sha256::digest(place.as_str().as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.dir.join(format!("{name}.json"))
    }

    /// **What the cache holds for `place`**: empty for a repo never filled, and for a file
    /// that is not the one this cache writes. An error only where the file is there and
    /// cannot be read.
    pub fn read(&self, place: &Place) -> io::Result<Held> {
        let file = self.file_of(place);
        let bytes = match crate::contain::read_no_link(&self.dir, &file) {
            Ok(bytes) => bytes,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Held::default()),
            Err(why) if why.kind() == io::ErrorKind::PermissionDenied => {
                // A link where the file should be: not ours.
                return Ok(Held::default());
            }
            Err(why) => return Err(why),
        };
        if bytes.len() > MOST_BYTES {
            return Ok(Held::default());
        }
        let held = match serde_json::from_slice::<File>(&bytes) {
            Ok(file) if file.v == V && &file.place == place => Held {
                items: file
                    .items
                    .into_iter()
                    .filter(|item| Place::of(&item.key).as_ref() == Some(place))
                    .collect(),
                cursor: file.cursor,
            },
            _ => Held::default(),
        };
        Ok(held)
    }

    /// **Takes one page of `place`'s items**: each replaces the item held under its key unless
    /// the one held changed later, every other item is kept, and `cursor`, when given, becomes
    /// the repo's. Refused, with nothing written, when an item is not `place`'s.
    pub fn upsert(&self, place: &Place, page: &[Cached], cursor: Option<&str>) -> io::Result<()> {
        if let Some(stray) = page
            .iter()
            .find(|item| Place::of(&item.key).as_ref() != Some(place))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not an item of {}", stray.key, place.as_str()),
            ));
        }
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let Held {
            mut items,
            cursor: held_cursor,
        } = self.read(place)?;
        for incoming in page {
            match items.binary_search_by(|held| held.key.cmp(&incoming.key)) {
                Ok(at) if items[at].updated_at > incoming.updated_at => {}
                Ok(at) => items[at] = incoming.clone(),
                Err(at) => items.insert(at, incoming.clone()),
            }
        }
        self.bound(&mut items);
        let file = File {
            v: V,
            place: place.clone(),
            cursor: cursor.map(str::to_string).or(held_cursor),
            items,
        };
        self.write(place, &file)
    }

    /// Leaves out what is past the bound: the closed items changed longest ago, then the open
    /// ones. What stays stays in key order.
    fn bound(&self, items: &mut Vec<Cached>) {
        if items.len() <= self.most {
            return;
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        // Kept first: open before closed, then the latest change first.
        order.sort_by(|&a, &b| {
            let rank = |item: &Cached| {
                (
                    item.state == State::Closed,
                    std::cmp::Reverse(item.updated_at),
                )
            };
            rank(&items[a]).cmp(&rank(&items[b]))
        });
        let mut keep = vec![false; items.len()];
        for &at in order.iter().take(self.most) {
            keep[at] = true;
        }
        let mut at = 0;
        items.retain(|_| {
            let kept = keep[at];
            at += 1;
            kept
        });
    }

    fn write(&self, place: &Place, file: &File) -> io::Result<()> {
        let bytes = serde_json::to_vec(file).map_err(io::Error::other)?;
        if bytes.len() > MOST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}'s items would pass the cache's size", place.as_str()),
            ));
        }
        crate::rewrite::create_dir_all(&self.dir)?;
        crate::rewrite::replace(
            &self.dir,
            &self.file_of(place),
            &bytes,
            crate::rewrite::Mode::Private,
        )
    }
}

/// A key as its text, read back through [`TrackerKey::parse`].
mod key_text {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    use crate::work::TrackerKey;

    pub fn serialize<S: Serializer>(key: &TrackerKey, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(key.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<TrackerKey, D::Error> {
        TrackerKey::parse(&String::deserialize(from)?).map_err(D::Error::custom)
    }
}

/// `open` or `closed`, as the file spells a [`State`].
mod state_word {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::work::State;

    pub fn serialize<S: Serializer>(state: &State, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(match state {
            State::Open => "open",
            State::Closed => "closed",
        })
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<State, D::Error> {
        Ok(State::of_forge(&String::deserialize(from)?))
    }
}

#[cfg(test)]
mod tests;
