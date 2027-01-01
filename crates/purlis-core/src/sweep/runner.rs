// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner clears its chats' build outputs by itself** (#10748, ADR 0078, `docs/disk.md`),
//! with no desktop linked: what `purlis serve` gives its session host
//! ([`purlis_host::Hosting::clearing_with`]).
//!
//! **A look** ([`OnARunner::look`]) reads how much space is free, then which folders may go and in
//! what order ([`super::order`]), and clears each through [`super::clear`], asking
//! [`super::may_clear`] first. The first look of a host also settles the clearings the last one
//! left half done. Every number is [`Limits`]', worked out for the runner's own disk.
//!
//! **Where the disk is still low then**, the caches of its idle projects go ([`super::caches`],
//! #10751), with no chat starting in one while its own go. An age of a month is told only by a
//! clock this host has seen steady for a while ([`super::clocks`]), so the one look over a stopped
//! home clears none.
//!
//! **Only the project copies purlis keeps here are read**: each is a real folder named by a
//! project's id in the host's own projects folder ([`purlis_host::ChatsHere::projects`]). Nothing
//! else of the machine is listed, measured or cleared, which on an SSH host is the person's.
//!
//! **A folder itself goes only when its desktop asks**, with the commit it has fetched of it
//! (#10328, the `fetched` module here).
//!
//! **Every doubt keeps the outputs**: a folder, a claim, a link or an event log that cannot be
//! read, a chat with no folder known, a project another version's host still runs a chat in. Free
//! space that cannot be read is not low.
//!
//! **A look also makes room for one send of code or one start** (#10752, [`room`]): the same look,
//! which then counts what is free without the bytes that send needs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::Duration;

use jiff::Timestamp;
use purlis_host::{ChatsHere, OpenHere};

use super::clearing::{self, Clearing, OpenChat, OpenNow};
use super::clocks::Steady;
use super::ended::{self, folder_at};
use super::intent::{MarkFile, StateRecords, last_step};
use super::order::{Candidate, Due, Room, order};
use super::removed::Clocks;
use super::{
    CACHES_CLEARED_KIND, CLEARED_KIND, Cleared, ClearedBecause, Folder, LastCommit, Limits, Step,
    Trigger, caches, here,
};
use crate::background::Background;
use crate::dispatchplace::OpenChats;
use crate::eventlog::turns::Turns;
use crate::eventlog::{self, Entry, Retention};
use crate::finished;
use crate::forge::budget::{SystemClock, Time};
use crate::hookchannel::EventLog;
use crate::measure::{self, Kind, Measure, Volume, sizes::Sizes};
use crate::piececlaim::Live;
use crate::reposmodel::Pressure;
use crate::worktree::{self, git, standing};

mod fetched;
mod holders;
mod room;

/// The real `du`, in the background class.
struct Du;

impl Measure for Du {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        measure::du::walk(&Background::here(), paths)
    }
}

/// Where a project's app state is, made where it is not yet.
pub type StateOf = dyn Fn(&Path) -> Result<PathBuf, String> + Send + Sync;

/// **What a runner clears with** (see the module).
pub struct OnARunner {
    with: With,
    limits: Limits,
    /// Had by a look, or by a request for a folder: one of them at a time.
    turn: fetched::Turn,
    seen: Mutex<Seen>,
    /// Where the chats' turns stand, as the event log said it last.
    turns: Mutex<Turns>,
    /// Whether an age can be told, from the first look on.
    steady: Mutex<Option<Steady>>,
    /// Held while caches are judged and deleted: one look at a time does.
    clears_caches: Mutex<()>,
    /// What holds the disk, as it was measured last (#10752).
    holders: holders::Holders,
    /// Whether what goes is deleted before the look ends, and not after it by the deleting child.
    deletes_here: bool,
}

/// **What one look over a home nobody runs in did** ([`OnARunner::look_once`], #10754).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked {
    /// The bytes that went.
    pub cleared: u64,
    /// Whether build outputs stayed that only a low disk clears, or that could not be read or
    /// cleared.
    pub more: bool,
    /// When the first of an ended chat's outputs will have been unused for long enough, where
    /// some are not yet.
    pub again: Option<Timestamp>,
    /// Whether something cleared could not be deleted, so its space did not come.
    pub undeleted: bool,
}

/// What an [`OnARunner`] reads and writes through.
pub struct With {
    /// Where every version of the session host keeps its own folder.
    pub config: PathBuf,
    /// purlis's data home, which holds its projects' caches; none are cleared where there is none.
    pub data: Option<PathBuf>,
    /// Each clearing is written here, and the chats' turns are read from here.
    pub log: EventLog,
    pub time: Arc<dyn Time>,
    pub volume: Arc<dyn Volume>,
    pub measure: Arc<dyn Measure>,
    pub state_of: Box<StateOf>,
}

/// What one look leaves the next.
struct Seen {
    pressure: Pressure,
    /// The projects whose half done clearings this host settled, each with what it holds.
    projects: HashMap<PathBuf, Project>,
    /// The bytes cleared so far.
    cleared: u64,
    /// Whether outputs stayed that another look may clear: the disk had room again, or they could
    /// not be cleared.
    left: bool,
}

