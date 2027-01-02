// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each repo added from a folder before it was a full copy gets its own files, once** (#11235).
//! Since #11203 a repo added from a folder on this machine is a full copy. One added before has
//! object files in common with the folder (hard links).
//!
//! [`look`] goes through a project's repos, one at a time, and the app calls it on a thread of its
//! own. What holds of every repo:
//!
//! - **Only one purlis added** ([`added`]). Where that is not certain, it is left and said.
//! - **Nothing but the sharing changes.** No ref, index, config, reflog or work tree is written,
//!   and git never repacks or prunes here: an object nothing reaches stays too.
//! - **At every moment the repo is whole** ([`files`]): a shared file is swapped for its copy in one
//!   step, and every step works from folders held open.
//! - **The folder it came from is only read.** A file in common has one name fewer once the repo
//!   has its own; its contents and the folder's listing stay.
//! - **It waits** while a chat is mid-turn in the workspace or git works in the repo, and begins
//!   nothing that would leave the disk little room.
//!
//! **A repo that reads objects from another folder** (git's `alternates`) is left exactly as it is, and
//! that is said once. purlis makes none: one exists only where the folder it was added from read
//! objects from another one already. To take it off that folder is one-way, and gains little.
//!
//! What came of each repo is kept ([`Kept`]), so a repo that is done is not looked at again, and
//! one left alone is said once.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::held::Store;
use crate::measure::Volume;
use crate::repos::Repo;
use crate::sweep::Limits;

mod added;
mod files;

use files::{Id, ObjectFile, Objects, Stopped};

/// The kind of the event log's line for a repo that is a full copy of its own now.
pub const SEPARATED_KIND: &str = "repo.separated";

/// The kind of the event log's line for a repo left as it was, and why.
pub const LEFT_KIND: &str = "repo.left_shared";

/// What came of each repo, in the project's app state.
pub const KEPT_FILE: &str = "separated.json";

/// Held while a process separates the project's repos, in the project's app state.
pub const LOCK_FILE: &str = "separating.lock";

/// How many looks one after another may stop for the same reason before that is said.
const TRIES: u32 = 4;

/// How long a pack still being written counts as git working: one older was left by a git that
/// was killed.
const WRITING_FOR: Duration = Duration::from_secs(10 * 60);

/// How long git itself believes a `gc.pid`.
const GC_FOR: Duration = Duration::from_secs(12 * 60 * 60);

/// **What [`look`] needs of whoever runs it.**
pub struct With<'a> {
    pub plane: &'a Path,
    /// The project's app state ([`crate::appstate::made`]).
    pub state: &'a Path,
    pub volume: &'a dyn Volume,
    pub limits: &'a Limits,
    /// Whether a chat may be writing in the workspace's repos, or that is not known.
    pub working: &'a dyn Fn(&str) -> bool,
    /// Waits a moment for a repo in use, and answers whether to ask again.
    pub pause: &'a dyn Fn() -> bool,
    /// Whether whoever runs it is being stopped.
    pub stopped: &'a dyn Fn() -> bool,
    /// Told one line for each repo.
    pub said: &'a dyn Fn(&Line),
}

/// **Why a repo is left as it is.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It reads files from this folder.
    ReadsFrom(PathBuf),
    /// It is not certain that purlis added it from a folder, or that it shares with that folder.
    NotCertain,
    /// The folder it came from is not there.
    FolderGone,
    /// It would leave the disk too little room. It is tried again.
    NoRoom,
    /// Its disk cannot swap two files in one step.
    DiskCannotSwap,
    /// It was in use at look after look. It is tried again.
    InUse,
    /// A file or a folder of it, or of the folder it came from, could not be read or written at
    /// look after look. It is tried again.
    CannotReadOrWrite,
}

impl Why {
    /// It in the window's words.
    fn says(&self) -> String {
        match self {
            Self::ReadsFrom(folder) => format!(
                "It still reads files from {}, so keep that folder. purlis leaves this repo alone.",
                folder.display()
            ),
            Self::NotCertain => "It shares files with another folder, and purlis is not certain \
                that it added it from there. purlis leaves this repo alone."
                .to_owned(),
            Self::FolderGone => "The folder it was added from is not there. purlis leaves this \
                repo as it is, and it works as before."
                .to_owned(),
            Self::NoRoom => "Its own copy would leave too little room on the disk. purlis tries \
                again later."
                .to_owned(),
            Self::DiskCannotSwap => "Its disk cannot swap two files in one step. purlis leaves \
                this repo alone."
                .to_owned(),
            Self::InUse => "It was in use each time purlis wanted to give it its own copy. purlis \
                tries again later."
                .to_owned(),
            Self::CannotReadOrWrite => "purlis could not read or write its files, or those of the \
                folder it was added from. Check that purlis may use both folders. purlis tries \
                again later."
                .to_owned(),
        }
    }
}

