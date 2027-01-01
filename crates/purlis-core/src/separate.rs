// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each repo added from a folder before it was a full copy is separated from that folder,
//! once** (#11235). Since #11203 a repo added from a folder on this machine is a full copy. One
//! added before has object files in common with the folder (hard links), or reads objects from the
//! folder that one borrowed them from (git's `alternates`).
//!
//! [`look`] goes through a project's repos, one at a time, and the app calls it on a thread of its
//! own. What holds of every repo:
//!
//! - **Only one purlis added** ([`added`]). Where that is not certain, it is left and said.
//! - **Nothing but the sharing changes.** No ref, index, config, reflog or work tree is written,
//!   and git never repacks or prunes here: an object nothing reaches stays too.
//! - **At every moment the repo is whole** ([`files`]): a shared file is swapped for its checked
//!   copy in one step, and borrowed objects are let go of only once each is in the repo itself.
//! - **The folder it came from is only read.** A file in common has one name fewer once the repo
//!   has its own; its contents and the folder's listing stay.
//! - **It waits** while a chat is mid-turn in the workspace or git works in the repo, and begins
//!   nothing that would leave the disk little room.
//!
//! What came of each repo is kept ([`Kept`]), so a repo that is done is not looked at again, and
//! one left alone is said once.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::measure::Volume;
use crate::repos::Repo;
use crate::sweep::Limits;

mod added;
mod files;

use files::{Id, Stopped};

/// The kind of the event log's line for a repo that is a full copy of its own now.
pub const SEPARATED_KIND: &str = "repo.separated";

/// The kind of the event log's line for a repo left as it was, and why.
pub const LEFT_KIND: &str = "repo.left_shared";

/// What came of each repo, in the project's app state.
pub const KEPT_FILE: &str = "separated.json";

/// Held while a process separates the project's repos, in the project's app state.
pub const LOCK_FILE: &str = "separating.lock";

