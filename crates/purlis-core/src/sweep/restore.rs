// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Restore folder** (R2.1, map #7990, design §3.7 steps 1-5): a removed folder re-cut from
//! git, from the branch that was kept or from its hidden ref, never from the trash and never
//! from the forge.
//!
//! - **The line is untrusted** (R-172, D10.3). A Removed line may hold anything a chat could
//!   have written, so [`check_line`] reads every field again before any git runs: the id a
//!   ULID, the names by the rules a cut keeps, the folder's place inside its workspace, the
//!   commit a whole id. The hidden ref is [`super::removed::hidden_ref`] of the id, never a
//!   field of the line, and `--` comes before every name handed to git.
//! - **Its git runs as a cut's**: inside [`crate::gitbroker::in_a_checked_folder`], with the
//!   isolation of the command's thread ([`crate::worktree::git::isolation`]), so a clone whose
//!   own configuration names a program is refused and that program never runs (B-9, B-14).
//! - **Its own record** (R-173): `<state>/removing/<mark>.restore.jsonl` and its own lock,
//!   never the mark's, so a deletion in flight and a Restore never wait on each other.
//!   `restoring` (with `makes_branch`) is written once step 3's checks pass; then `restored`, or
//!   `stopped` with why where Restore decided to stop. A failure it cannot judge (a write, a
//!   branch it made that would not go, steps 6-8) leaves `restoring` open, as a Restore cut short
//!   does, and [`recover`] settles it, never removing anything but the branch Restore made.
//! - **Unix only**, as the intent record and Removed are (D27.2).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::intent::StateRecords;
use super::removed::{Entry, Removed, hidden_ref};
use super::sweeper::Standing;
use super::{BranchFate, Folder, Limits, STORE_V};
use crate::gitbroker::NotRun;
use crate::reposmodel::{Reason, ReasonKind, RemovedRestore};
use crate::worktree::{self, Readd, git, name, porcelain};

/// What the restored row says where its branch moved on since the removal (R-175, UI.8).
pub const TIP_MOVED: &str = "The branch has new commits since this folder was removed.";

/// **What a Restore is run with** (design §3.7): the project, how this app stands to its
/// sweeper, the disk's free space, the time, and the limits Removed is read within. It holds no
/// forge: Restore never fetches (R-176).
pub struct Restoring<'a> {
    pub plane: &'a Path,
    /// This app's standing to `sweeper.lock`: only the app that sweeps restores (R-545).
    pub standing: &'a Standing,
    /// The free space a folder's `checkout_bytes` are held against before anything is cut.
    pub volume: &'a dyn crate::measure::Volume,
    pub now: jiff::Timestamp,
    pub limits: &'a Limits,
}

/// **A Restore that worked** (R-171): the restored row's id, and whether its branch has commits
/// the line did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    pub row_id: String,
    pub tip_moved: bool,
}

impl Restored {
    /// The restored row's second line, where it has one ([`TIP_MOVED`]).
    pub fn line(&self) -> Option<&'static str> {
        self.tip_moved.then_some(TIP_MOVED)
    }
}

/// **Why a Restore did not run, or stopped** (R-174, design §3.7 step 3, UI.8): each with the
/// sentence the window shows, spelled without contractions. Every stop before `restoring` cuts
/// nothing and writes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreStop {
    /// The removal's mark has no `removed` yet, or the folder's place is under an open mark.
    StillRemoving,
    /// The mark is set aside as `CouldNotFinish`.
    FinishRemovingFirst,
    /// The mark is set aside for any other reason.
    DeleteFirst,
    /// Something is at the folder's place now.
    FolderThere { name: String },
    /// The branch is checked out in another folder.
    OpenElsewhere { branch: String, path: String },
    /// A branch of the name is there now, at another commit.
    BranchTaken { name: String },
    /// Neither the branch nor the hidden ref keeps the commit; `sha` is the whole id to copy.
    CommitsGone { sha: String },
    /// The disk has less free than the line's `checkout_bytes`.
    DiskFull { free: u64, needs: u64 },
    /// git did not check the folder out: its words.
    CouldNotCheckOut { git: String },
    /// A field of the Removed line failed a check: which.
    Untrusted { why: String },
    /// What the command was handed failed a check: which.
    BadArgument { what: String },
    /// The hidden ref keeps another commit than the line names.
    NotTheCommitKept,
    /// Another purlis window holds `sweeper.lock` (R-545).
    AnotherWindow,
    /// Removed holds no line of this removal.
    NoSuchRemoval,
    /// Another Restore of the same removal is running.
    AlreadyRestoring,
    /// The repository is one purlis does not run git in: the broker's words.
    Refused { why: String },
    /// A record could not be read or written: why.
    Unreadable { why: String },
    /// Restore stopped after it made something it could not take back: what it left.
    Partway { left: String },
}

impl RestoreStop {
    /// What to do first with a folder set aside for `why`.
    pub(crate) fn first(why: &super::SetAsideWhy) -> Self {
        match why {
            super::SetAsideWhy::CouldNotFinish(_) => Self::FinishRemovingFirst,
            _ => Self::DeleteFirst,
        }
    }

    /// **The line's `restore` where this stops it** (F3, R-294): a disabled button whose hint is
    /// the sentence a press would be answered with.
    pub(crate) fn said(&self) -> RemovedRestore {
        RemovedRestore::Cannot(Reason {
            kind: ReasonKind::CannotRestore,
            in_window: self.in_window(),
            next_step: None,
            act: None,
        })
    }

