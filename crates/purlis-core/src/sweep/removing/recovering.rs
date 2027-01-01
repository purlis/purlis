// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Recovery** (A4.2, #8160, R-147, R-148, R-149, R-629; design §3.5 *Recovery*): every mark of
//! the run's workspaces whose lock it can take, settled as design §3.5's table says for the row
//! its last line that is not `forward_failed` names, and where its folder is.
//!
//! - **This module settles the rows nothing else does**: `marked` (renamed back from the trash
//!   where a run died between the rename and `moved`, git's lock that names the mark taken off,
//!   `released`), `released` found in the trash (set aside `Unexpected`: it cannot happen by the
//!   rules), and `set_aside` or `delete_asked` at neither place (a registration still standing
//!   cleared, steps 13 to 15 with the outcome the mark holds or `kept`, then `deleted`, R-629).
//! - **The rows a roll-forward settles** (`git_removing` and every row from `moved` on, in the
//!   trash, in place or at neither place) go to [`super::settle_owned`], the same roll-forward a
//!   run makes, counted, so recovery and a run never disagree about one.
//! - **A clearing's rows** (`clearing`, `clearing_entry`, `cleared`) go to
//!   [`clearing::settle`], which writes what is missing, and the deleting child finishes them.
//! - **The restore record's rows** go to R2.1's `restore::recover` through the caller's seam
//!   (J-11): this module reads no restore record.
//! - **Nothing it does not own**: a mark whose lock another holds is left (R-151), an unmarked
//!   trash entry is never read (R-149), and a mark that cannot be read is counted set aside and
//!   left as it is.

use std::io;
use std::path::{Path, PathBuf};

use crate::repocmd::Say;
use crate::worktree;

use super::super::clearing;
use super::super::setaside;
use super::super::trash::{self, PutBack};
use super::super::{
    Asked, Asker, BranchOutcome, BranchPolicy, FailWhy, Mark, Marked, Mode, Place, PlaceRoot,
    Recovered, Recovering, RemovedWhy, Scope, SetAsideWhy, Step, StepKind, TrashPath, Trigger,
};
use super::moving::{self, set_aside_in};
use super::{finish, last_branch, purlis_s_own, release, settle_owned_where};

/// What one row of one mark came to, as [`Recovered`] counts it.
enum Came {
    Settled,
    SetAside,
    Nothing,
}

/// [`super::super::recover`] on unix: see the module.
pub(in crate::sweep) fn recover(
    plane: &Path,
    workspaces: &[String],
    with: &Recovering<'_>,
    now: jiff::Timestamp,
) -> Recovered {
    let mut recovered = Recovered::default();
    for ws in workspaces {
        recover_ws(plane, ws, with, now, &mut recovered);
    }
    recovered
}

fn recover_ws(
    plane: &Path,
    ws: &str,
    with: &Recovering<'_>,
    now: jiff::Timestamp,
    recovered: &mut Recovered,
) {
    let records = with.records;
    match records.unreadable_marks(ws) {
        Ok(unreadable) => recovered
            .set_aside
            .extend(unreadable.into_iter().map(|mark| mark.id.to_string())),
        Err(why) => {
            tracing::warn!("purlis: recovery of {ws} waits: its records cannot be read: {why}");
            return;
        }
    }
    let marks = match records.every_mark(ws) {
        Ok(marks) => marks,
        Err(why) => {
            tracing::warn!("purlis: recovery of {ws} waits: its records cannot be read: {why}");
            return;
        }
    };
    // A copy's registrations locked for a mark it does not hold (R-152, D28.38 as amended).
    super::unlock_not_held(plane, ws, records);
    let mut rolled: Vec<(Mark, usize)> = Vec::new();
    for mark in marks {
        // The restore record's rows: R2.1's own reader, under Restore's own lock (J-11).
        match records.restoring(&mark) {
            Ok(true) => (with.restore)(ws, mark.id),
            Ok(false) => {}
            Err(why) => tracing::warn!("purlis: a restore record of {} waits: {why}", mark.id),
        }
        let came = match one(plane, with, &mark, now) {
            Ok(Some(came)) => came,
            // Its roll-forward's, after the lock is let go of: counted by what it wrote.
            Ok(None) => {
                if let Ok(Some(steps)) = records.steps_of(mark.id) {
                    rolled.push((mark, steps.len()));
                }
                continue;
            }
            Err(why) => {
                tracing::warn!(
                    "purlis: mark {} waits for the next recovery: {why}",
                    mark.id
                );
                continue;
            }
        };
        count(recovered, &mark, came);
    }
    if rolled.is_empty() {
        return;
    }
    if !with.rolls_forward {
        return;
    }
    roll_forward(plane, ws, with, now, &|_, _, _| true);
    for (mark, before) in rolled {
        let Ok(Some(steps)) = records.steps_of(mark.id) else {
            continue;
        };
        let came = if steps.len() == before {
            Came::Nothing
        } else if moving::set_aside_now(&steps) {
            Came::SetAside
        } else if steps.last().map(Step::kind) == Some(StepKind::ForwardFailed) {
            Came::Nothing
        } else {
            Came::Settled
        };
        count(recovered, &mark, came);
    }
}

