// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the sweeper clears by itself, and when it may** (D4.2, #8207, design §5.1): after a
//! run has read the folders, each filesystem holding them is passed over on its own
//! ([`super::disk::pass`]), with its own free space, trash and limits.
//!
//! - **Which folders**: each the run read whole. A folder whose commits, links or files could not
//!   be read is not one ([`Clearable`]), and one a chat uses is not either ([`unused`]).
//! - **An ended chat's outputs** (D-DISK-4, #10749) are those of a folder [`OnAComputer`] names,
//!   judged again just before they move. They go an hour after their last use, and at the floor at
//!   once. One that is not due yet is answered with how long it still waits ([`Ran::again`]).
//! - **Nothing is asked for nothing**: where no filesystem may lose anything, who is open is not
//!   asked.
//! - **While the clocks disagree nothing goes** (R-529): no age can be told.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;

use super::disk::{self, Passed};
use super::{
    ClearedBecause, Clearing, Clocks, Event, Folder, InUse, Limits, OpenNow, Pressure, Records,
    Sizes, Step, StepKind, TrashPath, Trigger, before, clear, committed_on, git, last_used, takes,
    unused,
};
use crate::measure::{self, Mount, Volume};
use crate::sweep::child::Found;
use crate::sweep::ended::OnAComputer;
use crate::sweep::intent::StateRecords;
use crate::sweep::order::{Candidate, Due, Room};
use crate::sweep::trash::{self, Places};
use crate::sweep::{Clearable, LastCommit, Place, PlaceRoot, ReachedBase};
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
    /// cannot say which comes first, so on a low disk it clears only what an ended chat left.
    pub whole: &'a dyn Fn(u64) -> bool,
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

/// **What a pass did, and what it leaves for later.**
#[derive(Debug, Default)]
pub struct Ran {
    /// Each filesystem that was passed over, and what was done there.
    pub passed: Vec<(Mount, Passed)>,
    /// Each folder read whose chats ended, or may have, with build outputs still in it, and how
    /// long from now it is worth reading again.
    pub again: Vec<(Folder, Duration)>,
}

/// **Clears what may go of each filesystem's folders** (see the module).
pub fn run(with: &Clears<'_>, now: Timestamp) -> Ran {
    let mut ran = Ran::default();
    let folders: Vec<&Clearable> = with
        .folders
        .iter()
        .filter(|one| has_outputs(with, &one.folder))
        .collect();
    if folders.is_empty() {
        return ran;
    }
    let left = OnAComputer::read(with.plane);
    let named = |folder: &Folder| left.as_ref().is_some_and(|left| left.names(folder));
    if with.clocks != Clocks::Agree {
        tracing::debug!(
            "purlis: no build output goes: this computer's clock moved, or is not known yet"
        );
        // Read again as soon as an age can be told.
        ran.again = folders
            .into_iter()
            .filter(|one| named(&one.folder))
            .map(|one| (one.folder.clone(), Duration::ZERO))
            .collect();
        return ran;
    }
    let disks = disks(with, &folders, &named);
    if disks.is_empty() {
        return ran;
    }
    crate::forklock::counting::note_a_host_call();
    let open = (with.who)();
    let ended = left
        .as_ref()
        .map(|left| left.ended(with.plane, &open))
        .unwrap_or_default();
    // Read at most once here, and only where a chat stands in a folder or one ended: it says what
    // comes first. `clear` reads the log again for itself.
    let read = OnceCell::new();
    let events = || match read.get_or_init(|| (with.events)()) {
        Ok(events) => Ok(events.clone()),
        Err(why) => Err(io::Error::new(why.kind(), why.to_string())),
    };
    for OnDisk {
        mount,
        was,
        folders,
        only_ended,
    } in disks
    {
        let mut outputs = BTreeMap::new();
        let mut candidates = Vec::new();
        for one in folders {
            let its_chats_ended = ended.contains(&one.folder);
            if open.open.unknown && named(&one.folder) {
                ran.again
                    .push((one.folder.clone(), with.limits.unused_after));
            }
            if only_ended && !its_chats_ended {
                continue;
            }
            match candidate(with, one, its_chats_ended, &open, &events, now) {
                Ok((candidate, paths)) => {
                    outputs.insert(one.folder.clone(), (one, candidate.reached_base, paths));
                    candidates.push(candidate);
                }
                Err(why) if its_chats_ended => {
                    tracing::debug!(folder = %one.folder.piece, %why, "an ended chat's outputs stay");
                    ran.again
                        .push((one.folder.clone(), with.limits.unused_after));
                }
                Err(_) => {}
            }
        }
        let mut waits = Waits::default();
        let mut room = || {
            // The trash first: a deletion between the two reads is then counted twice, which
            // stops early, and never missed, which would clear one folder too many.
            let coming = waits.on(with, mount.device)?;
            let (free, size) = with.volume.free(&mount.name)?;
            Ok(Room { free, coming, size })
        };
        let mut one = |due: &Due, because| {
            if (with.stopped)() {
                return None;
            }
            let (one, reached_base, paths) = outputs.get(&due.folder)?;
            clear_one(with, one, *reached_base, paths, (due, because), now)
        };
        match disk::pass(&candidates, &was, with.limits, now, &mut room, &mut one) {
            Ok(done) => {
                // Each pass, per filesystem (R-499).
                tracing::info!(
                    mount = %mount.name.display(),
                    free = done.room.free,
                    in_trash = done.room.coming,
                    threshold = done.threshold,
                    folders = done.folders,
                    bytes = done.bytes,
                    pressure = ?done.pressure,
                    "purlis: a clearing pass ended"
                );
                ran.passed.push((mount, done));
            }
            Err(why) => tracing::warn!(
                mount = %mount.name.display(),
                %why,
                "purlis: nothing was cleared: the disk could not be read"
            ),
        }
        for one in candidates.iter().filter(|one| one.ended) {
            let stays = outputs
                .get(&one.folder)
                .is_some_and(|(_, _, paths)| paths.iter().any(|at| at.symlink_metadata().is_ok()));
            if stays {
                ran.again.push((
                    one.folder.clone(),
                    waits_for(one.unused_since, with.limits, now),
                ));
            }
        }
    }
    ran
}