    /// **What the window says** (R-174): the design's sentences word for word where it has
    /// one, and this ticket's own for the rest.
    pub fn in_window(&self) -> String {
        match self {
            Self::StillRemoving => "Cannot restore yet: purlis is still removing this folder. \
                                    Try again in a moment."
                .to_owned(),
            Self::FinishRemovingFirst => "Finish removing it first.".to_owned(),
            Self::DeleteFirst => "Delete it first.".to_owned(),
            Self::FolderThere { name } => format!(
                "Cannot restore: a folder named `{}` is there now. Move or remove it, then try \
                 again.",
                name_said(name)
            ),
            Self::OpenElsewhere { branch, path } => format!(
                "Cannot restore: `{}` is open in another folder (`{}`).",
                name_said(branch),
                plain_words(path)
            ),
            Self::BranchTaken { name } => format!(
                "Cannot restore: a branch named `{}` exists now. Rename it, then try again.",
                name_said(name)
            ),
            Self::CommitsGone { sha } => format!(
                "Cannot restore: purlis no longer keeps its commits. Its last commit was `{sha}`"
            ),
            Self::DiskFull { free, needs } => format!(
                "Cannot restore: the disk is full ({} free; this folder needs about {}).",
                size_said(*free, Round::Down),
                size_said(*needs, Round::Up)
            ),
            Self::CouldNotCheckOut { git } => format!(
                "Could not restore: git could not check it out: {}. Nothing was left behind.",
                git.trim().trim_end_matches('.')
            ),
            Self::Untrusted { why } => format!(
                "Cannot restore: {why} in purlis's record of this folder is not one purlis \
                 accepts, so nothing was changed."
            ),
            Self::BadArgument { what } => format!(
                "Cannot restore: {what} it was asked for is not one purlis accepts, so nothing \
                 was changed."
            ),
            Self::NotTheCommitKept => "Cannot restore: the commit purlis kept is not the one \
                                       its record of this folder names, so nothing was changed."
                .to_owned(),
            Self::AnotherWindow => super::said::ANOTHER_WINDOW_SWEEPS.to_owned(),
            Self::NoSuchRemoval => {
                "Cannot restore: purlis has no record of removing this folder.".to_owned()
            }
            Self::AlreadyRestoring => "Cannot restore yet: purlis is already restoring this \
                                       folder. Try again in a moment."
                .to_owned(),
            Self::Refused { why } => format!("Cannot restore: {}.", why.trim_end_matches('.')),
            Self::Partway { left } => format!(
                "Restore stopped partway and left {left}. Restore the folder again, or remove \
                 what it left."
            ),
            Self::Unreadable { why } => format!(
                "Cannot restore: purlis could not read what it needs ({why}), so nothing was \
                 changed."
            ),
        }
    }
}

/// Which way a size is rounded where it is said.
#[derive(Clone, Copy)]
enum Round {
    /// Never more than there is: free space.
    Down,
    /// Never less than is needed.
    Up,
}

/// `bytes` in decimal units, as the disk-full stop says them: `2 GB`, `1.4 GB`, `350 MB`.
fn size_said(bytes: u64, round: Round) -> String {
    let (unit, name) = if bytes >= 1_000_000_000 {
        (100_000_000, "GB")
    } else {
        (100_000, "MB")
    };
    let tenths = match round {
        Round::Down => bytes / unit,
        Round::Up => bytes.div_ceil(unit),
    };
    if tenths % 10 == 0 {
        format!("{} {name}", tenths / 10)
    } else {
        format!("{}.{} {name}", tenths / 10, tenths % 10)
    }
}

/// **A Removed line, read again as untrusted** (R-172): what [`check_line`] let through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub id: ulid::Ulid,
    pub ws: String,
    pub repo: String,
    pub piece: String,
    /// `None` for a folder that was on no branch.
    pub branch: Option<String>,
    pub base: Option<String>,
    /// The whole commit id the folder was at.
    pub sha: String,
    pub checkout_bytes: u64,
    pub fate: BranchFate,
    /// The folder's place, checked to be inside its workspace.
    pub path: PathBuf,
}

impl Line {
    /// The folder it names.
    pub fn folder(&self) -> Folder {
        Folder {
            ws: self.ws.clone(),
            repo: self.repo.clone(),
            piece: self.piece.clone(),
        }
    }
}

/// **Every field of `entry`, checked before any git runs** (R-172, design §3.7 step 1).
///
/// The id is the reader's own, a ULID by its type. `ws` is a workspace's name; `repo` passes
/// `repo_name_ok`; `branch_name` and `base` are each empty or a plain branch name
/// ([`name::plain_branch`]); `piece` is a folder's name whose place is inside `ws`, reached through no
/// link ([`worktree::path_for`], [`worktree::confine::within_workspace`]); the commit is a whole
/// id. What fails is said by which field, never by what it holds: a line's text is a chat's.
pub fn check_line(plane: &Path, ws: &str, entry: &Entry) -> Result<Line, RestoreStop> {
    let untrusted = |why: &str| RestoreStop::Untrusted {
        why: why.to_owned(),
    };
    // A clearing removed no folder: it has no Restore (R-241).
    if matches!(entry.why, super::RemovedWhy::BuildOutputsCleared { .. }) {
        return Err(RestoreStop::NoSuchRemoval);
    }
    if !crate::contain::workspace_name_ok(ws) {
        return Err(untrusted("the workspace's name"));
    }
    if !crate::contain::repo_name_ok(&entry.repo) {
        return Err(untrusted("the repo's name"));
    }
    let named = |field: &str, what: &str| -> Result<Option<String>, RestoreStop> {
        if field.is_empty() {
            return Ok(None);
        }
        if name::plain_branch(field) {
            Ok(Some(field.to_owned()))
        } else {
            Err(untrusted(what))
        }
    };
    let branch = named(&entry.branch_name, "the branch's name")?;
    let base = named(&entry.base, "the base branch's name")?;
    let path = worktree::path_for(plane, ws, &entry.repo, &entry.piece)
        .map_err(|_| untrusted("the folder's name"))?;
    let path = worktree::confine::within_workspace(plane, ws, &path)
        .map_err(|_| untrusted("the folder's place"))?;
    if !crate::finished::merged::whole_commit(&entry.last_commit.sha) {
        return Err(untrusted("the last commit's id"));
    }
    Ok(Line {
        id: entry.id,
        ws: ws.to_owned(),
        repo: entry.repo.clone(),
        piece: entry.piece.clone(),
        branch,
        base,
        sha: entry.last_commit.sha.to_ascii_lowercase(),
        checkout_bytes: entry.checkout_bytes,
        fate: entry.branch,
        path,
    })
}

