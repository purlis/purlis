// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Code over the link** (#2046, ADR 0078 §7, RR-16): a repository's history moves between the
//! desktop and a runner as a git bundle, git's own file of a pack and the refs it carries, which
//! the session protocol carries on a stream of its own (`purlis_session_protocol::code`). This
//! module is every git call either end makes of one, through purlis's one git runner
//! ([`crate::worktree::git`]).
//!
//! **What moves.** The desktop sends a chat's branch and, where its work tree has uncommitted
//! work, a snapshot of that work ([`snapshot`]): a commit of the work tree as it is, every
//! untracked file that is not ignored included, on top of the branch, kept as
//! `refs/purlis/snapshots/<branch>`. The runner sends its branches back, and the desktop keeps
//! them as `refs/remotes/<pool>/<branch>` ([`take_back`]). Saves and pull requests happen on the
//! desktop, so the runner never needs a forge credential.
//!
//! **What a runner takes** ([`receive`]): exactly the refs the desktop named, each a branch or a
//! branch's snapshot whose name git accepts, each at the commit named, in a repository of the
//! project it holds at the folder the desktop named: the project's own, or
//! `workspaces/<workspace>/<repo>` in it, reached through no link. A bundle that carries any
//! other ref is refused whole, before a ref moves.
//!
//! **What the desktop takes back** ([`take_back`]): the runner's branches, under
//! `refs/remotes/<pool>/` alone. No local branch, no work tree and no index of the desktop's is
//! touched by it, so a runner never moves what the person works on here. The one exception a
//! fetch makes after it is [`bring_home`]'s, for a task's branch on the person's own runner.
//!
//! **How git is run for a bundle**, on both ends ([`FETCHES_WITH`]): no hooks, every object
//! checked as it arrives, no submodule, no transport but the bundle's own file, no automatic
//! garbage collection; and a snapshot is staged with no attributes from the work tree, so no
//! filter a repository names runs on it. The runner's own settings ([`crate::worktree::git`]'s
//! hardening) apply under all of that.

use std::path::{Path, PathBuf};

use crate::worktree::git;

pub mod choice;
pub mod held;
pub mod kept;
mod moving;
#[cfg(unix)]
pub mod quarantine;
#[cfg(unix)]
pub mod seed;
mod shallow;
pub mod store;
pub mod wants;

mod fetched;
mod folder;
pub use fetched::{
    branch_at, fetched_branches, fetched_commit, fetched_not_on_it, fetched_onto_its_branch,
};
pub use folder::{branch_folder_of, stand};
pub use moving::{
    AT_RUNNER, LEFT, LeftBehind, MOVED, RAN_AT_RUNNER, SENT_TO, Work, bring_home, bundle_work,
    ended_runs, forget_pool, forget_run, forget_sent, give_work, left_by_pools_forgotten,
    note_sent, receive_over, retire_runs, run_ended, sent, sent_to_run, take_over, take_work_back,
    take_work_fresh, work_of,
};
#[cfg(unix)]
pub use seed::{Seeded, git_too_old, seed, seed_home};
pub(crate) use shallow::uncut_what_is_held;
pub use shallow::{Cut, MOST_SHALLOW, bundle_branch_cut, receive_cut};

/// Where a branch's snapshot of uncommitted work is kept, in a repository either end holds.
pub const SNAPSHOTS: &str = "refs/purlis/snapshots/";

/// What a runner answers for a clone it does not hold: nothing there to fetch.
pub const NO_REPOSITORY_THERE: &str =
    "the runner holds no repository there, so there is no code to send";

/// Where a branch is.
pub const HEADS: &str = "refs/heads/";

/// The branch a repository a runner made for the desktop starts on, which no bundle is taken
/// into: git never fetches into the branch a repository is on.
pub const UNBORN: &str = "purlis/held";

/// What every git call that reads a bundle runs with, ahead of its verb: no hook runs, every
/// object is checked as it arrives, no submodule is reached, no transport but a file (a bundle
/// is read through git's file transport), nothing is collected as garbage on the way, and no ref
/// is pruned but where the caller prunes it itself.
pub const FETCHES_WITH: [&str; 22] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "transfer.fsckObjects=true",
    "-c",
    "fetch.fsckObjects=true",
    "-c",
    "submodule.recurse=false",
    "-c",
    "protocol.allow=never",
    "-c",
    "protocol.file.allow=always",
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
    "-c",
    "fetch.writeCommitGraph=false",
    "-c",
    "fetch.prune=false",
    "-c",
    "fetch.pruneTags=false",
];

/// One ref and the commit it is at.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ref {
    pub name: String,
    pub oid: String,
}

/// **One repository a successor runner is seeded with** (#9359, D13): its project's id, and its
/// folder in the project as a send names it, `workspaces/<workspace>/<repo>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Want {
    pub project: String,
    pub repo: String,
}

/// Why a transfer of code was not made. Each says what happened in a sentence.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// A ref, a folder or a pool's name that is not one this module takes.
    #[error("{0}")]
    NotAllowed(String),
    /// git did not do what was asked.
    #[error("{0}")]
    Git(String),
    /// **A bundle's base is not held** (#9345): a commit it was cut against is not here, or one
    /// is and an object of its tree is not, or a ref names a commit that no bundle carried and
    /// that is not here with its history (#10463), as git's exit status says; never read from
    /// git's words. The one refusal a send made again whole mends.
    #[error("{}", missing_base_said(*reason, oids))]
    MissingBase { reason: Base, oids: Vec<String> },
}

/// **What of a send's base is not held** ([`Refused::MissingBase`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    /// A commit the bundle names as its prerequisite.
    Prerequisite,
    /// An object of a prerequisite commit's tree, the commit itself held.
    Objects,
    /// A commit a ref names that no bundle carried, or what it stands on (#10463).
    History,
}

/// How many commits a missing base's sentence names: [`Refused::MissingBase`]'s `oids` carry
/// every one.
const BASES_NAMED: usize = 2;

pub(crate) fn missing_base_said(reason: Base, oids: &[String]) -> String {
    let named = match oids {
        [one] => one.clone(),
        _ => {
            let first = oids[..oids.len().min(BASES_NAMED)].join(", ");
            let more = oids.len().saturating_sub(BASES_NAMED);
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            format!("{} commits ({first}{more})", oids.len())
        }
    };
    match (reason, oids.len()) {
        (Base::History, _) => {
            format!("{named} is not there with its history, so nothing was moved onto it")
        }
        (Base::Prerequisite, _) => format!(
            "the runner does not hold {named}, which the bundle needs, so nothing was taken"
        ),
        (Base::Objects, 1) => format!(
            "the runner holds {named} without all of its files, which the bundle needs, so \
             nothing was taken"
        ),
        (Base::Objects, _) => format!(
            "the runner holds {named} without all of their files, which the bundle needs, so \
             nothing was taken"
        ),
    }
}

fn not_allowed(why: impl Into<String>) -> Refused {
    Refused::NotAllowed(why.into())
}

fn git_failed(what: &str, ran: &git::Run) -> Refused {
    let said = ran.err.trim();
    Refused::Git(if said.is_empty() {
        format!("git could not {what}")
    } else {
        format!("git could not {what}: {said}")
    })
}

fn git_missing(why: git::GitUnavailable) -> Refused {
    Refused::Git(why.to_string())
}

/// **Whether `name` is a ref a transfer may carry**: a branch (`refs/heads/…`) or a branch's
/// snapshot (`refs/purlis/snapshots/…`), as git spells one (`git check-ref-format`'s rules, a
/// `..` among them), and never `HEAD` or any other ref.
pub fn carried(name: &str) -> Result<(), Refused> {
    let refused = || {
        not_allowed(format!(
            "`{name}` is not a branch or a branch's snapshot, so no code was moved under it"
        ))
    };
    let Some(branch) = name
        .strip_prefix(HEADS)
        .or_else(|| name.strip_prefix(SNAPSHOTS))
    else {
        return Err(refused());
    };
    if branch.is_empty() || branch == UNBORN || !ref_format_ok(name) {
        return Err(refused());
    }
    Ok(())
}

