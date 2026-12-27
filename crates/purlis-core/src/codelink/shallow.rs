// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A first send is the tip, and the runner holds a shallow history** (#9929, ADR 0078 as
//! amended 2026-12-19).
//!
//! **The desktop's cut.** A send that stands on nothing the runner holds is not bundled from the
//! clone. A repository apart, in the send's scratch folder, is filled from the clone with
//! `git fetch --depth=1` of exactly the refs the send names, and the bundle is that repository's:
//! each tip with its files whole and none of its history. The commits git cut there, its own
//! `shallow` file, go with the send ([`Sent::shallow`]).
//!
//! **A cut beside what is held** (#10411). A runner that holds one branch's tip cut holds none of
//! the history a sibling branch shares with it, so a bundle of the sibling that stands on that
//! history is refused, and a cut of it alone carries every file again. [`Cut::TipsBesideHeld`]
//! cuts the sibling's tip and leaves out the files of the tips the runner holds
//! ([`beside_held`]).
//!
//! **The runner's record.** Before it takes a bundle that names a cut, the runner's host adds
//! each named commit it does not hold yet to the repository's `shallow` file, as git writes it:
//! under git's own lock, `shallow.lock`, made new so it never opens a link, and renamed into
//! place over whatever stood there ([`record`]). Every name is reached from the git folder held
//! open without following a link, and the file as it stood is read under the lock. git then
//! checks the bundle against it as it checks any shallow clone's fetch, and a refused take takes
//! the lines it added out again, and no other (#10490). A good take drops each cut commit whose
//! parents are all held now with all they stand on ([`uncut`]), so a later whole send fills a cut
//! history in. A parent alone is not enough (#10463): git keeps the commits a refused bundle
//! carried, without what they stood on.

use std::path::Path;

use super::{
    Bundled, FETCHES_WITH, Ref, Refused, Sent, an_oid, bundle, git_failed, git_missing,
    holds_commit, holds_with_history, not_allowed, run, text_of,
};
use crate::worktree::git;

/// **The most commits one send may name as cut**: each is a line the runner's host writes into
/// the repository's `shallow` file. A send names one for each tip it carries, a branch and its
/// snapshot. The session protocol's number.
pub use purlis_session_protocol::session::MOST_SHALLOW;

/// The file a repository records its cut commits in, and git's lock of it.
const SHALLOW: &str = "shallow";
const SHALLOW_LOCK: &str = "shallow.lock";

/// **How much history a send carries where it stands on nothing the runner holds.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// The whole history: for a runner before 1.118, which records no cut.
    Whole,
    /// Each tip with its files and none of its history, cut by git at depth 1.
    Tips,
    /// [`Cut::Tips`], less the files of the commits the runner holds, whether or not the send
    /// stands on their history: for a runner that refused a send for history below its own cut.
    TipsBesideHeld,
}

/// [`super::bundle_branch`], cut as `cut` says where it stands on nothing the runner holds.
pub fn bundle_branch_cut(
    repo: &Path,
    tree: Option<(&Path, &[String])>,
    branch: &str,
    have: &[String],
    into: &Path,
    scratch: &Path,
    cut: Cut,
) -> Result<Sent, Refused> {
    super::bundle_branch_as(repo, tree, branch, have, into, scratch, cut)
}

/// [`super::receive`], first recording `shallow`, the commits the send names as cut.
pub fn receive_cut(
    repo: &Path,
    bundle: Option<&Path>,
    refs: &[Ref],
    checkout: Option<&str>,
    shallow: &[String],
) -> Result<Vec<Ref>, Refused> {
    super::receive_as(repo, bundle, refs, checkout, shallow)
}

/// **Bundle `refs` of `repo` into `into`, leaving out what `have` reaches**, and where it reaches
/// nothing `repo` holds and `cut` is [`Cut::Tips`], cut at depth 1 in a repository apart in
/// `scratch`. Answers what was bundled and the commits cut.
pub(super) fn bundle_as(
    repo: &Path,
    refs: &[&str],
    have: &[String],
    into: &Path,
    scratch: &Path,
    cut: Cut,
) -> Result<(Bundled, Vec<String>), Refused> {
    let whole = || Ok((bundle(repo, refs, have, into)?, Vec::new()));
    if cut == Cut::Whole {
        return whole();
    }
    let held: Vec<&str> = have
        .iter()
        .filter(|oid| super::a_held_commit(repo, oid))
        .map(String::as_str)
        .collect();
    match cut {
        _ if held.is_empty() => tips(repo, refs, into, scratch),
        // What this clone cannot be cut from so (one whose own objects are borrowed in a way git
        // does not follow twice) still goes, cut from its tips alone.
        Cut::TipsBesideHeld => beside_held(repo, refs, &held, into, scratch).or_else(|why| {
            tracing::warn!("purlis: the tips are cut with all their files: {why}");
            tips(repo, refs, into, scratch)
        }),
        _ => whole(),
    }
}

