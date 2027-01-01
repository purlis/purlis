// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person does with a set-aside folder** (M4, #8170, design §3.4 *Set aside*, §7.3):
//! **Put it back**, and **Delete it…** with its question. Nothing automatic touches a set-aside
//! folder; these do, each on the person's press, and **whatever cannot be told keeps it**.
//!
//! - **A mark, never a path** (R-318): each takes a workspace and a mark. The mark must be a ULID
//!   and stand set aside in that workspace, and every path comes from it.
//! - **The kept walk** (D24.10, [`KeptWalk`]): what the entry holds, walked on the sweeper's thread
//!   ([`keep_walks`]) and kept beside the mark as `<state>/trash/<mark>.walk`. The question answers
//!   from it alone: it walks nothing and starts no process. Each `set_aside` and `delete_asked`
//!   line lets the walk before it go ([`super::Records::step`]), so one that answers was made after
//!   the last of them, and recovery makes it where there is none.
//! - **Delete it…** (R-125, R-111) deletes only what the question showed: `seen` is the digest of
//!   the kept walk, and the deleter walks again and compares before its first unlink, which
//!   `delete_asked` comes before. It deletes by identity, through the one [`super::deleter`].
//! - **Put it back** (R-122, R-578) renames the entry back while git's record of it stands. One
//!   that fails leaves the entry set aside, and is counted nowhere.

use std::io;
use std::path::Path;

use super::deleter::{Entry, NotDeleted, held_parent};
use super::removing::{moving, recovering};
use super::sweeper::Standing;
use super::trash::{self, Places, PutBack};
use super::{
    FailWhy, KeptWalk, Limits, Mark, Marked, Place, PlaceRoot, Records, SetAsideWhy, Step,
    StepKind, TrashPath, manifest, said,
};
use crate::gitbroker::{self, NotRun};
use crate::pieces::Who;
use crate::worktree::{self, git};

/// The tests come first (#8170): every entry answers nothing until the next push.
const EMPTIED: bool = true;

/// **What an act on a set-aside folder is run with.**
pub struct Acting<'a> {
    pub plane: &'a Path,
    /// This app's standing to `sweeper.lock`: only the app that sweeps acts (R-545).
    pub standing: &'a Standing,
    pub records: &'a dyn Records,
    pub trash: &'a TrashPath<'a>,
    /// Who the piece log says removed it.
    pub who: &'a Who,
    pub now: jiff::Timestamp,
    pub limits: &'a Limits,
}

/// **What Delete it… asks about** (R-125), from the kept walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The first files that differ from the kept tree manifest, in their order.
    pub changed: Vec<String>,
    /// How many more differ.
    pub more: u32,
    /// What the folder holds, build outputs too; `None` where not all of it could be read.
    pub bytes: Option<u64>,
    /// The kept walk's digest, which [`delete`] is handed back.
    pub seen: String,
    /// What is said in place of the list where there is nothing to compare with
    /// ([`CANNOT_TELL`]).
    pub said: Option<&'static str>,
}

/// The question's words where the manifest is missing or is not the one its mark names (R-111).
pub const CANNOT_TELL: &str = "purlis cannot tell what changed in it";

/// **Why an act on a set-aside folder did not run**: the folder is where it was, or, where the
/// system refused part way, what is left of it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Not a ULID, another workspace's mark, or one that does not stand set aside.
    NotSetAside { ws: String, mark: String },
    /// Another purlis window holds `sweeper.lock` (R-545).
    AnotherWindow,
    /// Git's record of it is gone, is not the one it was moved with, or its removal is recorded;
    /// `finish` where Finish removing is what comes next.
    NoRecord { finish: bool },
    /// It is not as the question showed it.
    Changed,
    /// No walk of it is kept yet.
    NotReadYet,
    /// It is not where purlis put it.
    NotThere,
    /// A step failed.
    Failed(FailWhy),
}