struct Project {
    state: PathBuf,
    /// When this host first saw it.
    since: Timestamp,
    /// When its half done clearings were last settled.
    settled: Timestamp,
    /// Hands what was cleared to the deleting child; none deletes it here.
    deleting: Option<here::Deleting>,
    /// When a folder is worth reading again, and whether its chats had ended as that was said.
    again: HashMap<Folder, (bool, Timestamp)>,
    /// The folders whose outputs may go once unused for long enough: whether their chats had
    /// ended, and when that is.
    waiting: HashMap<Folder, (bool, Timestamp)>,
    /// The folders whose outputs were kept for something that could not be read.
    unread: BTreeSet<Folder>,
    measured: HashMap<Folder, Measured>,
}

/// A folder's outputs as they were measured.
struct Measured {
    /// Which they were, and the last use of any of them.
    of: (Vec<PathBuf>, Timestamp),
    bytes: BTreeMap<String, u64>,
}

/// A folder with build outputs that may go, as a look read it.
struct Read {
    folder: Folder,
    /// Those of its build outputs a clearing may take.
    outputs: Vec<(PathBuf, Kind)>,
    bytes: BTreeMap<String, u64>,
    candidate: Candidate,
}

/// Where the links in each folder of a workspace point; `None` where one could not be read.
type Links = Option<Vec<(Folder, Vec<PathBuf>)>>;

/// A project as one look works in it.
struct At<'a> {
    host: &'a dyn ChatsHere,
    plane: &'a Path,
    now: Timestamp,
}

impl OnARunner {
    /// This machine's: its clock, its disk and `du`, with its host's folders in `config`, each
    /// clearing written to `log`. It needs nobody's yes (D-DISK-5).
    pub fn here(config: PathBuf, log: EventLog) -> Self {
        Self::with(With {
            config,
            data: crate::datahome::root(),
            log,
            time: Arc::new(SystemClock::new()),
            volume: Arc::new(measure::volume::ThisMachine),
            measure: Arc::new(Du),
            state_of: Box::new(crate::appstate::made),
        })
    }

    /// [`OnARunner::here`], through what a test gives it.
    pub fn with(with: With) -> Self {
        Self {
            turn: fetched::Turn::on(Arc::clone(&with.time)),
            with,
            limits: Limits::default(),
            seen: Mutex::new(Seen {
                pressure: Pressure::Off,
                projects: HashMap::new(),
                cleared: 0,
                left: false,
            }),
            turns: Mutex::default(),
            steady: Mutex::default(),
            clears_caches: Mutex::default(),
            holders: holders::Holders::default(),
            deletes_here: false,
        }
    }

    /// The same, for one look by a process that ends with it: what goes is deleted in the look.
    pub fn deleting_here(self) -> Self {
        Self {
            deletes_here: true,
            ..self
        }
    }

    /// **One look, and what it did** (#10754): [`purlis_host::Clears::look`] itself, for a home
    /// whose own host is stopped.
    pub fn look_once(&self, host: &dyn ChatsHere) -> Looked {
        purlis_host::Clears::look(self, host);
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = |ended: bool| {
            seen.projects
                .values()
                .flat_map(|project| project.waiting.values())
                .filter(move |(then, _)| *then == ended)
                .map(|(_, at)| *at)
        };
        let more = if seen.pressure.is_on() {
            seen.left
                || waiting(false).next().is_some()
                || seen
                    .projects
                    .values()
                    .any(|project| !project.unread.is_empty())
        } else {
            seen.projects.keys().any(|plane| has_outputs(plane))
        };
        Looked {
            cleared: seen.cleared,
            more,
            again: waiting(true).min(),
            undeleted: seen.projects.iter().any(|(plane, project)| {
                coming(&records(plane, &project.state), Timestamp::MIN) > 0
            }),
        }
    }

    fn now(&self) -> Option<Timestamp> {
        i64::try_from(self.with.time.wall())
            .ok()
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
    }