/// [`Cut::TipsBesideHeld`]'s bundle: `refs`' tips cut, less every file of the commits `held`.
///
/// Made in a bare repository apart that **borrows the clone's objects** (git's `alternates`), so
/// nothing of a large clone is copied, and whose `shallow` file names each tip and each held
/// commit, so git reads all of them as commits with no parents. A held commit's tree is left out
/// by name beside it: git leaves out the files of a commit it is told of only where what it packs
/// descends from it, and these do not. The bundle then names no prerequisite, and a runner that
/// lacks a held commit's files refuses it as it takes it, with nothing moved.
fn beside_held(
    repo: &Path,
    refs: &[&str],
    held: &[&str],
    into: &Path,
    scratch: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    in_a_repository_apart(scratch, |apart| {
        beside_held_in(repo, apart, refs, held, into)
    })
}

/// `cuts`, in a bare repository made in `scratch` and removed after.
fn in_a_repository_apart<T>(
    scratch: &Path,
    cuts: impl FnOnce(&Path) -> Result<T, Refused>,
) -> Result<T, Refused> {
    let apart = scratch.join("tips.git");
    let _ = std::fs::remove_dir_all(&apart);
    let made = run(scratch, &["init", "--quiet", "--bare", &text_of(&apart)?])?;
    if !made.ok() {
        return Err(git_failed("make a repository to cut the tips in", &made));
    }
    let answer = cuts(&apart);
    let _ = std::fs::remove_dir_all(&apart);
    answer
}

/// [`beside_held`], in the repository made at `apart`.
fn beside_held_in(
    repo: &Path,
    apart: &Path,
    refs: &[&str],
    held: &[&str],
    into: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    let objects = run(
        repo,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
    )?;
    if !objects.ok() {
        return Err(git_failed("find the clone's objects", &objects));
    }
    let kept = |why: std::io::Error| Refused::Git(format!("the tips could not be cut: {why}"));
    let info = apart.join("objects").join("info");
    std::fs::create_dir_all(&info).map_err(kept)?;
    std::fs::write(info.join("alternates"), format!("{}\n", objects.line())).map_err(kept)?;

    let git_dir = format!("--git-dir={}", text_of(apart)?);
    let mut tips: Vec<String> = Vec::new();
    for name in refs {
        let at = run(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{name}^{{commit}}"),
            ],
        )?;
        if !at.ok() {
            return Err(git_failed(&format!("read {name}"), &at));
        }
        let oid = at.line().to_owned();
        let ran = run(apart, &[&git_dir, "update-ref", name, &oid])?;
        if !ran.ok() {
            return Err(git_failed(&format!("name {name} to cut it"), &ran));
        }
        if !tips.contains(&oid) {
            tips.push(oid);
        }
    }
    let cut: Vec<String> = tips
        .into_iter()
        .filter(|oid| !held.contains(&oid.as_str()))
        .collect();
    let ends = held.iter().copied().chain(cut.iter().map(String::as_str));
    std::fs::write(apart.join(SHALLOW), joined(None, ends)).map_err(kept)?;

    let into_text = text_of(into)?;
    let mut args = vec![
        git_dir.clone(),
        "bundle".to_owned(),
        "create".to_owned(),
        "--quiet".to_owned(),
        into_text,
    ];
    args.extend(refs.iter().map(|name| (*name).to_owned()));
    args.push("--not".to_owned());
    for oid in held {
        args.push((*oid).to_owned());
        args.push(format!("{oid}^{{tree}}"));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = git::run_untimed(apart, &args).map_err(git_missing)?;
    if ran.ok() {
        return Ok((Bundled::Wrote, cut));
    }
    if ran.err.contains("empty bundle") {
        let _ = std::fs::remove_file(into);
        return Ok((Bundled::Nothing, Vec::new()));
    }
    Err(git_failed("bundle the tips", &ran))
}

/// [`bundle_as`]'s cut: the repository apart is made, filled, bundled and removed.
fn tips(
    repo: &Path,
    refs: &[&str],
    into: &Path,
    scratch: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    in_a_repository_apart(scratch, |apart| tips_in(repo, apart, refs, into))
}

