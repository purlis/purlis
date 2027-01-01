// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a piece holds that removing it would lose, and whether its branch has landed in the
//! branch it was cut from: the two questions asked before a piece is taken away on someone's
//! behalf (#1453).
//!
//! [`super::remove`] asks the first one itself and answers it as a refusal. A window that asks
//! the person **before** it discards a piece's folder needs the same answer without the
//! removal, so it can put exactly what would go in front of them: [`at_risk`] is that read. It
//! also names what `remove` never counts and still deletes: the files git ignores, and the
//! git state git keeps for that folder alone ([`OwnGit`], #1472).
//!
//! [`landed`] is the question no other verb asks: whether every commit of a piece's branch is
//! already in the branch it was cut from, or every file it changed reads there as it has it (a
//! squash merge). It is what lets purlis take a finished piece's folder away without being
//! told to, and it is deliberately narrower than "git would let me delete it": a branch that
//! was only pushed somewhere is not merged, and is kept.

use std::path::Path;

use super::{
    Base, DETACHED_PREFIX, Refusal, base_key, clone_dir, commits_alone, git, head_of, name,
    path_for, relocation_refusal, unique_commits, within_workspace,
};

/// What removing a piece would lose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtRisk {
    /// The branch the piece is on; `None` for a detached HEAD.
    pub branch: Option<String>,
    /// The uncommitted paths, as `git status --porcelain` prints them (`?? new.txt`,
    /// ` M a.rs`). `None` where git would not say, which is never read as none.
    pub changes: Option<Vec<String>>,
    /// The paths git ignores there, a folder ignored whole as one entry (`target/`): build
    /// output, local settings, and what purlis itself keeps hidden in a chat's folder.
    /// **Removing the piece deletes them, and git's own guard does not count them.** `None`
    /// where git would not say.
    pub ignored: Option<Vec<String>>,
    /// How many commits no other branch and no remote reaches. `None` where git would not say.
    pub unmerged: Option<u32>,
    /// Those commits, as `<short sha> <subject>`, newest first, at most [`super::NAMED`] and
    /// one more.
    pub commits: Vec<String>,
    /// The folder's own git state, which goes with it and nothing else holds (#1472). `None`
    /// where git would not say, which is never read as none.
    pub own: Option<OwnGit>,
    /// [`own_state`]'s part of `own` alone, its refs and settings, read once with it: what the
    /// finished test keeps a folder for (C39). `None` where git would not say.
    pub own_state: Option<OwnGit>,
}

impl AtRisk {
    /// Whether git answered every question and found nothing: the piece can go and nothing
    /// goes with it.
    pub fn nothing(&self) -> bool {
        self.changes.as_ref().is_some_and(Vec::is_empty)
            && self.unmerged == Some(0)
            && self.own.as_ref().is_some_and(OwnGit::is_empty)
    }
}

/// **What git keeps for one linked worktree alone** (#1472), in the clone's
/// `.git/worktrees/<name>/`, which `git worktree remove` deletes with the folder. Neither the
/// branch the piece is on nor git's own guard counts any of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnGit {
    /// The refs only this folder has, by their whole name: `refs/worktree/*`, `refs/bisect/*`
    /// (a bisect in progress) and `refs/rewritten/*` (a rebase in progress). Sorted.
    pub refs: Vec<String>,
    /// Whether it has settings of its own (`config.worktree`).
    pub config: bool,
    /// The commits only its HEAD's reflog holds, as `<short sha> <subject>`, newest first and
    /// at most [`super::NAMED`] and one more: made in the folder and then amended, reset or
    /// rebased away. No branch, tag, remote or other worktree reaches them.
    pub reflog_only: Vec<String>,
}

impl OwnGit {
    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.refs.is_empty() && !self.config && self.reflog_only.is_empty()
    }

    /// Each piece of it by its name alone: a ref by its whole name, its settings as
    /// `config.worktree`. A commit only its HEAD's reflog holds is not named: [`own_state`]
    /// does not read those.
    pub fn named(&self) -> Vec<String> {
        let mut out = self.refs.clone();
        if self.config {
            out.push("config.worktree".to_owned());
        }
        out
    }

    /// Each piece of it, in words, one line each: what a question before a removal names.
    pub fn said(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .refs
            .iter()
            .map(|name| format!("{name}, a ref only this folder has"))
            .collect();
        if self.config {
            out.push("config.worktree, settings of this folder alone".to_owned());
        }
        out.extend(
            self.reflog_only.iter().map(|commit| {
                format!("{commit}, a commit only this folder's history of HEAD holds")
            }),
        );
        out
    }
}

/// The ref namespaces git keeps per worktree that hold something a person made.
const OWN_REFS: [&str; 3] = ["refs/worktree/", "refs/bisect/", "refs/rewritten/"];

/// The most entries of a folder's HEAD reflog read. A reflog longer than that is not read to
/// its end, and is said as not answered: never as nothing.
const REFLOG_READ: usize = 2000;

/// What git answers in `tree` to `args`, or `None` where it would not say.
fn answered(tree: &Path, args: &[&str]) -> Option<String> {
    git::run(tree, args, git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out)
}