/// `git check-ref-format`'s rules, read here so no git is asked about a name a peer sent: no
/// part that starts with a dot or ends with `.lock`, no `..`, no `@{`, no control character, no
/// space or any of `~^:?*[\`, no `//`, and no end in `/` or `.`.
fn ref_format_ok(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with('/')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("@{")
        && !name.contains("//")
        && name != "@"
        && name.chars().all(|c| {
            !c.is_control() && !matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}

/// Whether `oid` is a full object name: forty lower-case hexadecimal digits.
fn an_oid(oid: &str) -> bool {
    oid.len() == 40 && oid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `repo` configures a remote of `name` (`remote.<name>.*`), told apart without regard
/// to case: a pool of that name would write over that remote's refs, and on a file system that
/// ignores case, over one whose name differs from it in case alone.
fn a_remote_of(repo: &Path, name: &str) -> bool {
    let Ok(listed) = run(
        repo,
        &["config", "--name-only", "--get-regexp", "^remote\\."],
    ) else {
        // What the repository configures cannot be read: it is taken to have such a remote.
        return true;
    };
    listed.out.lines().any(|key| {
        key.strip_prefix("remote.")
            .and_then(|rest| rest.rsplit_once('.'))
            .is_some_and(|(remote, _)| remote.eq_ignore_ascii_case(name))
    })
}

/// Whether `pool` is a name a remote ref may be kept under, `refs/remotes/<pool>/`: a pool's, or a
/// chat's fresh runner's, `<pool>/fresh-<hash>` (#4569).
fn pool_ok(pool: &str) -> bool {
    let of = match pool.split_once('/') {
        Some((of, runner)) if a_fresh_runner(runner) => of,
        _ => pool,
    };
    crate::contain::workspace_name_ok(of) && ref_format_ok(&format!("refs/remotes/{pool}/x"))
}

/// Whether `name` is a chat's fresh runner's name under its pool,
/// [`crate::runners::ClusterKept::runner_name`]: `fresh-` and sixteen hex digits.
fn a_fresh_runner(name: &str) -> bool {
    name.strip_prefix("fresh-")
        .is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Whether `branch`, as it reads under `refs/remotes/<pool>/`, is one a chat's fresh runner left
/// there (#4569). **Those outlive their runner**: no fetch of the pool's own runner writes over
/// one or removes one, since that runner never had it.
fn of_a_fresh_runner(branch: &str) -> bool {
    branch
        .split_once('/')
        .is_some_and(|(runner, _)| a_fresh_runner(runner))
}

/// **What a fresh runner left in `repo` that this machine holds anyway goes** (#4569), so a task
/// leaves only the branches with work of their own: its copy of `main` does not stay for ever.
/// A branch with any commit no branch here has stays, for the person to take. `runner` is
/// `<pool>/fresh-<hash>`. Run as its runner goes, once its last fetch has come.
pub fn keep_only_whats_new(repo: &Path, runner: &str) -> Result<(), Refused> {
    if !pool_ok(runner) || !a_repository(repo) {
        return Ok(());
    }
    for kept in refs_under(repo, &[format!("refs/remotes/{runner}/").as_str()])? {
        let new = run(
            repo,
            &[
                "rev-list",
                "--max-count=1",
                &kept.oid,
                "--not",
                "--branches",
            ],
        )?;
        if !new.ok() {
            return Err(git_failed("read a runner's branch", &new));
        }
        if new.out.trim().is_empty() {
            let ran = run(repo, &["update-ref", "-d", &kept.name])?;
            if !ran.ok() {
                return Err(git_failed("remove a branch this machine holds", &ran));
            }
        }
    }
    Ok(())
}

/// **The folder of a project's repository a transfer is for**: `repo` is empty for the
/// project's own, or `workspaces/<workspace>/<repo>` in it, each name one purlis takes, and no
/// folder from the project down to it a link. Answered whether or not it is there yet.
///
/// `workspaces/<workspace>/<repo>` names the repo, not its folder: which of a workspace's two
/// places the clone is in is each machine's own (ADR 0114), so it is answered here, by
/// [`crate::repofolder::folder`].
pub fn repo_in(project: &Path, repo: &str) -> Result<PathBuf, Refused> {
    let refused = || not_a_repo_in(repo);
    let at = match repo.split('/').collect::<Vec<_>>().as_slice() {
        [""] => project.to_path_buf(),
        ["workspaces", workspace, name]
            if crate::contain::workspace_name_ok(workspace)
                && crate::contain::repo_name_ok(name) =>
        {
            crate::repofolder::folder(project, workspace, name).map_err(|_| refused())?
        }
        _ => return Err(refused()),
    };
    reached_through_no_link(project, repo, at)
}

/// **The folder a repository new to this machine is made in** for a transfer (#5534):
/// `workspaces/<workspace>/<repo>` names it, and it goes where every new clone goes,
/// [`crate::repofolder::new_folder`], whatever is at the old place. Refused for the project's
/// own, which is never new, for a name no new repo may have, and where no new repo can go, in
/// [`crate::repofolder::new_folder`]'s words. No folder from the project down to it a link.
pub fn new_repo_in(project: &Path, repo: &str) -> Result<PathBuf, Refused> {
    let at = match repo.split('/').collect::<Vec<_>>().as_slice() {
        ["workspaces", workspace, name] if crate::contain::workspace_name_ok(workspace) => {
            crate::repofolder::new_folder(project, workspace, name).map_err(|why| match why {
                crate::repofolder::Refused::RepoNamedRepos { .. }
                | crate::repofolder::Refused::ReposNotAFolder { .. } => {
                    not_allowed(why.to_string())
                }
                _ => not_a_repo_in(repo),
            })?
        }
        _ => return Err(not_a_repo_in(repo)),
    };
    reached_through_no_link(project, repo, at)
}

fn not_a_repo_in(repo: &str) -> Refused {
    not_allowed(format!(
        "`{repo}` is not a repository's folder in the project, so no code was moved there"
    ))
}

/// `at`, where no folder from `project` down to it is a link: a chat could put one there to send
/// a transfer elsewhere.
fn reached_through_no_link(project: &Path, repo: &str, at: PathBuf) -> Result<PathBuf, Refused> {
    let refused = || not_a_repo_in(repo);
    let mut walked = project.to_path_buf();
    for part in at
        .strip_prefix(project)
        .map_err(|_| refused())?
        .components()
    {
        walked.push(part);
        match std::fs::symlink_metadata(&walked) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(refused()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err(refused()),
        }
    }
    Ok(at)
}

/// **The clones `project` holds in `workspace`** (1.51, #3811): the folder name of each
/// repository the workspace holds, in `repos/` or at its root ([`crate::repofolder::holdings`],
/// #5371), sorted. Only a folder reached through no link, with a name a repository's folder may
/// have ([`repo_in`]) and not one the workspace keeps for its own
/// ([`crate::contain::workspace_keeps`]), that is a repository on a branch with a commit: a repo,
/// or a linked worktree at the root, as before. Each is at
/// [`crate::repofolder::folder`] of its name. None where the workspace has no folder. Refused for
/// a name no workspace has, and for a workspace reached through a link.
pub fn clones_in(project: &Path, workspace: &str) -> Result<Vec<String>, Refused> {
    if !crate::contain::workspace_name_ok(workspace) {
        return Err(not_allowed(format!(
            "`{workspace}` is not a workspace's name, so no clone of it was named"
        )));
    }
    let workspaces = project.join("workspaces");
    let folder = workspaces.join(workspace);
    for walked in [&workspaces, &folder] {
        match std::fs::symlink_metadata(walked) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(not_allowed(format!(
                    "workspace {workspace} is not a folder in the project, so no clone of it was \
                     named"
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(Refused::Git(format!(
                    "workspace {workspace}'s folder could not be read: {e}"
                )));
            }
        }
    }
    let walked = crate::repofolder::holdings(project, workspace).map_err(|e| match e {
        crate::repofolder::Trouble::Outside(_) => not_allowed(format!(
            "workspace {workspace} is not a folder in the project, so no clone of it was named"
        )),
        crate::repofolder::Trouble::Unreadable { why, .. } => Refused::Git(format!(
            "workspace {workspace}'s folder could not be read: {why}"
        )),
    })?;
    // A linked worktree only at the root, as before: one in `repos/` is not where
    // [`crate::repofolder::folder`] of its name answers, so a move would act on another folder.
    // Never a name twice either: a root folder beside a repo of its name in `repos/` is
    // `shadowed`, not one of `others`.
    let linked = walked.others.iter().filter(|row| {
        row.git == crate::repofolder::Git::File
            && row.layout == crate::repofolder::Layout::Root
            && crate::repofolder::name_ok(&row.repo.name)
    });
    let mut clones: Vec<String> = walked
        .repos
        .iter()
        .chain(linked)
        // Only one whose work a move can give: on a branch with a commit ([`work_of`]). One
        // on no branch, or none yet, stays where it is, as before 1.51.
        .filter(|row| current_branch(&row.repo.path).is_some())
        .map(|row| row.repo.name.clone())
        .collect();
    clones.sort();
    Ok(clones)
}

/// The longest `origin` URL a clone is named or given with (#3985): far past any forge's
/// address, so no runner fills a clone's configuration, or the chat's tab, with one.
const ORIGIN_MOST: usize = 2048;

/// `url`, where it is one a clone is given as its `origin` (#3985): a forge's HTTPS or SSH
/// address with no sign-in in it, held to the rules a URL pasted here is held to
/// ([`crate::getproject::ProjectUrl::parse`]: no other transport, no local path, no token and
/// nothing git or ssh would read as an option), exactly as it is, and within [`ORIGIN_MOST`].
/// Nor an `ssh://` user name ssh could read as an option, which those rules leave to git, a
/// scheme git would hand a remote helper of that spelling (`HTTPS://`), any character but ASCII
/// letters, digits and `-._~:/@+`, or a leading `~` a shell would expand: the chat's tab shows
/// the host it reaches as it is, and a shell takes the command it offers as it is.
fn forge_url(url: &str) -> Option<&str> {
    (url.len() <= ORIGIN_MOST
        && !url.starts_with('~')
        && url
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~:/@+".contains(&byte))
        && (url.starts_with("https://") || url.starts_with("ssh://") || !url.contains("://"))
        && !url.contains("://-")
        && crate::getproject::ProjectUrl::parse(url).is_ok_and(|parsed| parsed.as_str() == url))
    .then_some(url)
}

/// **Where each of `repos`, clones `project` holds in `workspace`, came from** (1.54, #3985):
/// the `origin` URL of each one's own configuration, by its folder name, as its git keeps it
/// (no included file read, no `insteadOf` applied), and only where it is a forge's address
/// with no sign-in in it ([`forge_url`]). Nothing for a name that is not one of its clones
/// ([`clones_in`]), nor for one whose `.git` is not a folder of its own with a config file in it.
pub fn origins_in(
    project: &Path,
    workspace: &str,
    repos: &[String],
) -> std::collections::BTreeMap<String, String> {
    let Ok(clones) = clones_in(project, workspace) else {
        return std::collections::BTreeMap::new();
    };
    clones
        .into_iter()
        .filter(|clone| repos.contains(clone))
        .filter_map(|clone| {
            let folder = crate::repofolder::folder(project, workspace, &clone).ok()?;
            Some((clone, folder))
        })
        // Only a clone's own `.git` folder, and its own config file in it: never one reached
        // through a link, named by a `.git` file or shared through `commondir`, which would
        // read another repository's configuration.
        .filter(|(_, folder)| {
            let git = folder.join(".git");
            std::fs::symlink_metadata(&git).is_ok_and(|meta| meta.is_dir())
                && std::fs::symlink_metadata(git.join("config")).is_ok_and(|meta| meta.is_file())
        })
        .filter_map(|(clone, folder)| {
            let ran = run(
                &folder,
                &[
                    "config",
                    "--file",
                    ".git/config",
                    "--no-includes",
                    "--get",
                    "remote.origin.url",
                ],
            )
            .ok()
            .filter(git::Run::ok)?;
            let url = forge_url(ran.out.strip_suffix('\n').unwrap_or(&ran.out))?.to_owned();
            Some((clone, url))
        })
        .collect()
}

/// **The `origin` the runner's clone had, as the person may give a clone made fresh from its
/// work** (#3985): never written into the clone, only offered on the chat's tab with the one
/// command that adds it, so a remote a runner named is the person's own act, never one a save
/// pushes to on its own. Only a forge's address with no sign-in in it ([`forge_url`]), in
/// characters a shell takes as they are, a runner's word being held to the rules every URL
/// here is. Refused where `pool` keeps its branches under `refs/remotes/origin/`.
pub fn offered_origin(pool: &str, url: &str) -> Result<String, Refused> {
    if forge_url(url).is_none() {
        return Err(not_allowed(
            "the runner's clone named an origin that is not a forge's HTTPS or SSH address with \
             no sign-in in it",
        ));
    }
    if pool.eq_ignore_ascii_case("origin") {
        return Err(not_allowed(format!(
            "pool {pool}'s branches are kept under that remote's name"
        )));
    }
    Ok(url.to_owned())
}

/// **A snapshot of `tree`'s uncommitted work**: a commit of the work tree as it is, its untracked
/// files that are not ignored included, whose parent is what `tree` has checked out. `None`
/// where nothing is uncommitted. Staged in an index of its own, so what is staged in `tree` is
/// left as it is, and with no attributes from the work tree, so no filter it names runs.
///
/// `leave_out` names folders and files, relative to the top of `tree`, that no snapshot carries,
/// changed or new: as they are committed, or not at all ([`plane_leaves_out`]). A snapshot of
/// nothing but those is none.
///
/// Nor does it carry a changed or new file a save to the forge would refuse, one with more than
/// one link, or one that cannot be read ([`keep_secrets_out`]).
pub fn snapshot(
    tree: &Path,
    scratch: &Path,
    leave_out: &[String],
) -> Result<Option<String>, Refused> {
    snapshot_leaving(tree, scratch, leave_out, &mut Vec::new())
}

/// [`snapshot`], telling `left` each changed or new file it left out as a save to the forge
/// would refuse it, as the window names them.
pub fn snapshot_leaving(
    tree: &Path,
    scratch: &Path,
    leave_out: &[String],
    left: &mut Vec<String>,
) -> Result<Option<String>, Refused> {
    let Some(written) = work_tree(tree, scratch, leave_out, left)? else {
        return Ok(None);
    };
    let committed = run(tree, &["rev-parse", "--verify", "--quiet", "HEAD^{tree}"])?;
    if committed.ok() && committed.line() == written {
        return Ok(None);
    }
    commit_work(tree, &written).map(Some)
}

/// The longest a snapshot's commit may take: it writes one commit of a tree already written.
const SNAPSHOT_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// A commit of the tree `written` on top of what `tree` has checked out: a snapshot. **Dated
/// as the commit it is on** (#7866), so the same work is the same snapshot each time it is
/// made, and a send of work the runner already holds sends nothing.
fn commit_work(tree: &Path, written: &str) -> Result<String, Refused> {
    let dated = run(tree, &["show", "-s", "--format=%ct", "HEAD"])?;
    if !dated.ok() {
        return Err(git_failed("read when the work's commit was made", &dated));
    }
    let date = format!("{} +0000", dated.line());
    let commit = git::run_with_vars(
        tree,
        &[("GIT_AUTHOR_DATE", &date), ("GIT_COMMITTER_DATE", &date)],
        &[
            "-c",
            "user.name=purlis",
            "-c",
            "user.email=purlis@localhost",
            "-c",
            "commit.gpgSign=false",
            "commit-tree",
            "-p",
            "HEAD",
            "-m",
            "purlis: uncommitted work",
            written,
        ],
        SNAPSHOT_WITHIN,
    )
    .map_err(git_missing)?;
    if !commit.ok() {
        return Err(git_failed("keep the uncommitted work", &commit));
    }
    Ok(commit.line().to_owned())
}

/// **The tree `tree`'s work tree is**, as a snapshot stages it ([`snapshot_leaving`]), or `None`
/// where nothing is uncommitted.
fn work_tree(
    tree: &Path,
    scratch: &Path,
    leave_out: &[String],
    left: &mut Vec<String>,
) -> Result<Option<String>, Refused> {
    let status = run(tree, &["status", "--porcelain", "--untracked-files=all"])?;
    if !status.ok() {
        return Err(git_failed("read the work tree", &status));
    }
    if status.out.trim().is_empty() {
        return Ok(None);
    }
    let index = scratch.join("snapshot.index");
    let _ = std::fs::remove_file(&index);
    let attr = no_attributes(tree)?;
    // An ignored name that git does not track is never staged, and git refuses a pathspec that
    // names one: only such a name goes unnamed. One git tracks is staged with its changes however
    // it is ignored, so it is left out by name. Where the repository ignores case, so does the
    // name: `Secrets` leaves out `secrets/`.
    let magic = if ignores_case(tree) {
        "top,exclude,literal,icase"
    } else {
        "top,exclude,literal"
    };
    let excluded: Vec<String> = leave_out
        .iter()
        .filter(|left| !ignored_and_untracked(tree, left))
        .map(|left| format!(":({magic}){left}"))
        .collect();
    let mut adding = vec![
        "-c",
        "core.attributesFile=/dev/null",
        attr.as_str(),
        "add",
        "--all",
        "--",
        ".",
    ];
    adding.extend(excluded.iter().map(String::as_str));
    let staged = [vec![attr.as_str(), "read-tree", "HEAD"], adding];
    for args in staged {
        let ran = git::run_with_index(tree, &index, &args).map_err(git_missing)?;
        if !ran.ok() {
            let _ = std::fs::remove_file(&index);
            return Err(git_failed("stage the uncommitted work", &ran));
        }
    }
    // What a save to the forge refuses is never sent (ADR 0078 §7, the operator's ruling of
    // 2026-10-25), nor a file with more than one link (it may be another file's, reached through
    // the tree), nor one that cannot be read: each goes as it is committed, or not at all.
    match keep_secrets_out(tree, &index) {
        Ok(kept_out) => left.extend(kept_out),
        Err(why) => {
            let _ = std::fs::remove_file(&index);
            return Err(why);
        }
    }
    let written = git::run_with_index(tree, &index, &["write-tree"]).map_err(git_missing)?;
    let _ = std::fs::remove_file(&index);
    if !written.ok() {
        return Err(git_failed("write the uncommitted work", &written));
    }
    Ok(Some(written.line().to_owned()))
}

/// Whether the repository at `tree` ignores case in its names (`core.ignorecase`), as git sets
/// it on a file system that does.
fn ignores_case(tree: &Path) -> bool {
    run(tree, &["config", "--type=bool", "--get", "core.ignorecase"])
        .is_ok_and(|ran| ran.ok() && ran.line() == "true")
}

/// Whether `name`, relative to the top of `tree`, is ignored there and git tracks nothing by it.
fn ignored_and_untracked(tree: &Path, name: &str) -> bool {
    let ignored =
        run(tree, &["check-ignore", "--quiet", "--no-index", "--", name]).is_ok_and(|ran| ran.ok());
    ignored
        && !run(
            tree,
            &[
                "ls-files",
                "--error-unmatch",
                "--",
                &format!(":(top,literal){name}"),
            ],
        )
        .is_ok_and(|ran| ran.ok())
}

/// **Takes out of the snapshot staged in `index` of `tree`** every changed or new file a save to
/// the forge refuses ([`crate::reposave::refused_as`]: a credential's name, a registry file
/// holding a token, a token or a private key in its text), every one with more than one link,
/// and every one that cannot be read as it was staged: each is staged as it is committed, or not
/// at all where it is not (ADR 0078 §7, the operator's ruling of 2026-10-25). Answers the paths
/// it left out.
fn keep_secrets_out(tree: &Path, index: &Path) -> Result<Vec<String>, Refused> {
    let changed = git::run_with_index(
        tree,
        index,
        &[
            "diff-index",
            "--cached",
            "--name-status",
            "-z",
            "--no-renames",
            "HEAD",
            "--",
        ],
    )
    .map_err(git_missing)?;
    if !changed.ok() {
        return Err(git_failed("read the uncommitted work", &changed));
    }
    let mut fields = changed.out.split('\0');
    let mut left = Vec::new();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        // A file taken out is no file sent.
        if path.is_empty() || status == "D" {
            continue;
        }
        if leaves_out(tree, index, path) {
            left.push(path.to_owned());
        }
    }
    if left.is_empty() {
        return Ok(left);
    }
    let pathspecs: Vec<String> = left
        .iter()
        .map(|path| format!(":(top,literal){path}"))
        .collect();
    let mut args = vec!["reset", "--quiet", "HEAD", "--"];
    args.extend(pathspecs.iter().map(String::as_str));
    let ran = git::run_with_index(tree, index, &args).map_err(git_missing)?;
    if !ran.ok() {
        return Err(git_failed("leave the credential files out", &ran));
    }
    Ok(left)
}

/// Whether the changed or new file `path`, staged in `index` of `tree`, is left out of a
/// snapshot: one a save refuses, one with more than one link, or one whose staged text or whose
/// file cannot be read, which may have been one of those a moment ago.
fn leaves_out(tree: &Path, index: &Path, path: &str) -> bool {
    let staged = match git::run_with_index(tree, index, &["show", &format!(":0:{path}")]) {
        Ok(ran) if ran.ok() => ran,
        _ => return true,
    };
    std::fs::symlink_metadata(tree.join(path)).is_err()
        || more_than_one_link(&tree.join(path))
        || crate::reposave::refused_as(path, &staged.out).is_some()
}

/// Whether the file at `path` (not followed) has more than one link.
fn more_than_one_link(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.nlink() > 1)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The empty tree's name in `repo`'s object format.
fn empty_tree(repo: &Path) -> Result<String, Refused> {
    let ran = run(repo, &["hash-object", "-t", "tree", "--stdin"])?;
    // `hash-object --stdin` with nothing on its input names the empty tree without writing it.
    if !ran.ok() {
        return Err(git_failed("name the empty tree", &ran));
    }
    Ok(ran.line().to_owned())
}

/// The first git that reads a tree's attributes from a tree it is named (`--attr-source`).
const ATTR_SOURCE_SINCE: (u32, u32) = (2, 40);

/// **`--attr-source=` the empty tree**, the option that keeps every attribute of `repo`'s work
/// tree unread while git stages or checks out its files, so no filter it names runs. Refused in
/// a sentence where the git purlis runs is older than 2.40, which has no such option: that git
/// would refuse it in its own usage (the person's notice of 2026-11-07), and staging without it
/// would run what the work tree's attributes name.
fn no_attributes(repo: &Path) -> Result<String, Refused> {
    let ran = run(repo, &["version"])?;
    if let Some(found) = ran.ok().then(|| version_of(ran.line())).flatten()
        && found < ATTR_SOURCE_SINCE
    {
        let (binary, _) = git::git_binary();
        let named = ran.line().trim_start_matches("git version ").trim();
        return Err(Refused::Git(format!(
            "{} is git {named}, and sending code to a runner needs git {}.{} or later. Update \
             that git, then try again",
            binary.display(),
            ATTR_SOURCE_SINCE.0,
            ATTR_SOURCE_SINCE.1
        )));
    }
    Ok(format!("--attr-source={}", empty_tree(repo)?))
}

/// The major and minor version in git's answer to `git version` (`git version 2.39.3 (Apple
/// Git-143)`, `git version 2.45.1.windows.1`), or `None` where it names none.
fn version_of(said: &str) -> Option<(u32, u32)> {
    let number = said
        .strip_prefix("git version ")?
        .split_whitespace()
        .next()?;
    let mut parts = number.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// **What no snapshot of a project's own repository carries**: purlis's state folder, where its
/// vaults and this machine's sessions are, and the local settings file, under each of their
/// names. Neither belongs on another machine, ignored by the project's `.gitignore` or not.
pub fn plane_leaves_out() -> Vec<String> {
    crate::names::STATE_DIR
        .spellings()
        .chain(crate::names::LOCAL_SETTINGS.spellings())
        .map(str::to_owned)
        .collect()
}

/// What [`bundle`] made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bundled {
    /// The bundle is at the path it was asked for.
    Wrote,
    /// The other end has every commit already: there is nothing to send.
    Nothing,
}

/// **Bundle `refs` of `repo` into `into`**, leaving out every commit `have` reaches that `repo`
/// holds: the other end's refs, which it already has. Each ref is named by its name in `repo`.
pub fn bundle(
    repo: &Path,
    refs: &[&str],
    have: &[String],
    into: &Path,
) -> Result<Bundled, Refused> {
    let into = into
        .to_str()
        .ok_or_else(|| Refused::Git("the bundle's path is not text".into()))?;
    let mut args: Vec<String> = vec![
        "bundle".into(),
        "create".into(),
        "--quiet".into(),
        into.into(),
    ];
    args.extend(refs.iter().map(|name| (*name).to_owned()));
    let known: Vec<&String> = have.iter().filter(|oid| a_held_commit(repo, oid)).collect();
    if !known.is_empty() {
        args.push("--not".into());
        args.extend(known.into_iter().cloned());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = git::run_untimed(repo, &args).map_err(git_missing)?;
    if ran.ok() {
        return Ok(Bundled::Wrote);
    }
    if ran.err.contains("empty bundle") {
        let _ = std::fs::remove_file(into);
        return Ok(Bundled::Nothing);
    }
    Err(git_failed("bundle the code", &ran))
}

/// What the desktop sends of one branch: the refs a `take_code` names, and whether the bundle
/// has anything in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub refs: Vec<Ref>,
    pub bundled: Bundled,
    /// The changed or new files the snapshot left out, as a save to the forge would refuse them
    /// ([`snapshot_leaving`]): what the window names.
    pub left_out: Vec<String>,
    /// The commits the bundle carries without their parents, which the runner records as cut
    /// before it takes it ([`Cut::Tips`]): none for a bundle of the whole history.
    pub shallow: Vec<String>,
}

/// **The desktop bundles `branch` of `repo` for a runner**, into `into`: the branch as it is
/// committed and, where `tree` (the work tree it is checked out in) has uncommitted work, a
/// snapshot of it as `refs/purlis/snapshots/<branch>` ([`snapshot`]), leaving out what `have`
/// reaches. The snapshot's ref is kept in `repo` only while the bundle is made. The branch
/// itself, the work tree and its index are left as they are.
pub fn bundle_branch(
    repo: &Path,
    tree: Option<(&Path, &[String])>,
    branch: &str,
    have: &[String],
    into: &Path,
    scratch: &Path,
) -> Result<Sent, Refused> {
    bundle_branch_as(repo, tree, branch, have, into, scratch, Cut::Whole)
}

/// [`bundle_branch`], cut as `cut` says where it stands on nothing the runner holds
/// ([`shallow`]).
fn bundle_branch_as(
    repo: &Path,
    tree: Option<(&Path, &[String])>,
    branch: &str,
    have: &[String],
    into: &Path,
    scratch: &Path,
    cut: Cut,
) -> Result<Sent, Refused> {
    let head = format!("{HEADS}{branch}");
    carried(&head)?;
    let at = run(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{head}^{{commit}}"),
        ],
    )?;
    if !at.ok() {
        return Err(not_allowed(format!(
            "there is no branch {branch} here, so nothing was sent"
        )));
    }
    let mut refs = vec![Ref {
        name: head.clone(),
        oid: at.line().to_owned(),
    }];
    let mut left_out = Vec::new();
    let snapshot = match tree {
        Some((tree, leave_out)) => snapshot_leaving(tree, scratch, leave_out, &mut left_out)?,
        None => None,
    };
    let kept = format!("{SNAPSHOTS}{branch}");
    if let Some(oid) = &snapshot {
        let ran = run(repo, &["update-ref", &kept, oid])?;
        if !ran.ok() {
            return Err(git_failed("keep the snapshot for its bundle", &ran));
        }
        refs.push(Ref {
            name: kept.clone(),
            oid: oid.clone(),
        });
    }
    let names: Vec<&str> = refs.iter().map(|one| one.name.as_str()).collect();
    let bundled = shallow::bundle_as(repo, &names, have, into, scratch, cut);
    if snapshot.is_some() {
        let _ = run(repo, &["update-ref", "-d", &kept]);
    }
    let (bundled, shallow) = bundled?;
    Ok(Sent {
        refs,
        bundled,
        left_out,
        shallow,
    })
}

/// **Whether a head the runner named is a commit `repo` holds** (#9364): a full commit id, and
/// one of `repo`'s. Anything else the runner answers, such as `HEAD` or a ref name, is no head.
pub fn a_held_commit(repo: &Path, oid: &str) -> bool {
    an_oid(oid) && holds_commit(repo, oid)
}

/// Whether `repo` holds commit `oid`.
fn holds_commit(repo: &Path, oid: &str) -> bool {
    run(repo, &["cat-file", "-e", &format!("{oid}^{{commit}}")]).is_ok_and(|ran| ran.ok())
}

/// **The commits a bundle at `path` needs, its prerequisites** (#9345): read from the bundle's own
/// header, as git's bundle format writes it (a `-` line each, before the blank line that ends
/// it), never from what git says of it. Only full commit names are read.
fn prerequisites_of(path: &Path) -> Result<Vec<String>, Refused> {
    let mut needs = prerequisite_lines(path)?;
    needs.retain(|oid| an_oid(oid));
    Ok(needs)
}

/// What each prerequisite line of the bundle at `path` names, whether a full commit name or not.
fn prerequisite_lines(path: &Path) -> Result<Vec<String>, Refused> {
    use std::io::BufRead;
    let unread = |why: std::io::Error| Refused::Git(format!("the bundle could not be read: {why}"));
    let mut lines =
        std::io::BufReader::new(std::fs::File::open(path).map_err(unread)?).split(b'\n');
    let mut needs = Vec::new();
    while let Some(line) = lines.next().transpose().map_err(unread)? {
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix(b"-") {
            let oid = rest.split(|byte| *byte == b' ').next().unwrap_or_default();
            needs.push(String::from_utf8_lossy(oid).into_owned());
        }
    }
    Ok(needs)
}

/// **Whether `repo` holds the base a bundle at `path` was cut against** (#9345, D8.8 of #9337):
/// each prerequisite commit, and every object of its tree, which git takes a bundle without and
/// then cannot check out. Each is git's exit status alone. Refused
/// [`Refused::MissingBase`] where not, naming the commits.
pub(crate) fn base_held(repo: &Path, path: &Path) -> Result<(), Refused> {
    let needs = prerequisites_of(path)?;
    // One git process where the base is whole, which is every send that lands; each commit is
    // asked apart only where it is not, to name the ones that are short.
    if needs.is_empty() || whole(repo, &needs)? {
        return Ok(());
    }
    let lacks: Vec<String> = needs
        .iter()
        .filter(|oid| !holds_commit(repo, oid))
        .cloned()
        .collect();
    if !lacks.is_empty() {
        return Err(Refused::MissingBase {
            reason: Base::Prerequisite,
            oids: lacks,
        });
    }
    objects_refused(objects_short(repo, &needs))
}

/// The refusal of a base whose commits are all held, `short` naming those whose own objects are
/// not.
fn objects_refused(short: Vec<String>) -> Result<(), Refused> {
    // The walk over all of them failed and each commit's own passed: none is short, so nothing
    // is refused as one that holds "0 commits" (review of #9532).
    if short.is_empty() {
        return Ok(());
    }
    Err(Refused::MissingBase {
        reason: Base::Objects,
        oids: short,
    })
}

/// Whether `repo` holds each of `oids` and every object its tree names, and none of its
/// history: what a bundle's deltas may stand on. git's exit status alone.
fn whole(repo: &Path, oids: &[String]) -> Result<bool, Refused> {
    let mut args = vec!["rev-list", "--objects", "--no-walk", "--quiet"];
    args.extend(oids.iter().map(String::as_str));
    Ok(run(repo, &args)?.ok())
}

/// **Whether `repo` holds `oids` with all they stand on** (#10463): each commit and its files,
/// down to the first commit or to one recorded as cut. git's own check of what a fetch brought:
/// what a ref reaches is there already, and the rest is walked. [`holds_commit`] says less, as git
/// keeps what a refused bundle carried, without what it stood on. False where one is a tree, a
/// blob or a tag: the walk passes each, and none is a commit a branch may name.
fn holds_with_history(repo: &Path, oids: &[&str]) -> Result<bool, Refused> {
    if oids.is_empty() {
        return Ok(true);
    }
    if !oids.iter().all(|oid| an_oid(oid)) || !all_commits(repo, oids) {
        return Ok(false);
    }
    let mut args = vec!["rev-list", "--objects", "--quiet"];
    args.extend(oids);
    args.extend(["--not", "--all"]);
    Ok(run(repo, &args)?.ok())
}

/// Of `oids`, those `repo` does not hold with their history ([`holds_with_history`]). One walk
/// where it holds them all, as each walk reads every ref; each is asked apart only where not.
fn without_history(repo: &Path, oids: &[&str]) -> Result<Vec<String>, Refused> {
    let mut lacks: Vec<String> = Vec::new();
    if !holds_with_history(repo, oids)? {
        for oid in oids {
            // A branch and its snapshot may name the same commit: it is named once.
            if !lacks.iter().any(|one| one == oid) && !holds_with_history(repo, &[*oid])? {
                lacks.push((*oid).to_owned());
            }
        }
    }
    Ok(lacks)
}

/// Refused [`Refused::MissingBase`] unless `repo` holds each of `refs`' commits with its history,
/// before a ref is moved onto one that no bundle carried.
fn history_held(repo: &Path, refs: &[&Ref]) -> Result<(), Refused> {
    let oids: Vec<&str> = refs.iter().map(|one| one.oid.as_str()).collect();
    let lacks = without_history(repo, &oids)?;
    if lacks.is_empty() {
        return Ok(());
    }
    Err(Refused::MissingBase {
        reason: Base::History,
        oids: lacks,
    })
}

/// Of `oids`, the commits `repo` holds without every object of their trees.
fn objects_short(repo: &Path, oids: &[String]) -> Vec<String> {
    oids.iter()
        .filter(|oid| !whole(repo, std::slice::from_ref(*oid)).unwrap_or(false))
        .cloned()
        .collect()
}

/// The refs a bundle at `path` carries, as `repo`'s git reads them.
fn heads_of(repo: &Path, path: &Path) -> Result<Vec<Ref>, Refused> {
    let path = path
        .to_str()
        .ok_or_else(|| Refused::Git("the bundle's path is not text".into()))?;
    let ran = run(repo, &["bundle", "list-heads", path])?;
    if !ran.ok() {
        return Err(git_failed("read the bundle", &ran));
    }
    Ok(ran
        .out
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(oid, name)| Ref {
            name: name.to_owned(),
            oid: oid.to_owned(),
        })
        .collect())
}

/// **Brings what the bundle at `path` carries of `heads` into `repo`, with no ref moved**
/// ([`FETCHES_WITH`]), and refuses it where one of them is no commit ([`only_commits`]). git
/// itself refuses a file or a folder under `refs/heads/` alone, and only as it moves the ref.
/// [`move_refs`] moves the refs after. `what` is what a failure says git could not do.
fn bring_commits(repo: &Path, path: &Path, heads: &[&Ref], what: &str) -> Result<(), Refused> {
    let path = text_of(path)?;
    let mut args: Vec<&str> = FETCHES_WITH.to_vec();
    args.extend([
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-recurse-submodules",
        path.as_str(),
    ]);
    args.extend(heads.iter().map(|head| head.name.as_str()));
    let ran = git::run_network(repo, None, &args).map_err(git_missing)?;
    if !ran.ok() {
        return Err(git_failed(what, &ran));
    }
    only_commits(repo, heads)
}

/// Refused unless each of `heads`, which a bundle brought into `repo`, is itself a commit: a
/// file, a folder or a tag is nothing a branch or a snapshot may stand at (#10490).
fn only_commits(repo: &Path, heads: &[&Ref]) -> Result<(), Refused> {
    let oids: Vec<&str> = heads.iter().map(|head| head.oid.as_str()).collect();
    // One git where all are commits, which is every honest bundle; each apart only to name one.
    if all_commits(repo, &oids) {
        return Ok(());
    }
    match heads.iter().find(|head| !all_commits(repo, &[&head.oid])) {
        Some(head) => Err(not_allowed(format!(
            "the bundle carries `{}` at what is no commit, so nothing was taken from it",
            head.name
        ))),
        None => Ok(()),
    }
}

/// Moves each ref of `moves` to the commit beside it, all of them or none.
fn move_refs(repo: &Path, moves: &[(String, &str)], what: &str) -> Result<(), Refused> {
    if moves.is_empty() {
        return Ok(());
    }
    // `-z`: a ref's name may hold a quote, which a line would have to escape. The empty last
    // field is no old value to hold the ref to.
    let asked: String = moves
        .iter()
        .map(|(name, oid)| format!("update {name}\0{oid}\0\0"))
        .collect();
    let ran = git::run_with_input(
        repo,
        &["update-ref", "-z", "--stdin"],
        asked.into_bytes(),
        git::READ,
    )
    .map_err(git_missing)?;
    if ran.code == Some(0) {
        return Ok(());
    }
    Err(Refused::Git(format!(
        "git could not {what}: {}",
        String::from_utf8_lossy(&ran.err).trim()
    )))
}

/// **The runner takes `refs` into `repo`** (`take_code`): from the bundle at `bundle` where the
/// desktop sent one, else from the commits `repo` holds with their history. Every ref named must be
/// one [`carried`] takes, at a full commit name; a bundle may carry those refs and no other, each
/// at the commit named; and a branch checked out in one of `repo`'s work trees is never moved
/// under it. `repo` is made where it is not there yet, a repository with no hook and no branch of
/// its own. Answers every branch and snapshot `repo` holds after it.
///
/// **`checkout`**, a branch among `refs`, is checked out in `repo`'s own work tree where nothing
/// is checked out there yet, with the uncommitted work of the branch's snapshot where `refs`
/// carries one ([`check_out_fresh`]). A repository with something checked out is never checked
/// out again, and a branch one of its work trees has checked out is never moved, so a runner
/// chat's work there is kept.
pub fn receive(
    repo: &Path,
    bundle: Option<&Path>,
    refs: &[Ref],
    checkout: Option<&str>,
) -> Result<Vec<Ref>, Refused> {
    receive_as(repo, bundle, refs, checkout, &[])
}

/// [`receive`], recording `cut`, the commits the bundle carries without their parents, in the
/// repository's `shallow` file before it is taken, and taking those lines out again where the take
/// is refused ([`shallow`]).
fn receive_as(
    repo: &Path,
    bundle: Option<&Path>,
    refs: &[Ref],
    checkout: Option<&str>,
    cut: &[String],
) -> Result<Vec<Ref>, Refused> {
    shallow::named_well(cut)?;
    let checking_out = match checkout {
        Some(name) => {
            let branch = refs
                .iter()
                .find(|one| one.name == name && name.starts_with(HEADS))
                .ok_or_else(|| {
                    not_allowed(format!(
                        "`{name}` is not a branch this transfer names, so nothing was checked out"
                    ))
                })?;
            let snapshot = name
                .strip_prefix(HEADS)
                .map(|branch| format!("{SNAPSHOTS}{branch}"))
                .and_then(|kept| refs.iter().find(|one| one.name == kept));
            Some((branch.name.clone(), snapshot.map(|one| one.oid.clone())))
        }
        None => None,
    };
    for one in refs {
        carried(&one.name)?;
        if !an_oid(&one.oid) {
            return Err(not_allowed(format!(
                "`{}` is not a commit's full name, so no code was moved under {}",
                one.oid, one.name
            )));
        }
    }
    made(repo)?;
    // A branch a work tree of the runner's has checked out is the runner chat's own now: it is
    // left as it is, whatever the desktop sends of it.
    let checked_out = checked_out_in(repo)?;
    let carried_by_bundle = match bundle {
        Some(path) => {
            let heads = heads_of(repo, path)?;
            for head in &heads {
                if !refs.contains(head) {
                    return Err(not_allowed(format!(
                        "the bundle carries `{}`, which was not named, so no code was taken from it",
                        head.name
                    )));
                }
            }
            let taken: Vec<&Ref> = heads
                .iter()
                .filter(|head| !checked_out.contains(&head.name))
                .collect();
            if !taken.is_empty() {
                // Its base is stood on only where something is fetched (review of #9526).
                base_held(repo, path)?;
                let recorded = shallow::record(repo, cut)?;
                let moved = bring_commits(repo, path, &taken, "take the bundle").and_then(|()| {
                    // Read again: a long bundle leaves a chat the time to check a branch out,
                    // and one it did is its own now.
                    let checked_out = checked_out_in(repo)?;
                    let moves: Vec<(String, &str)> = taken
                        .iter()
                        .filter(|head| !checked_out.contains(&head.name))
                        .map(|head| (head.name.clone(), head.oid.as_str()))
                        .collect();
                    move_refs(repo, &moves, "take the bundle")
                });
                recorded.ended(repo, moved.is_ok());
                moved?;
            }
            heads
        }
        None => Vec::new(),
    };
    let not_sent: Vec<&Ref> = refs
        .iter()
        .filter(|one| !carried_by_bundle.contains(one) && !checked_out.contains(&one.name))
        .collect();
    history_held(repo, &not_sent)?;
    for one in not_sent {
        let ran = run(repo, &["update-ref", &one.name, &one.oid])?;
        if !ran.ok() {
            return Err(git_failed(&format!("move {}", one.name), &ran));
        }
    }
    if let Some((branch, uncommitted)) = checking_out {
        check_out_fresh(repo, &branch, uncommitted.as_deref())?;
    }
    held_refs(repo)
}

/// **Check `repo`'s own work tree out on `branch`, where nothing is checked out there yet**, with
/// `uncommitted`'s files written over it as uncommitted work: changed files changed, new ones
/// untracked, deleted ones gone. No attribute from the tree is read, so no filter it names runs.
/// A repository with a commit checked out is left as it is. HEAD names `branch` only once the
/// tree and the uncommitted work are both written, so a take that dies between the two leaves
/// HEAD unborn and the next take does both again (#9350).
pub fn check_out_fresh(
    repo: &Path,
    branch: &str,
    uncommitted: Option<&str>,
) -> Result<(), Refused> {
    if !branch.starts_with(HEADS) {
        return Err(not_allowed(format!(
            "`{branch}` is not a branch to check out"
        )));
    }
    let alone = one_check_out_at_a_time(repo)?;
    let git = |args: &[&str]| run_alone(repo, &alone, args);
    let checked_out = git(&["rev-parse", "--verify", "--quiet", "HEAD"])?;
    if checked_out.ok() {
        return Ok(());
    }
    clear_what_a_killed_git_left(repo)?;
    let attr = no_attributes(repo)?;
    let quiet = ["-c", "core.attributesFile=/dev/null", attr.as_str()];
    let commit = format!("{branch}^{{commit}}");
    let mut args: Vec<&str> = quiet.to_vec();
    args.extend(["read-tree", "--reset", "-u", commit.as_str()]);
    let ran = git(&args)?;
    if !ran.ok() {
        return Err(git_failed("check the code out", &ran));
    }
    #[cfg(any(test, feature = "test-support"))]
    dies_here_in_a_test(repo, DiesAt::BeforeRestore)?;
    if let Some(uncommitted) = uncommitted {
        // The index first names every file of the branch and of the snapshot, in one write, so
        // each file the restore writes is one the index tracks: a take that dies from here until
        // the index goes back to the branch leaves none that the next take's `read-tree --reset
        // -u` would not remove (#9350).
        let mut args: Vec<&str> = quiet.to_vec();
        args.extend(["read-tree", commit.as_str(), uncommitted]);
        let ran = git(&args)?;
        if !ran.ok() {
            return Err(git_failed("put the uncommitted work back", &ran));
        }
        let source = format!("--source={uncommitted}");
        let mut args: Vec<&str> = quiet.to_vec();
        args.extend(["restore", source.as_str(), "--worktree", "--", ":/"]);
        let ran = git(&args)?;
        if !ran.ok() {
            return Err(git_failed("put the uncommitted work back", &ran));
        }
        #[cfg(any(test, feature = "test-support"))]
        dies_here_in_a_test(repo, DiesAt::AfterRestore)?;
        // The index back to the branch alone, so the snapshot's work is uncommitted again and
        // its new files untracked.
        let mut args: Vec<&str> = quiet.to_vec();
        args.extend(["read-tree", commit.as_str()]);
        let ran = git(&args)?;
        if !ran.ok() {
            return Err(git_failed("put the uncommitted work back", &ran));
        }
        // An index read from a tree knows no file's times: git learns them here, so plumbing a
        // chat runs sees only the snapshot's changes, as `moving.rs`'s move does.
        let _ = git(&["update-index", "-q", "--refresh"]);
    }
    // HEAD is born last (#9350): a take that dies before this leaves it unborn, so the next take
    // checks the tree out again and puts the uncommitted work back. One window is left: a take
    // that dies after the index went back to the branch and before this leaves the snapshot's
    // new files untracked, and a redo whose snapshot dropped one keeps it (#9533).
    let ran = git(&["symbolic-ref", "HEAD", branch])?;
    if !ran.ok() {
        return Err(git_failed("check the code out", &ran));
    }
    Ok(())
}

/// **No two check-outs into `repo` at once, in this process or another** (#9350): an `flock` on
/// its `.git`, which the kernel lets go of only once no process holds a descriptor of it. Every
/// git a check-out runs is handed one ([`run_alone`]), so the lock lasts for as long as this
/// process or any of those gits lives: a git that outlives a killed `purlis serve` keeps the
/// next take out until it ends. No file is made for it.
#[cfg(unix)]
fn one_check_out_at_a_time(repo: &Path) -> Result<crate::filelock::Held, Refused> {
    let git = std::fs::File::open(repo.join(".git"))
        .map_err(|why| Refused::Git(format!("the repository could not be opened: {why}")))?;
    git.lock()
        .map_err(|why| Refused::Git(format!("the repository could not be locked: {why}")))?;
    Ok(crate::filelock::Held::locked(git))
}

/// Off unix no lock is taken: a runner's takes run on unix alone (`Moves::on_this_runner` is
/// unix's), and without the lock [`clear_what_a_killed_git_left`] clears nothing.
#[cfg(not(unix))]
fn one_check_out_at_a_time(_repo: &Path) -> Result<(), Refused> {
    Ok(())
}

/// [`run`], git holding a copy of the check-out's lock while it runs ([`one_check_out_at_a_time`]).
#[cfg(unix)]
fn run_alone(
    repo: &Path,
    alone: &crate::filelock::Held,
    args: &[&str],
) -> Result<git::Run, Refused> {
    git::run_untimed_holding(repo, args, alone).map_err(git_missing)
}

/// [`run`]: off unix there is no lock to hold.
#[cfg(not(unix))]
fn run_alone(repo: &Path, _alone: &(), args: &[&str]) -> Result<git::Run, Refused> {
    run(repo, args)
}

/// **The lock files a git killed outright leaves in `repo`** (#9350): `index.lock` and
/// `HEAD.lock`, which would refuse every later check-out. Called only with
/// [`one_check_out_at_a_time`] held and HEAD unborn. Every git a check-out runs holds that lock,
/// so no git of another take is at work, and a lock file a take's git left is a dead one's. A
/// chat's own git holds no such lock: HEAD unborn mostly means no check-out finished, so no chat
/// started there, but a chat's `git checkout --orphan` makes it unborn too, and then a lock file
/// of that chat's git would be cleared (#9533). A `.git` that is a file, not a folder, holds no
/// lock files to clear.
#[cfg(unix)]
fn clear_what_a_killed_git_left(repo: &Path) -> Result<(), Refused> {
    for name in ["index.lock", "HEAD.lock"] {
        match std::fs::remove_file(repo.join(".git").join(name)) {
            Ok(()) => tracing::info!("purlis: a check-out cleared {name}, left by a git killed"),
            Err(why)
                if matches!(
                    why.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(why) => {
                return Err(Refused::Git(format!(
                    "{name} left by an earlier take could not be cleared: {why}"
                )));
            }
        }
    }
    Ok(())
}

/// Off unix nothing is cleared, since no lock says no other take is at work: a lock file left
/// there refuses the check-out with git's own words, until it is removed.
#[cfg(not(unix))]
fn clear_what_a_killed_git_left(_repo: &Path) -> Result<(), Refused> {
    Ok(())
}

/// **Where a test's take dies** ([`a_take_dies_in_a_test`]).
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiesAt {
    /// Once the branch's tree is written, before the uncommitted work is put back.
    BeforeRestore,
    /// Once the uncommitted work is put back, before HEAD names the branch.
    AfterRestore,
}

/// The repositories whose next take dies, and where ([`a_take_dies_in_a_test`]).
#[cfg(any(test, feature = "test-support"))]
static DIES: std::sync::Mutex<Vec<(std::path::PathBuf, DiesAt)>> =
    std::sync::Mutex::new(Vec::new());

/// **For tests only**: the next take into `repo` dies `at` that point of its check-out (#9350),
/// leaving `repo` as a runner killed there leaves it. By path, so a test's take on a thread of
/// the host's own is reached and no other test's is.
#[cfg(any(test, feature = "test-support"))]
pub fn a_take_dies_in_a_test(repo: &Path, at: DiesAt) {
    DIES.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((repo.to_path_buf(), at));
}

/// [`a_take_dies_in_a_test`] once the tree is written, before the uncommitted work is put back.
#[cfg(any(test, feature = "test-support"))]
pub fn a_take_dies_before_its_restore_in_a_test(repo: &Path) {
    a_take_dies_in_a_test(repo, DiesAt::BeforeRestore);
}

#[cfg(any(test, feature = "test-support"))]
fn dies_here_in_a_test(repo: &Path, here: DiesAt) -> Result<(), Refused> {
    let mut dying = DIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let real = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    match dying
        .iter()
        .position(|(one, at)| *at == here && (*one == real || one == repo))
    {
        Some(found) => {
            dying.remove(found);
            Err(Refused::Git(format!("the take died at {here:?}")))
        }
        None => Ok(()),
    }
}

/// The branches checked out in `repo`'s work trees, by their full names.
fn checked_out_in(repo: &Path) -> Result<Vec<String>, Refused> {
    let ran = run(repo, &["worktree", "list", "--porcelain"])?;
    if !ran.ok() {
        return Err(git_failed("list the work trees", &ran));
    }
    let mut out: Vec<String> = ran
        .out
        .lines()
        .filter_map(|line| line.strip_prefix("branch "))
        .map(str::to_owned)
        .collect();
    // An unborn branch is not listed as checked out, yet git keeps it as the one it is on.
    let head = run(repo, &["symbolic-ref", "-q", "HEAD"])?;
    if head.ok() {
        out.push(head.line().to_owned());
    }
    Ok(out)
}

/// Make `repo` a repository where it is not one: no hooks from a template, on [`UNBORN`].
fn made(repo: &Path) -> Result<(), Refused> {
    if repo.join(".git").exists() {
        return Ok(());
    }
    std::fs::create_dir_all(repo)
        .map_err(|why| Refused::Git(format!("the repository's folder could not be made: {why}")))?;
    let initial = format!("--initial-branch={UNBORN}");
    let ran = run(repo, &["init", "--quiet", "--template=", &initial])?;
    if !ran.ok() {
        return Err(git_failed("make the repository", &ran));
    }
    Ok(())
}

/// **The host takes a forge fetch's wants into `repo`** (#9362, D6.6 and D6.10 of #9337): the one
/// entry that writes `refs/purlis/forge/<role>`, which no send over the link may name
/// ([`carried`]). Each of `refs` is a forge ref at the commit it names, with the quarantine's ref
/// the bundle at `bundle` carries that commit under; the bundle may carry those refs and no other,
/// checked and taken as every bundle is ([`FETCHES_WITH`]). A commit the clone holds with its
/// history is set with no bundle. Answers every forge ref `repo` holds after.
#[cfg(unix)]
pub(crate) fn receive_forge(
    repo: &Path,
    bundle: Option<&Path>,
    refs: &[(Ref, String)],
    cut: &[String],
) -> Result<Vec<Ref>, Refused> {
    shallow::named_well(cut)?;
    use purlis_host::protocol::session::ForgeRole;
    let roles = [
        ForgeRole::Upstream,
        ForgeRole::Default,
        ForgeRole::BaseUpstream,
        ForgeRole::BaseDefault,
    ];
    for (one, from) in refs {
        let role = one.name.strip_prefix(quarantine::FORGE).unwrap_or_default();
        if !roles.iter().any(|known| known.word() == role)
            || !an_oid(&one.oid)
            || *from != format!("{}{}", quarantine::HELD, one.oid)
        {
            return Err(not_allowed(format!(
                "`{}` is not a forge ref at a commit the quarantine holds, so nothing was taken",
                one.name
            )));
        }
    }
    made(repo)?;
    let mut carried_by_bundle: Vec<&str> = Vec::new();
    if let Some(path) = bundle {
        let heads = heads_of(repo, path)?;
        for head in &heads {
            if !refs
                .iter()
                .any(|(one, from)| *from == head.name && one.oid == head.oid)
            {
                return Err(not_allowed(format!(
                    "the bundle carries `{}`, which was not named, so nothing was taken from it",
                    head.name
                )));
            }
        }
        base_held(repo, path)?;
        // What the quarantine holds without its parents, recorded as cut first (#9929).
        let recorded = shallow::record(repo, cut)?;
        let mut moves: Vec<(String, &str)> = Vec::new();
        for (one, from) in refs {
            if heads.iter().any(|head| head.name == *from) {
                moves.push((one.name.clone(), one.oid.as_str()));
                carried_by_bundle.push(one.name.as_str());
            }
        }
        let what = "take what the forge sent";
        let taken = bring_commits(repo, path, &heads.iter().collect::<Vec<_>>(), what)
            .and_then(|()| move_refs(repo, &moves, what));
        recorded.ended(repo, taken.is_ok());
        taken?;
    }
    for (one, _) in refs
        .iter()
        .filter(|(one, _)| !carried_by_bundle.contains(&one.name.as_str()))
    {
        if holds_with_history(repo, &[&one.oid])? {
            let ran = run(repo, &["update-ref", &one.name, &one.oid])?;
            if !ran.ok() {
                return Err(git_failed(&format!("move {}", one.name), &ran));
            }
        }
    }
    refs_under(repo, &[quarantine::FORGE])
}

/// Every branch and snapshot `repo` holds.
pub fn held_refs(repo: &Path) -> Result<Vec<Ref>, Refused> {
    refs_under(repo, &["refs/heads/", SNAPSHOTS])
}

/// **What the repository at `repo` holds, as a take there answers it** (1.100, #7866): its
/// branches and snapshots, and none where no repository of its own is there yet, so a folder
/// inside another repository never names that one's.
pub fn heads_held(repo: &Path) -> Result<Vec<Ref>, Refused> {
    if std::fs::symlink_metadata(repo.join(".git")).is_err() {
        return Ok(Vec::new());
    }
    held_refs(repo)
}

fn refs_under(repo: &Path, under: &[&str]) -> Result<Vec<Ref>, Refused> {
    let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
    args.extend_from_slice(under);
    let ran = run(repo, &args)?;
    if !ran.ok() {
        return Err(git_failed("list its refs", &ran));
    }
    Ok(ran
        .out
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(oid, name)| Ref {
            name: name.to_owned(),
            oid: oid.to_owned(),
        })
        .collect())
}

/// **The runner bundles its branches for the desktop** (`give_code`): every branch of `repo`,
/// leaving out what `have` reaches, into `into`. Answers the branches, and whether there was
/// anything to send.
pub fn give(repo: &Path, have: &[String], into: &Path) -> Result<(Vec<Ref>, Bundled), Refused> {
    if !repo.join(".git").exists() {
        return Err(not_allowed(NO_REPOSITORY_THERE));
    }
    let heads = refs_under(repo, &[HEADS])?;
    if heads.is_empty() {
        return Ok((heads, Bundled::Nothing));
    }
    let names: Vec<&str> = heads.iter().map(|head| head.name.as_str()).collect();
    let bundled = bundle(repo, &names, have, into)?;
    Ok((heads, bundled))
}

/// **[`give`], with the turns of the chats that worked in `repo`** (1.78, #5427): every
/// `refs/purlis/turns/…` it holds ([`crate::files::turns::NAMESPACE`]) is named and bundled beside
/// its branches, so the desktop's turn diff reads a runner chat's turns as this host recorded
/// them.
pub fn give_with_turns(
    repo: &Path,
    have: &[String],
    into: &Path,
) -> Result<(Vec<Ref>, Bundled), Refused> {
    if !repo.join(".git").exists() {
        return Err(not_allowed(NO_REPOSITORY_THERE));
    }
    let heads = refs_under(repo, &[HEADS])?;
    if heads.is_empty() {
        return Ok((heads, Bundled::Nothing));
    }
    let turns = refs_under(repo, &[crate::files::turns::NAMESPACE])?;
    let named: Vec<Ref> = heads.into_iter().chain(turns).collect();
    let names: Vec<&str> = named.iter().map(|one| one.name.as_str()).collect();
    let bundled = bundle(repo, &names, have, into)?;
    Ok((named, bundled))
}

/// **[`fetch_back`], with the runner's turns** (1.78, #5427): what the runner names of its turns
/// ([`give_with_turns`]) is kept as `refs/purlis/runners/<pool>/turns/…`
/// ([`crate::files::turns::copies_of`]), and a copy the runner no longer names goes. A ref of a
/// turn purlis never writes is refused, as any ref a runner may not send is, and nothing is
/// fetched. Asked only of a runner that speaks 1.78: an older one names no turn, and its copies
/// here would all go.
pub fn fetch_back_with_turns(
    repo: &Path,
    pool: &str,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    fetch_back_as(repo, pool, Taking::with_turns(), HEADS, scratch, through)
}

/// How a fetch back takes what a runner names.
#[derive(Clone, Copy, Default)]
struct Taking {
    /// Leave every branch it did not name: a draining runner's come back beside those of the
    /// pool's runner now (#4248), and neither's fetch removes the other's.
    beside: bool,
    /// Take the runner's turns too ([`fetch_back_with_turns`]).
    turns: bool,
}

impl Taking {
    const fn beside(beside: bool) -> Taking {
        Taking {
            beside,
            turns: false,
        }
    }

    const fn with_turns() -> Taking {
        Taking {
            beside: false,
            turns: true,
        }
    }
}

/// **The desktop takes a runner's branches back** into `repo`, as `refs/remotes/<pool>/<branch>`
/// and nowhere else: from the bundle at `bundle` where the runner sent one, else from the
/// commits `repo` holds. `heads` are the runner's branches, each one [`carried`] takes; a remote
/// ref of `pool` that the runner no longer has is removed. No local branch, work tree or index is
/// touched. Answers the remote refs as they are after it.
pub fn take_back(
    repo: &Path,
    pool: &str,
    bundle: Option<&Path>,
    heads: &[Ref],
) -> Result<Vec<Ref>, Refused> {
    take_back_as(repo, pool, Taking::default(), bundle, heads)
}

/// **The pool whose name `pool`'s branches are kept under in `repo`**, or why none can be: asked
/// before a runner is, so nothing is offered where nothing would be kept (#9793).
fn kept_under<'a>(repo: &Path, pool: &'a str) -> Result<&'a str, Refused> {
    if !pool_ok(pool) {
        return Err(not_allowed(format!(
            "`{pool}` is not a pool's name refs can be kept under, so nothing was fetched"
        )));
    }
    let pool_itself = pool.split_once('/').map_or(pool, |(pool, _)| pool);
    if a_remote_of(repo, pool_itself) {
        return Err(not_allowed(format!(
            "this repository has a remote named {pool_itself}, whose branches a pool of that name \
             would write over, so nothing was fetched: rename the pool or the remote"
        )));
    }
    Ok(pool_itself)
}