/// **Rolls forward the marks of `ws` that `only` answers true of**, as a run of purlis's own would
/// (R-119).
fn roll_forward(
    plane: &Path,
    ws: &str,
    with: &Recovering<'_>,
    now: jiff::Timestamp,
    only: &dyn Fn(&Mark, &Marked, &[Step]) -> bool,
) {
    let who = crate::pieces::Who::here(None, None, None);
    let open = crate::dispatchplace::OpenChats::nobody;
    let asked = Asked {
        scope: Scope::Every {
            ws: vec![ws.to_owned()],
        },
        mode: Mode::Propose,
        branches: BranchPolicy::KeepAll,
        open: &open,
        asker: Asker {
            who: &who,
            live: None,
            brokered: true,
            stands_in: None,
        },
        who: &who,
        isolation: with.isolation,
        forge: crate::finished::Forges::asking(crate::finished::Forges::unasked()),
        records: with.records,
        limits: with.limits,
        trigger: Trigger::ProjectOpened,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: with.trash,
    };
    settle_owned_where(
        plane,
        ws,
        &asked,
        now,
        &|| Box::new(worktree::standing::patiently()),
        only,
        &mut |_| {},
    );
}

/// **The removals of a runner's own that its host left half done** (#10328), and no other mark's:
/// each made as [`Mode::Fetched`]. No run follows on a runner, so they are ended here.
///
/// - **Its folder is in the trash**, compared there before its `moved` line was written: finished,
///   its branch deleted only while it is at the commit the mark judged. One whose `removed` is
///   written has nothing left but its record, and is finished too.
/// - **Anything else is let go of**: the folder that stands stays as it is, with its branch, and
///   the next request judges it anew.
///
/// One that had begun to delete a folder where it stood is left alone, as is one set aside.
pub(in crate::sweep) fn settle_fetched(
    plane: &Path,
    workspaces: &[String],
    with: &Recovering<'_>,
    now: jiff::Timestamp,
) {
    let Some(trash) = with.trash else {
        return;
    };
    let ours = |marked: &Marked| marked.by == super::BY_FETCHED;
    let has = |steps: &[Step], kind: StepKind| steps.iter().any(|step| step.kind() == kind);
    for ws in workspaces {
        roll_forward(plane, ws, with, now, &|mark, marked, steps| {
            ours(marked) && (has(steps, StepKind::Removed) || entry_in_trash(trash, mark).is_some())
        });
        let Ok(marks) = with.records.open_marks(ws) else {
            continue;
        };
        for mark in marks {
            let Ok(Some(_held)) = with.records.lock_mark(&mark) else {
                continue;
            };
            let Ok(Some(steps)) = with.records.steps_of(mark.id) else {
                continue;
            };
            let Some(Step::Marked(marked)) = steps.first() else {
                continue;
            };
            let under_way = [
                StepKind::Removed,
                StepKind::Deleting,
                StepKind::SetAside,
                StepKind::DeleteAsked,
            ];
            if !ours(marked)
                || entry_in_trash(trash, &mark).is_some()
                || under_way.into_iter().any(|kind| has(&steps, kind))
            {
                continue;
            }
            unlock(plane, with, marked, &mark);
            release(
                with.records,
                &mark,
                now,
                "purlis stopped before the folder was in its trash".to_owned(),
            );
        }
    }
}

fn count(recovered: &mut Recovered, mark: &Mark, came: Came) {
    match came {
        Came::Settled => recovered.settled.push(mark.id.to_string()),
        Came::SetAside => recovered.set_aside.push(mark.id.to_string()),
        Came::Nothing => {}
    }
}

