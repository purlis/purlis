// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether purlis added a repo, and from which folder.**
//!
//! git itself writes the folder in the first line of a clone's reflog, `clone: from <folder>`.
//! `origin` has to name it too: the folder itself, as git wrote it, or the folder's own HTTPS
//! address, where purlis moved it to. That a person did not type that clone is known in one of two
//! ways:
//!
//! - **purlis's own record** of the clones it made ([`crate::sandbox::arrived::app_made`]), which
//!   no chat can write, names this very `.git`. It is kept only once a chat has run in the
//!   project, so the first repo of a project has none.
//! - **All that adding one leaves stands together** ([`marks`]): the workspace and the `.git` were
//!   made within seconds of each other, `origin` was moved from the folder to the folder's own
//!   HTTPS address, and the clone has the token policy. `git clone` does none of these.
//!
//! A repo with neither is not known to be purlis's, and is left alone.

use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::Why;
use super::files::Stopped;
use crate::held::Store;
use crate::held::files::unheld;
use crate::worktree::git;

/// The most between a workspace and the repo it was made for. purlis starts the clone as soon as
/// the workspace's files are written.
const MADE_TOGETHER: Duration = Duration::from_secs(10);

/// The most read of a reflog's first line.
const FIRST_LINE: u64 = 64 * 1024;

/// The most a `commondir` holds: one path.
const COMMONDIR: u64 = 4 * 1024;

/// Where a clone was made from.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum From {
    Folder(PathBuf),
    /// A forge, or any address that is no folder.
    Elsewhere,
    /// Its reflog does not begin with its clone: git drops old lines in time.
    NotKnown,
}

/// Where the clone whose held git folder is `git` was made from, as git wrote it when it cloned.
pub(super) fn cloned_from(git: &Store) -> io::Result<From> {
    let mut first = Vec::new();
    if let Some(logs) = git.sub("logs", false).map_err(unheld)?
        && let Some((log, _)) = logs.open_checked("HEAD")?
    {
        BufReader::new(log.take(FIRST_LINE)).read_until(b'\n', &mut first)?;
    }
    let from = || {
        let first = std::str::from_utf8(&first).ok()?.trim_end_matches('\n');
        let (ids, said) = first.split_once('\t')?;
        let old = ids.split(' ').next()?;
        let begins = !old.is_empty() && old.bytes().all(|byte| byte == b'0');
        let from = said.strip_prefix("clone: from ")?;
        begins.then(|| from.to_owned())
    };
    Ok(match from() {
        Some(from) if Path::new(&from).is_absolute() => From::Folder(from.into()),
        Some(_) => From::Elsewhere,
        None => From::NotKnown,
    })
}

/// The object folder of the repository whose work tree is `folder`, a linked one's among them:
/// `None` where there is none, and why it is left or put off where that is not certain or cannot be
/// read.
pub(super) fn objects_of(folder: &Path) -> Result<Option<PathBuf>, Stopped> {
    let there = |at: io::Result<PathBuf>| match at {
        Ok(at) => Ok(Some(at)),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    };
    let dot_git = folder.join(".git");
    if there(std::fs::symlink_metadata(&dot_git).map(|_| dot_git))?.is_none() {
        return Ok(None);
    }
    let discovered = folder.to_str().map(crate::gitconfig::discover);
    let git = match discovered {
        Some(crate::gitconfig::Discovered::Repository { git_dir, top })
            if Path::new(&top) == folder =>
        {
            PathBuf::from(git_dir)
        }
        _ => return Ok(None),
    };
    let pointer = git.join("commondir");
    let common = match there(std::fs::symlink_metadata(&pointer).map(|_| pointer))? {
        None => git,
        Some(pointer) => {
            let named = common_folder(&pointer).ok_or(Stopped::Left(Why::NotCertain, 0))?;
            git.join(named)
        }
    };
    Ok(there(std::fs::canonicalize(common.join("objects")))?)
}

/// The folder a `commondir` names: `None` where it is no regular file, no text, or longer than any
/// path.
fn common_folder(pointer: &Path) -> Option<String> {
    let bytes = crate::sandbox::arrived::read_regular(pointer, COMMONDIR + 1)?;
    if bytes.len() as u64 > COMMONDIR {
        return None;
    }
    let named = String::from_utf8(bytes).ok()?;
    Some(named.trim_end().to_owned())
}

/// Whether purlis made the clone at `repo`, in workspace `ws`, from `folder`.
pub(super) fn by_purlis(plane: &Path, ws: &str, repo: &Path, folder: &Path) -> bool {
    let origin = git::run(repo, &["config", "--local", "remote.origin.url"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.line().to_owned());
    let Some(origin) = origin else { return false };
    let moved = crate::planegit::origin_https(folder).is_some_and(|https| https == origin);
    let recorded = || crate::sandbox::arrived::app_made(plane, repo);
    (moved && marks(plane, ws, repo)) || ((moved || Path::new(&origin) == folder) && recorded())
}

/// Whether what adding a repo leaves beside its moved `origin` is there.
fn marks(plane: &Path, ws: &str, repo: &Path) -> bool {
    let born = |at: PathBuf| std::fs::symlink_metadata(at).and_then(|meta| meta.created());
    let workspace = crate::workspaces::Plane::open(plane)
        .workspace(ws)
        .ok()
        .and_then(|workspace| born(workspace.dir().to_path_buf()).ok());
    let together = workspace
        .zip(born(repo.join(".git")).ok())
        .and_then(|(workspace, git)| git.duration_since(workspace).ok())
        .is_some_and(|apart| apart <= MADE_TOGETHER);
    together && crate::gitpolicy::check(repo, plane).is_empty()
}