/// **Restore folder** (R-171): re-cuts removal `removed_id` of workspace `ws` from its kept
/// branch or its hidden ref.
pub fn folder_restore(
    with: &Restoring<'_>,
    ws: &str,
    removed_id: &str,
) -> Result<Restored, RestoreStop> {
    folder_restore_cut(with, ws, removed_id, &|_| false)
}

/// The points after which a Restore may be cut short: the crash seam (R-173).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Point {
    /// `restoring` is written.
    Restoring,
    /// The branch is made, where Restore makes one.
    BranchMade,
    /// The folder is checked out.
    Readded,
    /// Steps 6-8 are done.
    Finished,
}

/// [`folder_restore`], with `cut` asked after each [`Point`]: `true` ends the Restore there, as a
/// process that died would, writing nothing more.
pub(crate) fn folder_restore_cut(
    with: &Restoring<'_>,
    ws: &str,
    removed_id: &str,
    cut: &dyn Fn(Point) -> bool,
) -> Result<Restored, RestoreStop> {
    // The command's own arguments first: nothing is read and no process starts for a `ws`
    // that walks or an id that is no ULID (B-10).
    let (ws, id) = arguments(ws, removed_id)?;
    if *with.standing != Standing::Sweeps {
        return Err(RestoreStop::AnotherWindow);
    }
    let state = state_of(with.plane)?;
    let line = line_of(with, &state, ws, id)?;
    let records = StateRecords::at(&state);
    mark_allows(&records, &state, &line)?;
    let _restoring = records
        .lock_restore(id)
        .map_err(unreadable)?
        .ok_or(RestoreStop::AlreadyRestoring)?;
    // A Restore of it cut short is settled first, so it never blocks its own retry.
    match settle(with, &records, &line)? {
        Settled::Restored => return brokered(with, &line, || answer_now(with.plane, &line)),
        Settled::Nothing | Settled::Stopped | Settled::Busy => {}
    }
    // What stands at the place is read without git: a folder there now is never run in.
    if stands(&line.path)? {
        return Err(RestoreStop::FolderThere {
            name: line.piece.clone(),
        });
    }
    brokered(with, &line, || cut_again(with, &records, &line, cut))
}

/// The command's arguments, checked: a workspace's plain name, and a ULID.
fn arguments<'a>(ws: &'a str, removed_id: &str) -> Result<(&'a str, ulid::Ulid), RestoreStop> {
    if !crate::contain::workspace_name_ok(ws) {
        return Err(RestoreStop::BadArgument {
            what: "the workspace".to_owned(),
        });
    }
    let id = removed_id
        .parse::<ulid::Ulid>()
        .map_err(|_| RestoreStop::BadArgument {
            what: "the removal".to_owned(),
        })?;
    Ok((ws, id))
}

/// `<state>` of the project at `plane`.
fn state_of(plane: &Path) -> Result<PathBuf, RestoreStop> {
    crate::appstate::dir(plane).ok_or_else(|| RestoreStop::Unreadable {
        why: "this project keeps no records on this machine".to_owned(),
    })
}

fn unreadable(why: impl std::fmt::Display) -> RestoreStop {
    RestoreStop::Unreadable {
        why: plain_words(&why.to_string()),
    }
}

/// The most characters of words purlis did not choose (git's, the broker's, a path) that a
/// sentence carries.
const WORDS_AT_MOST: usize = 500;

/// **Words purlis did not choose, as a sentence carries them** (D28.14): every control
/// character and line break a space, runs of space one, and cut at a word past
/// [`WORDS_AT_MOST`] characters. Shown only as plain text.
fn plain_words(said: &str) -> String {
    let flat: String = said
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .filter(|&c| !name::unseen(c))
        .collect();
    let words: Vec<&str> = flat.split_whitespace().collect();
    let mut out = String::new();
    for word in words {
        let more = out.chars().count() + word.chars().count() + 1;
        if !out.is_empty() && more > WORDS_AT_MOST {
            out.push('…');
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().take(WORDS_AT_MOST));
    }
    out
}

/// About the most characters of a name purlis did not choose that a sentence carries.
const NAME_AT_MOST: usize = 80;