/// **One mark's row, under its lock**: `Some` where this module settles it, `None` where its
/// row is a roll-forward's. A lock another holds is `Some(Nothing)`: the mark is theirs.
fn one(
    plane: &Path,
    with: &Recovering<'_>,
    mark: &Mark,
    now: jiff::Timestamp,
) -> io::Result<Option<Came>> {
    let records = with.records;
    let Some(held) = records.lock_mark(mark)? else {
        return Ok(Some(Came::Nothing));
    };
    // Read under the lock: what was listed may have moved before it was had.
    let Some(steps) = records.steps_of(mark.id)? else {
        return Ok(Some(Came::Nothing));
    };
    if let Some(Step::Clearing { .. }) = steps.first() {
        // A clearing only rolls forward, and renames nothing (R-150).
        let settled = clearing::settle(with, mark, &steps, now)?;
        // The deleting child takes the lock.
        drop(held);
        let came = settled.is_some_and(|settled| clearing::finished(with, mark, settled, now));
        return Ok(Some(if came { Came::Settled } else { Came::Nothing }));
    }
    let Some(Step::Marked(marked)) = steps.first() else {
        return Ok(Some(Came::Nothing));
    };
    let Some(row) = steps
        .iter()
        .rev()
        .find(|step| step.kind() != StepKind::ForwardFailed)
    else {
        return Ok(Some(Came::Nothing));
    };
    let in_trash = with.trash.and_then(|trash| entry_in_trash(trash, mark));
    // A Delete it… that stopped part way is at its own row, whatever it wrote after
    // `delete_asked`.
    let row = if moving::delete_asked_now(&steps) {
        StepKind::DeleteAsked
    } else {
        row.kind()
    };
    let came = match row {
        StepKind::Marked => marked_row(plane, with, mark, marked, in_trash, now)?,
        StepKind::Released => match (in_trash, with.trash) {
            (Some(place), Some(trash)) => {
                let _ = set_aside_in(
                    records,
                    mark,
                    now,
                    &place,
                    SetAsideWhy::Unexpected,
                    &trash.places,
                    &mut |_| {},
                );
                Came::SetAside
            }
            _ => Came::Nothing,
        },
        StepKind::SetAside | StepKind::DeleteAsked => {
            if at_neither_place(plane, with.trash, marked, &steps) {
                let gone = Gone {
                    plane,
                    records,
                    isolation: with.isolation,
                    who: &purlis_s_own(&crate::pieces::Who::here(None, None, None)),
                    now,
                };
                gone.ended(mark, marked, &steps, 0)?;
                Came::Settled
            } else if let Some(trash) = with.trash {
                still_aside(plane, with, trash, (mark, &steps), now)?
            } else {
                Came::Nothing
            }
        }
        StepKind::Deleted | StepKind::Cleared => Came::Nothing,
        _ => return Ok(None),
    };
    // A mark that ended `released` or `deleted` leaves no folder of its own in the trash: one a
    // run made and died before it filled or after it emptied goes (R-514).
    let ended = records
        .steps_of(mark.id)?
        .and_then(|steps| steps.last().map(Step::kind));
    if let Some(trash) = with.trash
        && matches!(ended, Some(StepKind::Released | StepKind::Deleted))
    {
        empty_mark_folder_gone(trash, mark);
    }
    Ok(Some(came))
}