/// **The one line said of a repo.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub workspace: String,
    pub repo: String,
    /// `None` where it was separated.
    pub left: Option<Why>,
    /// The bytes it holds of its own now, or would need to.
    pub bytes: u64,
}

impl Line {
    pub fn kind(&self) -> &'static str {
        match &self.left {
            None => SEPARATED_KIND,
            Some(_) => LEFT_KIND,
        }
    }

    pub fn body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "workspace": self.workspace,
            "repo": self.repo,
            "bytes": self.bytes,
        });
        if let Some(why) = &self.left {
            body["why"] = serde_json::json!(why);
            body["says"] = serde_json::json!(why.says());
        }
        body
    }
}

/// Whether anything is worth another look while the project stays open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    Nothing,
    Later,
}

/// What came of one repo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// It shares nothing: separated, or it never did.
    Separate,
    Left(Why),
}

impl Outcome {
    /// Whether another look could come to something else.
    fn is_final(&self) -> bool {
        matches!(
            self,
            Self::Separate | Self::Left(Why::NotCertain | Why::DiskCannotSwap)
        )
    }
}

/// What came of the repo whose `.git` is `git`, by its inode.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Came {
    git: u64,
    /// `None` while no look came to an end, and none was said.
    outcome: Option<Outcome>,
    /// Why the last look put it off, and how many one after another did for that.
    #[serde(default)]
    tries: Option<(Why, u32)>,
    /// The bytes looks that were cut off gave it.
    #[serde(default)]
    given: u64,
}

/// **[`KEPT_FILE`]**: what came of each repo, by its path in the project. It can be worked out
/// again: a repo that shares nothing says so itself.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    v: u32,
    repos: BTreeMap<String, Came>,
}

impl Kept {
    fn read(state: &Path) -> Self {
        std::fs::read(state.join(KEPT_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write(&mut self, state: &Path) -> io::Result<()> {
        self.v = 1;
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        crate::plane::write_private(state, &state.join(KEPT_FILE), &bytes)
    }
}

/// **Goes through the project's repos once, one at a time**, and separates each that shares.
pub fn look(with: &With<'_>) -> Rest {
    if crate::compat::read_only(with.plane).is_some() {
        return Rest::Nothing;
    }
    let _alone = match lock(with.state) {
        Ok(Some(held)) => held,
        Ok(None) => return Rest::Later,
        Err(why) => {
            tracing::warn!("purlis: no repo is separated: its lock could not be taken ({why})");
            return Rest::Nothing;
        }
    };
    let mut kept = Kept::read(with.state);
    let mut rest = Rest::Nothing;
    let workspaces = crate::workspaces::Plane::open(with.plane)
        .workspaces()
        .unwrap_or_default();
    for ws in workspaces {
        let Ok(clones) = crate::repos::clones(with.plane, &ws) else {
            continue;
        };
        for repo in clones.repos {
            if (with.stopped)() {
                return Rest::Later;
            }
            let at = repo
                .path
                .strip_prefix(with.plane)
                .unwrap_or(&repo.path)
                .to_string_lossy()
                .into_owned();
            let Ok(git) = std::fs::symlink_metadata(repo.path.join(".git")) else {
                continue;
            };
            let before = kept.repos.get(&at).cloned();
            let before = before.filter(|came| came.git == git.ino());
            let (outcome_before, mut tries, given_before) = match before {
                Some(came) => (came.outcome, came.tries, came.given),
                None => (None, None, 0),
            };
            if outcome_before.as_ref().is_some_and(Outcome::is_final) {
                continue;
            }
            let given = Cell::new(given_before);
            let (outcome, needs) = match separate(with, &ws, &repo, &given) {
                Ok(()) => (Some(Outcome::Separate), 0),
                Err(Stopped::Left(why, needs)) => {
                    tries = None;
                    (Some(Outcome::Left(why)), needs)
                }
                Err(Stopped::Later(why, what)) => {
                    tracing::info!("purlis: {at} is separated later: {what}");
                    rest = Rest::Later;
                    let mut said = None;
                    if !(with.stopped)() {
                        let before = tries.filter(|(before, _)| *before == why);
                        let times = before.map_or(0, |(_, times)| times).saturating_add(1);
                        said = (times >= TRIES).then(|| Outcome::Left(why.clone()));
                        tries = Some((why, times));
                    }
                    (said.or_else(|| outcome_before.clone()), 0)
                }
            };
            if outcome == Some(Outcome::Left(Why::NoRoom)) {
                rest = Rest::Later;
            }
            let came = Came {
                git: git.ino(),
                outcome: outcome.clone(),
                tries,
                given: given.get(),
            };
            kept.repos.insert(at.clone(), came);
            if let Err(why) = kept.write(with.state) {
                tracing::warn!("purlis: what came of {at} was not kept ({why})");
            }
            let said_before = outcome_before == outcome;
            let (left, bytes) = match outcome {
                None => continue,
                Some(Outcome::Separate) if given.get() == 0 => continue,
                Some(Outcome::Separate) => (None, given.get()),
                Some(Outcome::Left(why)) => (Some(why), needs),
            };
            if !said_before {
                (with.said)(&Line {
                    workspace: ws.clone(),
                    repo: repo.name.clone(),
                    left,
                    bytes,
                });
            }
        }
    }
    rest
}

/// [`LOCK_FILE`], held: `None` where another purlis holds it.
fn lock(state: &Path) -> io::Result<Option<crate::filelock::Held>> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(false).write(true).mode(0o600);
    let file = crate::contain::nofollow(&mut options).open(state.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(crate::filelock::Held::locked(file))),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(why)) => Err(why),
    }
}