    /// One look at every project copy in `root`. One `making` room for so many bytes looks only
    /// while the disk is short of it, and leaves that much free as well. Answers where what it
    /// cleared is still to be deleted.
    fn look_in(
        &self,
        host: &dyn ChatsHere,
        root: &Path,
        now: Timestamp,
        making: Option<u64>,
    ) -> room::Coming {
        // At every look, so one that jumps between two is seen.
        let clocks_agree = self
            .steady
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| Steady::begun(&*self.with.time, &self.limits))
            .agree(&*self.with.time, &self.limits);
        let planes = project_copies(root);
        if planes.is_empty() {
            return Vec::new();
        }
        let turn = self.turn.wait();
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        // The look it waited for may have made the room, and nothing makes room for what is
        // larger than the disk.
        if let Some(needs) = making
            && (self.short_of(root, needs).is_none() || !self.could_hold(root, needs))
        {
            return Vec::new();
        }
        let needs = making.unwrap_or(0);
        let Seen {
            pressure,
            projects,
            cleared: gone,
            left,
        } = &mut *seen;
        projects.retain(|plane, _| planes.contains(plane));
        for plane in &planes {
            if !projects.contains_key(plane)
                && let Some(project) = self.taken_up(plane, now)
            {
                projects.insert(plane.clone(), project);
            }
        }
        // One whose app state cannot be made is not looked at.
        *left |= projects.len() < planes.len();
        // A deletion that failed is tried again, for its space has not come.
        for (plane, project) in projects.iter_mut() {
            if after(project.settled, self.limits.measure_closed_every) <= now && {
                let records = records(plane, &project.state);
                coming(&records, Timestamp::MIN) > 0 || fetched::left_half_done(&records)
            } {
                self.settle(plane, project, now);
            }
        }
        let free = self.with.volume.free(root);
        let was = std::mem::replace(pressure, Pressure::Off);
        // What this look goes by; what it leaves the next is the disk's own.
        let mut judged = Pressure::Off;
        match &free {
            Ok((free, size)) => {
                *pressure = Pressure::next(*free, *size, &was, &self.limits);
                judged = Pressure::next(free.saturating_sub(needs), *size, &was, &self.limits);
            }
            Err(why) => tracing::warn!("purlis: this runner's free space is not known: {why}"),
        }
        // Whoever waits for room is told by what is there now, not by what the last look put off.
        if *pressure != was || making.is_some() {
            for project in projects.values_mut() {
                project.again.clear();
            }
        }

