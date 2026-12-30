// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A save commits a file only as the one name it has on disk** (the plane's save and a
//! repo's, and each commit made as a save makes one): each file is staged from one open
//! descriptor, and each staged path that is not a deletion is looked at again once it is staged.
//! One the readers would not read is not staged, or is taken out of the index again, and is not
//! committed.
//!
//! The readers ([`crate::held`], [`crate::files`]) already refuse a file with a second name, a
//! hard link, since its bytes can be another file's. A save holds itself to the same rule, and
//! to one more: what is staged is the file on disk now, so a file swapped or removed after it
//! was staged is not committed on the strength of bytes nobody looks at again.
//!
//! **Every save stages each file from one open descriptor** ([`stage_named`]): the file is
//! opened without following a link, its descriptor is asked that it is a regular file with one
//! name, and the bytes git stores are read from that descriptor. A file with a second name is
//! never hashed, so its bytes never reach the repository's object store, and the bytes
//! committed are the bytes that were checked, whatever has the name a moment later. The
//! descriptor is asked again just before its bytes are hashed. Nothing else is read by its name
//! either: a link is staged as the bytes it holds, read through its folder held open, a nested
//! repository as the commit its `HEAD` names, and a deletion as its row taken out
//! ([`stage_rows`]). The plane's Continue, a sandboxed chat's brokered commit and a branch
//! folder's `--continue` stage the same way, each file as the bytes it looked at.
//!
//! **Asked before the staging, and again after it.** Before: each file the staging would take
//! is looked at, and one with a second name refuses the save with nothing staged
//! ([`second_names_ahead`]). After: the index is what the commit carries, and it can hold rows
//! staged before the save ran, which a listing of the working tree does not see, and a file can
//! change once it is staged ([`not_as_staged`]). The blob of a row refused then is taken out of
//! the object store again where it is a loose object nothing else reaches ([`refused`]); a
//! packed object, or one a ref, a reflog or an index reaches, is never touched.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::shown;
use crate::worktree::git;

/// Why a staged path is not committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// A regular file with more than one name.
    SecondName,
    /// The file on disk is not the one that was staged: written, swapped or touched since.
    Changed,
    /// No file on disk by that name any more.
    Gone,
    /// Git is told not to look at the file on disk (`skip-worktree` or `assume-unchanged`), so
    /// whether it is what was staged cannot be asked.
    NotLooked,
}

impl Why {
    /// The clause after the path, in the command line's words.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Why::SecondName => "has a second name (a hard link), so purlis does not save it",
            Why::Changed => "changed on disk after it was staged, so purlis does not save it",
            Why::Gone => "is no longer on disk as it was staged, so purlis does not save it",
            Why::NotLooked => {
                "is marked for git not to look at it on disk, so purlis cannot tell that what \
                 is staged is this file, and does not save it"
            }
        }
    }
}

/// One staged path a save does not commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) path: String,
    pub(crate) why: Why,
}

/// The NUL-separated paths `args` prints in `root`, or what git said where it could not.
pub(crate) fn listed(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let run = git::run(root, args, git::READ).map_err(|e| e.to_string())?;
    if !run.ok() {
        return Err(super::tail(&run));
    }
    Ok(run
        .out
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// **Each path staged in the repository at `root` that a save does not commit**, and why: a
/// regular file with a second name, one that is no longer on disk or not the file that was
/// staged, and one git is told not to look at on disk. A deletion carries no file, and a
/// folder is a nested repository's commit id, so neither is asked about. `Err` with git's
/// words where git could not say, which a save refuses as it refuses a finding.
pub(crate) fn not_as_staged(root: &Path) -> Result<Vec<Held>, String> {
    let staged = listed(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=d",
        ],
    )?;
    if staged.is_empty() {
        return Ok(Vec::new());
    }
    // Every stat field compared, whatever the repository's config relaxes: a file swapped
    // for another, or moved away and back, keeps no inode or change time of the one staged.
    let changed: HashSet<String> = listed(
        root,
        &[
            "-c",
            "core.checkStat=default",
            "-c",
            "core.trustctime=true",
            "diff-files",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
        ],
    )?
    .into_iter()
    .collect();
    // `ls-files -v` tags a `skip-worktree` row `S` and an `assume-unchanged` row in lower case;
    // `diff-files` reports neither, whatever is on disk.
    let not_looked: HashSet<String> = listed(root, &["ls-files", "-v", "-z"])?
        .into_iter()
        .filter_map(|row| {
            let (tag, path) = row.split_once(' ')?;
            (tag == "S" || tag.chars().all(|c| c.is_ascii_lowercase())).then(|| path.to_owned())
        })
        .collect();
    let mut held = Vec::new();
    for path in staged {
        // Asked of the name itself, never through a link: a link is committed as the link.
        let why = match std::fs::symlink_metadata(root.join(&path)) {
            Err(_) => Some(Why::Gone),
            Ok(found) if found.is_dir() => None,
            Ok(found) if found.is_file() && links(&found) > 1 => Some(Why::SecondName),
            Ok(_) if not_looked.contains(&path) => Some(Why::NotLooked),
            Ok(_) if changed.contains(&path) => Some(Why::Changed),
            Ok(_) => None,
        };
        if let Some(why) = why {
            held.push(Held { path, why });
        }
    }
    Ok(held)
}

/// **Each file a `git add` of `pathspec` (all of the tree where it is empty) would stage that
/// has a second name**, asked before the add: a tracked file that changed and a file git does
/// not track or ignore, each looked at by its own name, never through a link. `Err` with git's
/// words where git could not list them, which a save refuses with nothing staged.
pub(crate) fn second_names_ahead(root: &Path, pathspec: &[&str]) -> Result<Vec<Held>, String> {
    let mut args = vec![
        "ls-files",
        "-z",
        "--modified",
        "--others",
        "--exclude-standard",
        "--deduplicate",
        "--",
    ];
    args.extend_from_slice(pathspec);
    Ok(listed(root, &args)?
        .into_iter()
        .filter(|path| {
            std::fs::symlink_metadata(root.join(path))
                .is_ok_and(|found| found.is_file() && links(&found) > 1)
        })
        .map(|path| Held {
            path,
            why: Why::SecondName,
        })
        .collect())
}

/// [`second_names_ahead`] for `paths` named relative to `root`, each read letter for letter
/// (`:(literal)`), a few at a time so a long list stays well inside what a start holds.
pub(crate) fn second_names_of(root: &Path, paths: &[String]) -> Result<Vec<Held>, String> {
    let mut held = Vec::new();
    for part in paths.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|path| super::literally(path)).collect();
        let specs: Vec<&str> = specs.iter().map(String::as_str).collect();
        held.extend(second_names_ahead(root, &specs)?);
    }
    Ok(held)
}

