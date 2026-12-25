// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter sync`: fetch and fast-forward every clone in a workspace. Python's `cmd_sync`.
//!
//! # It never loses work
//!
//! A clone is moved only when all of these hold, and each one that does not is a sentence
//! and a skip — never a force, never a stash, never a reset:
//!
//! - git could read the tree (**unreadable is not clean**: an empty `status` is what would
//!   otherwise authorise the merge);
//! - nothing is changed or untracked in it;
//! - no rebase, merge, cherry-pick, revert or bisect is in progress — Python did not ask,
//!   and a rebase stopped on a clean tree sits on a detached HEAD it then moved;
//! - HEAD is on a branch — Python fast-forwarded a detached HEAD to `origin/HEAD`;
//! - `origin` is not an SSH remote for a host charter does not manage;
//! - the fetch worked;
//! - the merge is a fast-forward (`--ff-only`) **that overwrites no ignored file**
//!   (`--no-overwrite-ignore`). git treats an ignored file as expendable by default, so an
//!   upstream commit that starts tracking `config.local` replaced the operator's own copy
//!   of it under Python's sync, with a tick printed over it.

use std::path::Path;
use std::time::Duration;

use super::{Say, Sink, banner, submodules};
use crate::cloning::read_progress;
use crate::forge;
use crate::gitstate;
use crate::hookwire::alive;
use crate::repos::{self, Head};
use crate::workspaces::Plane;
use crate::worktree::git;

/// Which workspaces to sync.
pub enum Scope<'a> {
    One(&'a str),
    All,
}

/// Run `sync`. Always exits 0, as Python's does: a skipped clone is a sentence, not a failure.
pub fn sync(root: &Path, scope: Scope, say: Sink) -> u8 {
    let (names, label) = match scope {
        Scope::One(ws) => {
            banner(ws, say);
            if !crate::contain::workspace_name_ok(ws) {
                say(Say::Fail(format!("no workspace '{ws}'").into()));
                return 1;
            }
            (vec![ws.to_string()], format!("workspace '{ws}'"))
        }
        Scope::All => {
            let names = Plane::open(root).workspaces().unwrap_or_default();
            let label = format!("all workspaces ({})", names.len());
            (names, label)
        }
    };
    let mut targets: Vec<(String, repos::Repo)> = Vec::new();
    for ws in &names {
        let Ok(found) = repos::clones(root, ws) else {
            continue;
        };
        for (name, why) in found.refused {
            say(Say::Warn(format!("{ws}/{name}: skipping — {why}").into()));
        }
        targets.extend(found.repos.into_iter().map(|r| (ws.clone(), r)));
    }
    if targets.is_empty() {
        say(Say::Warn(
            format!("No cloned repos to sync in {label}.").into(),
        ));
        return 0;
    }
    for (ws, repo) in &targets {
        sync_one(root, ws, repo, say);
    }
    0
}