/// The git folder of `repo`, in workspace `ws`, held: `None` where it has none of its own.
fn git_of(plane: &Path, ws: &str, repo: &Repo) -> io::Result<Option<Store>> {
    let workspace = plane.join(crate::sandbox::WORKSPACES).join(ws);
    let Some(mut below) = repo
        .path
        .strip_prefix(workspace)
        .ok()
        .and_then(|below| below.iter().map(std::ffi::OsStr::to_str).collect())
        .filter(|below: &Vec<&str>| !below.is_empty())
    else {
        return Ok(None);
    };
    below.push(".git");
    crate::held::files::folder(plane, ws, &below, false)
}

/// **Separates `repo`**, adding to `given` the bytes it has of its own since.
fn separate(with: &With<'_>, ws: &str, repo: &Repo, given: &Cell<u64>) -> Result<(), Stopped> {
    let not_certain = || Stopped::Left(Why::NotCertain, 0);
    let held = git_of(with.plane, ws, repo)?.ok_or_else(not_certain)?;
    let objects = Objects::of(&held)?.ok_or_else(not_certain)?;
    let git = repo.path.join(".git");
    objects.clear_staging()?;
    let shared = shared(with.plane, ws, repo, &held, &objects)?;
    if shared.is_empty() {
        return Ok(());
    }
    let needs = shared.iter().map(|file| file.size).sum();
    room(with, &git, needs)?;
    drop(quiet(with, ws, &repo.path, &git)?);

    let staging = objects.staging()?;
    for file in &shared {
        room(with, &git, file.size).map_err(|stopped| stopped.needing(needs))?;
        let copied = staging
            .copy(file, with.stopped)
            .map_err(|stopped| stopped.needing(needs))?;
        // git may have packed it away since.
        let Some(copied) = copied else { continue };
        let _held = quiet(with, ws, &repo.path, &git)?;
        reads_its_own(&objects)?;
        if copied.swap()? {
            given.set(given.get().saturating_add(file.size));
        }
    }
    drop(staging);
    if self::shared(with.plane, ws, repo, &held, &objects)?.is_empty() {
        Ok(())
    } else {
        Err(Stopped::in_use("git moved its files meanwhile"))
    }
}