/// [`tips`], in the repository made at `apart`.
fn tips_in(
    repo: &Path,
    apart: &Path,
    refs: &[&str],
    into: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    // A bare repository is used only where it is named (D-1335-8): never found from where git
    // runs.
    let git_dir = format!("--git-dir={}", text_of(apart)?);
    let mut args: Vec<String> = FETCHES_WITH.iter().map(|s| (*s).to_owned()).collect();
    args.push(git_dir.clone());
    args.extend(
        [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--depth=1",
        ]
        .map(str::to_owned),
    );
    args.push(text_of(repo)?);
    args.extend(refs.iter().map(|name| format!("+{name}:{name}")));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = git::run_network(apart, None, &args).map_err(git_missing)?;
    if !ran.ok() {
        return Err(git_failed("cut the tips to send", &ran));
    }
    let into = text_of(into)?;
    let mut args = vec![
        git_dir.as_str(),
        "bundle",
        "create",
        "--quiet",
        into.as_str(),
    ];
    args.extend_from_slice(refs);
    let ran = git::run_untimed(apart, &args).map_err(git_missing)?;
    if !ran.ok() {
        return Err(git_failed("bundle the tips", &ran));
    }
    // git's own answer of what it cut: the file it wrote in a repository purlis made.
    let cut = std::fs::read_to_string(apart.join(SHALLOW))
        .unwrap_or_default()
        .lines()
        .filter(|oid| an_oid(oid))
        .map(str::to_owned)
        .collect();
    Ok((Bundled::Wrote, cut))
}

/// **Whether `cut` may be recorded**: at most [`MOST_SHALLOW`] commits, each a full name.
pub(super) fn named_well(cut: &[String]) -> Result<(), Refused> {
    if cut.len() > MOST_SHALLOW {
        return Err(not_allowed(format!(
            "the send names {} commits as cut, more than the {MOST_SHALLOW} one send may, so no \
             code was taken",
            cut.len()
        )));
    }
    if let Some(oid) = cut.iter().find(|oid| !an_oid(oid)) {
        return Err(not_allowed(format!(
            "`{oid}` is not a commit's full name, so no code was taken"
        )));
    }
    Ok(())
}

/// What [`record`] changed, to keep or put back once the take has ended.
#[must_use]
pub(super) struct Recorded {
    /// The repository's git folder, held open, where something was recorded.
    dir: Option<GitDir>,
    /// The commits this take added to it.
    added: Vec<String>,
}

/// **Records `cut` in `repo`'s `shallow` file**: each commit `repo` does not hold yet with its
/// parents and all they stand on, after what the file holds. A commit held without them is one a
/// refused bundle left behind, as git keeps what it unpacked (#10411). It is written under
/// `shallow.lock` and renamed into place. Refused where `repo`'s git folder is not a folder of its
/// own, or the lock is held.
pub(super) fn record(repo: &Path, cut: &[String]) -> Result<Recorded, Refused> {
    let nothing = Recorded {
        dir: None,
        added: Vec::new(),
    };
    let mut added: Vec<&str> = cut
        .iter()
        .map(String::as_str)
        .filter(|oid| !joined_in(repo, oid))
        .collect();
    if added.is_empty() {
        return Ok(nothing);
    }
    let dir = GitDir::open(&repo.join(".git")).map_err(|_| {
        not_allowed(
            "the repository's git folder is not a folder of its own, so no shallow history was \
             recorded and no code was taken",
        )
    })?;
    let lock = dir.lock().map_err(not_recorded)?;
    let before = dir.read().map_err(not_recorded)?;
    let there = String::from_utf8_lossy(before.as_deref().unwrap_or_default()).into_owned();
    added.retain(|oid| !there.lines().any(|one| one == *oid));
    if added.is_empty() {
        return Ok(nothing);
    }
    let text = joined(before.as_deref(), added.iter().copied());
    lock.commit(Some(&text)).map_err(not_recorded)?;
    Ok(Recorded {
        dir: Some(dir),
        added: added.into_iter().map(str::to_owned).collect(),
    })
}

impl Recorded {
    /// **The take ended**, `taken` or not: a refused one takes out of the file the lines it
    /// added and no other, as an update beside it may have cut a commit meanwhile (#10490); a
    /// taken one keeps only the cut commits that still stand on something `repo` does not hold.
    pub(super) fn ended(self, repo: &Path, taken: bool) {
        let back = if taken {
            // This take is over and no other of this repository is under way, so a commit that
            // is not there is one no take still brings.
            uncut(&repo.join(".git"), |oid| {
                !holds_commit(repo, oid) || joined_in(repo, oid)
            })
        } else if let Some(dir) = &self.dir {
            drop_lines(dir, &self.added)
        } else {
            Ok(())
        };
        if let Err(why) = back {
            tracing::warn!("purlis: a repository's shallow file was not put back: {why}");
        }
    }
}