/// The paths after the `--` of the `git add` arguments `add`: none where there is no `--`,
/// which is all of the tree the add is run in.
pub(crate) fn pathspec_of<'a>(add: &[&'a str]) -> Vec<&'a str> {
    add.iter()
        .position(|arg| *arg == "--")
        .map(|at| add[at + 1..].to_vec())
        .unwrap_or_default()
}

/// How many names the file `found` describes has.
#[cfg(unix)]
fn links(found: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::nlink(found)
}

/// Where the count of a file's names cannot be read, one.
#[cfg(not(unix))]
fn links(_: &std::fs::Metadata) -> u64 {
    1
}

/// The most paths one `git reset` is handed, so a long list stays well inside what a start
/// holds.
const UNSTAGED_AT_ONCE: usize = 256;

/// Takes each of `held` out of the index of the repository at `root` again, as `HEAD` has it,
/// so a later commit made without purlis does not carry it either. Nothing else is touched:
/// the files on disk stay as they are.
fn unstage(root: &Path, held: &[Held]) -> Result<(), String> {
    for part in held.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|one| super::literally(&one.path)).collect();
        let mut args = vec!["reset", "-q", "--"];
        args.extend(specs.iter().map(String::as_str));
        let run = git::run(root, &args, super::WRITE).map_err(|e| e.to_string())?;
        if !run.ok() {
            return Err(super::tail(&run));
        }
    }
    Ok(())
}

/// **Takes each of `paths` out of the index of the repository at `root`, for a save that commits
/// the rest** (ADR 0141): as `HEAD` has it, with the file on disk left as it is, and the blob it
/// was staged as taken out of the object store where nothing else reaches it ([`forget`]). **A blob
/// whose file is not on disk is left there**: it may be the only copy of that text. `Err` with why
/// where any of them may still be staged, and then the save commits nothing.
pub(crate) fn hold_back(root: &Path, paths: &[&str]) -> Result<Unstaged, String> {
    let held: Vec<Held> = paths
        .iter()
        .map(|path| Held {
            path: (*path).to_owned(),
            why: Why::Changed,
        })
        .collect();
    let kind = |path: &str| {
        std::fs::symlink_metadata(root.join(path))
            .ok()
            .map(|found| (found.is_file(), found.file_type().is_symlink()))
    };
    let on_disk = |path: &str| matches!(kind(path), Some((true, _) | (_, true)));
    // A file whose place a link took is not on disk any more, nor a link whose place a file took.
    let (blobs, only_copies): (Vec<_>, Vec<_>) = staged_rows(root, &held)
        .into_iter()
        .partition(|(path, _, link)| kind(path) == Some((!link, *link)));
    let other_than_disk: Vec<String> = differing_from_disk(root, &held)
        .into_iter()
        .filter(|path| on_disk(path))
        .collect();
    unstage(root, &held)?;
    // Asked of the index rather than believed of the reset: what it holds is what is committed.
    let staged: HashSet<String> = listed(
        root,
        &["diff", "--cached", "--name-only", "-z", "--no-renames"],
    )?
    .into_iter()
    .collect();
    if let Some(still) = paths.iter().find(|path| staged.contains(**path)) {
        return Err(format!(
            "{} is still staged",
            shown::readable(still, shown::DISPLAY_LIMIT)
        ));
    }
    let mut blobs: Vec<String> = blobs.into_iter().map(|(_, sha, _)| sha).collect();
    blobs.retain(|sha| !only_copies.iter().any(|(_, kept, _)| kept == sha));
    forget(root, &blobs);
    Ok(Unstaged {
        only_copies: only_copies
            .into_iter()
            .map(|(path, sha, _)| (path, sha))
            .collect(),
        other_than_disk,
    })
}

/// What [`hold_back`] took out of the index that is not what is on disk, for the save to say.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Unstaged {
    /// Each path with no file on disk, and the object that holds what was staged for it.
    pub(crate) only_copies: Vec<(String, String)>,
    /// Each path whose file on disk is another version than the one that was staged.
    pub(crate) other_than_disk: Vec<String>,
}

/// Those of `held` whose staged version is not what is on disk; none where git could not say.
fn differing_from_disk(root: &Path, held: &[Held]) -> Vec<String> {
    let mut out = Vec::new();
    for part in held.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|one| super::literally(&one.path)).collect();
        let mut args = vec!["diff", "--name-only", "-z", "--no-renames", "--"];
        args.extend(specs.iter().map(String::as_str));
        out.extend(listed(root, &args).unwrap_or_default());
    }
    out
}

/// What a save says where it holds paths back ([`refused`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// One line for each path, or for why none could be asked about.
    pub(crate) named: Vec<String>,
    /// What became of them.
    pub(crate) then: String,
}

/// How a refusal puts back the rows it holds back ([`refused_into`]).
#[derive(Debug, Clone, Copy)]
pub(crate) enum PutBack<'a> {
    /// As `HEAD` has them (`git reset`): a save's or a commit's.
    AsHead,
    /// As the conflict git left them in, from the index's own record of it (`update-index
    /// --unresolve`): a stopped rebase's resolved files, where `HEAD` is not what the paused
    /// commit would carry. It carries every file that was staged, all put back where git could
    /// not say which are held.
    Conflicted(&'a [String]),
    /// As the index had them before they were staged, each row as [`index_rows`] read it then:
    /// a stopped merge's or rebase's other files, where `HEAD` may not have the file at all
    /// (one the base added), so putting it back as `HEAD` has it would untrack it. A path with
    /// no row then has none again.
    AsBefore(&'a [String]),
}

/// **The index's rows of `paths` in the repository at `root`, as `ls-files -s` writes them**
/// (`<mode> <object> <stage>\t<path>`), each path read letter for letter: what
/// [`PutBack::AsBefore`] puts back.
pub(crate) fn index_rows(root: &Path, paths: &[String]) -> Result<Vec<String>, String> {
    let mut rows = Vec::new();
    for part in paths.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|path| super::literally(path)).collect();
        let mut args = vec!["ls-files", "-s", "-z", "--"];
        args.extend(specs.iter().map(String::as_str));
        rows.extend(listed(root, &args)?);
    }
    Ok(rows)
}