/// Where remote `remote` of the clone at `clone`, in the project at `root`, is, and the one
/// credential helper git may ask for it, as [`sync`] reaches a remote (qw387): over HTTPS, with
/// the forge's own credential for a host the project manages and none for another, never over
/// SSH to a host it does not manage, and where `hosts` is given (a sandboxed chat's internet
/// access) only on a host in it. `pushing` asks for the helper a push gets. Why not, where not.
pub fn reach(
    root: &Path,
    clone: &Path,
    remote: &str,
    hosts: Option<&[String]>,
    pushing: bool,
) -> Result<(String, Option<String>), String> {
    if remote.is_empty() || remote.starts_with('-') || remote.chars().any(char::is_control) {
        return Err(format!(
            "'{}' cannot name a remote",
            crate::shown::short(remote)
        ));
    }
    // The address the clone records, as written: what it names is what the project manages
    // and the chat's sandbox allows, whatever a rewrite in git's config makes of it.
    let key = format!("remote.{remote}.url");
    let url = git::run(clone, &["config", "--get", &key], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.line().trim().to_owned())
        .filter(|url| !url.is_empty())
        .ok_or_else(|| format!("the clone has no remote '{remote}'"))?;
    let managed = forge::resolve_host(&url, root);
    if managed.is_none() && is_ssh(&url) {
        return Err(format!(
            "remote '{remote}' is an SSH address on a host this project does not manage, and \
             purlis reaches a remote over HTTPS with a forge's token only (docs/git-policy.md)"
        ));
    }
    // What git dials too, as its own config rewrites the address, to fetch and to push.
    let dialled: Vec<String> = [
        &["remote", "get-url", remote][..],
        &["remote", "get-url", "--push", remote],
    ]
    .iter()
    .filter_map(|args| {
        git::run(clone, args, git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.line().trim().to_owned())
    })
    .collect();
    if let Some(hosts) = hosts {
        for other in &dialled {
            let host = forge::host_of(other);
            if !host.is_empty() && !crate::sandbox::egress::allows(hosts, &host) {
                return Err(format!(
                    "remote '{remote}' reaches '{}', which this chat's sandbox may not reach. The \
                     project's `[sandbox] egress` in {} says which hosts a chat reaches",
                    crate::shown::escaped(&host),
                    crate::plane::MANIFEST
                ));
            }
        }
        let host = forge::host_of(&url);
        if !crate::sandbox::egress::allows(hosts, &host) {
            return Err(format!(
                "remote '{remote}' is on '{}', which this chat's sandbox may not reach. The \
                 project's `[sandbox] egress` in {} says which hosts a chat reaches",
                crate::shown::escaped(&host),
                crate::plane::MANIFEST
            ));
        }
    }
    let helper = managed
        .as_ref()
        .map(|forge| {
            if pushing {
                forge::gitcredential::helper_for_push(forge, clone, &url)
            } else {
                forge::gitcredential::helper_for_fetch(forge, clone)
            }
        })
        .transpose()?;
    Ok((url, helper))
}

/// **How long a fetch may take** (#10494): as long as it keeps moving. Its `--progress` lines say
/// whether it does.
#[derive(Debug, Clone, Copy)]
struct Patience {
    /// How long it may write nothing before it is ended as stalled.
    silent: Duration,
    /// The most it may take, however much it moves.
    most: Duration,
}

/// **A fetch is ended for standing still, never for being slow** (#10494): held to
/// [`git::NETWORK`] in all, a `main` that gained large files never came in over a slow link,
/// however often it was asked again. That limit is on its silence now, so a dead one is ended as
/// soon as it was; `most` only bounds a remote that would send for ever.
const FETCHING: Patience = Patience {
    silent: git::NETWORK,
    most: Duration::from_secs(2 * 60 * 60),
};

/// Runs `args`, a `git fetch --progress` from `remote` in the clone at `clone`, for as long as it
/// moves ([`Patience`]), telling whoever waits on this thread's work how far it has got
/// ([`alive`]). Its standard error where it worked, and why it did not where it did not.
fn fetching(
    clone: &Path,
    helper: Option<&str>,
    remote: &str,
    args: &[&str],
    patience: Patience,
) -> Result<String, String> {
    // Git's words are read on a thread of its own, which holds no pulse.
    let watch = alive::held().map(|pulse| -> git::Watch {
        let remote = crate::shown::short(remote);
        std::sync::Arc::new(move |chunk: &str| {
            let how_far = chunk.split(['\r', '\n']).rev().find_map(read_progress);
            pulse.beat_saying(how_far.map(|now| {
                let percent = now.percent.map_or(String::new(), |it| format!(", {it}%"));
                format!("Fetching from {remote}: {}{percent}", now.stage.words())
            }));
        })
    });
    let fetched = git::run_network_stalling(
        clone,
        helper,
        args,
        patience.most,
        Some(patience.silent),
        (watch, None),
    )
    .map_err(|e| e.to_string())?;
    if fetched.ok() {
        return Ok(fetched.err);
    }
    Err(format!(
        "git could not fetch from '{remote}' (access or network): {}",
        why_it_failed(&fetched.err)
    ))
}

/// The first line of `said`, a failed fetch's standard error, that is not its progress.
fn why_it_failed(said: &str) -> &str {
    said.split(['\r', '\n'])
        .map(str::trim)
        .find(|line| {
            !line.is_empty() && read_progress(line).is_none() && !line.starts_with("remote: Total ")
        })
        .unwrap_or("")
}