/// **Drops from `git_dir`'s `shallow` file each commit that `cuts_nothing` says of** (#9929): one
/// whose parents the repository holds with their history, which git cut but which stands on what
/// came since. One it does not hold may be said of only where no take of the repository can be
/// under way: a take records its cut before it brings the commit ([`record`]). Nothing is written
/// where nothing is dropped, or where there is no file.
pub(super) fn uncut(git_dir: &Path, cuts_nothing: impl Fn(&str) -> bool) -> std::io::Result<()> {
    // Most repositories hold no cut, and take no lock to say so.
    if !std::fs::symlink_metadata(git_dir.join(SHALLOW)).is_ok_and(|found| found.is_file()) {
        return Ok(());
    }
    let dir = GitDir::open(git_dir)?;
    // What a commit stands on may be a long history to read, so it is read before the lock is
    // taken: a fetch in the repository meanwhile would fail on it (#10463).
    let Some(before) = dir.read()? else {
        return Ok(());
    };
    let before = String::from_utf8_lossy(&before);
    let joined_now: Vec<String> = before
        .lines()
        .filter(|oid| !oid.is_empty() && cuts_nothing(oid))
        .map(str::to_owned)
        .collect();
    if joined_now.is_empty() {
        return Ok(());
    }
    drop_lines(&dir, &joined_now)
}

/// Takes the lines `gone` out of `dir`'s `shallow` file as it stands now, read under git's lock
/// of it, and keeps every other. A file left with none is removed.
fn drop_lines(dir: &GitDir, gone: &[String]) -> std::io::Result<()> {
    let lock = dir.lock()?;
    let Some(now) = dir.read()? else {
        return Ok(());
    };
    let now = String::from_utf8_lossy(&now);
    let kept: Vec<&str> = now
        .lines()
        .filter(|oid| !oid.is_empty() && !gone.iter().any(|one| one == oid))
        .collect();
    if kept.is_empty() {
        lock.commit(None)
    } else {
        lock.commit(Some(&joined(None, kept.into_iter())))
    }
}

/// **Drops from the `shallow` file of the clone at `repo` each cut commit whose parents it now
/// holds with their history** (#10067), as a taken send does ([`Recorded::ended`]): a fetch that
/// deepened a base down to a tip's parents joins the tip to it, which git does not do itself where
/// the forge never had the tip. A cut commit that is not there stays recorded: a take may be
/// bringing it now, and would leave its branch's history broken without the line (#10463).
pub(crate) fn uncut_what_is_held(repo: &Path) -> std::io::Result<()> {
    uncut(&repo.join(".git"), |oid| joined_in(repo, oid))
}

/// Whether `oid`, cut in `repo`, stands on what is there: `repo` holds it, and all its parents
/// with all they stand on ([`holds_with_history`]).
fn joined_in(repo: &Path, oid: &str) -> bool {
    if !an_oid(oid) || !holds_commit(repo, oid) {
        return false;
    }
    match run(repo, &["cat-file", "commit", oid]) {
        Ok(ran) if ran.ok() => {
            let parents: Vec<&str> = parents_of(&ran.out).collect();
            holds_with_history(repo, &parents).unwrap_or(false)
        }
        _ => false,
    }
}

/// **The parents a commit's own text names**, as git's object format writes them: a `parent`
/// line each in its header, before the blank line that ends it. Read from the object itself, so
/// a cut that hides them does not.
pub(super) fn parents_of(raw: &str) -> impl Iterator<Item = &str> {
    raw.lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("parent "))
}

/// `before`, ended by a newline where it has text, then each of `oids` on a line.
fn joined<'a>(before: Option<&[u8]>, oids: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut text = before.map(<[u8]>::to_vec).unwrap_or_default();
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    for oid in oids {
        text.extend_from_slice(oid.as_bytes());
        text.push(b'\n');
    }
    text
}

/// **A repository's git folder, held open as a folder of its own** (#9929): opened without
/// following a link, so its `shallow` file and git's lock of it are read, written, renamed and
/// removed in the folder that was opened, and never through a link standing in for either.
#[cfg(unix)]
pub(super) struct GitDir(std::os::fd::OwnedFd);