/// **A name purlis did not choose (a branch's, a folder's), as a sentence carries it**
/// (D28.14): no character drawn as nothing or turning the text around it ([`name::unseen`]),
/// and past [`NAME_AT_MOST`] characters cut at a word: after the last `-`, `_`, `.` or `/` in
/// the second half of what fits, or at [`NAME_AT_MOST`] where there is none.
fn name_said(name: &str) -> String {
    let kept: Vec<char> = name.chars().filter(|&c| !name::unseen(c)).collect();
    if kept.len() <= NAME_AT_MOST {
        return kept.into_iter().collect();
    }
    let fits = &kept[..NAME_AT_MOST];
    let end = fits
        .iter()
        .rposition(|c| "-_./".contains(*c))
        .filter(|&at| at >= NAME_AT_MOST / 2)
        .unwrap_or(NAME_AT_MOST);
    let mut out: String = fits[..end].iter().collect();
    out.push('…');
    out
}

/// **Whether anything stands at `path`**: one `lstat`, following no link. What cannot be told
/// is an error, never "nothing there".
fn stands(path: &Path) -> Result<bool, RestoreStop> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(why) => Err(unreadable(why)),
    }
}

/// Removal `id`'s line in `ws`'s Removed, checked ([`check_line`]).
fn line_of(
    with: &Restoring<'_>,
    state: &Path,
    ws: &str,
    id: ulid::Ulid,
) -> Result<Line, RestoreStop> {
    let read = StateRecords::reading(state, with.plane)
        .removed_of(ws, with.now, with.limits.keep_for)
        .map_err(unreadable)?;
    let entry = read
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .ok_or(RestoreStop::NoSuchRemoval)?;
    check_line(with.plane, ws, entry)
}

/// **Whether the removal's mark lets a Restore run** (step 3): one read of the mark, no lock. Set
/// aside, it says what to do first; with no `removed`, or with its folder's place under any
/// open mark (A2.3), it is still being removed. A mark that cannot be read, or is not there,
/// lets nothing run.
fn mark_allows(records: &StateRecords, state: &Path, line: &Line) -> Result<(), RestoreStop> {
    mark_ended(records, line)?;
    match super::intent::being_removed(state, &line.folder()) {
        Ok(false) => Ok(()),
        Ok(true) => Err(RestoreStop::StillRemoving),
        Err(why) => Err(unreadable(why)),
    }
}

/// [`mark_allows`], of the mark's own record: set aside, or with no `removed` yet.
fn mark_ended(records: &StateRecords, line: &Line) -> Result<(), RestoreStop> {
    use super::intent::MarkFile;
    use super::{Step, StepKind};

    let lines = match records.read(line.id).map_err(unreadable)? {
        Some(MarkFile::Lines(lines)) => lines,
        Some(MarkFile::Unreadable(_)) => {
            return Err(unreadable(format!(
                "the record of removal {} cannot be read",
                line.id
            )));
        }
        None => {
            return Err(unreadable(format!(
                "the record of removal {} is not there",
                line.id
            )));
        }
    };
    let last = lines
        .iter()
        .rev()
        .find(|l| l.step.kind() != StepKind::ForwardFailed);
    if let Some(Step::SetAside { why, .. }) = last.map(|l| &l.step) {
        return Err(RestoreStop::first(why));
    }
    if !lines.iter().any(|l| l.step.kind() == StepKind::Removed) {
        return Err(RestoreStop::StillRemoving);
    }
    Ok(())
}

/// `then`, run in the checked clone and folder of `line`, with the isolation of this thread, as
/// a cut's git is (B-9): a clone the broker refuses runs nothing.
fn brokered<T>(
    with: &Restoring<'_>,
    line: &Line,
    then: impl FnOnce() -> Result<T, RestoreStop>,
) -> Result<T, RestoreStop> {
    let isolation = git::isolation().unwrap_or_default();
    match crate::gitbroker::in_a_checked_folder(
        with.plane,
        &line.ws,
        &line.repo,
        &line.piece,
        &isolation,
        then,
    ) {
        Ok(answered) => answered,
        Err(NotRun::Repo(why)) => Err(RestoreStop::Refused {
            why: plain_words(&why),
        }),
        Err(NotRun::Folder(_)) => Err(RestoreStop::FolderThere {
            name: line.piece.clone(),
        }),
    }
}

/// The clone of `line`'s repo, checked to be one inside its workspace.
fn clone_of(plane: &Path, line: &Line) -> Result<PathBuf, RestoreStop> {
    worktree::clone_dir(plane, &line.ws, &line.repo).map_err(|why| RestoreStop::Refused {
        why: plain_words(&why.in_window()),
    })
}

/// What the commit `full` names now in `clone`, by that exact ref: `None` where there is none.
fn ref_at(clone: &Path, full: &str) -> Result<Option<String>, RestoreStop> {
    Ok(refs_at(clone, &[full.to_owned()])?.remove(full))
}

/// The commit each of `fulls` names now in `clone`, by that exact ref, from one process.
fn refs_at(clone: &Path, fulls: &[String]) -> Result<HashMap<String, String>, RestoreStop> {
    if fulls.is_empty() {
        // With no pattern git lists every ref there is.
        return Ok(HashMap::new());
    }
    let mut args = vec![
        "for-each-ref",
        "--format=%(refname) %(objectname) %(objecttype)",
        "--",
    ];
    args.extend(fulls.iter().map(String::as_str));
    let read = git::run(clone, &args, git::READ).map_err(unreadable)?;
    if !read.ok() {
        return Err(unreadable(read.err.trim()));
    }
    Ok(read
        .out
        .lines()
        .filter_map(|row| {
            let mut words = row.split(' ');
            match (words.next(), words.next(), words.next()) {
                (Some(name), Some(sha), Some("commit")) if fulls.iter().any(|f| f == name) => {
                    Some((name.to_owned(), sha.to_owned()))
                }
                _ => None,
            }
        })
        .collect())
}