/// Fetches remote `remote` of the clone at `clone`, reached as [`reach`] reaches it.
pub fn fetch_remote(
    root: &Path,
    clone: &Path,
    remote: &str,
    hosts: Option<&[String]>,
) -> Result<(), String> {
    fetch_remote_within(root, clone, remote, hosts, FETCHING)
}

/// [`fetch_remote`], held to `patience`.
fn fetch_remote_within(
    root: &Path,
    clone: &Path,
    remote: &str,
    hosts: Option<&[String]>,
    patience: Patience,
) -> Result<(), String> {
    let (_, helper) = reach(root, clone, remote, hosts, false)?;
    // A chat may write the clone's git folder: no ref is moved through a link it left there,
    // and no garbage is collected for objects it put there.
    crate::worktree::ref_records_refused(&clone.join(".git"))?;
    let said = fetching(
        clone,
        helper.as_deref(),
        remote,
        // Nothing reads FETCH_HEAD after this: the remote-tracking branches say what came.
        &[
            "fetch",
            "--progress",
            "--prune",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            remote,
        ],
        patience,
    )?;
    // The forge's word that the repository moved, kept for the window's Notice (#1985).
    if remote == "origin" {
        crate::staleclone::heard(clone, &said);
    }
    Ok(())
}

/// **Fetches what a verb in the clone at `clone` needs of remote `remote`** (#10067): the whole
/// remote, as [`fetch_remote`] does, where the clone holds its whole history.
///
/// **Where the clone is shallow**, as a runner's clone is when its first send was the tip alone
/// (#10022), only `branches` of the remote are fetched, each its tip alone (`--depth=1`), into
/// its remote-tracking branch. git sends a shallow clone the whole history of every ref that does
/// not descend from what it holds, so a plain fetch of a forge with many branches asks for nearly
/// all of it, and took more than two minutes on a pool. A branch the remote does not have
/// is left out, as it would have no remote-tracking branch after a whole fetch either.
///
/// Answers the branches it fetched one by one, or `None` where it fetched the whole remote.
pub fn fetch_branches(
    root: &Path,
    clone: &Path,
    remote: &str,
    branches: &[&str],
    hosts: Option<&[String]>,
) -> Result<Option<Vec<String>>, String> {
    if !shallow(clone) {
        return fetch_remote(root, clone, remote, hosts).map(|()| None);
    }
    let (_, helper) = reach(root, clone, remote, hosts, false)?;
    crate::worktree::ref_records_refused(&clone.join(".git"))?;
    let refspecs = held_by(clone, helper.as_deref(), remote, branches)?;
    // The tips alone: the history below them is what the clone was cut without.
    fetched_as(clone, helper.as_deref(), remote, &refspecs, "--depth=1")?;
    let prefix = format!(":refs/remotes/{remote}/");
    Ok(Some(
        refspecs
            .iter()
            .filter_map(|spec| spec.split_once(&prefix))
            .map(|(_, branch)| branch.to_owned())
            .collect(),
    ))
}

/// **How far below their tips [`joined`] deepens a shallow clone's branches, step by step**, to
/// find the commit two of them part from (#10067). Each step fetches that many more commits of
/// each branch; past the last, the update is refused rather than the whole history asked for.
pub const DEEPENED_BY: [u32; 4] = [32, 128, 512, 2048];

