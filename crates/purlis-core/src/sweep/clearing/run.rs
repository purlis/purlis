// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the sweeper clears by itself, and when it may** (D4.2, #8207, design §5.1): after a
//! run has read the folders, each filesystem holding them is passed over on its own
//! ([`super::disk::pass`]), with its own free space, trash and limits.
//!
//! - **Which folders**: each the run read whole. A folder whose commits, links or files could not
//!   be read is not one ([`Clearable`]), and one a chat uses is not either ([`unused`]).
//! - **Nothing is asked for nothing**: where no filesystem may lose anything, who is open is not
//!   asked and no record is read.
//! - **While the clocks disagree nothing goes** (R-529): no age can be told.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use super::changes_within;
use super::disk::{self, Candidate, Passed, Room};
use super::order::Rank;
use super::{
    ClearedBecause, Clearing, Clocks, Consent, Event, Folder, InUse, Limits, OpenNow, Pressure,
    Records, Sizes, Step, StepKind, TrashPath, Trigger, before, clear, git, takes, unused,
};
use crate::measure::{self, Mount, Volume};
use crate::sweep::child::Found;
use crate::sweep::intent::StateRecords;
use crate::sweep::trash::{self, Places};
use crate::sweep::{Clearable, LastCommit, Place, PlaceRoot};
use crate::worktree;

/// **What a pass over the folders a run read is given.**
pub struct Clears<'a> {
    pub plane: &'a Path,
    /// The folders the run read ([`crate::sweep::Swept::clearable`]).
    pub folders: &'a [Clearable],
    /// Each folder's `--ignored` reading ([`crate::sweep::Swept::ignored`]).
    pub ignored: &'a BTreeMap<Folder, Vec<String>>,
    /// Every workspace of the project: whose marks say what waits in the trash.
    pub workspaces: &'a [String],
    /// The other projects of this machine, whose trash may wait on the same disks.
    pub elsewhere: &'a [Found],
    /// Whether the run read every folder of the project on this device. A run of some folders
    /// cannot say which comes first, so it clears nothing for low disk space.
    pub whole: &'a dyn Fn(u64) -> bool,
    /// The person's yes, where they gave it.
    pub consent: Option<&'a Consent>,
    /// The pressure last known of the filesystem on a device.
    pub was: &'a dyn Fn(u64) -> Pressure,
    pub volume: &'a dyn Volume,
    pub trigger: Trigger,
    pub who: &'a dyn Fn() -> OpenNow,
    pub events: &'a dyn Fn() -> io::Result<Vec<Event>>,
    pub clocks: Clocks,
    pub mounts: &'a dyn super::super::mounts::Mounts,
    pub records: &'a dyn Records,
    pub limits: &'a Limits,
    pub trash: &'a TrashPath<'a>,
    /// Whether the deleting child will never delete this mark's entry: it frees nothing.
    pub stuck: &'a dyn Fn(ulid::Ulid) -> bool,
    pub sizes: &'a Sizes,
    pub isolation: &'a git::Isolated,
    /// Whether the sweeper is being stopped: nothing more is cleared.
    pub stopped: &'a dyn Fn() -> bool,
    /// Told of each folder that lost something, why and how much, as it goes.
    pub heard: &'a dyn Fn(&Folder, ClearedBecause, u64),
    /// Told of each folder that lost something for low disk space, with who was open and the
    /// bytes: the chats standing there ([`standing_in`]) are told at their next turn (R-242,
    /// R-615).
    pub told: &'a dyn Fn(&Folder, &OpenNow, u64),
}

