// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis worktree update` and `purlis worktree push` (qw387): keep a branch folder current
//! and publish its branch, beside `purlis worktree commit`.
//!
//! A linked worktree keeps its index, HEAD and rebase state in its clone's `.git`, which a
//! sandboxed chat may not write, so its own `git fetch`, `git rebase` and `git reset` fail
//! there. These verbs are git-shaped and small, and in a chat the app runs them
//! ([`crate::gitbroker`]); from a terminal they run here. What the app notes of an update it
//! keeps in the project's own state ([`Here::notes`]), and never in a git directory.
//!
//! - **update**: fetch the base's remote, bring the base up to it where that is a fast-forward
//!   nothing has checked out ([`crate::worktree::fresh`]), and rebase the piece onto the base:
//!   the one named, a remote-tracking branch among them (`origin/main`), or the one recorded
//!   when the piece was cut. **Only the piece's own commits move** (#3836): those after where
//!   it left the base it was recorded as cut from, so a piece cut from a base that had moved
//!   apart from its remote leaves that base's commits behind, as `git rebase --onto <new>
//!   <old>` would, and a base named in place of the recorded one is recorded. A rebase stops on
//!   a conflict and names the files; `--continue` stages exactly the files git named, once
//!   resolved, each as the one file on disk with one name as a save does (`planegit::ondisk`),
//!   and goes on;
//!   `--abort` puts the branch back. **A move that cannot finish does not start**: for a
//!   sandboxed chat, the rebase is judged by the clone guard's own rules first
//!   ([`crate::cloneupdate::judged`]) and refused where it would write a file the chat's
//!   sandbox denies, naming it. A folder with uncommitted changes is refused.
//! - **update `--merge`** (#5253, [`merge`]): the same fetch and the same base, merged into the
//!   branch instead of its commits being replayed, so nothing is rewritten and a plain push
//!   follows. It stops, goes on and goes back as a rebase does.
//! - **update, standing in a workspace's clone** (#3831): fetch the remote its branch follows,
//!   and fast-forward the branch to it or rebase the branch's own commits onto it, with the
//!   same `--continue` and `--abort`, the same judging for a sandboxed chat, and the same
//!   refusal of uncommitted changes. Never the project's root folder, which is the person's.
//!   For a sandboxed chat, the app runs no rebase in a clone: it fetches, works out the rebase
//!   and names it, for the chat's own git to run in its own sandbox, and goes on or back the
//!   same way; the app then only puts the branch where it belongs, from the commit it recorded
//!   ([`settled_by_the_chat`]).
//!   Either kind is refused where it would write over a file on disk that the current commit
//!   does not track (an ignored `.env`, an untracked file): someone's work, which git would
//!   overwrite or stop on halfway.
//! - **update, to fetch alone** (`--fetch-only`): the remote is fetched, so the folder's
//!   remote-tracking branches say what it has now, and nothing else moves, whatever the folder
//!   holds uncommitted.
//! - **push**: the folder's own branch, under its own name, to its remote, after purlis's scan
//!   of what it would publish. Over the remote's copy only where purlis's own update rewrote
//!   the branch (#3895): the update notes the commit the remote's copy was at, where the folder
//!   had all of it, and the push is leased to exactly that commit, with any commits added since
//!   on top. A remote someone else moved, a branch rewritten any other way, or a note purlis
//!   cannot read refuses it, naming what to do. A plain push does this; `--force-with-lease`
//!   asks for nothing more, so no chat ever needs a force push approved. A push or an update first
//!   puts the branch on the forge's own commit of a push that was held and the person approved
//!   ([`heldpush`], #10487).
//!
//! Every git call goes through the hardened runner. Nothing here amends or resets, and nothing
//! merges into or pushes another branch.

use std::path::{Path, PathBuf};

use crate::gitbroker::commit as broker;
use crate::gitstate::{self, Operation};
use crate::hookwire::UpdateStep;
use crate::planegit::ondisk;
use crate::repocmd::Say;
use crate::worktree::{self, git, name};

mod heldpush;
mod merge;
mod waiting;
#[cfg(all(test, unix))]
mod waiting_tests;

/// The branch folder a verb acts on.
pub struct Piece<'a> {
    pub root: &'a Path,
    pub ws: &'a str,
    pub repo: &'a str,
    pub piece: &'a str,
}

/// What the verb may reach, where a chat asks.
#[derive(Default)]
pub struct Reach<'a> {
    /// The hosts a fetch or a push may reach: a sandboxed chat's internet access. `None`, no
    /// limit, from a terminal or a chat that is not sandboxed.
    pub hosts: Option<&'a [String]>,
    /// Where a sandboxed chat that asks was started: an update is judged for the files its
    /// sandbox denies. `None` from a terminal or a chat that is not sandboxed.
    pub sandboxed_at: Option<&'a Path>,
    /// Whether the app runs the verb for a chat: its push is then never signed, whatever
    /// `push.gpgSign` says. `false` from a terminal, where the person's own config holds.
    pub for_a_chat: bool,
}

/// The settings every rebase here runs with, whatever the repository's config says: no editor,
/// no signer, no upkeep after it, and no other branch moved with it.
const REBASE: [&str; 22] = [
    "-c",
    "rebase.backend=merge",
    "-c",
    "core.editor=:",
    "-c",
    "sequence.editor=:",
    "-c",
    "core.logAllRefUpdates=false",
    "-c",
    "commit.gpgSign=false",
    "-c",
    "rebase.updateRefs=false",
    "-c",
    "rebase.autoSquash=false",
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
    // A failed `exec` is never rescheduled, and no note is copied to the commits a rebase
    // writes (`notes.rewriteRef` could name a ref the chat chose): #7594, round 4.
    "-c",
    "rebase.rescheduleFailedExec=false",
    "-c",
    "notes.rewrite.rebase=false",
];

/// `purlis worktree update`: one step of it in `piece`, its exit status, its lines said.
pub fn update(piece: &Piece, step: &UpdateStep, reach: &Reach, say: &mut dyn FnMut(Say)) -> u8 {
    mended(piece.root, piece.ws, piece.repo, say);
    // A stopped rebase leaves the folder on no branch: going on or back needs none.
    let on_a_branch = matches!(step, UpdateStep::Start { .. } | UpdateStep::Merge { .. });
    let ran = Here::of(piece, on_a_branch).and_then(|here| {
        let lock = broker::lock_of(&here.git_dir);
        let _held = waiting::held(&lock, &here.label, say);
        // Before any git that writes runs in the folder (#7553).
        worktree::record::refused(&here.git_dir)?;
        here.say_if_noted_now(say);
        let went = match step {
            UpdateStep::Start { base } => start(piece, &here, base.as_deref(), reach, say),
            UpdateStep::Merge {
                base,
                take_base_baselines,
            } => merge::start(
                piece,
                &here,
                base.as_deref(),
                *take_base_baselines,
                reach,
                say,
            ),
            UpdateStep::Continue => go_on(&here, None, say),
            UpdateStep::ContinueWith { message } => go_on(&here, Some(message), say),
            UpdateStep::Abort => abort(&here, reach.sandboxed_at.map(|at| (piece.root, at)), say),
            UpdateStep::FetchOnly => fetched_piece(piece, &here, reach, say),
        };
        here.say_if_the_record_changed(say);
        went
    });
    ran.unwrap_or_else(|why| {
        say(Say::Fail(why.into()));
        1
    })
}

/// A workspace's clone, its own checkout, that `purlis worktree update` brings up to its
/// remote (#3831).
pub struct CloneAt<'a> {
    pub root: &'a Path,
    pub ws: &'a str,
    pub repo: &'a str,
}

/// `purlis worktree update` standing in a clone (#3831): one step of it, its exit status, its
/// lines said. A rebase it stops goes on or back as a branch folder's does.
pub fn update_clone(
    at: &CloneAt,
    step: &UpdateStep,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> u8 {
    mended(at.root, at.ws, at.repo, say);
    let chat_resumes = reach.sandboxed_at.is_some();
    // For a sandboxed chat, a re-run after its own git ran the step finds the clone on no
    // branch, and settles it as `--continue` does.
    let on_a_branch = matches!(step, UpdateStep::Start { .. }) && !chat_resumes;
    let ran = Here::of_clone(at, on_a_branch).and_then(|mut here| {
        here.chat_resumes = chat_resumes;
        let lock = broker::lock_of(&here.git_dir);
        let _held = waiting::held(&lock, &here.label, say);
        match step {
            UpdateStep::Start { .. } if here.chat_resumes && here.branch.is_empty() => {
                if Record::read(&here.notes).is_none() {
                    return Err(format!(
                        "{} is on no branch (a detached HEAD), so there is no branch to update",
                        here.label
                    ));
                }
                settled_by_the_chat(&here, &UpdateStep::Continue, say)
            }
            UpdateStep::Start { base } => start_clone(at, &here, base.as_deref(), reach, say),
            UpdateStep::Merge { .. } => Err(format!(
                "{} is a clone, brought up to the remote branch its own branch follows: `--merge` \
                 is for a branch folder. Nothing was moved",
                here.label
            )),
            UpdateStep::Continue | UpdateStep::ContinueWith { .. } | UpdateStep::Abort
                if here.chat_resumes =>
            {
                settled_by_the_chat(&here, step, say)
            }
            UpdateStep::Continue => go_on(&here, None, say),
            UpdateStep::ContinueWith { message } => go_on(&here, Some(message), say),
            UpdateStep::Abort => abort(&here, reach.sandboxed_at.map(|chat| (at.root, chat)), say),
            UpdateStep::FetchOnly => fetched_clone(at, &here, reach, say),
        }
    });
    ran.unwrap_or_else(|why| {
        say(Say::Fail(why.into()));
        1
    })
}

/// `purlis worktree push`: the branch of `piece` pushed to its remote, over the remote's copy
/// where purlis's own update rewrote it (#3895).
pub fn push(piece: &Piece, reach: &Reach, say: &mut dyn FnMut(Say)) -> u8 {
    push_told(piece, reach, say).0
}

/// **A branch of a pool's runner, as this machine fetched it** (#10175): `refs/remotes/<pool>/
/// <branch>` of the clone of `repo` in workspace `ws` of the project at `root`.
#[derive(Debug, Clone, Copy)]
pub struct FromARunner<'a> {
    pub root: &'a Path,
    pub ws: &'a str,
    pub repo: &'a str,
    pub pool: &'a str,
    pub branch: &'a str,
}