/// **Makes the shallow clone at `clone` hold the commit `ours` and `theirs` part from** (#10067),
/// where it is cut above it, so an update can rebase onto or merge `theirs`: `branches` of remote
/// `remote` (fetched by [`fetch_branches`]) are deepened by each of [`DEEPENED_BY`] in turn, and
/// after each, a cut commit whose parents the clone now holds all of is no longer cut. Shallow CI
/// checkouts deepen the same way. `ours` and `theirs` are read in `folder`. Nothing is done
/// where the clone holds its whole history or the two already meet.
pub fn joined(
    root: &Path,
    clone: &Path,
    folder: &Path,
    remote: &str,
    branches: &[&str],
    (ours, theirs): (&str, &str),
    hosts: Option<&[String]>,
) -> Result<(), String> {
    if !shallow(clone) {
        return Ok(());
    }
    let meet = || {
        crate::codelink::uncut_what_is_held(clone)
            .map_err(|why| format!("purlis could not read the clone's shallow file: {why}"))?;
        Ok::<bool, String>(
            git::run(folder, &["merge-base", ours, theirs], git::READ)
                .is_ok_and(|run| run.ok() && !run.line().trim().is_empty()),
        )
    };
    if meet()? {
        return Ok(());
    }
    let (_, helper) = reach(root, clone, remote, hosts, false)?;
    crate::worktree::ref_records_refused(&clone.join(".git"))?;
    let refspecs = held_by(clone, helper.as_deref(), remote, branches)?;
    for step in DEEPENED_BY {
        let deepen = format!("--deepen={step}");
        fetched_as(clone, helper.as_deref(), remote, &refspecs, &deepen)?;
        if meet()? {
            return Ok(());
        }
    }
    Err(format!(
        "the clone holds only the tips of its history, and {ours} and {theirs} part further than {} commits below them, so purlis did not fetch the rest",
        DEEPENED_BY.iter().sum::<u32>()
    ))
}

/// The refspecs that fetch each of `branches` that remote `remote` has into its remote-tracking
/// branch, asked of the remote (`git ls-remote`). A branch it does not have is left out, as it
/// would have no remote-tracking branch after a whole fetch either.
fn held_by(
    clone: &Path,
    helper: Option<&str>,
    remote: &str,
    branches: &[&str],
) -> Result<Vec<String>, String> {
    let mut asked: Vec<String> = Vec::new();
    for branch in branches {
        crate::worktree::name::branch_name_ok(branch).map_err(|e| e.to_string())?;
        let wanted = format!("refs/heads/{branch}");
        if !asked.contains(&wanted) {
            asked.push(wanted);
        }
    }
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["ls-remote", "--heads", remote];
    args.extend(asked.iter().map(String::as_str));
    let listed = git::run_network(clone, helper, &args).map_err(|e| e.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git could not ask '{remote}' for its branches (access or network): {}",
            listed.err.lines().next().unwrap_or("").trim()
        ));
    }
    let held: Vec<&str> = listed
        .out
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(_, name)| name.trim()))
        .collect();
    Ok(asked
        .iter()
        .filter(|wanted| held.contains(&wanted.as_str()))
        .map(|wanted| {
            let branch = wanted.trim_start_matches("refs/heads/");
            format!("+{wanted}:refs/remotes/{remote}/{branch}")
        })
        .collect())
}

/// Fetches `refspecs` of remote `remote` into the shallow clone at `clone`, `bound` saying how
/// much history (`--depth=1`, `--deepen=<n>`). Nothing where there are none.
fn fetched_as(
    clone: &Path,
    helper: Option<&str>,
    remote: &str,
    refspecs: &[String],
    bound: &str,
) -> Result<(), String> {
    if refspecs.is_empty() {
        return Ok(());
    }
    let mut args = vec![
        "fetch",
        "--progress",
        "--no-tags",
        "--no-recurse-submodules",
        "--no-write-fetch-head",
        "--no-auto-maintenance",
        bound,
        remote,
    ];
    args.extend(refspecs.iter().map(String::as_str));
    let said = fetching(clone, helper, remote, &args, FETCHING)?;
    if remote == "origin" {
        crate::staleclone::heard(clone, &said);
    }
    Ok(())
}

/// Whether the clone at `clone` is shallow, as git itself says: its history is cut below some
/// commits it holds.
pub fn shallow(clone: &Path) -> bool {
    git::run(clone, &["rev-parse", "--is-shallow-repository"], git::READ)
        .is_ok_and(|run| run.ok() && run.line().trim() == "true")
}