/// [`take_back`], where `beside` leaves every branch it did not name: a draining runner's come
/// back beside those of the pool's runner now (#4248), and neither's fetch removes the other's.
fn take_back_as(
    repo: &Path,
    pool: &str,
    taking: Taking,
    bundle: Option<&Path>,
    heads: &[Ref],
) -> Result<Vec<Ref>, Refused> {
    let beside = taking.beside;
    let pool_itself = kept_under(repo, pool)?;
    // The pool's own runner never writes where a chat's fresh runner's branches are kept (#4569).
    let own = |name: &str| {
        pool != pool_itself || !name.strip_prefix(HEADS).is_some_and(of_a_fresh_runner)
    };
    let heads: Vec<Ref> = heads
        .iter()
        .filter(|head| own(&head.name))
        .cloned()
        .collect();
    let heads = heads.as_slice();
    let turns = crate::files::turns::NAMESPACE;
    let remote = |name: &str| -> Result<String, Refused> {
        match name.strip_prefix(HEADS) {
            Some(branch) if carried(name).is_ok() => Ok(format!("refs/remotes/{pool}/{branch}")),
            // A turn of a runner chat (#5427), kept beside the runner's branches.
            None if taking.turns && crate::files::turns::a_turn_ref(name) => Ok(format!(
                "{}{}",
                crate::files::turns::copies_of(pool),
                &name[turns.len()..]
            )),
            _ => Err(not_allowed(format!(
                "the runner sent `{name}`, which is not a branch, so nothing was fetched"
            ))),
        }
    };
    for head in heads {
        remote(&head.name)?;
        if !an_oid(&head.oid) {
            return Err(not_allowed(format!(
                "the runner named `{}` for {}, which is not a commit's full name",
                head.oid, head.name
            )));
        }
    }
    let carried_by_bundle = match bundle {
        Some(path) => {
            let mut carries = heads_of(repo, path)?;
            carries.retain(|one| own(&one.name));
            for one in &carries {
                if !heads.contains(one) {
                    return Err(not_allowed(format!(
                        "the runner's bundle carries `{}`, which it did not name, so nothing was \
                         fetched",
                        one.name
                    )));
                }
            }
            if !carries.is_empty() {
                let what = "fetch the runner's branches";
                bring_commits(repo, path, &carries.iter().collect::<Vec<_>>(), what)?;
                let moves: Vec<(String, &str)> = carries
                    .iter()
                    .map(|one| Ok((remote(&one.name)?, one.oid.as_str())))
                    .collect::<Result<_, Refused>>()?;
                move_refs(repo, &moves, what)?;
            }
            carries
        }
        None => Vec::new(),
    };
    let not_sent: Vec<&Ref> = heads
        .iter()
        .filter(|head| !carried_by_bundle.contains(head))
        .collect();
    let oids: Vec<&str> = not_sent.iter().map(|head| head.oid.as_str()).collect();
    if let Some(lacks) = without_history(repo, &oids)?.first() {
        return Err(not_allowed(format!(
            "this machine does not hold {lacks} with its history and the runner's bundle did not \
             carry it"
        )));
    }
    for head in not_sent {
        let ran = run(repo, &["update-ref", &remote(&head.name)?, &head.oid])?;
        if !ran.ok() {
            return Err(git_failed("keep the runner's branch", &ran));
        }
    }
    if taking.turns {
        let copies = crate::files::turns::copies_of(pool);
        let named: Vec<String> = heads
            .iter()
            .filter(|head| head.name.starts_with(turns))
            .map(|head| remote(&head.name))
            .collect::<Result<_, _>>()?;
        for kept in refs_under(repo, &[copies.as_str()])? {
            if !named.contains(&kept.name) {
                let ran = run(repo, &["update-ref", "-d", &kept.name])?;
                if !ran.ok() {
                    return Err(git_failed("remove a turn the runner no longer has", &ran));
                }
            }
        }
    }
    let prefix = format!("refs/remotes/{pool}/");
    let wanted: Vec<String> = heads
        .iter()
        .map(|head| remote(&head.name))
        .collect::<Result<_, _>>()?;
    for kept in refs_under(repo, &[prefix.as_str()])? {
        let a_fresh_runners = pool == pool_itself
            && kept
                .name
                .strip_prefix(&prefix)
                .is_some_and(of_a_fresh_runner);
        if !beside && !a_fresh_runners && !wanted.contains(&kept.name) {
            let ran = run(repo, &["update-ref", "-d", &kept.name])?;
            if !ran.ok() {
                return Err(git_failed("remove a branch the runner no longer has", &ran));
            }
        }
    }
    refs_under(repo, &[prefix.as_str()])
}

