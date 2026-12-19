// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The window's side of a forge fetch** (G3a, #9363; D4.2 and D6 of #9337): what it names to
//! a runner's host in `fetch_forge`, and what it takes from the answer.
//!
//! The clone is one a chat writes, so nothing here believes it. **The address** is a repository
//! the person confirmed (ADR 0128 D4): a remote's URL only picks among them and is never an
//! address ([`address_of_confirmed`]). **A want** is a commit the clone holds with all of its
//! history, read as written; a clone cut short by a shallow file or a graft proves none
//! ([`tip_wants`], [`base_wants`]). Each carries the role it plays, the tips first and a merge
//! base only for a tip that was not served. **The answer** is wants that were asked, or it is
//! refused whole ([`answered`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use purlis_session_protocol::session::{ForgeRole, ForgeWant};

use super::{HEADS, Refused, an_oid, carried, git_missing, ref_format_ok};
use crate::forge::confirmed::{self, ConfirmedRepo};
use crate::forge::fetchaddress::FetchAddress;
use crate::worktree::git;

/// **How long one want's history may take to be read whole**: every commit, tree and file of a
/// repository's history is looked up, which takes a large one past git's ordinary deadline.
pub const PROOF_WITHIN: Duration = Duration::from_secs(5 * 60);

/// **The repository to fetch from**, of those confirmed for a clone (`repos`): the one
/// `upstream_url`, the URL of the branch's upstream remote, names by host, port and path; else
/// the clone's only one. `None` where neither picks one, and the code goes over the link.
pub fn picked<'a>(
    repos: &'a [ConfirmedRepo],
    upstream_url: Option<&str>,
) -> Option<&'a ConfirmedRepo> {
    upstream_url
        .and_then(|url| confirmed::named_by(repos, url))
        .or(match repos {
            [only] => Some(only),
            _ => None,
        })
}

/// **The address of the confirmed repository `repo`**, made of its parts alone.
pub fn address_of(repo: &ConfirmedRepo) -> Option<FetchAddress> {
    FetchAddress::new(&format!("https://{}/{}.git", repo.host, repo.path)).ok()
}

/// **The address to fetch from**: [`address_of`] the repository [`picked`].
pub fn address_of_confirmed(
    repos: &[ConfirmedRepo],
    upstream_url: Option<&str>,
) -> Option<FetchAddress> {
    picked(repos, upstream_url).and_then(address_of)
}

/// The URL `repo` configures for the upstream remote of `branch`, where it has one: what picks a
/// confirmed repository, and no address.
pub fn upstream_url(repo: &Path, branch: &str) -> Option<String> {
    let remote = upstream_remote(repo, branch)?;
    said(repo, &["config", "--get", &format!("remote.{remote}.url")])
}

/// **The first wants** (D6.5): the tip of `branch`'s upstream, then the tip of the forge's
/// default branch (`default_branch`, as the forge's API names it), each only where `repo` proves
/// it. The default branch is read at the upstream's remote, `origin` where there is none.
pub fn tip_wants(
    repo: &Path,
    branch: &str,
    default_branch: Option<&str>,
) -> Result<Vec<ForgeWant>, Refused> {
    carried(&format!("{HEADS}{branch}"))?;
    if cut_short(repo)? {
        return Ok(Vec::new());
    }
    let mut wants = Vec::new();
    for (role, oid) in [
        (ForgeRole::Upstream, upstream_tip(repo, branch)),
        (
            ForgeRole::Default,
            default_tip(repo, branch, default_branch),
        ),
    ] {
        if let Some(oid) = oid
            && holds_whole(repo, &oid)?
        {
            wants.push(ForgeWant { role, oid });
        }
    }
    Ok(wants)
}

/// **The wants after a tip was not served** (D6.5): for each of `asked` that `held` lacks, where
/// `branch` and it last met, in the role of that tip's base. A base that is the tip itself is
/// not asked again.
pub fn base_wants(
    repo: &Path,
    branch: &str,
    asked: &[ForgeWant],
    held: &[ForgeWant],
) -> Result<Vec<ForgeWant>, Refused> {
    carried(&format!("{HEADS}{branch}"))?;
    if cut_short(repo)? {
        return Ok(Vec::new());
    }
    let mine = format!("{HEADS}{branch}");
    let mut wants = Vec::new();
    for tip in asked.iter().filter(|tip| !held.contains(tip)) {
        let role = match tip.role {
            ForgeRole::Upstream => ForgeRole::BaseUpstream,
            ForgeRole::Default => ForgeRole::BaseDefault,
            ForgeRole::BaseUpstream | ForgeRole::BaseDefault => continue,
        };
        if !an_oid(&tip.oid) {
            continue;
        }
        let Some(base) = said(repo, &["merge-base", &mine, &tip.oid]) else {
            continue;
        };
        if base != tip.oid && holds_whole(repo, &base)? {
            wants.push(ForgeWant { role, oid: base });
        }
    }
    Ok(wants)
}