/// The object files of `repo`, whose git folder is `git`, that are also those of the folder it
/// came from.
fn shared(
    plane: &Path,
    ws: &str,
    repo: &Repo,
    git: &Store,
    objects: &Objects,
) -> Result<Vec<ObjectFile>, Stopped> {
    reads_its_own(objects)?;
    let mut linked = objects.files()?;
    linked.retain(|file| file.names > 1);
    if linked.is_empty() {
        return Ok(linked);
    }
    let not_certain = || Stopped::Left(Why::NotCertain, 0);
    let folder = match added::cloned_from(git)? {
        added::From::Folder(folder) => folder,
        // Whoever shares its files since, it was never added from a folder.
        added::From::Elsewhere => return Ok(Vec::new()),
        added::From::NotKnown => return Err(not_certain()),
    };
    let source = added::objects_of(&folder)?.ok_or(Stopped::Left(Why::FolderGone, 0))?;
    let theirs: BTreeSet<Id> = Objects::at(&source)?
        .files()?
        .into_iter()
        .map(|file| file.id)
        .collect();
    linked.retain(|file| theirs.contains(&file.id));
    if !linked.is_empty() && !added::by_purlis(plane, ws, &repo.path, &folder) {
        return Err(not_certain());
    }
    Ok(linked)
}

/// `Ok` where the repository of `objects` reads no objects from another folder: it has no
/// `alternates` file that names one. Asked before each step, since one may come meanwhile.
fn reads_its_own(objects: &Objects) -> Result<(), Stopped> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = objects.alternates()?;
    let Some(first) = bytes
        .split(|byte| *byte == b'\n')
        .find(|line| !line.is_empty() && !line.starts_with(b"#"))
    else {
        return Ok(());
    };
    let lender = Path::new(std::ffi::OsStr::from_bytes(first));
    // The folder a person knows, and not the object folder in it.
    let folder = lender
        .parent()
        .filter(|_| lender.ends_with(".git/objects"))
        .and_then(Path::parent)
        .unwrap_or(lender);
    Err(Stopped::Left(Why::ReadsFrom(folder.to_path_buf()), 0))
}

/// `Ok` where the disk of `git` keeps what a waiting task starts at
/// ([`crate::sweep::DiskLimits::resume`]) once `bytes` more are on it.
fn room(with: &With<'_>, git: &Path, bytes: u64) -> Result<(), Stopped> {
    let (free, size) = with.volume.free(git)?;
    if free.saturating_sub(bytes) < with.limits.on_disk(size).resume() {
        return Err(Stopped::Left(Why::NoRoom, bytes));
    }
    Ok(())
}

/// **Waits until no chat and no git works in the repo**, and holds the lock its saves and fetches
/// take. The caller holds it for a moment only: a person's save would be refused meanwhile.
fn quiet(
    with: &With<'_>,
    ws: &str,
    repo: &Path,
    git: &Path,
) -> Result<crate::planegit::Claim, Stopped> {
    loop {
        if (with.stopped)() {
            return Err(Stopped::in_use("purlis is stopping"));
        }
        if !(with.working)(ws)
            && !git_works(git)
            && let Some(claim) = crate::planegit::Claim::of(repo)
        {
            return Ok(claim);
        }
        if !(with.pause)() {
            return Err(Stopped::in_use("a chat or git works in it"));
        }
    }
}

/// **Whether a git works in the repository `git`**, by the locks and the packs being written that
/// git leaves while it does.
fn git_works(git: &Path) -> bool {
    let there = |at: PathBuf| std::fs::symlink_metadata(at).is_ok();
    let young = |at: &Path, than: Duration| {
        std::fs::symlink_metadata(at)
            .and_then(|meta| meta.modified())
            .is_ok_and(|changed| {
                SystemTime::now()
                    .duration_since(changed)
                    .map_or(true, |age| age < than)
            })
    };
    let mut trees = vec![git.to_path_buf()];
    if let Ok(linked) = std::fs::read_dir(git.join("worktrees")) {
        trees.extend(linked.flatten().map(|entry| entry.path()));
    }
    let locked = trees
        .iter()
        .any(|tree| there(tree.join("index.lock")) || there(tree.join("HEAD.lock")));
    let in_common = [
        "packed-refs.lock",
        "config.lock",
        "shallow.lock",
        "objects/maintenance.lock",
        "objects/info/commit-graph.lock",
    ]
    .iter()
    .any(|lock| there(git.join(lock)));
    let packing = std::fs::read_dir(git.join("objects/pack")).is_ok_and(|packs| {
        packs.flatten().any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            (name.starts_with("tmp_") || name.starts_with(".tmp-"))
                && young(&entry.path(), WRITING_FOR)
        })
    });
    locked || in_common || packing || young(&git.join("gc.pid"), GC_FOR)
}

#[cfg(test)]
mod tests;