/// **The git state only the linked worktree at `tree` keeps**, without its HEAD's history: the
/// refs only it has and its own settings, or `None` where git would not say. What
/// [`super::remove`] and a workspace's removal refuse over (#1472). A commit that only the
/// folder's HEAD reflog reaches is not counted there: it was amended, reset or rebased away,
/// which a person does every day, and a removal that refused until it left the reflog would
/// teach `--force`.
pub(crate) fn own_state(tree: &Path) -> Option<OwnGit> {
    let answered = |args: &[&str]| answered(tree, args);
    let mut args = vec!["for-each-ref", "--format=%(refname)"];
    args.extend(OWN_REFS);
    let mut refs: Vec<String> = answered(&args)?
        .lines()
        .map(str::trim)
        .filter(|name| OWN_REFS.iter().any(|own| name.starts_with(own)))
        .map(str::to_owned)
        .collect();
    refs.sort();
    let admin = answered(&["rev-parse", "--absolute-git-dir"])?;
    let admin = Path::new(admin.trim());
    if !admin.is_absolute() {
        return None;
    }
    // Looked at, never read or followed: whatever is there is the folder's own.
    let config = match std::fs::symlink_metadata(admin.join("config.worktree")) {
        Ok(meta) => !(meta.is_file() && meta.len() == 0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => return None,
    };
    Some(OwnGit {
        refs,
        config,
        reflog_only: Vec::new(),
    })
}

/// `own`, the folder's [`own_state`], and the commits only the folder's HEAD reflog reaches,
/// or `None` where git would not say: what [`at_risk`] names, for Tidy and Discard.
fn own_git(tree: &Path, mut own: OwnGit) -> Option<OwnGit> {
    let answered = |args: &[&str]| answered(tree, args);
    let most = format!("--max-count={REFLOG_READ}");
    // A HEAD with no reflog at all (`core.logAllRefUpdates` off) has nothing in it; one there
    // that git will not read is not answered.
    let kept = git::run(tree, &["reflog", "exists", "HEAD"], git::READ).ok()?;
    let entries = if kept.ok() {
        answered(&["log", "--walk-reflogs", "--format=%H", &most, "HEAD"])?
    } else {
        String::new()
    };
    let mut seen: Vec<&str> = Vec::new();
    for sha in entries.lines().map(str::trim).filter(|sha| !sha.is_empty()) {
        if !seen.contains(&sha) {
            seen.push(sha);
        }
    }
    if entries.lines().count() >= REFLOG_READ {
        return None;
    }
    let reflog_only = if seen.is_empty() {
        Vec::new()
    } else {
        let named = format!("--max-count={}", super::NAMED + 1);
        // `--all` is every ref, this HEAD and every other worktree's, less the hidden refs that
        // keep a removed branch's commits (R-168): those are lost with the folder all the same.
        // `--exclude` is read only before the `--all` it narrows.
        let [removed, sent] = without_hidden_refs();
        let mut args = vec!["log", "--format=%h %s", &named];
        args.extend(seen.iter().copied());
        args.extend(["--not", &removed, &sent, "--all", "--"]);
        answered(&args)?.lines().map(str::to_owned).collect()
    };
    own.reflog_only = reflog_only;
    Some(own)
}

/// **All the git state only the worktree at `tree` keeps**, its `HEAD`'s history with it
/// ([`own_state`], [`own_git`]): `None` where git would not say.
pub(crate) fn only_here(tree: &Path) -> Option<OwnGit> {
    own_state(tree).and_then(|state| own_git(tree, state))
}

/// What removing `piece` would lose, read and nothing else. `Ok(None)` for a piece whose
/// folder is not there.
pub fn at_risk(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<Option<AtRisk>, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    let path = within_workspace(plane, ws, &path)?;
    clone_dir(plane, ws, repo)?;
    if path.symlink_metadata().is_err() {
        return Ok(None);
    }
    let branch = match head_of(&path) {
        Ok(Base::Branch(branch)) => Some(branch),
        _ => None,
    };
    let unmerged = unique_commits(&path, branch.as_deref())?;
    let own_state = own_state(&path);
    let (changes, ignored) = match uncommitted(&path) {
        Some((changes, ignored)) => (Some(changes), Some(ignored)),
        None => (None, None),
    };
    Ok(Some(AtRisk {
        changes,
        ignored,
        commits: match unmerged {
            Some(0) => Vec::new(),
            _ => commits_alone(&path, branch.as_deref()),
        },
        unmerged,
        branch,
        own: own_state.clone().and_then(|state| own_git(&path, state)),
        own_state,
    }))
}

/// **[`AtRisk::ignored`] alone**, read as [`at_risk`] reads it and with its checks, but by its one
/// `git status` and nothing else at_risk asks: the reading [`crate::measure::build_outputs`]
/// needs. `Ok(None)` for a piece whose folder is not there; `Ok(Some(None))` where git would not
/// say.
pub fn ignored(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<Option<Option<Vec<String>>>, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    let path = within_workspace(plane, ws, &path)?;
    clone_dir(plane, ws, repo)?;
    if path.symlink_metadata().is_err() {
        return Ok(None);
    }
    Ok(Some(uncommitted(&path).map(|(_, ignored)| ignored)))
}

/// What `git status` reports in `tree`: the uncommitted paths as it prints them, **each
/// untracked file by its own path** (`--untracked-files=all`; a new folder is not one line),
/// and apart from them the ignored ones (its `!! ` lines, without the mark). An ignored path is
/// listed as the rule that ignores it matches it (`--ignored=matching`): a folder ignored whole
/// is one entry (`target/`), and a file ignored by name is itself. `None` when git could not
/// say.
fn uncommitted(tree: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let seen = git::run(
        tree,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored=matching",
        ],
        git::READ,
    )
    .ok()?;
    if !seen.ok() {
        return None;
    }
    let (ignored, changes): (Vec<&str>, Vec<&str>) = seen
        .out
        .lines()
        .filter(|line| !line.trim().is_empty())
        .partition(|line| line.starts_with("!! "));
    Some((
        super::but_the_move(tree, changes.into_iter().map(str::to_owned).collect()),
        ignored
            .into_iter()
            .map(|line| line["!! ".len()..].to_owned())
            .collect(),
    ))
}

