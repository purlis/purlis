// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The intent record, the mark's lock and the open marker** (A2.1, design §3.4): the real
//! [`Records`], [`StateRecords`], over `<state>/removing/`.
//!
//! - **One append-only file per mark** (R-101), `<state>/removing/<mark>.jsonl`, never
//!   rewritten. Each append reads the file's last byte first and writes `\n` before its line
//!   where the file does not end in one, then `sync_data`; the first also syncs the folder. A
//!   line counts only with its newline: a torn tail is dropped. An append the disk cuts short
//!   is taken back to the length the file had, so no half line is left.
//! - **A whole line that does not parse makes the mark unreadable** (R-102): its folder is set
//!   aside as `Unreadable`, and nothing automatic touches it ([`Records::unreadable_marks`]).
//! - **The open marker** (R-106) `<state>/removing/open/<ws>/<repo>/<piece>` holds the mark's
//!   id while a removal mark is open, by [`marks_its_folder`]'s rule; a chat's check is one
//!   `stat` ([`being_removed`]).
//! - **The mark's lock** (R-108) `<state>/removing/<mark>.lock`, an `flock` held by whichever
//!   process acts on the mark. Liveness is that lock alone: no pid and no clock is read.
//! - **[`recover`]'s first two jobs** (R-107, R-515): it rebuilds `open/` from the mark files,
//!   touching a marker only for a mark whose lock it can take, and it settles a mark left at
//!   `marked`, ending it `released`.
//! - **A full disk** (R-134): one reserve, `<state>/reserve`, of [`super::Limits::reserve`]
//!   bytes, made at a mark's first line. A write that fails for `ENOSPC` deletes the reserve and
//!   is tried once more; one that still fails stops the mark where it is, for recovery. No new
//!   mark is taken until the reserve is made again.
//! - **Private, and no link followed**: every folder is this user's alone and `0700`, every
//!   file `0600`, opened through its folder's held descriptor ([`PrivateDirectory`]).
//!
//! Every write goes through a [`Volume`], so a test sees each sync and plays a full disk. No
//! file here sleeps or reads the clock: a line's time is the one its writer was handed.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_same_user::PrivateDirectory;

use super::{
    BranchFate, Folder, IntentLine, Mark, Place, PlaceRoot, Records, Recovered, RemovedLine,
    STORE_V, Step, StepKind, Trigger, UnreadableMark, Unrecorded,
};
use crate::filelock::Held;

/// The folder of `<state>` the intent records are in.
pub const DIR: &str = "removing";

/// The folder of [`DIR`] the open markers are in.
pub const OPEN: &str = "open";

/// The reserve's file in `<state>`.
pub const RESERVE: &str = "reserve";

/// **A mark's restore record** in [`DIR`] (design §3.7): `<mark>.restore.jsonl`, Restore's own
/// file beside the mark's, which A2.2's `pending` retry reads (R-583).
pub fn restore_file(id: ulid::Ulid) -> String {
    format!("{id}.restore.jsonl")
}

/// **Where the store's writes go** (R-101, R-134): the disk, or a test's fake that counts each
/// sync and plays a disk with no room left.
pub trait Volume: Send + Sync {
    /// Appends `bytes` to `file`, opened to append. On a full disk it may write part of them
    /// before it fails.
    fn append(&self, file: &File, bytes: &[u8]) -> io::Result<()>;
    /// `file.sync_data()`.
    fn sync_data(&self, file: &File) -> io::Result<()>;
    /// Syncs the folder `dir` itself.
    fn sync_dir(&self, dir: &PrivateDirectory) -> io::Result<()>;
    /// Makes `bytes` the file `name` in `dir`, whole, replacing any.
    fn put(&self, dir: &PrivateDirectory, name: &str, bytes: &[u8]) -> io::Result<()>;
    /// Removes the file `name` from `dir`.
    fn remove(&self, dir: &PrivateDirectory, name: &str) -> io::Result<()>;
}

/// **The disk itself.**
#[derive(Debug, Clone, Copy, Default)]
pub struct RealDisk;

impl Volume for RealDisk {
    fn append(&self, mut file: &File, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write as _;
        file.write_all(bytes)
    }

    fn sync_data(&self, file: &File) -> io::Result<()> {
        file.sync_data()
    }

    fn sync_dir(&self, dir: &PrivateDirectory) -> io::Result<()> {
        dir.sync()
    }

    fn put(&self, dir: &PrivateDirectory, name: &str, bytes: &[u8]) -> io::Result<()> {
        dir.replace_file(name, bytes)
    }

    fn remove(&self, dir: &PrivateDirectory, name: &str) -> io::Result<()> {
        dir.remove_file(name)
    }
}

/// **A mark's file, as read.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkFile {
    /// Every whole line, in order; a torn tail is dropped.
    Lines(Vec<IntentLine>),
    /// A whole line does not parse (R-102): the folder it names, where its first line names
    /// one.
    Unreadable(Option<Folder>),
}

/// **Whether a mark's lines keep an open marker, and for which folder** (R-106): a removal
/// mark (its first step `marked`) with no `removed`, whose last step (a `forward_failed`
/// aside) is not `released` or `deleted`, and that is not set aside at a place that is gone.
/// A clearing's mark makes none, and nor does a mark set aside after `removed`. `gone` says
/// whether a set-aside place is gone; one it cannot tell is not gone, so the marker stays.
pub fn marks_its_folder(lines: &[IntentLine], gone: impl Fn(&Place) -> bool) -> Option<Folder> {
    let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
        return None;
    };
    if lines
        .iter()
        .any(|line| line.step.kind() == StepKind::Removed)
    {
        return None;
    }
    match &last_step(lines)?.step {
        Step::Released { .. } | Step::Deleted { .. } => None,
        Step::SetAside { at, .. } if gone(at) => None,
        _ => Some(marked.folder()),
    }
}

/// The steps of a mark's lines.
fn steps_in(lines: &[IntentLine]) -> Vec<Step> {
    lines.iter().map(|line| line.step.clone()).collect()
}

/// A mark's last line that is a step: `forward_failed` is a count on the mark, not a step.
pub(crate) fn last_step(lines: &[IntentLine]) -> Option<&IntentLine> {
    lines
        .iter()
        .rev()
        .find(|line| line.step.kind() != StepKind::ForwardFailed)
}

/// **What the sweeper's marks read hands the Repos view** ([`StateRecords::view_of`]): the open
/// marks with their folders, and the standing set-aside notices.
pub type ViewOf = (
    Vec<(Folder, crate::reposmodel::Marked)>,
    Vec<crate::reposmodel::SetAsideNotice>,
);

/// Where and why a mark's lines last set it aside, if they ever did.
pub(crate) fn last_set_aside(lines: &[IntentLine]) -> Option<(&Place, &super::SetAsideWhy)> {
    lines.iter().rev().find_map(|line| match &line.step {
        Step::SetAside { at, why, .. } => Some((at, why)),
        _ => None,
    })
}

/// Where a mark of these lines was set aside and why, where that is how it stands: its last step
/// is `set_aside`, or `delete_asked` after it.
fn stands_aside(lines: &[IntentLine]) -> Option<(&Place, &super::SetAsideWhy)> {
    if !matches!(
        last_step(lines)?.step.kind(),
        StepKind::SetAside | StepKind::DeleteAsked
    ) {
        return None;
    }
    last_set_aside(lines)
}

/// **Whether a chat finds `folder` being removed** (R-106, D7.9): one `stat` of its open
/// marker under `state`, through `stat`, never following a link. Anything there is a marker;
/// a `stat` that fails but for "not there" is an error, and the caller holds.
pub fn being_removed_with(
    state: &Path,
    folder: &Folder,
    stat: &dyn Fn(&Path) -> io::Result<std::fs::Metadata>,
) -> io::Result<bool> {
    let marker = state
        .join(DIR)
        .join(OPEN)
        .join(&folder.ws)
        .join(&folder.repo)
        .join(&folder.piece);
    match stat(&marker) {
        Ok(_) => Ok(true),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(why) => Err(why),
    }
}

