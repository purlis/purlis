// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis can't tell any more of the values its chats read, and the person's press that goes on from it**
//! (#10619, ADR 0138 as amended 2026-12-31).
//!
//! Until that press a paired device is shown a mask for the asks of the projects it is so of, and nothing of
//! the chats from before where any of them may have read one. Three things say that it is so: the marks this
//! app keeps (`purlis_core::secrets::seen::in_doubt`), and each open project's home, of its own
//! ([`HomeTold::not_known`](crate::homefacts::HomeTold::not_known)).
//!
//! **The press is the person's, in this computer's window**, and for what they were shown alone: what became
//! so since stays. It is kept with when it was and who made it. No chat, tool, linked window or phone makes it.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::SystemTime;

use purlis_core::secrets::seen::{self, GoneOn, InDoubt, NotGoneOn};

use crate::homefacts::HomesWord;
use crate::planes::{Held, PlaneId, Planes};

/// **What paired devices are shown less for**, as Settings says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldBack {
    /// What the press names: all of this, as it was read.
    pub read: String,
    /// What it is so for, whichever chats are open: the same for as long as no more becomes unknown.
    pub cause: String,
    /// Nothing of the chats from before is shown.
    pub from_before: bool,
    /// Each open chat that phones are shown more of after the press.
    pub chats: Vec<HeldBackChat>,
    /// The open projects whose asks are shown as a mask, by name.
    pub projects: Vec<String>,
    /// How many projects that are not open here it is so of too.
    pub not_open: u32,
    /// It is so of every project that is not open here, however many there are.
    pub every_project: bool,
    /// A project's session host is older than this app and takes no such press, so there is none to make until it
    /// has restarted.
    pub older_host: bool,
    /// Another purlis runs on this computer, so this one keeps no marks, and there is no press to make.
    pub another_app: bool,
}

/// **An open chat that phones are shown more of after the press.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldBackChat {
    pub name: String,
    /// The project's folder, by its name.
    pub project: String,
    /// Only what it asks is shown as a mask now. Else phones are shown nothing of it.
    pub asks_only: bool,
}

/// What one reading found, which a press goes on from.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Read {
    /// [`InDoubt::number`], where the marks are in doubt.
    marks: Option<u64>,
    homes: Vec<(PlaneId, HomesWord)>,
    /// Each chat that was named, by its number, and whether for its asks alone.
    chats: Vec<(PlaneId, u32, bool)>,
}

impl Read {
    /// Whether nothing is held back.
    fn is_of_nothing(&self) -> bool {
        self.marks.is_none() && self.homes.is_empty()
    }

    /// Whether `now` is for the same: the marks, and what each project's home says.
    fn is_for_what(&self, now: &Self) -> bool {
        self.marks == now.marks
            && self.homes.len() == now.homes.len()
            && now.homes.iter().all(|one| self.homes.contains(one))
    }

    /// Whether a home takes no press, as one older than this app.
    fn has_an_older_home(&self) -> bool {
        self.homes.iter().any(|(_, home)| home.not_known.is_none())
    }

    /// Whether every chat `now` names was named here too, and for as much.
    fn names_all_of(&self, now: &Self) -> bool {
        now.chats.iter().all(|one| {
            let (plane, chat, _) = one;
            self.chats.contains(one) || self.chats.contains(&(plane.clone(), *chat, false))
        })
    }
}