/// The branch `repo` is on, where it is on one with a commit.
pub fn current_branch(repo: &Path) -> Option<String> {
    let ran = run(repo, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok()?;
    let branch = ran.ok().then(|| ran.line().to_owned())?;
    let born = run(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok()?;
    born.ok().then_some(branch)
}

/// Whether `dir` is the top of a git repository: a clone, whose `.git` is a folder, or a work
/// tree whose `.git` names its git directory, which purlis's git runner reads only where it
/// takes one ([`crate::worktree::link`]).
pub fn a_repository(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// What one send hands the link: the refs to name, the branch to check out where nothing is
/// checked out yet, and the bundle, where there is anything to carry.
pub struct Sending<'a> {
    pub refs: Vec<Ref>,
    pub checkout: String,
    pub bundle: Option<&'a Path>,
    /// The commits the bundle carries without their parents, for the runner to record first
    /// ([`Sent::shallow`]).
    pub shallow: Vec<String>,
}

/// **The desktop sends the branch `repo` is on to a runner** ([`bundle_branch`]), with its
/// uncommitted work less `leave_out`, leaving out what `have` (the runner's refs the last send
/// answered) reaches, through `through`: the link's `take_code`, which answers the refs the
/// runner holds after. A repository on no branch is refused in a sentence, and one that is not a
/// repository sends nothing. Answers those refs, and the changed or new files the snapshot left
/// out as a save to the forge would refuse them ([`Sent::left_out`]).
pub fn send(
    repo: &Path,
    leave_out: &[String],
    have: &[String],
    scratch: &Path,
    cut: Cut,
    through: impl FnOnce(Sending<'_>) -> Result<Vec<Ref>, String>,
) -> Result<(Vec<Ref>, Vec<String>), Refused> {
    if !a_repository(repo) {
        return Ok((Vec::new(), Vec::new()));
    }
    let branch = current_branch(repo).ok_or_else(|| {
        not_allowed(format!(
            "{} is on no branch, so it was not sent to the runner",
            repo.display()
        ))
    })?;
    let into = scratch.join("send.bundle");
    let sent = bundle_branch_as(
        repo,
        Some((repo, leave_out)),
        &branch,
        have,
        &into,
        scratch,
        cut,
    )?;
    let bundle = (sent.bundled == Bundled::Wrote).then_some(into.as_path());
    let held = through(Sending {
        refs: sent.refs,
        checkout: format!("{HEADS}{branch}"),
        bundle,
        shallow: sent.shallow,
    })
    .map_err(Refused::Git);
    let _ = std::fs::remove_file(&into);
    Ok((held?, sent.left_out))
}

/// **The desktop fetches a runner's branches back into `repo`** ([`take_back`]), as
/// `refs/remotes/<pool>/<branch>`, through `through`: the link's `give_code`, given what `repo`
/// already has and where to write the bundle, which answers the runner's branches and whether it
/// wrote one. A folder that is not a repository fetches nothing.
pub fn fetch_back(
    repo: &Path,
    pool: &str,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    fetch_back_as(repo, pool, Taking::default(), HEADS, scratch, through)
}

/// [`fetch_back`] from a draining runner: what it has comes back beside what the pool's runner
/// now has, and removes none of it (#4248).
pub fn fetch_back_beside(
    repo: &Path,
    pool: &str,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    fetch_back_as(repo, pool, Taking::beside(true), HEADS, scratch, through)
}

/// [`fetch_back`] from a pool the clone's workspace no longer runs on (#4590): the pool is told
/// only what it already has, and nothing of what happened here since: what came back from it, and
/// what this desktop sent it ([`SENT_TO`], [`AT_RUNNER`], [`RAN_AT_RUNNER`]), so the first fetch
/// carries what was made there and not the whole history (#9793). With none of that here, it is
/// offered nothing. A fetch from a pool offers only what was sent there, and a branch whose commit
/// neither came nor is reached from the offer refuses the whole fetch: a runner leaves out of its
/// bundle only what the offer reaches.
///
/// **What a fetch keeps is held to what was offered.** A bundle cut against a commit the offer
/// does not reach is refused, in the same words whether or not this machine holds that commit.
pub fn fetch_back_left(
    repo: &Path,
    pool: &str,
    beside: bool,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    if !a_repository(repo) {
        return Ok(Vec::new());
    }
    kept_under(repo, pool)?;
    let its_own = [
        format!("refs/remotes/{pool}/"),
        format!("{AT_RUNNER}{pool}/"),
        format!("{RAN_AT_RUNNER}{pool}/"),
        format!("{SENT_TO}{pool}/"),
    ];
    let its_own: Vec<&str> = its_own.iter().map(String::as_str).collect();
    let have = oids_under(repo, &its_own)?;
    let offered = have.clone();
    let through = |have: Vec<String>, into: &Path| {
        let (heads, wrote) = through(have, into)?;
        held_to_offer(repo, &heads, wrote.then_some(into), &offered, scratch)?;
        Ok((heads, wrote))
    };
    fetch_back_having(repo, pool, Taking::beside(beside), have, scratch, through)
}

/// **What a fetch keeps is held to what was offered**: before anything of it is kept, the bundle
/// at `bundle`, where the runner wrote one, is cut against commits `offered` reaches alone, its
/// pack carries all that the refs it names need beyond them, and each head the runner named and
/// the bundle did not carry is a commit `offered` reaches. Each refusal is in the same words
/// whether or not this machine holds what it was about.
fn held_to_offer(
    repo: &Path,
    heads: &[Ref],
    bundle: Option<&Path>,
    offered: &[String],
    scratch: &Path,
) -> Result<(), String> {
    let needs = match bundle {
        Some(bundle) => prerequisite_lines(bundle).map_err(|why| why.to_string())?,
        None => Vec::new(),
    };
    if !needs.is_empty() && !all_reached_from(repo, &needs, offered) {
        return Err(CUT_AGAINST_MORE.to_owned());
    }
    let carries = match bundle {
        Some(bundle) => heads_of(repo, bundle).map_err(|why| why.to_string())?,
        None => Vec::new(),
    };
    // Each name the header gives is one a fetch may keep, before git is given it in a refspec.
    if let Some(one) = carries
        .iter()
        .find(|one| carried(&one.name).is_err() && !crate::files::turns::a_turn_ref(&one.name))
    {
        return Err(format!(
            "the runner sent `{}`, which is not a branch, so nothing was fetched",
            one.name
        ));
    }
    none_unoffered(repo, heads, &carries, offered)?;
    if let Some(bundle) = bundle
        && !carries.is_empty()
        && !carries_all_it_needs(repo, bundle, &needs, &carries, scratch)
            .map_err(|why| why.to_string())?
    {
        return Err(CARRIES_TOO_LITTLE.to_owned());
    }
    Ok(())
}

/// **No head the runner named is at a commit it neither carried nor was offered**: of `heads`,
/// each the bundle did not carry, `carries`, must be a commit, one of `offered` or reached from
/// them (a tag of one is none), or
/// the whole fetch is refused before anything of it is kept, in the same words whether or not
/// this machine holds that commit.
fn none_unoffered(
    repo: &Path,
    heads: &[Ref],
    carries: &[Ref],
    offered: &[String],
) -> Result<(), String> {
    let left: Vec<&Ref> = heads
        .iter()
        .filter(|head| !carries.contains(head))
        .collect();
    let oids: Vec<String> = left.iter().map(|head| head.oid.clone()).collect();
    // One git for every head where all are offered, which is every honest fetch.
    if oids.is_empty() || all_reached_from(repo, &oids, offered) {
        return Ok(());
    }
    match left
        .into_iter()
        .find(|head| !reached_from(repo, &head.oid, offered))
    {
        Some(head) => Err(format!(
            "the runner named `{}` at a commit it did not send and was not sent, so nothing was \
             fetched",
            head.name
        )),
        None => Ok(()),
    }
}

/// Why a fetch from a pool is refused whose bundle was cut against a commit the offer does not
/// reach: the same words whether or not this machine holds it.
const CUT_AGAINST_MORE: &str =
    "the runner's bundle was cut against a commit it was not offered, so nothing was fetched";

/// Why a fetch from a pool is refused whose bundle does not itself carry all that its branches
/// need beyond its prerequisites: the same words whatever this machine holds.
const CARRIES_TOO_LITTLE: &str = "the runner's bundle does not carry all that its branches need \
     beyond what it was offered, so nothing was fetched";

/// **Whether the bundle at `bundle` carries all that its refs `carries` need beyond `bases`**,
/// its prerequisites, each of which the offer reaches. The bundle is fetched into a repository
/// made in `scratch` that holds those commits and their files alone, fetched from `repo` with
/// no history (`--depth=1`), so git finds no object and no delta's base in anything else this
/// machine holds; the repository goes after. git's exit status alone: nothing of the pack is
/// read here.
fn carries_all_it_needs(
    repo: &Path,
    bundle: &Path,
    bases: &[String],
    carries: &[Ref],
    scratch: &Path,
) -> Result<bool, Refused> {
    let apart = scratch.join("offered");
    let _ = std::fs::remove_dir_all(&apart);
    let made = run(scratch, &["init", "--quiet", &text_of(&apart)?])?;
    if !made.ok() {
        return Err(git_failed(
            "make a repository to check the bundle in",
            &made,
        ));
    }
    let answer = taken_apart(repo, &apart, bundle, bases, carries);
    let _ = std::fs::remove_dir_all(&apart);
    answer
}

/// [`carries_all_it_needs`], in the repository made at `apart`.
fn taken_apart(
    repo: &Path,
    apart: &Path,
    bundle: &Path,
    bases: &[String],
    carries: &[Ref],
) -> Result<bool, Refused> {
    let fetch = |rest: Vec<String>| -> Result<git::Run, Refused> {
        let mut args: Vec<String> = FETCHES_WITH.iter().map(|s| (*s).to_owned()).collect();
        args.extend(rest);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        git::run_network(apart, None, &args).map_err(git_missing)
    };
    let fetching = [
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-recurse-submodules",
    ]
    .map(str::to_owned);
    if !bases.is_empty() {
        // Each base by its commit, which the clone serves only so asked.
        let mut rest = vec![
            "-c".to_owned(),
            "uploadpack.allowAnySHA1InWant=true".to_owned(),
        ];
        rest.extend(fetching.clone());
        rest.extend(["--depth=1".to_owned(), text_of(repo)?]);
        rest.extend(bases.iter().cloned());
        let ran = fetch(rest)?;
        if !ran.ok() {
            return Err(git_failed("hold what the pool was offered apart", &ran));
        }
    }
    let mut rest = fetching.to_vec();
    rest.push(text_of(bundle)?);
    rest.extend(
        carries
            .iter()
            .enumerate()
            .map(|(n, one)| format!("+{}:refs/purlis/offered/{n}", one.name)),
    );
    Ok(fetch(rest)?.ok())
}

/// `path` as git is given it, or a refusal where it is not text.
fn text_of(path: &Path) -> Result<String, Refused> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Refused::Git(format!("{} is not a path git can be given", path.display())))
}

/// Whether `oid`, a full commit name, is one of `from`, or one they reach.
fn reached_from(repo: &Path, oid: &str, from: &[String]) -> bool {
    all_reached_from(repo, std::slice::from_ref(&oid.to_owned()), from)
}

/// Whether each of `oids`, full commit names, is one of `from`, or one they reach: false where
/// `repo` does not hold one, as where it does and `from` does not reach it, and false where one
/// is a tree, a blob or a tag, which git would answer for by the commit it names or by none.
fn all_reached_from(repo: &Path, oids: &[String], from: &[String]) -> bool {
    if from.is_empty() || oids.is_empty() || !oids.iter().all(|oid| an_oid(oid)) {
        return false;
    }
    if !all_commits(repo, oids) {
        return false;
    }
    let mut args = vec!["rev-list", "--max-count=1"];
    args.extend(oids.iter().map(String::as_str));
    args.push("--not");
    args.extend(from.iter().map(String::as_str));
    args.push("--");
    run(repo, &args).is_ok_and(|ran| ran.ok() && ran.out.trim().is_empty())
}

/// Whether each of `oids` is itself a commit `repo` holds: one git, which answers a name it does
/// not hold as missing, and a tree, a blob or a tag as what it is.
fn all_commits(repo: &Path, oids: &[impl AsRef<str>]) -> bool {
    let asked: String = oids
        .iter()
        .map(|oid| format!("{}\n", oid.as_ref()))
        .collect();
    let Ok(ran) = git::run_with_input(
        repo,
        &["cat-file", "--batch-check=%(objecttype)"],
        asked.into_bytes(),
        git::READ,
    ) else {
        return false;
    };
    let said = String::from_utf8_lossy(&ran.out);
    ran.code == Some(0)
        && said.lines().count() == oids.len()
        && said.lines().all(|kind| kind == "commit")
}

fn fetch_back_as(
    repo: &Path,
    pool: &str,
    taking: Taking,
    held_here: &str,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    if !a_repository(repo) {
        return Ok(Vec::new());
    }
    kept_under(repo, pool)?;
    // What this desktop sent the pool too (#9929): the runner holds a tip it was sent without its
    // history, so an offer that did not reach it would have the runner's bundle carry that tip
    // without its parents.
    let have = oids_under(
        repo,
        &[
            held_here,
            &format!("refs/remotes/{pool}/"),
            &format!("{SENT_TO}{pool}/"),
        ],
    )?;
    // What a fetch keeps is held to what was offered here too, as from a pool left.
    let offered = have.clone();
    let through = |have: Vec<String>, into: &Path| {
        let (heads, wrote) = through(have, into)?;
        held_to_offer(repo, &heads, wrote.then_some(into), &offered, scratch)?;
        Ok((heads, wrote))
    };
    fetch_back_having(repo, pool, taking, have, scratch, through)
}

/// What the refs of `repo` under `prefixes` are at.
fn oids_under(repo: &Path, prefixes: &[&str]) -> Result<Vec<String>, Refused> {
    Ok(refs_under(repo, prefixes)?
        .into_iter()
        .map(|one| one.oid)
        .collect())
}

/// A fetch back that tells the runner `repo` has `have`.
fn fetch_back_having(
    repo: &Path,
    pool: &str,
    taking: Taking,
    mut have: Vec<String>,
    scratch: &Path,
    through: impl FnOnce(Vec<String>, &Path) -> Result<(Vec<Ref>, bool), String>,
) -> Result<Vec<Ref>, Refused> {
    have.sort();
    have.dedup();
    let into = scratch.join("fetch.bundle");
    let (heads, wrote) = through(have, &into).map_err(Refused::Git)?;
    let bundle = wrote.then_some(into.as_path());
    let kept = take_back_as(repo, pool, taking, bundle, &heads);
    let _ = std::fs::remove_file(&into);
    kept
}

/// One branch a pool's runner has, as the desktop last fetched it ([`fetch_back`]): its name on
/// the runner, its commit, and how many commits it has that the desktop's branch of that name,
/// or what the desktop has checked out where it has none, does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnARunner {
    pub branch: String,
    pub oid: String,
    pub ahead: u32,
}