/// [`being_removed_with`] on the disk: one `lstat`.
pub fn being_removed(state: &Path, folder: &Folder) -> io::Result<bool> {
    being_removed_with(state, folder, &|path| std::fs::symlink_metadata(path))
}

/// **The mark id `folder`'s open marker under `state` holds**, read through its folders' held
/// descriptors, following no link: `None` where there is no marker, and `Err` where it cannot
/// be read, which a caller takes as held (fail closed). What it holds is said as written: one
/// that does not read as a mark id is still a marker.
pub fn marker_held_by(state: &Path, folder: &Folder) -> io::Result<Option<String>> {
    StateRecords::at(state).marker_of(folder)
}

/// **Whether mark `id` was minted more than `keep_for` before `now`**, by its id's own time.
pub(super) fn older_than(
    id: ulid::Ulid,
    now: jiff::Timestamp,
    keep_for: std::time::Duration,
) -> bool {
    i64::try_from(id.timestamp_ms())
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .is_some_and(|born| longer_ago(born, now, keep_for))
}

/// Whether `then` is more than `keep_for` before `now`.
fn longer_ago(then: jiff::Timestamp, now: jiff::Timestamp, keep_for: std::time::Duration) -> bool {
    jiff::SignedDuration::try_from(keep_for)
        .is_ok_and(|keep_for| now.duration_since(then) > keep_for)
}

/// **Whether a mark expires now** (R-121, R-169, design §3.4, §3.6): it was minted and it ended
/// more than `keep_for` before `now`. It ended where its last step (a `forward_failed` aside) is
/// `deleted` or `released`, or `set_aside` with its entry gone, at the time that line says; a
/// time that does not read is no end. A set-aside mark, and with it its kept manifest, never
/// expires while its entry exists, at any age; nor does a mark still under way (a delete waiting
/// on a full disk or a held lock), whose record the child still needs. [`super::expiry`] asks this
/// of each mark; an entry with no mark is never one, and stays for the person
/// ([`super::trash::leftovers`]).
pub fn mark_expires(
    mark: ulid::Ulid,
    steps: &[Step],
    entry_there: bool,
    now: jiff::Timestamp,
    keep_for: std::time::Duration,
) -> bool {
    if crate::sweep::broken::is("mark for ever") {
        return false;
    }
    let keep_for = if crate::sweep::broken::is("mark early") {
        keep_for - std::time::Duration::from_secs(24 * 60 * 60)
    } else {
        keep_for
    };
    older_than(mark, now, keep_for)
        && ended_at(steps, entry_there)
            .and_then(|ts| ts.parse().ok())
            .is_some_and(|ended| longer_ago(ended, now, keep_for))
}

/// When a mark of `steps` ended, as its ending line says ([`mark_expires`]); `None` where it has
/// not.
fn ended_at(steps: &[Step], entry_there: bool) -> Option<&str> {
    let last = steps
        .iter()
        .rev()
        .find(|step| step.kind() != StepKind::ForwardFailed)?;
    match last {
        Step::Deleted { ts, .. } | Step::Released { ts, .. } => Some(ts),
        Step::SetAside { ts, .. } if !entry_there => Some(ts),
        _ => None,
    }
}

/// The marks and the locks `<state>/removing` names ([`StateRecords::named`]).
#[derive(Debug, Default)]
pub(super) struct Named {
    /// The ids with a mark file.
    pub marks: std::collections::BTreeSet<ulid::Ulid>,
    /// The ids with a mark's lock.
    pub locks: std::collections::BTreeSet<ulid::Ulid>,
}

/// **The intent records of one `<state>`** (see the module), and the real [`Records`].
#[derive(Clone)]
pub struct StateRecords {
    state: PathBuf,
    /// The project's own state folder, which a [`PlaceRoot::Project`] place is relative to.
    project: Option<PathBuf>,
    /// The project's root, which a [`PlaceRoot::Plane`] place is relative to.
    plane: Option<PathBuf>,
    /// Who is told a workspace's open marks moved (#8803), as the registry had it when
    /// [`Self::with_plane`] named the project: none for records with no project root.
    told: Option<crate::marksmoved::Told>,
    volume: Arc<dyn Volume>,
    reserve: u64,
}

impl std::fmt::Debug for StateRecords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateRecords")
            .field("state", &self.state)
            .field("project", &self.project)
            .field("reserve", &self.reserve)
            .finish_non_exhaustive()
    }
}

impl StateRecords {
    /// The records in `state`, on the disk, with the reserve [`super::Limits::reserve`] names.
    pub fn at(state: &Path) -> Self {
        Self::on(state, Arc::new(RealDisk), super::Limits::default().reserve)
    }

    /// The records in `state`, written through `volume`, with a reserve of `reserve` bytes.
    pub fn on(state: &Path, volume: Arc<dyn Volume>, reserve: u64) -> Self {
        Self {
            state: state.to_path_buf(),
            project: None,
            plane: None,
            told: None,
            volume,
            reserve,
        }
    }

    /// The same records, with the project's own state folder `project`, which a set-aside
    /// entry's [`PlaceRoot::Project`] place is read against.
    pub fn with_project(mut self, project: &Path) -> Self {
        self.project = Some(project.to_path_buf());
        self
    }

    /// The same records, with the project's root `plane`, which an entry set aside where it
    /// stands ([`PlaceRoot::Plane`], A3b.2) is read against.
    ///
    /// They also take who holds the project now ([`crate::marksmoved`]): each line that starts
    /// or ends a mark tells it the workspace, with no lock and no read while the line is
    /// written, which may be under the workspace's claims lock (R-113).
    pub fn with_plane(mut self, plane: &Path) -> Self {
        self.told = crate::marksmoved::told_of(plane);
        self.plane = Some(plane.to_path_buf());
        self
    }

    /// The same records, telling no one when a mark starts or ends ([`crate::marksmoved`]):
    /// the sweeper's own, whose marks the next run's read hears as it begins.
    pub fn telling_no_one(mut self) -> Self {
        self.told = None;
        self
    }

    /// **The records in `state` of the project at `plane`, to read**: its places read against
    /// the project's state folder and its root, and telling no one (a reader writes no line).
    pub fn reading(state: &Path, plane: &Path) -> Self {
        Self::at(state)
            .with_project(&crate::names::state(plane))
            .with_plane(plane)
            .telling_no_one()
    }

    /// **Whether mark `id` has a folder in a trash place**, `trash/<id>` in `<state>` or in the
    /// project's state folder, read without following a link. One that cannot be read may be
    /// there.
    fn in_trash(&self, id: ulid::Ulid) -> bool {
        let name = id.to_string();
        std::iter::once(&self.state)
            .chain(self.project.as_ref())
            .any(
                |root| match root.join(super::trash::DIR).join(&name).symlink_metadata() {
                    Ok(_) => true,
                    Err(why) => why.kind() != io::ErrorKind::NotFound,
                },
            )
    }

    /// `<state>`.
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// `<state>/removing/<mark>.jsonl`.
    pub fn file_of(&self, id: ulid::Ulid) -> PathBuf {
        self.state.join(DIR).join(mark_file(id))
    }

    /// **Ready to take a mark** (R-134, B-11): `<state>/removing` made, and the reserve made
    /// where it is not there. `Err` where either cannot be: `ENOSPC` is a full disk, and no new
    /// mark is taken; anything else is a state that cannot be written.
    pub fn ready(&self) -> io::Result<()> {
        self.removing(true)?;
        let state = PrivateDirectory::open(&self.state)?;
        match state.open_file(RESERVE) {
            Ok(file) if file.metadata()?.len() >= self.reserve => Ok(()),
            Ok(_) => self.volume.put(&state, RESERVE, &vec![0; self.size()?]),
            Err(why) if why.kind() == io::ErrorKind::NotFound => {
                self.volume.put(&state, RESERVE, &vec![0; self.size()?])
            }
            Err(why) => Err(why),
        }
    }