/// The path of an `ls-files -s` row.
fn row_path(row: &str) -> Option<&str> {
    row.split_once('\t').map(|(_, path)| path)
}

/// Puts each of `held` back in the index of the repository at `root` as `rows` had it, in one
/// index write: a path with no row in `rows` is taken out. Every path is taken out first, all
/// its stages, so a saved row at stage 1 to 3 never lands beside the stage-0 entry staging
/// left, which `git fsck` calls broken and `merge --abort` cannot undo.
fn restore_rows(root: &Path, held: &[Held], rows: &[String]) -> Result<(), String> {
    let mut ours: Vec<&str> = held.iter().map(|one| one.path.as_str()).collect();
    ours.sort_unstable();
    ours.dedup();
    if ours.is_empty() {
        return Ok(());
    }
    let none = no_object(root, None)?;
    let mut lines = Vec::new();
    for path in &ours {
        lines.extend_from_slice(format!("0 {none}\t{path}\0").as_bytes());
    }
    for row in rows {
        if row_path(row).is_some_and(|path| ours.binary_search(&path).is_ok()) {
            lines.extend_from_slice(row.as_bytes());
            lines.push(0);
        }
    }
    written(git::run_with_input(
        root,
        &["update-index", "-z", "--index-info"],
        lines,
        super::WRITE,
    ))
}

/// **What a save of the repository at `root` says where [`not_as_staged`] answered `found`**,
/// or `None` where it holds nothing back. Each path held back is taken out of the index again
/// first ([`unstage`]); where that fails, it is said.
pub(crate) fn refused(root: &Path, found: &Result<Vec<Held>, String>) -> Option<Refusal> {
    refused_into(root, found, PutBack::AsHead)
}

/// **`found` split into the rows a save takes out before its secret guard reads any blob, and
/// the rest.** A row with a second name, or one changed since it was staged, holds bytes nobody
/// checked as this file's, and a row that is gone has no file left to stand for: each is named
/// from the row alone, and its blob leaves the object store first. A row git is told not to
/// look at holds what was staged under its own name: the guard reads it and names what it
/// finds, and the row is taken out after it ([`refused`] of the second). Where git could not
/// say, that is the first, and the second is empty.
pub(crate) fn split_for_guard(
    found: Result<Vec<Held>, String>,
) -> (Result<Vec<Held>, String>, Vec<Held>) {
    match found {
        Ok(held) => {
            let (first, after): (Vec<Held>, Vec<Held>) = held
                .into_iter()
                .partition(|one| !matches!(one.why, Why::NotLooked));
            (Ok(first), after)
        }
        Err(said) => (Err(said), Vec::new()),
    }
}

impl Refusal {
    /// `first` and `then` said as one refusal: every path, then what became of them.
    pub(crate) fn joined(first: Option<Refusal>, then: Option<Refusal>) -> Option<Refusal> {
        match (first, then) {
            (Some(mut first), Some(then)) => {
                first.named.extend(then.named);
                if first.then != then.then {
                    first.then = format!("{} {}", first.then, then.then);
                }
                Some(first)
            }
            (first, then) => first.or(then),
        }
    }
}

/// [`refused`], each path held back put back as `back` says.
pub(crate) fn refused_into(
    root: &Path,
    found: &Result<Vec<Held>, String>,
    back: PutBack<'_>,
) -> Option<Refusal> {
    let held = match found {
        Ok(held) if held.is_empty() => return None,
        Ok(held) => held,
        Err(said) => {
            let then = match back {
                // Nothing was taken out of the index, so no blob is left unstaged by this.
                PutBack::AsHead => "Nothing was committed.".to_owned(),
                // Every file staged is put back in conflict, and the blob each was staged as
                // taken out of the object store where nothing else reaches it, as below.
                PutBack::Conflicted(staged) => {
                    let all: Vec<Held> = staged
                        .iter()
                        .map(|path| Held {
                            path: path.clone(),
                            why: Why::Changed,
                        })
                        .collect();
                    put_back_and_forget(root, &all, back)
                }
                // Every file staged goes back as the index had it before, as below.
                PutBack::AsBefore(rows) => {
                    let all: Vec<Held> = rows
                        .iter()
                        .filter_map(|row| row_path(row))
                        .map(|path| Held {
                            path: path.to_owned(),
                            why: Why::Changed,
                        })
                        .collect();
                    put_back_and_forget(root, &all, back)
                }
            };
            return Some(Refusal {
                named: vec![format!(
                    "purlis could not tell whether what is staged is the file on disk: {said}"
                )],
                then,
            });
        }
    };
    Some(Refusal {
        named: named(held),
        then: put_back_and_forget(root, held, back),
    })
}

/// [`put_back`], and where every one of `held` went back, the blob each was staged as taken out
/// of the object store where nothing else reaches it ([`forget`]): what became of them, in a
/// sentence.
fn put_back_and_forget(root: &Path, held: &[Held], back: PutBack<'_>) -> String {
    // Asked before the index forgets them: once unstaged, nothing says which blob each was.
    let blobs = staged_blobs(root, held);
    let (back_all, then) = put_back(root, held, back);
    if back_all {
        forget(root, &blobs);
    }
    then
}

/// Puts each of `held` back in the index of the repository at `root` as `back` says: whether
/// they all went back, and what became of them in a sentence.
fn put_back(root: &Path, held: &[Held], back: PutBack<'_>) -> (bool, String) {
    let then = match (back, unstage_as(root, held, back)) {
        (PutBack::AsHead, Ok(())) => {
            return (
                true,
                "Nothing was committed, and those files are no longer staged.".to_owned(),
            );
        }
        (PutBack::Conflicted(_), Ok(())) => {
            return (
                true,
                "Nothing was committed, and those files are marked as conflicted again.".to_owned(),
            );
        }
        (PutBack::AsBefore(_), Ok(())) => {
            return (
                true,
                "Nothing was committed, and those files are staged as they were before.".to_owned(),
            );
        }
        (PutBack::AsHead, Err(said)) => format!(
            "Nothing was committed, and git could not take those files out of the index again \
             ({said}). Unstage them with `git reset -- <path>` before committing."
        ),
        (PutBack::Conflicted(_), Err(said)) => format!(
            "Nothing was committed, and git could not mark those files as conflicted again \
             ({said}). Finish or abort the rebase from your own terminal."
        ),
        (PutBack::AsBefore(_), Err(said)) => format!(
            "Nothing was committed, and git could not stage those files as they were before \
             ({said}). Finish or abort the rebase or merge from your own terminal."
        ),
    };
    (false, then)
}