/// **A runner's branch pushed from this machine** (#10175), where the runner's own push failed:
/// the commit `refs/remotes/<pool>/<branch>` holds in the clone, as this machine last fetched it
/// from the runner (#2046, #9796), sent to the clone's remote as `<branch>`, by its id. It is
/// held to what a push of a branch folder is: never the remote's default branch, scanned for
/// what it would publish past what the remote says it has (ADR 0074), unsigned by the person's
/// key, and **never over commits the remote's `<branch>` has that it does not**: purlis rewrote
/// nothing here, so nothing vouches for a rewrite. No branch of the clone is made or moved.
/// Answers its status and the commit it sent, where it went.
pub fn push_from_a_runner(
    from: &FromARunner,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> (u8, Option<String>) {
    match pushed_from_a_runner(from, reach, say) {
        Ok(sent) => (0, Some(sent)),
        Err(why) => {
            say(Say::Fail(why.into()));
            (1, None)
        }
    }
}

fn pushed_from_a_runner(
    from: &FromARunner,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<String, String> {
    let FromARunner {
        root,
        ws,
        repo,
        pool,
        branch,
    } = *from;
    name::branch_name_ok(branch).map_err(|why| why.to_string())?;
    name::branch_name_ok(pool).map_err(|why| why.to_string())?;
    let clone = worktree::clone_dir(root, ws, repo).map_err(|why| why.to_string())?;
    mended(root, ws, repo, say);
    let kept = format!("refs/remotes/{pool}/{branch}");
    let ours = commit_of(&clone, &format!("{kept}^{{commit}}")).ok_or_else(|| {
        format!(
            "this machine holds no {branch} fetched from {pool}'s runner, so nothing was \
             pushed. Its branches come here when the runner's work is fetched: try again in a \
             minute"
        )
    })?;
    let git_dir = clone.join(".git");
    let lock = broker::lock_of(&git_dir);
    let _held = waiting::held(&lock, repo, say);
    let none = format!("{repo} has no remote to push {branch} to");
    let remote = remote_or_why(&clone, repo, branch, none)?;
    // Asked of the remote itself, never read from the clone.
    let default = worktree::fresh::asked_default(root, &clone, &remote, reach.hosts)
        .map_err(|why| no_default(&remote, repo, &why, false))?;
    if default == branch {
        return Err(format!(
            "{branch} is the branch the remote names its default, and purlis pushes a task's own \
             branch only. Nothing was pushed"
        ));
    }
    // Fetched first, so the scan reads what the remote has now.
    crate::repocmd::sync::fetch_branches(root, &clone, &remote, &[branch, &default], reach.hosts)
        .map_err(|why| format!("{why}. Nothing was pushed"))?;
    let (_, helper) = crate::repocmd::sync::reach(root, &clone, &remote, reach.hosts, true)?;
    let has = remote_has(&clone, helper.as_deref(), &remote)?;
    let local_ref = name::as_ref(branch);
    let theirs = has.branch(branch);
    if let Some(theirs) = &theirs {
        if *theirs == ours {
            say(Say::Done(
                format!(
                    "{repo}: {remote} already has {branch} at {}, as {pool}'s runner has it",
                    short(&ours)
                )
                .into(),
            ));
            return Ok(ours);
        }
        if !is_ancestor(&clone, theirs, &ours)? {
            return Err(format!(
                "{remote}'s {branch} has commits that {pool}'s runner's {branch} does not, so \
                 purlis does not push over them. Nothing was pushed. Bring them in on the runner \
                 (`purlis worktree update`), then push again"
            ));
        }
    }
    // purlis's scan of what the push would publish, as a branch folder's push runs it.
    let updates = format!(
        "{local_ref} {ours} {local_ref} {}\n",
        theirs.as_deref().unwrap_or(NOTHING)
    );
    let scan = crate::diffscan::pushed_knowing(&clone, &updates, &has.ids)?;
    if scan.changes_the_allowlist {
        return Err(crate::diffscan::PUSH_ALLOWLIST_REFUSAL.trim().to_owned());
    }
    if !scan.refused.is_empty() {
        return Err(
            crate::diffscan::refusal(crate::diffscan::Stopped::Push, &scan.refused)
                .trim()
                .to_owned(),
        );
    }
    // The commit scanned, by its id.
    let refspec = git::push_refspec(&ours, &local_ref);
    let mut args = vec!["push"];
    // The person's key signs only what the person pushes.
    if reach.for_a_chat {
        args.push("--no-signed");
    }
    args.extend([remote.as_str(), refspec.as_str()]);
    crate::lfsupload::before_push(&crate::lfsupload::Push {
        dir: &clone,
        helper: helper.as_deref(),
        args: &args,
        tip: &ours,
        remote: &remote,
    })?;
    let mut sending = vec!["-c", "core.logAllRefUpdates=false"];
    sending.extend(args.iter().copied());
    let sent = git::run_network(&clone, helper.as_deref(), &sending).map_err(|e| e.to_string())?;
    if !sent.ok() {
        if crate::signingsetup::retry::refused_unsigned(crate::forge::Kind::GitHub, &sent.err) {
            return Err(crate::signingsetup::retry::refused_said(
                crate::forge::Kind::GitHub,
                branch,
            ));
        }
        heldpush::say_held(&ours, &sent.err, say);
        return Err(format!(
            "git did not push {branch} to {remote}: {}",
            why_git_failed(&sent)
        ));
    }
    say(Say::Done(
        format!(
            "{repo}: {branch} at {}, as this machine fetched it from {pool}'s runner, pushed to \
             {remote}",
            short(&ours)
        )
        .into(),
    ));
    Ok(ours)
}

/// **What the person's machine answered of a push it made for this runner's `piece`** (#10175),
/// where the forge route held it (#10487): the commit it names is noted, so the folder follows
/// the push once the person approves it. The lines to tell the chat besides.
pub fn note_held_by_the_window(piece: &Piece, lines: &[Say]) -> Vec<Say> {
    heldpush::note_held_by_the_window(piece, lines)
}

/// A commit's id as a sentence names it.
fn short(oid: &str) -> &str {
    oid.get(..12).unwrap_or(oid)
}

/// **A push the forge refused because the branch's commits aren't signed** (#5630): which
/// forge, where, and what was refused. The chat is told it in [`crate::signingsetup::retry`]'s
/// words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsignedRefused {
    pub kind: crate::forge::Kind,
    pub host: String,
    /// The repository's path on the forge, where the plane knows the forge; else the remote.
    pub path: String,
    pub branch: String,
    pub commit: String,
}

/// [`push`], and the push the forge refused for unsigned commits, where it was refused so.
pub fn push_told(
    piece: &Piece,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> (u8, Option<UnsignedRefused>) {
    let (code, unsigned, _) = push_sent(piece, reach, say);
    (code, unsigned)
}

/// [`push_told`], and **the commit the push sent**, where it went (T1-41, Q277): the one its
/// refspec named by id, which the remote's branch is now at. Never a `HEAD` read after the
/// push, which a chat may have moved meanwhile.
pub fn push_sent(
    piece: &Piece,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> (u8, Option<UnsignedRefused>, Option<String>) {
    mended(piece.root, piece.ws, piece.repo, say);
    let mut unsigned = None;
    let mut sent = None;
    let ran = Here::of(piece, true).and_then(|here| {
        let lock = broker::lock_of(&here.git_dir);
        let _held = waiting::held(&lock, &here.label, say);
        worktree::record::refused(&here.git_dir)?;
        here.say_if_noted_now(say);
        let went = pushed(piece, &here, reach, say, &mut unsigned, &mut sent);
        here.say_if_the_record_changed(say);
        went
    });
    let code = ran.unwrap_or_else(|why| {
        say(Say::Fail(why.into()));
        1
    });
    (code, unsigned, sent.filter(|_| code == 0))
}

/// The clone's config freed of a base recorded under no branch ([`worktree::mend_nameless_base`]),
/// before a verb asks git anything that reads it, and said either way.
pub(crate) fn mended(root: &Path, ws: &str, repo: &str, say: &mut dyn FnMut(Say)) {
    let Ok(clone) = worktree::clone_dir(root, ws, repo) else {
        return;
    };
    match worktree::mend_nameless_base(&clone) {
        Ok(false) => {}
        Ok(true) => say(Say::Warn(
            format!(
                "{repo}'s git config held a base recorded under no branch, which stops git. \
                 purlis removed that entry; a branch that lost its base to it still counts from \
                 the one recorded before"
            )
            .into(),
        )),
        Err(why) => say(Say::Warn(
            format!(
                "{repo}'s git config holds a base recorded under no branch, which stops git, and \
                 purlis could not remove it ({why}). Remove it from your own terminal: git -C \
                 <clone> config --remove-section branch."
            )
            .into(),
        )),
    }
}

/// The folder, its clone, its git directory and its branch.
struct Here {
    root: PathBuf,
    folder: PathBuf,
    clone: PathBuf,
    git_dir: PathBuf,
    branch: String,
    /// The folder, as a sentence names it: `<repo> · <piece>`, or `<repo>` for a clone.
    label: String,
    /// Where purlis's notes of its updates of this folder are kept ([`notes_of`]).
    notes: PathBuf,
    /// Whether a rebase stopped here goes on or back by the asking chat's own git, in its
    /// sandbox: a clone, for a sandboxed chat ([`settled_by_the_chat`]).
    chat_resumes: bool,
    /// Whether the app noted this folder's branch only now, because it was cut before the app
    /// kept the note ([`worktree::record::own_branch`]).
    noted_now: bool,
}

/// The folder under the project's state that holds purlis's notes of its updates of the folder
/// whose git directory is `git_dir`: its own, named for that directory, so a branch folder and
/// its clone never share one. Outside every git directory, under a state folder no sandboxed
/// chat writes (`docs/plane-format.md`, `app/worktree-updates/`).
pub(crate) fn notes_of(root: &Path, git_dir: &Path) -> PathBuf {
    use sha2::Digest as _;
    let named = std::fs::canonicalize(git_dir).unwrap_or_else(|_| git_dir.to_path_buf());
    let digest = sha2::Sha256::digest(named.to_string_lossy().as_bytes());
    crate::names::state(root)
        .join(NOTES)
        .join(crate::extension::hex(&digest))
}

/// `git_dir`'s notes forgotten: its folder has gone, and a folder cut later under its name is a
/// new one.
pub(crate) fn forget_notes(root: &Path, git_dir: &Path) {
    let _ = std::fs::remove_dir_all(notes_of(root, git_dir));
}

/// One of purlis's notes written whole, under the project's state ([`crate::plane::write_private`]).
pub(crate) fn note(root: &Path, notes: &Path, file: &str, text: &str) -> std::io::Result<()> {
    note_bytes(root, notes, file, text.as_bytes())
}

/// [`note`], where what is kept is bytes, not text: a rebase's plan, whose subjects are in any
/// encoding.
fn note_bytes(root: &Path, notes: &Path, file: &str, bytes: &[u8]) -> std::io::Result<()> {
    crate::contain::no_link_on_the_way(root, notes)?;
    std::fs::create_dir_all(notes)?;
    crate::plane::write_private(root, &notes.join(file), bytes)
}

impl Here {
    /// The folder of `piece`, refused where it is on no branch and `on_a_branch` is asked.
    fn of(piece: &Piece, on_a_branch: bool) -> Result<Self, String> {
        let Piece {
            root,
            ws,
            repo,
            piece,
        } = *piece;
        let folder = worktree::path_for(root, ws, repo, piece).map_err(|e| e.to_string())?;
        let folder =
            worktree::confine::within_workspace(root, ws, &folder).map_err(|e| e.to_string())?;
        if folder.symlink_metadata().is_err() {
            return Err(format!(
                "workspace '{ws}' has no branch folder {repo} · {piece}: `purlis worktree list` \
                 shows those it has"
            ));
        }
        let clone = worktree::clone_dir(root, ws, repo).map_err(|e| e.to_string())?;
        let git_dir = PathBuf::from(ran(&folder, &["rev-parse", "--absolute-git-dir"])?);
        // Every git call here is held to this directory: it must be the clone's own record of
        // this very folder.
        if !own_record_of(&clone, &git_dir, &folder) {
            return Err(format!(
                "{repo} · {piece} keeps its git directory somewhere other than its clone's \
                 `.git/worktrees`, so purlis does not update or push it for a chat: do it from \
                 your own terminal"
            ));
        }
        let branch = ran(&folder, &["branch", "--show-current"])?;
        if branch.is_empty() && on_a_branch {
            return Err(format!(
                "{repo} · {piece} is on no branch (a detached HEAD), so there is no branch to \
                 update or push"
            ));
        }
        // `HEAD` is the branch the cut noted, exactly, or (mid-rebase) a bare commit id (#7594).
        let own = worktree::record::held(root, &git_dir, &folder, &branch)?;
        Ok(Self {
            notes: notes_of(root, &git_dir),
            chat_resumes: false,
            noted_now: own.is_some_and(|own| own.noted_now),
            root: root.to_path_buf(),
            folder,
            clone,
            git_dir,
            branch,
            label: format!("{repo} · {piece}"),
        })
    }

    /// The clone `at` itself, its own checkout (#3831), refused where it is on no branch and
    /// `on_a_branch` is asked, or where its git directory is not its own `.git`.
    fn of_clone(at: &CloneAt, on_a_branch: bool) -> Result<Self, String> {
        let CloneAt { root, ws, repo } = *at;
        let clone = worktree::clone_dir(root, ws, repo).map_err(|e| e.to_string())?;
        let git_dir = PathBuf::from(ran(&clone, &["rev-parse", "--absolute-git-dir"])?);
        let own = std::fs::canonicalize(clone.join(".git")).ok();
        if !worktree::is_own_git_dir(&clone.join(".git"))
            || own.is_none()
            || own != std::fs::canonicalize(&git_dir).ok()
        {
            return Err(format!(
                "{repo} keeps its git directory somewhere other than its own `.git`, so purlis \
                 does not update it for a chat: update it from your own terminal"
            ));
        }
        let branch = ran(&clone, &["branch", "--show-current"])?;
        if branch.is_empty() && on_a_branch {
            return Err(format!(
                "{repo} is on no branch (a detached HEAD), so there is no branch to update"
            ));
        }
        Ok(Self {
            notes: notes_of(root, &git_dir),
            chat_resumes: false,
            noted_now: false,
            root: root.to_path_buf(),
            folder: clone.clone(),
            clone,
            git_dir,
            branch,
            label: repo.to_owned(),
        })
    }
}

impl Here {
    /// Says that the folder's branch was noted now, where it was.
    fn say_if_noted_now(&self, say: &mut dyn FnMut(Say)) {
        if self.noted_now {
            say(Say::Warn(
                format!(
                    "{} was cut before purlis kept a note of its branch, so purlis noted {} now, \
                     the branch it is on and the one its cut recorded a base for",
                    self.label, self.branch
                )
                .into(),
            ));
        }
    }

    /// Looks at the record again, now git has run: what a chat wrote while it ran is reported,
    /// not prevented (#7594).
    fn say_if_the_record_changed(&self, say: &mut dyn FnMut(Say)) {
        if let Err(why) = worktree::record::refused(&self.git_dir) {
            say(Say::Warn(
                format!("the record of {} changed while git ran: {why}", self.label).into(),
            ));
        }
    }
}

/// Whether `git_dir` is the record the clone at `clone` keeps of the linked worktree at
/// `folder`: a directory right inside the clone's own `.git/worktrees`, whose `gitdir` names
/// that folder's `.git`. Links are followed on both sides before they are compared.
pub(crate) fn own_record_of(clone: &Path, git_dir: &Path, folder: &Path) -> bool {
    let canon = |path: &Path| std::fs::canonicalize(path).ok();
    if !worktree::is_own_git_dir(&clone.join(".git")) {
        return false;
    }
    let (Some(records), Some(record), Some(folder)) = (
        canon(&clone.join(".git").join("worktrees")),
        canon(git_dir),
        canon(folder),
    ) else {
        return false;
    };
    if record.parent() != Some(records.as_path()) {
        return false;
    }
    let Ok(pointer) = std::fs::read_to_string(record.join("gitdir")) else {
        return false;
    };
    Path::new(pointer.trim())
        .parent()
        .and_then(canon)
        .is_some_and(|named| named == folder)
}

/// What git printed for `args` in `dir`, trimmed, or why not.
fn ran(dir: &Path, args: &[&str]) -> Result<String, String> {
    let run = git::run(dir, args, git::READ).map_err(|e| e.to_string())?;
    if run.ok() {
        Ok(run.line().trim().to_owned())
    } else {
        Err(format!("git could not answer: {}", first_line(&run.err)))
    }
}

/// The most characters of one line of git's words that reach a chat.
const MAX_GIT_LINE: usize = 300;

/// `line` without what a terminal would act on: an ANSI escape sequence (`ESC [ ... final`) and
/// every other control character, since a remote's words reach a chat and its person's screen.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            // Parameters and intermediates run up to the final byte (`@` to `~`).
            for next in chars.by_ref() {
                if ('\u{40}'..='\u{7e}').contains(&next) {
                    break;
                }
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// What git said when it failed, or, where it said nothing, what is known of how it ended: a git
/// stopped at its deadline answers no code and no words, and a reason that is empty reaches the
/// chat as `git did not push <branch> to origin:` with nothing after it.
fn why_git_failed(run: &git::Run) -> String {
    // Every line git said, not only the first: its first is often `RPC failed; HTTP 403`, and
    // the lines that follow it (`remote: ...`, `! [remote rejected] ...`) are the remote's words.
    // Each line is cut short: a remote's words are not trusted to be brief.
    let said: Vec<String> = run
        .err
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(4)
        .map(plain)
        .filter(|line| !line.is_empty())
        .map(|line| line.chars().take(MAX_GIT_LINE).collect())
        .collect();
    if !said.is_empty() {
        return said.join(" | ");
    }
    match run.code {
        None => "git did not finish within the time purlis gives a network call, and said \
                 nothing. Nothing is known to have been sent; run the push again"
            .to_owned(),
        Some(code) => format!("git exited with code {code} and said nothing"),
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_owned()
}

/// The remote branch `branch` of `clone` is fetched from: its own, else `origin` where the
/// clone has one. `None` for a clone with no remote.
pub(crate) fn remote_of(clone: &Path, branch: &str) -> Option<String> {
    let key = format!("branch.{branch}.remote");
    let said = git::run(clone, &["config", "--get", &key], git::READ).ok()?;
    let named = said.line().trim();
    if said.ok() && !named.is_empty() && named != "." {
        return Some(named.to_owned());
    }
    let origin = git::run(clone, &["remote", "get-url", "origin"], git::READ).ok()?;
    origin.ok().then(|| "origin".to_owned())
}

/// [`remote_of`], or why there is none: a clone with no such remote, or a config git would not
/// read (#4436), which is not the same trouble and has a different repair.
/// **The remote `branch` of `repo`'s clone in workspace `ws` goes to**, or why there is none:
/// what a push of it is sent to (Sign and retry fetches it first, #5630).
pub fn remote_for(root: &Path, ws: &str, repo: &str, branch: &str) -> Result<String, String> {
    let clone = worktree::clone_dir(root, ws, repo).map_err(|why| why.to_string())?;
    remote_or_why(
        &clone,
        repo,
        branch,
        format!("{repo} has no remote to push {branch} to"),
    )
}

fn remote_or_why(clone: &Path, repo: &str, branch: &str, none: String) -> Result<String, String> {
    if let Some(remote) = remote_of(clone, branch) {
        return Ok(remote);
    }
    // git answers 2 for a remote that is not there, and 128 for one it could not look for.
    match git::run(clone, &["remote", "get-url", "origin"], git::READ) {
        Ok(asked) if !asked.ok() && asked.code != Some(2) => Err(format!(
            "git could not read {repo}'s config, so purlis cannot tell which remote {branch} \
             goes to: {}",
            first_line(&asked.err)
        )),
        _ => Err(none),
    }
}

/// Why `--continue` and `--abort` have nothing in the folder to act on, where git has neither a
/// rebase nor a merge stopped there: what it has instead, or a `REBASE_HEAD` an earlier rebase
/// left, is named.
fn neither_stopped(here: &Here, stopped: Option<&gitstate::Stopped>) -> String {
    let none = format!("no rebase is stopped in {}, and no merge", here.label);
    if let Some(stopped) = stopped {
        return format!("{none}: {}", stopped.why());
    }
    let left = here.git_dir.join("REBASE_HEAD").symlink_metadata().is_ok();
    if left {
        format!("{none}: the `REBASE_HEAD` there is left over from an earlier rebase")
    } else {
        none
    }
}

/// What a rebase that git stopped says, and its status.
fn stopped_said(here: &Here, git_said: &str, say: &mut dyn FnMut(Say)) -> u8 {
    let label = &here.label;
    match gitstate::stopped(&here.folder) {
        Some(stopped) if stopped.operation == Some(Operation::Rebase) => {
            let files = if stopped.unmerged.is_empty() {
                String::new()
            } else {
                format!(" on a conflict in {}", stopped.unmerged.join(", "))
            };
            let next = if here.chat_resumes {
                format!(
                    "Resolve them and `git add` them in the clone, then {GO_ON_YOURSELF}; or \
                     {GO_BACK_YOURSELF}"
                )
            } else {
                "Resolve them in the folder, then `purlis worktree update --continue`; or \
                 `purlis worktree update --abort` puts the branch back where it was"
                    .to_owned()
            };
            say(Say::Fail(
                format!("the rebase of {label} stopped{files}. {next}").into(),
            ));
        }
        _ => say(Say::Fail(
            format!("git did not rebase {label}: {}", first_line(git_said)).into(),
        )),
    }
    1
}

/// The base an update brings in, fetched and brought up to its remote where it may be.
struct Brought {
    /// The branch the base names.
    base: String,
    /// What to bring in: the base, or its remote-tracking branch where the base is behind it and
    /// checked out.
    onto: String,
    /// The base recorded when the piece was cut.
    recorded: Option<String>,
    /// The base to record once the piece is on it, where that is a new one.
    new_base: Option<String>,
    /// Where the base was brought up to in moving it, where it was moved.
    moved_to: Option<String>,
}

impl Brought {
    /// How a sentence says where the base's commits came from, or nothing.
    fn said_from(&self) -> String {
        match (&self.moved_to, self.onto.strip_prefix("refs/remotes/")) {
            (Some(up), _) => format!(" ({} brought up to {up})", self.base),
            (None, Some(up)) => format!(" (as {up} has it)"),
            (None, None) => String::new(),
        }
    }
}

/// The base named, or the one recorded when the piece was cut, fetched and brought up to its
/// remote where it may be. Nothing of the folder's own has moved yet, but onto the forge's commit
/// of its own approved push ([`heldpush::followed`]).
fn brought_up(
    piece: &Piece,
    here: &Here,
    base: Option<&str>,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<Brought, String> {
    let base = match base {
        Some(base) => base.to_owned(),
        None => worktree::recorded_base(&here.clone, &here.branch).ok_or_else(|| {
            format!(
                "purlis has no record of the branch {} was cut from: name it, `purlis worktree \
                 update --base <branch>`",
                here.branch
            )
        })?,
    };
    name::branch_name_ok(&base).map_err(|e| e.to_string())?;
    if base == here.branch {
        return Err(format!(
            "{base} is the folder's own branch: name the branch it is to be brought up to"
        ));
    }
    let named = named_or_fetched(piece, here, &base, reach)?;
    if named.branch == here.branch {
        return Err(format!(
            "{base} follows the folder's own branch: name the branch it is to be brought up to"
        ));
    }
    let remote = named_on_remote(&here.clone, &named);
    // The remote and the branches of it fetched: the base's, and the folder's own where it goes
    // to the same remote, whose lease reads it.
    let fetched = remote.map(|(remote, base_there)| {
        let own = (remote_of(&here.clone, &here.branch).as_deref() == Some(remote.as_str()))
            .then(|| on_remote(&here.clone, &here.branch, &remote));
        let mut branches = vec![base_there];
        branches.extend(own);
        (remote, branches)
    });
    if let Some((remote, branches)) = &fetched {
        let branches: Vec<&str> = branches.iter().map(String::as_str).collect();
        crate::repocmd::sync::fetch_branches(
            piece.root,
            &here.clone,
            remote,
            &branches,
            reach.hosts,
        )
        .map_err(|why| format!("{why}. Nothing was moved"))?;
    }
    let fresh = worktree::fresh::bring_up_named(&here.clone, &named).map_err(|e| e.to_string())?;
    for note in fresh.notes {
        say(Say::Warn(note.into()));
    }
    // The base, or its remote-tracking branch where the base is behind it and checked out.
    let onto = fresh
        .instead
        .clone()
        .unwrap_or_else(|| name::as_ref(&named.branch));
    // A clone cut to its tips holds where the folder and its base part (#10067).
    if let Some((remote, branches)) = &fetched {
        let branches: Vec<&str> = branches.iter().map(String::as_str).collect();
        crate::repocmd::sync::joined(
            piece.root,
            &here.clone,
            &here.folder,
            remote,
            &branches,
            ("HEAD", &onto),
            reach.hosts,
        )
        .map_err(|why| format!("{why}. Nothing was moved"))?;
    }
    // **A chat's update never takes its branch's own remote copy** (#8356), by any base: a name
    // a chat cut before someone else pushed it would otherwise land the folder on their very
    // commits, and the folder would pass for that pull request's holder.
    if reach.for_a_chat
        && let Some(copy) = own_copy_carried(here, &onto)?
    {
        return Err(format!(
            "{base} carries {copy}, commits of this folder's own branch name that the folder \
             does not have, so purlis will not move it onto them for a chat. Nothing was moved. \
             To work on {copy}, cut a folder of a new branch from it"
        ));
    }
    // The forge's own commit of a push of this folder's that was held and approved (#10487): what
    // comes in goes on top of it. Last, so every refusal above that says nothing moved is true.
    if let Some(remote) = remote_of(&here.clone, &here.branch) {
        heldpush::followed(here, &remote, say)?;
    }
    let recorded = worktree::recorded_base(&here.clone, &here.branch);
    // A base named in place of the recorded one is recorded once the piece is on it.
    let new_base =
        (recorded.as_deref() != Some(named.branch.as_str())).then(|| named.branch.clone());
    Ok(Brought {
        base: named.branch,
        onto,
        recorded,
        new_base,
        moved_to: fresh.moved_to,
    })
}

fn start(
    piece: &Piece,
    here: &Here,
    base: Option<&str>,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    unstopped_and_clean(here)?;
    let brought = brought_up(piece, here, base, reach, say)?;
    // A chat's branch already on its remote is never rebased (#8369): a rebase would rewrite
    // commits a pull request holds, and no chat may force over them. The base is merged in
    // instead, so a plain push follows. The person's own terminal rebases, and its push goes
    // over the copy the update saw (#3895).
    let published = if reach.for_a_chat {
        published_past(here, &brought.onto)?
    } else {
        None
    };
    if let Some(published) = published {
        say(Say::Info(
            format!(
                "{} has {} on {published}, so {} is merged in rather than rebased onto: no \
                 commit that is already pushed is rewritten, and a plain push follows",
                here.label, here.branch, brought.base
            )
            .into(),
        ));
        return merge::merged(piece, here, &brought, false, reach, say);
    }
    // Nor is one whose push waits on the person (#10487): it is published as it was asked.
    if reach.for_a_chat && heldpush::waiting(here, &brought.onto)? {
        say(Say::Info(
            format!(
                "a push of {} waits on the person, so {} is merged in rather than rebased onto: \
                 once they approve it, the branch goes on from it",
                here.label, brought.base
            )
            .into(),
        ));
        return merge::merged(piece, here, &brought, false, reach, say);
    }
    let own = Own {
        recorded: brought.recorded.as_deref(),
        new_base: brought.new_base.clone(),
    };
    let label = &here.label;
    let base = &brought.base;
    match rebased(
        piece.root,
        here,
        &brought.onto,
        Leased::Piece,
        own,
        reach,
        say,
    )? {
        Moved::Already => {
            if let Some(base) = &brought.new_base {
                rerecord(here, &here.branch, base, say);
            }
            say(Say::Done(format!("{label} is already on {base}").into()));
        }
        Moved::Stopped(code) => return Ok(code),
        Moved::Forward | Moved::Rebased => {
            let moved = brought.said_from();
            say(Say::Done(
                format!("{label} is rebased onto {base}{moved}").into(),
            ));
        }
    }
    Ok(0)
}

/// **The remote copy of `here`'s branch (`<remote>/<branch>`) that `onto` carries and the
/// folder does not have** (#8356): its tip is in `onto` and not in the folder's `HEAD`. `None`
/// where no remote has the branch, or the folder has every copy it has. Why not, where the
/// remotes or the two commits cannot be read: the update is then refused.
fn own_copy_carried(here: &Here, onto: &str) -> Result<Option<String>, String> {
    let unread = |what: &str| {
        format!(
            "purlis could not read {what}, so it cannot tell whether the base carries commits \
             of {}'s own remote copy. Nothing was moved",
            here.branch
        )
    };
    let listed = git::run(&here.clone, &["remote"], git::READ).map_err(|e| e.to_string())?;
    if !listed.ok() {
        return Err(unread("the clone's remotes"));
    }
    let head = commit_of(&here.folder, "HEAD").ok_or_else(|| unread("the folder's HEAD"))?;
    let onto = commit_of(&here.folder, onto).ok_or_else(|| unread("the base's commit"))?;
    for remote in listed.out.lines().map(str::trim).filter(|r| !r.is_empty()) {
        let tracking = format!("refs/remotes/{remote}/{}", here.branch);
        let Some(copy) = commit_of(&here.folder, &tracking) else {
            continue;
        };
        if !is_ancestor(&here.folder, &copy, &head)? && is_ancestor(&here.folder, &copy, &onto)? {
            // The remote's name is the clone's config's, which a chat may write.
            return Ok(Some(crate::shown::short(&format!(
                "{remote}/{}",
                here.branch
            ))));
        }
    }
    Ok(None)
}

/// **Where `here`'s branch is on its remote with a commit `onto` does not have** (#8369): the
/// remote-tracking branch, as `<remote>/<branch>`, whose commits a rebase onto `onto` would
/// rewrite. `None` where the branch has no remote copy, or every commit of it is in `onto`
/// already, so a rebase rewrites nothing that was pushed.
fn published_past(here: &Here, onto: &str) -> Result<Option<String>, String> {
    let Some(remote) = remote_of(&here.clone, &here.branch) else {
        return Ok(None);
    };
    let tracking = format!("refs/remotes/{remote}/{}", here.branch);
    let (Some(published), Some(onto)) = (
        commit_of(&here.folder, &tracking),
        commit_of(&here.folder, onto),
    ) else {
        return Ok(None);
    };
    if is_ancestor(&here.folder, &published, &onto)? {
        return Ok(None);
    }
    Ok(Some(format!("{remote}/{}", here.branch)))
}

/// `purlis worktree update` standing in a workspace's clone (#3831): fetch the remote its
/// branch follows, and fast-forward the branch to it, or rebase the branch's own commits onto
/// it. Never with `--base`: a clone is brought up to its own branch's remote.
fn start_clone(
    at: &CloneAt,
    here: &Here,
    base: Option<&str>,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    let label = &here.label;
    if base.is_some() {
        return Err(format!(
            "{label} is a clone, brought up to the remote branch its own branch follows: \
             `--base` is for a branch folder. Nothing was moved"
        ));
    }
    unstopped_and_clean(here)?;
    let branch = &here.branch;
    let none = format!("{label} has no remote to update {branch} from");
    let remote = remote_or_why(&here.clone, at.repo, branch, none)?;
    let there = on_remote(&here.clone, branch, &remote);
    crate::repocmd::sync::fetch_branches(at.root, &here.clone, &remote, &[&there], reach.hosts)
        .map_err(|why| format!("{why}. Nothing was moved"))?;
    let up = upstream_of(&here.clone, branch, &remote);
    if commit_of(&here.folder, &up).is_none() {
        return Err(format!(
            "{remote} has no branch {branch} that {label} follows, so nothing was moved"
        ));
    }
    // A clone cut to its tips holds where its branch and the remote's part (#10067).
    crate::repocmd::sync::joined(
        at.root,
        &here.clone,
        &here.folder,
        &remote,
        &[&there],
        ("HEAD", &up),
        reach.hosts,
    )
    .map_err(|why| format!("{why}. Nothing was moved"))?;
    let shown = up.strip_prefix("refs/remotes/").unwrap_or(&up).to_owned();
    match rebased(
        at.root,
        here,
        &up,
        Leased::Clone,
        Own::default(),
        reach,
        say,
    )? {
        Moved::Already => say(Say::Done(
            format!("{label} is already up to date with {shown}").into(),
        )),
        Moved::Stopped(code) => return Ok(code),
        Moved::Forward => say(Say::Done(
            format!("{label}: {branch} fast-forwarded to {shown}").into(),
        )),
        Moved::Rebased => say(Say::Done(
            format!("{label}: {branch} rebased onto {shown}").into(),
        )),
    }
    Ok(0)
}

/// The remote-tracking branch `branch` of `clone` follows: its upstream as the clone's own
/// config names it, else `<remote>/<branch>`.
fn upstream_of(clone: &Path, branch: &str, remote: &str) -> String {
    let local = name::as_ref(branch);
    let said = git::run(
        clone,
        &["for-each-ref", "--format=%(upstream)", &local],
        git::READ,
    );
    match said {
        Ok(run) if run.ok() && run.line().trim().starts_with("refs/remotes/") => {
            run.line().trim().to_owned()
        }
        _ => format!("refs/remotes/{remote}/{branch}"),
    }
}

/// **What `base` names in the folder's clone** ([`worktree::fresh::named`]), and where a clone cut
/// to its tips has no branch of that name (#10022, #10067), the remote's branch it reads as
/// ([`base_on_remote`]: `main` and `origin/main` alike, #10313), fetched into its remote-tracking
/// branch and named as it (`origin/main`, #8365).
fn named_or_fetched(
    piece: &Piece,
    here: &Here,
    base: &str,
    reach: &Reach,
) -> Result<worktree::fresh::Named, String> {
    let refused = match worktree::fresh::named(&here.clone, base) {
        Ok(named) => return Ok(named),
        Err(refused) => refused.to_string(),
    };
    if !crate::repocmd::sync::shallow(&here.clone) {
        return Err(refused);
    }
    let Some((remote, branch)) = base_on_remote(&here.clone, base) else {
        return Err(refused);
    };
    crate::repocmd::sync::fetch_branches(piece.root, &here.clone, &remote, &[&branch], reach.hosts)
        .map_err(|why| format!("{why}. Nothing was moved"))?;
    worktree::fresh::named(&here.clone, &format!("{remote}/{branch}")).map_err(|_| refused)
}

/// **The remote and the name there of the branch a base read as `named` follows** (#10067): the
/// remote-tracking branch's where it named one, else the remote of the clone's branch and the
/// name of its upstream there. `None` where the branch goes to no remote.
fn named_on_remote(clone: &Path, named: &worktree::fresh::Named) -> Option<(String, String)> {
    match &named.tracking {
        Some((remote, tracking)) => {
            let prefix = format!("refs/remotes/{remote}/");
            let branch = tracking.strip_prefix(&prefix).unwrap_or(&named.branch);
            Some((remote.clone(), branch.to_owned()))
        }
        None => remote_of(clone, &named.branch).map(|remote| {
            let branch = on_remote(clone, &named.branch, &remote);
            (remote, branch)
        }),
    }
}

/// **The remote and the name there of the branch base `base` of the clone at `clone` reads**
/// (#10108), as [`named_on_remote`] reads it, and where a clone cut to its tips has no such
/// branch yet (#10022): `<remote>/<branch>` as the remote's branch, else `base` as a branch of
/// the remote it would follow, as [`named_or_fetched`] fetches it.
pub(crate) fn base_on_remote(clone: &Path, base: &str) -> Option<(String, String)> {
    if let Ok(named) = worktree::fresh::named(clone, base) {
        return named_on_remote(clone, &named);
    }
    let listed = git::run(clone, &["remote"], git::READ)
        .ok()
        .filter(git::Run::ok)?;
    let remotes: Vec<&str> = listed.out.lines().map(str::trim).collect();
    if let Some((remote, branch)) = worktree::fresh::split_remote(base, &remotes) {
        return Some((remote.to_owned(), branch.to_owned()));
    }
    remote_of(clone, base).map(|remote| (remote, base.to_owned()))
}

/// The name on `remote` of the branch that `branch` of `clone` follows (#10067): its upstream's,
/// where that is a remote-tracking branch of `remote`, else its own.
fn on_remote(clone: &Path, branch: &str, remote: &str) -> String {
    let up = upstream_of(clone, branch, remote);
    up.strip_prefix(&format!("refs/remotes/{remote}/"))
        .unwrap_or(branch)
        .to_owned()
}

/// Refused where git has an operation stopped in the folder, or where it holds uncommitted
/// changes: an update never moves the person's or the chat's own work out of the way.
fn unstopped_and_clean(here: &Here) -> Result<(), String> {
    let label = &here.label;
    if let Some(stopped) = gitstate::stopped(&here.folder) {
        return Err(match stopped.operation {
            Some(what @ (Operation::Merge | Operation::Rebase)) => format!(
                "a {} is stopped in {label}: `purlis worktree update --continue` once its \
                 files are resolved, or `purlis worktree update --abort`",
                what.word()
            ),
            // Nothing an update starts, so its `--continue` and `--abort` would refuse it.
            _ => format!("nothing was moved in {label}: {}", stopped.why()),
        });
    }
    let changed = ran(
        &here.folder,
        &["status", "--porcelain", "--untracked-files=no"],
    )?;
    if !changed.is_empty() {
        return Err(format!(
            "{label} has uncommitted changes, so nothing was moved: commit them (`purlis \
             worktree commit` in a branch folder, `git commit` in a clone), then update"
        ));
    }
    Ok(())
}

/// How an update's move ended.
enum Moved {
    /// The folder already had every commit of what it is brought up to.
    Already,
    /// The branch was a fast-forward away, and was moved there.
    Forward,
    /// The branch's own commits were replayed on top.
    Rebased,
    /// git stopped, and said why: the status to exit with.
    Stopped(u8),
}

/// Whether an update notes a lease for the branch it rewrites (#3895).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leased {
    /// A branch folder's branch, which `purlis worktree push` publishes: the update notes what
    /// the branch's remote had, so the push can go over exactly that.
    Piece,
    /// A clone's own branch, which purlis never pushes.
    Clone,
}

/// Which of a branch folder's commits are its own (#3836): the base it was recorded as cut
/// from, and the base to record for it once rebased, where that is a new one. A clone's is
/// neither, and its branch's commits after `onto` are its own.
#[derive(Default)]
struct Own<'a> {
    recorded: Option<&'a str>,
    new_base: Option<String>,
}

/// The folder's branch rebased onto `onto`: judged first for a sandboxed chat, refused where
/// it would overwrite a file on disk that the current commit does not track, and run on the
/// ids read once, whatever a ref names by the time git runs. Only its own commits move.
fn rebased(
    root: &Path,
    here: &Here,
    onto: &str,
    leased: Leased,
    own: Own<'_>,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<Moved, String> {
    let label = &here.label;
    // Each read once as a commit id, and git run on the ids: what is judged is what moves,
    // whatever a ref names by the time git runs.
    let onto_id = commit_of(&here.folder, onto)
        .ok_or_else(|| format!("{onto} names no commit here, so nothing was moved"))?;
    let head_id = commit_of(&here.folder, "HEAD")
        .ok_or_else(|| format!("{label} has no commit, so nothing was moved"))?;
    let from_id = own_commits_after(&here.folder, own.recorded, &onto_id, &head_id)?;
    if from_id == onto_id && is_ancestor(&here.folder, &onto_id, &head_id)? {
        return Ok(Moved::Already);
    }
    let forward = is_ancestor(&here.folder, &head_id, &onto_id)?;
    if let Some(chat_dir) = reach.sandboxed_at {
        let root = root.to_string_lossy();
        let place = crate::cloneupdate::Place {
            root: &root,
            chat_dir: Some(chat_dir),
            alone: true,
            // The app runs exactly this rebase, with nothing beside it.
            sparse: true,
        };
        let folder = here.folder.to_string_lossy();
        // Judged for the two ids the rebase is handed, never for what HEAD names by then.
        if let Some(why) = crate::cloneupdate::judged_rebase_from(
            &folder,
            &onto_id,
            &from_id,
            &head_id,
            &place,
            &crate::cloneupdate::Asked,
        ) {
            return Err(why);
        }
    }
    untracked_kept(here, &head_id, &onto_id)?;
    // The commits judged are those of the head read above: a branch moved since is not
    // rebased.
    if commit_of(&here.folder, "HEAD").as_deref() != Some(head_id.as_str()) {
        return Err(MOVED.to_owned());
    }
    let lease = match leased {
        Leased::Piece => lease_seen(here, &head_id, say)?,
        Leased::Clone => None,
    };
    let record = Record {
        branch: here.branch.clone(),
        head: head_id.clone(),
        lease,
    };
    record.write(here)?;
    // The range the rebase replays, noted: its plan is derived from this, never taken back from
    // the plan's file (#7594).
    note(
        &here.root,
        &here.notes,
        RANGE,
        &format!("{from_id}\n{onto_id}\n"),
    )
    .map_err(|why| format!("purlis could not note the range it rebases: {why}"))?;
    NewBase::write(here, own.new_base.as_deref())?;
    let mut args: Vec<&str> = REBASE.to_vec();
    args.extend([
        "rebase",
        "--no-autostash",
        "--onto",
        &onto_id,
        &from_id,
        &head_id,
    ]);
    // A clone, for a sandboxed chat: the app runs no rebase there. The chat's own git runs it,
    // in its sandbox, and the app then only moves the branch from the commit recorded
    // ([`settled_by_the_chat`]).
    if here.chat_resumes {
        return Ok(Moved::Stopped(named_for_the_chat(here, &args, say)));
    }
    // Untimed: a rebase checks trees out, and one killed halfway is left half done.
    let went = git::run_untimed(&here.folder, &args).map_err(|e| e.to_string())?;
    if !went.ok() {
        return Ok(Moved::Stopped(stopped_said(here, &went.err, say)));
    }
    finish(here, &record, Some(&onto_id), say)?;
    NewBase::recorded(here, &record.branch, say);
    Ok(if forward {
        Moved::Forward
    } else {
        Moved::Rebased
    })
}

/// `base` recorded as the branch the folder's branch was cut from, now that it is on it
/// (#3836); said where git did not write it, since the branch is moved either way.
fn rerecord(here: &Here, branch: &str, base: &str, say: &mut dyn FnMut(Say)) {
    if let Err(why) = worktree::record_base(&here.clone, branch, base) {
        say(Say::Warn(
            format!(
                "{branch} is on {base}, and purlis could not record that as its base ({why}): its \
                 Changes and merge still count from the base recorded before"
            )
            .into(),
        ));
    }
}

/// The commit after which the piece's own commits start, as a rebase's upstream (#3836):
/// where `head` left the base it was recorded as cut from, where that is not already in
/// `onto`; otherwise `onto` itself, as a plain rebase onto it. A piece cut from a base whose
/// commits `onto` does not have (a clone's branch that moved apart from its remote, or another
/// branch) carries only the commits after it, as `git rebase --onto <onto> <old base>` would.
///
/// The base is read both as the clone's branch and as the remote-tracking branch it follows,
/// and the later of the two places `head` left them is the cut (#7875): a piece cut from
/// `origin/main` is recorded as cut from `main`, which is often behind it, and taking the cut
/// from `main` alone would count the commits between the two as the piece's own and replay
/// them onto the new base.
fn own_commits_after(
    folder: &Path,
    recorded: Option<&str>,
    onto_id: &str,
    head_id: &str,
) -> Result<String, String> {
    let Some(base) = recorded else {
        return Ok(onto_id.to_owned());
    };
    let followed = worktree::fresh::followed(folder, base).map_err(|e| e.to_string())?;
    let mut cut: Option<String> = None;
    // A remote-tracking branch recorded as itself (`origin/x`, #8365) is its own ref.
    let as_itself = Some(format!("refs/remotes/{base}"));
    for old in [Some(name::as_ref(base)), followed, as_itself]
        .iter()
        .flatten()
        .filter_map(|at| commit_of(folder, at))
    {
        let fork = git::run(folder, &["merge-base", &old, head_id], git::READ)
            .map_err(|e| e.to_string())?;
        let fork = fork.line().trim();
        if fork.is_empty() || !full_id(fork) {
            continue;
        }
        cut = match cut {
            Some(earlier) if !is_ancestor(folder, &earlier, fork)? => Some(earlier),
            _ => Some(fork.to_owned()),
        };
    }
    let Some(cut) = cut else {
        return Ok(onto_id.to_owned());
    };
    Ok(if is_ancestor(folder, &cut, onto_id)? {
        onto_id.to_owned()
    } else {
        cut
    })
}

/// Whether `old` is an ancestor of `new`, both commit ids, in `dir`.
fn is_ancestor(dir: &Path, old: &str, new: &str) -> Result<bool, String> {
    let there = git::run(dir, &["merge-base", "--is-ancestor", old, new], git::READ)
        .map_err(|e| e.to_string())?;
    Ok(there.ok())
}

/// The most paths a refusal names.
const NAMED_AT_MOST: usize = 5;

/// Refused where the move would write a path that is on disk and that the current commit does
/// not track: an ignored file (a `.env`, a local config), which git overwrites without a word,
/// or an untracked one, which git stops on halfway (#3831). Either is someone's work.
fn untracked_kept(here: &Here, head_id: &str, onto_id: &str) -> Result<(), String> {
    let added = git::run(
        &here.folder,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
            head_id,
            onto_id,
        ],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !added.ok() {
        return Err(format!(
            "git could not say what the update writes: {}. Nothing was moved",
            first_line(&added.err)
        ));
    }
    let held: Vec<&str> = added
        .out
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| here.folder.join(path).symlink_metadata().is_ok())
        .collect();
    if held.is_empty() {
        return Ok(());
    }
    let mut named = held
        .iter()
        .take(NAMED_AT_MOST)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if held.len() > NAMED_AT_MOST {
        named.push_str(&format!(" and {} more", held.len() - NAMED_AT_MOST));
    }
    Err(format!(
        "the update would overwrite {named} in {}, which {} on disk and not committed. \
         Nothing was moved: move or commit them, then update",
        here.label,
        if held.len() == 1 { "is" } else { "are" }
    ))
}

/// A line of a file that git left a conflict in, as git writes the first marker.
const MARKER: &[u8] = b"<<<<<<< ";

/// `--continue`: the stopped rebase or merge goes on with its whole resolution staged
/// ([`stage_the_resolution`]), and the files git does not track, left out, are named (#8364).
fn go_on(here: &Here, message: Option<&str>, say: &mut dyn FnMut(Say)) -> Result<u8, String> {
    let went = going_on(here, message, say)?;
    if went == 0 {
        untracked_named(here, say);
    }
    Ok(went)
}

fn going_on(here: &Here, message: Option<&str>, say: &mut dyn FnMut(Say)) -> Result<u8, String> {
    let label = &here.label;
    if merge::is_stopped(here) {
        return merge::go_on(here, message, say);
    }
    let stopped = gitstate::stopped(&here.folder);
    if stopped.as_ref().and_then(|stopped| stopped.operation) != Some(Operation::Rebase) {
        let neither = neither_stopped(here, stopped.as_ref());
        return Err(if stopped.is_some() {
            neither
        } else {
            format!("{neither}. `purlis worktree update` starts an update")
        });
    }
    let record = Record::of_the_stopped_rebase(here).ok_or_else(|| {
        format!(
            "the rebase stopped in {label} is not one purlis started: finish it from \
             your own terminal"
        )
    })?;
    if message.is_some() {
        return Err(format!(
            "a rebase is stopped in {label}, and a rebase keeps each commit's own message: a \
             message is for a stopped merge. Run `purlis worktree update --continue` without one"
        ));
    }
    before_git(here, &record, Resume::GoOn)?;
    stage_the_resolution(here)?;
    // What the rebase replays onto, read before git finishes it and takes its notes away: the
    // commits after it are the ones it made, and the ones the app signs (#5480).
    let onto = Range::read(&here.notes).map(|range| range.onto);
    let mut args: Vec<&str> = REBASE.to_vec();
    args.extend(["rebase", "--continue"]);
    // The whole set again, as late as it can be, with nothing between it and git: what git reads
    // is what purlis left (#7553, #7594). A chat that writes it after this look is the window
    // left.
    before_git(here, &record, Resume::GoOn)?;
    let went = git::run_untimed(&here.folder, &args).map_err(|e| e.to_string())?;
    if !went.ok() && went.err.contains("no rebase in progress") {
        return Err(format!(
            "no rebase is stopped in {label}: `purlis worktree update` starts one"
        ));
    }
    if !went.ok() {
        return Ok(stopped_said(here, &went.err, say));
    }
    finish(here, &record, onto.as_deref(), say)?;
    // From the record: a rebase that stopped had the folder on no branch when `here` was read.
    NewBase::recorded(here, &record.branch, say);
    say(Say::Done(format!("{label} is rebased").into()));
    Ok(0)
}

/// **The whole resolution of a stopped rebase or merge staged** (#8364): the files git named as
/// conflicted, once resolved, then every other tracked change in the folder, which a chat makes
/// to adapt what the merge broke. Each is looked at and staged as [`stage_resolved`] does. Files
/// git does not track are left out.
///
/// Where git cannot list the conflicted files, nothing is staged: read as none, they would be
/// staged as "other" files, and a refusal would put their stages back beside the entry staged.
fn stage_the_resolution(here: &Here) -> Result<(), String> {
    let conflicted = gitstate::unmerged_read(&here.folder).map_err(|said| {
        format!(
            "git could not list the conflicted files in {}, so nothing was staged or \
             committed: {}",
            here.label,
            first_line(&said)
        )
    })?;
    if !conflicted.is_empty() {
        stage_resolved(here, &conflicted, ondisk::PutBack::Conflicted(&conflicted))?;
    }
    let others = tracked_changes(here)?;
    if !others.is_empty() {
        // Put back, where refused, as the index has them now, never as `HEAD` has them: a file
        // the base added is not in `HEAD`, and taken out it would leave the merge (#8364).
        let before = ondisk::index_rows(&here.folder, &others).map_err(|said| {
            format!(
                "git could not read the index of {}, so nothing more was staged or committed: \
                 {}",
                here.label,
                first_line(&said)
            )
        })?;
        stage_resolved(here, &others, ondisk::PutBack::AsBefore(&before))?;
    }
    Ok(())
}

/// The tracked files whose copy in the folder is not what is staged: changed or deleted.
/// Submodules are left as they are. The index's times are brought up to date first, so a file
/// only touched is not one.
fn tracked_changes(here: &Here) -> Result<Vec<String>, String> {
    // Where it cannot be, more files are listed, and each is looked at as any other.
    let _ = ondisk::refresh(&here.folder, false);
    names_git_lists(
        here,
        &["diff-files", "--name-only", "-z", "--ignore-submodules"],
    )
}

/// The files in the folder git does not track and does not ignore.
fn untracked(here: &Here) -> Result<Vec<String>, String> {
    names_git_lists(here, &["ls-files", "--others", "--exclude-standard", "-z"])
}

/// The paths `args` lists, NUL-separated, in the folder.
fn names_git_lists(here: &Here, args: &[&str]) -> Result<Vec<String>, String> {
    let listed = git::run(&here.folder, args, git::READ).map_err(|e| e.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git could not list the changes in {}, so nothing was committed: {}",
            here.label,
            first_line(&listed.err).trim_end_matches('.')
        ));
    }
    Ok(listed
        .out
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// What a `--continue` that went through says of the files git does not track: left out of
/// what it committed, by name (#8364).
fn untracked_named(here: &Here, say: &mut dyn FnMut(Say)) {
    let Ok(left) = untracked(here) else {
        return;
    };
    if left.is_empty() {
        return;
    }
    let mut named = left
        .iter()
        .take(UNTRACKED_NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if left.len() > UNTRACKED_NAMED {
        named.push_str(&format!(" and {} more", left.len() - UNTRACKED_NAMED));
    }
    say(Say::Info(
        format!(
            "left out, as git does not track {}: {named}. `purlis worktree commit <path>` commits \
             one",
            if left.len() == 1 { "it" } else { "them" },
        )
        .into(),
    ));
}

/// How many files git does not track a `--continue` names before it counts the rest.
const UNTRACKED_NAMED: usize = 10;

/// The files `files` staged once each is resolved, as a save stages a file, or why not: those
/// refused are put back as `put_back` says, the conflicted ones in conflict.
fn stage_resolved(
    here: &Here,
    files: &[String],
    put_back: ondisk::PutBack<'_>,
) -> Result<(), String> {
    // Each resolved file is staged as the bytes looked at for a marker, read through its
    // one open descriptor, so nothing is read again by its name.
    // As a save: a resolved file with a second name is refused through its descriptor, so
    // its bytes never reach the clone's object store (`planegit::ondisk`).
    let rows = resolved(&here.folder, files)?;
    let held = ondisk::stage_rows(&here.folder, rows).map_err(|said| {
        format!(
            "git did not stage the resolved files: {}",
            first_line(&said)
        )
    })?;
    if let Some(refusal) = ondisk::refused_unstaged(&held, put_back) {
        return Err(not_the_file(&refusal));
    }
    // Staged: where the index cannot be refreshed, whether each is the file on disk cannot
    // be asked, and every one is put back as `put_back` says.
    if let Err(said) = ondisk::refresh(&here.folder, false)
        && let Some(refusal) = ondisk::refused_into(&here.folder, &Err(said), put_back)
    {
        return Err(not_the_file(&refusal));
    }
    // And once staged: a resolved file that is not the file on disk now, with one name, is
    // marked as conflicted again, and its blob taken out of the object store where nothing
    // else reaches it. Only the files staged here are asked about: the rest of the index
    // is the paused commit as git left it.
    let ours: std::collections::HashSet<&str> = files.iter().map(String::as_str).collect();
    let found = ondisk::not_as_staged(&here.folder).map(|held| {
        held.into_iter()
            .filter(|one| ours.contains(one.path.as_str()))
            .collect()
    });
    if let Some(refusal) = ondisk::refused_into(&here.folder, &found, put_back) {
        return Err(not_the_file(&refusal));
    }
    Ok(())
}

/// What `--continue` refused by `planegit::ondisk` says: a resolved file is not the one file
/// on disk.
fn not_the_file(refusal: &ondisk::Refusal) -> String {
    format!(
        "a resolved file is not the one file on disk: {} Resolve it again as one file, then \
         `purlis worktree update --continue`",
        refusal.sentence()
    )
}

/// What a branch moved while purlis judged or rebased it is told.
const MOVED: &str = "the folder's branch moved while purlis worked on it, so it was left where \
     it is. Run the update again";

/// What an update purlis started records under the project's state ([`Here::notes`]): the
/// branch it rebases, the commit that branch was at when it was judged, and what the branch's
/// remote had then, where the update may push over it.
struct Record {
    branch: String,
    head: String,
    lease: Option<Lease>,
}

/// What the branch's remote had when an update rewrote the branch (#3895): the remote, and
/// the commit its copy of the branch was at. Noted only where the folder had every commit of
/// that copy, so a push over it drops nothing but what the update itself rewrote.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Lease {
    remote: String,
    at: String,
}

/// Where the folders of [`notes_of`] are, under the project's state.
const NOTES: &str = "app/worktree-updates";

/// The file [`Record`] is kept in while an update is under way.
const UNDER_WAY: &str = "purlis-update";

/// The file that names, while an update is under way, the base to record for the folder's
/// branch once it is rebased, where that is a new one (#3836): kept apart from [`Record`],
/// whose lines are the lease's too.
const NEW_BASE: &str = "purlis-update-base";

/// The base an update records for the folder's branch once it is on it (#3836).
struct NewBase;

impl NewBase {
    fn write(here: &Here, base: Option<&str>) -> Result<(), String> {
        match base {
            Some(base) => note(&here.root, &here.notes, NEW_BASE, &format!("{base}\n"))
                .map_err(|why| format!("purlis could not note the base it moves onto: {why}")),
            None => {
                let _ = std::fs::remove_file(here.notes.join(NEW_BASE));
                Ok(())
            }
        }
    }

    /// The noted base recorded, now that the rebase is done, and the note removed.
    fn recorded(here: &Here, branch: &str, say: &mut dyn FnMut(Say)) {
        let path = here.notes.join(NEW_BASE);
        let noted = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_file(&path);
        if let Some(base) = noted
            .as_deref()
            .map(str::trim)
            .filter(|base| name::branch_name_ok(base).is_ok())
        {
            rerecord(here, branch, base, say);
        }
    }
}

/// The file that says which commit purlis's last update left the branch at, and what the
/// branch's remote had then: what a push over the remote's copy is leased to (#3895).
const UPDATED: &str = "purlis-updated";

impl Record {
    /// The record's lines: the branch and the commit, then the remote and its commit where the
    /// update noted a lease.
    fn text(branch: &str, head: &str, lease: Option<&Lease>) -> String {
        match lease {
            Some(Lease { remote, at }) => format!("{branch}\n{head}\n{remote}\n{at}\n"),
            None => format!("{branch}\n{head}\n"),
        }
    }

    fn write(&self, here: &Here) -> Result<(), String> {
        note(
            &here.root,
            &here.notes,
            UNDER_WAY,
            &Self::text(&self.branch, &self.head, self.lease.as_ref()),
        )
        .map_err(|why| format!("purlis could not note the update it starts: {why}"))
    }

    /// The record purlis's last update left in `notes` ([`UPDATED`]): the branch, the commit
    /// the update left it at, and the lease it noted. `None` where there is none, or it is not
    /// one this purlis wrote (an earlier one wrote the commit alone).
    fn updated(notes: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(notes.join(UPDATED)).ok()?)
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let (branch, head) = (lines.next()?.to_owned(), lines.next()?.to_owned());
        if name::branch_name_ok(&branch).is_err() || !full_id(&head) {
            return None;
        }
        let lease = match (lines.next(), lines.next()) {
            (None, None) => None,
            (Some(remote), Some(at)) if remote_name_ok(remote) && full_id(at) => Some(Lease {
                remote: remote.to_owned(),
                at: at.to_owned(),
            }),
            _ => return None,
        };
        Some(Self {
            branch,
            head,
            lease,
        })
    }

    /// The record of the rebase stopped in `here` now, only where that rebase is the one
    /// purlis started (#3831): git's own note of the commit it started from (`orig-head`) is the
    /// commit purlis recorded. A record left from an earlier update never vouches for a rebase
    /// the person started since.
    fn of_the_stopped_rebase(here: &Here) -> Option<Self> {
        let record = Self::read(&here.notes)?;
        let started_from = ["rebase-merge", "rebase-apply"].iter().find_map(|dir| {
            std::fs::read_to_string(here.git_dir.join(dir).join("orig-head"))
                .ok()
                .map(|text| text.trim().to_owned())
        })?;
        (started_from == record.head).then_some(record)
    }

    fn read(notes: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(notes.join(UNDER_WAY)).ok()?)
    }
}

/// What the remote the folder's branch is pushed to has of it now, as the update's fetch left
/// it, where a push may later go over it (#3895): `None` where the remote has no such branch,
/// or where its copy holds commits that `head` does not, unless an earlier update of purlis's,
/// not pushed since, vouched for that very copy and `head` holds what it made. Otherwise that
/// copy is someone's work the rebase never saw, so the update says so and vouches for nothing.
fn lease_seen(here: &Here, head: &str, say: &mut dyn FnMut(Say)) -> Result<Option<Lease>, String> {
    let branch = &here.branch;
    let Some(remote) = remote_of(&here.clone, branch) else {
        return Ok(None);
    };
    let Some(at) = commit_of(&here.clone, &format!("refs/remotes/{remote}/{branch}")) else {
        return Ok(None);
    };
    if !is_ancestor(&here.folder, &at, head)? {
        // A second update before the first was pushed: the remote's copy is still the one the
        // first update saw and vouched for, and the branch still holds what that update made.
        if let Some(Record {
            branch: noted,
            head: made,
            lease: Some(lease),
        }) = Record::updated(&here.notes)
            && noted == *branch
            && lease.remote == remote
            && lease.at == at
            && is_ancestor(&here.folder, &made, head)?
        {
            return Ok(Some(lease));
        }
        say(Say::Warn(
            format!(
                "{remote}'s {branch} has commits that {} did not have, so purlis will not push \
                 over them: bring them in first, from your own terminal",
                here.label
            )
            .into(),
        ));
        return Ok(None);
    }
    Ok(Some(Lease { remote, at }))
}

/// Whether `remote` reads as a remote's name as `git remote add` takes one: not empty, not
/// an option, and no space, control character, `:` or `..`, nor any character a ref may not
/// hold, since git keeps its branches under `refs/remotes/<remote>/`.
fn remote_name_ok(remote: &str) -> bool {
    !remote.is_empty()
        && !remote.starts_with(['-', '.', '/'])
        && !remote.ends_with(['.', '/'])
        && !remote.contains("..")
        && !remote.contains("//")
        && !remote.ends_with(".lock")
        && !remote.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, ':' | '~' | '^' | '?' | '*' | '[' | '\\' | '@')
        })
}