/// **Clears what may go of each filesystem's folders** (see the module): each filesystem that
/// was passed over, and what was done there.
pub fn run(with: &Clears<'_>, now: Timestamp) -> Vec<(Mount, Passed)> {
    if with.clocks != Clocks::Agree {
        tracing::debug!(
            "purlis: no build output goes: this computer's clock moved, or is not known yet"
        );
        return Vec::new();
    }
    let disks = disks(with);
    if disks.is_empty() {
        return Vec::new();
    }
    crate::forklock::counting::note_a_host_call();
    let open = (with.who)();
    // Read at most once here, and only where a chat stands in a folder: it says what comes
    // first. `clear` reads the log again for itself.
    let read = OnceCell::new();
    let events = || match read.get_or_init(|| (with.events)()) {
        Ok(events) => Ok(events.clone()),
        Err(why) => Err(io::Error::new(why.kind(), why.to_string())),
    };
    let mut passed = Vec::new();
    for (mount, was, folders) in disks {
        let mut outputs = BTreeMap::new();
        let mut candidates = Vec::new();
        for one in folders {
            if let Ok((rank, paths)) = ranked(with, one, &open, &events, now) {
                candidates.push(Candidate {
                    folder: one.folder.clone(),
                    rank,
                });
                outputs.insert(one.folder.clone(), (one, paths));
            }
        }
        let mut waits = Waits::default();
        let mut room = || {
            // The trash first: a deletion between the two reads is then counted twice, which
            // stops early, and never missed, which would clear one folder too many.
            let in_trash = waits.on(with, mount.device)?;
            let (free, size) = with.volume.free(&mount.name)?;
            Ok(Room {
                free,
                size,
                in_trash,
            })
        };
        let mut one = |folder: &Folder, because| {
            if (with.stopped)() {
                return None;
            }
            let (one, paths) = outputs.get(folder)?;
            clear_one(with, one, paths, because, now)
        };
        match disk::pass(
            candidates,
            with.consent,
            &was,
            with.limits,
            &mut room,
            &mut one,
        ) {
            Ok(done) => {
                // Each pass, per filesystem (R-499).
                tracing::info!(
                    mount = %mount.name.display(),
                    free = done.room.free,
                    in_trash = done.room.in_trash,
                    threshold = done.threshold,
                    folders = done.folders,
                    bytes = done.bytes,
                    pressure = ?done.pressure,
                    "purlis: a clearing pass ended"
                );
                passed.push((mount, done));
            }
            Err(why) => tracing::warn!(
                mount = %mount.name.display(),
                %why,
                "purlis: nothing was cleared: the disk could not be read"
            ),
        }
    }
    passed
}

/// A filesystem something may go on, the pressure it was last known under, and its folders.
type OnDisk<'a> = (Mount, Pressure, Vec<&'a Clearable>);

/// **The filesystems of the folders read, where something may go at all**: with the yes, each;
/// before it, only one under its floor. One that cannot be named or read is left out.
fn disks<'a>(with: &Clears<'a>) -> Vec<OnDisk<'a>> {
    let mut disks: BTreeMap<u64, (Mount, Vec<&Clearable>)> = BTreeMap::new();
    for one in with.folders {
        let mount = path_of(with.plane, &one.folder)
            .ok_or_else(|| io::Error::other("it has no path"))
            .and_then(|path| with.volume.mount(&path));
        match mount {
            Ok(mount) => disks
                .entry(mount.device)
                .or_insert_with(|| (mount, Vec::new()))
                .1
                .push(one),
            Err(why) => tracing::debug!(%why, folder = %one.folder.piece, "its disk is not known"),
        }
    }
    disks
        .into_values()
        .filter_map(|(mount, folders)| {
            let was = (with.was)(mount.device);
            let (free, size) = with.volume.free(&mount.name).ok()?;
            let under = Pressure::next(free, size, &was, with.limits);
            let may = match under {
                Pressure::Off => with.consent.is_some(),
                Pressure::On { .. } => with.consent.is_some() && (with.whole)(mount.device),
                Pressure::Floor => (with.whole)(mount.device),
            };
            (size > 0 && may).then_some((mount, was, folders))
        })
        .collect()
}

/// **The ids of the chats standing in `folder`**, each once, as `open` says it.
pub fn standing_in(plane: &Path, folder: &Folder, open: &OpenNow) -> Vec<String> {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let Some(root) = path_of(plane, folder).map(|path| real(&path)) else {
        return Vec::new();
    };
    let ids: BTreeSet<String> = open
        .chats
        .iter()
        .filter(|chat| real(&chat.at).starts_with(&root))
        .filter_map(|chat| chat.id.clone())
        .collect();
    ids.into_iter().collect()
}

fn path_of(plane: &Path, folder: &Folder) -> Option<PathBuf> {
    worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece).ok()
}