/// Every folder git lists for the clone, its own checkout included.
fn listing(clone: &Path) -> Result<Vec<porcelain::Row>, RestoreStop> {
    let listed = worktree::walk::run(clone, &["worktree", "list", "--porcelain"], git::READ)
        .map_err(unreadable)?;
    if !listed.ok() {
        return Err(unreadable(listed.err.trim()));
    }
    Ok(porcelain::parse(&listed.out))
}

/// Whether `a` and `b` are one place: as their links resolve, or as written where one is gone.
fn same_place(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    a == b || real(a) == real(b)
}

/// **The commit the removal's hidden ref keeps**, checked to be the line's (step 5).
fn kept_commit(at: &RefAt<'_>, line: &Line) -> Result<(), RestoreStop> {
    match at(&hidden_ref(line.id))? {
        None => Err(RestoreStop::CommitsGone {
            sha: line.sha.clone(),
        }),
        Some(kept) if kept.eq_ignore_ascii_case(&line.sha) => Ok(()),
        Some(_) => Err(RestoreStop::NotTheCommitKept),
    }
}

/// What a ref names now, by its full name.
type RefAt<'a> = dyn Fn(&str) -> Result<Option<String>, RestoreStop> + 'a;

/// What step 3 decided: whether Restore makes the branch, and whether its tip moved.
struct Plan {
    makes_branch: bool,
    tip_moved: bool,
}

/// **Step 3's checks, in git**: nothing at the place, the branch open nowhere and not taken, the
/// commit kept, the disk with room. Nothing is written.
fn plan(with: &Restoring<'_>, clone: &Path, line: &Line) -> Result<Plan, RestoreStop> {
    let plan = plan_from(line, &listing(clone)?, &|full| ref_at(clone, full))?;
    let (free, _) = with.volume.free(clone).map_err(unreadable)?;
    // D28.28: the folder, and headroom beside it, so a Restore never fills the disk.
    if free
        < line
            .checkout_bytes
            .saturating_add(with.limits.restore_headroom)
    {
        return Err(RestoreStop::DiskFull {
            free,
            needs: line.checkout_bytes,
        });
    }
    Ok(plan)
}

/// **Step 3's checks of what git has** (R-174): over `rows`, every folder the clone lists, and
/// `at`, what a ref names. The one rule a Restore and the line's button ([`judge`]) both keep.
fn plan_from(line: &Line, rows: &[porcelain::Row], at: &RefAt<'_>) -> Result<Plan, RestoreStop> {
    if rows.iter().any(|row| same_place(&row.path, &line.path)) {
        return Err(RestoreStop::FolderThere {
            name: line.piece.clone(),
        });
    }
    Ok(match &line.branch {
        Some(branch) => {
            if let Some(row) = rows
                .iter()
                .find(|row| row.branch.as_deref() == Some(branch))
            {
                return Err(RestoreStop::OpenElsewhere {
                    branch: branch.clone(),
                    path: plain_words(&row.path.display().to_string()),
                });
            }
            match at(&name::as_ref(branch))? {
                // Kept, it is restored wherever it is now (R-175); deleted, a branch already at
                // the line's commit counts as made, so a retry passes (R-176).
                Some(tip)
                    if line.fate == BranchFate::Kept || tip.eq_ignore_ascii_case(&line.sha) =>
                {
                    Plan {
                        makes_branch: false,
                        tip_moved: !tip.eq_ignore_ascii_case(&line.sha),
                    }
                }
                Some(_) => {
                    return Err(RestoreStop::BranchTaken {
                        name: branch.clone(),
                    });
                }
                None => {
                    kept_commit(at, line)?;
                    Plan {
                        makes_branch: true,
                        tip_moved: false,
                    }
                }
            }
        }
        None => {
            kept_commit(at, line)?;
            Plan {
                makes_branch: false,
                tip_moved: false,
            }
        }
    })
}

/// **What the button of each of `lines` says** (F3, R-294; design §7.1): whether a Restore of it
/// could run now, by Restore's own checks, and whether its branch has commits the line did not.
/// By the line's id; one not judged, a clearing, is not in it.
///
/// Each repo is read twice, however many lines it has: one `worktree list`, one `for-each-ref`,
/// in its clone, checked first. Nothing is written. The disk's free space is not asked: it moves
/// with no line, and a press says it.
pub(crate) fn judge(
    plane: &Path,
    state: &Path,
    ws: &str,
    lines: &[&Entry],
) -> BTreeMap<ulid::Ulid, (RemovedRestore, bool)> {
    let records = StateRecords::at(state);
    let mut judged = BTreeMap::new();
    let mut by_repo: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    for entry in lines {
        if matches!(entry.why, super::RemovedWhy::BuildOutputsCleared { .. }) {
            continue;
        }
        match check_line(plane, ws, entry).and_then(|line| may_start(&records, state, line)) {
            Ok(line) => by_repo.entry(line.repo.clone()).or_default().push(line),
            Err(stop) => {
                judged.insert(entry.id, (stop.said(), false));
            }
        }
    }
    let isolation = git::isolation().unwrap_or_default();
    for (repo, lines) in by_repo {
        let read = crate::gitbroker::in_a_checked_clone(plane, ws, &repo, &isolation, || {
            let clone =
                worktree::clone_dir(plane, ws, &repo).map_err(|why| RestoreStop::Refused {
                    why: plain_words(&why.in_window()),
                })?;
            let named: Vec<String> = lines
                .iter()
                .flat_map(|line| {
                    let branch = line.branch.as_deref().map(name::as_ref);
                    branch.into_iter().chain([hidden_ref(line.id)])
                })
                .collect();
            Ok((listing(&clone)?, refs_at(&clone, &named)?))
        })
        .unwrap_or_else(|why| {
            Err(RestoreStop::Refused {
                why: plain_words(&why),
            })
        });
        for line in &lines {
            let plan = read
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|(rows, refs)| {
                    plan_from(line, rows, &|full| Ok(refs.get(full).cloned()))
                });
            judged.insert(
                line.id,
                match plan {
                    Ok(plan) => (RemovedRestore::Can, plan.tip_moved),
                    Err(stop) => (stop.said(), false),
                },
            );
        }
    }
    judged
}

