// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Starting work on an item** (W14, #739; FI9, V3): what a start makes of a forge issue, before
//! anything is made. The window's "Start a chat on this" (W15) runs it.
//!
//! A [`Start`] is a plan, read from the item alone:
//!
//! - **the branch**, named after the issue: its number, then its title as a slug
//!   (`12-fix-the-login-page`), ASCII and safe as a git ref ([`branch_name`]);
//! - **the link** that ties the chat, the branch and the item: the chat's link to the item is a
//!   line of the work link log ([`Start::link`], [`super::log`]), and the branch is the chat's
//!   own branch folder, cut under [`Start::branch`]. No new store: both already exist;
//! - **the closing words** its request's block carries ([`Start::closing`]): `Closes #12`, which
//!   both forges read in a request's description. The change push writes it inside its block
//!   ([`crate::change::push::push_closing_with`]), so a re-push never writes it twice, and a
//!   later push not handed it keeps it. The closing names the branch the chat's folder is
//!   really on, never one worked out again from the item: an item retitled since its start
//!   would name another branch, and its request would not close it.
//!
//! [`begin`] is the only way to a [`Start`] from outside this crate, so no caller skips its check.
//!
//! **A start a trigger asked for, on a public repo, is refused** before anything of it is made
//! ([`begin`]): through the forge seam's one check of an automatic write to a public repo, which
//! lists the refusal in the forge-write log ([`crate::forge::writelog`]). A start makes no forge
//! write of its own; the request it leads to is opened by the push, through the backend.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::key::TrackerKey;
use super::log::Op;
use super::{Kind as ItemKind, WorkItem};
use crate::change::push::Closing;
use crate::forge::backend::{Caller, ForgeBackend, RepoRecord};
use crate::forge::pr::Repo;
use crate::forge::transport::{Call, Method};
use crate::forge::{Forge, ForgeError, Kind, quote};

/// What starting work on an item makes: its branch, its link and its closing words. Only
/// [`begin`] makes one outside this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    item: TrackerKey,
    /// The repo the item is in: where the branch is cut and its request opened.
    repo: Repo,
    /// The issue's number (a GitLab issue's `iid`).
    number: u64,
    branch: String,
}

impl Start {
    /// The item the work is on.
    pub fn item(&self) -> &TrackerKey {
        &self.item
    }

    /// The repo the item is in: where the branch is cut and its request opened.
    pub fn repo(&self) -> &Repo {
        &self.repo
    }

    /// The branch to cut for the work, named after the item as it is titled now
    /// ([`branch_name`]). Once cut, the branch is the folder's: hand that one to
    /// [`Start::closing`].
    pub fn branch(&self) -> &str {
        &self.branch
    }

    /// The line the request's block carries, in its forge's words: GitHub closes an issue for
    /// `Closes #12` in a pull request's description, and GitLab's default closing pattern reads
    /// the same words in a merge request's (W17a, #740).
    ///
    /// **A bare number, on both forges.** GitLab reads `#12` against the project the merge
    /// request targets, and its number is the issue's `iid` there, never its global `id`. The
    /// closing is handed only to a request of the item's own repo ([`Closing::of`]), so the bare
    /// iid always names the item and no project-qualified reference (`group/proj#12`) is needed.
    /// Like GitHub, GitLab closes it when the request merges into the default branch.
    pub fn closing_line(&self) -> String {
        match self.repo.forge.kind {
            Kind::GitHub | Kind::GitLab => format!("Closes #{}", self.number),
        }
    }

    /// The closing the change push is handed for `branch`: the branch the work's folder is on,
    /// as git names it, not [`Start::branch`] worked out again from the item, whose title may
    /// have changed since the branch was cut.
    pub fn closing(&self, branch: &str) -> Closing {
        Closing {
            repo: self.repo.clone(),
            branch: branch.to_string(),
            line: self.closing_line(),
        }
    }