        let at_the_floor = *pressure == Pressure::Floor;
        let pressure = &judged;
        let mut cleared_some = false;
        let mut each: Vec<(PathBuf, Read)> = Vec::new();
        for (plane, project) in projects.iter_mut() {
            if self.runs_elsewhere(plane) {
                *left = true;
                continue;
            }
            let at = At { host, plane, now };
            for read in self.read(&at, project, pressure) {
                each.push((plane.clone(), read));
            }
        }
        // One order over every project here: they share the disk.
        let candidates: Vec<Candidate> = each
            .iter()
            .map(|(plane, read)| Candidate {
                folder: across(plane, &read.folder),
                ..read.candidate.clone()
            })
            .collect();
        let mut links: HashMap<(PathBuf, String), Links> = HashMap::new();
        for due in order(&candidates, pressure, &self.limits, now) {
            let low = pressure.is_on() && self.is_short(root, projects, now, needs);
            let Some(because) = due.reason(|| low) else {
                *left = true;
                continue;
            };
            if !super::may_clear(pressure, because) {
                continue;
            }
            let Some((plane, read)) = each
                .iter()
                .find(|(plane, read)| across(plane, &read.folder) == due.folder)
            else {
                continue;
            };
            let Some(project) = projects.get_mut(plane) else {
                continue;
            };
            let links = links
                .entry((plane.clone(), read.folder.ws.clone()))
                .or_insert_with(|| links_of(plane, &read.folder.ws));
            let at = At { host, plane, now };
            let cleared = self.clear(&at, project, read, (&due, low), links);
            cleared_some |= !cleared.entries.is_empty();
            *gone += cleared.bytes;
            *left |= !cleared.refused.is_empty();
            // What stayed is tried again after a while, not at every look.
            let wait = if cleared.refused.is_empty() {
                self.limits.unused_after
            } else {
                self.limits.measure_closed_every
            };
            project.again.insert(
                read.folder.clone(),
                (read.candidate.ended, after(now, wait)),
            );
            project.measured.remove(&read.folder);
        }
        if cleared_some {
            self.holders.forget();
        } else if at_the_floor {
            // Known by the time a send or a start is refused for it.
            self.held_by(root, false);
        }
        let coming_in = self.coming_in(projects, now);
        // Caches are deleted here and not by the deleting child, which takes a while: a send or a
        // start that asks for room meanwhile waits for none of it. It makes room of build outputs
        // alone (D-DISK-8).
        drop(seen);
        // Nor does a folder whose work is fetched: caches are no part of what the turn is for.
        drop(turn);
        if clocks_agree && making.is_none() {
            let bytes = self.clear_caches(host, (root, &planes), &coming_in, pressure, now);
            if bytes > 0 {
                self.holders.forget();
                self.seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .cleared += bytes;
            }
        }
        coming_in
    }

    /// **The caches of the idle projects here, cleared** where the disk is still low once the build
    /// outputs that may go went. The bytes that went.
    fn clear_caches(
        &self,
        host: &dyn ChatsHere,
        (root, planes): (&Path, &BTreeSet<PathBuf>),
        coming_in: &room::Coming,
        pressure: &Pressure,
        now: Timestamp,
    ) -> u64 {
        let Some(data) = &self.with.data else {
            return 0;
        };
        // A look that comes while another deletes caches leaves them to it.
        let _alone = match self.clears_caches.try_lock() {
            Ok(alone) => alone,
            Err(TryLockError::Poisoned(alone)) => alone.into_inner(),
            Err(TryLockError::WouldBlock) => return 0,
        };
        let nobody = |project: &Path| -> Result<caches::Closed, String> {
            if !planes.contains(project) {
                return Err("this host does not keep the project".to_owned());
            }
            // No chat starts there from here until its caches went.
            let held = host
                .hold(project)
                .ok_or("a chat of the project is starting")?;
            let known = host.known();
            // Asked after who is open: a chat closed between the two may write until it has gone.
            let open = !host.open(project).is_empty()
                || !host.leaving(project).is_empty()
                || known
                    .iter()
                    .any(|chat| chat.project_path == project && !chat.ended);
            if open || self.runs_elsewhere(project) {
                return Err("chats of the project are open, or may be".to_owned());
            }
            Ok(held)
        };
        let went = caches::clear(
            &caches::Clears {
                data,
                now,
                limits: &self.limits,
                nobody: &nobody,
                stopped: &|| false,
                heard: &|went| self.caches_written(went),
            },
            pressure,
            &mut || self.room(root, coming_in),
        );
        went.iter().map(|one| one.bytes).sum()
    }

    /// The line of a project's caches that went, in this runner's event log.
    fn caches_written(&self, went: &caches::Went) {
        let written = self.with.log.write(Entry::Audited {
            plane: went.project.clone(),
            number: None,
            kind: CACHES_CLEARED_KIND.to_owned(),
            body: went.body(),
        });
        if let Err(why) = written {
            tracing::warn!("purlis: a clearing of caches is not in the event log: {why}");
        }
    }

    /// **Whether more must go**, asked before each clearing the disk alone asks for, with `needs`
    /// bytes to spare.
    fn is_short(
        &self,
        root: &Path,
        projects: &HashMap<PathBuf, Project>,
        now: Timestamp,
        needs: u64,
    ) -> bool {
        self.room(root, &self.coming_in(projects, now))
            .is_ok_and(|room| {
                let free = room.free.saturating_sub(needs);
                Room { free, ..room }.is_short(&self.limits)
            })
    }

    /// The room on the runner's disk, with what this host cleared and is not deleted yet.
    fn room(&self, root: &Path, coming_in: &room::Coming) -> io::Result<Room> {
        let (free, size) = self.with.volume.free(root)?;
        let coming = room::bytes_of(coming_in);
        Ok(Room { free, coming, size })
    }

    /// Where what was cleared is still to be deleted.
    fn coming_in(&self, projects: &HashMap<PathBuf, Project>, now: Timestamp) -> room::Coming {
        projects
            .iter()
            .map(|(plane, project)| {
                // What this host took up or cleared a while ago and is still there is not coming.
                let lately = before(now, self.limits.measure_closed_every);
                let from = if project.since > lately {
                    Timestamp::MIN
                } else {
                    lately
                };
                (plane.clone(), project.state.clone(), from)
            })
            .collect()
    }

    /// **The project at `plane`, first seen by this host**: the clearings the last host left half
    /// done are settled, and what they cleared is deleted. `None` where its app state cannot be
    /// made, so nothing could be recorded: tried again at the next look.
    fn taken_up(&self, plane: &Path, now: Timestamp) -> Option<Project> {
        let state = match (self.with.state_of)(plane) {
            Ok(state) => state,
            Err(why) => {
                tracing::warn!(
                    "purlis: no build outputs are cleared in {}: {why}",
                    plane.display()
                );
                return None;
            }
        };
        let deleting = crate::appstate::data_home(plane)
            .filter(|_| !self.deletes_here)
            .and_then(|data| here::Deleting::start(&data, &state, Arc::new(|| {})));
        let mut project = Project {
            state,
            since: now,
            settled: now,
            deleting,
            again: HashMap::new(),
            waiting: HashMap::new(),
            unread: BTreeSet::new(),
            measured: HashMap::new(),
        };
        self.settle(plane, &mut project, now);
        Some(project)
    }

    /// Settles the clearings and the removals of a project that were left half done, and deletes
    /// what they took.
    fn settle(&self, plane: &Path, project: &mut Project, now: Timestamp) {
        project.settled = now;
        let state = &project.state;
        let records = records(plane, state);
        let workspaces: Vec<String> = workspaces_of(plane);
        let queue = later(&project.deleting);
        here::with_trash_at(plane, state, queue, &*self.with.time, |trash| {
            let with = super::Recovering {
                records: &records,
                trash,
                limits: &self.limits,
                isolation: &git::Isolated::default(),
                // No Restore runs on a runner.
                restore: &|_, _| {},
                // A removal cut short is its own command's, but for the host's own, below.
                rolls_forward: false,
            };
            super::recover(plane, &workspaces, &with, now);
            super::removing::recovering::settle_fetched(plane, &workspaces, &with, now);
        });
    }

    /// Whether a host of another version still runs a chat in the project at `plane`, or that
    /// cannot be told: this host knows nothing of such a chat.
    fn runs_elsewhere(&self, plane: &Path) -> bool {
        crate::homeprojects::Homes::runs_elsewhere_in(
            &self.with.config,
            std::slice::from_ref(&plane.into()),
        )
        .unwrap_or_else(|why| {
            tracing::warn!(
                "purlis: no build outputs are cleared in {}: {why}",
                plane.display()
            );
            true
        })
    }

    /// **The folders of a project with build outputs that may go**: those whose chats ended, and,
    /// while the disk is low, every other.
    fn read(&self, at: &At<'_>, project: &mut Project, pressure: &Pressure) -> Vec<Read> {
        let open = at.host.open(at.plane);
        let ended = ended::folders(at.plane, &known(at), &self.open_now(&open, at.now));
        let mut folders = ended.clone();
        if pressure.is_on() {
            for ws in workspaces_of(at.plane) {
                match finished::folders(at.plane, &ws) {
                    Ok(listed) => {
                        folders.extend(listed.folders.into_iter().filter(|(_, gone)| !gone).map(
                            |(folder, _)| Folder {
                                ws: ws.clone(),
                                repo: folder.repo,
                                piece: folder.piece,
                            },
                        ))
                    }
                    Err(why) => tracing::warn!("purlis: {ws}'s folders could not be read: {why}"),
                }
            }
        }
        project.again.retain(|folder, _| folders.contains(folder));
        project.waiting.clear();
        project.unread.clear();
        project
            .measured
            .retain(|folder, _| folders.contains(folder));
        folders
            .into_iter()
            .filter_map(|folder| {
                let ended = ended.contains(&folder);
                if let Some((then, again)) = project.again.get(&folder)
                    && *then == ended
                    && *again > at.now
                {
                    return None;
                }
                match self.read_one(at, project, &folder, ended, &open, pressure) {
                    Ok(read) => Some(read),
                    Err(again) => {
                        project.again.insert(folder, (ended, again));
                        None
                    }
                }
            })
            .collect()
    }

    /// One folder, or when it is worth reading again.
    fn read_one(
        &self,
        at: &At<'_>,
        project: &mut Project,
        folder: &Folder,
        ended: bool,
        open: &[OpenHere],
        pressure: &Pressure,
    ) -> Result<Read, Timestamp> {
        let later = after(at.now, self.limits.unused_after);
        // Until all of it is read.
        project.unread.insert(folder.clone());
        let isolation = git::Isolated::default();
        let listed = clearing::listed(at.plane, folder, &isolation).map_err(|why| {
            tracing::warn!(folder = %folder.piece, "purlis: its build outputs are kept: {why}");
            later
        })?;
        // Only what the disk's need alone clears asks whether its commits reached their base.
        let reached_base = !listed.is_empty() && pressure.is_on() && reached_base(at.plane, folder);
        let because = if ended {
            ClearedBecause::ChatEnded
        } else {
            ClearedBecause::Pressure
        };
        let outputs: Vec<(PathBuf, Kind)> = listed
            .into_iter()
            .filter(|(_, kind)| clearing::takes(because, reached_base, pressure.is_on(), *kind))
            .collect();
        if outputs.is_empty() {
            project.unread.remove(folder);
            return Err(later);
        }
        let root = worktree::path_for(at.plane, &folder.ws, &folder.repo, &folder.piece)
            .map_err(|_| later)?;
        // The latest use of any of them: one that cannot be read keeps them all.
        let used = outputs
            .iter()
            .map(|(path, kind)| clearing::last_used(at.plane, folder, &root, (path, *kind)).ok())
            .collect::<Option<Vec<i128>>>()
            .and_then(|each| each.into_iter().max())
            .and_then(|used| Timestamp::from_nanosecond(used).ok())
            .ok_or(later)?;
        let unused_since = if ended {
            used
        } else {
            // Its open chats must be idle too, and count from their last turn.
            let unused = clearing::unused(
                at.plane,
                folder,
                &self.open_now(open, at.now),
                &|| self.events(),
                Clocks::Agree,
                &self.limits,
                at.now,
            )
            .map_err(|_| after(at.now, self.limits.measure_closed_every))?;
            unused.since.map_or(used, |since| since.max(used))
        };
        project.unread.remove(folder);
        let mut candidate = Candidate {
            folder: folder.clone(),
            reached_base,
            ended,
            unused_since,
            bytes: 0,
        };
        // Measured only where it may go now: a walk of a large `target/` is slow.
        if order(
            std::slice::from_ref(&candidate),
            pressure,
            &self.limits,
            at.now,
        )
        .is_empty()
        {
            let then = after(unused_since, self.limits.unused_after);
            project.waiting.insert(folder.clone(), (ended, then));
            return Err(then);
        }
        let paths: Vec<PathBuf> = outputs.iter().map(|(path, _)| path.clone()).collect();
        let of = (paths.clone(), used);
        let bytes = match project.measured.get(folder) {
            Some(measured) if measured.of == of => measured.bytes.clone(),
            _ => {
                let bytes =
                    measure::folder(&*self.with.measure, &root, &outputs).output_bytes(&root);
                let measured = Measured {
                    of,
                    bytes: bytes.clone(),
                };
                project.measured.insert(folder.clone(), measured);
                bytes
            }
        };
        candidate.bytes = bytes.values().sum();
        Ok(Read {
            folder: folder.clone(),
            outputs,
            bytes,
            candidate,
        })
    }

    /// Clears what `read` found, as `due` says, and writes what went in the event log.
    fn clear(
        &self,
        at: &At<'_>,
        project: &Project,
        read: &Read,
        (due, low): (&Due, bool),
        links: &Links,
    ) -> Cleared {
        let folder = &read.folder;
        // The disk may have room again since they were read.
        let outputs: Vec<PathBuf> = read
            .outputs
            .iter()
            .filter(|(_, kind)| {
                clearing::takes(due.because, read.candidate.reached_base, low, *kind)
            })
            .map(|(path, _)| path.clone())
            .collect();
        if outputs.is_empty() {
            return Cleared::default();
        }
        let kept = |why: &str| {
            tracing::warn!(folder = %folder.piece, "purlis: its build outputs are kept: {why}");
            Cleared {
                refused: outputs
                    .iter()
                    .map(|path| (path.clone(), clearing::NotCleared::Unread(why.to_owned())))
                    .collect(),
                ..Cleared::default()
            }
        };
        let Some(links) = links else {
            return kept("another folder may link into them, and one could not be read");
        };
        let keep: Vec<PathBuf> = links
            .iter()
            .filter(|(from, _)| from != folder)
            .flat_map(|(_, into)| into.iter().cloned())
            .collect();
        let Ok(root) = worktree::path_for(at.plane, &folder.ws, &folder.repo, &folder.piece) else {
            return kept("its folder is not one purlis names");
        };
        // An ended chat's outputs do not wait the hour at the floor.
        let limits = Limits {
            unused_after: if due.early {
                Duration::ZERO
            } else {
                self.limits.unused_after
            },
            ..self.limits.clone()
        };
        // No chat starts there from the moment who is open is asked until the outputs have moved.
        let held: RefCell<Option<Box<dyn Send>>> = RefCell::new(None);
        let who = || {
            *held.borrow_mut() = at.host.hold(&root);
            if held.borrow().is_none() || self.runs_elsewhere(at.plane) {
                return not_known();
            }
            let open = at.host.open(at.plane);
            let came_back = read.candidate.ended && stands_in(at.plane, &open, folder);
            if came_back {
                return not_known();
            }
            self.open_now(&open, at.now)
        };
        let let_go = |_: &Folder, _: u64| drop(held.borrow_mut().take());
        let mut sizes = Sizes::none();
        sizes.set_outputs(folder, read.bytes.clone());
        let (branch, base, last_commit) = self.stood_at(at.plane, folder);
        let records = records(at.plane, &project.state);
        let mounts = super::mounts::on_this_machine();
        let cleared = here::with_trash_at(
            at.plane,
            &project.state,
            later(&project.deleting),
            &*self.with.time,
            |trash| {
                let trash = trash?;
                Some(super::clear(
                    at.plane,
                    &Clearing {
                        folder,
                        because: due.because,
                        reached_base: read.candidate.reached_base,
                        low,
                        branch: &branch,
                        base: &base,
                        title: None,
                        last_commit: &last_commit,
                        trigger: match due.because {
                            ClearedBecause::ChatEnded => Trigger::ChatClosed,
                            _ => Trigger::Timer,
                        },
                        keep: &keep,
                        who: &who,
                        events: &|| self.events(),
                        clocks: Clocks::Agree,
                        mounts: &*mounts,
                        records: &records,
                        limits: &limits,
                        trash,
                        sizes: Some(&sizes),
                        isolation: &git::Isolated::default(),
                        heard: &let_go,
                    },
                    &outputs,
                    at.now,
                ))
            },
        );
        drop(held.take());
        let Some(cleared) = cleared else {
            return kept("this machine has no trash for them");
        };
        for (path, why) in &cleared.refused {
            tracing::info!(path = %path.display(), "purlis: a build output is kept: {why}");
        }
        if !cleared.entries.is_empty() {
            self.written(at.plane, folder, due.because, cleared.bytes);
        }
        cleared
    }

    /// The clearing's line in this runner's event log.
    fn written(&self, plane: &Path, folder: &Folder, because: ClearedBecause, bytes: u64) {
        let written = self.with.log.write(Entry::Audited {
            plane: plane.to_owned(),
            number: None,
            kind: CLEARED_KIND.to_owned(),
            body: serde_json::json!({
                "project": plane.file_name().and_then(|id| id.to_str()),
                "folder": folder,
                "why": because,
                "bytes": bytes,
            }),
        });
        if let Err(why) = written {
            tracing::warn!("purlis: a clearing is not in the event log: {why}");
        }
    }

    /// The folder's branch, the branch it was cut from and its last commit, each empty where it
    /// is not known.
    fn stood_at(&self, plane: &Path, folder: &Folder) -> (String, String, LastCommit) {
        let mut last = LastCommit {
            sha: String::new(),
            subject: String::new(),
            at: String::new(),
        };
        let Some(branch) = branch_of(plane, folder) else {
            return (String::new(), String::new(), last);
        };
        let Ok(clone) = worktree::clone_folder(plane, &folder.ws, &folder.repo) else {
            return (branch, String::new(), last);
        };
        let base = worktree::recorded_base(&clone, &branch).unwrap_or_default();
        if let Some(commit) =
            crate::glrefresh::last_commit_of(&clone, &branch, self.limits.last_commit_bytes)
        {
            last = LastCommit {
                sha: commit.sha,
                subject: commit.subject,
                at: commit.at.to_string(),
            };
        }
        (branch, base, last)
    }

    /// What says where each chat's turns stand, as the event log is now.
    fn events(&self) -> io::Result<Vec<eventlog::Event>> {
        let recorder = self
            .with
            .log
            .recorder()
            .ok_or_else(|| io::Error::other("this runner has no event log"))?;
        let dir = recorder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .log_written_in()
            .to_owned();
        self.turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now(&dir)
    }

    /// Who is open, as [`clearing::unused`] asks it. A chat with no folder known may stand in
    /// any; one open for less than the hour is given no id, so it holds the folder it stands in
    /// whatever an earlier run of it did.
    fn open_now(&self, open: &[OpenHere], at: Timestamp) -> OpenNow {
        // The log holds every event of this long, so a chat open for longer with no finish there
        // ended its last turn before.
        let kept = Retention::DEFAULT.keep;
        let mut now = OpenNow {
            open: OpenChats::nobody(),
            chats: Vec::new(),
        };
        let mut live = Vec::new();
        for chat in open {
            let Some(cwd) = &chat.cwd else {
                return not_known();
            };
            match &chat.id {
                Some(id) => live.push(Live {
                    id: id.clone(),
                    chat: Some(chat.number),
                    back: true,
                    title: None,
                }),
                None => now.open.unnamed = true,
            }
            now.open.stand_at.push(cwd.clone());
            now.chats.push(OpenChat {
                id: chat
                    .id
                    .clone()
                    .filter(|_| chat.open_for >= self.limits.unused_after),
                at: cwd.clone(),
                builds: chat.builds,
                idle_since: (chat.open_for >= kept).then(|| before(at, kept)),
            });
        }
        now.open.live = Some(live);
        now
    }
}