/// `line`, where a Restore of it passes every check before git's: its mark ended, no other
/// removal of its folder open, and nothing at its place.
///
/// Its own open marker is passed over: a mark's `removed` is told before its marker is taken
/// away, and the line is heard in between.
fn may_start(records: &StateRecords, state: &Path, line: Line) -> Result<Line, RestoreStop> {
    mark_ended(records, &line)?;
    match super::intent::marker_held_by(state, &line.folder()).map_err(unreadable)? {
        Some(mark) if mark.trim() != line.id.to_string() => return Err(RestoreStop::StillRemoving),
        _ => {}
    }
    if stands(&line.path)? {
        return Err(RestoreStop::FolderThere {
            name: line.piece.clone(),
        });
    }
    Ok(line)
}

/// A line of `line`'s restore record, appended.
fn record(records: &StateRecords, line: &Line, step: RestoreStep) -> Result<(), RestoreStop> {
    records
        .restore_step(
            line.id,
            &RecordLine {
                v: STORE_V,
                mark: line.id,
                step,
            },
        )
        .map_err(unreadable)
}

/// `stop`, written to the record as `stopped`: the stop itself where that worked.
fn stopped(
    with: &Restoring<'_>,
    records: &StateRecords,
    line: &Line,
    stop: RestoreStop,
) -> RestoreStop {
    let step = RestoreStep::Stopped {
        ts: with.now.to_string(),
        why: stop.in_window(),
    };
    match record(records, line, step) {
        Ok(()) => stop,
        Err(why) => why,
    }
}

/// The ref of `line`'s branch, deleted where it is still at the line's commit: only ever the
/// branch Restore made.
fn unmake_branch(clone: &Path, line: &Line, branch: &str) -> bool {
    let heads = name::as_ref(branch);
    let ran = git::run(
        clone,
        &["update-ref", "-d", "--", &heads, &line.sha],
        git::WRITES_RECORD,
    );
    let gone = ran.as_ref().is_ok_and(git::Run::ok);
    if !gone {
        tracing::warn!("purlis: the branch {branch} a Restore made could not be deleted");
    }
    gone
}

/// **git's words, as the window says them**: its last line, which says why it stopped (the lines
/// before it say what it was doing), without its `fatal: ` or `error: ` and with no control
/// character, so a name in it can start no new line.
fn git_words(err: &str) -> String {
    let last = err
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(err);
    let last = last.trim();
    let last = ["fatal: ", "error: "]
        .iter()
        .find_map(|lead| last.strip_prefix(lead))
        .unwrap_or(last);
    plain_words(last)
}

/// What a cut short ends with: nothing more is written, as when the process dies.
fn cut_short() -> RestoreStop {
    unreadable("the restore was cut short")
}

/// **Steps 3 to 5, and the record** (R-173, R-175, R-176), in the checked clone.
fn cut_again(
    with: &Restoring<'_>,
    records: &StateRecords,
    line: &Line,
    cut: &dyn Fn(Point) -> bool,
) -> Result<Restored, RestoreStop> {
    let clone = clone_of(with.plane, line)?;
    let plan = plan(with, &clone, line)?;
    record(
        records,
        line,
        RestoreStep::Restoring {
            ts: with.now.to_string(),
            makes_branch: plan.makes_branch,
        },
    )?;
    if cut(Point::Restoring) {
        return Err(cut_short());
    }
    if plan.makes_branch
        && let Some(branch) = &line.branch
    {
        // Create-only: the old value all zeros refuses a name taken since step 3.
        let zeros = "0".repeat(line.sha.len());
        let made = git::run(
            &clone,
            &["update-ref", "--", &name::as_ref(branch), &line.sha, &zeros],
            git::WRITES_RECORD,
        )
        .map_err(unreadable)?;
        if !made.ok() {
            // Only a name that is there now is taken; any other refusal is git's to say.
            let stop = if ref_at(&clone, &name::as_ref(branch))?.is_some() {
                RestoreStop::BranchTaken {
                    name: branch.clone(),
                }
            } else {
                RestoreStop::Refused {
                    why: git_words(&made.err),
                }
            };
            return Err(stopped(with, records, line, stop));
        }
        if cut(Point::BranchMade) {
            return Err(cut_short());
        }
    }
    let on = match &line.branch {
        Some(branch) => Readd::Branch(branch),
        None => Readd::Detached(&line.sha),
    };
    if let Err(refused) = worktree::readd(with.plane, &line.ws, &line.repo, &line.piece, on) {
        // A folder git did check out (a note after it failed) is no checkout that failed: its
        // `restoring` stays open, and recovery finishes it, as for a Restore cut short.
        if stands(&line.path).unwrap_or(true) {
            tracing::warn!("purlis: a Restore's checkout stopped after its folder: {refused}");
            let folder = format!("the folder `{}`", name_said(&line.piece));
            let left = match (&line.branch, plan.makes_branch) {
                (Some(branch), true) => {
                    format!("{folder} and the branch `{}`", name_said(branch))
                }
                _ => folder,
            };
            return Err(RestoreStop::Partway { left });
        }
        if plan.makes_branch
            && let Some(branch) = &line.branch
            && !unmake_branch(&clone, line, branch)
        {
            // The branch it made is still there: `restoring` stays open, so recovery deletes
            // it, and the window never says nothing was left behind.
            return Err(RestoreStop::Partway {
                left: format!("the branch `{}`", name_said(branch)),
            });
        }
        let stop = match refused {
            worktree::Refusal::GitRefused { err, .. } => RestoreStop::CouldNotCheckOut {
                git: git_words(&err),
            },
            other => RestoreStop::Refused {
                why: plain_words(&other.in_window()),
            },
        };
        return Err(stopped(with, records, line, stop));
    }
    if cut(Point::Readded) {
        return Err(cut_short());
    }
    // R2.2: `finish` runs git in the folder `readd` just made, a folder the broker has not yet
    // checked, so it must enter `gitbroker::in_a_checked_folder` again for that folder.
    finish(with.plane, line).map_err(unreadable)?;
    if cut(Point::Finished) {
        return Err(cut_short());
    }
    restored(with, records, line)?;
    answer(line, plan.tip_moved)
}

