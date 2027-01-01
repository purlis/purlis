// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The build outputs of the folders a person chose** (#10750, R-236): what a run read of each
//! folder's outputs, for the list ([`read`]), and their clearing once the person asked ([`chosen`]).
//!
//! - **[`clear`] takes them, as it takes any other**: every kind, for `because: You`, and with each
//!   of its own refusals. Neither the hour nor the steady clock is waived for the person.
//! - **A folder on another disk keeps its outputs**: on another device than both of the project's
//!   trash places. Those the devices do not tell, as behind a bind mount, are `clear`'s: it deletes
//!   them where they stand.
//! - **Every doubt keeps them**: a folder the run could not read whole is not judged at all.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use super::run::{Clears, about};
use super::{
    Clearable, Cleared, ClearedBecause, Clearing, Folder, InUse, NotCleared, Trigger, clear,
    last_used, linked,
};
use crate::measure::{self, Kind, Volume};
use crate::reposmodel::{Found, Outputs, Stays, Went};
use crate::sweep::trash::Places;

/// **What a run found of the build outputs of each folder it read**, `folders` those it judged and
/// `ignored` its `--ignored` readings. An output gone since is none. Each folder's are walked, so
/// `stopped` is asked before each: one not come to is left out, as one not read.
pub fn read(
    plane: &Path,
    folders: &[Clearable],
    ignored: &BTreeMap<Folder, Vec<String>>,
    volume: &dyn Volume,
    places: &Places<'_>,
    stopped: &dyn Fn() -> bool,
) -> BTreeMap<Folder, Found> {
    ignored
        .iter()
        .take_while(|_| !stopped() || true)
        .map(|(folder, ignored)| {
            let one = folders.iter().find(|one| one.folder == *folder);
            let has = outputs_of(plane, folder, one, ignored, volume, places);
            let found = Found {
                outputs: has.outputs,
                used: used(plane, folder, &has),
            };
            (folder.clone(), found)
        })
        .collect()
}

/// When the first and the last of those that may go were last used; `None` where one cannot be
/// read, as where there is none.
fn used(plane: &Path, folder: &Folder, has: &Has) -> Option<(Timestamp, Timestamp)> {
    let mut each = Vec::new();
    for (path, kind) in &has.free {
        let at = last_used(plane, folder, &has.root, (path, *kind)).ok()?;
        each.push(Timestamp::from_nanosecond(at).ok()?);
    }
    Some((*each.iter().min()?, *each.iter().max()?))
}

/// What a folder has of build outputs purlis may clear.
struct Has {
    outputs: Outputs,
    root: PathBuf,
    /// Where each is.
    paths: Vec<PathBuf>,
    /// Those that may go: no other folder links into them.
    free: Vec<(PathBuf, Kind)>,
}

/// What `folder` has of build outputs purlis may clear, and where they are.
fn outputs_of(
    plane: &Path,
    folder: &Folder,
    one: Option<&Clearable>,
    ignored: &[String],
    volume: &dyn Volume,
    places: &Places<'_>,
) -> Has {
    let none = |outputs, root: &Path| Has {
        outputs,
        root: root.to_owned(),
        paths: Vec::new(),
        free: Vec::new(),
    };
    let Some((root, outputs)) = measure::outputs(plane, folder, ignored) else {
        return none(Outputs::Unread, Path::new(""));
    };
    // One that cannot be looked at is there as far as purlis knows: `clear` keeps it, and says so.
    let there = |path: &Path| !matches!(path.symlink_metadata(), Err(why) if why.kind() == io::ErrorKind::NotFound);
    let all: Vec<(PathBuf, Kind)> = outputs
        .into_iter()
        .filter(|(path, kind)| kind.clears() && there(path))
        .collect();
    if all.is_empty() {
        return none(Outputs::Nothing, &root);
    }
    let Some(one) = one else {
        return none(Outputs::Unread, &root);
    };
    match on_another_disk(volume, &root, places) {
        Ok(false) => {}
        Ok(true) => return none(Outputs::OtherDisk, &root),
        Err(why) => {
            tracing::debug!(folder = %folder.piece, %why, "purlis: its disk is not known");
            return none(Outputs::Unread, &root);
        }
    }
    let real = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let free: Vec<(PathBuf, Kind)> = all
        .iter()
        .filter(|(path, _)| {
            path.strip_prefix(&root)
                .is_ok_and(|below| !linked(&one.linked_into, &real.join(below)))
        })
        .cloned()
        .collect();
    let outputs = match free.len() {
        0 => Outputs::LinkedInto,
        some if some == all.len() => Outputs::Go,
        _ => Outputs::GoInPart,
    };
    Has {
        outputs,
        root,
        paths: all.into_iter().map(|(path, _)| path).collect(),
        free,
    }
}