/// **One look over this home, whose own host is stopped** (#10754): what the short-lived container
/// that clears it runs. `config` is where every version of that host kept its own folder, and
/// `projects` where they keep the project copies. Whoever runs it keeps the runner stopped.
pub fn look_at_a_stopped_home(config: PathBuf, projects: PathBuf) -> Looked {
    let hosts = crate::homeprojects::host_folders(&config)
        .inspect_err(|why| tracing::warn!("purlis: {why}"))
        .ok();
    let nobody = purlis_host::NobodyHere::in_a_home(Some(projects), hosts.as_deref());
    OnARunner::here(config, EventLog::on_this_machine())
        .deleting_here()
        .look_once(&nobody)
}

impl purlis_host::Clears for OnARunner {
    fn fetched(
        &self,
        host: &dyn ChatsHere,
        project: &Path,
        asked: &purlis_session_protocol::session::FetchedFolder,
    ) -> purlis_session_protocol::session::FolderCameTo {
        self.let_folder_go(host, project, asked)
    }

    fn look(&self, host: &dyn ChatsHere) -> Duration {
        match (root_of(host), self.now()) {
            (Some(root), Some(now)) => {
                self.look_in(host, &root, now, None);
            }
            (None, _) => {}
            (_, None) => tracing::warn!("purlis: this machine's clock reads no time"),
        }
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.pressure.is_on() {
            self.limits.measure_at_most_every
        } else {
            self.limits.free_space_every
        }
    }

