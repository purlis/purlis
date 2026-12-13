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
//! - **When the forge last answered for it** ([`Held::read_at`]): the time of the last page the
//!   fill took, so a reader offline, or whose forge refuses, still has every item and can say how
//!   old they are. A read of the cache never asks the forge, so it never fails for want of one.
//! - **The person's rights on the repo** ([`Rights`]), as the fill's repo read answered them,
//!   so the Work view hides what the person may not do there (#738), **who can read the
//!   repo**, as the same read said ([`Held::visibility`]: a display hint, never a gate), and
//!   **how many rows the
//!   forge listed that are no item purlis can key** ([`Held::skipped`]), which `purlis doctor`
//!   names.
//! - **Each milestone's own counts, as the forge's milestone list said** ([`Held::milestones`],
//!   #9510): how many of its items are open and closed on the forge, so a long-running
//!   milestone's progress is the forge's, not only that of the items purlis holds.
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
use crate::forge::backend::{About, Milestones, Visibility};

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

/// **What the person may do on a repo**, as the forge's own read of the repo says
/// ([`crate::forge::backend::About`]): `None` where it does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rights {
    /// Push to it: GitHub's `permissions.push`, GitLab's Developer and above.
    #[serde(default)]
    pub push: Option<bool>,
    /// Triage its issues (labels, assignees, milestones, close and reopen): GitHub's
    /// `permissions.triage`, GitLab's Reporter and above.
    #[serde(default)]
    pub triage: Option<bool>,
}

impl Rights {
    /// The rights a forge's read of the repo answered.
    pub fn of(about: &crate::forge::backend::About) -> Rights {
        Rights {
            push: about.can_push,
            triage: about.can_triage,
        }
    }
}

/// **A milestone's own counts**, as the forge's milestone list said (#9510): how many of its
/// items are open and closed on the forge, those purlis does not hold included. GitHub counts
/// its pull requests among them; GitLab its issues alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestoneCount {
    pub title: String,
    pub open: u64,
    pub closed: u64,
}

/// The file, as written.
#[derive(Debug, Serialize, Deserialize)]
struct File {
    v: u32,
    place: Place,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rights: Option<Rights>,
    /// The forge's word for who can read the repo (`public`, `internal`, `private`); absent
    /// before the first read, and in files written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    visibility: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    skipped: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read_at: Option<Timestamp>,
    /// Each milestone's counts, as the forge's last milestone read said; absent before one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    milestones: Vec<MilestoneCount>,
    #[serde(default)]
    items: Vec<Cached>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// **What the cache holds for one repo**, read once: its items by key, its cursor, the person's
/// rights on it, who can read it and how many rows it left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    items: Vec<Cached>,
    cursor: Option<String>,
    rights: Option<Rights>,
    visibility: Option<Visibility>,
    skipped: u64,
    read_at: Option<Timestamp>,
    milestones: Vec<MilestoneCount>,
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

    /// The person's rights on the repo, as its last read answered; `None` before one.
    pub fn rights(&self) -> Option<Rights> {
        self.rights
    }

    /// **Who can read the repo**, as the fill's last read of it answered, once per run; `None`
    /// before one, and for a word purlis does not know.
    ///
    /// **A display hint, never a gate.** It may be a run old, so nothing decides with it
    /// whether text may be written to the forge: `None` and [`Visibility::Private`] are never
    /// read as safe to write (W12, W14 or anyone), and W9's refusal asks the forge live.
    pub fn visibility(&self) -> Option<Visibility> {
        self.visibility
    }

    /// How many rows the forge listed, in every fill so far, that are no item purlis can key,
    /// and were left out (`ItemPage::skipped`).
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    /// **When the forge last answered for the repo**: the time of the last page the fill took;
    /// `None` before the first. What the Work view says its items are as of, offline included.
    pub fn read_at(&self) -> Option<Timestamp> {
        self.read_at
    }

    /// **Each milestone's own counts**, as the fill's last read of the repo's milestones said,
    /// in the forge's order; empty before one (#9510). A milestone the read did not list (past
    /// its pages), or listed with no counts and none held before, is not here: its progress is
    /// the items purlis holds of it.
    pub fn milestones(&self) -> &[MilestoneCount] {
        &self.milestones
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
        Ok(match serde_json::from_slice::<File>(&bytes) {
            Ok(file) if file.v == V && &file.place == place => Self::held_of(file),
            _ => Held::default(),
        })
    }

    fn held_of(file: File) -> Held {
        let place = file.place;
        Held {
            items: file
                .items
                .into_iter()
                .filter(|item| Place::of(&item.key).as_ref() == Some(&place))
                .collect(),
            cursor: file.cursor,
            rights: file.rights,
            visibility: file.visibility.as_deref().and_then(Visibility::parse),
            skipped: file.skipped,
            read_at: file.read_at,
            milestones: file.milestones,
        }
    }