/// **The branches of `pool`'s runner the desktop's `repo` keeps** (#2046): every
/// `refs/remotes/<pool>/<branch>` there, with what each has that this machine does not. Nothing for a
/// pool's name refs cannot be kept under, or a folder that is not a repository.
pub fn on_a_runner(repo: &Path, pool: &str) -> Vec<OnARunner> {
    if !pool_ok(pool) || !a_repository(repo) {
        return Vec::new();
    }
    let prefix = format!("refs/remotes/{pool}/");
    let Ok(kept) = refs_under(repo, &[prefix.as_str()]) else {
        return Vec::new();
    };
    kept.into_iter()
        .filter_map(|one| {
            let branch = one.name.strip_prefix(&prefix)?.to_owned();
            on_a_runner_as(repo, branch, one)
        })
        .collect()
}

/// `branch` of a runner, as `kept` holds it in `repo`, with what it has that the desktop's branch
/// of that name, or what the desktop has checked out where it has none, does not.
fn on_a_runner_as(repo: &Path, branch: String, kept: Ref) -> Option<OnARunner> {
    let here = format!("{HEADS}{branch}");
    let base = if holds_ref(repo, &here) {
        here
    } else {
        "HEAD".to_owned()
    };
    let counted = run(
        repo,
        &[
            "rev-list",
            "--count",
            &format!("{base}..{}", kept.name),
            "--",
        ],
    )
    .ok()?;
    let ahead = counted.line().parse().unwrap_or_default();
    Some(OnARunner {
        branch,
        oid: kept.oid,
        ahead,
    })
}