/// **`trash/<mark>/` taken away in each trash place where it is empty**: `rmdir`, which removes
/// only an empty folder and never follows a link, so nothing in one is ever touched.
fn empty_mark_folder_gone(trash: &TrashPath<'_>, mark: &Mark) {
    for at in [PlaceRoot::State, PlaceRoot::Project] {
        let place = Place {
            at,
            path: format!("{}/{}", trash::DIR, mark.id),
        };
        if let Some(folder) = place.in_places(&trash.places) {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// **Where a mark that has no `moved` line may have left its folder in the trash**: the entry
/// `trash/<mark>/<piece>` in either trash place, the app state's first. Read without following a
/// link: anything but a folder is not its entry.
fn entry_in_trash(trash: &TrashPath<'_>, mark: &Mark) -> Option<Place> {
    let path = format!("{}/{}/{}", trash::DIR, mark.id, mark.folder.piece);
    [PlaceRoot::State, PlaceRoot::Project]
        .into_iter()
        .map(|at| Place {
            at,
            path: path.clone(),
        })
        .find(|place| {
            place
                .in_places(&trash.places)
                .and_then(|at| at.symlink_metadata().ok())
                .is_some_and(|meta| meta.is_dir())
        })
}

/// **The `marked` rows**: renamed back from the trash where the run died after the rename (a
/// rename back that fails, or a place something now stands at, sets it aside as
/// `CouldNotPutBack`), then git's lock that names this mark, and no other, taken off, then
/// `released`. A folder at neither place is Gone: `released` all the same.
fn marked_row(
    plane: &Path,
    with: &Recovering<'_>,
    mark: &Mark,
    marked: &Marked,
    in_trash: Option<Place>,
    now: jiff::Timestamp,
) -> io::Result<Came> {
    let records = with.records;
    // With no trash path, where its folder is cannot be told: released, it could be left in the
    // trash with nothing to put it back, so it waits for a recovery that has one.
    if with.trash.is_none() {
        return Ok(Came::Nothing);
    }
    if let (Some(place), Some(trash)) = (in_trash, with.trash) {
        let folder = worktree::path_for(plane, &marked.ws, &marked.repo, &marked.piece)
            .map_err(|why| io::Error::other(why.to_string()))?;
        let identity = identity_of(&place, trash)?;
        let why = match trash::move_back(
            &trash.places,
            &marked.ws,
            &folder,
            &place,
            identity,
            trash.rename,
        ) {
            Ok(()) => None,
            Err(PutBack::PlaceTaken(at)) => Some(FailWhy::PlaceTaken(at)),
            Err(PutBack::Failed(why)) => Some(FailWhy::of_io(&why)),
        };
        if let Some(why) = why {
            // Never released while it is in the trash: git's lock stays for Put it back.
            let _ = set_aside_in(
                records,
                mark,
                now,
                &place,
                SetAsideWhy::CouldNotPutBack(why),
                &trash.places,
                &mut |_| {},
            );
            return Ok(Came::SetAside);
        }
    }
    unlock(plane, with, marked, mark);
    records.step(
        mark,
        Step::Released {
            ts: now.to_string(),
            why: "purlis stopped before it moved the folder".to_owned(),
        },
    )?;
    if let Err(why) = records.forget_manifest(mark) {
        tracing::warn!("purlis: a released mark's manifest stays: {why}");
    }
    Ok(Came::Settled)
}

/// The directory a trash place holds, as `(dev, ino)`, read without following a link.
fn identity_of(place: &Place, trash: &TrashPath<'_>) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let path: PathBuf = place
        .in_places(&trash.places)
        .ok_or_else(|| io::Error::other("its trash entry names no plain place"))?;
    let read = path.symlink_metadata()?;
    Ok((read.dev(), read.ino()))
}

/// git's lock on `marked`'s registration taken off where this mark wrote it, in the checked
/// clone; a lock for another reason is left. Best-effort: said in the log.
fn unlock(plane: &Path, with: &Recovering<'_>, marked: &Marked, mark: &Mark) {
    let taken = crate::gitbroker::in_a_checked_clone(
        plane,
        &marked.ws,
        &marked.repo,
        with.isolation,
        || worktree::unlock_registration(plane, &marked.ws, &marked.repo, &marked.piece, mark.id),
    );
    match taken {
        Ok(Ok(worktree::Unlocked::TakenOff | worktree::Unlocked::NotLocked)) => {}
        Ok(Ok(worktree::Unlocked::ByAnother(reason))) => tracing::warn!(
            "purlis: {} · {} stays locked by another: {reason}",
            marked.repo,
            marked.piece
        ),
        Ok(Err(why)) => tracing::warn!("purlis: a registration lock stays: {why}"),
        Err(why) => tracing::warn!("purlis: a registration lock stays: {why}"),
    }
}

/// Whether a `set_aside` or `delete_asked` mark's folder is at neither place: not at its own place
/// below the plane, and gone for certain from the one its `set_aside` line names
/// ([`Place::surely_gone`]), since `deleted` is written for it and what purlis keeps of it then
/// expires (R-166, R-169). Where either cannot be told, as where a root is not there, it stays.
/// Once `removed` is written, what is at its own place is a newer folder of the same name, and only
/// where it was set aside is asked.
pub(in crate::sweep) fn at_neither_place(
    plane: &Path,
    trash: Option<&TrashPath<'_>>,
    marked: &Marked,
    steps: &[Step],
) -> bool {
    let absent = |path: &Path| matches!(path.symlink_metadata(), Err(why) if why.kind() == io::ErrorKind::NotFound);
    let Ok(own) = worktree::path_for(plane, &marked.ws, &marked.repo, &marked.piece) else {
        return false;
    };
    let removed = steps.iter().any(|step| step.kind() == StepKind::Removed);
    if !removed && !absent(&own) {
        return false;
    }
    let aside = steps.iter().rev().find_map(|step| match step {
        Step::SetAside { at, .. } => Some(at),
        _ => None,
    });
    match aside {
        None => absent(&own),
        Some(place) => {
            let root = match (place.at, trash) {
                (PlaceRoot::Plane, _) => Some(plane.to_path_buf()),
                (_, Some(trash)) => Some(place.root_in(&trash.places).to_path_buf()),
                (PlaceRoot::State, None) => crate::appstate::dir(plane),
                (PlaceRoot::Project, None) => Some(crate::names::state(plane)),
            };
            root.is_some_and(|root| place.surely_gone(&root))
        }
    }
}

/// **A set-aside or `delete_asked` mark whose folder is there** (M4, R-576, D24.10): nothing of it
/// is finished or deleted. One the person's Put it back renamed to its place and did not end is
/// ended `released`; any other is walked for Delete it…'s question, where no walk of it is kept.
fn still_aside(
    plane: &Path,
    with: &Recovering<'_>,
    trash: &TrashPath<'_>,
    (mark, steps): (&Mark, &[Step]),
    now: jiff::Timestamp,
) -> io::Result<Came> {
    let back = setaside::put_back_ended(
        with.records,
        plane,
        &trash.places,
        (mark, steps),
        |marked| unlock(plane, with, marked, mark),
        now,
    )?;
    if back {
        return Ok(Came::Settled);
    }
    setaside::keep_walk_of(with.records, &trash.places, mark, steps, with.limits);
    Ok(Came::Nothing)
}

/// **The end of a set-aside or `delete_asked` mark whose folder is gone** (R-629, R-576, design
/// §3.5's `delete_asked` row), by the person's Delete it… or by recovery.
pub(in crate::sweep) struct Gone<'a> {
    pub(in crate::sweep) plane: &'a Path,
    pub(in crate::sweep) records: &'a dyn super::super::Records,
    pub(in crate::sweep) isolation: &'a worktree::git::Isolated,
    /// Who the piece log says removed it.
    pub(in crate::sweep) who: &'a crate::pieces::Who,
    pub(in crate::sweep) now: jiff::Timestamp,
}

impl Gone<'_> {
    /// Before `removed`: `mark`'s registration still standing cleared, its `branch` line the
    /// outcome it holds or `kept`, steps 14 and 15, its Removed line saying the person removed it
    /// where they asked for the delete. Then `deleted`, with the `bytes` freed (0: not known).
    pub(in crate::sweep) fn ended(
        &self,
        mark: &Mark,
        marked: &Marked,
        steps: &[Step],
        bytes: u64,
    ) -> io::Result<()> {
        if !steps.iter().any(|step| step.kind() == StepKind::Removed) {
            self.removed(mark, marked, steps)?;
        }
        self.records.step(
            mark,
            Step::Deleted {
                ts: self.now.to_string(),
                bytes,
            },
        )?;
        if bytes > 0
            && let Err(why) = self.records.freed(mark, bytes, self.now)
        {
            tracing::warn!("purlis: what a deleted folder freed was not recorded: {why}");
        }
        Ok(())
    }

    /// Steps 12 to 15 of a folder that is gone.
    fn removed(&self, mark: &Mark, marked: &Marked, steps: &[Step]) -> io::Result<()> {
        if last_branch(steps).is_none() {
            self.records.step(
                mark,
                Step::Branch {
                    fate: BranchOutcome::Kept,
                    why: None,
                },
            )?;
        }
        let mut marked = marked.clone();
        if moving::delete_asked_now(steps) {
            marked.why = RemovedWhy::YouRemoved;
            marked.trigger = Trigger::You;
        }
        let finished = crate::gitbroker::in_a_checked_clone(
            self.plane,
            &marked.ws,
            &marked.repo,
            self.isolation,
            || {
                let mut wait = || false;
                finish(
                    self.plane,
                    self.records,
                    mark,
                    &marked,
                    self.who,
                    self.now,
                    &mut wait,
                    &mut |_: Say| {},
                )
            },
        )
        .map_err(io::Error::other)?;
        finished.map_err(|stopped| io::Error::other(stopped.said))?;
        Ok(())
    }
}