    /// Whether the reserve is there.
    pub fn has_reserve(&self) -> io::Result<bool> {
        match std::fs::symlink_metadata(self.state.join(RESERVE)) {
            Ok(meta) => Ok(meta.is_file()),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(why) => Err(why),
        }
    }

    fn size(&self) -> io::Result<usize> {
        usize::try_from(self.reserve).map_err(io::Error::other)
    }

    /// `<state>/removing`, held: made where `make`, `None` where it is not there and not made.
    fn removing(&self, make: bool) -> io::Result<Option<PrivateDirectory>> {
        if make {
            let state = PrivateDirectory::open(&self.state)?;
            let fresh = match state.open_dir(DIR, false) {
                Ok(_) => false,
                Err(why) if why.kind() == io::ErrorKind::NotFound => true,
                Err(why) => return Err(why),
            };
            let removing = state.open_dir(DIR, true)?;
            // A folder just made survives a crash only once its parent is synced.
            if fresh {
                self.volume.sync_dir(&state)?;
            }
            return Ok(Some(removing));
        }
        // Read as Removed is read: `removing/` itself must be this user's alone and no link;
        // `<state>` is the app state's, and is judged where it is made.
        match PrivateDirectory::open_existing(&self.state.join(DIR)) {
            Ok(dir) => Ok(Some(dir)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// **`write`, and on a full disk the reserve spent and `write` tried once more** (R-134).
    fn spending_reserve(&self, write: impl Fn() -> io::Result<()>) -> io::Result<()> {
        match write() {
            Err(why) if why.kind() == io::ErrorKind::StorageFull => {
                let state = PrivateDirectory::open(&self.state)?;
                match self.volume.remove(&state, RESERVE) {
                    Ok(()) => {}
                    // Spent already: the write stops the mark where it is.
                    Err(gone) if gone.kind() == io::ErrorKind::NotFound => return Err(why),
                    Err(also) => {
                        return Err(io::Error::new(
                            why.kind(),
                            format!("{why}, and the reserve could not be deleted: {also}"),
                        ));
                    }
                }
                tracing::warn!(
                    "purlis: the disk is full, so the removal's reserve was spent to finish it"
                );
                write()
            }
            other => other,
        }
    }

    /// **Appends `line` to its mark's file** under the newline rule (R-101): synced, the
    /// folder synced after the first line, and a write cut short taken back.
    fn append(&self, line: &IntentLine) -> io::Result<()> {
        self.append_to(&mark_file(line.mark), line)
    }

    /// `line`, appended to the file `name` of `<state>/removing` under the newline rule.
    fn append_to(&self, name: &str, line: &impl serde::Serialize) -> io::Result<()> {
        use std::os::unix::fs::FileExt as _;

        let mut text = serde_json::to_vec(line).map_err(io::Error::other)?;
        text.push(b'\n');
        let dir = self
            .removing(true)?
            .ok_or_else(|| io::Error::other("the intent record's folder was not made"))?;
        let file = dir.append_file(name)?;
        let len = file.metadata()?.len();
        let mut bytes = Vec::with_capacity(text.len() + 1);
        if len > 0 {
            let mut last = [0u8];
            file.read_exact_at(&mut last, len - 1)?;
            if last != *b"\n" {
                bytes.push(b'\n');
            }
        }
        bytes.extend_from_slice(&text);
        let written = self
            .volume
            .append(&file, &bytes)
            .and_then(|()| self.volume.sync_data(&file));
        if let Err(why) = written {
            return match file.set_len(len) {
                Ok(()) => Err(why),
                Err(also) => Err(io::Error::new(
                    why.kind(),
                    format!("{why}, and the part written could not be taken back: {also}"),
                )),
            };
        }
        if len == 0 {
            self.volume.sync_dir(&dir)?;
        }
        Ok(())
    }

    /// **Mark `id`'s file, read** (R-101, R-102): `None` where there is none.
    pub fn read(&self, id: ulid::Ulid) -> io::Result<Option<MarkFile>> {
        let Some(dir) = self.removing(false)? else {
            return Ok(None);
        };
        read_mark(&dir, &mark_file(id))
    }

    /// Every mark file of `<state>`, read, by its id: a file that is not a mark's is passed
    /// by, and a link is never followed.
    pub fn marks(&self) -> io::Result<Vec<(ulid::Ulid, MarkFile)>> {
        let Some(dir) = self.removing(false)? else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        // Listed through the held folder; each mark file is opened through it, never through a
        // link, and one that is a link or not a file is an error (the caller holds).
        for name in dir.names()? {
            let Some(id) = name
                .strip_suffix(".jsonl")
                .and_then(|stem| stem.parse::<ulid::Ulid>().ok())
            else {
                continue;
            };
            if let Some(read) = read_mark(&dir, &mark_file(id))? {
                found.push((id, read));
            }
        }
        found.sort_by_key(|(id, _)| *id);
        Ok(found)
    }

    /// **The open removal marks of `ws`, as the Repos view reads them** (F1.2; rules 1a and 1,
    /// R-032, R-033): each removal mark with no `removed` whose last step is not `released` or
    /// `deleted`, by its folder, in the order of their ids: whether it is the person's own act,
    /// and, where purlis set it aside, its note and whether its path is gone (J-7). It only
    /// reads: a set-aside mark whose path is gone is reported, and recovery settles it (A4.2's
    /// R-629). A mark that cannot be read, where it names its folder, reads as that folder's
    /// open removal, never the person's (review of #8604).
    pub fn view_marks(&self, ws: &str) -> io::Result<Vec<(Folder, crate::reposmodel::Marked)>> {
        self.view_marks_of(&[ws])
    }

    /// **[`Self::view_marks`] of each of `wss`, in one scan** (#8803): the open marks of every
    /// workspace named, read once however many there are.
    pub fn view_marks_of(
        &self,
        wss: &[&str],
    ) -> io::Result<Vec<(Folder, crate::reposmodel::Marked)>> {
        Ok(self.view_of(wss)?.0)
    }

    /// **[`Self::view_marks_of`] and [`Self::set_aside_notices_of`] of `wss`, from one scan**
    /// of the record (counted once): what the sweeper's marks read hands the Repos view.
    pub fn view_of(&self, wss: &[&str]) -> io::Result<ViewOf> {
        crate::forklock::counting::note_a_mark_scan();
        let marks = self.marks()?;
        let open = marks
            .iter()
            .filter_map(|(_, read)| match read {
                MarkFile::Lines(lines) => self.view_mark(lines),
                // A mark that cannot be read is an open removal of the folder it names, as
                // far as the view knows: Removing, never Due. One that names no folder is
                // recovery's to set aside.
                MarkFile::Unreadable(folder) => folder.clone().map(|folder| {
                    (
                        folder,
                        crate::reposmodel::Marked {
                            by_you: false,
                            set_aside: None,
                            path_gone: false,
                        },
                    )
                }),
            })
            .filter(|(folder, _)| wss.contains(&folder.ws.as_str()))
            .collect();
        let notices = marks
            .iter()
            .filter_map(|(id, read)| match read {
                MarkFile::Lines(lines) => self.set_aside_notice(*id, lines),
                MarkFile::Unreadable(_) => None,
            })
            .filter(|notice| wss.contains(&notice.ws.as_str()))
            .collect();
        Ok((open, notices))
    }

    /// **Every standing set-aside mark of `wss`** (R-628, D24.6, D25.5): each mark whose last
    /// step (a `forward_failed` aside) is `set_aside`, or `delete_asked` after one (it stays set
    /// aside until **Delete it…** ends it), with the set-aside sentence for its why and where its
    /// entry is, in the order of their ids. Read from the marks themselves, before `removed` or
    /// after it, so the deleting child's set-asides and an earlier session's are listed: never
    /// from what one recovery did. A mark whose entry is gone is not listed: recovery settles it
    /// (R-629), and a notice would point at nothing. A mark that cannot be read is not one. It
    /// only reads.
    pub fn set_aside_notices_of(
        &self,
        wss: &[&str],
    ) -> io::Result<Vec<crate::reposmodel::SetAsideNotice>> {
        Ok(self.view_of(wss)?.1)
    }

    /// **The terminal's line for mark `id`, where it stands set aside** (R-628): its folder's
    /// name, then the same sentence the window's notice says, with where it is. `None` where it
    /// is not set aside, its entry is gone, or its record cannot be read.
    pub fn set_aside_said(&self, id: ulid::Ulid) -> Option<String> {
        let Ok(Some(MarkFile::Lines(lines))) = self.read(id) else {
            return None;
        };
        let notice = self.set_aside_notice(id, &lines)?;
        let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
            return None;
        };
        Some(format!(
            "{} · {}: {}",
            marked.repo, marked.piece, notice.sentence
        ))
    }

    /// **Reveal in {Finder} of set-aside mark `mark` of `ws`** (R-124, design §7.3, #9115's
    /// Reveal rule): `mark` must be a ULID, and a standing set-aside mark of `ws` (its last step
    /// `set_aside`, or `delete_asked` after one); every path comes from the mark, none from the
    /// caller. The place is opened by the held walk [`Self::gone`] uses ([`Place::open_held`]),
    /// so a `..`, an absolute path, or a link anywhere on the way is refused, never followed.
    ///
    /// `reveal` is handed a path, since a file manager takes one: the held folder's path made
    /// canonical, as the opener would make it, and only where that path names the very folder
    /// held (its device and inode, read without following a link). A place changed between the
    /// open and the hand-off is refused. What still stands: the file manager reads the path
    /// again by name after `reveal` returns, so a change in that short window is not seen here.
    /// Refused in a sentence.
    #[cfg(unix)]
    pub fn reveal_set_aside<T>(
        &self,
        ws: &str,
        mark: &str,
        reveal: impl FnOnce(&Path) -> T,
    ) -> Result<T, String> {
        self.reveal_set_aside_between(ws, mark, || {}, reveal)
    }

    /// [`Self::reveal_set_aside`], with `between` run after the place is opened and before the
    /// path handed to `reveal` is checked: the seam a test changes the place through.
    #[cfg(unix)]
    #[doc(hidden)]
    pub fn reveal_set_aside_between<T>(
        &self,
        ws: &str,
        mark: &str,
        between: impl FnOnce(),
        reveal: impl FnOnce(&Path) -> T,
    ) -> Result<T, String> {
        use std::os::unix::fs::MetadataExt as _;
        let not_one = || format!("purlis has no folder set aside as {mark} in {ws}.");
        let id: ulid::Ulid = mark.parse().map_err(|_| not_one())?;
        let Ok(Some(MarkFile::Lines(lines))) = self.read(id) else {
            return Err(not_one());
        };
        let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
            return Err(not_one());
        };
        let standing = last_step(&lines).is_some_and(|last| {
            matches!(last.step.kind(), StepKind::SetAside | StepKind::DeleteAsked)
        });
        if marked.ws != ws || !standing {
            return Err(not_one());
        }
        let (at, _) = last_set_aside(&lines).ok_or_else(not_one)?;
        let root = self.root_of(at).ok_or_else(not_one)?;
        let could_not =
            |why: io::Error| format!("purlis could not open the folder it set aside: {why}");
        let held = at.open_held(root).map_err(could_not)?;
        between();
        let held_is = held.identity().map_err(could_not)?;
        let canonical = std::fs::canonicalize(held.path()).map_err(could_not)?;
        let there = std::fs::symlink_metadata(&canonical).map_err(could_not)?;
        if (there.dev(), there.ino()) != held_is {
            return Err(
                "purlis did not show the folder it set aside: something else is in its place now."
                    .to_owned(),
            );
        }
        let shown = reveal(&canonical);
        drop(held);
        Ok(shown)
    }

    /// One mark's notice, where it stands set aside ([`Self::set_aside_notices_of`]): its
    /// last step `set_aside` (or `delete_asked` after it), its entry not gone, and its place
    /// plainly below its root ([`Self::place_below`]).
    fn set_aside_notice(
        &self,
        id: ulid::Ulid,
        lines: &[IntentLine],
    ) -> Option<crate::reposmodel::SetAsideNotice> {
        let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
            return None;
        };
        let (at, why) = stands_aside(lines).filter(|(at, _)| !self.gone(at))?;
        let path = self.place_below(at)?.display().to_string();
        Some(crate::reposmodel::SetAsideNotice {
            mark: id.to_string(),
            ws: marked.ws.clone(),
            sentence: super::said::set_aside(why, &path),
            path,
        })
    }