/// **[`on_a_runner`], for a pool `repo`'s workspace no longer runs on** (#4590): what came back
/// before it moved. Nothing where the clone has a remote of the pool's own name, whose branches
/// are the remote's and not a runner's.
pub fn on_a_pool_left(repo: &Path, pool: &str) -> Vec<OnARunner> {
    if !pool_ok(pool) {
        return Vec::new();
    }
    if !a_repository(repo) || a_remote_of(repo, pool) {
        return Vec::new();
    }
    on_a_runner(repo, pool)
}

/// **Whether `repo` holds any branch that came back from `pool`'s runner** (#4591): what
/// [`on_a_pool_left`] would list something for, asked with one ref at most. False for a clone with
/// a remote of the pool's own name, whose branches are the remote's.
pub fn holds_branches_of(repo: &Path, pool: &str) -> bool {
    if !pool_ok(pool) || !a_repository(repo) || a_remote_of(repo, pool) {
        return false;
    }
    let prefix = format!("refs/remotes/{pool}/");
    run(
        repo,
        &["for-each-ref", "--count=1", "--format=%(refname)", &prefix],
    )
    .is_ok_and(|ran| ran.ok() && !ran.out.trim().is_empty())
}

fn holds_ref(repo: &Path, name: &str) -> bool {
    run(repo, &["rev-parse", "--verify", "--quiet", name]).is_ok_and(|ran| ran.ok())
}

