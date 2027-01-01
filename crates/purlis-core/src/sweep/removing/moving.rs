// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Steps 10 and 11, through the trash** (A3b.2, #8158, design §3.4 *Move*, *Every step has a
//! direction*, *A roll-forward that keeps failing*, *Set aside*; §3.5 *Where* 3): what a removal
//! does after its judge where the run is given a [`TrashPath`]. No production caller gives one
//! until A4.2's switch (B-12), so `remove_as` stays the path there.
//!
//! - **Step 10**: the folder renamed into its trash entry ([`trash::move_in`]), the next place
//!   tried on `EXDEV`; a rename refused by an open handle tried again
//!   [`super::super::Limits::rename_retries`] times over `rename_retry_over`, each wait on T1's
//!   clock, never a sleep. A failure unlocks git's registration, ends the mark `released`, and is
//!   a section 3.9 failure ([`FailWhy`]).
//! - **Step 11**: M1 of the entry ([`manifest::again`]), and git's lock on the registration read
//!   again: purlis's own for this mark, or the folder is kept (the record's digest leaves
//!   `locked` out, #8158's review). Equal to M0 on both digests: `moved`. Different: renamed
//!   back, unlocked, `released` ("it changed while purlis was removing it"). A rename back that
//!   fails sets the entry aside as `CouldNotPutBack(why)`, M0's tree manifest kept.
//! - **The direction rule** (R-118, C4): before step 10 a failure releases the mark with the
//!   folder in place; between 10 and 11 the folder goes back or is set aside; from `moved` on the
//!   removal only rolls forward, and nothing here writes `released` after it.
//! - **Another disk** (R-138, D14.1): `Mode::Auto` leaves the folder in place,
//!   [`Removal::OtherDisk`]; the person's Remove appends `in_place` and deletes it where it
//!   stands through the `Deleter` seam.
//! - **The roll-forward** (R-119, R-123): from step 12 on, a failure is counted with a
//!   `forward_failed` line, never for `DiskFull` or a lock not had, at most once a run; at
//!   [`super::super::Limits::set_aside_after`] the entry is set aside as `CouldNotFinish(why)`.
//!   Nothing automatic touches a set-aside entry again; the person's **Finish removing**
//!   ([`finish_removing`]) rolls one forward.
//!
//! **Every doubt keeps the folder** (fail closed): a walk that cannot be made, a lock that is
//! not this mark's, a trash entry not found, each puts the folder back or sets it aside.

use std::io;
use std::path::{Path, PathBuf};

use crate::piececlaim;
use crate::repocmd::Say;
use crate::worktree::{self, Located};

use super::super::clearing;
use super::super::deleter::{Entry, NotDeleted};
use super::super::reading::{Broker, Candidate, plain};
use super::super::trash::{self, Landed, PutBack};
use super::super::{
    Asked, Digests, FailWhy, Failure, InPlace, Mark, Marked, Mode, Moved, Place, PlaceRoot,
    Removal, SetAsideWhy, Step, StepKind, TrashPath, manifest, said,
};
use super::{
    CHANGED_WHILE_REMOVING, Stop, Stopped, Taken, Went, before_the_move, finish_checked,
    mark_clock, release, unlock_own, unread_stop,
};

/// **One removal through the trash**: what [`through_the_trash`] removes, and with what.
pub(super) struct Removing<'a> {
    pub(super) plane: &'a Path,
    pub(super) asked: &'a Asked<'a>,
    pub(super) now: jiff::Timestamp,
    pub(super) one: &'a Candidate,
    pub(super) mark: &'a Mark,
    pub(super) marked: &'a Marked,
    pub(super) broker: &'a dyn Broker,
    pub(super) trash: &'a TrashPath<'a>,
    pub(super) at: &'a Located,
}

impl Removing<'_> {
    fn named(&self) -> String {
        plain(&self.one.folder).named()
    }

    fn failure(&self, step: StepKind, why: FailWhy) -> Failure {
        Failure {
            step,
            why,
            tip: self.one.tip.clone().unwrap_or_default(),
        }
    }

    /// Git's lock on the registration taken off where this mark wrote it, inside the checked
    /// folder, every git call held to the mark's clock: why where it could not be, or the
    /// reason of another's lock.
    fn unlock(&self) -> Result<Option<String>, String> {
        let mut unlocked = None;
        let ran = self.broker.in_folder(
            self.plane,
            &self.one.folder,
            self.asked.isolation,
            &mut || {
                let (answer, timed_out) =
                    worktree::git::mark::within(mark_clock(self.asked.limits), || {
                        unlock_own(self.plane, &self.one.folder, self.mark.id)
                    });
                unlocked = Some(if timed_out {
                    Err(super::GIT_TOOK_TOO_LONG.to_owned())
                } else {
                    answer
                });
            },
        );
        match (ran, unlocked) {
            (Ok(()), Some(answer)) => answer,
            (Err(why), _) => Err(why),
            (Ok(()), None) => Err("git's lock on its record was not taken off".to_owned()),
        }
    }

    /// The folder is where it was: its registration unlocked, the mark released for `stop`, the
    /// chat's claim let go of, and what the run answers.
    fn released(&self, stop: Stop, took: piececlaim::Took, say: &mut dyn FnMut(Say)) -> Went {
        let stop = match self.unlock() {
            Err(why) => Stop::Failed(FailWhy::Git(why)),
            Ok(Some(reason)) => Stop::Kept(super::PruneKept::Locked(Some(reason))),
            Ok(None) => stop,
        };
        // A move or a record refused says so in its own words: `Stop::why` is the judge's.
        let why = match &stop {
            Stop::Failed(FailWhy::Git(_) | FailWhy::GitBusy) | Stop::Kept(_) => stop.why(),
            Stop::Failed(fail) => fail.short(),
        };
        release(self.asked.records, self.mark, self.now, why.clone());
        piececlaim::let_go(
            self.plane,
            self.at,
            self.asked.asker.who,
            took,
            false,
            self.now,
        );
        match stop {
            Stop::Kept(kept) => Went::Kept(kept),
            Stop::Failed(fail) => {
                say(Say::Fail(format!("{}: {why}", self.named()).into()));
                Went::Failed(self.failure(StepKind::Moved, fail))
            }
        }
    }
}