    /// **Tells whoever holds the project that `ws`'s open marks moved** (#8803,
    /// [`crate::marksmoved`]), where a line of `kind` changes what [`Self::view_mark`] reads.
    /// Only the name: no lock is taken and nothing is read, since a `marked` line is written
    /// under the workspace's claims lock (R-113). Nothing where these records know no project
    /// root or nobody held it when they were built.
    fn tell_marks(&self, ws: &str, kind: StepKind) {
        if !changes_the_view(kind) {
            return;
        }
        if let Some(told) = &self.told {
            told(ws);
        }
    }

    /// One mark's lines as the view reads them; `None` where it is no open removal. What it
    /// reads moves only with a line [`changes_the_view`] names: keep the two together.
    fn view_mark(&self, lines: &[IntentLine]) -> Option<(Folder, crate::reposmodel::Marked)> {
        let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
            return None;
        };
        if lines
            .iter()
            .any(|line| line.step.kind() == StepKind::Removed)
        {
            return None;
        }
        if matches!(
            last_step(lines)?.step,
            Step::Released { .. } | Step::Deleted { .. }
        ) {
            return None;
        }
        // The last time purlis set it aside, where it did. Its note names the place only where
        // it is plainly below its root (#9115's Reveal rule): a shown path is never one outside
        // purlis's places, and nothing acts on it.
        let aside = last_set_aside(lines);
        let (set_aside, path_gone) = match aside {
            Some((at, why)) => (
                self.place_below(at)
                    .map(|path| crate::reposmodel::SetAsideNote {
                        why: why.clone(),
                        path: path.display().to_string(),
                    }),
                self.gone(at),
            ),
            None => (None, false),
        };
        Some((
            marked.folder(),
            crate::reposmodel::Marked {
                by_you: marked.trigger == Trigger::You,
                set_aside,
                path_gone,
            },
        ))
    }

    /// The root `place` is read against, where these records know it.
    fn root_of(&self, place: &Place) -> Option<&Path> {
        match place.at {
            PlaceRoot::State => Some(self.state.as_path()),
            PlaceRoot::Project => self.project.as_deref(),
            PlaceRoot::Plane => self.plane.as_deref(),
        }
    }

    /// **Where `place` is, only where it is plainly below its known root** (R-628): its path a
    /// plain relative one, neither absolute nor climbing out with `..`. What a notice names, and
    /// what the window would reveal, is never a place outside it.
    pub(crate) fn place_below(&self, place: &Place) -> Option<PathBuf> {
        place.below(self.root_of(place)?)
    }

    /// Whether nothing is found at a set-aside place now: what a notice, a folder's row and the
    /// open marker ask. One whose root is not there reads as gone too, so nothing purlis keeps is
    /// deleted for it ([`StateRecords::surely_gone`]).
    fn gone(&self, place: &Place) -> bool {
        let Some(root) = self.root_of(place) else {
            return false;
        };
        // Only a plain path below its root is read, by a held walk: one that climbs out, is
        // absolute, or has a link on the way is never taken for gone.
        matches!(
            place.open_held(root),
            Err(why) if why.kind() == io::ErrorKind::NotFound
        )
    }

    /// Whether a set-aside place is gone for certain ([`Place::surely_gone`]); one whose root these
    /// records do not know is not.
    fn surely_gone(&self, place: &Place) -> bool {
        if crate::sweep::broken::is("not found is gone") {
            return self.gone(place);
        }
        if crate::sweep::broken::is("listed for ever") {
            return false;
        }
        self.root_of(place)
            .is_some_and(|root| place.surely_gone(root))
    }

    /// The marker's folder `<state>/removing/open/<ws>/<repo>`, held: made where `make`.
    fn marker_dir(&self, folder: &Folder, make: bool) -> io::Result<Option<PrivateDirectory>> {
        let Some(removing) = self.removing(make)? else {
            return Ok(None);
        };
        let mut dir = removing;
        for name in [OPEN, folder.ws.as_str(), folder.repo.as_str()] {
            dir = match dir.open_dir(name, make) {
                Ok(dir) => dir,
                Err(why) if !make && why.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(why) => return Err(why),
            };
        }
        Ok(Some(dir))
    }

    /// The mark id `folder`'s marker holds; `None` where there is none.
    fn marker_of(&self, folder: &Folder) -> io::Result<Option<String>> {
        use std::io::Read as _;
        let Some(dir) = self.marker_dir(folder, false)? else {
            return Ok(None);
        };
        let mut text = String::new();
        match dir
            .open_file(&folder.piece)
            .and_then(|mut file| file.read_to_string(&mut text))
        {
            Ok(_) => Ok(Some(text)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// **The marker of mark `id` made as its lines say** (R-106): made for `folder` where
    /// `wants`, and where not, removed if it is this mark's (another mark's is never touched).
    fn set_marker(&self, id: ulid::Ulid, folder: &Folder, wants: bool) -> io::Result<()> {
        let holds = self.marker_of(folder)?;
        let mine = holds.as_deref().map(str::trim) == Some(id.to_string().as_str());
        if wants && !mine {
            // Another mark's marker stands while that mark is open (or cannot be read): it
            // is never taken over.
            if let Some(other) = holds
                .as_deref()
                .and_then(|text| text.trim().parse::<ulid::Ulid>().ok())
            {
                let open = match self.read(other)? {
                    Some(MarkFile::Lines(lines)) => {
                        marks_its_folder(&lines, |place| self.gone(place)).is_some()
                    }
                    Some(MarkFile::Unreadable(_)) => true,
                    None => false,
                };
                if open {
                    return Ok(());
                }
            }
            return self.spending_reserve(|| {
                let dir = self
                    .marker_dir(folder, true)?
                    .ok_or_else(|| io::Error::other("the open marker's folder was not made"))?;
                self.volume
                    .put(&dir, &folder.piece, id.to_string().as_bytes())
            });
        }
        if !wants
            && mine
            && let Some(dir) = self.marker_dir(folder, false)?
        {
            return match self.volume.remove(&dir, &folder.piece) {
                Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            };
        }
        Ok(())
    }

    /// The marker of mark `id` made as `lines` say.
    fn mark_as(&self, id: ulid::Ulid, lines: &[IntentLine]) -> io::Result<()> {
        let folder = match lines.first().map(|line| &line.step) {
            Some(Step::Marked(marked)) => marked.folder(),
            _ => return Ok(()),
        };
        let wants = marks_its_folder(lines, |place| self.gone(place)).is_some();
        self.set_marker(id, &folder, wants)
    }

    /// Mark `id`'s lock, tried: `None` where another holds it.
    fn lock(&self, id: ulid::Ulid) -> io::Result<Option<Held>> {
        self.lock_named(&lock_file(id))
    }

    /// **Mark `id`'s lock, tried, by its id alone** (A4.1): what the deleting child takes before
    /// it reads the mark's record. `None` where another holds it; `Err` where it cannot be
    /// tried, a chat's sandbox denying the write among them.
    pub fn lock_id(&self, id: ulid::Ulid) -> io::Result<Option<Held>> {
        self.lock(id)
    }

    /// **Whether mark `id`'s record can be appended to** (A4.1, B-3): its file there, a
    /// regular file this user's, opened to append through no link, nothing written. A chat's
    /// sandbox denies it, so a child a chat starts acts on nothing.
    pub fn appendable(&self, id: ulid::Ulid) -> io::Result<()> {
        let dir = self.removing(false)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "there is no intent record here")
        })?;
        if dir.entry(&mark_file(id))?.kind != purlis_same_user::EntryKind::File {
            return Err(io::Error::other("the mark's record is not a regular file"));
        }
        dir.append_file(&mark_file(id)).map(drop)
    }

    /// **Appends one line to mark `id`'s restore record** (R-173, design §3.7):
    /// `<state>/removing/<mark>.restore.jsonl`, under the newline rule, synced, the reserve
    /// spent on a full disk as a mark's line is. Never the mark's own file.
    pub fn restore_step(&self, id: ulid::Ulid, line: &impl serde::Serialize) -> io::Result<()> {
        self.spending_reserve(|| self.append_to(&restore_file(id), line))
    }

    /// **Mark `id`'s restore record, read**: each whole line as JSON, a torn tail dropped; a
    /// whole line that is not JSON is an error, so nothing is decided on what cannot be read.
    /// Empty where there is none.
    pub fn restore_lines(&self, id: ulid::Ulid) -> io::Result<Vec<serde_json::Value>> {
        use std::io::Read as _;
        let Some(dir) = self.removing(false)? else {
            return Ok(Vec::new());
        };
        let mut bytes = Vec::new();
        match dir
            .open_file(&restore_file(id))
            .and_then(|mut file| file.read_to_end(&mut bytes))
        {
            Ok(_) => {}
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(why),
        }
        let mut whole: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
        whole.pop();
        whole
            .iter()
            .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
            .map(|line| {
                serde_json::from_slice(line).map_err(|why| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("the restore record of {id} cannot be read: {why}"),
                    )
                })
            })
            .collect()
    }

    /// **The marks and the locks named in `<state>/removing`**, by their whole names as purlis
    /// writes them; any other name there is passed by. Nothing is opened.
    pub(super) fn named(&self) -> io::Result<Named> {
        let mut named = Named::default();
        let Some(dir) = self.removing(false)? else {
            return Ok(named);
        };
        for name in dir.names()? {
            let Some(id) = name
                .split_once('.')
                .and_then(|(id, _)| id.parse::<ulid::Ulid>().ok())
            else {
                continue;
            };
            if name == mark_file(id) {
                named.marks.insert(id);
            } else if name == lock_file(id) {
                named.locks.insert(id);
            }
        }
        Ok(named)
    }

    /// Whether a mark of these lines expires ([`mark_expires`]), its set-aside entry looked for
    /// where its last `set_aside` says.
    fn lines_expire(
        &self,
        id: ulid::Ulid,
        lines: &[IntentLine],
        now: jiff::Timestamp,
        keep_for: std::time::Duration,
    ) -> bool {
        mark_expires(id, &steps_in(lines), self.entry_there(lines), now, keep_for)
    }

    /// Whether the entry a mark of these lines was last set aside at is there, or may be.
    fn entry_there(&self, lines: &[IntentLine]) -> bool {
        if crate::sweep::broken::is("manifest early") {
            return false;
        }
        last_set_aside(lines).is_some_and(|(at, _)| !self.surely_gone(at))
    }

    /// **Mark `id`'s files, deleted where it expired** (R-169, R-121): judged again under its lock
    /// and Restore's, then its open marker, its kept manifest, Restore's record and lock, its own
    /// record and last its lock, each by its name. Whether they went; a mark another holds, and one
    /// that cannot be read, stay.
    pub(super) fn expire_mark(
        &self,
        id: ulid::Ulid,
        now: jiff::Timestamp,
        keep_for: std::time::Duration,
    ) -> io::Result<bool> {
        let expires = || -> io::Result<Option<Vec<IntentLine>>> {
            Ok(match self.read(id)? {
                Some(MarkFile::Lines(lines)) if self.lines_expire(id, &lines, now, keep_for) => {
                    Some(lines)
                }
                _ => None,
            })
        };
        if crate::sweep::broken::is("restore early") {
            self.delete_named(&[restore_file(id)])?;
        }
        // Judged once with no lock, so a mark that stays is never waited on or given a lock file.
        if expires()?.is_none() {
            return Ok(false);
        }
        let (Some(_held), Some(_restoring)) = (self.lock(id)?, self.lock_restore(id)?) else {
            return Ok(false);
        };
        let Some(lines) = expires()? else {
            return Ok(false);
        };
        if let Some(folder) = folder_of(&lines) {
            self.set_marker(id, &folder, false)?;
        }
        if !crate::sweep::broken::is("manifest for ever") {
            super::trash::forget_manifest(&self.state, id)?;
        }
        if crate::sweep::broken::is("unnamed") {
            self.delete_named(&[format!("{id}.extra")])?;
        }
        if crate::sweep::broken::is("restore for ever") {
            self.delete_named(&[mark_file(id), lock_file(id)])?;
            return Ok(true);
        }
        // The record goes after all it names and before its lock: a pass cut short leaves a mark
        // to judge again, or a lock with no mark, which expires by its own age.
        self.delete_named(&[
            restore_file(id),
            restore_lock_file(id),
            mark_file(id),
            lock_file(id),
        ])?;
        Ok(true)
    }

    /// **The lock of `id`, which has no mark file, deleted** (R-169): taken first, so one held
    /// stays. Whether it went.
    pub(super) fn expire_lock(&self, id: ulid::Ulid) -> io::Result<bool> {
        let held = self.lock(id)?;
        if held.is_none() && !crate::sweep::broken::is("lock held") {
            return Ok(false);
        }
        if self.read(id)?.is_some() {
            return Ok(false);
        }
        self.delete_named(&[lock_file(id)])?;
        Ok(true)
    }

    /// Deletes the files `names` of `<state>/removing`, in order; one not there is passed by.
    fn delete_named(&self, names: &[String]) -> io::Result<()> {
        let Some(dir) = self.removing(false)? else {
            return Ok(());
        };
        for name in names {
            match self.volume.remove(&dir, name) {
                Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
                _ => {}
            }
        }
        self.volume.sync_dir(&dir)
    }

    /// **`removing/open/` made again from the marks** (R-169, R-106), as [`recover`] makes it, but
    /// ending no mark: each of `marks` that reads whole under its lock has its marker made, or removed
    /// where it is no open removal ([`marks_its_folder`]). A marker of a mark that cannot be read,
    /// or has no file, stays: `recover` settles the second. What could not be, each with why.
    pub(super) fn rebuild_open(
        &self,
        marks: &std::collections::BTreeSet<ulid::Ulid>,
    ) -> Vec<String> {
        let one = |id: ulid::Ulid| -> io::Result<()> {
            if crate::sweep::broken::is("marker early")
                && let Some(MarkFile::Unreadable(_)) = self.read(id)?
            {
                std::fs::remove_file(self.state.join("removing/open/alpha/api/torn"))?;
            }
            if crate::sweep::broken::is("marker for ever")
                && let Some(MarkFile::Lines(lines)) = self.read(id)?
                && marks_its_folder(&lines, |place| self.gone(place)).is_none()
            {
                return Ok(());
            }
            if let Some(MarkFile::Lines(_)) = self.read(id)?
                && let Some(_held) = self.lock(id)?
                && let Some(MarkFile::Lines(lines)) = self.read(id)?
            {
                self.mark_as(id, &lines)?;
            }
            Ok(())
        };
        marks
            .iter()
            .filter_map(|id| Some(format!("the open marker of {id}: {}", one(*id).err()?)))
            .collect()
    }

    /// **`go`, where the hidden ref of removal `id` may be dropped** (R-166), with Restore's lock
    /// held where the removal still has a mark, since Restore reads the ref. `None` where it may
    /// not: a Restore is under way, the mark cannot be read, or the removal has not ended. One set
    /// aside with its folder there, and one whose folder may yet be put back, may have its commits
    /// nowhere else.
    pub(super) fn while_its_ref_may_go<T>(
        &self,
        id: ulid::Ulid,
        go: impl FnOnce() -> T,
    ) -> io::Result<Option<T>> {
        let _restoring = match self.read(id)? {
            None => None,
            Some(MarkFile::Unreadable(_)) => return Ok(None),
            Some(MarkFile::Lines(lines)) => {
                if !crate::sweep::broken::is("not ended")
                    && ended_at(&steps_in(&lines), self.entry_there(&lines)).is_none()
                {
                    return Ok(None);
                }
                let Some(held) = self.lock_restore(id)? else {
                    return Ok(None);
                };
                Some(held)
            }
        };
        Ok(Some(go()))
    }

    /// **`ws`'s Removed, with every removal set aside whose folder is still there** (R-584, design
    /// §3.4, §3.6): [`super::removed::Removed::read`]'s entries, and one rebuilt from its mark for
    /// each such removal whose line its month's file no longer gives, or is older than `keep_for`.
    /// Each of them says where its folder is and why ([`super::removed::Entry::set_aside`]). No file
    /// is written. A mark set aside before `removed` is not here: its folder's own row says so.
    /// Where the marks cannot be read, [`super::removed::Read::files`] says it.
    pub fn removed_of(
        &self,
        ws: &str,
        now: jiff::Timestamp,
        keep_for: std::time::Duration,
    ) -> io::Result<super::removed::Read> {
        let mut read = super::removed::Removed::at(&self.state).read(ws, now, keep_for)?;
        let marks = match self.marks() {
            Ok(marks) => marks,
            Err(why) => {
                read.files.push(super::removed::Unread {
                    path: self.state.join(DIR),
                    why: why.to_string(),
                });
                return Ok(read);
            }
        };
        for (id, mark) in marks {
            let MarkFile::Lines(lines) = mark else {
                continue;
            };
            let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
                continue;
            };
            let removed = lines
                .iter()
                .any(|line| line.step.kind() == StepKind::Removed);
            if marked.ws != ws || !removed {
                continue;
            }
            let Some((at, why)) = stands_aside(&lines).filter(|(at, _)| !self.surely_gone(at))
            else {
                continue;
            };
            let Some(path) = self.place_below(at) else {
                continue;
            };
            let note = Some(crate::reposmodel::SetAsideNote {
                why: why.clone(),
                path: path.display().to_string(),
            });
            if let Some(entry) = read.entries.iter_mut().find(|entry| entry.id == id) {
                entry.set_aside = note;
                continue;
            }
            let fate = lines
                .iter()
                .rev()
                .find_map(|line| match &line.step {
                    Step::Branch { fate, .. } => Some(fate.fate()),
                    _ => None,
                })
                .unwrap_or(BranchFate::Kept);
            if crate::sweep::broken::is("not rebuilt") {
                continue;
            }
            let mut entry = super::removed::Entry::of(marked.removed_line(id, fate));
            entry.set_aside = note;
            read.entries.push(entry);
        }
        read.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.id));
        Ok(read)
    }

    /// **Restore's own lock on mark `id`** (R-173): `<state>/removing/<mark>.restore.lock`,
    /// tried; `None` where another Restore holds it. Never the mark's lock, so a deletion in
    /// flight and a Restore do not wait on each other.
    pub fn lock_restore(&self, id: ulid::Ulid) -> io::Result<Option<Held>> {
        self.lock_named(&restore_lock_file(id))
    }

    /// The lock file `name` of `<state>/removing`, tried: `None` where another holds it.
    fn lock_named(&self, name: &str) -> io::Result<Option<Held>> {
        let dir = self
            .removing(true)?
            .ok_or_else(|| io::Error::other("the intent record's folder was not made"))?;
        let file = dir.append_file(name)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Held::locked(file))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(why)) => Err(why),
        }
    }
}

