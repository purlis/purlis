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
//! **The runner's record.** Before it takes a bundle that names a cut, the runner's host adds
//! each named commit it does not hold yet to the repository's `shallow` file, as git writes it:
//! under git's own lock, `shallow.lock`, made new so it never opens a link, and renamed into
//! place over whatever stood there ([`record`]). git then checks the bundle against it as it
//! checks any shallow clone's fetch, and a refused take puts the file back as it was.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::{
    Bundled, FETCHES_WITH, Ref, Refused, Sent, an_oid, bundle, git_failed, git_missing,
    holds_commit, not_allowed, run, text_of,
};
use crate::worktree::git;

/// **The most commits one send may name as cut**: each is a line the runner's host writes into
/// the repository's `shallow` file. A send names one for each tip it carries, a branch and its
/// snapshot. The session protocol's number.
pub use purlis_host::protocol::session::MOST_SHALLOW;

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
    let stands_on_nothing = !have.iter().any(|oid| super::a_held_commit(repo, oid));
    if cut == Cut::Tips && stands_on_nothing {
        return tips(repo, refs, into, scratch);
    }
    Ok((bundle(repo, refs, have, into)?, Vec::new()))
}

/// [`bundle_as`]'s cut: the repository apart is made, filled, bundled and removed.
fn tips(
    repo: &Path,
    refs: &[&str],
    into: &Path,
    scratch: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    let apart = scratch.join("tips.git");
    let _ = std::fs::remove_dir_all(&apart);
    let made = run(scratch, &["init", "--quiet", "--bare", &text_of(&apart)?])?;
    if !made.ok() {
        return Err(git_failed("make a repository to cut the tips in", &made));
    }
    let answer = tips_in(repo, &apart, refs, into);
    let _ = std::fs::remove_dir_all(&apart);
    answer
}

/// [`tips`], in the repository made at `apart`.
fn tips_in(
    repo: &Path,
    apart: &Path,
    refs: &[&str],
    into: &Path,
) -> Result<(Bundled, Vec<String>), Refused> {
    let mut args: Vec<String> = FETCHES_WITH.iter().map(|s| (*s).to_owned()).collect();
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
    let mut args = vec!["bundle", "create", "--quiet", into.as_str()];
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
    /// The repository's git folder, where something was recorded.
    git_dir: Option<PathBuf>,
    /// The file as it was, where it was a file.
    before: Option<Vec<u8>>,
    /// The commits added to it.
    added: Vec<String>,
}

/// **Records `cut` in `repo`'s `shallow` file**: each commit `repo` does not hold yet, after what
/// the file holds, written under `shallow.lock` and renamed into place. Refused where `repo`'s
/// git folder is not a folder of its own, or the lock is held.
pub(super) fn record(repo: &Path, cut: &[String]) -> Result<Recorded, Refused> {
    let added: Vec<String> = cut
        .iter()
        .filter(|oid| !holds_commit(repo, oid))
        .cloned()
        .collect();
    if added.is_empty() {
        return Ok(Recorded {
            git_dir: None,
            before: None,
            added,
        });
    }
    let git_dir = repo.join(".git");
    if !std::fs::symlink_metadata(&git_dir).is_ok_and(|found| found.is_dir()) {
        return Err(not_allowed(
            "the repository's git folder is not a folder of its own, so no shallow history was \
             recorded and no code was taken",
        ));
    }
    let file = git_dir.join(SHALLOW);
    let before = match std::fs::symlink_metadata(&file) {
        Ok(found) if found.is_file() => Some(std::fs::read(&file).map_err(not_recorded)?),
        _ => None,
    };
    let mut text = before.clone().unwrap_or_default();
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    for oid in &added {
        text.extend_from_slice(oid.as_bytes());
        text.push(b'\n');
    }
    written(&git_dir, Some(&text)).map_err(not_recorded)?;
    Ok(Recorded {
        git_dir: Some(git_dir),
        before,
        added,
    })
}

impl Recorded {
    /// **The take ended**, `taken` or not: a refused one puts the file back as it was; a taken one
    /// keeps of what was added only the commits `repo` now holds.
    pub(super) fn ended(self, repo: &Path, taken: bool) {
        let Some(git_dir) = &self.git_dir else {
            return;
        };
        let back = if taken {
            if self.added.iter().all(|oid| holds_commit(repo, oid)) {
                return;
            }
            let mut text = self.before.clone().unwrap_or_default();
            if !text.is_empty() && !text.ends_with(b"\n") {
                text.push(b'\n');
            }
            for oid in self.added.iter().filter(|oid| holds_commit(repo, oid)) {
                text.extend_from_slice(oid.as_bytes());
                text.push(b'\n');
            }
            written(git_dir, Some(&text))
        } else {
            written(git_dir, self.before.as_deref())
        };
        if let Err(why) = back {
            tracing::warn!("purlis: a repository's shallow file was not put back: {why}");
        }
    }
}

/// **`git_dir`'s `shallow` file, written as git writes it**: `text` into `shallow.lock`, made new
/// (never through a link), then renamed over whatever stood at `shallow`; or, for `None`, the
/// file removed under the same lock.
fn written(git_dir: &Path, text: Option<&[u8]>) -> std::io::Result<()> {
    let lock = git_dir.join(SHALLOW_LOCK);
    let file = git_dir.join(SHALLOW);
    let mut held = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)?;
    let done = match text {
        Some(text) => held
            .write_all(text)
            .and_then(|()| held.sync_all())
            .and_then(|()| std::fs::rename(&lock, &file)),
        None => match std::fs::remove_file(&file) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        },
    };
    drop(held);
    if text.is_none() || done.is_err() {
        let _ = std::fs::remove_file(&lock);
    }
    done
}

fn not_recorded(why: std::io::Error) -> Refused {
    Refused::Git(format!(
        "the repository's shallow history could not be recorded, so no code was taken: {why}"
    ))
}

#[cfg(test)]
mod tests;