    fn short(&self, projects: &Path, needs: u64) -> Option<purlis_host::Short> {
        self.short_of(projects, needs)
    }

    fn make_room(&self, host: &dyn ChatsHere, needs: u64, within: Duration) {
        self.makes_room(host, needs, within);
    }

    fn holders(&self, projects: &Path) -> Option<Vec<purlis_session_protocol::session::Holder>> {
        match std::fs::canonicalize(projects) {
            Ok(projects) => self.held_by(&projects, false),
            Err(_) => Some(Vec::new()),
        }
    }

    fn disk_held(
        &self,
        projects: &Path,
        measure: bool,
    ) -> purlis_session_protocol::session::DiskHeld {
        let read = self.with.volume.free(projects).ok();
        let read = read.filter(|(_, size)| *size > 0);
        let holders = if measure {
            std::fs::canonicalize(projects)
                .ok()
                .and_then(|projects| self.held_by(&projects, true))
        } else {
            self.holders.last()
        };
        purlis_session_protocol::session::DiskHeld {
            free: read.map(|(free, _)| free),
            size: read.map(|(_, size)| size),
            holders,
        }
    }
}

/// Where `host` keeps its project copies.
fn root_of(host: &dyn ChatsHere) -> Option<PathBuf> {
    host.projects()
        .and_then(|root| std::fs::canonicalize(root).ok())
}