/// **Steps 7 to 15 of `r`'s folder through the trash** (see the module): its judge, the move,
/// the check, then steps 12 to 15 and the deletion. `took` is the chat's claim, let go of at
/// the end.
pub(super) fn through_the_trash(
    r: &Removing<'_>,
    took: piececlaim::Took,
    say: &mut dyn FnMut(Say),
) -> Went {
    let named = r.named();
    // Steps 7 to 9, git's registration kept locked where they pass.
    let (path, record, m0) = match before_the_move(
        r.plane, r.asked, r.now, r.one, r.mark, r.marked, r.broker, true,
    ) {
        Ok(Some(taken)) => taken,
        Ok(None) => return r.released(unread_stop("it is not there".to_owned()), took, say),
        Err(stop) => {
            let why = stop.why();
            release(r.asked.records, r.mark, r.now, why.clone());
            piececlaim::let_go(r.plane, r.at, r.asked.asker.who, took, false, r.now);
            return match stop {
                Stop::Kept(kept) => Went::Kept(kept),
                Stop::Failed(fail) => {
                    say(Say::Fail(format!("{named}: {why}").into()));
                    Went::Failed(r.failure(StepKind::Marked, fail))
                }
            };
        }
    };

    // Step 10. Before it a failure ends `released`, the folder in place.
    let (place, dev, ino) = match step_ten(r, &path) {
        Ok(Landed::Trash { place, dev, ino }) => (place, dev, ino),
        Ok(Landed::OtherDisk) => return other_disk(r, (path, record, m0), took, say),
        Err(fail) => return r.released(Stop::Failed(fail), took, say),
    };

    // Step 11. Between 10 and 11 the folder goes back, or is set aside.
    let entry = place.in_places(&r.trash.places);
    let back = |stop: Stop, say: &mut dyn FnMut(Say)| {
        put_back(r, &path, &place, (dev, ino), stop, took, say)
    };
    let Some(entry) = entry else {
        return back(
            unread_stop("its trash entry could not be found".to_owned()),
            say,
        );
    };
    let m1 = match manifest::again(&entry, &record, &m0) {
        Ok(m1) if m1.same(&m0) => m1,
        Ok(_) => return back(unread_stop(CHANGED_WHILE_REMOVING.to_owned()), say),
        Err(why) => {
            return back(
                unread_stop(format!("purlis could not read all of it: {why}")),
                say,
            );
        }
    };
    // M1 leaves git's `locked` out, as M0 does: whose lock it is now is read here, after M1
    // and before `moved`, so a lock another put on in the meantime keeps the folder.
    if let Err(stop) = still_locked_by(&record, r.mark.id) {
        return back(stop, say);
    }
    let moved = Step::Moved(Box::new(Moved {
        ts: r.now.to_string(),
        trash: place.clone(),
        dev,
        ino,
        manifest: Digests {
            tree: m1.tree.clone(),
            record: m1.record.clone(),
        },
        entries: m1.entries,
    }));
    if let Err(why) = r.asked.records.step(r.mark, moved) {
        // A line refused may have reached the records all the same (its sync failed): only
        // where they are read and hold no `moved` is the folder put back. Otherwise it stays in
        // the trash, never released, and the next run rolls it forward (R-118).
        let recorded = r
            .asked
            .records
            .steps_of(r.mark.id)
            .map(|steps| steps.is_none_or(|steps| through_trash(&steps)));
        if let Ok(false) = recorded {
            return back(Stop::Failed(not_recorded(&why)), say);
        }
        piececlaim::let_go(r.plane, r.at, r.asked.asker.who, took, true, r.now);
        say(Say::Fail(format!("{named}: {why}").into()));
        return Went::Failed(r.failure(StepKind::Moved, not_recorded(&why)));
    }

    // From `moved` on, the removal only rolls forward; it is said once its line is written.
    let finished = finish_checked(
        r.plane,
        r.asked,
        r.mark,
        r.marked,
        r.asked.who,
        r.now,
        &mut worktree::standing::patiently(),
        say,
    );
    // The folder left its place: a claim this chat held goes with it.
    piececlaim::let_go(r.plane, r.at, r.asked.asker.who, took, true, r.now);
    match finished {
        Ok(line) => {
            say(Say::Done(
                super::super::said::removed(
                    &named,
                    line.checkout_bytes,
                    &line.branch_name,
                    line.branch,
                    line.id,
                )
                .into(),
            ));
            super::say_kept_branch(r.asked, r.one, r.marked, say);
            // The folder is removed: a delete that waits is the next run's roll-forward's, and
            // counted there.
            if let Some(queue) = r.trash.queue {
                // The core lets go of the mark's lock; the deleting child takes it (D28.34).
                queue.later(r.mark.id);
            } else if let Some(Rolled::Stopped(stopped)) =
                delete_entry(r.asked, r.trash, r.mark, r.now, false)
            {
                tracing::warn!(
                    "purlis: a trash entry waits for the next run: {}",
                    stopped.said
                );
            }
            Went::Removed(Box::new(line))
        }
        Err(Stopped { step, why, said }) => {
            say(Say::Fail(format!("{named}: {said}").into()));
            Went::Failed(r.failure(step, why))
        }
    }
}

/// The failure a step's line that could not be recorded is: a full disk as itself, anything
/// else said as the record's refusal.
fn not_recorded(why: &io::Error) -> FailWhy {
    match FailWhy::of_io(why) {
        FailWhy::DiskFull => FailWhy::DiskFull,
        _ => FailWhy::Git(format!("its removal could not be recorded: {why}")),
    }
}

/// **Step 10**: `path` renamed into its trash entry, an open handle's refusal tried again on
/// T1's clock. Where it went, or the failure.
fn step_ten(r: &Removing<'_>, path: &Path) -> Result<Landed, FailWhy> {
    let limits = r.asked.limits;
    let each = u64::try_from(
        limits
            .rename_retry_over
            .checked_div(u32::try_from(limits.rename_retries).unwrap_or(u32::MAX))
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX);
    let mut retries = limits.rename_retries;
    loop {
        match trash::move_in(
            &r.trash.places,
            &r.one.folder.ws,
            path,
            r.mark.id,
            r.trash.rename,
        ) {
            Ok(landed) => return Ok(landed),
            Err(trash::Refused::Move { why, .. }) => {
                let fail = FailWhy::of_io(&why);
                if fail == FailWhy::InUse && retries > 0 {
                    retries -= 1;
                    let time = r.trash.time;
                    time.wait_until(time.monotonic().saturating_add(each));
                    continue;
                }
                return Err(fail);
            }
            Err(refused) => return Err(refused_why(&refused)),
        }
    }
}

/// **Why a move into the trash was refused**, as the window says it (R-197).
pub(in crate::sweep) fn refused_why(refused: &trash::Refused) -> FailWhy {
    match refused {
        trash::Refused::Move { why, .. } => FailWhy::of_io(why),
        // The system's own error says what it was; a trash place that is not purlis's own is
        // no git refusal, so what `of_io` leaves to git is the place refused.
        trash::Refused::Trash { why, .. } => match FailWhy::of_io(why) {
            FailWhy::Git(_) => FailWhy::NoPermission(why.to_string()),
            fail => fail,
        },
        // What stands at the folder's place is not the folder judged: no move is made.
        trash::Refused::Source { .. }
        | trash::Refused::Swapped { .. }
        | trash::Refused::Outside(_) => FailWhy::NameTaken,
    }
}

/// The most of `<record>/locked` read: a lock reason is one short line.
const LOCK_READ_AT_MOST: u64 = 4 * 1024;