/// Deletes `branch` in `repo`'s clone **where its tip reached its recorded base, its upstream or
/// the clone's HEAD, and only then** ([`reached`], what `git branch -d` asked and the recorded
/// base besides), by the one delete function at that tip ([`drop_carried`]). Whether it went.
///
/// For a branch purlis cut whose folder has just been removed. A branch holding a commit that
/// is nowhere else stays, as ADR 0072 §4 says of every branch: deleting one that holds work is
/// git's and the forge's, never purlis's.
pub fn drop_if_merged(plane: &Path, ws: &str, repo: &str, branch: &str) -> bool {
    if name::branch_name_ok(branch).is_err() {
        return false;
    }
    let Ok(clone) = clone_dir(plane, ws, repo) else {
        return false;
    };
    let (Some(at), Some(id)) = (tip(plane, ws, repo, branch), removal_id()) else {
        return false;
    };
    reached(&clone, branch, &at)
        && drop_in_clone(&clone, branch, &at, id, &mut patiently()) == Dropped::Deleted
}

/// Where a branch's commits are kept once purlis deletes it: `refs/purlis/removed/<id>`, one
/// ref per removal, for Restore (design §3.4 step 13, D9.6). Only [`drop_carried`] and Restore
/// write it.
pub const REMOVED: &str = "refs/purlis/removed/";

/// **The hidden ref of the removal whose mark is `id`** (R-158): [`REMOVED`]`<id>`, derived
/// from the mark's id alone, on every platform, for the words that name it as well as for
/// Restore and expiry ([`crate::sweep::removed`]).
pub fn hidden_ref(id: ulid::Ulid) -> String {
    format!("{REMOVED}{id}")
}

/// **The hidden refs of the clone at `clone`**, each with the commit it is at (R-166): only a name
/// that is [`REMOVED`] and a mark's whole id as purlis writes it, and never a ref that points at
/// another, which purlis does not write.
#[cfg(unix)]
pub(crate) fn hidden_refs(clone: &Path) -> Result<Vec<(ulid::Ulid, String)>, String> {
    let listed = git::run(
        clone,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            REMOVED,
        ],
        git::READ,
    )
    .map_err(|why| why.to_string())?;
    if !listed.ok() {
        return Err(listed
            .err
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned());
    }
    let one = |line: &str| {
        let mut parts = line.split(' ');
        let (name, commit, points) = (parts.next()?, parts.next()?, parts.next()?);
        let id: ulid::Ulid = name.strip_prefix(REMOVED)?.parse().ok()?;
        (points.is_empty() && name == hidden_ref(id)).then(|| (id, commit.to_owned()))
    };
    Ok(listed.out.lines().filter_map(one).collect())
}

/// **Whether a branch, a remote's branch or a removal's hidden ref of the clone at `clone` holds
/// `commit`**, so git does not delete it. It answers for a folder that is already gone: what a
/// removal may lose is [`super::unique_commits`]'s, which counts no hidden ref (R-168). What
/// cannot be told is `false`.
pub(crate) fn a_ref_keeps(clone: &Path, commit: &str) -> bool {
    if !crate::finished::merged::whole_commit(commit) {
        return false;
    }
    git::run(
        clone,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            "--contains",
            commit,
            "refs/heads/",
            "refs/remotes/",
            REMOVED,
        ],
        git::READ,
    )
    .is_ok_and(|held| !held.ok() || held.out.trim().is_empty())
}

/// What [`drop_carried`] did with a branch (design §3.4 step 13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Deleted at the judged tip, its commit kept under [`REMOVED`]`<id>`; or already so.
    Deleted,
    /// Kept, and why, as a clause: "`lane` is open in another folder".
    Kept(String),
    /// Something else deleted it, and no hidden ref of this removal holds it.
    Gone,
    /// git's lock on the ref was held through every retry: the delete is still owed.
    Pending,
}

/// How long [`drop_carried`] waits between two tries of a held ref lock, in milliseconds, and
/// how many times: about 2 s in all (design §3.4 step 13).
const LOCK_WAIT_MS: u64 = 100;
const LOCK_WAITS: u32 = 20;

/// **The one delete function** (design §3.1, §3.4 step 13; D9.6, D10.4): every branch purlis
/// deletes, `branch` of `repo`'s clone, goes through here, and only at `judged`, the commit
/// [`tip`] read before the branch was judged as losing nothing. Which branches may go is the
/// caller's judgement (D9.1); this keeps them safe to delete:
///
/// - **open anywhere, kept**: any entry of `git worktree list` on the branch, the clone's own
///   checkout included, keeps it, as `git branch -D` would (`update-ref -d` would not);
/// - **both refs or neither**: one `git update-ref --stdin` transaction creates
///   [`REMOVED`]`<id>` at `judged` and deletes `refs/heads/<branch>` at `judged`, so a branch
///   moved since (a chat's commit amid the removal, #8048) keeps both refs as they are;
/// - **its config section** goes after the delete, as `git branch -D` takes it;
/// - **a held ref lock** (`<ref>.lock`) is waited on for about 2 s, then [`Dropped::Pending`].
///
/// Run again with the same `id` after it deleted, it answers [`Dropped::Deleted`] and writes
/// nothing. **Anything it cannot read keeps the branch.** The local branch only; a remote
/// branch is the forge's.
pub fn drop_carried(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    judged: &str,
    id: ulid::Ulid,
) -> Dropped {
    drop_carried_with(plane, ws, repo, branch, judged, id, &mut patiently())
}

/// The wait [`drop_carried`] gives a held ref lock: [`LOCK_WAIT_MS`] at a time, [`LOCK_WAITS`]
/// times, on the system's clock.
pub(crate) fn patiently() -> impl FnMut() -> bool {
    use crate::forge::budget::Time;
    let clock = crate::forge::budget::SystemClock::new();
    let mut waits = 0;
    move || {
        waits += 1;
        if waits > LOCK_WAITS {
            return false;
        }
        clock.wait_until(clock.monotonic() + LOCK_WAIT_MS);
        true
    }
}