/// How long outputs last used at `since` wait until they are unused for long enough; as long
/// again where they were already and stayed for another reason.
fn waits_for(since: Timestamp, limits: &Limits, now: Timestamp) -> Duration {
    let left = since.as_nanosecond() - before(now, limits.unused_after);
    match u64::try_from(left) {
        // A millisecond more: the sweeper's clock counts no less than one.
        Ok(left) if left > 0 => Duration::from_nanos(left) + Duration::from_millis(1),
        _ => limits.unused_after,
    }
}

/// Whether the run read a build output in `folder`.
fn has_outputs(with: &Clears<'_>, folder: &Folder) -> bool {
    with.ignored
        .get(folder)
        .and_then(|ignored| measure::outputs(with.plane, folder, ignored))
        .is_some_and(|(_, outputs)| !outputs.is_empty())
}

/// A filesystem something may go on.
struct OnDisk<'a> {
    mount: Mount,
    /// The pressure it was last known under.
    was: Pressure,
    /// Those of its folders that may lose something.
    folders: Vec<&'a Clearable>,
    /// Whether only what an ended chat left may go: it is low, and the run did not read it whole.
    only_ended: bool,
}

/// **The filesystems of `folders`, each with those of them that may lose something**: one a chat
/// that ended was started in (`named`), any while the disk is low, and one whose commits may have
/// reached their base while it is not. A filesystem that cannot be named or read is left out.
fn disks<'a>(
    with: &Clears<'_>,
    folders: &[&'a Clearable],
    named: &dyn Fn(&Folder) -> bool,
) -> Vec<OnDisk<'a>> {
    let mut disks: BTreeMap<u64, (Mount, Vec<&'a Clearable>)> = BTreeMap::new();
    for one in folders.iter().copied() {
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
        .filter_map(|(mount, mut folders)| {
            let was = (with.was)(mount.device);
            let (free, size) = with.volume.free(&mount.name).ok()?;
            let low = Pressure::next(free, size, &was, with.limits).is_on();
            let only_ended = low && !(with.whole)(mount.device);
            folders.retain(|one| {
                named(&one.folder)
                    || if low {
                        !only_ended
                    } else {
                        one.reached_base != ReachedBase::No
                    }
            });
            (size > 0 && !folders.is_empty()).then_some(OnDisk {
                mount,
                was,
                folders,
                only_ended,
            })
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

/// **`one` as the order reads it, and the build outputs of it that may go**: `Err` where a
/// chat uses it, or none of them may. An output used in the last hour is not one of them, but
/// where its chats `ended`: all of those count, by the latest use of any, and one that cannot be
/// read keeps them all, as on a runner.
fn candidate(
    with: &Clears<'_>,
    one: &Clearable,
    ended: bool,
    open: &OpenNow,
    events: &dyn Fn() -> io::Result<Vec<Event>>,
    now: Timestamp,
) -> Result<(Candidate, Vec<PathBuf>), InUse> {
    let folder = &one.folder;
    let unread = || InUse::NotKnown("its build outputs were not read".to_owned());
    let ignored = with.ignored.get(folder).ok_or_else(unread)?;
    let (root, outputs) = measure::outputs(with.plane, folder, ignored).ok_or_else(unread)?;
    if outputs.is_empty() {
        return Err(InUse::Changed);
    }
    let reached_base = match one.reached_base {
        ReachedBase::No => false,
        ReachedBase::Yes => true,
        ReachedBase::IfCommitted => one
            .branch
            .as_deref()
            .is_some_and(|branch| committed_on(with.plane, folder, branch, with.isolation)),
    };
    if ended {
        // Nobody is there to ask it of, and in doubt the outputs stay.
        events()
            .map_err(|why| InUse::NotKnown(format!("the event log could not be read: {why}")))?;
    }
    let because = if ended {
        ClearedBecause::ChatEnded
    } else {
        ClearedBecause::Pressure
    };
    let used_after = before(now, with.limits.unused_after);
    let mut candidate = Candidate {
        folder: folder.clone(),
        reached_base,
        ended,
        open: false,
        unused_since: Timestamp::MIN,
        bytes: 0,
    };
    let mut paths = Vec::new();
    for (path, kind) in outputs {
        if !takes(because, reached_base, kind) {
            continue;
        }
        let used = last_used(with.plane, folder, &root, (&path, kind))
            .ok()
            .and_then(|used| Timestamp::from_nanosecond(used).ok());
        let used = match used {
            Some(used) => used,
            None if ended => return Err(unread()),
            // One gone, or that cannot be read, is `clear`'s to refuse: it is not offered.
            None => continue,
        };
        if !ended && used.as_nanosecond() > used_after {
            continue;
        }
        candidate.unused_since = candidate.unused_since.max(used);
        let below = path.strip_prefix(&root).ok().and_then(Path::to_str);
        let bytes = below.and_then(|below| with.sizes.output(folder, below));
        candidate.bytes = candidate.bytes.saturating_add(bytes.unwrap_or(0));
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(InUse::Changed);
    }
    if ended {
        return Ok((candidate, paths));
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
        candidate.open = true;
        candidate.unused_since = candidate.unused_since.max(since);
    }
    Ok((candidate, paths))
}

/// **One due folder's clearing, for `because`**: what went, in bytes as last measured, `None` where
/// nothing did.
fn clear_one(
    with: &Clears<'_>,
    one: &Clearable,
    reached_base: bool,
    paths: &[PathBuf],
    (due, because): (&Due, ClearedBecause),
    now: Timestamp,
) -> Option<u64> {
    let folder = &one.folder;
    let for_ended = because == ClearedBecause::ChatEnded;
    // At the floor an ended chat's outputs do not wait the hour.
    let limits = Limits {
        unused_after: if due.early {
            Duration::ZERO
        } else {
            with.limits.unused_after
        },
        ..with.limits.clone()
    };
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
        // The records first: a chat that starts while they are read is in the answer after them.
        let left = for_ended.then(|| OnAComputer::read(with.plane));
        let now = (with.who)();
        if let Some(left) = left
            && !left.is_some_and(|left| left.ended(with.plane, &now).contains(folder))
        {
            // Its chat was opened again meanwhile, or that cannot be told.
            return OpenNow::not_known();
        }
        *open.borrow_mut() = Some(now.clone());
        now
    };
    let cleared = clear(
        with.plane,
        &Clearing {
            folder,
            because,
            reached_base,
            branch: &branch,
            base: &base,
            title: None,
            last_commit: &last_commit,
            trigger: if for_ended {
                Trigger::ChatClosed
            } else {
                with.trigger
            },
            keep: &one.linked_into,
            who: &who,
            events: with.events,
            clocks: with.clocks,
            mounts: with.mounts,
            records: with.records,
            limits: &limits,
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