    /// **Every repo the cache holds**, each with what it holds, in no set order: what `purlis
    /// doctor` reads. A file that is not one this cache wrote, under its own name, is left out.
    pub fn every_place(&self) -> io::Result<Vec<(Place, Held)>> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(why),
        };
        let mut every = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(bytes) = crate::contain::read_no_link(&self.dir, &path) else {
                continue;
            };
            if bytes.len() > MOST_BYTES {
                continue;
            }
            match serde_json::from_slice::<File>(&bytes) {
                Ok(file) if file.v == V && self.file_of(&file.place) == path => {
                    let place = file.place.clone();
                    every.push((place, Self::held_of(file)));
                }
                _ => {}
            }
        }
        Ok(every)
    }

    /// **Takes one page of `place`'s items**: each replaces the item held under its key unless
    /// the one held changed later, every other item is kept, and `cursor`, when given, becomes
    /// the repo's. Refused, with nothing written, when an item is not `place`'s.
    pub fn upsert(&self, place: &Place, page: &[Cached], cursor: Option<&str>) -> io::Result<()> {
        self.upsert_counting(place, page, cursor, 0, None)
    }

    /// **Takes one page of a fill**, as [`ItemCache::upsert`] does, counts the `skipped` rows
    /// the forge listed beside it that are no item purlis can key, and, when given, keeps
    /// `read_at`, when the forge answered it, as the repo's [`Held::read_at`].
    pub fn upsert_counting(
        &self,
        place: &Place,
        page: &[Cached],
        cursor: Option<&str>,
        skipped: usize,
        read_at: Option<Timestamp>,
    ) -> io::Result<()> {
        if let Some(stray) = page
            .iter()
            .find(|item| Place::of(&item.key).as_ref() != Some(place))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not an item of {}", stray.key, place.as_str()),
            ));
        }
        self.change(place, |held| {
            for incoming in page {
                match held
                    .items
                    .binary_search_by(|one| one.key.cmp(&incoming.key))
                {
                    Ok(at) if held.items[at].updated_at > incoming.updated_at => {}
                    Ok(at) => held.items[at] = incoming.clone(),
                    Err(at) => held.items.insert(at, incoming.clone()),
                }
            }
            if let Some(cursor) = cursor {
                held.cursor = Some(cursor.to_string());
            }
            held.skipped = held
                .skipped
                .saturating_add(u64::try_from(skipped).unwrap_or(u64::MAX));
            if let Some(at) = read_at {
                held.read_at = Some(at);
            }
        })
    }

    /// **Keeps the person's `rights` on `place`**, as the fill's read of the repo answered,
    /// in place of those held. Its items and cursor stay.
    pub fn set_rights(&self, place: &Place, rights: Rights) -> io::Result<()> {
        self.change(place, |held| held.rights = Some(rights))
    }

    /// **Keeps what the fill's read of `place`'s repo answered** (`Repos::about`): the person's
    /// rights on it and who can read it, in place of those held. Its items and cursor stay.
    pub fn set_about(&self, place: &Place, about: &About) -> io::Result<()> {
        let rights = Rights::of(about);
        let visibility = about.visibility;
        self.change(place, |held| {
            held.rights = Some(rights);
            held.visibility = Some(visibility);
        })
    }

    /// **Keeps each milestone's counts as the forge's milestone read of `place`'s repo
    /// answered** (`WorkItems::milestone_progress`), in place of those held (#9510). A milestone
    /// the read listed with no counts (on GitLab a closed one, one past its cap, or one whose
    /// own count failed) keeps the counts held of its title, or has none (#9553's review). Its
    /// items and cursor stay.
    pub fn set_milestones(&self, place: &Place, read: &Milestones) -> io::Result<()> {
        self.change(place, |held| {
            let counts: Vec<MilestoneCount> = read
                .listed
                .iter()
                .filter_map(|m| match (m.open_issues, m.closed_issues) {
                    (Some(open), Some(closed)) => Some(MilestoneCount {
                        title: m.title.clone(),
                        open,
                        closed,
                    }),
                    _ => held
                        .milestones
                        .iter()
                        .find(|was| was.title == m.title)
                        .cloned(),
                })
                .collect();
            held.milestones = counts;
        })
    }

    /// Reads what `place` holds, makes `change`, bounds it and writes it whole, one change at a
    /// time in this process.
    fn change(&self, place: &Place, change: impl FnOnce(&mut Held)) -> io::Result<()> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut held = self.read(place)?;
        change(&mut held);
        self.bound(&mut held.items);
        let file = File {
            v: V,
            place: place.clone(),
            cursor: held.cursor,
            rights: held.rights,
            visibility: held.visibility.map(|v| v.word().to_owned()),
            skipped: held.skipped,
            read_at: held.read_at,
            milestones: held.milestones,
            items: held.items,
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