impl Stop {
    /// **What the window says.**
    pub fn in_window(&self) -> String {
        match self {
            Self::NotSetAside { ws, mark } => {
                format!("purlis has no folder set aside as {mark} in {ws}.")
            }
            Self::AnotherWindow => said::ANOTHER_WINDOW_SWEEPS.to_owned(),
            Self::NoRecord { finish: true } => "purlis cannot put this folder back: git no longer \
                                                has its record. Finish removing it, then restore \
                                                it."
            .to_owned(),
            Self::NoRecord { finish: false } => "purlis cannot put this folder back: git no \
                                                 longer has its record. Delete it, then restore \
                                                 it."
            .to_owned(),
            Self::Changed => "This folder changed since you were asked, so purlis deleted nothing \
                              more of it. Look at it again, then delete it."
                .to_owned(),
            Self::NotReadYet => "purlis has not read all of this folder yet. Try again in a \
                                 moment."
                .to_owned(),
            Self::NotThere => {
                "This folder is not where purlis put it, so nothing was changed.".to_owned()
            }
            Self::Failed(why) => why.in_window(),
        }
    }
}

impl From<io::Error> for Stop {
    fn from(why: io::Error) -> Self {
        Self::Failed(FailWhy::of_io(&why))
    }
}

/// **A mark that stands set aside**, as its record reads now.
struct Aside {
    mark: Mark,
    marked: Marked,
    steps: Vec<Step>,
    /// Where its last `set_aside` line says it is, and why.
    at: Place,
    why: SetAsideWhy,
}

impl Aside {
    fn has(&self, kind: StepKind) -> bool {
        self.steps.iter().any(|step| step.kind() == kind)
    }
}

/// Mark `mark` of `ws`, where it stands set aside.
fn standing_aside(records: &dyn Records, ws: &str, mark: &str) -> Result<Aside, Stop> {
    let not_one = || Stop::NotSetAside {
        ws: ws.to_owned(),
        mark: mark.to_owned(),
    };
    let id: ulid::Ulid = mark.parse().map_err(|_| not_one())?;
    let steps = records.steps_of(id)?.ok_or_else(not_one)?;
    aside_of(id, steps)
        .filter(|aside| aside.marked.ws == ws)
        .ok_or_else(not_one)
}

/// The mark `id` of these `steps`, where it is a removal's and stands set aside.
fn aside_of(id: ulid::Ulid, steps: Vec<Step>) -> Option<Aside> {
    let Some(Step::Marked(marked)) = steps.first() else {
        return None;
    };
    let marked = (**marked).clone();
    if !moving::set_aside_now(&steps) && !moving::delete_asked_now(&steps) {
        return None;
    }
    let (at, why) = steps.iter().rev().find_map(|step| match step {
        Step::SetAside { at, why, .. } => Some((at.clone(), why.clone())),
        _ => None,
    })?;
    Some(Aside {
        mark: Mark {
            id,
            folder: marked.folder(),
        },
        marked,
        steps,
        at,
        why,
    })
}

/// The device and inode the record says the folder is, where a `moved` or `in_place` line does.
fn recorded_identity(steps: &[Step]) -> Option<(u64, u64)> {
    steps.iter().find_map(|step| match step {
        Step::Moved(moved) => Some((moved.dev, moved.ino)),
        Step::InPlace(in_place) => Some((in_place.dev, in_place.ino)),
        _ => None,
    })
}

/// **The tree manifest kept at step 8**, checked against the digest its `moved` or `in_place` line
/// names. A mark with neither line, whose folder could not be put back, names none: its manifest is
/// then held to the folder `root`.
fn manifest_of(
    records: &dyn Records,
    mark: &Mark,
    steps: &[Step],
    root: Option<(u64, u64)>,
) -> io::Result<Vec<u8>> {
    let tree = steps.iter().find_map(|step| match step {
        Step::Moved(moved) => Some(&moved.manifest.tree),
        Step::InPlace(in_place) => Some(&in_place.manifest.tree),
        _ => None,
    });
    if let Some(tree) = tree {
        return records.kept_manifest(mark, tree);
    }
    let kept = records.unnamed_manifest(mark)?;
    if root.is_none() || manifest::root_of(&kept) != root {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the kept manifest is of another folder",
        ));
    }
    Ok(kept)
}