/// **Where `one` comes in the order, and the build outputs of it that may go**: `Err` where a
/// chat uses it, or none of them may. An output used in the last hour is not one of them.
fn ranked(
    with: &Clears<'_>,
    one: &Clearable,
    open: &OpenNow,
    events: &dyn Fn() -> io::Result<Vec<Event>>,
    now: Timestamp,
) -> Result<(Rank, Vec<PathBuf>), InUse> {
    let folder = &one.folder;
    let unread = || InUse::NotKnown("its build outputs were not read".to_owned());
    let ignored = with.ignored.get(folder).ok_or_else(unread)?;
    let (root, outputs) = measure::outputs(with.plane, folder, ignored).ok_or_else(unread)?;
    let used_after = before(now, with.limits.unused_after);
    let mut rank = Rank {
        reached_base: one.reached_base,
        unused_since: Timestamp::MIN,
        bytes: 0,
    };
    let mut paths = Vec::new();
    for (path, kind) in outputs {
        if !takes(ClearedBecause::Pressure, one.reached_base, kind) {
            continue;
        }
        // One gone, or that cannot be read, is `clear`'s to refuse: it is not offered.
        let Ok(changed) = last_changed(&path, changes_within(kind)) else {
            continue;
        };
        if changed.as_nanosecond() > used_after {
            continue;
        }
        rank.unused_since = rank.unused_since.max(changed);
        let below = path.strip_prefix(&root).ok().and_then(Path::to_str);
        let bytes = below.and_then(|below| with.sizes.output(folder, below));
        rank.bytes = rank.bytes.saturating_add(bytes.unwrap_or(0));
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(InUse::Changed);
    }
    let idle = unused(
        with.plane,
        folder,
        open,
        events,
        with.clocks,
        with.limits,
        now,
    )?;
    if let Some(since) = idle.since {
        rank.unused_since = rank.unused_since.max(since);
    }
    Ok((rank, paths))
}

/// When the output at `path`, or anything at most `within` folders below it, last changed: what
/// `clear` reads of it. No link is followed.
fn last_changed(path: &Path, within: usize) -> io::Result<Timestamp> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::symlink_metadata(path)?;
    let at = |secs: i64, nanos: i64| i128::from(secs) * 1_000_000_000 + i128::from(nanos);
    let latest = at(meta.ctime(), meta.ctime_nsec()).max(at(meta.mtime(), meta.mtime_nsec()));
    let mut latest = Timestamp::from_nanosecond(latest).map_err(io::Error::other)?;
    if within > 0 && meta.is_dir() {
        for entry in std::fs::read_dir(path)? {
            latest = latest.max(last_changed(&entry?.path(), within - 1)?);
        }
    }
    Ok(latest)
}

/// **One folder's clearing**: what went, in bytes as last measured, `None` where nothing did.
fn clear_one(
    with: &Clears<'_>,
    one: &Clearable,
    paths: &[PathBuf],
    because: ClearedBecause,
    now: Timestamp,
) -> Option<u64> {
    let folder = &one.folder;
    let branch = one.branch.clone().unwrap_or_default();
    let base = worktree::clone_dir(with.plane, &folder.ws, &folder.repo)
        .ok()
        .filter(|_| !branch.is_empty())
        .and_then(|clone| worktree::recorded_base(&clone, &branch))
        .unwrap_or_default();
    let last_commit = LastCommit {
        sha: one.tip.clone().unwrap_or_default(),
        subject: String::new(),
        at: String::new(),
    };
    // Who `clear` itself was told is open: the chats standing there as it went.
    let open = RefCell::new(None);
    let who = || {
        let now = (with.who)();
        *open.borrow_mut() = Some(now.clone());
        now
    };
    let cleared = clear(
        with.plane,
        &Clearing {
            folder,
            because,
            reached_base: one.reached_base,
            branch: &branch,
            base: &base,
            title: None,
            last_commit: &last_commit,
            trigger: with.trigger,
            keep: &one.linked_into,
            who: &who,
            events: with.events,
            clocks: with.clocks,
            mounts: with.mounts,
            records: with.records,
            limits: with.limits,
            trash: with.trash,
            sizes: Some(with.sizes),
            isolation: with.isolation,
            heard: &|folder, bytes| (with.heard)(folder, because, bytes),
        },
        paths,
        now,
    );
    for (path, why) in &cleared.refused {
        tracing::debug!(path = %path.display(), %why, "purlis: a build output stays");
    }
    if cleared.entries.is_empty() {
        return None;
    }
    if because == ClearedBecause::Pressure
        && let Some(open) = open.into_inner()
    {
        (with.told)(folder, &open, cleared.bytes);
    }
    Some(cleared.bytes)
}

/// **What waits in the trash, per filesystem** (R-238, C69), of every project on this machine:
/// read from the marks at each ask. What no line gives a size is walked, once a pass.
#[derive(Default)]
struct Waits {
    walked: BTreeMap<ulid::Ulid, u64>,
    devices: BTreeMap<(PathBuf, Folder), Option<u64>>,
}