    /// The work link log's line that says chat `chat`, by its ULID, works on the item.
    pub fn link(&self, chat: &str) -> Op {
        Op::link_chat(self.item.clone(), chat)
    }
}

/// Why an item cannot be started on.
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    /// A todo, an epic or another tracker's item: no request closes it.
    #[error("{0} is not an issue on GitHub or GitLab, so no request can close it")]
    NotAnIssue(String),
    /// The forge's answer, or the seam's refusal of an automatic write to a public repo.
    #[error(transparent)]
    Forge(#[from] ForgeError),
}

/// `title` as a branch's words: [`crate::worktree::name::slug`]'s, which bounds them, keeps them
/// ASCII and safe in a ref, and is `None` when nothing survives.
fn slug(title: &str) -> Option<String> {
    // Accents come off (`Café` reads `Cafe`); any other letter outside ASCII parts words, as a
    // space would.
    let folded: String = title
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c.is_ascii() { c } else { ' ' })
        .collect();
    crate::worktree::name::slug(&folded)
}

/// The branch a start cuts for issue `number` titled `title`: `12-fix-the-login-page`, or `12`
/// when nothing of the title survives. ASCII, bounded, and a plain ref name
/// ([`crate::worktree::name::plain_branch`]).
pub fn branch_name(number: u64, title: &str) -> String {
    match slug(title) {
        Some(slug) => format!("{number}-{slug}"),
        None => number.to_string(),
    }
}

/// The plan for starting work on `item`, read from the item alone. Outside this crate a start
/// is had only through [`begin`], which checks it.
pub(crate) fn plan(item: &WorkItem) -> Result<Start, Refused> {
    let not_an_issue = || Refused::NotAnIssue(item.key.to_string());
    let kind = match item.key.tracker() {
        "github" => Kind::GitHub,
        "gitlab" => Kind::GitLab,
        _ => return Err(not_an_issue()),
    };
    if item.kind != ItemKind::Issue {
        return Err(not_an_issue());
    }
    // `<host>/<path>#<number>`: an epic's `&` and a todo never get here.
    let (place, number) = item
        .key
        .locator()
        .rsplit_once('#')
        .ok_or_else(not_an_issue)?;
    let (host, path) = place.split_once('/').ok_or_else(not_an_issue)?;
    let number: u64 = number.parse().map_err(|_| not_an_issue())?;
    Ok(Start {
        item: item.key.clone(),
        repo: Repo {
            forge: Forge {
                kind,
                host: host.to_string(),
            },
            path: path.to_string(),
        },
        number,
        branch: branch_name(number, &item.title),
    })
}

/// [`plan`], for `caller`: a start a trigger asked for on a public repo is refused by the forge
/// seam's one check, and listed in the forge-write log, before anything of it is made. `backend`
/// is the item's forge's, asked the repo's visibility only for a trigger.
pub fn begin(
    caller: &Caller,
    item: &WorkItem,
    backend: &dyn ForgeBackend,
) -> Result<Start, Refused> {
    let start = plan(item)?;
    crate::forge::backend::no_automatic_write_on_a_public_repo(
        caller,
        &start.repo.forge,
        &opening(&start.repo),
        || {
            let record = RepoRecord::addressed_by(&start.repo.path, start.repo.forge.kind);
            Ok(backend.about(caller, &record)?.visibility)
        },
    )?;
    Ok(start)
}

/// The write a start leads to, as the forge-write log names it: opening its request.
fn opening(repo: &Repo) -> Call {
    let path = match repo.forge.kind {
        Kind::GitHub => {
            let (owner, name) = repo.path.split_once('/').unwrap_or(("", &repo.path));
            format!("repos/{}/{}/pulls", quote(owner), quote(name))
        }
        Kind::GitLab => format!("projects/{}/merge_requests", quote(&repo.path)),
    };
    Call::write(Method::Post, path, Vec::new())
}

#[cfg(test)]
mod tests;