/// [`unstage`], or for a stopped rebase's resolved files their conflict restored, or each row
/// as the index had it before ([`PutBack::AsBefore`]).
fn unstage_as(root: &Path, held: &[Held], back: PutBack<'_>) -> Result<(), String> {
    match back {
        PutBack::AsHead => unstage(root, held),
        PutBack::AsBefore(rows) => restore_rows(root, held, rows),
        // `update-index` takes paths, not pathspecs: each is the file of that name.
        PutBack::Conflicted(_) => {
            for part in held.chunks(UNSTAGED_AT_ONCE) {
                let mut args = vec!["update-index", "--unresolve", "--"];
                args.extend(part.iter().map(|one| one.path.as_str()));
                run_ok(root, &args)?;
            }
            Ok(())
        }
    }
}

impl Refusal {
    /// The refusal in one sentence, for an answer that is one: each path, then what became of
    /// them.
    pub(crate) fn sentence(&self) -> String {
        format!("{}. {}", self.named.join("; "), self.then)
    }
}

/// One line for each of `held`: its path, and why it is not saved.
fn named(held: &[Held]) -> Vec<String> {
    held.iter()
        .map(|one| {
            format!(
                "{} {}",
                shown::readable(&one.path, shown::DISPLAY_LIMIT),
                one.why.words()
            )
        })
        .collect()
}

/// What a save says where [`second_names_ahead`] answered `found` before anything was staged,
/// or `None` where it found nothing.
pub(crate) fn refused_ahead(found: &Result<Vec<Held>, String>) -> Option<Refusal> {
    let named = match found {
        Ok(held) if held.is_empty() => return None,
        Ok(held) => named(held),
        Err(said) => vec![format!(
            "purlis could not tell whether each file to be saved has one name on disk: {said}"
        )],
    };
    Some(Refusal {
        named,
        then: "Nothing was staged or committed.".into(),
    })
}

/// **Stages `pathspec` (all of the tree where it is empty) in the repository at `root` as a
/// save does, for a commit made outside a save** (a publish, a new project's first commit, a
/// doctor fix): [`second_names_ahead`] before anything is staged, then each file staged from one
/// open descriptor ([`stage_named`]), then [`not_as_staged`] of the whole index, with what
/// [`refused`] takes back. `Err` with `failed_as`, a colon and git's words where git could not
/// stage them, or with `refused_as`, a colon, then each path's line and what became of them;
/// nothing is committed either way.
pub(crate) fn add_checked(
    root: &Path,
    pathspec: &[&str],
    refused_as: &str,
    failed_as: &str,
) -> Result<(), String> {
    let refusal = match refused_ahead(&second_names_ahead(root, pathspec)) {
        Some(refusal) => refusal,
        None => {
            #[cfg(test)]
            super::tests::before_the_add(root);
            let held = stage_named(root, pathspec, |_| false, |_| None)
                .map_err(|said| format!("{failed_as}: {said}"))?;
            #[cfg(test)]
            super::tests::after_the_add(root);
            match refused(root, &Ok(held)).or_else(|| refused(root, &not_as_staged(root))) {
                Some(refusal) => refusal,
                None => return Ok(()),
            }
        }
    };
    Err(format!(
        "{refused_as}: {}. {}",
        refusal.named.join("; "),
        refusal.then
    ))
}

/// The blob each of `held` is staged as, from the index: a nested repository's commit (mode
/// `160000`) is not an object of this repository's, and is left out. None where git could not
/// say, and then nothing is taken out of the object store.
fn staged_blobs(root: &Path, held: &[Held]) -> Vec<String> {
    let mut blobs: Vec<String> = staged_rows(root, held)
        .into_iter()
        .map(|(_, sha, _)| sha)
        .collect();
    blobs.sort();
    blobs.dedup();
    blobs
}

/// [`staged_blobs`], each with its path, and whether it is a link's.
fn staged_rows(root: &Path, held: &[Held]) -> Vec<(String, String, bool)> {
    let mut rows_of = Vec::new();
    for part in held.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|one| super::literally(&one.path)).collect();
        let mut args = vec!["ls-files", "-s", "-z", "--"];
        args.extend(specs.iter().map(String::as_str));
        let Ok(rows) = listed(root, &args) else {
            return Vec::new();
        };
        rows_of.extend(rows.iter().filter_map(|row| {
            let (meta, path) = row.split_once('\t')?;
            let mut fields = meta.split(' ');
            let mode = fields.next()?;
            let sha = fields.next()?;
            (mode != "160000" && object_id(sha))
                .then(|| (path.to_owned(), sha.to_owned(), mode == "120000"))
        }));
    }
    rows_of
}