/// git's lock of a `shallow` file, held: let go of, by removing it, unless it was renamed into
/// place.
#[cfg(unix)]
struct Lock<'a> {
    dir: &'a GitDir,
    file: std::fs::File,
    renamed: bool,
}

#[cfg(unix)]
impl GitDir {
    /// **The `shallow` file as it stands, where it is a file of its own**: opened without
    /// following a link or waiting on a pipe, its kind and links read from the open file itself.
    /// A file with another name too is no file of the repository's. Of what it holds, only the
    /// lines that are a commit's full name are kept, and a file with none is no file.
    fn read(&self) -> std::io::Result<Option<Vec<u8>>> {
        use rustix::fs::{FileType, Mode, OFlags};
        use std::io::Read;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = match rustix::fs::openat(&self.0, SHALLOW, flags, Mode::empty()) {
            Ok(fd) => fd,
            // Nothing there, or a link: either is replaced whole.
            Err(rustix::io::Errno::NOENT | rustix::io::Errno::LOOP) => return Ok(None),
            Err(why) => return Err(why.into()),
        };
        let stat = rustix::fs::fstat(&fd)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || stat.st_nlink > 1 {
            return Ok(None);
        }
        let mut text = Vec::new();
        std::fs::File::from(fd).read_to_end(&mut text)?;
        let text = String::from_utf8_lossy(&text);
        let kept = joined(None, text.lines().filter(|oid| an_oid(oid)));
        // An empty file still says to git that the repository is cut, so none stands for it.
        Ok((!kept.is_empty()).then_some(kept))
    }

    fn open(git_dir: &Path) -> std::io::Result<GitDir> {
        use rustix::fs::{Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        Ok(GitDir(rustix::fs::openat(
            rustix::fs::CWD,
            git_dir,
            flags,
            Mode::empty(),
        )?))
    }

    /// git's lock taken: `shallow.lock` made new here, never opened through a link, readable by
    /// all and written by its owner alone, as git makes it under the usual umask, and never wider
    /// whatever stood there before.
    fn lock(&self) -> std::io::Result<Lock<'_>> {
        use rustix::fs::{Mode, OFlags};
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = rustix::fs::openat(&self.0, SHALLOW_LOCK, flags, Mode::from_raw_mode(0o644))?;
        Ok(Lock {
            dir: self,
            file: std::fs::File::from(fd),
            renamed: false,
        })
    }
}

#[cfg(unix)]
impl Lock<'_> {
    /// **`text` made the `shallow` file**, written to the lock, synced, and renamed over
    /// whatever stood there; for `None`, whatever stood there removed, and never what it names.
    fn commit(mut self, text: Option<&[u8]>) -> std::io::Result<()> {
        use std::io::Write;
        match text {
            Some(text) => {
                (&self.file).write_all(text)?;
                self.file.sync_all()?;
                rustix::fs::renameat(&self.dir.0, SHALLOW_LOCK, &self.dir.0, SHALLOW)?;
                self.renamed = true;
            }
            None => {
                match rustix::fs::unlinkat(&self.dir.0, SHALLOW, rustix::fs::AtFlags::empty()) {
                    Ok(()) | Err(rustix::io::Errno::NOENT) => {}
                    Err(why) => return Err(why.into()),
                }
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
impl Drop for Lock<'_> {
    fn drop(&mut self) {
        if !self.renamed {
            let _ = rustix::fs::unlinkat(&self.dir.0, SHALLOW_LOCK, rustix::fs::AtFlags::empty());
        }
    }
}

/// Where no runner's host runs, no cut is recorded: a git folder is never held open here.
#[cfg(not(unix))]
pub(super) enum GitDir {}

#[cfg(not(unix))]
struct Lock<'a>(&'a GitDir);

#[cfg(not(unix))]
impl GitDir {
    fn read(&self) -> std::io::Result<Option<Vec<u8>>> {
        match *self {}
    }

    fn open(_: &Path) -> std::io::Result<GitDir> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn lock(&self) -> std::io::Result<Lock<'_>> {
        match *self {}
    }
}

#[cfg(not(unix))]
impl Lock<'_> {
    fn commit(self, _: Option<&[u8]>) -> std::io::Result<()> {
        match *self.0 {}
    }
}

fn not_recorded(why: std::io::Error) -> Refused {
    Refused::Git(format!(
        "the repository's shallow history could not be recorded, so no code was taken: {why}"
    ))
}

#[cfg(test)]
mod tests;
