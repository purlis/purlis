// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's branch folder, on the runner it starts on** (#9608): the desktop names the folder
//! the chat stands in and sends its branch ([`super::bundle_branch`]); the runner checks that
//! branch out in the same place in its own clone, so the chat works on its task's branch there as
//! it would here. Only names cross: each end finds the folder in its own project.

use std::path::{Path, PathBuf};

use purlis_session_protocol::session::BranchFolder;

use super::{git_failed, run};
use crate::worktree::{self, git};

/// **The workspace and branch folder `cwd` is in**, in the project at `root`, as a runner is
/// told of it: none where `cwd` is in no branch folder, or the folder is on no branch. The
/// commit name and email are the ones git would commit there with, `origin` the clone's own, as
/// an https address with no sign-in in it, and `base` the one recorded for the branch.
pub fn branch_folder_of(root: &Path, cwd: &Path) -> Option<(String, BranchFolder)> {
    let at = worktree::locate(root, cwd)?;
    let tree = worktree::path_for(root, &at.workspace, &at.repo, &at.piece).ok()?;
    let branch = super::current_branch(&tree)?;
    let base = worktree::recorded_base(&tree, &branch);
    let config = |key: &str| {
        let ran = run(&tree, &["config", "--get", key]).ok()?;
        ran.ok()
            .then(|| ran.line().to_owned())
            .filter(|value| a_value(value))
    };
    Some((
        at.workspace,
        BranchFolder {
            repo: at.repo,
            piece: at.piece,
            branch,
            name: config("user.name"),
            email: config("user.email"),
            origin: config("remote.origin.url").and_then(|url| https_with_no_sign_in(&url)),
            base,
        },
    ))
}

/// **The branch folder `folder` of `workspace`, on this runner**: its branch, which the
/// desktop sent, checked out in the same place in this project's clone, with the person's
/// commit name and email, the clone's `origin` and the branch's base kept in the clone. A folder
/// already there is left as it is, with the work in it.
pub fn stand(root: &Path, workspace: &str, folder: &BranchFolder) -> Result<PathBuf, String> {
    let (repo, piece) = (folder.repo.as_str(), folder.piece.as_str());
    let path = worktree::path_for(root, workspace, repo, piece).map_err(|why| why.in_window())?;
    let clone = crate::repofolder::folder(root, workspace, repo).map_err(|why| why.to_string())?;
    let plain = git::Isolated::default();
    crate::gitbroker::in_a_checked_clone_for(
        root,
        workspace,
        repo,
        &plain,
        crate::gitbroker::Reaches::Local,
        || -> Result<(), String> {
            for (key, value) in [("user.name", &folder.name), ("user.email", &folder.email)] {
                if let Some(value) = value.as_deref().filter(|value| a_value(value)) {
                    keep(&clone, &["config", "--local", key, value])?;
                }
            }
            if let Some(origin) = folder.origin.as_deref().and_then(https_with_no_sign_in) {
                let has = run(&clone, &["config", "--local", "--get", "remote.origin.url"])
                    .map_err(|why| why.to_string())?
                    .ok();
                let how = if has { "set-url" } else { "add" };
                keep(&clone, &["remote", how, "origin", &origin])?;
            }
            // A base recorded here already is the one the chat moved its branch onto since.
            if let Some(base) = folder.base.as_deref()
                && worktree::recorded_base_of(&clone, &folder.branch)
                    == worktree::RecordedBase::None
                && let Err(why) = worktree::record_base(&clone, &folder.branch, base)
            {
                tracing::warn!("purlis: {why}");
            }
            if std::fs::symlink_metadata(&path).is_ok() {
                return its_own(root, workspace, folder, &path);
            }
            worktree::let_go_where_gone(root, workspace, repo, &folder.branch)
                .map_err(|why| why.in_window())?;
            // An earlier task's folder may hold work nothing has fetched, so it is left as it is.
            if let Some(tree) = worktree::fresh::checked_out_in(&clone, &folder.branch)
                .map_err(|why| why.in_window())?
            {
                return Err(format!(
                    "an earlier task's folder on the runner, {}, still has the branch {} checked \
                     out, and git checks a branch out in one folder at a time, so no chat was \
                     started. Start it on this computer instead",
                    tree.display(),
                    folder.branch
                ));
            }
            worktree::readd(
                root,
                workspace,
                repo,
                piece,
                worktree::Readd::Branch(&folder.branch),
            )
            .map_err(|why| why.in_window())?;
            // The layer a cut writes into its folder, so the chat there runs with it.
            let layered = crate::guest::wire(root, &path);
            if !layered.complete() {
                tracing::warn!("purlis: {}", layered.refusal(&path));
            }
            Ok(())
        },
    )??;
    Ok(path)
}

/// Whether the folder already at `path` is `folder` itself, on its branch: a chat may have left
/// it on another, or put a link in its place.
fn its_own(root: &Path, workspace: &str, folder: &BranchFolder, path: &Path) -> Result<(), String> {
    let stands = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
        && worktree::locate(root, path).is_some_and(|at| {
            (at.workspace.as_str(), at.repo.as_str(), at.piece.as_str())
                == (workspace, folder.repo.as_str(), folder.piece.as_str())
        })
        && super::current_branch(path).as_deref() == Some(folder.branch.as_str());
    if stands {
        return Ok(());
    }
    Err(format!(
        "the folder {} on the runner is not on the branch {}, so no chat was started in it. \
         Put it back on that branch there, or remove it",
        path.display(),
        folder.branch
    ))
}

/// Whether `value` is one line git takes as a value and never as an option.
fn a_value(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control)
}

/// Runs the git call that keeps one setting of `clone`.
fn keep(clone: &Path, args: &[&str]) -> Result<(), String> {
    let ran = run(clone, args).map_err(|why| why.to_string())?;
    if !ran.ok() {
        return Err(git_failed("set the clone up", &ran).to_string());
    }
    Ok(())
}

/// `url` as an https address naming only a host and a path: an https one without its sign-in,
/// or git's two SSH spellings rewritten; `None` for anything else.
fn https_with_no_sign_in(url: &str) -> Option<String> {
    let without_user = |authority: &str| {
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host)
            .to_owned()
    };
    let (host, path) = if let Some(rest) = url.strip_prefix("https://") {
        let (authority, path) = rest.split_once('/')?;
        (without_user(authority), path)
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        let (authority, path) = rest.split_once('/')?;
        // SSH's port is not the web server's.
        (without_user(authority).split(':').next()?.to_owned(), path)
    } else if url.contains("://") {
        return None;
    } else {
        // `user@host:path`.
        let (before, path) = url.split_once(':')?;
        (before.split_once('@')?.1.to_owned(), path)
    };
    super::forge_url(&format!("https://{host}/{path}")).map(str::to_owned)
}

#[cfg(test)]
mod tests;