/// **Deletes `branch` at `tip` by the one delete function, under a new removal's id**; whether
/// it went. For a caller with no removal of its own to name it by.
pub fn drop_at(plane: &Path, ws: &str, repo: &str, branch: &str, tip: &str) -> bool {
    removal_id()
        .is_some_and(|id| drop_carried(plane, ws, repo, branch, tip, id) == Dropped::Deleted)
}

/// `--exclude=refs/purlis/removed/*` and `--exclude=refs/purlis/sent-to/*`: what leaves the
/// hidden refs, and the notes of what a pool was sent ([`crate::codelink::SENT_TO`]), out of a
/// `--all` they are written **before** (R-168); after the `--all`, git excludes nothing.
pub fn without_hidden_refs() -> [String; 2] {
    [REMOVED, crate::codelink::SENT_TO].map(|hidden| format!("--exclude={hidden}*"))
}

/// **A removal's id** for [`drop_carried`]'s hidden ref: its mark's, inside [`under_mark`]
/// (R-060); else a new ULID at the system clock's time. `None` where no randomness could be
/// had, and the branch is then kept.
pub fn removal_id() -> Option<ulid::Ulid> {
    MARK.with(std::cell::Cell::get)
        .or_else(|| crate::sweep::mark_id(&crate::forge::budget::SystemClock::new()).ok())
}

/// **The mark of the removal running on this thread**, inside [`under_mark`]; `None` outside
/// one. What a path that clears a gone folder compares a folder's open marker with, so that a
/// removal's own work is never held by its own mark (A2.3, R-131).
pub fn current_mark() -> Option<ulid::Ulid> {
    MARK.with(std::cell::Cell::get)
}

thread_local! {
    /// The mark of the removal running on this thread, inside [`under_mark`].
    static MARK: std::cell::Cell<Option<ulid::Ulid>> = const { std::cell::Cell::new(None) };
}

/// **Runs `work` as the removal marked `id`** (R-060): a branch [`drop_at`] deletes in it is
/// kept under `refs/purlis/removed/<id>`, the hidden ref its Removed line's Restore reads.
pub fn under_mark<T>(id: ulid::Ulid, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<ulid::Ulid>);
    impl Drop for Restore {
        fn drop(&mut self) {
            MARK.with(|mark| mark.set(self.0));
        }
    }
    let _restore = Restore(MARK.with(|mark| mark.replace(Some(id))));
    work()
}

/// The commit the hidden ref of the removal `id` keeps, or `None` where there is none.
pub fn hidden_tip(plane: &Path, ws: &str, repo: &str, id: ulid::Ulid) -> Option<String> {
    let clone = clone_dir(plane, ws, repo).ok()?;
    let at = format!("{REMOVED}{id}^{{commit}}");
    git::run(&clone, &["rev-parse", "--verify", "-q", &at], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out.trim().to_owned())
        .filter(|sha| !sha.is_empty())
}

/// **Whether `branch`'s commit `tip` reached a branch it may be deleted against**: its recorded
/// base alone where one is recorded (D9.1, D10.4); for a branch with none, its upstream, else
/// the clone's HEAD, as git's `branch -d` asks. Asked at `tip`, never at whatever the branch is
/// at now. `false` wherever git does not answer "is an ancestor".
pub(crate) fn reached(clone: &Path, branch: &str, tip: &str) -> bool {
    let inside = |into: &str| {
        git::run(
            clone,
            &["merge-base", "--is-ancestor", tip, into],
            git::READ,
        )
        .is_ok_and(|seen| seen.ok())
    };
    match super::recorded_base_of(clone, branch) {
        super::RecordedBase::Base(base) => {
            return super::base_ref(clone, &base).is_some_and(|into| inside(&into));
        }
        // What cannot be read says nothing the branch reached (fail closed).
        super::RecordedBase::Unread => return false,
        super::RecordedBase::None => {}
    }
    let upstream = format!("{}@{{upstream}}", name::as_ref(branch));
    let has_upstream = git::run(
        clone,
        &["rev-parse", "--verify", "-q", &upstream],
        git::READ,
    )
    .is_ok_and(|seen| seen.ok());
    inside(if has_upstream { &upstream } else { "HEAD" })
}

/// [`drop_carried`], with `wait` called each time a ref lock is held: it waits, and says
/// whether to try again. The seam a test holds a lock through without waiting.
pub fn drop_carried_with(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    judged: &str,
    id: ulid::Ulid,
    wait: &mut dyn FnMut() -> bool,
) -> Dropped {
    match clone_dir(plane, ws, repo) {
        Ok(clone) => drop_in_clone(&clone, branch, judged, id, wait),
        Err(why) => Dropped::Kept(why.to_string()),
    }
}