/// **Walks what stands at `aside`'s place and keeps it beside the mark** (D24.10), under the mark's
/// lock, which the caller holds. `Err` keeps none: the question then says it is not read.
fn walk_and_keep(
    records: &dyn Records,
    places: &Places<'_>,
    aside: &Aside,
    limits: &Limits,
) -> io::Result<()> {
    let depth = limits.manifest_depth;
    let (above, name) = held_parent(&aside.at, places)?;
    let read = above.stat(&name)?;
    let identity = (read.dev, read.ino);
    if recorded_identity(&aside.steps).is_some_and(|recorded| recorded != identity) {
        return Err(io::Error::other("another folder is in its place"));
    }
    let kept = manifest_of(records, &aside.mark, &aside.steps, Some(identity)).ok();
    let bytes = trash::bytes_of(&above, &name, depth);
    let lines = manifest::walked(above, &name, kept.as_deref().unwrap_or_default(), depth)?;
    if manifest::root_of(&lines) != Some(identity) {
        return Err(io::Error::other("it changed while purlis read it"));
    }
    records.keep_walk(&aside.mark, &KeptWalk { bytes, lines })
}

/// [`walk_and_keep`] where no walk of it is kept, under the mark's lock, which the caller holds: a
/// walk that cannot be made is said in the log, and made at the next recovery.
fn keep_where_none(records: &dyn Records, places: &Places<'_>, aside: &Aside, limits: &Limits) {
    if matches!(records.kept_walk(&aside.mark), Ok(Some(_))) {
        return;
    }
    if let Err(why) = walk_and_keep(records, places, aside, limits) {
        tracing::warn!(
            "purlis: the set-aside folder of mark {} was not read: {why}",
            aside.mark.id
        );
    }
}

/// [`keep_where_none`] of the mark `mark` with `steps`, for recovery's row of it.
pub(super) fn keep_walk_of(
    records: &dyn Records,
    places: &Places<'_>,
    mark: &Mark,
    steps: &[Step],
    limits: &Limits,
) {
    if EMPTIED {
        return;
    }
    if let Some(aside) = aside_of(mark.id, steps.to_vec()) {
        keep_where_none(records, places, &aside, limits);
    }
}

/// **Walks each set-aside folder of `workspaces` that has no kept walk** (D24.10): what the
/// sweeper's thread runs once something may have been set aside. A mark whose lock another holds
/// waits for the next time.
pub fn keep_walks(
    records: &dyn Records,
    places: &Places<'_>,
    workspaces: &[String],
    limits: &Limits,
) {
    if EMPTIED {
        return;
    }
    for ws in workspaces {
        let Ok(marks) = records.open_marks(ws) else {
            continue;
        };
        for mark in marks {
            let read = || {
                let steps = records.steps_of(mark.id).ok()??;
                aside_of(mark.id, steps)
            };
            if read().is_none() || matches!(records.kept_walk(&mark), Ok(Some(_))) {
                continue;
            }
            let Ok(Some(_held)) = records.lock_mark(&mark) else {
                continue;
            };
            if let Some(aside) = read() {
                keep_where_none(records, places, &aside, limits);
            }
        }
    }
}

/// **The question of Delete it…** (R-125, R-318): what differs from the kept tree manifest, from
/// the kept walk alone. It walks nothing, and starts no process. A file that is missing is not
/// listed once a delete of it began: that delete took it.
pub fn delete_question(
    records: &dyn Records,
    ws: &str,
    mark: &str,
    limits: &Limits,
) -> Result<Question, Stop> {
    if EMPTIED {
        return Ok(Question {
            changed: Vec::new(),
            more: 0,
            bytes: None,
            seen: String::new(),
            said: None,
        });
    }
    let aside = standing_aside(records, ws, mark)?;
    let walk = records.kept_walk(&aside.mark)?.ok_or(Stop::NotReadYet)?;
    let root = manifest::root_of(&walk.lines);
    let begun = aside.has(StepKind::Deleting) || aside.has(StepKind::DeleteAsked);
    let differs = manifest_of(records, &aside.mark, &aside.steps, root)
        .and_then(|kept| manifest::differences(&kept, &walk.lines, begun));
    let (mut changed, said) = match differs {
        Ok(changed) => (changed, None),
        Err(_) => (Vec::new(), Some(CANNOT_TELL)),
    };
    let more = changed.len().saturating_sub(limits.changed_names_at_most);
    changed.truncate(limits.changed_names_at_most);
    Ok(Question {
        changed,
        more: u32::try_from(more).unwrap_or(u32::MAX),
        bytes: walk.bytes,
        seen: manifest::digest(&walk.lines),
        said,
    })
}