/// **The project copies in `root`**: each real folder there named by a project's id, never a
/// link.
fn project_copies(root: &Path) -> BTreeSet<PathBuf> {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.parse::<ulid::Ulid>().is_ok())
        })
        .map(|entry| entry.path())
        .collect()
}

/// Whether a branch folder of the project at `plane` holds build outputs, or that cannot be read.
fn has_outputs(plane: &Path) -> bool {
    let isolation = git::Isolated::default();
    workspaces_of(plane).into_iter().any(|ws| {
        let Ok(listed) = finished::folders(plane, &ws) else {
            return true;
        };
        listed.folders.into_iter().any(|(folder, gone)| {
            let folder = Folder {
                ws: ws.clone(),
                repo: folder.repo,
                piece: folder.piece,
            };
            !gone
                && clearing::listed(plane, &folder, &isolation).map_or(true, |all| !all.is_empty())
        })
    })
}

fn workspaces_of(plane: &Path) -> Vec<String> {
    super::sweeper::every_folder(plane)
        .workspaces()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// `folder` told apart from another project's of the same name, for one order over them all.
fn across(plane: &Path, folder: &Folder) -> Folder {
    Folder {
        ws: format!("{}/{}", plane.display(), folder.ws),
        ..folder.clone()
    }
}

fn after(at: Timestamp, wait: Duration) -> Timestamp {
    at.checked_add(wait).unwrap_or(Timestamp::MAX)
}

fn before(at: Timestamp, wait: Duration) -> Timestamp {
    at.checked_sub(wait).unwrap_or(Timestamp::MIN)
}

fn later(deleting: &Option<here::Deleting>) -> Option<&dyn super::Later> {
    deleting.as_ref().map(|queue| queue as &dyn super::Later)
}

fn records(plane: &Path, state: &Path) -> StateRecords {
    StateRecords::at(state)
        .with_project(&crate::names::state(plane))
        .with_plane(plane)
        .telling_no_one()
}

/// What was cleared since `from` and is not deleted yet, in bytes. Records that cannot be read
/// count nothing.
fn coming(records: &StateRecords, from: Timestamp) -> u64 {
    let from = u64::try_from(from.as_millisecond()).unwrap_or(0);
    records
        .marks()
        .unwrap_or_default()
        .iter()
        .filter(|(id, _)| id.timestamp_ms() >= from)
        .filter_map(|(_, file)| match file {
            MarkFile::Lines(lines) => Some(lines),
            MarkFile::Unreadable(_) => None,
        })
        .filter(|lines| {
            last_step(lines).is_some_and(|line| {
                matches!(line.step, Step::Cleared { .. } | Step::Deleting { .. })
            })
        })
        .flatten()
        .filter_map(|line| match &line.step {
            Step::Cleared { bytes, .. } => Some(*bytes),
            _ => None,
        })
        .sum()
}

fn stands_in(plane: &Path, open: &[OpenHere], folder: &Folder) -> bool {
    open.iter()
        .filter_map(|chat| chat.cwd.as_deref())
        .any(|cwd| folder_at(plane, cwd).as_ref() == Some(folder))
}

/// The chats this host knows were started in the project, ended or not.
fn known(at: &At<'_>) -> Vec<ended::Known> {
    at.host
        .known()
        .into_iter()
        .filter(|chat| chat.project_path == at.plane)
        .map(|chat| ended::Known {
            id: chat.chat,
            cwd: chat.cwd,
            ended: chat.ended,
        })
        .collect()
}

fn not_known() -> OpenNow {
    OpenNow {
        open: OpenChats {
            unknown: true,
            ..OpenChats::nobody()
        },
        chats: Vec::new(),
    }
}

fn branch_of(plane: &Path, folder: &Folder) -> Option<String> {
    worktree::list(plane, &folder.ws, &folder.repo)
        .ok()?
        .into_iter()
        .find(|piece| piece.piece == folder.piece)?
        .branch
}

/// `then` over git in `folder`, once its clone and its pointer are checked.
fn in_its_folder<T>(plane: &Path, folder: &Folder, then: impl FnOnce() -> T) -> Option<T> {
    crate::gitbroker::in_a_checked_folder_for(
        plane,
        (&folder.ws, &folder.repo, &folder.piece),
        &git::Isolated::default(),
        crate::gitbroker::Reaches::Local,
        then,
    )
    .ok()
}

/// **Whether the folder's commits reached its base.** A branch just cut is in its base too, but
/// it has no commits yet, and its work is all uncommitted: it counts as not there.
fn reached_base(plane: &Path, folder: &Folder) -> bool {
    let Some(branch) = branch_of(plane, folder) else {
        return false;
    };
    let landed = in_its_folder(plane, folder, || {
        standing::landed(plane, &folder.ws, &folder.repo, &folder.piece, &branch)
    });
    match landed {
        Some(standing::Landed::Yes { .. }) => {
            clearing::committed_on(plane, folder, &branch, &git::Isolated::default())
        }
        // Its own commits, which its base has as others.
        Some(standing::Landed::Carried { .. }) => true,
        Some(standing::Landed::No | standing::Landed::Unknown) | None => false,
    }
}

/// Where the links in every folder of `ws` point, so no output another folder links into goes.
fn links_of(plane: &Path, ws: &str) -> Links {
    let listed = finished::folders(plane, ws).ok()?;
    if !listed.unread.is_empty() {
        return None;
    }
    listed
        .folders
        .into_iter()
        .filter(|(_, gone)| !gone)
        .map(|(folder, _)| {
            let folder = Folder {
                ws: ws.to_owned(),
                repo: folder.repo,
                piece: folder.piece,
            };
            let at = worktree::path_for(plane, ws, &folder.repo, &folder.piece).ok()?;
            let into = in_its_folder(plane, &folder, || finished::link_targets(&at))??;
            Some((folder, into))
        })
        .collect()
}