/// Fetches `refspec`, one ref of `remote` such as a request's head (#5439), into `clone`'s
/// objects alone: no ref is written for it, and no `FETCH_HEAD`. Reached as [`fetch_remote`]
/// reaches the remote.
pub fn fetch_ref(
    root: &Path,
    clone: &Path,
    remote: &str,
    refspec: &str,
    hosts: Option<&[String]>,
) -> Result<(), String> {
    if !refspec.starts_with("refs/") || refspec.chars().any(|c| c.is_control() || c == ':') {
        return Err(format!(
            "'{}' cannot name a ref to fetch",
            crate::shown::short(refspec)
        ));
    }
    let (_, helper) = reach(root, clone, remote, hosts, false)?;
    let fetched = git::run_network(
        clone,
        helper.as_deref(),
        &[
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            remote,
            refspec,
        ],
    )
    .map_err(|e| e.to_string())?;
    if fetched.ok() {
        Ok(())
    } else {
        Err(format!(
            "git could not fetch {refspec} from '{remote}' (access or network): {}",
            fetched.err.lines().next().unwrap_or("").trim()
        ))
    }
}

/// **The commit branch `branch` of remote `remote` is at, as the remote answers now**
/// (`git ls-remote --exit-code`), reached as [`reach`] reaches it: `None` where the remote has
/// no such branch, `Err` where it could not be asked.
pub fn remote_branch(
    root: &Path,
    clone: &Path,
    remote: &str,
    branch: &str,
) -> Result<Option<String>, String> {
    let full = format!("refs/heads/{branch}");
    if branch.starts_with('-') || branch.chars().any(|c| c.is_control() || c == ':') {
        return Err(format!(
            "'{}' cannot name a branch to ask of '{remote}'",
            crate::shown::short(branch)
        ));
    }
    let (_, helper) = reach(root, clone, remote, None, false)?;
    let asked = git::run_network(
        clone,
        helper.as_deref(),
        &["ls-remote", "--exit-code", remote, &full],
    )
    .map_err(|e| e.to_string())?;
    match asked.code {
        // git's documented answer where no ref matches (`git ls-remote --exit-code`).
        Some(2) => Ok(None),
        Some(0) => Ok(asked.out.lines().find_map(|line| {
            line.split_once('\t')
                .filter(|(_, name)| *name == full)
                .map(|(at, _)| at.to_owned())
        })),
        _ => Err(format!(
            "git could not ask '{remote}' for {full} (access or network): {}",
            asked.err.lines().next().unwrap_or("").trim()
        )),
    }
}

/// Whether a remote URL goes over SSH: `ssh://…`, or scp-style `host:path`.
fn is_ssh(url: &str) -> bool {
    if url.starts_with("ssh://") || url.starts_with("git+ssh://") || url.starts_with("ssh+git://") {
        return true;
    }
    !url.contains("://") && !forge::host_of(url).is_empty()
}

/// Whether a plain `git fetch` on `branch` fetches from `origin`: the branch names no remote of
/// its own, or names `origin`.
fn fetches_from_origin(d: &Path, branch: &str) -> bool {
    let key = format!("branch.{branch}.remote");
    match git::run(d, &["config", "--get", &key], git::READ) {
        Ok(run) if run.ok() => run.line().trim() == "origin",
        _ => true,
    }
}