/// **How a runner's session host moves code in the projects it keeps for its desktop** (#2046):
/// this module's [`receive`] and [`give`], in the repository's folder of the project the host
/// holds, which is never anywhere but the project's own folder or a workspace's repository in it
/// ([`repo_in`]). What `purlis serve` gives its host.
#[cfg(unix)]
pub struct Moves {
    /// The runner's home, where a task may keep work outside its project, as `HOME` named it:
    /// only an absolute path but `/` is one.
    home: Option<std::path::PathBuf>,
    /// The root of the rest of the runner's file system, looked through too for its user's files
    /// (#4933): `/` for `purlis serve` on Linux, where a runner's pod is; none elsewhere.
    beyond: Option<std::path::PathBuf>,
    /// When this host itself first started a program. The mark beside its projects keeps that
    /// time for a host started again; this keeps it from a mark a task touched or removed
    /// since, the earlier of the two being the one taken (#4933).
    first: std::sync::OnceLock<std::time::SystemTime>,
    /// Every folder purlis keeps for itself on the runner, wherever its environment puts it,
    /// left out of every walk outside the projects (#5028).
    own: Vec<std::path::PathBuf>,
    /// Where outside its home the runner's user may write, found once for each cutoff and kept,
    /// since that can't grow (#5030).
    writable: std::sync::Mutex<Option<held::Writable>>,
    /// **The host's code store** (#9362, [`store`]): where a forge fetch keeps its quarantine.
    /// None, and no fetch is made.
    code_store: Option<std::path::PathBuf>,
    /// The fixture forge's authority, which a test build alone may give (`FetchAddress::fixture`).
    #[cfg(feature = "fenced")]
    fixture_authority: Option<String>,
}

#[cfg(unix)]
impl Moves {
    /// For `purlis serve` on a runner: its home as `HOME` names it, and on Linux the rest of
    /// its file system from `/` too.
    pub fn on_this_runner() -> Moves {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let code_store = store::root(&crate::sandbox::Machine::this());
        // The quarantine's ends are checked as the host starts (#9362, D6.16).
        if let Some(store) = &code_store
            && let Some(data) = store.parent()
        {
            let removed = quarantine::sweep(
                store,
                &data.join(crate::datahome::PROJECTS),
                std::time::SystemTime::now(),
            );
            if removed > 0 {
                tracing::info!(
                    removed,
                    "purlis: forge repositories no project uses were removed"
                );
            }
        }
        Moves {
            code_store,
            #[cfg(feature = "fenced")]
            fixture_authority: None,
            own: home
                .as_deref()
                .map(|home| held::purlis_keeps_for_itself(&crate::envvar::var, home))
                .unwrap_or_default(),
            home,
            beyond: cfg!(target_os = "linux").then(|| std::path::PathBuf::from("/")),
            first: std::sync::OnceLock::new(),
            writable: std::sync::Mutex::new(None),
        }
    }

    /// For a host in the home `home`, looking through nothing outside it.
    pub fn in_home(home: std::path::PathBuf) -> Moves {
        Moves {
            code_store: None,
            #[cfg(feature = "fenced")]
            fixture_authority: None,
            home: Some(home),
            beyond: None,
            first: std::sync::OnceLock::new(),
            own: Vec::new(),
            writable: std::sync::Mutex::new(None),
        }
    }

    /// This, keeping its code store at `store` (#9362): a host's own, made by it.
    pub fn keeping_its_code_store_in(self, store: std::path::PathBuf) -> Moves {
        Moves {
            code_store: Some(store),
            ..self
        }
    }

    /// This, trusting the fixture forge's authority `pem` for every fetch: a test build's only.
    #[cfg(feature = "fenced")]
    pub fn trusting_the_fixture_forge(self, pem: &str) -> Moves {
        Moves {
            fixture_authority: Some(pem.to_owned()),
            ..self
        }
    }

    /// The address a forge fetch is made from, checked (#9362).
    fn fetch_address(
        &self,
        address: &str,
    ) -> Result<crate::forge::fetchaddress::FetchAddress, purlis_host::protocol::session::Refusal>
    {
        #[cfg(feature = "fenced")]
        let made = match &self.fixture_authority {
            Some(pem) => crate::forge::fetchaddress::FetchAddress::fixture(address, pem),
            None => crate::forge::fetchaddress::FetchAddress::new(address),
        };
        #[cfg(not(feature = "fenced"))]
        let made = crate::forge::fetchaddress::FetchAddress::new(address);
        made.map_err(|why| {
            code_refused(Refused::NotAllowed(format!(
                "the forge's address is not one a runner fetches from ({why}), so nothing was \
                 fetched"
            )))
        })
    }

    /// The host's code store, or the refusal of a host that keeps none.
    fn code_store(&self) -> Result<&Path, purlis_host::protocol::session::Refusal> {
        self.code_store.as_deref().ok_or_else(|| {
            code_refused(Refused::Git(
                "this runner keeps no code store, so nothing was fetched from the forge".into(),
            ))
        })
    }

    /// This, looking through `root` too as the rest of its file system.
    pub fn and_beyond(self, root: std::path::PathBuf) -> Moves {
        Moves {
            beyond: Some(root),
            ..self
        }
    }
}

#[cfg(unix)]
fn code_refused(why: Refused) -> purlis_host::protocol::session::Refusal {
    use purlis_host::protocol::session;
    let code = match &why {
        Refused::NotAllowed(_) => session::NOT_ALLOWED,
        Refused::Git(_) => session::NOT_STARTED,
        Refused::MissingBase { .. } => session::MISSING_BASE,
    };
    let data = match &why {
        Refused::MissingBase { reason, oids } => session::RefusalData {
            reason: Some(match reason {
                Base::Prerequisite | Base::History => session::RefusalReason::Prerequisite,
                Base::Objects => session::RefusalReason::Objects,
            }),
            oids: oids.clone(),
            ..session::RefusalData::default()
        }
        .held(),
        _ => None,
    };
    session::Refusal {
        code: code.into(),
        why: why.to_string(),
        data,
    }
}