/// **Whether `mark` is a set-aside mark of `ws`** (R-318), so a command refuses one that is not
/// before it hands anything on.
pub fn stands(records: &dyn Records, ws: &str, mark: &str) -> Result<(), Stop> {
    if EMPTIED {
        return Ok(());
    }
    standing_aside(records, ws, mark).map(|_| ())
}

/// The app that sweeps, and no other, acts.
fn may_act(standing: &Standing) -> Result<(), Stop> {
    match standing {
        Standing::Sweeps => Ok(()),
        Standing::AnotherWindow => Err(Stop::AnotherWindow),
        other => Err(Stop::Failed(FailWhy::Git(other.because(false).in_window()))),
    }
}

/// `aside`'s mark locked, and read again under its lock.
fn locked(with: &Acting<'_>, ws: &str, mark: &str) -> Result<(crate::filelock::Held, Aside), Stop> {
    let listed = standing_aside(with.records, ws, mark)?;
    let held = with
        .records
        .lock_mark(&listed.mark)?
        .ok_or(Stop::Failed(FailWhy::InUse))?;
    Ok((held, standing_aside(with.records, ws, mark)?))
}

/// **Delete it…** (R-125): mark `mark` of `ws` deleted for good, only as the question whose `seen`
/// this is showed it. `delete_asked` is written before the first unlink. Before `removed`, steps
/// 12 to 15 then run with the branch's held outcome or `kept`, so it has its Removed line and its
/// claim ends.
pub fn delete(with: &Acting<'_>, ws: &str, mark: &str, seen: &str) -> Result<(), Stop> {
    if EMPTIED {
        return Ok(());
    }
    standing_aside(with.records, ws, mark)?;
    may_act(with.standing)?;
    let (_held, aside) = locked(with, ws, mark)?;
    let walk = with
        .records
        .kept_walk(&aside.mark)?
        .ok_or(Stop::NotReadYet)?;
    if manifest::digest(&walk.lines) != seen {
        return Err(Stop::Changed);
    }
    let asked = || {
        with.records.step(
            &aside.mark,
            Step::DeleteAsked {
                ts: with.now.to_string(),
            },
        )
    };
    if recovering::at_neither_place(with.plane, Some(with.trash), &aside.marked, &aside.steps) {
        // Removed by hand: nothing is left to delete, and its removal is ended.
        asked()?;
        ended(with, &aside, 0);
        return Ok(());
    }
    let (dev, ino) = manifest::root_of(&walk.lines).ok_or(Stop::Changed)?;
    if recorded_identity(&aside.steps).is_some_and(|recorded| recorded != (dev, ino)) {
        return Err(Stop::Changed);
    }
    let path = aside
        .at
        .in_places(&with.trash.places)
        .ok_or(Stop::NotThere)?;
    let gone = with.trash.deleter.delete(
        &Entry {
            path: &path,
            place: &aside.at,
            places: &with.trash.places,
            dev,
            ino,
            kept: &walk.lines,
            depth: with.limits.manifest_depth,
            remainder: false,
        },
        &mut || asked(),
    );
    let stop = match gone {
        Ok(bytes) => {
            ended(with, &aside, bytes);
            return Ok(());
        }
        Err(NotDeleted::Changed(why)) => {
            tracing::warn!("purlis: a set-aside folder is not as it was shown: {why}");
            Stop::Changed
        }
        Err(NotDeleted::NotRecorded(why) | NotDeleted::Failed(why)) => why.into(),
    };
    // What is there now is what the next question shows.
    if let Err(why) = with.records.forget_walk(&aside.mark).and_then(|()| {
        let steps = with.records.steps_of(aside.mark.id)?.unwrap_or_default();
        aside_of(aside.mark.id, steps).map_or(Ok(()), |now| {
            walk_and_keep(with.records, &with.trash.places, &now, with.limits)
        })
    }) {
        tracing::warn!("purlis: a set-aside folder was not read again: {why}");
    }
    Err(stop)
}