/// Whether git's lock on the registration whose record is `record` is still mark `mark`'s:
/// `<record>/locked` opened without following a link and without waiting (`O_NONBLOCK`), a
/// regular file by its own descriptor, read to at most [`LOCK_READ_AT_MOST`]. Another's reason,
/// a FIFO, a device or a file past that keeps the folder as locked by another; none, or one that
/// cannot be read, keeps it as not known.
fn still_locked_by(record: &Path, mark: ulid::Ulid) -> Result<(), Stop> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let locked_by_another =
        |reason: Option<String>| Err(Stop::Kept(super::PruneKept::Locked(reason)));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(record.join("locked"))
        .and_then(|file| Ok((file.metadata()?, file)));
    let (found, file) = match file {
        Ok(opened) => opened,
        Err(why) => {
            return Err(unread_stop(format!(
                "git's lock on its record is no longer this removal's ({why})"
            )));
        }
    };
    if !found.is_file() || found.len() > LOCK_READ_AT_MOST {
        return locked_by_another(None);
    }
    let mut reason = String::new();
    match file
        .take(LOCK_READ_AT_MOST.saturating_add(1))
        .read_to_string(&mut reason)
    {
        Ok(read) if u64::try_from(read).unwrap_or(u64::MAX) > LOCK_READ_AT_MOST => {
            locked_by_another(None)
        }
        Ok(_) if reason.trim_end() == super::super::lock_reason(mark) => Ok(()),
        Ok(_) => locked_by_another(Some(reason.trim_end().to_owned())),
        Err(why) => Err(unread_stop(format!(
            "git's lock on its record is no longer this removal's ({why})"
        ))),
    }
}

/// **Between steps 10 and 11, the folder goes back** (R-116, R-118): renamed back from `place`
/// to `path`, then released for `stop`. Where the rename back fails, or something now stands at
/// `path`, the entry is set aside as `CouldNotPutBack`, its kept tree manifest left for
/// **Delete it…** and git's registration left locked for **Put it back**; never released while
/// it is in the trash.
fn put_back(
    r: &Removing<'_>,
    path: &Path,
    place: &Place,
    identity: (u64, u64),
    stop: Stop,
    took: piececlaim::Took,
    say: &mut dyn FnMut(Say),
) -> Went {
    let why = match trash::move_back(
        &r.trash.places,
        &r.one.folder.ws,
        path,
        place,
        identity,
        r.trash.rename,
    ) {
        Ok(()) => return r.released(stop, took, say),
        Err(PutBack::PlaceTaken(at)) => FailWhy::PlaceTaken(at),
        Err(PutBack::Failed(why)) => FailWhy::of_io(&why),
    };
    piececlaim::let_go(r.plane, r.at, r.asked.asker.who, took, false, r.now);
    set_aside(
        r.asked,
        r.mark,
        r.now,
        place,
        SetAsideWhy::CouldNotPutBack(why),
        &r.trash.places,
        say,
    )
}

/// **Sets `mark`'s entry at `place` aside for `why`** (R-120): its `set_aside` line, then what
/// the run answers of it. Nothing automatic touches it again. Best-effort: a line that cannot
/// be written leaves the mark for recovery, which finds the entry where it is.
fn set_aside(
    asked: &Asked<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
    place: &Place,
    why: SetAsideWhy,
    places: &trash::Places<'_>,
    say: &mut dyn FnMut(Say),
) -> Went {
    set_aside_in(asked.records, mark, now, place, why, places, say)
}

/// [`set_aside`], in `records`: what the deleting child sets aside with, which has no run.
pub(super) fn set_aside_in(
    records: &dyn super::super::Records,
    mark: &Mark,
    now: jiff::Timestamp,
    place: &Place,
    why: SetAsideWhy,
    places: &trash::Places<'_>,
    say: &mut dyn FnMut(Say),
) -> Went {
    if let Err(not) = records.step(
        mark,
        Step::SetAside {
            ts: now.to_string(),
            at: place.clone(),
            why: why.clone(),
        },
    ) {
        tracing::warn!("purlis: an entry set aside was not recorded: {not}");
    }
    let path = place
        .in_places(places)
        .unwrap_or_else(|| PathBuf::from(&place.path))
        .display()
        .to_string();
    say(Say::Fail(
        format!(
            "{}: {}",
            plain(&mark.folder).named(),
            said::set_aside(&why, &path)
        )
        .into(),
    ));
    Went::Stays(Removal::SetAside { why, path })
}

/// **A folder on another disk** (R-138, R-518, design §3.5 *Where* 3): both places answered
/// `EXDEV`, and nothing moved. `Mode::Auto` and `Mode::Prune` leave it for the person, released, standing
/// [`Removal::OtherDisk`]. The person's Remove appends `in_place` with the root's device and
/// inode and M0, and deletes it where it stands through the `Deleter` seam: `deleting` before its
/// first unlink, `emptied` when it is gone, then steps 12 to 15 and `deleted`. A difference from
/// M0 sets it aside where it stands.
fn other_disk(
    r: &Removing<'_>,
    (path, _, m0): Taken,
    took: piececlaim::Took,
    say: &mut dyn FnMut(Say),
) -> Went {
    // Only the person's act deletes a folder where it stands: an automatic run or a prune, the
    // brokered prune included, leaves it for the person.
    if !matches!(r.asked.mode, Mode::You { .. }) {
        say(Say::Info(
            format!("{}: {}", r.named(), said::OTHER_DISK).into(),
        ));
        return match r.released(unread_stop(said::OTHER_DISK.to_owned()), took, say) {
            Went::Kept(_) => Went::Stays(Removal::OtherDisk),
            other => other,
        };
    }
    let (dev, ino) = match root_of(&path) {
        Ok(identity) => identity,
        Err(why) => {
            return r.released(
                unread_stop(format!("purlis could not read it again: {why}")),
                took,
                say,
            );
        }
    };
    let in_place = Step::InPlace(Box::new(InPlace {
        ts: r.now.to_string(),
        dev,
        ino,
        manifest: Digests {
            tree: m0.tree.clone(),
            record: m0.record.clone(),
        },
        entries: m0.entries,
    }));
    if let Err(why) = r.asked.records.step(r.mark, in_place) {
        // Nothing was moved or deleted yet: the folder is at its place, whatever was recorded.
        return r.released(Stop::Failed(not_recorded(&why)), took, say);
    }
    piececlaim::let_go(r.plane, r.at, r.asked.asker.who, took, false, r.now);
    match roll_forward(
        r.plane,
        r.asked,
        r.trash,
        r.mark,
        r.marked,
        r.asked.who,
        false,
        r.now,
        say,
    ) {
        Rolled::Removed(line) => Went::Removed(line),
        Rolled::Aside(went) => went,
        Rolled::Stopped(Stopped { step, why, said }) => {
            say(Say::Fail(format!("{}: {said}", r.named()).into()));
            Went::Failed(r.failure(step, why))
        }
    }
}

/// The device and inode of the folder at `path`, read without following a link.
pub(in crate::sweep) fn root_of(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let found = path.symlink_metadata()?;
    if !found.is_dir() {
        return Err(io::Error::other("it is not a folder"));
    }
    Ok((found.dev(), found.ino()))
}

/// **Where a mark's folder is, for the `Deleter`**: a `moved` mark's trash entry, or an
/// `in_place` mark's own place; its identity and the `tree` digest it must still match.
struct Deletable {
    place: Place,
    path: PathBuf,
    dev: u64,
    ino: u64,
    tree: String,
    in_place: bool,
}