fn name_of(held: &Held) -> String {
    let name = held.root().file_name();
    name.map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What is so of `open` now, where `marks` are in doubt; none where nothing is.
fn held_back(open: &[Arc<Held>], marks: Option<InDoubt>) -> Option<HeldBack> {
    let (read, shown) = looked(open, marks);
    let mut shown = shown?;
    shown.read = serde_json::to_string(&read).unwrap_or_default();
    let of_no_chat = Read {
        chats: Vec::new(),
        ..read
    };
    shown.cause = serde_json::to_string(&of_no_chat).unwrap_or_default();
    Some(shown)
}

/// [`held_back`], and what a press for it names.
fn looked(open: &[Arc<Held>], marks: Option<InDoubt>) -> (Read, Option<HeldBack>) {
    let mut read = Read {
        marks: marks.as_ref().map(|marks| marks.number),
        ..Read::default()
    };
    let marks = marks.unwrap_or_default();
    let mut projects = Vec::new();
    let mut chats = Vec::new();
    let mut open_ones = BTreeSet::new();
    for held in open {
        let of_its_home = held.hooks().home().not_known();
        let key = held.values_told().project();
        open_ones.insert(key.to_owned());
        let project = name_of(held);
        let is_of_asks =
            of_its_home.is_some() || marks.every_project || marks.projects.contains(key);
        for (chat, name, asks_only) in more_of(held.chats(), is_of_asks) {
            read.chats.push((held.plane_id().clone(), chat, asks_only));
            chats.push(HeldBackChat {
                name,
                project: project.clone(),
                asks_only,
            });
        }
        if is_of_asks {
            projects.push(project);
        }
        read.homes
            .extend(of_its_home.map(|one| (held.plane_id().clone(), one)));
    }
    if read.is_of_nothing() {
        return (Read::default(), None);
    }
    let not_open = marks.projects.difference(&open_ones).count();
    // A host that ended before a window took what it knew alone had any project there is.
    let one_is_gone = read
        .homes
        .iter()
        .any(|(_, home)| home.not_known.is_none_or(|one| one.gone > 0));
    let shown = HeldBack {
        read: String::new(),
        cause: String::new(),
        from_before: marks.chats,
        chats,
        projects,
        not_open: u32::try_from(not_open).unwrap_or(u32::MAX),
        every_project: marks.every_project || one_is_gone,
        older_host: read.has_an_older_home(),
        another_app: marks.is_another_s,
    };
    (read, Some(shown))
}

/// Each open chat of `chats` that a phone is shown more of once the person goes on, by its number and its name,
/// and whether that is what it asks alone: so of every chat phones read, where it `is_of_asks`. One marked by its
/// own id is none of them.
fn more_of(chats: &crate::chats::Chats, is_of_asks: bool) -> Vec<(u32, String, bool)> {
    let open = chats.open_now().into_iter().map(|one| one.session);
    let read = open.filter(|chat| crate::phonereads::is_read(chats, *chat));
    read.filter_map(|chat| {
        let asks_only = !chats.is_marked_by_doubt_alone(chat)?;
        if asks_only && !is_of_asks {
            return None;
        }
        Some((chat, chats.shown_name(chat)?, asks_only))
    })
    .collect()
}

const HAS_CHANGED: &str =
    "Nothing was changed: this has changed since it was shown. Read it again, then press.";

const IS_OLDER: &str = "Nothing was changed: a session host from before purlis was updated still runs. This goes \
                        on until that host restarts.";

const MORE_SINCE: &str =
    "Phones are still shown less: more became unknown as you pressed. Read it again, then press.";

/// The person goes on from `read`, which is what they were shown, at `now`: kept before anything is shown by it.
/// Where a chat would be shown that `read` does not name, or it is for something else by now, nothing is changed.
fn goes_on(open: &[Arc<Held>], read: &str, now: SystemTime) -> Result<(), String> {
    let read: Read = serde_json::from_str(read)
        .map_err(|_| "Nothing was changed: purlis can't tell what this was for.".to_owned())?;
    let is_now = looked(open, seen::in_doubt()).0;
    if !(read.names_all_of(&is_now) && read.is_for_what(&is_now)) {
        return Err(HAS_CHANGED.to_owned());
    }
    if is_now.has_an_older_home() {
        return Err(IS_OLDER.to_owned());
    }
    let at = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |at| u64::try_from(at.as_millis()).unwrap_or(u64::MAX));
    let by = ["USER", "USERNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|name| !name.is_empty());
    seen::the_person_goes_on(read.marks, GoneOn { at, by }).map_err(|why| {
        match why {
            NotGoneOn::IsAnotherOne => HAS_CHANGED,
            NotGoneOn::IsAnotherS => {
                "Nothing was changed: another purlis runs on this computer. Quit both, then start one."
            }
            NotGoneOn::NotWritten => {
                "Nothing was changed: purlis could not write it down. Check that the disk has room, \
                 then press again."
            }
        }
        .to_owned()
    })?;
    let mut is_of_all = true;
    for (plane, from) in read.homes {
        let held = open.iter().find(|held| *held.plane_id() == plane);
        is_of_all &= held.is_some_and(|held| held.hooks().home().goes_on(from));
    }
    for held in open {
        held.chats().what_is_read_moved();
        // Its home is given what this window masks, where it was not.
        held.hooks().home().changed();
    }
    // A home that said something else as this was written is as it was.
    is_of_all.then_some(()).ok_or_else(|| MORE_SINCE.to_owned())
}

/// **What paired devices are shown less for until the person goes on** (#10619); none where nothing is.
#[tauri::command]
#[specta::specta]
pub async fn phones_held_back(
    planes: tauri::State<'_, Planes>,
) -> Result<Option<HeldBack>, String> {
    let mut open = planes.every_held();
    crate::answer(
        "phones_held_back",
        "what phones are shown less for",
        move || {
            open.sort_by(|one, other| one.root().cmp(other.root()));
            Ok(held_back(&open, seen::in_doubt()))
        },
    )
    .await
}

/// **The person's press that shows paired devices as much as before** (#10619), though a value from before may
/// then be shown: from `read`, as [`HeldBack::read`] named it. The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn show_phones_again(
    planes: tauri::State<'_, Planes>,
    read: String,
) -> Result<(), String> {
    let open = planes.every_held();
    crate::answer(
        "show_phones_again",
        "showing phones as much as before",
        move || goes_on(&open, &read, SystemTime::now()),
    )
    .await
}

#[cfg(test)]
mod tests;