impl Waits {
    /// The bytes in the trash of the filesystem on `device`, not deleted yet. A mark set aside,
    /// ended, or that no child will delete frees nothing, and counts for nothing. Another
    /// project's trash that cannot be read is left out; this one's ends the pass.
    fn on(&mut self, with: &Clears<'_>, device: u64) -> io::Result<u64> {
        let mut bytes = self.of(
            with,
            device,
            with.records,
            with.workspaces,
            &with.trash.places,
        )?;
        for other in with.elsewhere {
            let places = Places {
                plane: &other.plane,
                state: &other.state,
                project_state: &other.project_state,
            };
            let records = StateRecords::at(&other.state)
                .with_project(&other.project_state)
                .with_plane(&other.plane);
            let every = crate::sweep::sweeper::every_folder(&other.plane);
            let workspaces: Vec<String> =
                every.workspaces().into_iter().map(str::to_owned).collect();
            match self.of(with, device, &records, &workspaces, &places) {
                Ok(more) => bytes = bytes.saturating_add(more),
                Err(why) => tracing::debug!(%why, "another project's trash was not read"),
            }
        }
        Ok(bytes)
    }

    /// [`Waits::on`], of the project whose `records` and `places` these are.
    fn of(
        &mut self,
        with: &Clears<'_>,
        device: u64,
        records: &dyn Records,
        workspaces: &[String],
        places: &Places<'_>,
    ) -> io::Result<u64> {
        let walk = |at: Option<PathBuf>| {
            at.and_then(|at| trash::size_of(&at, with.limits.manifest_depth))
                .unwrap_or(0)
        };
        let mut bytes: u64 = 0;
        let mut seen = BTreeSet::new();
        for ws in workspaces {
            for mark in records.every_mark(ws)? {
                if !seen.insert(mark.id) {
                    continue;
                }
                let steps = records.steps_of(mark.id)?.unwrap_or_default();
                let Some(entry) = Entry::of(&steps) else {
                    continue;
                };
                let on = *self
                    .devices
                    .entry((places.plane.to_owned(), mark.folder.clone()))
                    .or_insert_with(|| device_of(with, places.plane, &mark.folder));
                if on != Some(device) || (with.stuck)(mark.id) {
                    continue;
                }
                let held = match entry {
                    Entry::Outputs(Some(bytes)) => bytes,
                    // Whichever of the project's two trash places it is in.
                    Entry::Outputs(None) => *self.walked.entry(mark.id).or_insert_with(|| {
                        [PlaceRoot::State, PlaceRoot::Project]
                            .into_iter()
                            .map(|at| {
                                let path = format!("{}/{}", trash::DIR, mark.id);
                                walk(Place { at, path }.in_places(places))
                            })
                            .sum()
                    }),
                    Entry::Folder(place) => *self
                        .walked
                        .entry(mark.id)
                        .or_insert_with(|| walk(place.in_places(places))),
                };
                bytes = bytes.saturating_add(held);
            }
        }
        Ok(bytes)
    }
}

/// What a mark holds in the trash.
enum Entry<'a> {
    /// Build outputs, by their size as last measured; `None` where one was never measured.
    Outputs(Option<u64>),
    /// A removed folder, where it is.
    Folder(&'a Place),
}

impl<'a> Entry<'a> {
    /// What the mark whose lines are `steps` still holds: `None` once it is deleted, let go of or
    /// set aside, and where nothing of it moved.
    fn of(steps: &'a [Step]) -> Option<Self> {
        let ended = |step: &Step| {
            matches!(
                step.kind(),
                StepKind::Deleted | StepKind::Emptied | StepKind::Released | StepKind::SetAside
            )
        };
        if steps.iter().any(ended) {
            return None;
        }
        let unmeasured = steps
            .iter()
            .any(|step| matches!(step, Step::ClearingEntry { bytes: None, .. }));
        steps.iter().rev().find_map(|step| match step {
            Step::Cleared { bytes, .. } => Some(Entry::Outputs((!unmeasured).then_some(*bytes))),
            Step::Moved(moved) => Some(Entry::Folder(&moved.trash)),
            _ => None,
        })
    }
}

/// The filesystem `folder` is on, or was: a removed folder's is its nearest folder's above.
fn device_of(with: &Clears<'_>, plane: &Path, folder: &Folder) -> Option<u64> {
    let path = path_of(plane, folder)?;
    path.ancestors()
        .find_map(|at| with.volume.mount(at).ok())
        .map(|mount| mount.device)
}