/// `restored`, written to the record, and to Removed for the view.
fn restored(with: &Restoring<'_>, records: &StateRecords, line: &Line) -> Result<(), RestoreStop> {
    record(
        records,
        line,
        RestoreStep::Restored {
            ts: with.now.to_string(),
        },
    )?;
    if let Some(state) = crate::appstate::dir(with.plane)
        && let Err(why) = Removed::at(&state).restored(&line.ws, line.id, with.now)
    {
        // The view's line alone: the folder is back, and its record says so.
        tracing::warn!("purlis: the Removed line of a restore could not be written: {why}");
    }
    Ok(())
}

/// The answer for `line`'s folder, restored.
fn answer(line: &Line, tip_moved: bool) -> Result<Restored, RestoreStop> {
    let row_id = match &line.branch {
        Some(branch) => crate::reposmodel::row_id(
            crate::reposmodel::RowKind::Branch,
            &line.repo,
            Some(branch),
            None,
        ),
        None => crate::reposmodel::row_id(
            crate::reposmodel::RowKind::Detached,
            &line.repo,
            None,
            Some(&line.piece),
        ),
    }
    .ok_or_else(|| unreadable("the restored folder has no row"))?;
    Ok(Restored { row_id, tip_moved })
}

/// The answer for a folder a settled Restore brought back: its branch's tip read now.
fn answer_now(plane: &Path, line: &Line) -> Result<Restored, RestoreStop> {
    let tip_moved = match &line.branch {
        Some(branch) => ref_at(&clone_of(plane, line)?, &name::as_ref(branch))?
            .is_some_and(|tip| !tip.eq_ignore_ascii_case(&line.sha)),
        None => false,
    };
    answer(line, tip_moved)
}

/// **Steps 6-8 of a Restore** (design §3.7): the base, upstream and layer, the claims, the
/// restored folder's grace. R2.2 fills them in; the live path and [`recover`] both call this.
pub fn finish(plane: &Path, line: &Line) -> Result<(), String> {
    let _ = (plane, line);
    Ok(())
}

/// What [`recover`] did with a restore record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// No Restore of it was cut short.
    Nothing,
    /// The folder was at its place: finished, `restored`.
    Restored,
    /// It was not: `stopped`, and only Restore's own branch deleted.
    Stopped,
    /// Another Restore of it is running.
    Busy,
}

/// **Settles a Restore of removal `id` cut short** (R-173, design §3.5's restore rows).
///
/// A `restoring` with no `restored` or `stopped` after it: where git lists a folder at the place
/// on the line's branch, or detached at its commit for a line with no branch, steps 6-8 are
/// finished and `restored` written; where nothing is at the place, the branch is deleted only
/// where `makes_branch` and it is still at the line's commit, and `stopped` written; anything
/// else at the place is left alone, with `stopped`. It never takes the mark's lock, and never
/// removes anything else. Another Restore of it running is [`Settled::Busy`].
pub fn recover(with: &Restoring<'_>, ws: &str, id: ulid::Ulid) -> Result<Settled, RestoreStop> {
    let (ws, _) = arguments(ws, &id.to_string())?;
    let state = state_of(with.plane)?;
    let records = StateRecords::at(&state);
    let Some(_restoring) = records.lock_restore(id).map_err(unreadable)? else {
        return Ok(Settled::Busy);
    };
    if open_restoring(&records, id)?.is_none() {
        return Ok(Settled::Nothing);
    }
    let line = line_of(with, &state, ws, id)?;
    settle(with, &records, &line)
}

/// **Whether a Restore of `id` was cut short**: `makes_branch` of a `restoring` with no
/// `restored` or `stopped` after it. A line of these three that does not read, or names another
/// mark, is an error: nothing is decided on it. A line of another step is passed over.
fn open_restoring(records: &StateRecords, id: ulid::Ulid) -> Result<Option<bool>, RestoreStop> {
    let mut open = None;
    for value in records.restore_lines(id).map_err(unreadable)? {
        let ours = matches!(
            value.get("step").and_then(serde_json::Value::as_str),
            Some("restoring" | "restored" | "stopped")
        );
        if !ours {
            continue;
        }
        let read: RecordLine = serde_json::from_value(value).map_err(|why| {
            unreadable(format!("the restore record of {id} cannot be read: {why}"))
        })?;
        if read.mark != id || read.v != STORE_V {
            return Err(unreadable(format!(
                "the restore record of {id} cannot be read"
            )));
        }
        open = match read.step {
            RestoreStep::Restoring { makes_branch, .. } => Some(makes_branch),
            RestoreStep::Restored { .. } | RestoreStep::Stopped { .. } => None,
        };
    }
    Ok(open)
}