/// Whether `sha` is spelled as an object id: forty or sixty-four lower-case hex digits.
fn object_id(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **Takes each of `blobs` out of the object store of the repository at `root` where it is a
/// loose object nothing reaches**: no ref, no reflog and no index of any of the repository's
/// work trees. A packed object, or one anything reaches, stays; where git cannot say what is
/// reached, every one stays.
pub(super) fn forget(root: &Path, blobs: &[String]) {
    let Some(objects) = objects_dir(root) else {
        return;
    };
    let mut unreached: HashSet<&str> = blobs
        .iter()
        .map(String::as_str)
        .filter(|sha| loose_at(&objects, sha))
        .collect();
    if unreached.is_empty() {
        return;
    }
    let reached = git::run(
        root,
        &[
            "rev-list",
            "--objects",
            "--all",
            "--reflog",
            "--indexed-objects",
        ],
        super::WRITE,
    );
    let Some(reached) = reached.ok().filter(git::Run::ok) else {
        return;
    };
    for line in reached.out.lines() {
        unreached.remove(line.split(' ').next().unwrap_or_default());
        if unreached.is_empty() {
            return;
        }
    }
    for sha in unreached {
        remove_loose(&objects, sha);
    }
}

/// The repository's object store, as git names it for the tree at `root`.
fn objects_dir(root: &Path) -> Option<std::path::PathBuf> {
    let run = git::run(root, &["rev-parse", "--git-path", "objects"], git::READ).ok()?;
    let named = run.line().trim();
    (run.ok() && !named.is_empty()).then(|| root.join(named))
}

/// Whether `sha` is a loose object in `objects`: a regular file at `objects/xx/<rest>`, each
/// looked at by its own name, never through a link.
fn loose_at(objects: &Path, sha: &str) -> bool {
    if !object_id(sha) {
        return false;
    }
    let (fan, rest) = sha.split_at(2);
    let dir = objects.join(fan);
    std::fs::symlink_metadata(&dir).is_ok_and(|found| found.is_dir())
        && std::fs::symlink_metadata(dir.join(rest)).is_ok_and(|found| found.is_file())
}

/// Unlinks the loose object `sha` from `objects`, through the folder it is in held open without
/// following a link, and only where it is a regular file there.
#[cfg(unix)]
fn remove_loose(objects: &Path, sha: &str) {
    let (fan, rest) = sha.split_at(2);
    let Ok(Some(dir)) = crate::held::Store::project(objects)
        .map_err(|_| ())
        .and_then(|store| store.sub(fan, false).map_err(|_| ()))
    else {
        return;
    };
    let plain = dir.entry(rest).is_ok_and(|entry| {
        entry.is_some_and(|entry| entry.kind == rustix::fs::FileType::RegularFile)
    });
    if plain {
        let _ = dir.remove(rest);
    }
}

/// Where a folder cannot be held open, nothing is removed.
#[cfg(not(unix))]
fn remove_loose(_: &Path, _: &str) {}

/// What a path a save stages is, asked of the folders it is in held open one at a time and,
/// for a file, of its one open descriptor ([`opened`]).
pub(crate) enum OnDisk {
    /// A regular file with one name, open to read, and whether its owner may run it.
    File(std::fs::File, bool),
    /// A regular file with more than one name.
    SecondName,
    /// A symbolic link, and the bytes it holds: where it points, never what is there.
    Link(Vec<u8>),
    /// A folder, and whether it holds a `.git` (a nested repository).
    Folder { nested: bool },
    /// Nothing by that name.
    Gone,
    /// Reached only through a link, or through something that is not a folder.
    Beyond,
    /// A pipe, a socket or a device: git stages none of them, and refuses one it is asked to.
    Odd,
    /// What the file system said where it would not open the path.
    Unread(String),
    /// Not looked at here, where a folder cannot be held open: staged by `git add`.
    #[cfg_attr(unix, allow(dead_code))]
    ByGit,
}

/// What `path` (relative to `root`) is, opened one folder at a time and never through a link.
#[cfg(unix)]
pub(crate) fn opened(root: &Path, path: &str) -> OnDisk {
    use rustix::fs::FileType;
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let Some((name, folders)) = parts.split_last() else {
        return OnDisk::Beyond;
    };
    let mut dir = match crate::held::Store::project(root) {
        Ok(dir) => dir,
        Err(why) => return OnDisk::Unread(why.to_string()),
    };
    for folder in folders {
        // Looked at first, so a link or a file on the way is told apart from a folder the
        // file system would not open (no descriptor left, no permission).
        match dir.entry(folder) {
            Ok(None) => return OnDisk::Gone,
            Ok(Some(entry)) if entry.kind != FileType::Directory => return OnDisk::Beyond,
            Ok(Some(_)) => {}
            Err(why) => return OnDisk::Unread(why),
        }
        dir = match dir.sub(folder, false) {
            Ok(Some(below)) => below,
            Ok(None) => return OnDisk::Gone,
            Err(why) => return OnDisk::Unread(why.to_string()),
        };
    }
    match dir.open_checked(name) {
        Ok(None) | Err(rustix::io::Errno::NOENT) => OnDisk::Gone,
        Ok(Some((file, entry))) => match entry.kind {
            FileType::RegularFile if entry.links > 1 => OnDisk::SecondName,
            FileType::RegularFile => {
                OnDisk::File(file, entry.mode.contains(rustix::fs::Mode::XUSR))
            }
            FileType::Directory => OnDisk::Folder {
                nested: matches!(
                    dir.sub(name, false),
                    Ok(Some(below)) if below.entry(".git").is_ok_and(|git| git.is_some_and(
                        |git| matches!(git.kind, FileType::Directory | FileType::RegularFile)
                    ))
                ),
            },
            _ => OnDisk::Odd,
        },
        // Opened without following a link, a link answers that it is one.
        Err(rustix::io::Errno::LOOP | rustix::io::Errno::MLINK) => match dir.read_link(name) {
            Ok(target) => OnDisk::Link(target),
            Err(why) => OnDisk::Unread(why.to_string()),
        },
        // A socket opens to nothing.
        Err(rustix::io::Errno::NXIO) => OnDisk::Odd,
        Err(why) => OnDisk::Unread(why.to_string()),
    }
}

/// Where a folder cannot be held open, each path is staged by `git add`.
#[cfg(not(unix))]
pub(crate) fn opened(_: &Path, _: &str) -> OnDisk {
    OnDisk::ByGit
}

/// One path to stage, and what it is staged from.
pub(crate) struct Row {
    pub(crate) path: String,
    pub(crate) from: Source,
}

/// What a [`Row`] is staged from. Nothing is read again by its name.
pub(crate) enum Source {
    /// A regular file, from its open descriptor: its bytes as the descriptor reads them, or
    /// `checked`, the bytes already read from it and looked at, which are then what is staged.
    /// Whether its owner may run it.
    File {
        file: std::fs::File,
        runs: bool,
        checked: Option<Vec<u8>>,
    },
    /// A symbolic link, staged as the bytes it holds.
    Link(Vec<u8>),
    /// A nested repository, staged as the commit its `HEAD` names.
    Nested,
    /// A deletion.
    Gone,
    /// Staged by `git add`, where a folder cannot be held open, or a link where the repository
    /// does not keep links as links (`core.symlinks=false`).
    ByGit,
}

impl Row {
    /// The row `found` at `path` is staged as, or `Err` with the words for one that cannot be
    /// staged as it is: a pipe, a socket or a device, refused in git's words, or one the file
    /// system would not open. A file with a second name is not a row: the caller holds it
    /// back.
    pub(crate) fn of(path: String, found: OnDisk) -> Result<Row, String> {
        let from = match found {
            OnDisk::File(file, runs) => Source::File {
                file,
                runs,
                checked: None,
            },
            OnDisk::Link(target) => Source::Link(target),
            OnDisk::Folder { nested: true } => Source::Nested,
            // A tracked file that is now a plain folder: the file's row goes, and what the
            // folder holds is listed on its own. A tracked file now reached only through a
            // link is gone too, as git reads it.
            OnDisk::Folder { nested: false } | OnDisk::Gone | OnDisk::Beyond => Source::Gone,
            OnDisk::Odd => {
                return Err(format!(
                    "{path}: can only add regular files, symbolic links or git-directories"
                ));
            }
            OnDisk::ByGit => Source::ByGit,
            OnDisk::SecondName => {
                return Err(format!("{path} {}", Why::SecondName.words()));
            }
            OnDisk::Unread(why) => return Err(format!("{path} cannot be read: {why}")),
        };
        Ok(Row { path, from })
    }
}

/// Which paths [`to_stage`] lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listing {
    /// What `git add -A` stages: tracked paths changed or removed, and untracked ones git does
    /// not ignore.
    All,
    /// What `git add --update` stages: tracked paths changed or removed.
    Tracked,
}