/// [`drop_carried`] in the clone at `clone`, for a caller that holds the clone's path and not
/// the plane's names of it: the same function, by its one body.
pub(crate) fn drop_in_clone(
    clone: &Path,
    branch: &str,
    judged: &str,
    id: ulid::Ulid,
    wait: &mut dyn FnMut() -> bool,
) -> Dropped {
    // The transaction is git's input, one line per ref: a name or a tip that could carry a
    // second line, or a tip that is not a whole commit id, never reaches it.
    if name::branch_name_ok(branch).is_err() || branch.chars().any(char::is_whitespace) {
        return Dropped::Kept(format!("'{branch}' cannot be a branch's name"));
    }
    let whole = matches!(judged.len(), 40 | 64) && judged.chars().all(|c| c.is_ascii_hexdigit());
    if !whole {
        return Dropped::Kept(format!("`{branch}` was judged at no whole commit id"));
    }
    let heads = name::as_ref(branch);
    let hidden = format!("{REMOVED}{id}");
    loop {
        match open_in_a_folder(clone, &heads) {
            Ok(false) => {}
            Ok(true) => return Dropped::Kept(format!("`{branch}` is open in another folder")),
            Err(why) => return Dropped::Kept(why),
        }
        let (at, kept) = match two_refs(clone, &heads, &hidden) {
            Ok(both) => both,
            Err(why) => return Dropped::Kept(why),
        };
        match (at.as_deref(), kept.is_some()) {
            // Deleted before, by this removal: only its config may be left.
            (None, true) => {
                forget_branch_config(clone, branch);
                let_go_of_its_change(clone, branch);
                return Dropped::Deleted;
            }
            (None, false) => return Dropped::Gone,
            (Some(_), true) => {
                return Dropped::Kept(format!(
                    "`{branch}` is back, and {hidden} already holds a commit of it"
                ));
            }
            // At `judged` or not, the transaction below is what pins it.
            (Some(_), false) => {}
        }
        let transaction = format!("create {hidden} {judged}\ndelete {heads} {judged}\n");
        let ran = match git::run_with_input(
            clone,
            &["update-ref", "--stdin"],
            transaction.into_bytes(),
            git::READ,
        ) {
            Ok(ran) => ran,
            Err(why) => return Dropped::Kept(why.to_string()),
        };
        if ran.code == Some(0) {
            forget_branch_config(clone, branch);
            let_go_of_its_change(clone, branch);
            return Dropped::Deleted;
        }
        let said = String::from_utf8_lossy(&ran.err);
        if !said.contains(".lock': File exists") {
            // Read again on the next turn: a branch that moved under the transaction is said
            // so, and anything else keeps it with git's words.
            return match two_refs(clone, &heads, &hidden) {
                Ok((Some(at), None)) if at != judged => {
                    Dropped::Kept(format!("`{branch}` moved after it was judged"))
                }
                _ => Dropped::Kept(format!(
                    "git would not delete `{branch}`: {}",
                    said.lines().next().unwrap_or("").trim()
                )),
            };
        }
        if !wait() {
            return Dropped::Pending;
        }
    }
}

thread_local! {
    /// What the last delete on this thread let go of with its branch ([`let_go_of_its_change`]),
    /// until the removal takes it ([`take_let_go`]).
    static LET_GO: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// **The line naming the change the last [`Dropped::Deleted`] on this thread let go of** (#9505):
/// "Removed the empty change `<slug>` its start made", for the removal to show beside its
/// "Deleted branch" line; `None` when no change went.
pub fn take_let_go() -> Option<String> {
    LET_GO.with(std::cell::RefCell::take)
}

/// **The change a start wrote for `branch`, let go of with it** (#9505,
/// [`crate::change::started::let_go`]), where the clone at `clone` is a workspace's
/// (`<plane>/workspaces/<ws>/…/<repo>`, in either layout, as [`super::clone_folder`] names it).
/// A change that could not be let go of is logged: the branch is deleted all the same.
fn let_go_of_its_change(clone: &Path, branch: &str) {
    LET_GO.with(|kept| kept.replace(None));
    let named = |path: &Path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    };
    let Some(repo) = named(clone) else { return };
    // The workspace is the folder whose parent is `workspaces`, and the plane is above that.
    let Some((ws, plane)) = clone.ancestors().skip(1).find_map(|at| {
        let workspaces = at.parent()?;
        (named(workspaces).as_deref() == Some("workspaces"))
            .then(|| Some((named(at)?, workspaces.parent()?.to_path_buf())))
            .flatten()
    }) else {
        return;
    };
    // Only a workspace's own clone of that name: anything else is no start's.
    if super::clone_folder(&plane, &ws, &repo).ok().as_deref() != Some(clone) {
        return;
    }
    match crate::change::started::let_go(&plane, &ws, &repo, branch) {
        Ok(line) => LET_GO.with(|kept| kept.replace(line)),
        Err(why) => {
            tracing::warn!(
                "purlis: the change the start of {branch} wrote was left: {}",
                crate::shown::one_line(&why, 200)
            );
            None
        }
    };
}

/// Whether any folder of the clone at `clone`, the clone's own checkout included, is on the
/// branch whose full ref is `heads`; `Err` where git would not list them.
fn open_in_a_folder(clone: &Path, heads: &str) -> Result<bool, String> {
    let listed = super::walk::run(clone, &["worktree", "list", "--porcelain"], git::READ)
        .map_err(|why| why.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git would not list the folders of the clone: {}",
            listed.err.lines().next().unwrap_or("").trim()
        ));
    }
    Ok(listed
        .out
        .lines()
        .any(|line| line.strip_prefix("branch ") == Some(heads)))
}

/// The commits the refs `heads` and `hidden` are at, each `None` where it is not there; `Err`
/// where git would not say.
fn two_refs(
    clone: &Path,
    heads: &str,
    hidden: &str,
) -> Result<(Option<String>, Option<String>), String> {
    let listed = git::run(
        clone,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            heads,
            hidden,
        ],
        git::READ,
    )
    .map_err(|why| why.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git would not read the branch's refs: {}",
            listed.err.lines().next().unwrap_or("").trim()
        ));
    }
    // A pattern also matches the refs below it (`refs/heads/a/b` for `refs/heads/a`): only the
    // ref itself is read.
    let at = |name: &str| {
        listed.out.lines().find_map(|line| {
            let (sha, named) = line.split_once(' ')?;
            (named == name).then(|| sha.to_owned())
        })
    };
    Ok((at(heads), at(hidden)))
}