/// **The runner's answer, held to what was asked** (D6.10): `held`, where every one of it is a
/// want of `asked` by the same role and commit, none twice. Anything else refuses the whole
/// answer, so nothing in it is used as a base for the bundle that follows.
pub fn answered(asked: &[ForgeWant], held: Vec<ForgeWant>) -> Result<Vec<ForgeWant>, Refused> {
    let outside = held
        .iter()
        .enumerate()
        .any(|(at, one)| !asked.contains(one) || held[..at].contains(one));
    if outside {
        return Err(Refused::NotAllowed(
            "the runner answered with a commit it was not asked for, so none of its answer was \
             used"
                .to_owned(),
        ));
    }
    Ok(held)
}

/// What git answers for `args` in `repo`, read as written, where it succeeds and says one line.
fn said(repo: &Path, args: &[&str]) -> Option<String> {
    let ran = as_written(repo, args, git::READ)
        .ok()
        .filter(git::Run::ok)?;
    let line = ran.out.trim();
    (!line.is_empty() && !line.contains('\n')).then(|| line.to_owned())
}

/// git in `repo` reading history as written: no graft, and no replacement (every call).
fn as_written(repo: &Path, args: &[&str], within: Duration) -> Result<git::Run, Refused> {
    git::run_with_vars(repo, &git::AS_WRITTEN_ENV, args, within).map_err(git_missing)
}

fn upstream_remote(repo: &Path, branch: &str) -> Option<String> {
    let remote = said(
        repo,
        &["config", "--get", &format!("branch.{branch}.remote")],
    )?;
    // `.` is a branch of this clone as upstream: no forge's. A name is held to a ref's rules,
    // since it goes into one.
    (remote != "." && !remote.starts_with('-') && ref_format_ok(&remote)).then_some(remote)
}

fn upstream_tip(repo: &Path, branch: &str) -> Option<String> {
    upstream_remote(repo, branch)?;
    let upstream = format!("{branch}@{{upstream}}");
    said(repo, &["rev-parse", "--verify", "--quiet", &upstream])
}

fn default_tip(repo: &Path, branch: &str, default_branch: Option<&str>) -> Option<String> {
    let default = default_branch.filter(|name| ref_format_ok(name))?;
    let remote = upstream_remote(repo, branch).unwrap_or_else(|| "origin".to_owned());
    let tracking = format!("refs/remotes/{remote}/{default}");
    said(repo, &["rev-parse", "--verify", "--quiet", &tracking])
}

/// Whether `repo`'s history is cut or rewritten by a file of its own, a shallow file or a graft:
/// a chat can write either to make a partial history look whole. A clone that cannot be asked
/// is taken as cut.
fn cut_short(repo: &Path) -> Result<bool, Refused> {
    let ran = as_written(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        git::READ,
    )?;
    if !ran.ok() {
        return Ok(true);
    }
    let common = PathBuf::from(ran.out.trim_end_matches('\n'));
    Ok(["shallow", "info/grafts"].iter().any(|name| {
        !matches!(
            std::fs::symlink_metadata(common.join(name)),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound
        )
    }))
}

/// Whether `oid` is a commit `repo` holds with all of its history, every file of it included.
fn holds_whole(repo: &Path, oid: &str) -> Result<bool, Refused> {
    if !an_oid(oid) {
        return Ok(false);
    }
    let kind = as_written(repo, &["cat-file", "-t", oid], git::READ)?;
    if !kind.ok() || kind.out.trim() != "commit" {
        return Ok(false);
    }
    Ok(as_written(
        repo,
        &["rev-list", "--objects", "--quiet", oid],
        PROOF_WITHIN,
    )?
    .ok())
}

#[cfg(test)]
mod tests;