impl Records for StateRecords {
    /// One line appended (R-101): a mark's first line takes the reserve first, so no new mark
    /// is taken on a disk with no room for it (R-134). Then its open marker is made or removed
    /// as its lines now say (R-106).
    fn step(&self, mark: &Mark, step: Step) -> io::Result<()> {
        let kind = step.kind();
        let first = matches!(kind, StepKind::Marked | StepKind::Clearing);
        if first {
            self.ready()?;
        }
        let line = IntentLine {
            v: STORE_V,
            mark: mark.id,
            step,
        };
        self.spending_reserve(|| self.append(&line))?;
        // Written: whoever holds the project hears its open marks, where this line starts or
        // ends one (#8803), whatever its marker comes to below.
        self.tell_marks(&mark.folder.ws, kind);
        match self.read(mark.id)? {
            Some(MarkFile::Lines(lines)) => self.mark_as(mark.id, &lines),
            // The line is written, and a torn tail before it now reads as a whole line that
            // does not parse: the mark is unreadable, its marker stays as it is, and the
            // caller holds (D26.11).
            Some(MarkFile::Unreadable(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the intent record of {} cannot be read", mark.id),
            )),
            None => Err(io::Error::other(format!(
                "the intent record of {} is not there after its append",
                mark.id
            ))),
        }
    }