/// Takes the `branch.<branch>` section of the clone's config, as `git branch -D` does; one
/// already gone is nothing to do. A failure is logged: the branch is deleted all the same.
fn forget_branch_config(clone: &Path, branch: &str) {
    let section = format!("branch.{branch}");
    match git::run(clone, &["config", "--remove-section", &section], git::READ) {
        Ok(ran) if ran.ok() || ran.err.contains("no such section") => {}
        Ok(ran) => tracing::warn!(
            "purlis: the config of the deleted branch {branch} was left: {}",
            ran.err.lines().next().unwrap_or("").trim()
        ),
        Err(why) => {
            tracing::warn!("purlis: the config of the deleted branch {branch} was left: {why}");
        }
    }
}

/// The commit `branch` of `repo`'s clone is at, or `None` where git does not say.
pub fn tip(plane: &Path, ws: &str, repo: &str, branch: &str) -> Option<String> {
    name::branch_name_ok(branch).ok()?;
    let clone = clone_dir(plane, ws, repo).ok()?;
    let at = format!("{}^{{commit}}", name::as_ref(branch));
    git::run(&clone, &["rev-parse", "--verify", "-q", &at], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out.trim().to_owned())
        .filter(|sha| !sha.is_empty())
}

/// The commit the branch git records the folder `piece` of `repo` on is at, or `None`.
pub fn tip_of_piece(plane: &Path, ws: &str, repo: &str, piece: &str) -> Option<String> {
    let branch = super::list(plane, ws, repo)
        .ok()?
        .into_iter()
        .find(|p| p.piece == piece)?
        .branch?;
    tip(plane, ws, repo, &branch)
}

/// Whether a piece's branch has landed in the branch it was cut from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landed {
    /// Every commit of `branch` is in `base`.
    Yes { branch: String, base: String },
    /// Not its commits, but every file `branch` changed reads in `base` as the branch has it:
    /// squashed, rebased or picked in (#1472). git does not find it merged, so the branch
    /// itself is kept wherever it is taken away: it is the one place those commits are.
    Carried { branch: String, base: String },
    /// It holds commits `base` does not.
    No,
    /// purlis cannot say: the folder is gone, the piece is on another branch than `branch` or
    /// on none, the branch it was cut from was not recorded (or was a detached commit), or git
    /// did not answer. Never read as landed.
    Unknown,
}

/// Whether `branch`, the branch `piece` was cut on, has landed in the branch it was cut from
/// (`branch.<branch>.charterBase`, which [`super::add`] records).
///
/// **Asked of the branch purlis cut, never of whatever the piece is on now**: a piece whose
/// chat switched it to another branch is [`Landed::Unknown`], and is left alone.
pub fn landed(plane: &Path, ws: &str, repo: &str, piece: &str, branch: &str) -> Landed {
    let Ok(()) = relocation_refusal(plane) else {
        return Landed::Unknown;
    };
    let Ok(path) = path_for(plane, ws, repo, piece)
        .and_then(|path| within_workspace(plane, ws, &path).map_err(Refusal::from))
    else {
        return Landed::Unknown;
    };
    let Ok(clone) = clone_dir(plane, ws, repo) else {
        return Landed::Unknown;
    };
    if path.symlink_metadata().is_err() || name::branch_name_ok(branch).is_err() {
        return Landed::Unknown;
    }
    match head_of(&path) {
        Ok(Base::Branch(on)) if on == branch => {}
        _ => return Landed::Unknown,
    }
    landed_in_clone(&clone, branch)
}

/// **Whether `branch` of `repo`, a branch purlis cut, has landed in the branch it was cut
/// from**, read from the clone alone, as [`landed`] reads a piece's branch once it has found the
/// piece on it: for a branch whose folder is gone (#5439). [`Landed::Unknown`] where the branch
/// it was cut from was not recorded, so for a branch purlis did not cut.
pub fn branch_landed(plane: &Path, ws: &str, repo: &str, branch: &str) -> Landed {
    let Ok(()) = relocation_refusal(plane) else {
        return Landed::Unknown;
    };
    let Ok(clone) = clone_dir(plane, ws, repo) else {
        return Landed::Unknown;
    };
    if name::branch_name_ok(branch).is_err() {
        return Landed::Unknown;
    }
    landed_in_clone(&clone, branch)
}

/// [`landed`]'s reading of `branch` against its recorded base, in `clone`.
fn landed_in_clone(clone: &Path, branch: &str) -> Landed {
    let clone = clone.to_path_buf();
    // `--get-all`, for `merge`'s reason: a key holding two values is somebody else choosing.
    let Ok(recorded) = git::run(
        &clone,
        &["config", "--get-all", &base_key(branch)],
        git::READ,
    ) else {
        return Landed::Unknown;
    };
    let values: Vec<&str> = recorded
        .out
        .lines()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    let [base] = values.as_slice() else {
        return Landed::Unknown;
    };
    if base.starts_with(DETACHED_PREFIX) || name::branch_name_ok(base).is_err() {
        return Landed::Unknown;
    }
    // A base the clone has no ref of is no answer, as git's `merge-base` failing on it was.
    let Some(into) = super::base_ref(&clone, base) else {
        return Landed::Unknown;
    };
    let asked = git::run(
        &clone,
        &["merge-base", "--is-ancestor", &name::as_ref(branch), &into],
        git::READ,
    );
    match asked {
        // Exit 0 is "is an ancestor" and 1 is "is not"; anything else is git not answering.
        Ok(seen) if seen.ok() => Landed::Yes {
            branch: branch.to_owned(),
            base: (*base).to_owned(),
        },
        // Not by its commits: squashed, rebased or picked into the base, which git cannot
        // see by ancestry. Asked of the files instead (#1472).
        Ok(seen) if seen.code == Some(1) => {
            let carried = || Landed::Carried {
                branch: branch.to_owned(),
                base: (*base).to_owned(),
            };
            if carried_in(&clone, branch, base) == Some(true) {
                return carried();
            }
            // Squashed into the base's remote branch, which the clone has fetched while its
            // own base was left behind (#3879): a squash merge on the forge, its branch
            // deleted there and pruned here, is carried as much as one in the base itself.
            match super::fresh::upstream_of(&clone, base, &name::as_ref(base)) {
                Ok(Some(upstream))
                    if carried_in_refs(&clone, &name::as_ref(branch), &upstream) == Some(true) =>
                {
                    carried()
                }
                _ => Landed::No,
            }
        }
        _ => Landed::Unknown,
    }
}