/// [`recover`]'s work on `line`, under Restore's own lock.
fn settle(
    with: &Restoring<'_>,
    records: &StateRecords,
    line: &Line,
) -> Result<Settled, RestoreStop> {
    let Some(makes_branch) = open_restoring(records, line.id)? else {
        return Ok(Settled::Nothing);
    };
    // `stopped` with what Restore left, as far as it can tell: never "nothing was changed"
    // over a folder or a branch of its own making.
    let leave = |records: &StateRecords, left: Option<String>| -> Result<Settled, RestoreStop> {
        let stop = match left {
            Some(left) => RestoreStop::Partway { left },
            None => RestoreStop::Unreadable {
                why: "a restore was cut short".to_owned(),
            },
        };
        record(
            records,
            line,
            RestoreStep::Stopped {
                ts: with.now.to_string(),
                why: stop.in_window(),
            },
        )?;
        Ok(Settled::Stopped)
    };
    // Where what is there cannot be read, what Restore made may be there: its branch, or a
    // folder git lists at its place. Never "nothing was changed" on a doubt.
    let unknown = || Some("what it had made".to_owned());
    let isolation = git::isolation().unwrap_or_default();
    let ran = crate::gitbroker::in_a_checked_folder(
        with.plane,
        &line.ws,
        &line.repo,
        &line.piece,
        &isolation,
        || -> Result<Settled, RestoreStop> {
            let clone = clone_of(with.plane, line)?;
            let rows = listing(&clone)?;
            let at_place = rows.iter().find(|row| same_place(&row.path, &line.path));
            // What cannot be told is left alone: nothing is removed on it.
            let Ok(there) = stands(&line.path) else {
                return leave(records, unknown());
            };
            // What Restore made that is still there: the folder git lists at its place, and
            // the branch it made, while it is still at the line's commit.
            let made_branch = match (&line.branch, makes_branch) {
                (Some(branch), true) => ref_at(&clone, &name::as_ref(branch))?
                    .is_some_and(|tip| tip.eq_ignore_ascii_case(&line.sha))
                    .then_some(branch),
                _ => None,
            };
            let left = |folder: bool, branch: Option<&String>| {
                let folder = folder.then(|| format!("the folder `{}`", name_said(&line.piece)));
                let branch = branch.map(|b| format!("the branch `{}`", name_said(b)));
                match (folder, branch) {
                    (Some(f), Some(b)) => Some(format!("{f} and {b}")),
                    (f, b) => f.or(b),
                }
            };
            match (at_place, &line.branch) {
                (Some(row), Some(branch))
                    if there && row.prunable.is_none() && row.branch.as_ref() == Some(branch) =>
                {
                    finish(with.plane, line).map_err(unreadable)?;
                    restored(with, records, line)?;
                    Ok(Settled::Restored)
                }
                (Some(row), None) if there && row.prunable.is_none() && row.detached => {
                    let head = git::run(
                        &line.path,
                        &["rev-parse", "--verify", "--quiet", "HEAD"],
                        git::READ,
                    )
                    .map_err(unreadable)?;
                    if head.ok() && head.out.trim().eq_ignore_ascii_case(&line.sha) {
                        finish(with.plane, line).map_err(unreadable)?;
                        restored(with, records, line)?;
                        Ok(Settled::Restored)
                    } else {
                        leave(records, left(true, made_branch))
                    }
                }
                (None, _) if !there => {
                    // A branch another folder is on stays: deleting it would leave that
                    // folder on no branch. The check reads the listing above and the delete
                    // is a later, separate git call, so a folder checked out on the branch in
                    // between is not seen; the delete holds to the line's commit.
                    let open_elsewhere = made_branch
                        .is_some_and(|b| rows.iter().any(|row| row.branch.as_ref() == Some(b)));
                    let kept = match made_branch {
                        Some(branch) if !open_elsewhere => {
                            (!unmake_branch(&clone, line, branch)).then_some(branch)
                        }
                        other => other,
                    };
                    leave(records, left(false, kept))
                }
                (at_place, _) => leave(records, left(at_place.is_some(), made_branch)),
            }
        },
    );
    match ran {
        Ok(settled) => settled,
        // A folder at the place that is not the one Restore checked out: left alone.
        Err(NotRun::Folder(_)) => leave(records, unknown()),
        Err(NotRun::Repo(why)) => Err(RestoreStop::Refused {
            why: plain_words(&why),
        }),
    }
}

/// One line of a restore record: `{"v":1,"mark":<id>,"step":<kind>, …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordLine {
    pub v: u64,
    pub mark: ulid::Ulid,
    #[serde(flatten)]
    pub step: RestoreStep,
}

/// What a restore record's line says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum RestoreStep {
    /// Step 3's checks passed: whether Restore makes the branch.
    Restoring {
        ts: String,
        makes_branch: bool,
    },
    Restored {
        ts: String,
    },
    Stopped {
        ts: String,
        why: String,
    },
}

#[cfg(test)]
mod tests;