    /// The Removed line, in the workspace its mark's `marked` or `clearing` names (B-3): a mark
    /// that cannot be read writes none.
    fn removed(&self, line: &RemovedLine) -> io::Result<()> {
        let ws = match self.read(line.id)? {
            Some(MarkFile::Lines(lines)) => match folder_of(&lines) {
                Some(folder) => folder.ws,
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("the mark {} names no folder", line.id),
                    ));
                }
            },
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("the mark {} cannot be read", line.id),
                ));
            }
        };
        let removed = super::removed::Removed::at(&self.state);
        self.spending_reserve(|| removed.append(&ws, line))
    }

    /// The readable marks of `ws` that have not ended: their last step (a `forward_failed`
    /// aside) is not `released`, `deleted` or `cleared`.
    fn open_marks(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let mut open = Vec::new();
        for (id, read) in self.marks()? {
            let MarkFile::Lines(lines) = read else {
                continue;
            };
            let Some(folder) = folder_of(&lines) else {
                continue;
            };
            let ended = last_step(&lines).is_some_and(|line| {
                matches!(
                    line.step.kind(),
                    StepKind::Released | StepKind::Deleted | StepKind::Cleared
                )
            });
            if folder.ws == ws && !ended {
                open.push(Mark { id, folder });
            }
        }
        Ok(open)
    }

    fn every_mark(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let mut every = Vec::new();
        for (id, read) in self.marks()? {
            let MarkFile::Lines(lines) = read else {
                continue;
            };
            if let Some(folder) = folder_of(&lines).filter(|folder| folder.ws == ws) {
                every.push(Mark { id, folder });
            }
        }
        Ok(every)
    }

    fn unreadable_marks(&self, ws: &str) -> io::Result<Vec<UnreadableMark>> {
        Ok(self
            .marks()?
            .into_iter()
            .filter_map(|(id, read)| match read {
                MarkFile::Unreadable(folder) => Some(UnreadableMark { id, folder }),
                MarkFile::Lines(_) => None,
            })
            .filter(|mark| mark.folder.as_ref().is_none_or(|f| f.ws == ws))
            .collect())
    }

    fn lock_mark(&self, mark: &Mark) -> io::Result<Option<Held>> {
        self.lock(mark.id)
    }

    fn newer_version(&self) -> io::Result<bool> {
        let folders = super::sweeper::RECORDS.map(|name| self.state.join(name));
        super::newer_version_in(&folders.iter().map(PathBuf::as_path).collect::<Vec<_>>())
    }

    fn unrecorded(&self) -> Option<Unrecorded> {
        None
    }

    fn being_removed(&self, folder: &Folder) -> io::Result<bool> {
        being_removed(&self.state, folder)
    }

    fn steps_of(&self, id: ulid::Ulid) -> io::Result<Option<Vec<Step>>> {
        match self.read(id)? {
            None => Ok(None),
            Some(MarkFile::Lines(lines)) => Ok(Some(lines.into_iter().map(|l| l.step).collect())),
            Some(MarkFile::Unreadable(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the intent record of {id} cannot be read"),
            )),
        }
    }

    /// Read whole: any line of the mark in its workspace's Removed, whatever its age. A month
    /// file that cannot be read may hold it, so that is an error.
    fn has_removed(&self, mark: &Mark) -> io::Result<bool> {
        let read = super::removed::Removed::at(&self.state).read(
            &mark.folder.ws,
            jiff::Timestamp::UNIX_EPOCH,
            std::time::Duration::MAX,
        )?;
        if let Some(unread) = read.files.first() {
            return Err(io::Error::other(format!(
                "Removed could not be read whole: {unread:?}"
            )));
        }
        Ok(read.entries.iter().any(|entry| entry.id == mark.id))
    }

    fn settle_marker(&self, mark: &Mark) -> io::Result<()> {
        match self.read(mark.id)? {
            Some(MarkFile::Lines(lines)) => self.mark_as(mark.id, &lines),
            Some(MarkFile::Unreadable(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the intent record of {} cannot be read", mark.id),
            )),
            None => Ok(()),
        }
    }

    fn branch_for(&self, mark: &Mark, fate: BranchFate, now: jiff::Timestamp) -> io::Result<()> {
        let removed = super::removed::Removed::at(&self.state);
        self.spending_reserve(|| removed.branch_for(&mark.folder.ws, mark.id, fate, now))
    }

    fn freed(&self, mark: &Mark, bytes: u64, now: jiff::Timestamp) -> io::Result<()> {
        let removed = super::removed::Removed::at(&self.state);
        self.spending_reserve(|| removed.freed(&mark.folder.ws, mark.id, bytes, now))
    }

    /// Restore's own record, read as the intent record is: a torn tail dropped, a whole line
    /// that does not parse an error, so no branch is deleted on what cannot be read.
    fn restoring(&self, mark: &Mark) -> io::Result<bool> {
        use std::io::Read as _;
        let Some(dir) = self.removing(false)? else {
            return Ok(false);
        };
        let mut bytes = Vec::new();
        match dir
            .open_file(&restore_file(mark.id))
            .and_then(|mut file| file.read_to_end(&mut bytes))
        {
            Ok(_) => {}
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(why) => return Err(why),
        }
        let mut whole: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
        whole.pop();
        let mut begun = false;
        for line in whole
            .iter()
            .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
        {
            let value: serde_json::Value = serde_json::from_slice(line).map_err(|why| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("the restore record of {} cannot be read: {why}", mark.id),
                )
            })?;
            begun |= matches!(
                value.get("step").and_then(serde_json::Value::as_str),
                Some("restoring" | "restored")
            );
        }
        Ok(begun)
    }

    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> io::Result<()> {
        super::trash::keep_manifest(&self.state, mark.id, lines)
    }

    fn forget_manifest(&self, mark: &Mark) -> io::Result<()> {
        super::trash::forget_manifest(&self.state, mark.id)
    }

    fn kept_manifest(&self, mark: &Mark, tree: &str) -> io::Result<Vec<u8>> {
        super::trash::kept_manifest(&self.state, mark.id, tree)
    }
}