#[cfg(unix)]
fn wire_refs(refs: Vec<Ref>) -> Vec<purlis_host::protocol::session::CodeRef> {
    refs.into_iter()
        .map(|one| purlis_host::protocol::session::CodeRef {
            name: one.name,
            oid: one.oid,
        })
        .collect()
}

/// **`receive`s code into `at`, and says the folder is purlis's own work where this made it**
/// (#10542), so the look at a chat's folders does not name what its desktop sent
/// ([`crate::sandbox::arrived::made_by_the_app`]). Never of a folder that was there before: a
/// chat may have written in it.
#[cfg(unix)]
fn made_as_it_arrives<T>(
    project: &Path,
    at: &Path,
    receive: impl FnOnce() -> Result<T, Refused>,
) -> Result<T, Refused> {
    let was_there = std::fs::symlink_metadata(at).is_ok();
    let received = receive()?;
    if !was_there && let Err(why) = crate::sandbox::arrived::made_by_the_app(project, at) {
        tracing::warn!(
            "purlis: {} was not noted as made by purlis ({why})",
            at.display()
        );
    }
    Ok(received)
}

#[cfg(unix)]
impl purlis_host::Code for Moves {
    fn take(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: Option<&str>,
    ) -> Result<Vec<purlis_host::protocol::session::CodeRef>, purlis_host::protocol::session::Refusal>
    {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let refs: Vec<Ref> = refs
            .iter()
            .map(|one| Ref {
                name: one.name.clone(),
                oid: one.oid.clone(),
            })
            .collect();
        made_as_it_arrives(project, &at, || receive(&at, bundle, &refs, checkout))
            .map(wire_refs)
            .map_err(code_refused)
    }

    fn records_cuts(&self) -> bool {
        true
    }

    fn take_cut(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: Option<&str>,
        shallow: &[String],
    ) -> Result<Vec<purlis_host::protocol::session::CodeRef>, purlis_host::protocol::session::Refusal>
    {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let refs: Vec<Ref> = refs
            .iter()
            .map(|one| Ref {
                name: one.name.clone(),
                oid: one.oid.clone(),
            })
            .collect();
        made_as_it_arrives(project, &at, || {
            receive_as(&at, bundle, &refs, checkout, shallow)
        })
        .map(wire_refs)
        .map_err(code_refused)
    }

    fn heads_held(
        &self,
        project: &Path,
        repo: &str,
    ) -> Result<Vec<purlis_host::protocol::session::CodeRef>, purlis_host::protocol::session::Refusal>
    {
        let at = repo_in(project, repo).map_err(code_refused)?;
        heads_held(&at).map(wire_refs).map_err(code_refused)
    }

    fn forge_repository(
        &self,
        address: &str,
    ) -> Result<std::path::PathBuf, purlis_host::protocol::session::Refusal> {
        let address = self.fetch_address(address)?;
        quarantine::repository_of(self.code_store()?, &address).map_err(code_refused)
    }

    fn fetch_forge(
        &self,
        project: &Path,
        repo: &str,
        fetch: &purlis_host::ForgeFetch<'_>,
    ) -> Result<
        Vec<purlis_host::protocol::session::ForgeWant>,
        purlis_host::protocol::session::Refusal,
    > {
        use purlis_host::protocol::session;
        let address = self.fetch_address(fetch.address)?;
        let store = self.code_store()?;
        let at = repo_in(project, repo).map_err(code_refused)?;
        quarantine::fetch(
            store,
            &at,
            &quarantine::Fetch {
                address: &address,
                wants: fetch.wants,
                bases: fetch.bases,
                most_bytes: fetch.most_bytes,
                until: fetch.until,
                dropped: fetch.dropped,
                told: fetch.told,
                project: fetch.project,
            },
        )
        .map_err(|ended| match ended {
            quarantine::Ended::Refused(why) => code_refused(why),
            ended @ quarantine::Ended::OverSize { .. } => session::Refusal {
                code: session::OVER_SIZE.into(),
                why: ended.to_string(),
                data: None,
            },
            ended @ quarantine::Ended::OutOfTime => session::Refusal {
                code: session::OUT_OF_TIME.into(),
                why: ended.to_string(),
                data: None,
            },
            ended @ quarantine::Ended::Dropped => session::Refusal {
                code: session::NOT_STARTED.into(),
                why: ended.to_string(),
                data: None,
            },
        })
    }

    fn give(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<
        (Vec<purlis_host::protocol::session::CodeRef>, bool),
        purlis_host::protocol::session::Refusal,
    > {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let (heads, bundled) = give(&at, have, into).map_err(code_refused)?;
        Ok((wire_refs(heads), bundled == Bundled::Wrote))
    }

    fn give_with_turns(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<
        (Vec<purlis_host::protocol::session::CodeRef>, bool),
        purlis_host::protocol::session::Refusal,
    > {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let (named, bundled) = give_with_turns(&at, have, into).map_err(code_refused)?;
        Ok((wire_refs(named), bundled == Bundled::Wrote))
    }

    fn take_work(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: &str,
    ) -> Result<Vec<purlis_host::protocol::session::CodeRef>, purlis_host::protocol::session::Refusal>
    {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let scratch = moves_scratch()?;
        let refs: Vec<Ref> = refs
            .iter()
            .map(|one| Ref {
                name: one.name.clone(),
                oid: one.oid.clone(),
            })
            .collect();
        made_as_it_arrives(project, &at, || {
            receive_over(&at, scratch.path(), bundle, &refs, checkout)
        })
        .map(wire_refs)
        .map_err(code_refused)
    }

    fn give_work(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<
        (Vec<purlis_host::protocol::session::CodeRef>, bool),
        purlis_host::protocol::session::Refusal,
    > {
        let at = repo_in(project, repo).map_err(code_refused)?;
        let scratch = moves_scratch()?;
        let (heads, bundled) = give_work(&at, scratch.path(), have, into).map_err(code_refused)?;
        Ok((wire_refs(heads), bundled == Bundled::Wrote))
    }

    fn take_conversation(
        &self,
        project: &Path,
        carried: &purlis_host::Carried,
        from: &Path,
    ) -> Result<(), purlis_host::protocol::session::Refusal> {
        of_a_chat(project, carried)
            .keep(&carried.file, from)
            .map_err(conversation_refused)
    }

    fn give_conversation(
        &self,
        project: &Path,
        carried: &purlis_host::Carried,
        into: &Path,
    ) -> Result<String, purlis_host::protocol::session::Refusal> {
        let found = of_a_chat(project, carried)
            .find()
            .map_err(conversation_refused)?;
        std::fs::copy(&found.path, into).map_err(|why| {
            conversation_refused(crate::conversationmove::Refused::Io(format!(
                "the conversation could not be read: {why}"
            )))
        })?;
        Ok(found.shape)
    }

    fn clones_of(
        &self,
        project: &Path,
        workspace: &str,
    ) -> Result<Vec<String>, purlis_host::protocol::session::Refusal> {
        clones_in(project, workspace).map_err(code_refused)
    }

    fn origins_of(
        &self,
        project: &Path,
        workspace: &str,
        repos: &[String],
    ) -> std::collections::BTreeMap<String, String> {
        origins_in(project, workspace, repos)
    }

    /// A file a chat here printed, read for the window (1.90, #6387): the core's
    /// [`crate::panelinks::onrunner`], with the path as data.
    fn read_file(
        &self,
        project: &Path,
        cwd: Option<&Path>,
        path: &str,
        reach: purlis_host::protocol::session::FileReach,
        at: Option<u64>,
    ) -> Result<purlis_host::protocol::session::FileRead, purlis_host::protocol::session::Refusal>
    {
        let machine = crate::sandbox::Machine::this();
        Ok(crate::panelinks::onrunner::read_for_window(
            &crate::panelinks::onrunner::Asked {
                project,
                cwd,
                path,
                reach,
                at,
                machine: &machine,
                guarded: &crate::panelinks::guarded_folders(machine.home.as_deref()),
            },
        ))
    }

    fn program_starting(
        &self,
        projects: &Path,
    ) -> Result<(), purlis_host::protocol::session::Refusal> {
        held::first_program_starting(projects).map_err(|why| {
            purlis_host::protocol::session::Refusal {
                code: purlis_host::protocol::session::NOT_STARTED.into(),
                why,
                data: None,
            }
        })?;
        let _ = self.first.set(std::time::SystemTime::now());
        Ok(())
    }

    fn repos_held(
        &self,
        projects: &Path,
    ) -> Result<
        (Vec<purlis_host::protocol::session::RepoHeld>, Vec<String>),
        purlis_host::protocol::session::Refusal,
    > {
        // One limit for the whole look, however it divides (#5312).
        let until = std::time::Instant::now() + held::LOOK_WITHIN;
        let (repos, mut unread) = held::repos_held_until(projects, until);
        // **And what a task kept outside them** (#4781), in the runner's home, purlis's data home
        // (#5029) and, where it is looked through, the rest of its file system (#4933): every
        // folder purlis keeps for itself is left out by name, wherever it is (#5028). Since the
        // first program, as marked beside them, so a host started again keeps that time.
        let marked = held::first_program_at(projects).unwrap_or_else(|why| {
            unread.push(why);
            None
        });
        let since = match (marked, self.first.get().copied()) {
            (Some(marked), Some(here)) => Some(marked.min(here)),
            (marked, here) => marked.or(here),
        };
        match since {
            None => {}
            Some(since) => match self
                .home
                .as_deref()
                .filter(|home| home.is_absolute() && home.parent().is_some())
            {
                Some(home) => {
                    // The home as the walk beyond it meets it, wherever a link puts it.
                    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
                    let kept: Vec<std::path::PathBuf> = std::iter::once(projects.to_path_buf())
                        .chain(projects.parent().map(Path::to_path_buf))
                        .chain(self.own.iter().cloned())
                        .flat_map(|one| {
                            let real = std::fs::canonicalize(&one).ok();
                            std::iter::once(one).chain(real)
                        })
                        .collect();
                    // The data home the projects are in, as the walks meet it: only where they
                    // are its `projects`, as a runner keeps them (#5029).
                    let projects_real =
                        std::fs::canonicalize(projects).unwrap_or_else(|_| projects.into());
                    let data = projects_real
                        .parent()
                        .filter(|_| {
                            projects_real.file_name()
                                == Some(std::ffi::OsStr::new(crate::datahome::PROJECTS))
                        })
                        .map(Path::to_path_buf);
                    let listed: Vec<std::path::PathBuf> = repos
                        .iter()
                        .map(|one| {
                            let mut at = projects_real.join(&one.project);
                            if !one.path.is_empty() {
                                at.push(&one.path);
                            }
                            at
                        })
                        .collect();
                    let since = since.checked_sub(held::CHANGED_WITHIN).unwrap_or(since);
                    let beyond = self.beyond.as_deref().map(|root| held::Beyond {
                        root,
                        owner: rustix::process::geteuid().as_raw(),
                    });
                    let mut skip = kept.clone();
                    skip.push(home.clone());
                    skip.extend(data.clone());
                    // Found once for the cutoff and what is left out, and kept while whole: what
                    // the user may write can't grow (#5030).
                    let found = beyond.map(|beyond| {
                        let mut cached = self
                            .writable
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        match cached.as_ref() {
                            Some(found) if found.since == Some(since) && found.skip == skip => {
                                found.clone()
                            }
                            _ => {
                                let found = held::writable_until(beyond, &skip, since, until);
                                *cached = found.whole().then(|| found.clone());
                                found
                            }
                        }
                    });
                    unread.extend(held::outside_until(
                        &home,
                        data.as_deref().map(|data| held::DataHome {
                            data,
                            projects: &projects_real,
                            listed: &listed,
                        }),
                        &kept,
                        Some(since),
                        beyond.zip(found.as_ref()),
                        until,
                    ));
                }
                None => unread.push(
                    "the runner names no home folder purlis can look through, so what a task \
                     kept outside its project could not be looked for"
                        .to_owned(),
                ),
            },
        }
        let unread = held::ran_out_first(unread);
        let repos = repos
            .into_iter()
            .map(|one| purlis_host::protocol::session::RepoHeld {
                project: one.project,
                path: one.path,
                refs: wire_refs(one.refs),
                changed: one
                    .changed
                    .into_iter()
                    .map(|change| purlis_host::protocol::session::ChangedFile {
                        path: change.path,
                        now: change.now,
                    })
                    .collect(),
            })
            .collect();
        Ok((repos, unread))
    }
}

#[cfg(unix)]
fn of_a_chat<'a>(
    project: &'a Path,
    carried: &'a purlis_host::Carried,
) -> crate::conversationmove::OfAChat<'a> {
    crate::conversationmove::OfAChat {
        root: project,
        workspace: &carried.workspace,
        profile: &carried.profile,
        conversation: &carried.conversation,
    }
}

#[cfg(unix)]
fn conversation_refused(
    why: crate::conversationmove::Refused,
) -> purlis_host::protocol::session::Refusal {
    use purlis_host::protocol::session;
    let code = match &why {
        crate::conversationmove::Refused::NotAllowed(_) => session::NOT_ALLOWED,
        _ => session::NOT_STARTED,
    };
    session::Refusal {
        code: code.into(),
        why: why.to_string(),
        data: None,
    }
}

#[cfg(unix)]
fn moves_scratch() -> Result<tempfile::TempDir, purlis_host::protocol::session::Refusal> {
    tempfile::Builder::new()
        .prefix("purlis-move-")
        .tempdir()
        .map_err(|why| purlis_host::protocol::session::Refusal {
            code: purlis_host::protocol::session::NOT_STARTED.into(),
            why: format!("there is no room to move the work: {why}"),
            data: None,
        })
}

fn run(dir: &Path, args: &[&str]) -> Result<git::Run, Refused> {
    git::run_untimed(dir, args).map_err(git_missing)
}

#[cfg(test)]
mod tests;
