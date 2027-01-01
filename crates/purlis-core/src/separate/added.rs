// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether purlis added a repo, and from which folder.**
//!
//! git itself writes the folder in the first line of a clone's reflog, `clone: from <folder>`.
//! That a person did not type that clone is known in one of two ways:
//!
//! - **purlis's own record** of the clones it made ([`crate::sandbox::arrived::app_made`]), which
//!   no chat can write, names this very `.git`. It is kept only once a chat has run in the
//!   project, so the first repo of a project has none.
//! - **All that adding one leaves stands together** ([`marks`]): the workspace and the `.git` were
//!   made within seconds of each other, `origin` was moved from the folder to the folder's own
//!   HTTPS address, and the clone has the token policy. `git clone` does none of these.
//!
//! A repo with neither is not known to be purlis's, and is left alone.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::worktree::git;

/// The most between a workspace and the repo it was made for. purlis starts the clone as soon as
/// the workspace's files are written.
const MADE_TOGETHER: Duration = Duration::from_secs(10);

/// Where a clone was made from.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum From {
    Folder(PathBuf),
    /// A forge, or any address that is no folder.
    Elsewhere,
    /// Its reflog does not begin with its clone: git drops old lines in time.
    NotKnown,
}

/// Where the clone at `repo` was made from, as git wrote it when it cloned.
pub(super) fn cloned_from(repo: &Path) -> From {
    let from = || {
        let log = std::fs::read(repo.join(".git/logs/HEAD")).ok()?;
        let first = log.split(|byte| *byte == b'\n').next()?.to_vec();
        let first = String::from_utf8(first).ok()?;
        let (ids, said) = first.split_once('\t')?;
        let old = ids.split(' ').next()?;
        let begins = !old.is_empty() && old.bytes().all(|byte| byte == b'0');
        let from = said.strip_prefix("clone: from ")?;
        begins.then(|| from.to_owned())
    };
    match from() {
        Some(from) if Path::new(&from).is_absolute() => From::Folder(from.into()),
        Some(_) => From::Elsewhere,
        None => From::NotKnown,
    }
}

/// The object folder of the repository whose work tree is `folder`, a linked one's among them.
pub(super) fn objects_of(folder: &Path) -> Option<PathBuf> {
    let git = match crate::gitconfig::discover(folder.to_str()?) {
        crate::gitconfig::Discovered::Repository { git_dir, top } if Path::new(&top) == folder => {
            PathBuf::from(git_dir)
        }
        _ => return None,
    };
    let common = match std::fs::read_to_string(git.join("commondir")) {
        Ok(common) => git.join(common.trim_end()),
        Err(_) => git,
    };
    let objects = std::fs::canonicalize(common.join("objects")).ok()?;
    objects.is_dir().then_some(objects)
}

/// Whether purlis made the clone at `repo`, in workspace `ws`, from `folder`.
pub(super) fn by_purlis(plane: &Path, ws: &str, repo: &Path, folder: &Path) -> bool {
    crate::sandbox::arrived::app_made(plane, repo) || marks(plane, ws, repo, folder)
}

fn marks(plane: &Path, ws: &str, repo: &Path, folder: &Path) -> bool {
    let born = |at: PathBuf| std::fs::symlink_metadata(at).and_then(|meta| meta.created());
    let workspace = crate::workspaces::Plane::open(plane)
        .workspace(ws)
        .ok()
        .and_then(|workspace| born(workspace.dir().to_path_buf()).ok());
    let together = workspace
        .zip(born(repo.join(".git")).ok())
        .and_then(|(workspace, git)| git.duration_since(workspace).ok())
        .is_some_and(|apart| apart <= MADE_TOGETHER);
    let origin = || {
        git::run(repo, &["config", "--local", "remote.origin.url"], git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.line().to_owned())
    };
    together
        && crate::planegit::origin_https(folder).is_some_and(|https| origin() == Some(https))
        && crate::gitpolicy::check(repo, plane).is_empty()
}