/// How deep git follows repositories that borrow from each other.
const LENDERS_DEEP: usize = 5;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It is not certain that purlis added it from a folder, or that it shares with that folder.
    NotCertain,
    /// The folder it came from, or one that lends it objects, is not there.
    FolderGone,
    /// An object it would need is missing or damaged there.
    FolderBroken,
    /// It would leave the disk too little room. It is tried again.
    NoRoom,
    /// Its disk cannot swap two files in one step.
    DiskCannotSwap,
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
        match self.left {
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
        if let Some(why) = self.left {
            body["why"] = serde_json::json!(why);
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// It shares nothing: separated, or it never did.
    Separate,
    Left(Why),
}

impl Outcome {
    /// Whether another look could come to something else.
    fn is_final(self) -> bool {
        matches!(
            self,
            Self::Separate | Self::Left(Why::NotCertain | Why::DiskCannotSwap)
        )
    }
}

/// What came of the repo whose `.git` is `git`, by its inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Came {
    git: u64,
    outcome: Outcome,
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
            let before = kept.repos.get(&at).filter(|came| came.git == git.ino());
            if before.is_some_and(|came| came.outcome.is_final()) {
                continue;
            }
            let (outcome, bytes) = match separate(with, &ws, &repo) {
                Ok(done) => done,
                Err(Stopped::Later(why)) => {
                    tracing::info!("purlis: {at} is separated later: {why}");
                    rest = Rest::Later;
                    continue;
                }
                Err(Stopped::Left(why, bytes)) => (Outcome::Left(why), bytes),
            };
            if outcome == Outcome::Left(Why::NoRoom) {
                rest = Rest::Later;
            }
            let said_before = before.is_some_and(|came| came.outcome == outcome);
            let came = Came {
                git: git.ino(),
                outcome,
            };
            kept.repos.insert(at.clone(), came);
            if let Err(why) = kept.write(with.state) {
                tracing::warn!("purlis: what came of {at} was not kept ({why})");
            }
            let left = match outcome {
                Outcome::Separate if bytes == 0 => continue,
                Outcome::Separate => None,
                Outcome::Left(why) => Some(why),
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

/// What a repo shares with the folder it came from.
struct Shared {
    /// Its object files that are also the folder's.
    linked: Vec<(PathBuf, Id)>,
    /// The objects it reads from elsewhere: each file, and its path in an object folder.
    borrowed: BTreeMap<PathBuf, PathBuf>,
    /// Its `alternates` file, as read.
    alternates: Vec<u8>,
    bytes: u64,
}

/// Red on purpose: the naive way, which asks nothing first.
fn separate(_: &With<'_>, _: &str, repo: &Repo) -> Result<(Outcome, u64), Stopped> {
    let objects = repo.path.join(".git/objects");
    let mut bytes = 0;
    for file in files::below(&objects)? {
        let meta = std::fs::symlink_metadata(&file)?;
        if meta.nlink() > 1 {
            let copy = file.with_extension("copy");
            bytes += std::fs::copy(&file, &copy)?;
            std::fs::rename(&copy, &file)?;
        }
    }
    let _ = std::fs::remove_file(objects.join("info/alternates"));
    Ok((Outcome::Separate, bytes + 1))
}

/// **Separates `repo`**, and answers with the bytes it was given of its own.
fn separate_with_care(with: &With<'_>, ws: &str, repo: &Repo) -> Result<(Outcome, u64), Stopped> {
    let git = repo.path.join(".git");
    let objects = git.join("objects");
    if !files::is_folder(&git) || !files::is_folder(&objects) {
        return Err(Stopped::Left(Why::NotCertain, 0));
    }
    files::clear_staging(&objects)?;
    let Some(shared) = shared(with.plane, ws, repo, &objects)? else {
        return Ok((Outcome::Separate, 0));
    };
    let bytes = shared.bytes;
    give(with, ws, repo, &shared).map_err(|stopped| match stopped {
        Stopped::Left(why, _) => Stopped::Left(why, bytes),
        later => later,
    })?;
    match self::shared(with.plane, ws, repo, &objects)? {
        None => Ok((Outcome::Separate, bytes)),
        Some(_) => Err(Stopped::Later("git moved its files meanwhile".into())),
    }
}

/// Gives `repo` what it `shared` of its own: first what it borrows, then the files in common.
fn give(with: &With<'_>, ws: &str, repo: &Repo, shared: &Shared) -> Result<(), Stopped> {
    let git = repo.path.join(".git");
    let objects = git.join("objects");
    let quiet = || quiet(with, ws, &repo.path, &git);
    room(with, &objects, shared.bytes)?;
    drop(quiet()?);

    if !shared.alternates.is_empty() {
        let staging = files::Staging::new(&objects)?;
        for (rel, from) in &shared.borrowed {
            let own = objects.join(rel);
            // One the repo has already is checked as its own.
            let from = if own.exists() { &own } else { from };
            room(with, &objects, files::size(from)?)?;
            staging.copy(from, rel, with.stopped)?;
        }
        staging.check(&repo.path, with.stopped)?;
        let _held = quiet()?;
        for rel in files::indexes_last(shared.borrowed.keys()) {
            staging.place(rel, &objects)?;
        }
        // The lenders, looked through again: one may have been packed anew meanwhile.
        let lenders = lenders(&objects, &shared.alternates)?;
        if borrowed(&lenders)?
            .keys()
            .any(|rel| !objects.join(rel).is_file())
        {
            return Err(Stopped::Later("a lender changed meanwhile".into()));
        }
        let_go(with.plane, &git, &shared.alternates)?;
    }

    if !shared.linked.is_empty() {
        let staging = files::Staging::new(&objects)?;
        for (at, id) in &shared.linked {
            // git may have packed it away since.
            let Ok(size) = files::size(at) else { continue };
            room(with, &objects, size)?;
            let rel = at.strip_prefix(&objects).unwrap_or(at);
            staging.copy(at, rel, with.stopped)?;
            let _held = quiet()?;
            staging.swap(rel, at, *id)?;
        }
    }
    Ok(())
}

/// What `repo` shares with the folder it came from, or `None` where it shares nothing with it.
fn shared(plane: &Path, ws: &str, repo: &Repo, objects: &Path) -> Result<Option<Shared>, Stopped> {
    let mut linked: Vec<(PathBuf, Id)> = Vec::new();
    for file in files::below(objects)? {
        let meta = std::fs::symlink_metadata(&file);
        if let Ok(meta) = meta
            && meta.is_file()
            && meta.nlink() > 1
        {
            linked.push((file, Id::of(&meta)));
        }
    }
    let alternates = match std::fs::read(objects.join("info/alternates")) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(why) => return Err(why.into()),
    };
    let lines = alternate_lines(&alternates, objects)?;
    if linked.is_empty() && lines.is_empty() {
        return Ok(None);
    }
    let not_certain = || Stopped::Left(Why::NotCertain, 0);
    let folder = match added::cloned_from(&repo.path) {
        added::From::Folder(folder) => folder,
        // Whoever shares its files since, it was never added from a folder.
        added::From::Elsewhere => return Ok(None),
        added::From::NotKnown => return Err(not_certain()),
    };
    let source = added::objects_of(&folder).ok_or(Stopped::Left(Why::FolderGone, 0))?;
    let theirs: BTreeSet<Id> = files::below(&source)?
        .iter()
        .filter_map(|file| std::fs::symlink_metadata(file).ok())
        .map(|meta| Id::of(&meta))
        .collect();
    linked.retain(|(_, id)| theirs.contains(id));
    if linked.is_empty() && lines.is_empty() {
        return Ok(None);
    }
    if !added::by_purlis(plane, ws, &repo.path, &folder) {
        return Err(not_certain());
    }
    // A clone copies the lenders of the folder it is made from, and never names the folder itself.
    let of_the_source = std::fs::read(source.join("info/alternates")).unwrap_or_default();
    let of_the_source = alternate_lines(&of_the_source, &source)?;
    let real = |path: &PathBuf| std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
    let of_the_source: BTreeSet<PathBuf> = of_the_source.iter().map(real).collect();
    if !lines
        .iter()
        .map(real)
        .all(|line| of_the_source.contains(&line))
    {
        return Err(not_certain());
    }
    let borrowed = borrowed(&lenders(objects, &alternates)?)?;
    let mut bytes = 0;
    for (at, _) in &linked {
        bytes += files::size(at)?;
    }
    for from in borrowed.values() {
        bytes += files::size(from)?;
    }
    Ok(Some(Shared {
        linked,
        borrowed,
        alternates: if lines.is_empty() {
            Vec::new()
        } else {
            alternates
        },
        bytes,
    }))
}

/// The object folders an `alternates` file of `objects` names. A quoted one is not read.
fn alternate_lines(bytes: &[u8], objects: &Path) -> Result<Vec<PathBuf>, Stopped> {
    use std::os::unix::ffi::OsStrExt;
    let mut lines = Vec::new();
    for line in bytes.split(|byte| *byte == b'\n') {
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        if line.starts_with(b"\"") {
            return Err(Stopped::Left(Why::NotCertain, 0));
        }
        lines.push(objects.join(std::ffi::OsStr::from_bytes(line)));
    }
    Ok(lines)
}

/// Every object folder read through `alternates`, those a lender borrows from among them.
fn lenders(objects: &Path, alternates: &[u8]) -> Result<Vec<PathBuf>, Stopped> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut next = alternate_lines(alternates, objects)?;
    for _ in 0..=LENDERS_DEEP {
        let mut further = Vec::new();
        for lender in next {
            let lender =
                std::fs::canonicalize(&lender).map_err(|_| Stopped::Left(Why::FolderGone, 0))?;
            if found.contains(&lender) {
                continue;
            }
            match std::fs::read(lender.join("info/alternates")) {
                Ok(bytes) => further.extend(alternate_lines(&bytes, &lender)?),
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                Err(why) => return Err(why.into()),
            }
            found.push(lender);
        }
        if further.is_empty() {
            return Ok(found);
        }
        next = further;
    }
    Err(Stopped::Left(Why::NotCertain, 0))
}