/// What `steps` say is to be deleted, and where.
fn deletable(
    plane: &Path,
    marked: &Marked,
    steps: &[Step],
    places: &trash::Places<'_>,
) -> Option<Deletable> {
    steps.iter().find_map(|step| match step {
        Step::Moved(moved) => Some(Deletable {
            path: moved.trash.in_places(places)?,
            place: moved.trash.clone(),
            dev: moved.dev,
            ino: moved.ino,
            tree: moved.manifest.tree.clone(),
            in_place: false,
        }),
        Step::InPlace(in_place) => {
            // Below the run's plane, which must be the trash places' plane however either is
            // spelled: compared as canonical paths, never as written.
            let named = worktree::path_for(plane, &marked.ws, &marked.repo, &marked.piece).ok()?;
            let below = named.strip_prefix(plane).ok()?;
            if std::fs::canonicalize(plane).ok()? != std::fs::canonicalize(places.plane).ok()? {
                return None;
            }
            let path = places.plane.join(below);
            let below = below.to_str()?.to_owned();
            Some(Deletable {
                place: Place {
                    at: PlaceRoot::Plane,
                    path: below,
                },
                path,
                dev: in_place.dev,
                ino: in_place.ino,
                tree: in_place.manifest.tree.clone(),
                in_place: true,
            })
        }
        _ => None,
    })
}

/// **What a roll-forward came to.**
enum Rolled {
    Removed(Box<super::super::RemovedLine>),
    /// The entry was set aside, as the run answers it.
    Aside(Went),
    /// A step failed, and why.
    Stopped(Stopped),
}

/// **Rolls `mark` forward from where its steps stand** (R-118, R-138): an `in_place` folder
/// deleted where it stands (`deleting`, `emptied`); then steps 12 to 15 where `removed` is not
/// written; then a trash entry deleted, or an `in_place` mark's `deleted` written. Each reads
/// what is there first, so it repeats safely. `who` is whose act the piece-log line names;
/// `finishing`, the person's Finish removing, deletes an entry set aside.
#[allow(clippy::too_many_arguments)]
fn roll_forward(
    plane: &Path,
    asked: &Asked<'_>,
    trash: &TrashPath<'_>,
    mark: &Mark,
    marked: &Marked,
    who: &crate::pieces::Who,
    finishing: bool,
    now: jiff::Timestamp,
    say: &mut dyn FnMut(Say),
) -> Rolled {
    let records = asked.records;
    let read = |step: StepKind| Stopped::records(step);
    let steps = match records.steps_of(mark.id) {
        Ok(Some(steps)) => steps,
        Ok(None) => {
            return Rolled::Stopped(read(StepKind::Moved)(io::Error::other(
                "its record cannot be found",
            )));
        }
        Err(why) => return Rolled::Stopped(read(StepKind::Moved)(why)),
    };
    let has = |kind: StepKind| steps.iter().any(|step| step.kind() == kind);
    let Some(there) = deletable(plane, marked, &steps, &trash.places) else {
        return Rolled::Stopped(Stopped::git(
            StepKind::Moved,
            "where its folder is could not be read from its record".to_owned(),
        ));
    };
    // The in-place delete comes before steps 12 to 15: the folder must be gone first.
    let mut emptied = steps.iter().find_map(|step| match step {
        Step::Emptied { bytes, .. } => Some(*bytes),
        _ => None,
    });
    if there.in_place && emptied.is_none() {
        match delete(
            records,
            asked.limits.manifest_depth,
            trash,
            mark,
            &there,
            has(StepKind::Deleting),
            now,
        ) {
            Ok(bytes) => {
                if let Err(why) = records.step(
                    mark,
                    Step::Emptied {
                        ts: now.to_string(),
                        bytes,
                    },
                ) {
                    return Rolled::Stopped(read(StepKind::Emptied)(why));
                }
                emptied = Some(bytes);
            }
            Err(Deleted::Aside(why)) => {
                return Rolled::Aside(set_aside(
                    asked,
                    mark,
                    now,
                    &there.place,
                    why,
                    &trash.places,
                    say,
                ));
            }
            Err(Deleted::Later(why)) => return Rolled::Stopped(why),
        }
    }
    let line = if has(StepKind::Removed) {
        let line = marked.removed_line(
            mark.id,
            super::last_branch(&steps).map_or(super::super::BranchFate::Kept, |o| o.fate()),
        );
        // `removed` is written: its Removed line is checked for, and written from the record
        // where it is not there (design §3.5's `removed` row).
        let written = match records.has_removed(mark) {
            Ok(written) => written,
            Err(why) => return Rolled::Stopped(read(StepKind::Removed)(why)),
        };
        if !written && let Err(why) = records.removed(&line) {
            return Rolled::Stopped(read(StepKind::Removed)(why));
        }
        line
    } else {
        let mut wait = worktree::standing::patiently();
        match finish_checked(plane, asked, mark, marked, who, now, &mut wait, say) {
            Ok(line) => line,
            Err(stopped) => return Rolled::Stopped(stopped),
        }
    };
    match emptied {
        Some(bytes) => {
            if !has(StepKind::Deleted) {
                if let Err(why) = records.step(
                    mark,
                    Step::Deleted {
                        ts: now.to_string(),
                        bytes,
                    },
                ) {
                    return Rolled::Stopped(read(StepKind::Deleted)(why));
                }
                // What it freed, where it is known: 0 is a folder found gone (R-162).
                if bytes > 0
                    && let Err(why) = records.freed(mark, bytes, now)
                {
                    tracing::warn!("purlis: what an in-place delete freed was not recorded: {why}");
                }
            }
            if let Err(why) = records.settle_marker(mark) {
                tracing::warn!("purlis: an in-place removal's marker was not settled: {why}");
            }
        }
        None => {
            // A delete that waits stops the roll-forward, so it is counted (R-119).
            // The person's Finish removing deletes here, in-process, under the core's lock: the
            // person waits on its answer, and the child never deletes what is set aside.
            if let Some(queue) = trash.queue
                && !finishing
            {
                // The core lets go of the mark's lock; the deleting child takes it (D28.34).
                if !has(StepKind::Deleted) && !set_aside_now(&steps) {
                    queue.later(mark.id);
                }
            } else if let Some(rolled) = delete_entry(asked, trash, mark, now, finishing) {
                return rolled;
            }
        }
    }
    Rolled::Removed(Box::new(line))
}

/// **Why a delete through the seam did not end.**
enum Deleted {
    /// The entry is set aside, for this why.
    Aside(SetAsideWhy),
    /// It is tried again at the next run: a full disk, or what could not be written or read.
    Later(Stopped),
}