/// **Whether the change of `branch`, the branch `piece` is on, is in history** (#4237): one
/// commit of the branch it was cut from, of that branch's upstream or of `origin`'s default
/// branch makes all of it ([`patch_landed`]). For a removal someone asked for, which keeps the
/// branch: [`landed`] stays stricter, since on its word a folder goes with nobody asking. It
/// asks even where the recorded base is gone, as a stacked branch's is once its stack landed.
pub fn change_in_history(plane: &Path, ws: &str, repo: &str, piece: &str, branch: &str) -> bool {
    if relocation_refusal(plane).is_err() || name::branch_name_ok(branch).is_err() {
        return false;
    }
    let Ok(path) = path_for(plane, ws, repo, piece)
        .and_then(|path| within_workspace(plane, ws, &path).map_err(Refusal::from))
    else {
        return false;
    };
    let Ok(clone) = clone_dir(plane, ws, repo) else {
        return false;
    };
    if !matches!(head_of(&path), Ok(Base::Branch(on)) if on == branch) {
        return false;
    }
    let recorded = answered(&clone, &["config", "--get-all", &base_key(branch)]);
    let recorded: Vec<&str> = recorded
        .iter()
        .flat_map(|out| out.lines())
        .map(str::trim)
        .collect();
    let base = match recorded.as_slice() {
        [base] if !base.starts_with(DETACHED_PREFIX) && name::branch_name_ok(base).is_ok() => {
            Some(*base)
        }
        _ => None,
    };
    landed_in_history(&clone, branch, base).is_some()
}

/// The branch `branch`'s whole change landed in, by [`patch_landed`]: `base` as the clone has
/// it, its upstream, or the default branch of `origin`. `None` where it is in none of them.
fn landed_in_history(clone: &Path, branch: &str, base: Option<&str>) -> Option<String> {
    let mut into: Vec<String> = Vec::new();
    if let Some(base) = base {
        into.extend(super::base_ref(clone, base));
        if let Ok(Some(upstream)) = super::fresh::upstream_of(clone, base, &name::as_ref(base)) {
            into.push(upstream);
        }
    }
    if let Some(default) = answered(
        clone,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    ) {
        into.push(default.trim().to_owned());
    }
    into.dedup();
    let branch = name::as_ref(branch);
    into.into_iter()
        .find(|target| patch_landed(clone, &branch, target) == Some(true))
}

/// The flags of every diff [`patch_landed`] reads: no filter, no external program, no rename
/// guess, and no setting that hides a submodule's commit.
const PLAIN_DIFF: [&str; 5] = [
    "--no-renames",
    "--no-ext-diff",
    "--no-textconv",
    "--ignore-submodules=none",
    // `diff.submodule=log` prints a line at which `git patch-id` stops reading.
    "--submodule=short",
];

/// **Whether one commit in `target`'s history since `branch` parted from it makes `branch`'s
/// whole change, line for line** (#4237): what a squash merge leaves, and still there after
/// `target` changes those files again, where [`carried_in`] stops finding it. `None` where git
/// did not answer, and every doubt is not landed:
///
/// - The ids are `git patch-id --verbatim`'s: `--stable` ignores whitespace, so a later commit
///   that only reformats would read as already landed. A commit made after the merge changes
///   the whole change, so it is not found.
/// - A change holding a binary file or bytes that are not text is never found: its diff does
///   not say what it holds, and `git patch-id` reads a line only up to a NUL.
/// - It says the change was once made there, not that it still reads so: a squash reverted
///   since is found. The branch stays wherever this lets a folder go, and what is said of it
///   says as much.
/// - A branch whose commits come to no change has no id, and is not found.
fn patch_landed(clone: &Path, branch: &str, target: &str) -> Option<bool> {
    let read = |args: &[&str]| answered(clone, args);
    let parted = read(&["merge-base", branch, target])?;
    let parted = parted.trim();
    let diff = |how: &[&str]| {
        let mut args = vec!["diff"];
        args.extend(how);
        args.extend(PLAIN_DIFF);
        args.extend([parted, branch, "--"]);
        read(&args)
    };
    if diff(&["--numstat"])?
        .lines()
        .any(|line| line.starts_with("-\t-\t"))
    {
        return Some(false);
    }
    let own = diff(&["--no-color"])?;
    if own.contains(['\0', char::REPLACEMENT_CHARACTER]) {
        return Some(false);
    }
    let names = diff(&["--name-only", "-z"])?;
    let Some(first) = names.split('\0').find(|name| !name.is_empty()) else {
        return Some(false);
    };
    let ids_of = |patches: String| -> Option<Vec<String>> {
        let seen = git::run_with_input(
            clone,
            &["patch-id", "--verbatim"],
            patches.into_bytes(),
            git::READ,
        )
        .ok()
        .filter(|run| run.code == Some(0))?;
        Some(
            String::from_utf8_lossy(&seen.out)
                .lines()
                .filter_map(|line| line.split(' ').next())
                .map(str::to_owned)
                .collect(),
        )
    };
    let own = ids_of(own)?;
    let [own] = own.as_slice() else {
        return Some(false);
    };
    // Only the commits touching one file of the change: any commit making all of it does, and
    // a long history is not read whole. `--full-diff` still gives each commit's whole change.
    let range = format!("{parted}..{target}");
    let path = format!(":(literal){first}");
    let mut args = vec![
        "log",
        "--no-merges",
        "--format=commit %H",
        "-p",
        "--full-diff",
        "--no-color",
    ];
    args.extend(PLAIN_DIFF);
    args.extend([range.as_str(), "--", path.as_str()]);
    let candidates = read(&args)?;
    Some(ids_of(candidates)?.iter().any(|id| id == own))
}