/// **Whether the folder at `root` is on another device than each trash place**: a rename into
/// either would then answer `EXDEV`. A place not made yet is where it would be made. One place on
/// the folder's device is enough, whatever is known of the other.
fn on_another_disk(volume: &dyn Volume, root: &Path, places: &Places<'_>) -> io::Result<bool> {
    let device = |at: &Path| {
        let there = at
            .ancestors()
            .find_map(|at| std::fs::canonicalize(at).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        volume.mount(&there).map(|mount| mount.device)
    };
    let here = device(root)?;
    let state = device(places.state);
    let project_state = device(places.project_state);
    if [&state, &project_state]
        .into_iter()
        .any(|place| place.as_ref().is_ok_and(|place| *place == here))
    {
        return Ok(false);
    }
    state.and(project_state).map(|_| false)
}

/// **Clears the build outputs of each of `folders`** that `with`'s run read, for the person: what
/// came of each, in order.
pub fn chosen(with: &Clears<'_>, folders: &[Folder], now: Timestamp) -> Vec<(Folder, Went)> {
    folders
        .iter()
        .map(|folder| (folder.clone(), one(with, folder, now)))
        .collect()
}

fn one(with: &Clears<'_>, folder: &Folder, now: Timestamp) -> Went {
    if (with.stopped)() {
        return Went::stays(Stays::Stopped);
    }
    let read = with.folders.iter().find(|one| one.folder == *folder);
    let (Some(read), Some(ignored)) = (read, with.ignored.get(folder)) else {
        return Went::stays(Stays::Unread);
    };
    let has = outputs_of(
        with.plane,
        folder,
        Some(read),
        ignored,
        with.volume,
        &with.trash.places,
    );
    match has.outputs {
        // `clear` refuses each one another folder links into, and says so.
        Outputs::Go | Outputs::GoInPart | Outputs::LinkedInto => {}
        Outputs::Nothing => return Went::stays(Stays::Nothing),
        Outputs::OtherDisk => return Went::stays(Stays::OtherDisk),
        Outputs::Unread => return Went::stays(Stays::Unread),
    }
    let (branch, base, last_commit) = about(with.plane, read);
    let cleared = clear(
        with.plane,
        &Clearing {
            folder,
            because: ClearedBecause::You,
            reached_base: false,
            low: false,
            branch: &branch,
            base: &base,
            title: None,
            last_commit: &last_commit,
            trigger: Trigger::You,
            keep: &[],
            who: &|| super::OpenNow {
                chats: Vec::new(),
                ..(with.who)()
            },
            events: with.events,
            clocks: crate::sweep::removed::Clocks::Agree,
            mounts: with.mounts,
            records: with.records,
            limits: with.limits,
            trash: with.trash,
            sizes: Some(with.sizes),
            isolation: with.isolation,
            heard: &|folder, bytes| (with.heard)(folder, ClearedBecause::You, bytes),
        },
        &has.paths,
        now,
    );
    for (path, why) in &cleared.refused {
        tracing::info!(path = %path.display(), %why, "purlis: a build output the person asked to clear stays");
    }
    Went {
        cleared: !cleared.entries.is_empty(),
        line: cleared.line,
        stays: why_left(&cleared),
    }
}

/// Why what is left stays, one reason for the folder: another folder's link only where nothing
/// else keeps an output.
fn why_left(cleared: &Cleared) -> Option<Stays> {
    let said = cleared.refused.iter().map(|(_, why)| said(why));
    said.clone()
        .find(|why| *why != Stays::LinkedInto)
        .or_else(|| said.clone().next())
}

/// What the window says of `why`. The core's own words for what could not be read are the log's.
fn said(why: &NotCleared) -> Stays {
    match why {
        NotCleared::LinkedInto => Stays::LinkedInto,
        NotCleared::OnAnotherDevice => Stays::Mounted,
        NotCleared::OtherDisk => Stays::OtherDisk,
        NotCleared::BeingRemoved => Stays::BeingRemoved,
        NotCleared::Failed(why) => Stays::Failed(why.clone()),
        // None is a build output now.
        NotCleared::Outside
        | NotCleared::Link
        | NotCleared::Harness
        | NotCleared::NotAnOutput
        | NotCleared::NotThisKind => Stays::Nothing,
        NotCleared::Unread(_) => Stays::Unread,
        NotCleared::InUse(why) => in_use(why),
    }
}

/// What the window says of a use, `why`: the list's words and the act's are the same.
pub fn in_use(why: &InUse) -> Stays {
    match why {
        InUse::NotKnown(_) => Stays::Unread,
        InUse::InTurn | InUse::NoTurnYet => Stays::ChatWorking,
        InUse::EndedLately => Stays::ChatLately,
        InUse::Building => Stays::Building,
        InUse::Changed => Stays::UsedLately,
        InUse::ClockMoved => Stays::ClockMoved,
    }
}