/// **`there`, deleted through the `Deleter` seam** under the mark's lock, which its caller
/// holds: its kept tree manifest read back first (one that cannot be read deletes nothing), and
/// `deleting` appended before the first unlink. With `remainder` an earlier deleter began. A
/// folder at neither place is done, its bytes counted as 0.
fn delete(
    records: &dyn super::super::Records,
    depth: usize,
    trash: &TrashPath<'_>,
    mark: &Mark,
    there: &Deletable,
    remainder: bool,
    now: jiff::Timestamp,
) -> Result<u64, Deleted> {
    // A delete that began and whose folder is gone ended before the run died: nothing is left
    // to delete, and the bytes it freed are not known again.
    // An `in_place` folder is reached as its place below the project's root, by a held walk:
    // a link on the way, or a path that is not plain, sets it aside, never followed (the
    // `repos` ruling on instruction 269). A trash entry is below a place purlis made private.
    // Each is reached by a held walk from its own root, so a link on the way never makes an
    // entry read as gone.
    let found = there
        .place
        .open_held(there.place.root_in(&trash.places))
        .map(|_| ())
        .map_err(|why| (why.kind() == io::ErrorKind::NotFound, why));
    match found {
        Ok(()) => {}
        // A folder at neither place is gone, whether a delete began or not: nothing is left to
        // delete, the removal rolls forward (design §3.4's recovery rows), and the bytes it
        // freed are not known (0). Nothing it went to is touched.
        Err((true, _)) => return Ok(0),
        // One reached through a link, or by a path that is not plain, is not where purlis put
        // it: set aside, never deleted.
        Err((false, why)) => {
            tracing::warn!("purlis: a removed folder is not where it was: {why}");
            return Err(Deleted::Aside(SetAsideWhy::Unexpected));
        }
    }
    let kept = records
        .kept_manifest(mark, &there.tree)
        .map_err(|why| Deleted::Later(Stopped::records(StepKind::Deleting)(why)))?;
    let entry = Entry {
        path: &there.path,
        place: &there.place,
        places: &trash.places,
        dev: there.dev,
        ino: there.ino,
        kept: &kept,
        depth,
        remainder,
    };
    let mut deleting = || {
        if remainder {
            return Ok(());
        }
        records.step(
            mark,
            Step::Deleting {
                ts: now.to_string(),
            },
        )
    };
    match trash.deleter.delete(&entry, &mut deleting) {
        Ok(bytes) => Ok(bytes),
        Err(NotDeleted::Changed(why)) => {
            tracing::warn!("purlis: a removed folder changed before it was deleted: {why}");
            Err(Deleted::Aside(SetAsideWhy::ChangedAfterRemoval))
        }
        Err(NotDeleted::NotRecorded(why)) => {
            Err(Deleted::Later(Stopped::records(StepKind::Deleting)(why)))
        }
        Err(NotDeleted::Failed(why)) => match FailWhy::of_io(&why) {
            // A full disk is retried at the next run, never set aside.
            FailWhy::DiskFull => Err(Deleted::Later(Stopped {
                step: StepKind::Deleting,
                why: FailWhy::DiskFull,
                said: why.to_string(),
            })),
            fail => Err(Deleted::Aside(SetAsideWhy::CouldNotDelete(fail))),
        },
    }
}

/// **After `removed`, the trash entry deleted** (design §3.5 *Deletion*): only an entry whose
/// mark has `removed`, no `deleted`, and is not set aside, or is and `finishing` (the person's
/// Finish removing); `deleted` appended with the bytes it freed, and its empty mark folder taken
/// away. [`Rolled::Aside`] where it was set aside instead, [`Rolled::Stopped`] where it waits for
/// the next run; nothing where it went or is not this one's to delete.
fn delete_entry(
    asked: &Asked<'_>,
    trash: &TrashPath<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
    finishing: bool,
) -> Option<Rolled> {
    delete_entry_in(
        asked.records,
        asked.limits.manifest_depth,
        trash,
        mark,
        now,
        finishing,
    )
}

/// [`delete_entry`], in `records`, no folder walked deeper than `depth`: what the deleting child
/// runs under the lock it took (A4.1). `deleted` is followed by the `freed_for` line with the
/// same bytes, the deleter's own count (R-162), and the empty `<trash>/<mark>/` is taken away
/// through a held walk (R-169).
fn delete_entry_in(
    records: &dyn super::super::Records,
    depth: usize,
    trash: &TrashPath<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
    finishing: bool,
) -> Option<Rolled> {
    let steps = match records.steps_of(mark.id) {
        Ok(Some(steps)) => steps,
        Ok(None) => return None,
        Err(why) => {
            tracing::warn!("purlis: a trash entry waits, its record unread: {why}");
            return None;
        }
    };
    let Some(Step::Marked(marked)) = steps.first() else {
        return None;
    };
    let has = |kind: StepKind| steps.iter().any(|step| step.kind() == kind);
    if !has(StepKind::Removed) || has(StepKind::Deleted) || (set_aside_now(&steps) && !finishing) {
        return None;
    }
    let there = deletable(trash.places.plane, marked, &steps, &trash.places)?;
    if there.in_place {
        return None;
    }
    match delete(
        records,
        depth,
        trash,
        mark,
        &there,
        has(StepKind::Deleting),
        now,
    ) {
        Ok(bytes) => {
            if let Err(why) = records.step(
                mark,
                Step::Deleted {
                    ts: now.to_string(),
                    bytes,
                },
            ) {
                tracing::warn!("purlis: a deleted entry's end was not recorded: {why}");
            } else if bytes > 0
                && let Err(why) = records.freed(mark, bytes, now)
            {
                // 0 is an entry found gone: what it freed is not known, so no line says 0.
                tracing::warn!("purlis: what a deleted entry freed was not recorded: {why}");
            }
            // An empty `<trash>/<mark>/` goes with its entry, reached by a held walk.
            if let Err(why) = mark_folder_away(&there.place, &trash.places) {
                tracing::warn!("purlis: an empty mark folder stays: {why}");
            }
            None
        }
        Err(Deleted::Aside(why)) => Some(Rolled::Aside(set_aside_in(
            records,
            mark,
            now,
            &there.place,
            why,
            &trash.places,
            &mut |_| {},
        ))),
        Err(Deleted::Later(stopped)) => Some(Rolled::Stopped(stopped)),
    }
}

/// **What the deleting child's work on one mark came to** (A4.1): the line it wrote is its
/// outcome (R-052's later part), and this says which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The entry is gone: `deleted` written with these bytes, or, for an `in_place` folder,
    /// `emptied`, its steps 12 to 15 the app's next pass's.
    Deleted(u64),
    /// The entry is set aside, for this why: a `set_aside` line written.
    SetAside(SetAsideWhy),
    /// Nothing more was deleted, and it is tried again at the next run, for this why.
    Later(String),
    /// Nothing of this mark's is the child's to delete, for this why: nothing written.
    Nothing(String),
}