/// Whether `id` is a full commit id as git prints one.
fn full_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The rebase is done, on a detached head: the commits it made after `onto` signed where the
/// app holds a key for a chat ([`signed_since`]), the branch moved to them only from the commit
/// it was judged at, the folder put back on the branch, and the commit noted as the one this
/// update left it at.
fn finish(
    here: &Here,
    record: &Record,
    onto: Option<&str>,
    say: &mut dyn FnMut(Say),
) -> Result<(), String> {
    let _ = std::fs::remove_file(here.notes.join(UNDER_WAY));
    forget_the_range(&here.notes);
    let new = commit_of(&here.folder, "HEAD").ok_or("git did not say where the rebase ended")?;
    let new = match onto {
        Some(onto) => signed_since(&here.folder, new, &[onto], say),
        None => new,
    };
    let local_ref = name::as_ref(&record.branch);
    // The branch's reflog and HEAD's are written by name: never through a link left there.
    crate::worktree::ref_records_refused(&here.git_dir)?;
    let moved = git::run(
        &here.folder,
        &[
            "update-ref",
            "-m",
            "purlis: worktree update",
            &local_ref,
            &new,
            &record.head,
        ],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !moved.ok() {
        return Err(format!(
            "{MOVED}. The rebased commits are at {new}, on no branch, in the folder"
        ));
    }
    let back = git::run(
        &here.folder,
        &["symbolic-ref", "HEAD", &local_ref],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !back.ok() {
        return Err(format!(
            "{} is rebased, and git did not put the folder back on it: {}",
            record.branch,
            first_line(&back.err)
        ));
    }
    note(
        &here.root,
        &here.notes,
        UPDATED,
        &Record::text(&record.branch, &new, record.lease.as_ref()),
    )
    .map_err(|why| format!("purlis could not note the update it made: {why}"))
}

/// **The commits git made for a chat since `before`, signed** (#5480): where the app runs this
/// update for a chat ([`git::isolation`]), each commit `head` reaches and `before` does not is
/// written again with the app's signature ([`crate::commitsign::sign_made`]), and the id that
/// stands for `head` then is answered, for the caller to move the branch to. With no key set up,
/// or where signing fails, `head` as git made it, and said. From a terminal, `head` untouched:
/// the person's own git is in charge there.
pub(crate) fn signed_since(
    folder: &Path,
    head: String,
    before: &[&str],
    say: &mut dyn FnMut(Say),
) -> String {
    let Some(held) = git::isolation() else {
        return head;
    };
    let Some(signer) = held.signer() else {
        let mut args = vec!["rev-list", "--count", head.as_str(), "--not"];
        args.extend(before.iter().copied());
        let made = git::run(folder, &args, git::READ)
            .ok()
            .filter(git::Run::ok)
            .is_some_and(|counted| counted.line().trim() != "0");
        if made {
            say(Say::Warn(UNSIGNED_UPDATE.into()));
        }
        return head;
    };
    match crate::commitsign::sign_made(folder, &head, before, signer) {
        Ok(signed) => signed,
        Err(why) => {
            say(Say::Warn(
                format!(
                    "the commits this update made are not signed: {why}. A repository that \
                     requires signed commits will refuse a pull request with them"
                )
                .into(),
            ));
            head
        }
    }
}

/// What an update that made commits says where no signing key is set up (#5480).
const UNSIGNED_UPDATE: &str = "the commits this update made are not signed: the app has no \
     signing key on this machine yet, so a repository that requires signed commits will refuse a \
     pull request with them. Ask the person to run `purlis signing setup` once in their own \
     terminal; it says each step in plain words, and later updates sign what they make";

/// The files to stage (those git named as conflicted, or the other tracked changes), each as
/// it is staged, or why they may not be staged for
/// a chat: each a name inside the folder reached through no link, not another repository nor
/// the file that declares them, not marked for a content filter the person's own git would
/// run, and with no conflict marker left in it. A file is looked at through its one open
/// descriptor, never through a link, and staged from that same descriptor
/// ([`ondisk::stage_rows`]).
fn resolved(folder: &Path, files: &[String]) -> Result<Vec<ondisk::Row>, String> {
    use std::io::Seek;
    broker::paths_ok(files)?;
    let mut rows = Vec::with_capacity(files.len());
    for file in files {
        broker::through_no_link(folder, file)?;
        let name = file.rsplit('/').next().unwrap_or(file);
        if name.eq_ignore_ascii_case(".gitmodules") {
            return Err(format!(
                "{file} declares submodules, and purlis does not resolve it for a chat: finish \
                 the rebase or merge from your own terminal"
            ));
        }
        let from = match ondisk::opened(folder, file) {
            ondisk::OnDisk::File(opened, runs) => {
                // Read through once for a marker, then from the start again as it is staged:
                // a file written over in between is no longer the file the index was told of,
                // and is put back in conflict below.
                let read = |why: std::io::Error| format!("{file} cannot be read: {why}");
                if holds_marker(&opened).map_err(read)? {
                    return Err(still_marked(file));
                }
                (&opened).seek(std::io::SeekFrom::Start(0)).map_err(read)?;
                ondisk::Source::File {
                    file: opened,
                    runs,
                    checked: None,
                }
            }
            ondisk::OnDisk::SecondName => {
                let held = Ok(vec![ondisk::Held {
                    path: file.clone(),
                    why: ondisk::Why::SecondName,
                }]);
                return Err(ondisk::refused_ahead(&held)
                    .map(|refusal| not_the_file(&refusal))
                    .unwrap_or_default());
            }
            ondisk::OnDisk::Folder { .. } => return Err(a_folder(file)),
            ondisk::OnDisk::Link(target) => ondisk::Source::Link(target),
            ondisk::OnDisk::Gone | ondisk::OnDisk::Beyond => ondisk::Source::Gone,
            // Where a folder cannot be held open, looked at by its name, as `git add` stages it.
            ondisk::OnDisk::ByGit => {
                let at = folder.join(file);
                match std::fs::symlink_metadata(&at) {
                    Ok(meta) if meta.is_dir() => return Err(a_folder(file)),
                    Ok(meta) if meta.is_file() => {
                        let read = |why: std::io::Error| format!("{file} cannot be read: {why}");
                        if holds_marker(&std::fs::File::open(&at).map_err(read)?).map_err(read)? {
                            return Err(still_marked(file));
                        }
                    }
                    _ => {}
                }
                ondisk::Source::ByGit
            }
            ondisk::OnDisk::Odd => {
                return Err(format!(
                    "{file} is neither a file, a link nor a folder, so purlis does not stage it \
                     for a chat: finish the rebase or merge from your own terminal"
                ));
            }
            ondisk::OnDisk::Unread(why) => {
                return Err(format!("{file} cannot be read: {why}"));
            }
        };
        rows.push(ondisk::Row {
            path: file.clone(),
            from,
        });
    }
    let attrs = git::run_with_input(
        folder,
        &["check-attr", "-z", "--stdin", "filter"],
        files.join("\0").into_bytes(),
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if attrs.code != Some(0) {
        return Err("git could not read the attributes of the files to stage".to_owned());
    }
    if let Some((file, filter)) = broker::filter_named(&attrs.out) {
        return Err(format!(
            "{file} is marked for a content filter (`filter={filter}`), which git run for a chat \
             does not apply: finish the rebase or merge from your own terminal"
        ));
    }
    Ok(rows)
}

/// What a resolved file that still holds a conflict marker is refused with.
fn still_marked(file: &str) -> String {
    format!(
        "{file} still holds a conflict marker (`<<<<<<<`): resolve it, then `purlis worktree \
         update --continue`"
    )
}

/// What a conflict git left on a folder is refused with.
fn a_folder(file: &str) -> String {
    format!(
        "{file} is a folder where git left a conflict (another repository, most often): finish \
         the rebase or merge from your own terminal"
    )
}

/// Whether what `file` reads, from where its descriptor stands, holds a conflict marker at the
/// start of a line ([`MARKER`]): read a part at a time, so a large file is never held whole.
fn holds_marker(mut file: &std::fs::File) -> std::io::Result<bool> {
    use std::io::Read;
    let mut wanted = vec![b'\n'];
    wanted.extend_from_slice(MARKER);
    // A line starts the file, so the file is read as if a line ended just before it.
    let mut window = vec![b'\n'];
    let mut part = vec![0; 64 * 1024];
    loop {
        let read = match file.read(&mut part) {
            Ok(0) => return Ok(false),
            Ok(read) => read,
            Err(why) if why.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(why) => return Err(why),
        };
        window.extend_from_slice(&part[..read]);
        if window.windows(wanted.len()).any(|w| w == wanted.as_slice()) {
            return Ok(true);
        }
        // What a marker split across two reads needs of this one.
        let kept = window.len().saturating_sub(wanted.len() - 1);
        window.drain(..kept);
    }
}

fn abort(
    here: &Here,
    sandboxed: Option<(&Path, &Path)>,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    let label = &here.label;
    if merge::is_stopped(here) {
        return merge::abort(here, sandboxed, say);
    }
    let stopped = gitstate::stopped(&here.folder);
    if stopped.as_ref().and_then(|stopped| stopped.operation) != Some(Operation::Rebase) {
        return Err(neither_stopped(here, stopped.as_ref()));
    }
    // Only a rebase purlis started for an update, as `--continue` holds it: one the person
    // started is theirs to finish or abort.
    let Some(record) = Record::of_the_stopped_rebase(here) else {
        return Err(format!(
            "the rebase stopped in {label} is not one purlis started: finish or abort it from \
             your own terminal"
        ));
    };
    let mut args: Vec<&str> = REBASE.to_vec();
    args.extend(["rebase", "--abort"]);
    // Everything git reads for it, checked right before git (#7594).
    before_git(here, &record, Resume::GoBack)?;
    let back = git::run_untimed(&here.folder, &args).map_err(|e| e.to_string())?;
    // git's own answer settles whether one was stopped, whatever the markers said.
    if back.ok() {
        forget_the_range(&here.notes);
        back_on_its_branch(here, &record);
    }
    if !back.ok() && back.err.contains("no rebase in progress") {
        return Err(format!("no rebase is stopped in {label}"));
    }
    if !back.ok() {
        return Err(format!(
            "git did not put {label} back: {}",
            first_line(&back.err)
        ));
    }
    say(Say::Done(
        format!("{label} is back where it was before the update").into(),
    ));
    Ok(0)
}

/// The update's notes taken away, and the folder put back on the branch where that branch is
/// still at the commit the update started from.
fn back_on_its_branch(here: &Here, record: &Record) {
    let _ = std::fs::remove_file(here.notes.join(UNDER_WAY));
    let _ = std::fs::remove_file(here.notes.join(NEW_BASE));
    let local_ref = name::as_ref(&record.branch);
    if commit_of(&here.folder, &local_ref).as_deref() == Some(record.head.as_str()) {
        let _ = git::run(
            &here.folder,
            &["symbolic-ref", "HEAD", &local_ref],
            git::READ,
        );
    }
}

/// What a sandboxed chat runs itself to go on with a rebase stopped in a clone.
const GO_ON_YOURSELF: &str = "run `git -c core.editor=: rebase --continue` in the clone, and once \
     it has finished `purlis worktree update --continue`, which puts the branch on the result";

/// What a sandboxed chat runs itself to go back from a rebase stopped in a clone.
const GO_BACK_YOURSELF: &str = "run `git rebase --abort` in the clone, then `purlis worktree \
     update --abort`, which puts the folder back on its branch";

/// The rebase `args` (git's own, after `git`) named for a sandboxed chat to run in the clone
/// with its own git, and what follows it: the status to exit with, since nothing has moved yet.
fn named_for_the_chat(here: &Here, args: &[&str], say: &mut dyn FnMut(Say)) -> u8 {
    say(Say::Warn(
        format!(
            "{} is not moved yet: run `git {}` in the clone, then `purlis worktree update \
             --continue`, which puts the branch on the result. Should it stop on a conflict, \
             resolve and `git add` the files, then {GO_ON_YOURSELF}; or {GO_BACK_YOURSELF}",
            here.label,
            args.join(" ")
        )
        .into(),
    ));
    1
}

/// Whether the folder is still on `branch`, at `head`: a step named for the chat not yet run.
fn still_on(here: &Here, branch: &str, head: &str) -> bool {
    let on = git::run(&here.folder, &["symbolic-ref", "-q", "HEAD"], git::READ)
        .is_ok_and(|run| run.ok() && run.line().trim() == name::as_ref(branch));
    on && commit_of(&here.folder, "HEAD").as_deref() == Some(head)
}

/// `--continue` or `--abort` in a clone, for a sandboxed chat: it resumes git's rebase with its
/// own git, in its own sandbox, and is told so while one is stopped. Once none is, all that is
/// left is purlis's: the branch moved from the commit recorded, and the folder put back on it.
fn settled_by_the_chat(
    here: &Here,
    step: &UpdateStep,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    let label = &here.label;
    let rebasing = ["rebase-merge", "rebase-apply"]
        .iter()
        .any(|dir| here.git_dir.join(dir).symlink_metadata().is_ok());
    let going_on = matches!(step, UpdateStep::Continue | UpdateStep::ContinueWith { .. });
    // What a clone resumes is a rebase, which keeps each commit's own message: one given here
    // would be dropped without a word.
    if matches!(step, UpdateStep::ContinueWith { .. }) {
        return Err(format!(
            "{label} is a clone, and what its update resumes is a rebase, which keeps each \
             commit's own message: a message is for a stopped merge in a branch folder. Nothing \
             was moved. Run `purlis worktree update --continue` without one"
        ));
    }
    let record = Record::read(&here.notes);
    if rebasing {
        return Err(match (&record, going_on) {
            (Some(_), true) => format!("a rebase is stopped in {label}: {GO_ON_YOURSELF}"),
            (Some(_), false) => format!("a rebase is stopped in {label}: {GO_BACK_YOURSELF}"),
            (None, _) => format!(
                "the rebase stopped in {label} is not one purlis started: finish or abort it \
                 with `git rebase` in the clone"
            ),
        });
    }
    let Some(record) = record else {
        return Err(format!("no rebase is stopped in {label}"));
    };
    if going_on && still_on(here, &record.branch, &record.head) {
        return Err(format!(
            "the rebase purlis named for {label} has not run: run it in the clone, then `purlis \
             worktree update --continue`. `purlis worktree update` names it again"
        ));
    }
    if going_on {
        // The chat's own git replayed these, in its sandbox: the app moves the branch only.
        finish(here, &record, None, say)?;
        NewBase::recorded(here, &record.branch, say);
        say(Say::Done(format!("{label} is rebased").into()));
    } else {
        back_on_its_branch(here, &record);
        say(Say::Done(
            format!("{label} is back where it was before the update").into(),
        ));
    }
    Ok(0)
}

/// Which way a rebase purlis started is being resumed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resume {
    GoOn,
    GoBack,
}

/// The state files of git's rebase that purlis's update never asks for: each makes the resume
/// run or restore something more than the commits it replays, or move another ref.
const NOT_PLANNED: [&str; 5] = [
    "autostash",
    "gpg_sign_opt",
    "strategy_opts",
    "update-refs",
    "amend",
];

/// What the app noted of the commits an update's rebase replays ([`Range`]): the commit the
/// replay starts after, then the one it goes onto, a line each. Written when the update starts
/// ([`rebased`]), taken away when it finishes or is put back.
const RANGE: &str = "purlis-update-range";

/// The note of an earlier version, which kept the rebase's plan itself. Never read; taken away.
const PLAN: &str = "purlis-update-todo";

/// The range an update's rebase replays, from the app's own note: `from..head` is its plan, and
/// `onto` where it lands.
struct Range {
    from: String,
    onto: String,
}

impl Range {
    fn read(notes: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(notes.join(RANGE)).ok()?;
        let mut lines = text.lines();
        let (from, onto) = (lines.next()?.to_owned(), lines.next()?.to_owned());
        (full_id(&from) && full_id(&onto) && lines.next().is_none()).then_some(Self { from, onto })
    }
}

/// The notes of a rebase's range taken away, and the plan an earlier version kept.
fn forget_the_range(notes: &Path) {
    let _ = std::fs::remove_file(notes.join(RANGE));
    let _ = std::fs::remove_file(notes.join(PLAN));
}

/// **Everything git reads from a stopped rebase's record, checked, immediately before the git
/// call that resumes it** (#7594): the record's files and pseudo-refs, `HEAD` as a bare id, and
/// what [`only_what_purlis_planned`] holds the rebase to. Run on `--continue` and `--abort`, right
/// before git, with nothing between. A chat that writes the record after this look is the window
/// left (#7594, H3).
fn before_git(here: &Here, record: &Record, way: Resume) -> Result<(), String> {
    worktree::record::refused(&here.git_dir)?;
    worktree::record::held(&here.root, &here.git_dir, &here.folder, "")?;
    only_what_purlis_planned(here, record, way).map_err(|odd| {
        let (does, then) = match way {
            Resume::GoOn => ("run it", "finish it"),
            Resume::GoBack => ("put it back", "abort it"),
        };
        format!(
            "the rebase stopped in {} holds {odd}, which purlis's update does not plan, so \
             purlis does not {does}: {then} from your own terminal",
            here.label
        )
    })
}

/// `Ok` where the rebase stopped in `here` is one purlis's update could have left, as the app
/// recorded it: by the merge machinery ([`REBASE`] asks for it), on a detached head, from the
/// commit the update recorded (`orig-head`), onto the one it noted (`onto`), with nothing it
/// would restore, sign or move ([`NOT_PLANNED`]) and an `author-script` that is only an author.
/// To go on, with a plan that is exactly the commits the update replays after the one it stopped
/// on, derived from the app's own record and never taken from the plan's file ([`the_plan`]).
/// Otherwise what is not, as a sentence names it. A file of it that is there and cannot be read
/// is not one purlis's update left.
fn only_what_purlis_planned(here: &Here, record: &Record, way: Resume) -> Result<(), String> {
    let git_dir = &here.git_dir;
    if git_dir.join("rebase-apply").symlink_metadata().is_ok() {
        return Err("the state of another kind of rebase".to_owned());
    }
    let state = git_dir.join("rebase-merge");
    let Ok(kind) = state.symlink_metadata() else {
        return Ok(());
    };
    if !kind.is_dir() {
        return Err("a `rebase-merge` that is not a folder".to_owned());
    }
    for file in NOT_PLANNED {
        if state.join(file).symlink_metadata().is_ok() {
            return Err(format!("a `{file}`"));
        }
    }
    let strategy = state_text(&state, "strategy")?;
    if !matches!(strategy.trim(), "" | "ort" | "recursive") {
        return Err("a merge strategy of its own".to_owned());
    }
    // The update rebases a commit id, never a branch: git records a detached head, and the app
    // puts the branch on the result itself ([`finish`]).
    if state_text(&state, "head-name")?.trim() != "detached HEAD" {
        return Err("a branch to go back to".to_owned());
    }
    if state_text(&state, "orig-head")?.trim() != record.head {
        return Err("a commit to go back to that purlis did not start from".to_owned());
    }
    let range = Range::read(&here.notes)
        .ok_or_else(|| "no range that purlis noted when it started".to_owned())?;
    if state_text(&state, "onto")?.trim() != range.onto {
        return Err("an `onto` that is not the commit purlis rebased onto".to_owned());
    }
    an_author_only(&state)?;
    if way == Resume::GoOn {
        the_plan(here, record, &range, &state)?;
    }
    Ok(())
}

/// `Ok` where `author-script` is there as git writes it for a commit that stopped on a conflict
/// (three lines, `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_AUTHOR_DATE`, each quoted), or not
/// there. `--continue` reads it for the commit it makes.
fn an_author_only(state: &Path) -> Result<(), String> {
    let text = state_text(state, "author-script")?;
    let keys = ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_DATE"];
    let lines: Vec<&str> = text.lines().collect();
    let shaped = text.is_empty()
        || (lines.len() == 3
            && lines.iter().zip(keys).all(|(line, key)| {
                line.strip_prefix(key)
                    .and_then(|rest| rest.strip_prefix("='"))
                    .is_some_and(|value| value.ends_with('\''))
            }));
    shaped
        .then_some(())
        .ok_or_else(|| "an `author-script` that is not an author".to_owned())
}

/// `Ok` where the rest of the rebase's plan is exactly what the update replays after the commit
/// it stopped on. Derived from the app's own record: the commits of `from...head` that git
/// replays (`rev-list --right-only --cherry-pick --no-merges`, in git's own order), each noted
/// by `from` and `head` when the update started, never read back from the plan's file. The file
/// is then only read to compare: its `pick` ids, as git abbreviates them, are the plan after
/// `msgnum` (git's count of commits it has stopped on or done), and `end` is the plan's length.
fn the_plan(here: &Here, record: &Record, range: &Range, state: &Path) -> Result<(), String> {
    let range = format!("{}...{}", range.from, record.head);
    let planned = git::run(
        &here.folder,
        &[
            "--no-replace-objects",
            "rev-list",
            "--reverse",
            "--topo-order",
            "--right-only",
            "--cherry-pick",
            "--no-merges",
            &range,
        ],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !planned.ok() {
        return Err("a range purlis cannot read".to_owned());
    }
    let plan: Vec<&str> = planned.out.lines().map(str::trim).collect();
    let count = |file: &str| -> Result<usize, String> {
        state_text(state, file)?
            .trim()
            .parse()
            .map_err(|_| format!("a `{file}` purlis cannot read"))
    };
    let (done, end) = (count("msgnum")?, count("end")?);
    if end != plan.len() || done == 0 || done > end {
        return Err("a plan of another length than the update's".to_owned());
    }
    let mut ids = Vec::new();
    for line in state_bytes(state, "git-rebase-todo")?.split(|byte| *byte == b'\n') {
        if let Some(step) = a_step_not_planned(line) {
            return Err(format!("the step `{step}`"));
        }
        let line = line.trim_ascii();
        if line.is_empty() || line.starts_with(b"#") || line == b"noop" {
            continue;
        }
        let id = line
            .split(u8::is_ascii_whitespace)
            .nth(1)
            .unwrap_or_default();
        ids.push(String::from_utf8_lossy(id).into_owned());
    }
    let rest = &plan[done..];
    let ours = ids.len() == rest.len()
        && ids.iter().zip(rest).all(|(id, full)| {
            // A whole id: an abbreviated one can name a ref of the same name instead (#7594).
            matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()) && id == *full
        });
    ours.then_some(()).ok_or_else(|| {
        "a plan that is not the commits the update replays after the one it stopped on".to_owned()
    })
}

/// The bytes of `file` in a rebase's state folder, empty where it is not there; refused where it
/// is there and is not a plain file that can be read.
fn state_bytes(state: &Path, file: &str) -> Result<Vec<u8>, String> {
    let path = state.join(file);
    let unreadable = || format!("a `{file}` purlis cannot read");
    match path.symlink_metadata() {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(unreadable()),
        Ok(kind) if !kind.is_file() => return Err(unreadable()),
        Ok(_) => {}
    }
    std::fs::read(&path).map_err(|_| unreadable())
}

/// [`state_bytes`], where the file is one git writes as text.
fn state_text(state: &Path, file: &str) -> Result<String, String> {
    String::from_utf8(state_bytes(state, file)?)
        .map_err(|_| format!("a `{file}` purlis cannot read"))
}

/// The first word of a line of a rebase's plan, as git splits one, where it is more than a commit
/// to pick. Only the word is read: a commit's subject after it may be in any encoding.
fn a_step_not_planned(line: &[u8]) -> Option<String> {
    let line = line.trim_ascii();
    if line.is_empty() || line.starts_with(b"#") {
        return None;
    }
    let word = line
        .split(u8::is_ascii_whitespace)
        .next()
        .unwrap_or_default();
    (!matches!(word, b"pick" | b"p" | b"noop"))
        .then(|| String::from_utf8_lossy(word).chars().take(16).collect())
}

/// `purlis worktree update --fetch-only` in a branch folder: the remote of its base and of its
/// branch fetched, and nothing else moved. A clone cut to its tips fetches those branches alone,
/// and the remote's default where no base is recorded, and says which came (#10313).
fn fetched_piece(
    piece: &Piece,
    here: &Here,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    let label = &here.label;
    let recorded = worktree::recorded_base(&here.clone, &here.branch);
    // Each remote, with the branches of it this folder reads: its base's and its own.
    let mut remotes: Vec<(String, Vec<String>)> = Vec::new();
    let mut wants = |remote: String, branch: String| match remotes
        .iter_mut()
        .find(|(named, _)| *named == remote)
    {
        Some((_, branches)) => branches.push(branch),
        None => remotes.push((remote, vec![branch])),
    };
    if let Some((remote, branch)) = recorded
        .as_deref()
        .and_then(|base| base_on_remote(&here.clone, base))
    {
        wants(remote, branch);
    }
    if !here.branch.is_empty()
        && let Some(remote) = remote_of(&here.clone, &here.branch)
    {
        // With no base recorded, the default is what an update would name (#10313). A whole clone
        // fetches every branch, so it is not asked.
        if recorded.is_none() && crate::repocmd::sync::shallow(&here.clone) {
            match worktree::fresh::asked_default(piece.root, &here.clone, &remote, reach.hosts) {
                Ok(default) => wants(remote.clone(), default),
                Err(why) => say(Say::Warn(
                    format!(
                        "{remote} did not say which branch is its default: {}",
                        plain(&why)
                    )
                    .into(),
                )),
            }
        }
        let branch = on_remote(&here.clone, &here.branch, &remote);
        wants(remote, branch);
    }
    if remotes.is_empty() {
        return Err(format!("{label} has no remote to fetch"));
    }
    let mut came: Vec<String> = Vec::new();
    for (remote, branches) in &remotes {
        let branches: Vec<&str> = branches.iter().map(String::as_str).collect();
        let fetched = crate::repocmd::sync::fetch_branches(
            piece.root,
            &here.clone,
            remote,
            &branches,
            reach.hosts,
        )
        .map_err(|why| format!("{why}. Nothing was moved"))?;
        match fetched {
            None => came.push(remote.clone()),
            Some(fetched) => came.extend(fetched.iter().map(|one| format!("{remote}/{one}"))),
        }
    }
    if came.is_empty() {
        return Err(format!(
            "the remote has none of the branches {label} reads, so nothing was fetched. Name what \
             to bring it up to with `purlis worktree update --base <branch>`"
        ));
    }
    say(Say::Done(
        format!("{label}: fetched {}. Nothing else moved", came.join(", ")).into(),
    ));
    Ok(0)
}

/// `purlis worktree update --fetch-only` in a clone: the remote its branch follows fetched, and
/// nothing else moved.
fn fetched_clone(
    at: &CloneAt,
    here: &Here,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
) -> Result<u8, String> {
    let label = &here.label;
    let branch = if here.branch.is_empty() {
        "HEAD"
    } else {
        &here.branch
    };
    let none = format!("{label} has no remote to fetch");
    let remote = remote_or_why(&here.clone, at.repo, branch, none)?;
    // A detached clone follows no branch: where it is shallow, no branch of it is fetched.
    let there = (!here.branch.is_empty()).then(|| on_remote(&here.clone, branch, &remote));
    let branches: Vec<&str> = there.iter().map(String::as_str).collect();
    crate::repocmd::sync::fetch_branches(at.root, &here.clone, &remote, &branches, reach.hosts)
        .map_err(|why| format!("{why}. Nothing was moved"))?;
    say(Say::Done(
        format!("{label}: fetched {remote}. Nothing else moved").into(),
    ));
    Ok(0)
}

/// The commit a ref names in `dir`, or `None`.
fn commit_of(dir: &Path, name: &str) -> Option<String> {
    let spec = format!("{name}^{{commit}}");
    let found = git::run(dir, &["rev-parse", "--verify", "--quiet", &spec], git::READ).ok()?;
    (found.ok() && !found.line().is_empty()).then(|| found.line().trim().to_owned())
}

/// Whether the person has not trusted the clone at `clone` (purlis did not clone it, and no
/// Trust these clones covered it), by the trust list in the config home at `config_root`
/// ([`crate::forge::gitcredential::vouch::trusted`]).
fn untrusted(config_root: &Path, clone: &Path) -> bool {
    !crate::forge::gitcredential::vouch::trusted(config_root, clone)
}

/// Why a push stopped before it began when its remote `remote` named no default branch: `why`, as
/// [`worktree::fresh::asked_default`] says it. Where the clone of `repo` is `untrusted`, a chat's
/// git reaches the forge with no sign-in, so it says that, and the fix (#8461).
fn no_default(remote: &str, repo: &str, why: &str, untrusted: bool) -> String {
    // The remote's words are not trusted to be plain or brief.
    let why: String = plain(why).chars().take(MAX_GIT_LINE).collect();
    let said =
        format!("{remote} did not say which branch is its default ({why}), so nothing was pushed");
    if !untrusted {
        return said;
    }
    format!(
        "{said}. purlis did not clone {repo} and you have not trusted it, so a chat's git asks \
         its forge without your sign-in. If you made this clone yourself, trust it with Trust \
         these clones in the window's Asks, then push again"
    )
}

/// The id git uses for "nothing there" in a push's ref lines.
const NOTHING: &str = "0000000000000000000000000000000000000000";

fn pushed(
    piece: &Piece,
    here: &Here,
    reach: &Reach,
    say: &mut dyn FnMut(Say),
    unsigned: &mut Option<UnsignedRefused>,
    sent_commit: &mut Option<String>,
) -> Result<u8, String> {
    let (repo, label) = (piece.repo, &here.label);
    let branch = &here.branch;
    if gitstate::stopped(&here.folder).is_some() {
        return Err(format!(
            "an operation is stopped in {label}: finish it (`purlis worktree update \
             --continue`) or abort it before pushing"
        ));
    }
    let none = format!("{repo} has no remote to push {branch} to");
    let remote = remote_or_why(&here.clone, repo, branch, none)?;
    // Asked of the remote itself, never read from the clone.
    let default = worktree::fresh::asked_default(piece.root, &here.clone, &remote, reach.hosts)
        .map_err(|why| {
            let untrusted = reach.for_a_chat
                && crate::machine::config_root()
                    .is_some_and(|config_root| untrusted(&config_root, &here.clone));
            no_default(&remote, repo, &why, untrusted)
        })?;
    if default == *branch {
        return Err(format!(
            "{branch} is the branch the remote names its default, and purlis pushes a branch \
             folder's own branch only. Nothing was pushed"
        ));
    }
    // Fetched first, so the lease and the scan read what the remote has now.
    let there = on_remote(&here.clone, branch, &remote);
    crate::repocmd::sync::fetch_branches(
        piece.root,
        &here.clone,
        &remote,
        &[&there, &default],
        reach.hosts,
    )
    .map_err(|why| format!("{why}. Nothing was pushed"))?;
    let (_, helper) =
        crate::repocmd::sync::reach(piece.root, &here.clone, &remote, reach.hosts, true)?;
    let local_ref = name::as_ref(branch);
    // The forge's own commit of a push of this folder's that was held and approved (#10487).
    heldpush::followed(here, &remote, say)?;
    let ours =
        commit_of(&here.folder, "HEAD").ok_or_else(|| format!("{label} has no commit to push"))?;
    // A clone cut to its tips holds the default's tip alone once it has moved on (#10175): the
    // scan would read the branch down to where the clone was cut, a root to git, every file the
    // remote already has. Joined to the default as fetched, it reads only what the remote lacks.
    // Where they part too far below, the scan reads more, never less.
    if let Err(why) = crate::repocmd::sync::joined(
        piece.root,
        &here.clone,
        &here.folder,
        &remote,
        &[&default],
        (&ours, &format!("refs/remotes/{remote}/{default}")),
        reach.hosts,
    ) {
        say(Say::Warn(
            format!(
                "purlis could not join {label}'s history to {remote}'s {default} ({why}), so its \
                 scan reads all the push sends down to where the clone was cut, which can take \
                 minutes"
            )
            .into(),
        ));
    }
    // Asked of the remote itself, never read from the clone.
    let has = remote_has(&here.folder, helper.as_deref(), &remote)?;
    let theirs = has.branch(branch);
    // Over the remote's copy only where purlis's own update rewrote the branch (#3895).
    let over = match &theirs {
        Some(theirs) if !is_ancestor(&here.folder, theirs, &ours)? => Some(theirs.clone()),
        _ => None,
    };
    if let Some(theirs) = &over {
        vouched(here, &remote, theirs, &ours)?;
    }
    // purlis's scan of what the push would publish, as a chat's own push runs it (ADR 0074).
    let updates = format!(
        "{local_ref} {ours} {local_ref} {}\n",
        theirs.as_deref().unwrap_or(NOTHING)
    );
    let scan = crate::diffscan::pushed_knowing(&here.folder, &updates, &has.ids)?;
    if scan.changes_the_allowlist {
        return Err(crate::diffscan::PUSH_ALLOWLIST_REFUSAL.trim().to_owned());
    }
    if !scan.refused.is_empty() {
        return Err(
            crate::diffscan::refusal(crate::diffscan::Stopped::Push, &scan.refused)
                .trim()
                .to_owned(),
        );
    }
    // The commit scanned, by its id: a branch moved since sends nothing unscanned.
    let refspec = git::push_refspec(&ours, &local_ref);
    // Leased to the very commit the update saw, which [`vouched`] matched to what was fetched:
    // a remote moved since is refused by the remote itself.
    let leased = over
        .as_deref()
        .map(|theirs| format!("--force-with-lease={local_ref}:{theirs}"));
    let mut args = vec!["push"];
    // The person's key signs only what the person pushes.
    if reach.for_a_chat {
        args.push("--no-signed");
    }
    if let Some(leased) = &leased {
        args.push(leased);
    }
    args.extend([remote.as_str(), refspec.as_str()]);
    // Its Git LFS objects first: a hook would have sent them, and purlis's git runs none (#4399).
    crate::lfsupload::before_push(&crate::lfsupload::Push {
        dir: &here.folder,
        helper: helper.as_deref(),
        args: &args,
        tip: &ours,
        remote: &remote,
    })?;
    // No reflog is written for it where there is none (#7594): a link planted as one is looked
    // at before git runs, and not written through where none was.
    let mut sending = vec!["-c", "core.logAllRefUpdates=false"];
    sending.extend(args.iter().copied());
    let sent =
        git::run_network(&here.folder, helper.as_deref(), &sending).map_err(|e| e.to_string())?;
    if !sent.ok() {
        // GitHub's words for a branch that takes only signed commits (#5630): told apart, so the
        // window can put the setup in front of the person.
        if crate::signingsetup::retry::refused_unsigned(crate::forge::Kind::GitHub, &sent.err) {
            let (kind, host, path) = match crate::forge::pr::Repo::of_clone(piece.root, &here.clone)
            {
                Ok(repo) => (repo.forge.kind, repo.forge.host, repo.path),
                // A forge the plane does not know: GitHub's words, on github.com, with no
                // repository named to check in.
                Err(_) => (
                    crate::forge::Kind::GitHub,
                    "github.com".to_owned(),
                    String::new(),
                ),
            };
            *unsigned = Some(UnsignedRefused {
                kind,
                host,
                path,
                branch: branch.clone(),
                commit: ours.clone(),
            });
            return Err(crate::signingsetup::retry::refused_said(kind, branch));
        }
        heldpush::note_held(here, &remote, &ours, &sent.err, say);
        return Err(format!(
            "git did not push {branch} to {remote}: {}",
            why_git_failed(&sent)
        ));
    }
    if over.is_some() {
        // Spent: the remote has the rewrite now, and a later rewrite needs an update of its own.
        let spent = here.notes.join(UPDATED);
        if let Err(why) = std::fs::remove_file(&spent)
            && why.kind() != std::io::ErrorKind::NotFound
        {
            say(Say::Warn(
                format!(
                    "purlis could not remove its note of the update it pushed ({}): {why}",
                    spent.display()
                )
                .into(),
            ));
        }
    }
    say(Say::Done(
        format!("{label}: {branch} pushed to {remote}").into(),
    ));
    // The commit the refspec named, which the remote took (Q277).
    *sent_commit = Some(ours);
    Ok(0)
}

/// **A signed chat commit pushed, kept for GitLab's Check** (#5629) in the machine store at
/// `config`: GitLab makes no signed commit of its own, so its Check asks about the newest one
/// the app pushed there. Only a tip that carries a signature, on a forge the plane knows, is
/// kept; nothing is said either way. The app calls it after a push it made for a chat.
pub fn note_if_signed(piece: &Piece, config: &Path) {
    let (Ok(clone), Ok(folder)) = (
        worktree::clone_dir(piece.root, piece.ws, piece.repo),
        worktree::path_for(piece.root, piece.ws, piece.repo, piece.piece),
    ) else {
        return;
    };
    let Some(tip) = commit_of(&folder, "HEAD") else {
        return;
    };
    let tip = tip.as_str();
    if !crate::commitsign::is_signed(&clone, tip) {
        return;
    }
    let (root, clone) = (piece.root, clone.as_path());
    let Ok(repo) = crate::forge::pr::Repo::of_clone(root, clone) else {
        return;
    };
    let push = crate::signingsetup::SignedPush {
        kind: repo.forge.kind,
        host: repo.forge.host,
        repo: repo.path,
        commit: tip.to_owned(),
        at: jiff::Timestamp::now().as_second(),
    };
    if let Err(why) = crate::signingsetup::note_signed_push(config, push) {
        tracing::warn!("purlis: a signed push was not noted for the signing check: {why}");
    }
}

/// What a remote said it has, asked just now.
struct RemoteHas {
    /// The commit of each of its branches.
    branches: Vec<(String, String)>,
    /// The commits a push's scan leaves out: its branches first, then its tags.
    ids: Vec<String>,
}

impl RemoteHas {
    fn read(said: &str) -> Self {
        let mut branches = Vec::new();
        let mut tags = Vec::new();
        for (id, named) in said.lines().filter_map(|line| line.split_once('\t')) {
            if !full_id(id) {
                continue;
            }
            match named.strip_prefix("refs/heads/") {
                Some(branch) => branches.push((branch.to_owned(), id.to_owned())),
                None => tags.push(id.to_owned()),
            }
        }
        let ids = branches
            .iter()
            .map(|(_, id)| id.clone())
            .chain(tags)
            .take(crate::diffscan::KNOWN_AT_MOST)
            .collect();
        Self { branches, ids }
    }

    fn branch(&self, branch: &str) -> Option<String> {
        self.branches
            .iter()
            .find(|(named, _)| named == branch)
            .map(|(_, id)| id.clone())
    }
}

/// [`RemoteHas`] of `remote`: asked of the remote itself, never read from the clone.
fn remote_has(dir: &Path, helper: Option<&str>, remote: &str) -> Result<RemoteHas, String> {
    let asked = git::run_network(dir, helper, &["ls-remote", "--heads", "--tags", remote])
        .map_err(|e| e.to_string())?;
    if !asked.ok() {
        return Err(format!(
            "{remote} did not say what it has, so nothing was pushed: {}",
            first_line(&asked.err)
        ));
    }
    Ok(RemoteHas::read(&asked.out))
}

/// Refused unless purlis's own update rewrote the branch (#3895): its record names this
/// branch, the commit it left the branch at is in what is pushed (commits added on top are
/// fine), and the remote's copy, `theirs`, is still exactly the one the update saw and had
/// every commit of. Where the record cannot be read, the push is refused, naming the retry.
fn vouched(here: &Here, remote: &str, theirs: &str, ours: &str) -> Result<(), String> {
    let branch = &here.branch;
    let by_hand = format!(
        "{remote}'s {branch} has commits that {branch} here does not, and purlis's own update \
         did not rewrite it to where it is now, so purlis does not push over them. Nothing was \
         pushed. To keep them, bring them in first; to replace {remote}'s copy with yours, push \
         from your own terminal: `git push --force-with-lease=refs/heads/{branch}:{theirs} \
         {remote} {branch}`"
    );
    let Some(record) = Record::updated(&here.notes) else {
        return Err(by_hand);
    };
    if record.branch != *branch || !is_ancestor(&here.folder, &record.head, ours)? {
        return Err(by_hand);
    }
    let Some(lease) = record.lease.filter(|lease| lease.remote == remote) else {
        return Err(format!(
            "when purlis's update rewrote {branch}, {remote}'s copy had commits that {} did \
             not, so purlis does not push over them. Nothing was pushed. Bring them in first, \
             from your own terminal",
            here.label
        ));
    };
    if lease.at != theirs {
        return Err(format!(
            "{remote}'s {branch} moved since purlis's update saw it (it was at {}, it is at \
             {theirs} now): someone else pushed to it. Nothing was pushed. Bring their commits \
             in first, from your own terminal",
            lease.at
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file holding `bytes`, opened to read from its start.
    fn holding(bytes: &[u8]) -> (tempfile::NamedTempFile, std::fs::File) {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        std::io::Write::write_all(&mut file, bytes).unwrap();
        let read = std::fs::File::open(file.path()).unwrap();
        (file, read)
    }

    fn ran(code: Option<i32>, err: &str) -> git::Run {
        git::Run {
            code,
            out: String::new(),
            err: err.to_owned(),
        }
    }

    /// A push that failed always says why, even where git said nothing: a git ended at its
    /// deadline answers no code and no words (#7302).
    #[test]
    fn a_push_that_failed_always_says_why_even_when_git_said_nothing() {
        assert_eq!(
            why_git_failed(&ran(
                Some(1),
                "\nerror: RPC failed; HTTP 403\nremote: denied\n"
            )),
            "error: RPC failed; HTTP 403 | remote: denied"
        );
        let stopped = why_git_failed(&ran(None, ""));
        assert!(stopped.contains("did not finish"), "{stopped}");
        assert_eq!(
            why_git_failed(&ran(Some(128), "  \n")),
            "git exited with code 128 and said nothing"
        );
    }

    /// A push whose remote named no default says why the ask failed, and for a clone the person
    /// has not trusted, names the trust and where to give it (#8461).
    #[test]
    fn a_push_with_no_default_says_why_and_names_trust_for_an_untrusted_clone() {
        let why = "'origin' did not answer (access or network): fatal: Authentication failed";
        let said = no_default("origin", "api", why, true);
        assert!(said.contains(why), "{said}");
        assert!(said.contains("you have not trusted it"), "{said}");
        assert!(said.contains("Trust these clones"), "{said}");
        assert!(said.contains("nothing was pushed"), "{said}");
        let coloured = no_default("origin", "api", "\u{1b}[31mfatal: denied\u{7}", false);
        assert!(coloured.contains("(fatal: denied)"), "{coloured}");

        let none = "'origin' answered, and named no branch its default";
        assert_eq!(
            no_default("origin", "api", none, false),
            format!(
                "origin did not say which branch is its default ({none}), so nothing was pushed"
            )
        );
    }

    /// A clone is untrusted until the trust list in the config home holds it.
    #[test]
    fn a_clone_is_untrusted_until_the_trust_list_holds_it() {
        let config_root = tempfile::tempdir().unwrap();
        let clone = tempfile::tempdir().unwrap();
        std::fs::create_dir(clone.path().join(".git")).unwrap();
        assert!(untrusted(config_root.path(), clone.path()));

        let mut recorded = std::collections::BTreeMap::new();
        recorded.insert(
            crate::sandbox::local::clone_key(clone.path()),
            "gitlab.com/group/sub/api".to_owned(),
        );
        crate::forge::gitcredential::write_push_remotes(config_root.path(), &recorded).unwrap();
        assert!(!untrusted(config_root.path(), clone.path()));
    }

    #[test]
    fn a_remote_s_colour_and_control_characters_never_reach_the_chat() {
        let said = why_git_failed(&ran(
            Some(1),
            "\u{1b}[31mremote: denied\u{1b}[0m\u{7}\r\n\u{1b}[2K\u{1b}[1Aremote: \u{8}gone\n",
        ));
        assert_eq!(said, "remote: denied | remote: gone");
    }

    #[test]
    fn a_line_git_said_is_cut_to_a_length_a_chat_can_read() {
        let said = why_git_failed(&ran(Some(1), &format!("{}\nshort", "x".repeat(5_000))));
        assert_eq!(said, format!("{} | short", "x".repeat(MAX_GIT_LINE)));
    }

    #[test]
    fn what_a_remote_says_it_has_is_read_branches_first_and_its_own_branch_by_name() {
        let (one, two, three) = ("1".repeat(40), "2".repeat(40), "3".repeat(40));
        let said = format!(
            "{three}\trefs/tags/v1\n{one}\trefs/heads/main\n{two}\trefs/heads/a/b\nnot a line\n"
        );
        let has = RemoteHas::read(&said);
        assert_eq!(has.branch("a/b"), Some(two.clone()));
        assert_eq!(has.branch("gone"), None);
        assert_eq!(has.ids, [one, two, three]);
    }

    #[test]
    fn a_plan_of_commits_to_pick_holds_no_step_purlis_did_not_plan() {
        let subject_in_latin1: &[u8] = b"pick abc1234 caf\xe9";
        for line in [
            b"pick abc1234 # a subject".as_slice(),
            b"p abc1234",
            b"noop",
            b"# pick abc",
            b"",
            b"  ",
            subject_in_latin1,
        ] {
            assert_eq!(a_step_not_planned(line), None, "{line:?}");
        }
        for (line, word) in [
            ("exec make test", "exec"),
            ("x make test", "x"),
            ("reset onto", "reset"),
            ("merge -C abc next", "merge"),
            ("break", "break"),
            ("label here", "label"),
            ("x\rmake test", "x"),
        ] {
            assert_eq!(
                a_step_not_planned(line.as_bytes()).as_deref(),
                Some(word),
                "{line:?}"
            );
        }
    }

    /// A rebase copies no note and reschedules no failed `exec`, whatever the config says (#7594).
    #[test]
    fn a_rebase_is_pinned_to_copy_no_notes_and_reschedule_no_exec() {
        let pairs: Vec<_> = REBASE.windows(2).filter(|w| w[0] == "-c").collect();
        for setting in [
            "notes.rewrite.rebase=false",
            "rebase.rescheduleFailedExec=false",
        ] {
            assert!(pairs.iter().any(|w| w[1] == setting), "{setting}");
        }
    }

    const START: &str = "1111111111111111111111111111111111111111";
    const ONTO: &str = "2222222222222222222222222222222222222222";

    /// A folder whose record holds a stopped rebase as purlis's update leaves it, and the app's
    /// notes for it: the plan is checked against git where the integration tests run one.
    fn stopped_as_left(dir: &Path) -> (Here, Record, PathBuf) {
        let state = dir.join("rebase-merge");
        std::fs::create_dir(&state).unwrap();
        for (file, text) in [
            ("head-name", "detached HEAD\n".to_owned()),
            ("orig-head", format!("{START}\n")),
            ("onto", format!("{ONTO}\n")),
        ] {
            std::fs::write(state.join(file), text).unwrap();
        }
        let notes = dir.join("notes");
        std::fs::create_dir(&notes).unwrap();
        std::fs::write(notes.join(RANGE), format!("{START}\n{ONTO}\n")).unwrap();
        let here = Here {
            root: dir.to_path_buf(),
            folder: dir.to_path_buf(),
            clone: dir.to_path_buf(),
            git_dir: dir.to_path_buf(),
            branch: String::new(),
            label: "widget · p".to_owned(),
            notes,
            chat_resumes: false,
            noted_now: false,
        };
        let record = Record {
            branch: "p".to_owned(),
            head: START.to_owned(),
            lease: None,
        };
        (here, record, state)
    }

    #[test]
    fn a_stopped_rebase_is_resumed_only_as_purlis_left_it() {
        let dir = tempfile::tempdir().unwrap();
        let (here, record, state) = stopped_as_left(dir.path());
        let back = |here: &Here| only_what_purlis_planned(here, &record, Resume::GoBack);
        assert_eq!(back(&here), Ok(()));

        // A file of its state that cannot be read as what it is, is not one purlis left.
        std::fs::write(state.join("head-name"), b"detached\xff HEAD\n").unwrap();
        assert!(back(&here).is_err());
        std::fs::write(state.join("head-name"), "detached HEAD\n").unwrap();

        // Another kind of rebase's state is not what this update runs.
        std::fs::create_dir(dir.path().join("rebase-apply")).unwrap();
        assert!(back(&here).is_err());
        std::fs::remove_dir(dir.path().join("rebase-apply")).unwrap();

        std::fs::write(state.join("strategy"), "something-of-its-own\n").unwrap();
        assert!(back(&here).is_err());
        std::fs::write(state.join("strategy"), "ort\n").unwrap();
        assert_eq!(back(&here), Ok(()));

        // A branch to go back to, or a commit other than the one the update started from or
        // went onto, is a chat's (#7594).
        for (file, tampered) in [
            ("head-name", "refs/heads/main\n".to_owned()),
            ("orig-head", format!("{ONTO}\n")),
            ("onto", format!("{START}\n")),
        ] {
            let kept = std::fs::read(state.join(file)).unwrap();
            std::fs::write(state.join(file), tampered).unwrap();
            assert!(back(&here).is_err(), "{file}");
            std::fs::write(state.join(file), kept).unwrap();
        }
        assert_eq!(back(&here), Ok(()));

        // What it would restore, sign or move; and an author that is more than an author.
        for file in NOT_PLANNED {
            std::fs::write(state.join(file), "abc\n").unwrap();
            assert!(back(&here).is_err(), "{file}");
            std::fs::remove_file(state.join(file)).unwrap();
        }
        std::fs::write(
            state.join("author-script"),
            "GIT_AUTHOR_NAME='n'\nGIT_AUTHOR_EMAIL='a@b.c'\nGIT_AUTHOR_DATE='@1 +0000'\n",
        )
        .unwrap();
        assert_eq!(back(&here), Ok(()));
        std::fs::write(
            state.join("author-script"),
            "GIT_AUTHOR_NAME='n'\nGIT_AUTHOR_EMAIL='a@b.c'\nGIT_AUTHOR_DATE='@1 +0000'\nexec x\n",
        )
        .unwrap();
        assert!(back(&here).is_err());
        std::fs::remove_file(state.join("author-script")).unwrap();

        // No note of the range: the update did not start it.
        std::fs::remove_file(here.notes.join(RANGE)).unwrap();
        assert!(back(&here).is_err());
    }

    #[test]
    fn a_branch_folder_and_its_clone_keep_their_notes_apart_under_the_projects_state() {
        let root = tempfile::tempdir().unwrap();
        let (one, two) = (
            root.path().join("a/.git"),
            root.path().join("a/.git/worktrees/p"),
        );
        let (of_one, of_two) = (notes_of(root.path(), &one), notes_of(root.path(), &two));
        assert_ne!(of_one, of_two);
        assert!(
            of_one.starts_with(crate::names::state(root.path())),
            "{of_one:?}"
        );
        assert!(!of_one.starts_with(&one));
    }

    #[test]
    fn a_marker_is_found_at_the_start_of_any_line_and_across_two_reads() {
        let (_kept, start) = holding(b"<<<<<<< ours\n");
        assert!(holds_marker(&start).unwrap());
        // A marker that starts two bytes before one read ends.
        let mut split = vec![b'a'; 64 * 1024 - 3];
        split.extend_from_slice(b"\n<<<<<<< theirs\n");
        let (_kept, split) = holding(&split);
        assert!(holds_marker(&split).unwrap());
        let (_kept, inside) = holding(b"text with <<<<<<< in a line\n");
        assert!(!holds_marker(&inside).unwrap());
        let (_kept, none) = holding(b"");
        assert!(!holds_marker(&none).unwrap());
    }

    fn ran_ok(dir: &Path, args: &[&str]) -> String {
        let done = crate::testgit::run(dir, args);
        assert!(done.ok(), "git {args:?} failed: {done:?}");
        done.out.trim().to_owned()
    }

    /// A folder stopped in a merge on `shared.txt`, where the base added `added.txt` (#8364
    /// round 2): HEAD has no `added.txt`, the index has the base's.
    fn stopped_merge_adding_a_file(dir: &Path) -> Here {
        let root = dir.canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        ran_ok(&root, &["init", "-q", "-b", "main", "."]);
        ran_ok(&root, &["config", "user.name", "Fixture"]);
        ran_ok(&root, &["config", "user.email", "fixture@example.invalid"]);
        std::fs::write(root.join("shared.txt"), "a\n").unwrap();
        ran_ok(&root, &["add", "-A"]);
        ran_ok(&root, &["commit", "-q", "-m", "one"]);
        ran_ok(&root, &["switch", "-q", "-c", "p"]);
        std::fs::write(root.join("shared.txt"), "mine\n").unwrap();
        ran_ok(&root, &["commit", "-q", "-am", "mine"]);
        ran_ok(&root, &["switch", "-q", "main"]);
        std::fs::write(root.join("shared.txt"), "theirs\n").unwrap();
        std::fs::write(root.join("added.txt"), "added by main\n").unwrap();
        ran_ok(&root, &["add", "-A"]);
        ran_ok(&root, &["commit", "-q", "-m", "theirs"]);
        ran_ok(&root, &["switch", "-q", "p"]);
        assert!(!crate::testgit::run(&root, &["merge", "-q", "main"]).ok());
        Here {
            root: root.clone(),
            folder: root.clone(),
            clone: root.clone(),
            git_dir: root.join(".git"),
            branch: "p".to_owned(),
            label: "widget · p".to_owned(),
            notes: dir.join("notes"),
            chat_resumes: false,
            noted_now: false,
        }
    }

    /// A non-conflicted file refused once staged goes back as the index had it, not as `HEAD`
    /// has it: a file the base added stays tracked, with the base's blob, so the merge that
    /// goes on later does not drop it.
    #[test]
    fn a_refused_file_the_base_added_stays_tracked_as_the_base_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let here = stopped_merge_adding_a_file(dir.path());
        let added = ran_ok(&here.folder, &["rev-parse", ":added.txt"]);
        std::fs::write(here.folder.join("shared.txt"), "both\n").unwrap();
        std::fs::write(here.folder.join("added.txt"), "adapted\n").unwrap();
        // The second staging (the other files) finds `added.txt` swapped for another file
        // between the look and the hash.
        let stagings = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = stagings.clone();
        let went = ondisk::before_hashing_doing(
            move |root| {
                seen.set(seen.get() + 1);
                if seen.get() == 2 {
                    let at = root.join("added.txt");
                    std::fs::rename(&at, root.join("aside")).unwrap();
                    std::fs::write(&at, "swapped\n").unwrap();
                }
            },
            || stage_the_resolution(&here),
        );

        let refused = went.expect_err("the swapped file is refused");
        assert!(refused.contains("added.txt"), "{refused}");
        assert_eq!(stagings.get(), 2);
        assert_eq!(
            ran_ok(&here.folder, &["ls-files", "-s", "--", "added.txt"]),
            format!("100644 {added} 0\tadded.txt"),
            "the file the base added is still tracked, as the base has it"
        );
    }

    /// Where git cannot say whether what is staged is the file on disk, every other file is
    /// put back as the index had it before.
    #[test]
    fn where_git_cannot_say_every_other_file_goes_back_as_the_index_had_it() {
        let dir = tempfile::tempdir().unwrap();
        let here = stopped_merge_adding_a_file(dir.path());
        let added = ran_ok(&here.folder, &["ls-files", "-s", "--", "added.txt"]);
        let before = ondisk::index_rows(&here.folder, &["added.txt".to_owned()]).unwrap();
        std::fs::write(here.folder.join("added.txt"), "adapted\n").unwrap();
        ran_ok(&here.folder, &["add", "added.txt"]);

        let refusal = ondisk::refused_into(
            &here.folder,
            &Err("git said nothing".to_owned()),
            ondisk::PutBack::AsBefore(&before),
        )
        .expect("refused");
        assert!(refusal.named[0].contains("git said nothing"), "{refusal:?}");
        assert_eq!(
            ran_ok(&here.folder, &["ls-files", "-s", "--", "added.txt"]),
            added
        );
    }

    /// A conflicted file's saved rows, stages 1 to 3, put back over the stage-0 entry staging
    /// left, leave the conflict as git left it: the stage-0 entry goes first, so no path is
    /// held at stage 0 beside its higher stages, and the merge can still be aborted.
    #[test]
    fn a_conflicts_saved_stages_go_back_over_a_staged_entry_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let here = stopped_merge_adding_a_file(dir.path());
        let conflicted = ran_ok(&here.folder, &["ls-files", "-s", "--", "shared.txt"]);
        assert_eq!(conflicted.lines().count(), 3, "{conflicted}");
        let before = ondisk::index_rows(&here.folder, &["shared.txt".to_owned()]).unwrap();
        std::fs::write(here.folder.join("shared.txt"), "both\n").unwrap();
        ran_ok(&here.folder, &["add", "shared.txt"]);

        ondisk::refused_into(
            &here.folder,
            &Err("git said nothing".to_owned()),
            ondisk::PutBack::AsBefore(&before),
        )
        .expect("refused");

        assert_eq!(
            ran_ok(&here.folder, &["ls-files", "-s", "--", "shared.txt"]),
            conflicted,
            "the conflict is back as git left it, and nothing beside it"
        );
        ran_ok(&here.folder, &["merge", "--abort"]);
        assert_eq!(
            ran_ok(&here.folder, &["ls-files", "-s", "--", "shared.txt"])
                .lines()
                .count(),
            1
        );
    }
}