/// **Each path a `git add` of the pathspecs `specs` (all of the tree where there are none)
/// would stage in the repository at `root`.** `Err` with git's words where git could not list
/// them.
pub(crate) fn to_stage(
    root: &Path,
    specs: &[&str],
    listing: Listing,
) -> Result<Vec<String>, String> {
    let mut args = vec!["ls-files", "-z", "--modified", "--deleted"];
    if listing == Listing::All {
        args.extend(["--others", "--exclude-standard"]);
    }
    args.extend(["--deduplicate", "--"]);
    args.extend_from_slice(specs);
    Ok(listed(root, &args)?
        .into_iter()
        // `--others` names a nested repository as its folder, with a `/` after it.
        .map(|path| path.trim_end_matches('/').to_owned())
        .collect())
}

/// What a staging does with one path, once it has looked at it ([`stage_listed`]).
pub(crate) enum Take {
    /// Stage it as this row.
    Row(Row),
    /// Hold it back, unstaged.
    Held(Held),
    /// Leave it out.
    Out,
}

/// How many files a staging holds open at once: a large tree is looked at and staged a part
/// at a time, so no staging runs out of descriptors.
pub(crate) const OPEN_AT_ONCE: usize = 256;

/// **Stages `paths` in the repository at `root` a part at a time**: each looked at
/// ([`opened`]), handed to `take` with what it is, and the rows it takes staged
/// ([`stage_rows`]) before the next part is opened. What `take` holds back and what
/// [`stage_rows`] finds with a second name as it hashes are answered; the other parts are
/// staged. `Err` with `take`'s words or git's, and then the parts before it stay staged.
pub(crate) fn stage_listed(
    root: &Path,
    paths: Vec<String>,
    mut take: impl FnMut(String, OnDisk) -> Result<Take, String>,
) -> Result<Vec<Held>, String> {
    let mut held = Vec::new();
    for part in paths.chunks(OPEN_AT_ONCE) {
        let mut rows = Vec::new();
        for path in part {
            let found = opened(root, path);
            match take(path.clone(), found)? {
                Take::Row(row) => rows.push(row),
                Take::Held(one) => held.push(one),
                Take::Out => {}
            }
        }
        held.extend(stage_rows(root, rows)?);
    }
    Ok(held)
}