/// The folder is gone by the person's press: its removal is ended as theirs. What could not be
/// written is recovery's to write, which finds the folder at neither place.
fn ended(with: &Acting<'_>, aside: &Aside, bytes: u64) {
    let gone = recovering::Gone {
        plane: with.plane,
        records: with.records,
        isolation: &git::isolation().unwrap_or_default(),
        who: with.who,
        now: with.now,
    };
    let steps = with.records.steps_of(aside.mark.id).ok().flatten();
    let steps = steps.unwrap_or_else(|| aside.steps.clone());
    if let Err(why) = gone.ended(&aside.mark, &aside.marked, &steps, bytes) {
        tracing::warn!("purlis: a deleted folder's end waits for recovery: {why}");
    }
    if aside.at.at != PlaceRoot::Plane
        && let Err(why) = moving::mark_folder_away(&aside.at, &with.trash.places)
        && why.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("purlis: an empty mark folder stays: {why}");
    }
}

/// **Put it back** (R-122, R-578): mark `mark`'s folder of `ws` renamed back to where it was,
/// while git's record of it stands as it was moved with, then unlocked, and the mark `released`.
pub fn put_back(with: &Acting<'_>, ws: &str, mark: &str) -> Result<(), Stop> {
    if EMPTIED {
        return Ok(());
    }
    standing_aside(with.records, ws, mark)?;
    may_act(with.standing)?;
    let (_held, aside) = locked(with, ws, mark)?;
    let no_record = || Stop::NoRecord {
        finish: matches!(aside.why, SetAsideWhy::CouldNotFinish(_)),
    };
    if aside.has(StepKind::Removed) {
        return Err(no_record());
    }
    let Marked {
        ws, repo, piece, ..
    } = &aside.marked;
    let folder = worktree::path_for(with.plane, ws, repo, piece)
        .map_err(|why| Stop::Failed(FailWhy::Git(why.to_string())))?;
    let isolation = git::isolation().unwrap_or_default();
    let in_place = aside.at.at == PlaceRoot::Plane;
    let moved_already = back_already(with.records, with.plane, &with.trash.places, &aside);
    let back = || -> Result<(), Stop> {
        if !moved_already {
            if !record_stands(with, &aside).map_err(|why| Stop::Failed(FailWhy::Git(why)))? {
                return Err(no_record());
            }
            if !in_place {
                renamed_back(with, &aside, &folder)?;
            }
        }
        let unlocked = worktree::unlock_registration(with.plane, ws, repo, piece, aside.mark.id);
        if let Err(why) = unlocked {
            tracing::warn!("purlis: a put-back folder's registration stays locked: {why}");
        }
        Ok(())
    };
    match gitbroker::in_a_checked_folder(with.plane, ws, repo, piece, &isolation, back) {
        Ok(went) => went?,
        Err(NotRun::Repo(why)) => return Err(Stop::Failed(FailWhy::Git(why))),
        // What stands at its place is no folder of git's record: the folder itself, where it was
        // never moved, or something else in its way.
        Err(NotRun::Folder(_)) if in_place => return Err(no_record()),
        Err(NotRun::Folder(_)) => {
            return Err(Stop::Failed(FailWhy::PlaceTaken(
                folder.display().to_string(),
            )));
        }
    }
    released(with.records, &aside.mark, with.now)?;
    Ok(())
}

