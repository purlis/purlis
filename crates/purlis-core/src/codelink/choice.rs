// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a clone's history comes from the forge** (G3b, #9364; D4 and D4.0 of #9337). Every
//! condition must hold, and any one alone keeps the code on the link: the pool says `auto`, its
//! link leaves this machine, the runner can fetch, and the workspace does not say
//! `from_forge: false` ([`may`]); the clone has a confirmed repository, its host is not pinned
//! and the repository is public (the window's to ask); and the forge would carry less than the
//! link would ([`weigh`]). A condition never met is not a failure: the code goes over the link.

use std::path::Path;

use purlis_session_protocol::session::ForgeWant;

use super::{HEADS, Refused, a_held_commit, carried, git_failed, git_missing};
use crate::poolcode::{CodeSource, ForgeBounds};
use crate::worktree::git;

const MIB: u64 = 1024 * 1024;

/// **Why a clone's code goes over the link**: what a repository's row says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverLink {
    PoolSaysLink,
    PoolOnThisMachine,
    RunnerCannotFetch,
    WorkspaceAsks,
    NoConfirmedRepo,
    HostPinned,
    NotKnownPublic,
    Unreachable,
    NothingProven,
    /// A fetch asked of the runner did not come back.
    FetchFailed,
    /// The link would carry no more than the floor.
    RunnerHoldsMost,
    /// The forge would download more than the margin over what the link would carry.
    ForgeBringsMore,
    /// The forge's download is past Largest code sent to a runner.
    OverSize,
}

impl OverLink {
    /// The reason in words, after "over the link: ".
    pub fn said(self) -> &'static str {
        match self {
            Self::PoolSaysLink => "this pool is set to always use the link",
            Self::PoolOnThisMachine => "this pool is on this machine, where the link is faster",
            Self::RunnerCannotFetch => "the runner's purlis can't fetch from a forge",
            Self::WorkspaceAsks => "this workspace asks for it",
            Self::NoConfirmedRepo => "no repository on a forge is confirmed for this clone",
            Self::HostPinned => "your administrator does not allow the forge's host",
            Self::NotKnownPublic => "the repository is not known to be public",
            Self::Unreachable => "the runner got nothing from the forge",
            Self::FetchFailed => "the fetch from the forge failed",
            Self::NothingProven => "no commit here can be asked of the forge",
            Self::RunnerHoldsMost => "the runner already holds most of it",
            Self::ForgeBringsMore => "the forge would send more than the link",
            Self::OverSize => "the forge's download is over the pool's code size",
        }
    }
}

/// What is known of a send before anything is asked of the forge.
#[derive(Debug, Clone, Copy)]
pub struct Asked {
    /// The pool's `codeSource`, as it acts.
    pub source: CodeSource,
    /// Whether the pool's link leaves this machine: SSH or TLS Docker, or a cluster.
    pub link_leaves_this_machine: bool,
    /// Whether the runner said it can fetch from a forge.
    pub runner_fetches: bool,
    /// `false` where the workspace says `settings.code.from_forge: false`.
    pub from_forge: bool,
}

/// The conditions that need no forge and no sizing.
pub fn may(asked: Asked) -> Result<(), OverLink> {
    if asked.source != CodeSource::Auto {
        Err(OverLink::PoolSaysLink)
    } else if !asked.link_leaves_this_machine {
        Err(OverLink::PoolOnThisMachine)
    } else if !asked.runner_fetches {
        Err(OverLink::RunnerCannotFetch)
    } else if !asked.from_forge {
        Err(OverLink::WorkspaceAsks)
    } else {
        Ok(())
    }
}

/// **What each would carry** (D4.0), sized in the desktop's own clone: the link what `branch`
/// has past the commits the runner holds (`have`), the forge what `wants` have past those of
/// them that are ancestors of a want. Answers those bases where the forge is to be used: the
/// link's size is over the floor, the forge's is not over the link's by more than the margin,
/// and it is within `most_bytes`.
pub fn weigh(
    repo: &Path,
    branch: &str,
    have: &[String],
    wants: &[ForgeWant],
    bounds: ForgeBounds,
    most_bytes: u64,
) -> Result<Result<Vec<String>, OverLink>, Refused> {
    let mine = format!("{HEADS}{branch}");
    carried(&mine)?;
    if wants.is_empty() {
        return Ok(Err(OverLink::NothingProven));
    }
    let held: Vec<&str> = have
        .iter()
        .map(String::as_str)
        .filter(|oid| a_held_commit(repo, oid))
        .collect();
    let link = disk_usage(repo, &[&mine], &held)?;
    if link <= bounds.floor_mib.saturating_mul(MIB) {
        return Ok(Err(OverLink::RunnerHoldsMost));
    }
    let mut bases = Vec::new();
    for base in &held {
        for want in wants {
            let ran = git::run_untimed(repo, &["merge-base", "--is-ancestor", base, &want.oid])
                .map_err(git_missing)?;
            if ran.ok() {
                bases.push((*base).to_owned());
                break;
            }
        }
    }
    let asked: Vec<&str> = wants.iter().map(|want| want.oid.as_str()).collect();
    let excluded: Vec<&str> = bases.iter().map(String::as_str).collect();
    let forge = disk_usage(repo, &asked, &excluded)?;
    if forge as f64 > link as f64 * bounds.margin {
        return Ok(Err(OverLink::ForgeBringsMore));
    }
    if forge > most_bytes {
        return Ok(Err(OverLink::OverSize));
    }
    Ok(Ok(bases))
}

/// **What a fetch from the forge brought** (#9364), sized as [`weigh`] sizes it: the bytes of
/// what the wants the runner holds, `held`, reach past `bases`.
pub fn brought(repo: &Path, held: &[&str], bases: &[String]) -> Result<u64, Refused> {
    if held.is_empty() {
        return Ok(0);
    }
    let bases: Vec<&str> = bases.iter().map(String::as_str).collect();
    disk_usage(repo, held, &bases)
}

/// The bytes on disk of what `include` reach and `exclude` do not.
fn disk_usage(repo: &Path, include: &[&str], exclude: &[&str]) -> Result<u64, Refused> {
    let mut args = vec!["rev-list", "--objects", "--disk-usage"];
    args.extend_from_slice(include);
    if !exclude.is_empty() {
        args.push("--not");
        args.extend_from_slice(exclude);
    }
    let ran = git::run_untimed(repo, &args).map_err(git_missing)?;
    ran.ok()
        .then(|| ran.out.trim().parse().ok())
        .flatten()
        .ok_or_else(|| git_failed("size what a send would carry", &ran))
}

#[cfg(test)]
mod tests;