fn sync_one(root: &Path, ws: &str, repo: &repos::Repo, say: Sink) {
    let label = format!("{ws}/{}", repo.name);
    let d = &repo.path;
    let state = match repos::state_of(d) {
        Ok(state) => state,
        Err(unreadable) => {
            say(Say::Warn(
                format!("{label}: skipping — {unreadable}.").into(),
            ));
            return;
        }
    };
    if !state.clean() {
        say(Say::Warn(
            format!("{label}: uncommitted changes — skipping (your work is left untouched).")
                .into(),
        ));
        // A submodule left behind the commit the branch records IS an unstaged change to the
        // gitlink, so the explanation of this skip may be one `git submodule status` away.
        submodules::report(root, d, &label, None, None, say);
        return;
    }
    // The same check a save asks (#433). The tree is clean by now, so what stopped is an
    // operation rather than unmerged files.
    if let Some(stopped) = gitstate::stopped(d) {
        let what = stopped.operation.map_or("merge", gitstate::Operation::word);
        say(Say::Warn(
            format!(
                "{label}: a {what} is in progress — skipping (finish or abort it first; nothing \
             was fetched or moved)."
            )
            .into(),
        ));
        return;
    }
    let branch = match &state.head {
        Head::Branch(b) | Head::Unborn(b) => b.clone(),
        Head::Detached(at) => {
            let at = if at.is_empty() {
                String::new()
            } else {
                format!(" at {at}")
            };
            say(Say::Warn(
                format!(
                    "{label}: HEAD is detached{at} — not on a branch, so there is nothing to \
                 fast-forward; left as-is."
                )
                .into(),
            ));
            return;
        }
    };
    let origin = git::run(d, &["remote", "get-url", "origin"], git::READ)
        .ok()
        .filter(|r| r.ok())
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let managed = forge::resolve_host(&origin, root);
    if managed.is_none() && is_ssh(&origin) {
        say(Say::Warn(
            format!(
                "{label}: origin is an SSH remote on a host this plane does not manage — purlis \
             fetches over HTTPS with a forge CLI's token only (docs/git-policy.md); skipping."
            )
            .into(),
        ));
        return;
    }
    // The forge's own helper for a host the plane manages, and NO credential for one it does
    // not: a token for one forge is never offered to another. The window's own sign-in goes
    // only to the remote recorded for the clone, as a save's push does (#1851).
    let helper = match managed
        .as_ref()
        .map(|forge| forge::gitcredential::helper_for_fetch(forge, d))
        .transpose()
    {
        Ok(helper) => helper,
        Err(why) => {
            say(Say::Fail(format!("{label}: {why} — skipping.").into()));
            return;
        }
    };
    if let Err(why) = crate::worktree::ref_records_refused(&d.join(".git")) {
        say(Say::Fail(format!("{label}: {why} — skipping.").into()));
        return;
    }
    let fetched = git::run_network(
        d,
        helper.as_deref(),
        &[
            "fetch",
            "--prune",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
        ],
    );
    let fetched = match fetched {
        Ok(run) if run.ok() => run,
        _ => {
            say(Say::Fail(
                format!("{label}: fetch failed (access or network) — skipping.").into(),
            ));
            return;
        }
    };
    // The forge's word that the repository moved, kept for the window's Notice (#1985): only
    // for a fetch from `origin`, which is the remote a branch with no other names.
    if fetches_from_origin(d, &branch) {
        crate::staleclone::heard(d, &fetched.err);
    }
    let upstream = format!("origin/{branch}");
    // Untimed: a merge checks out a tree, and a killed one leaves it half-written.
    let merged = git::run_untimed(
        d,
        &["merge", "--ff-only", "--no-overwrite-ignore", &upstream],
    );
    match merged {
        Ok(run) if run.ok() => {}
        Ok(run) if run.err.contains("would be overwritten") => {
            say(Say::Warn(
                format!(
                    "{label}: {branch} was not fast-forwarded — it would overwrite files in the \
                 tree that git does not track or that are ignored; left as-is."
                )
                .into(),
            ));
            return;
        }
        _ => {
            say(Say::Warn(
                format!(
                    "{label}: {branch} won't fast-forward (diverged/local commits) — left as-is."
                )
                .into(),
            ));
            return;
        }
    }
    // The tick is not printed over a tree the fast-forward left behind (charter #817): a
    // fast-forward moves the gitlink and never the submodule's own checkout.
    if submodules::report(
        root,
        d,
        &label,
        Some(&branch),
        Some(&format!("{branch} is up to date, its submodules are not")),
        say,
    ) {
        return;
    }
    say(Say::Done(format!("{label}: up to date on {branch}").into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ssh_remote_is_told_apart_from_an_https_one_and_a_local_path() {
        assert!(is_ssh("git@github.com:acme/x.git"));
        assert!(is_ssh("ssh://git@host/acme/x.git"));
        assert!(!is_ssh("https://github.com/acme/x.git"));
        assert!(!is_ssh("file:///srv/x.git"));
        assert!(!is_ssh("/srv/x.git"));
    }
}

#[cfg(test)]
mod fetch_tests;