/// The mark ended `released`, its folder at its place, and what was kept to compare it with let go.
fn released(records: &dyn Records, mark: &Mark, now: jiff::Timestamp) -> io::Result<()> {
    records.step(
        mark,
        Step::Released {
            ts: now.to_string(),
            why: "the person put it back".to_owned(),
        },
    )?;
    if let Err(why) = records.forget_manifest(mark) {
        tracing::warn!("purlis: a released mark's manifest stays: {why}");
    }
    Ok(())
}

/// The entry renamed back to `folder`.
fn renamed_back(with: &Acting<'_>, aside: &Aside, folder: &Path) -> Result<(), Stop> {
    let places = &with.trash.places;
    if aside.at.surely_gone(aside.at.root_in(places)) {
        return Err(Stop::NotThere);
    }
    let identity = match recorded_identity(&aside.steps) {
        Some(identity) => identity,
        None => {
            let (above, name) = held_parent(&aside.at, places)?;
            let read = above.stat(&name)?;
            (read.dev, read.ino)
        }
    };
    trash::move_back(
        places,
        &aside.marked.ws,
        folder,
        &aside.at,
        identity,
        with.trash.rename,
    )
    .map_err(|why| {
        Stop::Failed(match why {
            PutBack::PlaceTaken(at) => FailWhy::PlaceTaken(at),
            PutBack::Failed(why) => FailWhy::of_io(&why),
        })
    })
}

/// **Whether `aside`'s folder is at its own place already**, its entry gone from the trash: a Put
/// it back that stopped between its rename and `released`.
fn back_already(records: &dyn Records, plane: &Path, places: &Places<'_>, aside: &Aside) -> bool {
    if aside.at.at == PlaceRoot::Plane || !aside.at.surely_gone(aside.at.root_in(places)) {
        return false;
    }
    let identity = recorded_identity(&aside.steps).or_else(|| {
        let walk = records.kept_walk(&aside.mark).ok()??;
        manifest::root_of(&walk.lines)
    });
    let Marked {
        ws, repo, piece, ..
    } = &aside.marked;
    worktree::path_for(plane, ws, repo, piece)
        .ok()
        .and_then(|own| moving::root_of(&own).ok())
        .is_some_and(|there| Some(there) == identity)
}

/// **Recovery's row of a Put it back that stopped before `released`**: whether it was one, and is
/// now released. The mark's lock is the caller's.
pub(super) fn put_back_ended(
    records: &dyn Records,
    plane: &Path,
    places: &Places<'_>,
    (mark, steps): (&Mark, &[Step]),
    unlock: impl FnOnce(&Marked),
    now: jiff::Timestamp,
) -> io::Result<bool> {
    if EMPTIED {
        return Ok(false);
    }
    let Some(aside) = aside_of(mark.id, steps.to_vec()) else {
        return Ok(false);
    };
    if aside.has(StepKind::Removed) || !back_already(records, plane, places, &aside) {
        return Ok(false);
    }
    unlock(&aside.marked);
    released(records, mark, now)?;
    Ok(true)
}

/// **Whether git's record of the folder stands as it was moved with** (R-122): the digest its
/// `moved` line holds, or, with no such line, that git still lists the folder. Run in the checked
/// clone.
fn record_stands(with: &Acting<'_>, aside: &Aside) -> Result<bool, String> {
    let Marked {
        ws, repo, piece, ..
    } = &aside.marked;
    let was = aside.steps.iter().find_map(|step| match step {
        Step::Moved(moved) => Some(&moved.manifest.record),
        _ => None,
    });
    let Some(was) = was else {
        let listed = worktree::list(with.plane, ws, repo).map_err(|why| why.to_string())?;
        return Ok(listed.iter().any(|one| one.piece == *piece));
    };
    let clone = worktree::clone_dir(with.plane, ws, repo).map_err(|why| why.to_string())?;
    // A record that is gone, or cannot be read whole, is not the one it was moved with.
    let is = manifest::record_of(&clone.join(".git"), piece, with.limits.manifest_depth);
    Ok(is.is_ok_and(|is| is == *was))
}