/// **Stages what a `git add -A` of the pathspecs `specs` (all of the tree where there are none)
/// would, each regular file from one open descriptor** ([`stage_listed`]), leaving out each
/// path `kept_out` names, and staging what `instead` gives for a path in place of its file's own
/// bytes. A file found with a second name, as it is looked at or as it is
/// hashed, is not staged, and is answered, for the save to refuse as it refuses one
/// [`not_as_staged`] finds. `Err` with git's words where git could not list or stage them.
pub(crate) fn stage_named(
    root: &Path,
    specs: &[&str],
    kept_out: impl Fn(&str) -> bool,
    instead: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Held>, String> {
    let held = stage_listed(root, to_stage(root, specs, Listing::All)?, |path, found| {
        Ok(match found {
            _ if kept_out(&path) => Take::Out,
            OnDisk::SecondName => Take::Held(Held {
                path,
                why: Why::SecondName,
            }),
            OnDisk::File(file, runs) => {
                let checked = instead(&path);
                Take::Row(Row {
                    path,
                    from: Source::File {
                        file,
                        runs,
                        checked,
                    },
                })
            }
            found => Take::Row(Row::of(path, found)?),
        })
    })?;
    // The index write that adds git's untracked cache, as a save's `git add` did (FD-11,
    // [`git::UNTRACKED_CACHE`]).
    refresh(root, true)?;
    Ok(held)
}

/// **Stages each of `rows` in the repository at `root` with nothing read again by its name**:
/// a file's bytes from its open descriptor (`hash-object --stdin`, filtered as the file at
/// its path would be), a link's from what it holds (unfiltered, mode `120000`), a nested
/// repository as the commit its `HEAD` names (mode `160000`), a deletion as its row taken out.
/// Files and links are hashed on [`HASHERS`] threads at once.
///
/// Each file's descriptor is asked again how many names it has just before its bytes are
/// hashed: one with a second name by then is not hashed, and is answered. Where any is, no
/// row is written, so nothing is staged, and the blobs written for the others leave the
/// object store again where nothing else reaches them. Every row is one index write, staged
/// whole or not at all. `Err` with git's words where git could not stage them, and then
/// nothing is staged either, but for what `git add` staged.
///
/// The rows staged carry no times of the files on disk, which git reads as a change until the
/// index is refreshed ([`refresh`]): the caller refreshes once it is done.
pub(crate) fn stage_rows(root: &Path, rows: Vec<Row>) -> Result<Vec<Held>, String> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let links_as_links = !rows.iter().any(|row| matches!(row.from, Source::Link(_)))
        || git::run(root, &["config", "--type=bool", "core.symlinks"], git::READ)
            .map_or(true, |run| run.line().trim() != "false");
    let file_mode = rows
        .iter()
        .any(|row| matches!(row.from, Source::File { .. }))
        .then(|| file_modes(root))
        .transpose()?
        .flatten();
    let mut hashing = Vec::new();
    let mut gone = Vec::new();
    let mut by_git = Vec::new();
    let mut nested = Vec::new();
    for Row { path, from } in rows {
        match from {
            Source::File {
                file,
                runs,
                checked,
            } => {
                let mode = match &file_mode {
                    None if runs => "100755",
                    None => "100644",
                    Some(staged) if staged.get(&path).is_some_and(|mode| mode == "100755") => {
                        "100755"
                    }
                    Some(_) => "100644",
                };
                hashing.push(Hashing {
                    path,
                    mode,
                    what: Hashed::File(file, checked),
                });
            }
            Source::Link(target) if links_as_links => hashing.push(Hashing {
                path,
                mode: "120000",
                what: Hashed::Link(target),
            }),
            Source::Link(_) | Source::ByGit => by_git.push(path),
            Source::Nested => nested.push(path),
            Source::Gone => gone.push(path),
        }
    }
    #[cfg(test)]
    before_hashing(root);
    let mut rows = Vec::new();
    let mut blobs = Vec::new();
    let mut held = Vec::new();
    let mut failed = None;
    for (path, mode, hashed) in hash_all(root, hashing) {
        match hashed {
            Ok(Some(sha)) => {
                blobs.push(sha.clone());
                rows.push((mode, sha, path));
            }
            Ok(None) => held.push(Held {
                path,
                why: Why::SecondName,
            }),
            Err(said) => failed = failed.or(Some(said)),
        }
    }
    if failed.is_none() && held.is_empty() {
        for path in nested {
            match nested_head(root, &path) {
                Ok(sha) => rows.push(("160000", sha, path)),
                Err(said) => {
                    failed = Some(said);
                    break;
                }
            }
        }
    }
    // Where no row is written, the blobs written for them leave the object store again where
    // nothing else reaches them.
    if let Some(said) = failed {
        forget(root, &blobs);
        return Err(said);
    }
    if !held.is_empty() {
        forget(root, &blobs);
        held.sort_by(|a, b| a.path.cmp(&b.path));
        return Ok(held);
    }
    // One index write for every row, so it is staged whole or not at all. A deletion is a row
    // of mode 0 (`--index-info` takes the path out, every stage of it), and comes first: a
    // file that became a folder leaves its row before what the folder holds is written in.
    if !gone.is_empty() || !rows.is_empty() {
        let none = no_object(root, rows.first().map(|(_, sha, _)| sha.len()))?;
        let mut lines = Vec::new();
        for path in &gone {
            lines.extend_from_slice(format!("0 {none}\t{path}\0").as_bytes());
        }
        for (mode, sha, path) in &rows {
            lines.extend_from_slice(format!("{mode} {sha}\t{path}\0").as_bytes());
        }
        if let Err(said) = written(git::run_with_input(
            root,
            &["update-index", "-z", "--index-info"],
            lines,
            super::WRITE,
        )) {
            forget(root, &blobs);
            return Err(said);
        }
    }
    for part in by_git.chunks(UNSTAGED_AT_ONCE) {
        let specs: Vec<String> = part.iter().map(|path| super::literally(path)).collect();
        let mut args = vec!["add", "-A", "--"];
        args.extend(specs.iter().map(String::as_str));
        run_ok(root, &args)?;
    }
    Ok(held)
}

/// **Records the times of each file on disk in the index of the repository at `root`**, where
/// the file still holds what is staged: a row [`stage_rows`] wrote carries none, which git
/// would read as a change. One that changed since stays a change, which [`not_as_staged`]
/// then refuses. Never with paths: handed one, `update-index` stages that file again from its
/// name. For a save (`save`), the index write also adds git's untracked cache where the
/// person's config leaves it to purlis ([`git::with_untracked_cache`]), as a save's `git add`
/// did. Otherwise rows still in conflict are passed over: a stopped rebase can hold files the
/// person settles later.
pub(crate) fn refresh(root: &Path, save: bool) -> Result<(), String> {
    if save {
        run_ok(
            root,
            &git::with_untracked_cache(root, &["update-index", "-q", "--refresh"]),
        )
    } else {
        run_ok(root, &["update-index", "-q", "--unmerged", "--refresh"])
    }
}

/// The all-zero object id, as long as this repository's ids (`len`, where a row already says),
/// for a row that takes a path out of the index.
fn no_object(root: &Path, len: Option<usize>) -> Result<String, String> {
    let len = match len {
        Some(len) => len,
        None => {
            let run = git::run(root, &["rev-parse", "--show-object-format"], git::READ)
                .map_err(|e| e.to_string())?;
            if !run.ok() {
                return Err(super::tail(&run));
            }
            if run.line().trim() == "sha256" {
                64
            } else {
                40
            }
        }
    };
    Ok("0".repeat(len))
}