/// **The deleting child's one act on `mark`**, under the lock the child took (A4.1, R-141,
/// D28.34), on the state its record holds as read now, never on what it was spawned for:
///
/// - a mark with `removed`, no `deleted`, not set aside, whose folder was `moved` into the trash:
///   its entry deleted through `trash.deleter` ([`delete_entry_in`]), then `deleted` and the
///   `freed_for` line;
/// - an `in_place` mark with no `emptied`: its folder deleted where it stands, then `emptied`;
/// - a `cleared` mark: each entry of its mark folder that a `clearing_entry` line names by its
///   device and inode, with no comparison, since what is in it is disposable, and each one an
///   `in_place` line names where it stands in its folder (R-637); then `deleted`.
///
/// Anything else is left alone, nothing written: a mark set aside, released, already deleted,
/// asked to be deleted by the person (**Delete it…** is its own path), not yet `removed`, or one
/// whose record cannot be read.
pub fn by_the_child(
    records: &dyn super::super::Records,
    limits: &super::super::Limits,
    trash: &TrashPath<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
) -> Ended {
    let depth = limits.manifest_depth;
    let nothing = |why: &str| Ended::Nothing(why.to_owned());
    let steps = match records.steps_of(mark.id) {
        Ok(Some(steps)) => steps,
        Ok(None) => return nothing("there is no record of it"),
        Err(why) => return Ended::Nothing(format!("its record cannot be read: {why}")),
    };
    let has = |kind: StepKind| steps.iter().any(|step| step.kind() == kind);
    if has(StepKind::Deleted) {
        return nothing("it is deleted already");
    }
    if set_aside_now(&steps) {
        return nothing("it is set aside");
    }
    if has(StepKind::DeleteAsked) {
        return nothing("the person's Delete it… deletes it");
    }
    if has(StepKind::Released) {
        return nothing("its mark was released");
    }
    match steps.first() {
        Some(Step::Clearing { .. }) => {
            return if has(StepKind::Cleared) {
                cleared_by_the_child(records, limits, trash, mark, &steps, now)
            } else {
                nothing("its clearing has not ended")
            };
        }
        Some(Step::Marked(_)) => {}
        _ => return nothing("its record does not begin with its mark"),
    }
    let Some(Step::Marked(marked)) = steps.first() else {
        return nothing("its record does not begin with its mark");
    };
    let Some(there) = deletable(trash.places.plane, marked, &steps, &trash.places) else {
        return nothing("its record names no trash entry and no folder in place");
    };
    if there.in_place {
        if has(StepKind::Emptied) {
            return nothing("its folder is gone: the rest is the app's");
        }
        return match delete(
            records,
            depth,
            trash,
            mark,
            &there,
            has(StepKind::Deleting),
            now,
        ) {
            Ok(bytes) => match records.step(
                mark,
                Step::Emptied {
                    ts: now.to_string(),
                    bytes,
                },
            ) {
                Ok(()) => Ended::Deleted(bytes),
                Err(why) => Ended::Later(format!("its end could not be recorded: {why}")),
            },
            Err(Deleted::Aside(why)) => aside_by_the_child(records, mark, now, &there.place, why),
            Err(Deleted::Later(stopped)) => Ended::Later(stopped.said),
        };
    }
    if !has(StepKind::Removed) {
        return nothing("it is not removed yet");
    }
    match delete_entry_in(records, depth, trash, mark, now, false) {
        Some(Rolled::Aside(_)) => match records.steps_of(mark.id) {
            Ok(Some(steps)) => steps
                .iter()
                .rev()
                .find_map(|step| match step {
                    Step::SetAside { why, .. } => Some(Ended::SetAside(why.clone())),
                    _ => None,
                })
                .unwrap_or_else(|| Ended::Later("its set-aside line was not written".to_owned())),
            _ => Ended::Later("its record could not be read again".to_owned()),
        },
        Some(Rolled::Stopped(stopped)) => Ended::Later(stopped.said),
        Some(Rolled::Removed(_)) => Ended::Later("it was not deleted".to_owned()),
        None => match records.steps_of(mark.id) {
            Ok(Some(steps)) => steps
                .iter()
                .find_map(|step| match step {
                    Step::Deleted { bytes, .. } => Some(Ended::Deleted(*bytes)),
                    _ => None,
                })
                .unwrap_or_else(|| Ended::Later("its end could not be recorded".to_owned())),
            _ => Ended::Later("its record could not be read again".to_owned()),
        },
    }
}

/// **The child's `set_aside` of `mark`'s entry at `place`, for `why`**: [`Ended::SetAside`]
/// only once the line is written; one that could not be written is tried again (`LATER`), since
/// nothing records that the entry was set aside (the first #8881 review's nit 4).
fn aside_by_the_child(
    records: &dyn super::super::Records,
    mark: &Mark,
    now: jiff::Timestamp,
    place: &Place,
    why: SetAsideWhy,
) -> Ended {
    match records.step(
        mark,
        Step::SetAside {
            ts: now.to_string(),
            at: place.clone(),
            why: why.clone(),
        },
    ) {
        Ok(()) => Ended::SetAside(why),
        Err(not) => Ended::Later(format!(
            "it was to be set aside ({why:?}), and that was not recorded: {not}"
        )),
    }
}