/// The folder a mark's lines name: its `marked`'s or its `clearing`'s.
/// **Whether a line of `kind` changes what the Repos view reads of its mark**
/// (`StateRecords::view_mark`'s rules, #8803): `marked` opens it, a `removed` anywhere or a
/// last `released` or `deleted` ends it, and `set_aside` gives it its note. Every other line
/// leaves it as it was, and tells no one.
pub fn changes_the_view(kind: StepKind) -> bool {
    match kind {
        StepKind::Marked
        | StepKind::Removed
        | StepKind::Released
        | StepKind::Deleted
        | StepKind::SetAside => true,
        StepKind::GitRemoving
        | StepKind::Moved
        | StepKind::Branch
        | StepKind::InPlace
        | StepKind::Deleting
        | StepKind::Emptied
        | StepKind::ForwardFailed
        | StepKind::DeleteAsked
        | StepKind::Clearing
        | StepKind::ClearingEntry
        | StepKind::Cleared => false,
    }
}

fn folder_of(lines: &[IntentLine]) -> Option<Folder> {
    match &lines.first()?.step {
        Step::Marked(marked) => Some(marked.folder()),
        Step::Clearing {
            ws, repo, piece, ..
        } => Some(Folder {
            ws: ws.clone(),
            repo: repo.clone(),
            piece: piece.clone(),
        }),
        _ => None,
    }
}