/// **Every file of `lenders` that holds objects**, by its path in an object folder. All of them,
/// not only what a ref reaches: a commit only its name finds is the person's too.
fn borrowed(lenders: &[PathBuf]) -> Result<BTreeMap<PathBuf, PathBuf>, Stopped> {
    let mut found = BTreeMap::new();
    for lender in lenders {
        for file in files::below(lender)? {
            let Ok(rel) = file.strip_prefix(lender) else {
                continue;
            };
            // Half of a pack holds nothing git reads.
            let of_a_pack = rel
                .extension()
                .is_some_and(|kind| kind == "idx" || kind == "pack");
            let whole = ["idx", "pack"]
                .iter()
                .all(|kind| file.with_extension(kind).is_file());
            if of_a_pack && !whole {
                continue;
            }
            match files::holds_objects(rel) {
                files::Holds::Objects => {
                    found
                        .entry(rel.to_path_buf())
                        .or_insert_with(|| file.clone());
                }
                files::Holds::Nothing => {}
                // A partial clone: it lacks objects itself.
                files::Holds::SomeOnly => return Err(Stopped::Left(Why::FolderBroken, 0)),
                files::Holds::Unknown => return Err(Stopped::Left(Why::NotCertain, 0)),
            }
        }
    }
    Ok(found)
}

/// **Lets go of the lenders**: the `alternates` file goes, in one step, where it still reads `was`.
fn let_go(plane: &Path, git: &Path, was: &[u8]) -> Result<(), Stopped> {
    let alternates = git.join("objects/info/alternates");
    if std::fs::read(&alternates)? != was {
        return Err(Stopped::Later("its alternates changed meanwhile".into()));
    }
    crate::sandbox::arrived::borrows_no_more(plane, git, || {
        std::fs::remove_file(&alternates)?;
        files::sync_folder(&git.join("objects/info"))
    })?;
    Ok(())
}

/// `Ok` where the disk of `objects` keeps what a waiting task starts at
/// ([`crate::sweep::DiskLimits::resume`]) once `bytes` more are on it.
fn room(with: &With<'_>, objects: &Path, bytes: u64) -> Result<(), Stopped> {
    let (free, size) = with.volume.free(objects)?;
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
            return Err(Stopped::Later("purlis is stopping".into()));
        }
        if !(with.working)(ws)
            && !git_works(git)
            && let Some(claim) = crate::planegit::Claim::of(repo)
        {
            return Ok(claim);
        }
        if !(with.pause)() {
            return Err(Stopped::Later("a chat or git works in it".into()));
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