/// **Whether an entry of a cleared mark's folder is one of its `clearing_entry` lines**, from
/// what reading it answered: its identity where it is a folder a line names, none where it is
/// gone or not named, and the error where it could not be read, since an entry that cannot be
/// read may be one a line names and is never passed over (R-141).
fn cleared_names(
    read: io::Result<purlis_same_user::Stat>,
    named: &[(u64, u64)],
) -> io::Result<Option<(u64, u64)>> {
    let read = match read {
        Ok(read) => read,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let id = (read.dev, read.ino);
    Ok((read.kind == purlis_same_user::EntryKind::Folder && named.contains(&id)).then_some(id))
}

/// **A `cleared` mark's entries, deleted by identity** (R-141): in its mark folder in either
/// trash place, reached through the `trash/` checked this user's alone, each entry whose
/// device and inode a `clearing_entry` line names, read through a held walk,
/// `AT_SYMLINK_NOFOLLOW`; every other entry stays. Then each folder is listed again, and only
/// where no named entry is still there and none appeared is `deleted` written, with the bytes:
/// an entry renamed within the folder while it went is never counted deleted.
fn cleared_by_the_child(
    records: &dyn super::super::Records,
    limits: &super::super::Limits,
    trash: &TrashPath<'_>,
    mark: &Mark,
    steps: &[Step],
    now: jiff::Timestamp,
) -> Ended {
    let depth = limits.manifest_depth;
    // Nothing of it is `deleted` while an entry could not be read or deleted: a full disk waits
    // for the next run; anything else is a `forward_failed`, and at `Limits::set_aside_after` of
    // them the mark is set aside as `CouldNotDelete` (R-145), so it is never retried for ever.
    let folder_of = |at: PlaceRoot| Place {
        at,
        path: format!("{}/{}", trash::DIR, mark.id),
    };
    let failed_at = |place: Place, what: String, why: io::Error| -> Ended {
        let fail = FailWhy::of_io(&why);
        let said = format!("{what}: {why}");
        if fail == FailWhy::DiskFull {
            return Ended::Later(said);
        }
        if let Err(not) = records.step(
            mark,
            Step::ForwardFailed {
                ts: now.to_string(),
                why: fail.clone(),
            },
        ) {
            return Ended::Later(format!("{said}, and its failure was not recorded: {not}"));
        }
        if failures(steps) + 1 < limits.set_aside_after {
            return Ended::Later(said);
        }
        aside_by_the_child(
            records,
            mark,
            now,
            &place,
            SetAsideWhy::CouldNotDelete(fail),
        )
    };
    let failed = |at: PlaceRoot, what: String, why: io::Error| failed_at(folder_of(at), what, why);
    let named: Vec<(u64, u64)> = steps
        .iter()
        .filter_map(|step| match step {
            Step::ClearingEntry { dev, ino, .. } => Some((*dev, *ino)),
            _ => None,
        })
        .collect();
    let mut bytes: u64 = 0;
    let stood = match cleared_where_they_stand(records, limits, trash, mark, steps, now) {
        Ok(stood) => stood,
        Err((place, what, why)) => return failed_at(place, what, why),
    };
    bytes = bytes.saturating_add(stood.bytes);
    // What each folder held that stays: the names it listed, less those it deleted.
    let mut stays: Vec<(PlaceRoot, Vec<String>)> = Vec::new();
    for at in [PlaceRoot::State, PlaceRoot::Project] {
        let root = folder_of(at).root_in(&trash.places);
        let held = match trash::held_in(root, &mark.id.to_string()) {
            Ok(held) => held,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return failed(at, "its trash could not be reached".to_owned(), why),
        };
        let mut names = match held.names() {
            Ok(names) => names,
            Err(why) => return failed(at, "its trash could not be listed".to_owned(), why),
        };
        #[cfg(any(test, feature = "test-support"))]
        trash.deleter.listed();
        let mut went = Vec::new();
        for name in &names {
            let id = match cleared_names(held.stat(name), &named) {
                Ok(Some(id)) => id,
                Ok(None) => continue,
                Err(why) => return failed(at, format!("{name} could not be read"), why),
            };
            match clearing::mounted_in(trash.deleter, &held, name)
                .and_then(|()| super::super::deleter::output_away(&held, name, id, depth))
            {
                Ok(freed) => {
                    bytes = bytes.saturating_add(freed);
                    went.push(name.clone());
                }
                Err(why) => return failed(at, format!("{name} could not be deleted"), why),
            }
        }
        names.retain(|name| !went.contains(name));
        stays.push((at, names));
    }
    // Listed again: a named entry still there, or any entry that appeared, keeps it open.
    for (at, stayed) in &stays {
        let root = folder_of(*at).root_in(&trash.places);
        let again = trash::held_in(root, &mark.id.to_string()).and_then(|held| {
            let names = held.names()?;
            Ok((held, names))
        });
        let (held, names) = match again {
            Ok(listed) => listed,
            Err(why) => return failed(*at, "its trash could not be listed again".to_owned(), why),
        };
        for name in names {
            let still = match cleared_names(held.stat(&name), &named) {
                Ok(named) => named.is_some(),
                Err(why) => return failed(*at, format!("{name} could not be read again"), why),
            };
            if still || !stayed.contains(&name) {
                return failed(
                    *at,
                    format!("{name} is there still"),
                    io::Error::other("an entry was there after its folder was cleared"),
                );
            }
        }
    }
    if let Err(why) = records.step(
        mark,
        Step::Deleted {
            ts: now.to_string(),
            bytes,
        },
    ) {
        return Ended::Later(format!("its end could not be recorded: {why}"));
    }
    // Its Removed line said what was to go: where some of it was left, what went.
    if stood.left
        && let Err(why) = records.freed(mark, bytes, now)
    {
        tracing::warn!("purlis: what a clearing freed was not recorded: {why}");
    }
    // Each empty `trash/<mark>/` goes with them (R-169); one that still holds anything stays.
    for at in [PlaceRoot::State, PlaceRoot::Project] {
        let folder = Place {
            at,
            path: format!("{}/{}", trash::DIR, mark.id),
        };
        match folder
            .open_held_parent(folder.root_in(&trash.places))
            .and_then(|(trash, name)| trash.remove_dir(&name))
        {
            Err(why) if why.kind() != io::ErrorKind::NotFound => {
                tracing::warn!("purlis: a cleared mark's folder stays: {why}");
            }
            _ => {}
        }
    }
    Ended::Deleted(bytes)
}

/// What [`cleared_where_they_stand`] did.
#[derive(Default)]
struct Stood {
    bytes: u64,
    /// Whether an output was left, in use again.
    left: bool,
}

/// **A `cleared` mark's outputs on another disk, deleted where they stand** (R-637): each its
/// `in_place` line names, by its identity ([`clearing::away_in_place`]). One in use again since
/// the clearing is left, and is a later clearing's. `Err` with the output's place, what failed
/// and why.
///
/// **`deleting` is written before the first unlink.** Past it, an output that changed is one an
/// earlier try stopped in, or one a chat has built in since, and which cannot be told: nothing
/// more of it is deleted, and it counts as a failure, never as deleted.
fn cleared_where_they_stand(
    records: &dyn super::super::Records,
    limits: &super::super::Limits,
    trash: &TrashPath<'_>,
    mark: &Mark,
    steps: &[Step],
    now: jiff::Timestamp,
) -> Result<Stood, (Place, String, io::Error)> {
    let plane = trash.places.plane;
    let begun = steps.iter().any(|step| step.kind() == StepKind::Deleting);
    let mut recorded = begun;
    let mut stood = Stood::default();
    let since = steps.iter().find_map(|step| match step {
        Step::Clearing { ts, .. } => ts.parse::<jiff::Timestamp>().ok(),
        _ => None,
    });
    let folder = &mark.folder;
    for step in steps {
        let Step::ClearingEntry {
            path,
            dev,
            ino,
            in_place: true,
            ..
        } = step
        else {
            continue;
        };
        let mut deleting = || {
            if !recorded {
                records.step(
                    mark,
                    Step::Deleting {
                        ts: now.to_string(),
                    },
                )?;
                recorded = true;
            }
            Ok(())
        };
        let gone = since
            .ok_or_else(|| io::Error::other("its clearing says no time"))
            .and_then(|since| {
                let at = clearing::StandsAt {
                    plane,
                    folder,
                    below: path,
                    id: (*dev, *ino),
                    since,
                    now,
                    limits,
                    deleter: trash.deleter,
                };
                match clearing::away_in_place(&at, &mut deleting)? {
                    clearing::InPlace::Used(why) if begun => Err(io::Error::other(format!(
                        "its delete stopped, and it is not as it was: {why}"
                    ))),
                    went => Ok(went),
                }
            });
        match gone {
            Ok(clearing::InPlace::Deleted(freed)) => {
                stood.bytes = stood.bytes.saturating_add(freed);
            }
            Ok(clearing::InPlace::Gone) => {
                tracing::info!("purlis: {path} is gone, or another folder is there");
                stood.left |= !begun;
            }
            Ok(clearing::InPlace::Used(why)) => {
                tracing::info!("purlis: {path} was left: {why}");
                stood.left = true;
            }
            Err(why) => {
                let below = worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
                    .ok()
                    .and_then(|at| Some(at.strip_prefix(plane).ok()?.to_str()?.to_owned()));
                let place = Place {
                    at: PlaceRoot::Plane,
                    path: below.map_or_else(|| path.clone(), |below| format!("{below}/{path}")),
                };
                return Err((place, format!("{path} could not be deleted"), why));
            }
        }
    }
    Ok(stood)
}

/// **The empty mark folder of the trash entry `place` taken away** (R-169): `trash/<mark>`,
/// opened below the place's root by a held walk, removed with `rmdir`, which refuses one that
/// still holds anything.
pub(in crate::sweep) fn mark_folder_away(
    place: &Place,
    places: &trash::Places<'_>,
) -> io::Result<()> {
    let Some((folder, _)) = place.path.rsplit_once('/') else {
        return Err(io::Error::other("a trash entry is in no mark folder"));
    };
    let folder = Place {
        at: place.at,
        path: folder.to_owned(),
    };
    let (trash, mark) = folder.open_held_parent(folder.root_in(places))?;
    trash.remove_dir(&mark)
}

/// Whether a mark's `steps` stand set aside now: its last step, a `forward_failed` aside, is
/// `set_aside`.
pub(in crate::sweep) fn set_aside_now(steps: &[Step]) -> bool {
    matches!(
        steps
            .iter()
            .rev()
            .find(|step| step.kind() != StepKind::ForwardFailed)
            .map(Step::kind),
        Some(StepKind::SetAside)
    )
}

/// **Whether the person's Delete it… of a mark with these `steps` began and has not ended** (M4,
/// R-576): its `delete_asked` is after its last `set_aside`. Nothing automatic deletes its folder,
/// whatever lines follow.
pub(in crate::sweep) fn delete_asked_now(steps: &[Step]) -> bool {
    let last = steps.iter().rev().map(Step::kind).find(|kind| {
        matches!(
            kind,
            StepKind::SetAside | StepKind::DeleteAsked | StepKind::Released | StepKind::Deleted
        )
    });
    last == Some(StepKind::DeleteAsked)
}

/// Whether a mark's `steps` went through the trash: a `moved` or an `in_place` line.
pub(super) fn through_trash(steps: &[Step]) -> bool {
    steps
        .iter()
        .any(|step| matches!(step.kind(), StepKind::Moved | StepKind::InPlace))
}

/// **Whether a failed roll-forward counts** (R-119): never for a full disk, nor for a lock that
/// could not be had.
///
/// `GitBusy` is git's own lock held past the mark's clock (step 12's `worktree remove` and
/// branch delete wait for it, D25.2): another git is at work in the clone, which says nothing
/// about the entry, and ends by itself. Counted, three busy runs would set aside a removal that
/// was never failing, so it is retried each run, as a full disk is.
fn counts(why: &FailWhy) -> bool {
    !matches!(why, FailWhy::DiskFull | FailWhy::GitBusy)
}

/// **How many roll-forwards failed since the count was last reset** (R-119, R-123): the
/// `forward_failed` lines after the mark's last `set_aside`, or all of them where it has none.
pub fn failures(steps: &[Step]) -> usize {
    steps
        .iter()
        .rev()
        .take_while(|step| step.kind() != StepKind::SetAside)
        .filter(|step| step.kind() == StepKind::ForwardFailed)
        .count()
}

/// **One automatic roll-forward of a mark that went through the trash** (R-119): under its lock,
/// which the caller holds, and never of one set aside. A failure from step 12 on appends
/// `forward_failed` with its why, never for `DiskFull`; at `Limits::set_aside_after` the entry is
/// set aside as `CouldNotFinish(why)`. The caller makes it once a run, so a failure counts at
/// most once a run.
#[allow(clippy::too_many_arguments)]
pub(super) fn roll_forward_counted(
    plane: &Path,
    asked: &Asked<'_>,
    trash: &TrashPath<'_>,
    mark: &Mark,
    marked: &Marked,
    steps: &[Step],
    now: jiff::Timestamp,
    say: &mut dyn FnMut(Say),
) {
    if set_aside_now(steps) {
        return;
    }
    let own = super::purlis_s_own(asked.who);
    let Rolled::Stopped(stopped) =
        roll_forward(plane, asked, trash, mark, marked, &own, false, now, say)
    else {
        return;
    };
    say(Say::Fail(
        format!("{}: {}", plain(&mark.folder).named(), stopped.said).into(),
    ));
    if !counts(&stopped.why) {
        return;
    }
    if let Err(why) = asked.records.step(
        mark,
        Step::ForwardFailed {
            ts: now.to_string(),
            why: stopped.why.clone(),
        },
    ) {
        tracing::warn!("purlis: a failed roll-forward was not counted: {why}");
        return;
    }
    let counted = failures(steps) + 1;
    if counted < asked.limits.set_aside_after {
        return;
    }
    let Some(there) = deletable(plane, marked, steps, &trash.places) else {
        tracing::warn!("purlis: a removal that keeps failing has no place to be set aside at");
        return;
    };
    set_aside(
        asked,
        mark,
        now,
        &there.place,
        SetAsideWhy::CouldNotFinish(stopped.why),
        &trash.places,
        say,
    );
}

/// **Why Finish removing did not finish** ([`finish_removing`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfinished {
    /// A step failed, or the act was refused, for this why.
    Failed(FailWhy),
    /// The entry is set aside again, for this why, standing at `path`.
    SetAside { why: SetAsideWhy, path: String },
}