fn mark_file(id: ulid::Ulid) -> String {
    format!("{id}.jsonl")
}

/// A mark's lock.
fn lock_file(id: ulid::Ulid) -> String {
    format!("{id}.lock")
}

/// Restore's own lock on a mark.
fn restore_lock_file(id: ulid::Ulid) -> String {
    format!("{id}.restore.lock")
}

/// The mark file `name` in `dir`, read: `None` where it is not there.
fn read_mark(dir: &PrivateDirectory, name: &str) -> io::Result<Option<MarkFile>> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    match dir
        .open_file(name)
        .and_then(|mut file| file.read_to_end(&mut bytes))
    {
        Ok(_) => {}
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    }
    Ok(Some(parse(&bytes)))
}

/// **A mark file's bytes, read** (R-101, R-102): the lines before the last newline, each
/// parsed; what follows it is a torn tail, dropped. One whole line that does not parse makes
/// the whole mark unreadable.
pub fn parse(bytes: &[u8]) -> MarkFile {
    let mut whole: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
    // What follows the last newline: nothing, or a torn tail.
    whole.pop();
    let mut lines = Vec::new();
    for line in &whole {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<IntentLine>(line) {
            Ok(read) => lines.push(read),
            Err(_) => return MarkFile::Unreadable(named_in(&whole)),
        }
    }
    // A mark begins with `marked` or `clearing`: one that begins with anything else names no
    // folder of its own, and is read as unreadable, never passed by.
    let begins = lines
        .first()
        .is_none_or(|first| matches!(first.step.kind(), StepKind::Marked | StepKind::Clearing));
    if !begins {
        return MarkFile::Unreadable(None);
    }
    MarkFile::Lines(lines)
}

/// The folder an unreadable mark's first whole line names, read loosely: its `ws`, `repo`
/// and `piece`, where it has all three as strings.
fn named_in(lines: &[&[u8]]) -> Option<Folder> {
    let first = lines
        .iter()
        .find(|line| !line.iter().all(u8::is_ascii_whitespace))?;
    let value: serde_json::Value = serde_json::from_slice(first).ok()?;
    let field = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    Some(Folder {
        ws: field("ws")?,
        repo: field("repo")?,
        piece: field("piece")?,
    })
}

/// **`recover`'s first two jobs** (R-107, R-515), at `ts`: for each mark whose lock it can
/// take, the open marker made or removed as its lines say, and a mark left at `marked`
/// settled with `released`; a marker whose mark is gone, and whose lock it can take, removed.
/// A mark whose lock another holds is left as it is, whatever its writer's pid. An unreadable
/// mark is left too, and named among the set aside. A write that fails for a full disk is left
/// for the next run, and sets nothing aside.
pub fn recover(records: &StateRecords, ts: &str) -> io::Result<Recovered> {
    recover_between(records, ts, &mut |_| {})
}

/// [`recover`], with `between` called for each mark after it is listed and before its lock is
/// tried: the seam a test writes through, as another process would, in that gap.
pub fn recover_between(
    records: &StateRecords,
    ts: &str,
    between: &mut dyn FnMut(ulid::Ulid),
) -> io::Result<Recovered> {
    let mut recovered = Recovered::default();
    let mut known: Vec<ulid::Ulid> = Vec::new();
    for (id, _) in records.marks()? {
        known.push(id);
        between(id);
        let Some(_held) = records.lock(id)? else {
            continue;
        };
        // What was listed may have moved before the lock was had: the mark is read again
        // under it, and decided from that alone.
        let lines = match records.read(id)? {
            Some(MarkFile::Lines(lines)) => lines,
            Some(MarkFile::Unreadable(_)) => {
                recovered.set_aside.push(id.to_string());
                continue;
            }
            None => continue,
        };
        // A `marked` mark whose folder may be in the trash (a run that died between its rename
        // and `moved`) is not released here: `sweep::recover` puts its folder back first.
        let settles = match lines.as_slice() {
            [only] if only.step.kind() == StepKind::Marked && !records.in_trash(id) => {
                folder_of(&lines)
            }
            _ => None,
        };
        let done = if let Some(folder) = settles {
            let mark = Mark { id, folder };
            records
                .step(
                    &mark,
                    Step::Released {
                        ts: ts.to_owned(),
                        why: "purlis stopped before it moved the folder".to_owned(),
                    },
                )
                .map(|()| recovered.settled.push(id.to_string()))
        } else {
            records.mark_as(id, &lines)
        };
        match done {
            Ok(()) => {}
            Err(why) if why.kind() == io::ErrorKind::StorageFull => {
                tracing::warn!("purlis: mark {id} is left for the next run: {why}");
            }
            Err(why) => return Err(why),
        }
    }
    for (folder, id) in markers(records)? {
        if known.contains(&id) {
            continue;
        }
        // A marker whose mark file is gone: removed only by whoever can take its lock.
        let Some(_held) = records.lock(id)? else {
            continue;
        };
        match records.set_marker(id, &folder, false) {
            Ok(()) => {}
            Err(why) if why.kind() == io::ErrorKind::StorageFull => {
                tracing::warn!("purlis: a marker of {id} is left for the next run: {why}");
            }
            Err(why) => return Err(why),
        }
    }
    Ok(recovered)
}

/// Every open marker under `<state>/removing/open`, with the id it holds; one that does not
/// hold an id is passed by. Each folder is listed and opened through its parent's held
/// descriptor, never through a link.
fn markers(records: &StateRecords) -> io::Result<Vec<(Folder, ulid::Ulid)>> {
    let Some(removing) = records.removing(false)? else {
        return Ok(Vec::new());
    };
    let open = match removing.open_dir(OPEN, false) {
        Ok(open) => open,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    let mut found = Vec::new();
    for ws in open.names()? {
        let at_ws = open.open_dir(&ws, false)?;
        for repo in at_ws.names()? {
            let at_repo = at_ws.open_dir(&repo, false)?;
            for piece in at_repo.names()? {
                let folder = Folder {
                    ws: ws.clone(),
                    repo: repo.clone(),
                    piece,
                };
                if let Some(id) = records
                    .marker_of(&folder)?
                    .and_then(|text| text.trim().parse::<ulid::Ulid>().ok())
                {
                    found.push((folder, id));
                }
            }
        }
    }
    Ok(found)
}