/// The mode each path is staged with now, where git does not trust the file system's run bit
/// (`core.fileMode=false`), so a file keeps the mode it has: `None` where git trusts it. For a
/// path in conflict, the mode git itself keeps: the stage merged, else ours (stage 2), else
/// the first stage it has.
fn file_modes(root: &Path) -> Result<Option<HashMap<String, String>>, String> {
    let trusted = git::run(root, &["config", "--type=bool", "core.fileMode"], git::READ)
        .map_or(true, |run| run.line().trim() != "false");
    if trusted {
        return Ok(None);
    }
    let rank = |stage: &str| match stage {
        "0" => 0,
        "2" => 1,
        _ => 2,
    };
    let mut modes: HashMap<String, (String, u8)> = HashMap::new();
    for row in listed(root, &["ls-files", "-s", "-z"])? {
        let Some((meta, path)) = row.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split(' ');
        let (Some(mode), Some(_), Some(stage)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let ranked = rank(stage);
        // `ls-files` lists a path's stages in order, so the first of a rank is the lowest.
        if modes.get(path).is_none_or(|(_, had)| ranked < *had) {
            modes.insert(path.to_owned(), (mode.to_owned(), ranked));
        }
    }
    Ok(Some(
        modes
            .into_iter()
            .map(|(path, (mode, _))| (path, mode))
            .collect(),
    ))
}

/// How many `hash-object` runs [`stage_rows`] has going at once.
pub(crate) const HASHERS: usize = 4;

/// One blob to write, and the row it is for.
struct Hashing {
    path: String,
    mode: &'static str,
    what: Hashed,
}

/// A row's path, its mode, and the blob it was written as: `None` where the file had a second
/// name by then, and `Err` with git's words where git could not write it.
type Blob = (String, &'static str, Result<Option<String>, String>);

/// What a blob is written from.
enum Hashed {
    /// A file's descriptor, and the bytes already read from it where they were.
    File(std::fs::File, Option<Vec<u8>>),
    /// A link's bytes.
    Link(Vec<u8>),
}

/// Each of `hashing` written to the object store of the repository at `root`, on up to
/// [`HASHERS`] threads, each carrying this thread's git isolation: per row its path, its mode
/// and its blob, or `None` where the file had a second name by then, in the order asked.
fn hash_all(root: &Path, hashing: Vec<Hashing>) -> Vec<Blob> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, HASHERS)
        .min(hashing.len().max(1));
    if threads <= 1 {
        return hashing
            .into_iter()
            .map(|one| {
                let sha = hash_one(root, one.what, &one.path);
                (one.path, one.mode, sha)
            })
            .collect();
    }
    let isolation = git::isolation();
    // And what it starts counts where this thread's does (#7892).
    let counting = crate::forklock::counting::carried();
    let count = hashing.len();
    let queue = std::sync::Mutex::new(hashing.into_iter().enumerate());
    let done = std::sync::Mutex::new(Vec::with_capacity(count));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                git::within(isolation.as_ref(), || {
                    counting.within(|| {
                        loop {
                            let next = queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .next();
                            let Some((at, one)) = next else {
                                break;
                            };
                            let sha = hash_one(root, one.what, &one.path);
                            done.lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .push((at, one.path, one.mode, sha));
                        }
                    })
                });
            });
        }
    });
    let mut done = done
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    done.sort_by_key(|(at, ..)| *at);
    done.into_iter()
        .map(|(_, path, mode, sha)| (path, mode, sha))
        .collect()
}

/// The blob `what` is written as for `path`: `None` where it is a file whose descriptor has
/// a second name now, which is then not hashed.
fn hash_one(root: &Path, what: Hashed, path: &str) -> Result<Option<String>, String> {
    let at = format!("--path={path}");
    let hashed = match what {
        Hashed::File(file, checked) => {
            if links(&file.metadata().map_err(|why| format!("{path}: {why}"))?) > 1 {
                return Ok(None);
            }
            match checked {
                Some(bytes) => git::run_with_input(
                    root,
                    &["hash-object", "-w", "--stdin", &at],
                    bytes,
                    super::WRITE,
                ),
                None => git::run_reading(
                    root,
                    &["hash-object", "-w", "--stdin", &at],
                    file,
                    super::WRITE,
                ),
            }
        }
        Hashed::Link(target) => git::run_with_input(
            root,
            &["hash-object", "-w", "--stdin", "--no-filters"],
            target,
            super::WRITE,
        ),
    }
    .map_err(|e| e.to_string())?;
    let sha = String::from_utf8_lossy(&hashed.out).trim().to_owned();
    if hashed.code != Some(0) || !object_id(&sha) {
        return Err(String::from_utf8_lossy(&hashed.err).trim().to_owned());
    }
    Ok(Some(sha))
}

/// The commit the nested repository at `path` (relative to `root`) has checked out, read in
/// this process with no configuration but its own, so no program of its runs. `Err` in git's
/// words where it has none.
fn nested_head(root: &Path, path: &str) -> Result<String, String> {
    let no_commit = || format!("'{path}/' does not have a commit checked out");
    let repo =
        gix::open_opts(root.join(path), gix::open::Options::isolated()).map_err(|_| no_commit())?;
    let head = repo.head_id().map_err(|_| no_commit())?;
    Ok(head.detach().to_string())
}

/// `Ok` where an index write `run` finished, else what git said.
fn written(run: Result<git::RawRun, git::GitUnavailable>) -> Result<(), String> {
    let run = run.map_err(|e| e.to_string())?;
    if run.code == Some(0) {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&run.err).trim().to_owned())
    }
}

/// What a staging says where [`stage_rows`] answered `held`, files that had a second name as
/// they were hashed, so nothing was staged: in the words [`refused_into`] says for `back`,
/// since each file is as it was before, or `None` where it answered none.
pub(crate) fn refused_unstaged(held: &[Held], back: PutBack<'_>) -> Option<Refusal> {
    if held.is_empty() {
        return None;
    }
    Some(Refusal {
        named: named(held),
        then: match back {
            PutBack::AsHead => "Nothing was staged or committed.".to_owned(),
            // The files git named as conflicted are staged by now: only these were not.
            PutBack::AsBefore(_) => {
                "Nothing was committed, and those files were not staged.".to_owned()
            }
            PutBack::Conflicted(_) => {
                "Nothing was committed, and those files are marked as conflicted again.".to_owned()
            }
        },
    })
}

/// Runs `args` in `root`, or what git said where it failed.
fn run_ok(root: &Path, args: &[&str]) -> Result<(), String> {
    let run = git::run(root, args, super::WRITE).map_err(|e| e.to_string())?;
    if run.ok() {
        Ok(())
    } else {
        Err(super::tail(&run))
    }
}

/// The journal's words for a save [`refused`] held back — matched whole, never searched for.
pub const NOT_AS_STAGED: &str = "a staged file that is not the one file on disk";

#[cfg(test)]
thread_local! {
    /// What a test does once a staging has looked at what it stages, before it hashes any of it.
    static BEFORE_HASHING: std::cell::RefCell<Option<super::tests::Then>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs what the test set in [`BEFORE_HASHING`], if it set anything.
#[cfg(test)]
fn before_hashing(root: &Path) {
    BEFORE_HASHING.with(|then| {
        if let Some(then) = then.borrow().as_ref() {
            then(root);
        }
    });
}

/// `run`, with `then` done to the repository once a staging has looked at what it stages and
/// before it hashes any of it: the gap a file could be given a second name or be rewritten in.
#[cfg(test)]
pub(crate) fn before_hashing_doing<T>(
    then: impl Fn(&Path) + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            BEFORE_HASHING.with(|then| then.borrow_mut().take());
        }
    }
    BEFORE_HASHING.with(|held| *held.borrow_mut() = Some(Box::new(then)));
    let _clear = Clear;
    run()
}

#[cfg(test)]
mod tests;