/// **Whether the change `commit` makes is in `target` under other commits**: made whole by one
/// commit there ([`patch_landed`]), or every file it changed reading the same there
/// ([`carried_in_refs`]). What a squash merge leaves, or a branch sent as one commit.
///
/// Asked before the clone itself is deleted, of a ref a remote holds (#11201), so every doubt is
/// no. A commit whose whole change comes to nothing, as work made and then reverted, is no: its
/// commits are the only place that work is.
pub(crate) fn work_is_in(clone: &Path, commit: &str, target: &str) -> bool {
    let changes_something = || {
        let parted = answered(clone, &["merge-base", commit, target])?;
        let mut args = vec!["diff", "--name-only"];
        args.extend(PLAIN_DIFF);
        args.extend([parted.trim(), commit, "--"]);
        answered(clone, &args).map(|names| !names.trim().is_empty())
    };
    changes_something() == Some(true)
        && (carried_in_refs(clone, commit, target) == Some(true)
            || patch_landed(clone, commit, target) == Some(true))
}

/// **Whether `base` holds, file by file, everything `branch` changed**, though not its commits:
/// what a squash merge, a rebase or a picked commit leaves. `None` where git did not answer.
///
/// Every path the branch changed since it parted from the base must read the same in the base
/// as at the branch's tip ([`carried`]). Two reads of names, and no file is read through a
/// filter or an external diff. A base that changed one of those files again since is not
/// found carried, so the branch is kept: never a false "merged".
///
/// **This lets a folder go, never a commit** ([`Landed::Carried`]): the folder is taken away
/// and the branch stays, an ordinary branch of the repo, since git does not find it merged.
pub(crate) fn carried_in(clone: &Path, branch: &str, base: &str) -> Option<bool> {
    carried_in_refs(clone, &name::as_ref(branch), &super::base_ref(clone, base)?)
}

/// [`carried_in`], for two full refs: the base may be a remote-tracking branch (#3879).
fn carried_in_refs(clone: &Path, branch: &str, base: &str) -> Option<bool> {
    let (branch, base) = (branch.to_owned(), base.to_owned());
    let parted = git::run(clone, &["merge-base", &branch, &base], git::READ)
        .ok()
        .filter(git::Run::ok)?;
    let parted = parted.line().to_owned();
    if parted.is_empty() {
        return None;
    }
    let names = |from: &str, to: &str| -> Option<Vec<String>> {
        let seen = git::run(
            clone,
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                // A repo's own settings may hide a change of a submodule's commit (#1472).
                "--ignore-submodules=none",
                from,
                to,
                "--",
            ],
            git::READ,
        )
        .ok()
        .filter(git::Run::ok)?;
        Some(
            seen.out
                .split('\0')
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    };
    let changed = names(&parted, &branch)?;
    let differs = names(&branch, &base)?;
    Some(carried(&changed, &differs))
}

/// Whether a branch that changed the paths `changed` is carried by a base that differs from
/// its tip only in the paths `differs`: none of the paths it changed reads otherwise there.
fn carried(changed: &[String], differs: &[String]) -> bool {
    let differs: std::collections::HashSet<&str> = differs.iter().map(String::as_str).collect();
    !changed.iter().any(|path| differs.contains(path.as_str()))
}

#[cfg(test)]
mod tests {
    use super::carried;

    #[test]
    fn a_clone_whose_folders_git_will_not_list_keeps_the_branch() {
        // drop_in_clone's first read: `git worktree list` failing is not "open nowhere".
        let dir = tempfile::tempdir().unwrap();
        let clone = dir.path();
        assert!(crate::testgit::run(clone, &["init", "-q", "-b", "main", "."]).ok());
        let commit = [
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a",
        ];
        assert!(crate::testgit::run(clone, &commit).ok());
        assert!(crate::testgit::run(clone, &["branch", "lane"]).ok());
        let tip = crate::testgit::run(clone, &["rev-parse", "lane"])
            .out
            .trim()
            .to_owned();
        std::fs::write(clone.join(".git/HEAD"), "bogus\n").unwrap();

        let answer = super::drop_in_clone(
            clone,
            "lane",
            &tip,
            ulid::Ulid::from_parts(1_780_000_000_000, 7),
            &mut || false,
        );

        let super::Dropped::Kept(why) = &answer else {
            panic!("{answer:?}");
        };
        assert!(why.contains("would not list the folders"), "{why}");
        assert!(clone.join(".git/refs/heads/lane").is_file());
    }

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_base_that_reads_as_the_branch_in_every_file_it_changed_carries_it() {
        // Squashed: the base differs from the branch's tip only where others worked.
        assert!(carried(&paths(&["src/a.rs", "b.md"]), &paths(&["c.txt"])));
        // Nothing differs at all: the base is the branch's tree.
        assert!(carried(&paths(&["src/a.rs"]), &[]));
    }

    #[test]
    fn one_file_the_branch_changed_that_reads_otherwise_in_the_base_is_not_carried() {
        // Not merged, or merged and changed again since: kept either way.
        assert!(!carried(
            &paths(&["src/a.rs", "b.md"]),
            &paths(&["c.txt", "b.md"])
        ));
    }
}