impl Unfinished {
    /// What the window says: the failure's words, or the set-aside sentence with where it is.
    pub fn in_window(&self) -> String {
        match self {
            Self::Failed(why) => why.in_window(),
            Self::SetAside { why, path } => said::set_aside(why, path),
        }
    }
}

impl From<FailWhy> for Unfinished {
    fn from(why: FailWhy) -> Self {
        Self::Failed(why)
    }
}

/// **Finish removing** (R-123, D-11, design §3.4 *Set aside*): the person's act on a
/// `CouldNotFinish` mark, the one thing that may touch a set-aside entry. It rolls the mark
/// forward from the step that failed, as the person's act, and the count starts again from the
/// set-aside line. Under the mark's lock; refused where another holds it, where the mark is not
/// a `CouldNotFinish` one, or where it cannot be read. Phase 3's B4 registers the command that
/// calls it (`folder_try_again`); until then M4's Finish removing runs over it.
pub fn finish_removing(
    plane: &Path,
    asked: &Asked<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
    say: &mut dyn FnMut(Say),
) -> Result<super::super::RemovedLine, Unfinished> {
    let records = asked.records;
    let Some(trash) = asked.trash else {
        return Err(
            FailWhy::Git("purlis removes no folder through its trash here".to_owned()).into(),
        );
    };
    let _held = match records.lock_mark(mark) {
        Ok(Some(held)) => held,
        Ok(None) => return Err(FailWhy::InUse.into()),
        Err(why) => return Err(FailWhy::of_io(&why).into()),
    };
    let steps = records
        .steps_of(mark.id)
        .map_err(|why| FailWhy::of_io(&why))?
        .ok_or_else(|| FailWhy::Git("its record cannot be found".to_owned()))?;
    let Some(Step::Marked(marked)) = steps.first() else {
        return Err(FailWhy::Git("its record does not begin with its mark".to_owned()).into());
    };
    let could_not_finish = steps.iter().rev().find_map(|step| match step {
        Step::SetAside { why, .. } => Some(matches!(why, SetAsideWhy::CouldNotFinish(_))),
        _ => None,
    });
    if !set_aside_now(&steps) || could_not_finish != Some(true) {
        return Err(
            FailWhy::Git("purlis finishes only a removal it could not finish".to_owned()).into(),
        );
    }
    match roll_forward(plane, asked, trash, mark, marked, asked.who, true, now, say) {
        Rolled::Removed(line) => Ok(*line),
        // Set aside again: the window says why and where it is, as for any entry set aside.
        Rolled::Aside(Went::Stays(Removal::SetAside { why, path })) => {
            Err(Unfinished::SetAside { why, path })
        }
        Rolled::Aside(_) => Err(FailWhy::Git(CHANGED_WHILE_REMOVING.to_owned()).into()),
        Rolled::Stopped(stopped) => Err(stopped.why.into()),
    }
}

#[cfg(test)]
mod tests;
