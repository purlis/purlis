// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's work tree, moved with the chat** (#2048): where a chat moves between the desktop
//! and a runner, the work tree of each clone it works in goes with it, its branch, its commits
//! and its uncommitted work, and the device it leaves keeps its copy as it was.
//!
//! **What both ends agreed on is kept** as `refs/purlis/moved/<branch>` ([`MOVED`]) in each
//! repository: a snapshot commit ([`work_of`]) of the work tree as one end sent it and the other
//! took it. A work tree is taken over only where nothing was done in it since ([`take_over`]):
//! it is still on that commit, with that work. One that has no such record is taken over only
//! where it has nothing uncommitted and every commit it is on is in what comes. Anything else is
//! refused whole, in a sentence, and nothing of the repository is changed: the chat stays where
//! it was, and the work the other device would have written over is kept.
//!
//! **How the work tree is moved**: git's own two-tree `read-tree -m -u`, from what was agreed to
//! what comes, with no attribute of the work tree read (so no filter it names runs) and no
//! submodule reached; then the branch is moved to the commit that comes, and the index to that
//! commit, so the work that came is uncommitted work again, as it was where it came from.

use std::path::Path;

use super::{
    HEADS, Ref, Refused, SNAPSHOTS, an_oid, carried, commit_work, empty_tree, git_failed,
    not_allowed, run, work_tree,
};

/// Where what both ends agreed of a branch's work tree is kept, in a repository either end holds.
pub const MOVED: &str = "refs/purlis/moved/";

/// Where a transfer's refs wait while a work tree is taken over (never carried).
const INCOMING: &str = "refs/purlis/incoming/";

/// **A branch sent to run on a runner** (#9608), by the commit it was sent at, in the desktop's
/// clone: what [`bring_home`] may fast-forward.
pub const AT_RUNNER: &str = "refs/purlis/at-runner/";

/// [`AT_RUNNER`] once the chat that ran there has ended: the branch may be moved once more.
pub const RAN_AT_RUNNER: &str = "refs/purlis/ran-at-runner/";

/// **What this desktop sent to a pool** (#9793), each commit under its own name: the base a fetch
/// back from there leaves out, where nothing came back from it yet. It moves no branch, and no
/// reading of what is safe to delete counts it.
pub const SENT_TO: &str = "refs/purlis/sent-to/";

/// The most commits one send notes. A send names the branch it is for, and seldom more.
const MOST_NOTED: usize = 64;

/// **Notes the branches a send to pool `pool` carried**, `refs`, as this desktop named them, once
/// it landed ([`SENT_TO`]): a fetch from a pool offers only what was sent there. A note an
/// earlier send left is dropped only where a new one reaches its commit, so no base goes while
/// work made on it may still be there.
pub fn note_sent(repo: &Path, pool: &str, refs: &[Ref]) -> Result<(), Refused> {
    if !super::pool_ok(pool) {
        return Err(not_allowed(format!("{pool} is no name a pool can have")));
    }
    let under = format!("{SENT_TO}{pool}/");
    let mut oids: Vec<&str> = refs
        .iter()
        .filter(|one| one.name.starts_with(HEADS) && an_oid(&one.oid))
        .map(|one| one.oid.as_str())
        .collect();
    oids.sort_unstable();
    oids.dedup();
    oids.truncate(MOST_NOTED);
    if oids.is_empty() {
        return Ok(());
    }
    // Named by commit, so no two names can conflict, as branches `a` and `a/b` would.
    let updates: String = oids
        .iter()
        .map(|oid| format!("update {under}{oid} {oid}\n"))
        .collect();
    let ran = super::git::run_with_input(
        repo,
        &["update-ref", "--stdin"],
        updates.into_bytes(),
        super::git::READ,
    )
    .map_err(super::git_missing)?;
    if ran.code != Some(0) {
        return Err(Refused::Git(format!(
            "git could not note what the pool was sent: {}",
            String::from_utf8_lossy(&ran.err).trim()
        )));
    }
    for oid in oids {
        let own = format!("{under}{oid}");
        let merged = run(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname)",
                &format!("--merged={oid}"),
                &under,
            ],
        )?;
        let reached: Vec<String> = merged
            .out
            .lines()
            .filter(|name| *name != own)
            .map(str::to_owned)
            .collect();
        retire_runs(repo, &reached);
    }
    Ok(())
}

/// **Pool `pool` is forgotten**: the clone at `repo` keeps no note of what it was sent, so a pool
/// added again under its name is offered nothing.
pub fn forget_sent(repo: &Path, pool: &str) -> Result<(), Refused> {
    if super::pool_ok(pool) {
        let noted = super::refs_under(repo, &[&format!("{SENT_TO}{pool}/")])?;
        retire_runs(
            repo,
            &noted.into_iter().map(|one| one.name).collect::<Vec<_>>(),
        );
    }
    Ok(())
}

/// **What came back from a pool forgotten since** (#9793): a branch of `refs/remotes/<pool>/`
/// that no local branch reached as the pool was forgotten, kept as
/// `refs/purlis/left/<pool>/<forget>/<branch>`. No fetch offers it to any pool.
pub const LEFT: &str = "refs/purlis/left/";

/// One branch kept from a pool forgotten since ([`LEFT`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftBehind {
    /// The pool it came back from.
    pub pool: String,
    /// The forget that kept it, a ULID: two forgets of one pool's name keep theirs apart.
    pub forget: String,
    /// The branch as the pool named it, its commit, and what it has that this machine does not.
    pub on: super::OnARunner,
}

/// **Pool `pool` is forgotten in the clone at `repo`**: its notes ([`SENT_TO`]), its marks
/// ([`AT_RUNNER`], [`RAN_AT_RUNNER`]), its runner's turns and the branches that came back from it
/// go, and each branch whose commit neither a local branch nor an earlier forget of the name
/// reaches is kept under [`LEFT`]. Answers those kept.
///
/// Where the clone has a remote of the pool's own name, `refs/remotes/<pool>/` is the remote's,
/// and nothing of it is touched. All of it is one git transaction: a branch a fetch moved since
/// it was read fails the whole of it, and nothing is lost.
pub fn forget_pool(repo: &Path, pool: &str) -> Result<Vec<String>, Refused> {
    // A pool's own name holds no `/`: a chat's fresh runner's, which does, is no pool to forget.
    if pool.contains('/') || !super::pool_ok(pool) || !super::a_repository(repo) {
        return Ok(Vec::new());
    }
    let mut updates = String::new();
    for mark in super::refs_under(
        repo,
        &[
            &format!("{AT_RUNNER}{pool}/"),
            &format!("{RAN_AT_RUNNER}{pool}/"),
            &format!("{SENT_TO}{pool}/"),
            &crate::files::turns::copies_of(pool),
        ],
    )? {
        updates.push_str(&format!("delete {} {}\n", mark.name, mark.oid));
    }
    let mut kept = Vec::new();
    if !super::a_remote_of(repo, pool) {
        let came = format!("refs/remotes/{pool}/");
        let forget = ulid::Ulid::generate().to_string();
        for one in super::refs_under(repo, &[&came])? {
            let Some(branch) = one.name.strip_prefix(&came) else {
                continue;
            };
            if !already_kept(repo, pool, &one.oid)? {
                updates.push_str(&format!(
                    "create {LEFT}{pool}/{forget}/{branch} {}\n",
                    one.oid
                ));
                kept.push(branch.to_owned());
            }
            updates.push_str(&format!("delete {} {}\n", one.name, one.oid));
        }
    }
    if updates.is_empty() {
        return Ok(kept);
    }
    let ran = super::git::run_with_input(
        repo,
        &["update-ref", "--stdin"],
        updates.into_bytes(),
        super::git::READ,
    )
    .map_err(super::git_missing)?;
    if ran.code != Some(0) {
        return Err(Refused::Git(format!(
            "git could not forget what came back from {pool}: {}",
            String::from_utf8_lossy(&ran.err).trim()
        )));
    }
    Ok(kept)
}

/// Whether commit `oid` is kept in `repo` with no copy: a local branch reaches it, or what an
/// earlier forget of `pool`'s name kept does.
fn already_kept(repo: &Path, pool: &str, oid: &str) -> Result<bool, Refused> {
    let ran = run(
        repo,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            &format!("--contains={oid}"),
            HEADS,
            &format!("{LEFT}{pool}/"),
        ],
    )?;
    if !ran.ok() {
        return Err(git_failed(
            "read which branches reach a pool's branch",
            &ran,
        ));
    }
    Ok(!ran.out.trim().is_empty())
}

/// **What [`forget_pool`] kept in the clone at `repo`**, each with the pool it came from and
/// what it has that this machine's branch of its name, or what is checked out, does not.
pub fn left_by_pools_forgotten(repo: &Path) -> Vec<LeftBehind> {
    if !super::a_repository(repo) {
        return Vec::new();
    }
    let Ok(kept) = super::refs_under(repo, &[LEFT]) else {
        return Vec::new();
    };
    kept.into_iter()
        .filter_map(|one| {
            let (pool, rest) = one.name.strip_prefix(LEFT)?.split_once('/')?;
            let (forget, branch) = rest.split_once('/')?;
            let (pool, forget, branch) = (pool.to_owned(), forget.to_owned(), branch.to_owned());
            Some(LeftBehind {
                pool,
                forget,
                on: super::on_a_runner_as(repo, branch, one)?,
            })
        })
        .collect()
}

/// Marks `branch` of the clone at `repo` as sent to run on pool `pool`'s runner
/// ([`AT_RUNNER`]).
pub fn sent_to_run(repo: &Path, pool: &str, branch: &str) -> Result<(), Refused> {
    carried(&format!("{HEADS}{branch}"))?;
    let at = commit_of(repo, &format!("{HEADS}{branch}"))?;
    // It runs on this pool alone now: a mark for another, or one a run ended on, goes.
    forget_run(repo, branch)?;
    let mark = format!("{AT_RUNNER}{pool}/{branch}");
    let ran = run(repo, &["update-ref", &mark, &at])?;
    if !ran.ok() {
        return Err(git_failed("note that the branch runs on a runner", &ran));
    }
    Ok(())
}

/// Each mark of `branch` in `repo`, with the pool it names: running there, or ended.
fn marks_of(repo: &Path, branch: &str) -> Result<Vec<(String, String)>, Refused> {
    Ok(super::refs_under(repo, &[AT_RUNNER, RAN_AT_RUNNER])?
        .into_iter()
        .filter_map(|one| {
            let under = one
                .name
                .strip_prefix(AT_RUNNER)
                .or_else(|| one.name.strip_prefix(RAN_AT_RUNNER))?;
            // A pool's name holds no `/`, so the branch is all that follows the first.
            let (pool, of) = under.split_once('/')?;
            (of == branch).then(|| (one.name.clone(), pool.to_owned()))
        })
        .collect())
}

/// **The chat standing in `cwd`, a branch folder of the project at `root`, has ended**: the
/// branch sent from there is brought up to its runner's at most once more. Nothing is done for
/// any other folder.
pub fn run_ended(root: &Path, cwd: &Path) -> Result<(), Refused> {
    let Some(at) = crate::worktree::locate(root, cwd) else {
        return Ok(());
    };
    let Ok(clone) = crate::repofolder::folder(root, &at.workspace, &at.repo) else {
        return Ok(());
    };
    // The branch it is on, and the one the folder is named after: a folder left mid-rebase, on
    // no branch or already removed still ends the branch it was cut for.
    let on = crate::worktree::path_for(root, &at.workspace, &at.repo, &at.piece)
        .ok()
        .and_then(|tree| super::current_branch(&tree));
    for branch in on.iter().chain([&at.piece]) {
        for (name, pool) in marks_of(&clone, branch)? {
            if !name.starts_with(AT_RUNNER) {
                continue;
            }
            let ended = format!("{RAN_AT_RUNNER}{pool}/{branch}");
            let at = commit_of(&clone, &name)?;
            // The running mark goes first: a failure between the two leaves the branch
            // unmoved, never one that every later fetch moves.
            let gone = run(&clone, &["update-ref", "-d", &name])?;
            if !gone.ok() {
                return Err(git_failed("note that the branch's run ended", &gone));
            }
            let ran = run(&clone, &["update-ref", &ended, &at])?;
            if !ran.ok() {
                return Err(git_failed("note that the branch's run ended", &ran));
            }
        }
    }
    Ok(())
}

/// **What one fetch every runner of pool `pool` answers spends** in the clone at `repo`: the
/// moves still owed to ended runs, and what it was sent ([`SENT_TO`]), which what came back
/// stands for from then on. Listed before any of its runners is asked for code: a chat that ends,
/// or a send that lands, while they answer keeps its own.
pub fn ended_runs(repo: &Path, pool: &str) -> Result<Vec<String>, Refused> {
    Ok(super::refs_under(
        repo,
        &[
            &format!("{RAN_AT_RUNNER}{pool}/"),
            &format!("{SENT_TO}{pool}/"),
        ],
    )?
    .into_iter()
    .map(|mark| mark.name)
    .collect())
}

/// **What [`ended_runs`] listed is spent**, once every runner of the pool has answered and
/// [`bring_home`] has had its look, whether or not anything moved.
pub fn retire_runs(repo: &Path, ended: &[String]) {
    for name in ended {
        let _ = run(repo, &["update-ref", "-d", name]);
    }
}

/// **`branch` of the clone at `repo` runs on no runner that may move it here.**
pub fn forget_run(repo: &Path, branch: &str) -> Result<(), Refused> {
    for (name, _) in marks_of(repo, branch)? {
        let _ = run(repo, &["update-ref", "-d", &name]);
    }
    Ok(())
}

/// **The commits made on a runner come onto the branch here** (#9608): each branch sent to run
/// there ([`AT_RUNNER`]) whose fetched `refs/remotes/<pool>/<branch>` is ahead of it is fast
/// forwarded with its branch folder's work tree, moved as [`take_over`] moves one. The caller
/// asks only for a runner shown to be the person's own (the ruling of 2026-10-27).
///
/// **What is not moved stays under `refs/remotes/<pool>/`**, for the person to look at: a branch
/// no work tree here is on; one with a commit or a change of its own, staged or not; and one
/// whose commits change what runs or is read as settings here, or add a link ([`to_watch`]).
/// One branch that cannot move holds no other back. Answers the branches that moved.
pub fn bring_home(repo: &Path, scratch: &Path, pool: &str) -> Result<Vec<String>, Refused> {
    let mut moved = Vec::new();
    for prefix in [AT_RUNNER, RAN_AT_RUNNER] {
        let under = format!("{prefix}{pool}/");
        for mark in super::refs_under(repo, &[&under])? {
            let Some(branch) = mark.name.strip_prefix(&under) else {
                continue;
            };
            match come_home(repo, scratch, pool, branch, &mark.name) {
                Ok(true) => moved.push(branch.to_owned()),
                Ok(false) => {}
                Err(why) => {
                    tracing::warn!("purlis: {branch} was not brought up to {pool}'s: {why}");
                }
            }
        }
    }
    Ok(moved)
}

/// [`bring_home`] of the one `branch`, noted as `note`: whether it moved.
fn come_home(
    repo: &Path,
    scratch: &Path,
    pool: &str,
    branch: &str,
    note: &str,
) -> Result<bool, Refused> {
    let to = format!("{HEADS}{branch}");
    let Some(here) = held(repo, &to)? else {
        // The branch is gone here, and its note with it.
        let _ = run(repo, &["update-ref", "-d", note]);
        return Ok(false);
    };
    let Some(there) = held(repo, &format!("refs/remotes/{pool}/{branch}"))? else {
        return Ok(false);
    };
    if there == here || !ancestor(repo, &here, &there) {
        return Ok(false);
    }
    // A branch no work tree is on may yet be one a rebase holds, so it is not moved either.
    let Some(tree) = crate::worktree::fresh::checked_out_in(repo, branch)
        .map_err(|why| Refused::Git(why.in_window()))?
    else {
        return Ok(false);
    };
    let staged = run(&tree, &["diff", "--cached", "--quiet", "HEAD"])?;
    if !staged.ok() {
        return Ok(false);
    }
    // Uncommitted work in it keeps it where it is.
    let Ok(from) = agreed_tree(&tree, scratch, &[], &there) else {
        return Ok(false);
    };
    let to_tree = tree_of(&tree, &there)?;
    if !to_watch(&tree, &from, &to_tree).is_empty()
        || takes_away_what_runs_here(&tree, &from, &to_tree)?
    {
        tracing::info!(
            "purlis: {branch} was left where it is: {pool}'s commits change files that run here"
        );
        return Ok(false);
    }
    // git writes over an ignored file without a word, so one in the way keeps the branch too.
    if something_is_in_the_way(&tree, &from, &to_tree)? {
        tracing::info!(
            "purlis: {branch} was left where it is: {pool}'s commits add a file already here"
        );
        return Ok(false);
    }
    let kept = IndexKept::of(&tree, scratch)?;
    move_tree(&tree, &from, &to_tree, &to, &there, || kept.put_back())?;
    Ok(true)
}

/// Whether moving `repo`'s work tree from tree `from` to tree `to` would delete a file that
/// runs or is read as settings here: its going changes what runs as much as its coming.
fn takes_away_what_runs_here(repo: &Path, from: &str, to: &str) -> Result<bool, Refused> {
    Ok(named_by(repo, "D", from, to)?
        .split('\0')
        .any(|path| !path.is_empty() && runs_here(path)))
}

/// The paths `diff-tree` names between trees `from` and `to` as changed the way `filter` says.
fn named_by(repo: &Path, filter: &str, from: &str, to: &str) -> Result<String, Refused> {
    let ran = run(
        repo,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            &format!("--diff-filter={filter}"),
            "--name-only",
            from,
            to,
        ],
    )?;
    if !ran.ok() {
        return Err(git_failed("list what would change", &ran));
    }
    Ok(ran.out)
}

/// Whether moving `repo`'s work tree from tree `from` to tree `to` would add a file where
/// something already is, or under something that is no folder.
fn something_is_in_the_way(repo: &Path, from: &str, to: &str) -> Result<bool, Refused> {
    let added = named_by(repo, "A", from, to)?;
    Ok(added
        .split('\0')
        .filter(|path| !path.is_empty())
        .any(|path| {
            let path = Path::new(path);
            std::fs::symlink_metadata(repo.join(path)).is_ok()
                || path.ancestors().skip(1).any(|above| {
                    !above.as_os_str().is_empty()
                        && std::fs::symlink_metadata(repo.join(above))
                            .is_ok_and(|meta| !meta.is_dir())
                })
        }))
}

/// **A work tree as it is now**: the branch it is on, the commit, and a snapshot commit of its
/// work, made whether or not anything is uncommitted, whose parent is that commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// The branch's short name.
    pub branch: String,
    pub head: String,
    pub snapshot: String,
}

/// **`tree`'s work as it is now**, less `leave_out` and what a snapshot never carries
/// ([`super::snapshot_leaving`]). A work tree on no branch is refused in a sentence.
pub fn work_of(tree: &Path, scratch: &Path, leave_out: &[String]) -> Result<Work, Refused> {
    let branch = super::current_branch(tree).ok_or_else(|| {
        not_allowed(format!(
            "{} is on no branch, so its work was not moved",
            tree.display()
        ))
    })?;
    carried(&format!("{HEADS}{branch}"))?;
    let head = commit_of(tree, "HEAD")?;
    let written = match work_tree(tree, scratch, leave_out, &mut Vec::new())? {
        Some(written) => written,
        None => tree_of(tree, "HEAD")?,
    };
    let snapshot = commit_work(tree, &written)?;
    Ok(Work {
        branch,
        head,
        snapshot,
    })
}

fn commit_of(repo: &Path, name: &str) -> Result<String, Refused> {
    let ran = run(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )?;
    if !ran.ok() {
        return Err(git_failed(&format!("find {name}"), &ran));
    }
    Ok(ran.line().to_owned())
}

fn tree_of(repo: &Path, name: &str) -> Result<String, Refused> {
    let ran = run(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{tree}}"),
        ],
    )?;
    if !ran.ok() {
        return Err(git_failed(&format!("read {name}"), &ran));
    }
    Ok(ran.line().to_owned())
}

fn held(repo: &Path, name: &str) -> Result<Option<String>, Refused> {
    let ran = run(repo, &["rev-parse", "--verify", "--quiet", name])?;
    Ok(ran.ok().then(|| ran.line().to_owned()))
}

fn ancestor(repo: &Path, older: &str, newer: &str) -> bool {
    run(repo, &["merge-base", "--is-ancestor", older, newer]).is_ok_and(|ran| ran.ok())
}

/// The tree `repo`'s work tree is agreed to be at: the work tree is still what the last move
/// left it, or has nothing uncommitted and only commits in `to_head`. Refused in a sentence
/// otherwise.
fn agreed_tree(
    repo: &Path,
    scratch: &Path,
    leave_out: &[String],
    to_head: &str,
) -> Result<String, Refused> {
    let changed = || {
        not_allowed(format!(
            "{} has work the other device has not got: it changed after the chat's work last \
             moved, so it was left as it is",
            repo.display()
        ))
    };
    let branch = super::current_branch(repo).ok_or_else(changed)?;
    let head = commit_of(repo, "HEAD")?;
    let now = match work_tree(repo, scratch, leave_out, &mut Vec::new())? {
        Some(written) => written,
        None => tree_of(repo, "HEAD")?,
    };
    match held(repo, &format!("{MOVED}{branch}"))? {
        Some(moved) => {
            let base = commit_of(repo, &format!("{moved}^1")).map_err(|_| changed())?;
            if base == head && tree_of(repo, &moved)? == now {
                Ok(now)
            } else {
                Err(changed())
            }
        }
        None if now == tree_of(repo, "HEAD")? && ancestor(repo, &head, to_head) => Ok(now),
        None => Err(changed()),
    }
}

/// A copy of `repo`'s index, put back where a move does not finish, **written when it was**. git
/// trusts an entry's stat only where the file is older than the index that holds it, and reads
/// again a file written in the index's own tick ("racy git"). An index put back newer than it was
/// would take a file changed in that tick at the same size as unchanged, and a plain copy on Linux
/// is newer (macOS's `std::fs::copy` clones the file, time and all).
struct IndexKept {
    at: std::path::PathBuf,
    copy: Option<(std::path::PathBuf, std::time::SystemTime)>,
}

impl IndexKept {
    fn of(repo: &Path, scratch: &Path) -> Result<IndexKept, Refused> {
        let ran = run(
            repo,
            &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        )?;
        if !ran.ok() {
            return Err(git_failed("find the index", &ran));
        }
        let at = std::path::PathBuf::from(ran.line());
        let copy = scratch.join("index.kept");
        let copy = match std::fs::metadata(&at)
            .and_then(|index| index.modified())
            .and_then(|written| std::fs::copy(&at, &copy).map(|_| written))
        {
            Ok(written) => Some((copy, written)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(Refused::Git(format!("the index could not be kept: {e}")));
            }
        };
        Ok(IndexKept { at, copy })
    }

    fn put_back(&self) {
        match &self.copy {
            Some((copy, written)) => {
                let _ = std::fs::copy(copy, &self.at).and_then(|_| {
                    std::fs::File::options()
                        .write(true)
                        .open(&self.at)?
                        .set_modified(*written)
                });
            }
            None => {
                let _ = std::fs::remove_file(&self.at);
            }
        }
    }
}

/// **Takes `repo`'s work tree over** to branch `to_branch` at `to_head`, with the uncommitted
/// work of `to_snapshot` (a snapshot whose parent is `to_head`), where it is still what both
/// ends last agreed ([`agreed_tree`], `leave_out` as its snapshots leave out). The objects of both
/// must be in `repo`. Afterwards the work tree is `to_snapshot`'s, the branch is checked out at
/// `to_head` with its index at it, and `to_snapshot` is what both ends agreed of `to_branch`.
/// Refused whole where the work tree is not as agreed, or where git would write over anything
/// it is not: nothing is changed then.
pub fn take_over(
    repo: &Path,
    scratch: &Path,
    leave_out: &[String],
    to_branch: &str,
    to_head: &str,
    to_snapshot: &str,
) -> Result<Vec<String>, Refused> {
    let to = format!("{HEADS}{to_branch}");
    carried(&to)?;
    if !an_oid(to_head) || !an_oid(to_snapshot) {
        return Err(not_allowed("a move names a commit by its full name"));
    }
    if commit_of(repo, &format!("{to_snapshot}^1"))? != to_head {
        return Err(not_allowed(format!(
            "the work that came for {to_branch} is not on its branch's commit, so it was not \
             taken"
        )));
    }
    let was = super::current_branch(repo);
    let from = agreed_tree(repo, scratch, leave_out, to_head)?;
    let to_tree = tree_of(repo, to_snapshot)?;
    let kept = IndexKept::of(repo, scratch)?;
    move_tree(repo, &from, &to_tree, &to, to_head, || kept.put_back())?;
    agree(repo, to_branch, to_snapshot, was.as_deref())?;
    Ok(to_watch(repo, &from, &to_tree))
}

/// **Moves `repo`'s work tree from tree `from` to tree `to_tree`**, then branch `to` to `to_head`
/// with the index at it, so what `to_tree` has beyond `to_head` is uncommitted work: git's own
/// two-tree `read-tree -m -u`, with no attribute of the work tree read (so no filter it names
/// runs), no submodule reached and no hook run. `undo` is called where the work tree did not move.
fn move_tree(
    repo: &Path,
    from: &str,
    to_tree: &str,
    to: &str,
    to_head: &str,
    undo: impl Fn(),
) -> Result<(), Refused> {
    let attr = super::no_attributes(repo)?;
    let quiet = [
        "-c",
        "core.attributesFile=/dev/null",
        "-c",
        "submodule.recurse=false",
        "-c",
        "core.hooksPath=/dev/null",
        attr.as_str(),
    ];
    let steps: [Vec<&str>; 2] = [
        vec!["read-tree", from],
        vec!["read-tree", "-m", "-u", from, to_tree],
    ];
    for (at, step) in steps.into_iter().enumerate() {
        let mut args: Vec<&str> = quiet.to_vec();
        args.extend(step);
        let ran = run(repo, &args)?;
        if !ran.ok() {
            undo();
            return Err(git_failed("move the work tree", &ran));
        }
        if at == 0 {
            // The index read from a tree knows nothing of the files' times: git learns them
            // here, where every file is as that tree has it, so the move compares no content.
            let _ = run(repo, &["update-index", "-q", "--refresh"]);
        }
    }
    let message = "purlis: the chat's work moved here";
    let moved = [
        vec!["update-ref", "-m", message, to, to_head],
        vec!["symbolic-ref", "-m", message, "HEAD", to],
        vec!["read-tree", to_head],
    ];
    for step in moved {
        let ran = run(repo, &step)?;
        if !ran.ok() {
            return Err(git_failed("move the branch with its work", &ran));
        }
    }
    Ok(())
}

/// **Files a tool on this machine runs or reads as its settings**, by their place in a clone:
/// what a person looks at before running anything where a chat's work came back from another
/// machine (the person's ruling of 2026-10-27). Direnv's `.envrc`, the harnesses' own folders and
/// settings (`.claude/`, `.codex/`, `.cursor/`, `.mcp.json`, `opencode.json`), editors' workspace
/// settings (`.vscode/`, `.idea/`, `.zed/`, `.nvim.lua`), git hook managers (`.husky/`,
/// `lefthook.yml`, `.pre-commit-config.yaml`), what git itself reads from the tree
/// (`.gitattributes`, `.gitmodules`, `.lfsconfig`), dev containers and environments (`mise.toml`
/// and mise's other names, [`crate::sandbox::MISE_CONFIGS`], `flake.nix`), CI workflows, and the files
/// a build or a toolchain runs:
/// `package.json` (its scripts), `.yarnrc.yml`, `Makefile`, `justfile`, `Taskfile.yml`,
/// `Cargo.toml`, `build.rs`,
/// `.cargo/`, `rust-toolchain.toml`, `pyproject.toml`, `setup.py`, Gradle's and Maven's. And
/// the harnesses' instruction files, which a harness here reads as instructions, in any folder
/// of a clone (#3990): `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, Copilot's
/// `.github/copilot-instructions.md`, `.github/instructions/` and its prompts and agents,
/// opencode's `.opencode/` (whose plugins it runs), and the other agents' folders.
pub fn runs_here(path: &str) -> bool {
    const FOLDERS: [&str; 27] = [
        ".claude/",
        ".codex/",
        ".cursor/",
        ".vscode/",
        ".idea/",
        ".zed/",
        ".husky/",
        ".devcontainer/",
        ".githooks/",
        ".cargo/",
        ".mvn/",
        ".gemini/",
        ".github/workflows/",
        ".github/instructions/",
        ".github/prompts/",
        ".github/agents/",
        ".github/chatmodes/",
        ".clinerules/",
        ".opencode/",
        ".agents/",
        ".windsurf/",
        ".roo/",
        ".kiro/",
        ".continue/",
        ".amazonq/",
        ".junie/",
        ".qwen/",
    ];
    const NAMES: [&str; 47] = [
        ".envrc",
        ".mcp.json",
        "opencode.json",
        "opencode.jsonc",
        "package.json",
        "makefile",
        "gnumakefile",
        "justfile",
        "taskfile.yml",
        "taskfile.yaml",
        "lefthook.yml",
        ".pre-commit-config.yaml",
        "build.rs",
        ".npmrc",
        "cargo.toml",
        "rust-toolchain",
        "rust-toolchain.toml",
        ".yarnrc.yml",
        ".pnpmfile.cjs",
        "flake.nix",
        "shell.nix",
        "pyproject.toml",
        "setup.py",
        "gradlew",
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
        ".gitattributes",
        ".gitmodules",
        ".lfsconfig",
        ".nvim.lua",
        ".exrc",
        "claude.md",
        "claude.local.md",
        "agents.md",
        "agents.override.md",
        "gemini.md",
        ".cursorrules",
        ".windsurfrules",
        ".clinerules",
        "copilot-instructions.md",
        "qwen.md",
        "crush.md",
        ".rules",
        ".goosehints",
        ".aider.conf.yml",
    ];
    // As a file system that ignores case reads the name: up and down again, so a letter it
    // opens as an ASCII one (the long s, the Kelvin sign) is that one here.
    // Down first, for the capital sharp s, which opens as `ss`.
    let lower: String = path
        .chars()
        .flat_map(char::to_lowercase)
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let parts: Vec<&str> = lower.split('/').collect();
    let is_mises = crate::sandbox::MISE_CONFIGS.iter().any(|config| {
        parts
            .windows(config.split('/').count())
            .any(|here| crate::sandbox::are_parts(config, here))
    });
    is_mises
        || FOLDERS
            .iter()
            .any(|folder| lower.starts_with(folder) || lower.contains(&format!("/{folder}")))
        || (NAMES.contains(&name)
            // Copilot reads its instructions only from the clone's `.github/`.
            && (name != "copilot-instructions.md" || lower == ".github/copilot-instructions.md"))
}

/// **What came onto `repo`'s work tree, moving it from tree `from` to tree `to`, that the person
/// is to look at** (the person's ruling of 2026-10-27): every changed or new file a local tool
/// runs ([`runs_here`]), every one a save to the forge refuses
/// ([`crate::reposave::refused_as`]), and every link, which may lead out of the clone. By path;
/// the whole clone, an empty path, where what changed could not be listed, so nothing is ever
/// left unnamed.
fn to_watch(repo: &Path, from: &str, to: &str) -> Vec<String> {
    let Some(changed) = run(
        repo,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--diff-filter=AMT",
            "--raw",
            from,
            to,
        ],
    )
    .ok()
    .filter(|ran| ran.ok()) else {
        return vec![String::new()];
    };
    let mut watch = Vec::new();
    let mut fields = changed.out.split('\0');
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        if path.is_empty() {
            continue;
        }
        // `:<old mode> <new mode> <old oid> <new oid> <status>`
        let parts: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        let (mode, oid) = (parts.get(1).copied(), parts.get(3).copied());
        let link = mode == Some("120000");
        let refused = oid.is_some_and(|oid| {
            run(repo, &["cat-file", "blob", oid])
                .ok()
                .is_some_and(|blob| crate::reposave::refused_as(path, &blob.out).is_some())
        });
        if link || refused || runs_here(path) {
            watch.push(path.to_owned());
        }
    }
    watch
}

/// Keeps `snapshot` as what both ends agreed of `branch`, and forgets what was agreed of `was`,
/// the branch the work tree was on before, where it is another.
fn agree(repo: &Path, branch: &str, snapshot: &str, was: Option<&str>) -> Result<(), Refused> {
    let ran = run(repo, &["update-ref", &format!("{MOVED}{branch}"), snapshot])?;
    if !ran.ok() {
        return Err(git_failed("keep what was moved", &ran));
    }
    if let Some(was) = was.filter(|was| *was != branch) {
        let _ = run(repo, &["update-ref", "-d", &format!("{MOVED}{was}")]);
    }
    Ok(())
}

/// **Agrees `work` as moved from `repo`**: the desktop's record once the runner took its work
/// tree over, so the chat's work coming back is taken only onto this work tree as it was then.
pub fn sent(repo: &Path, work: &Work) -> Result<(), Refused> {
    agree(repo, &work.branch, &work.snapshot, None)
}

/// **What a runner gives of its work tree with its branches** (`give_code` with its work,
/// #2048): every branch, and the snapshot of the work tree's own branch as
/// `refs/purlis/snapshots/<branch>`, which both ends then agree on, bundled into `into` leaving
/// out what `have` reaches. Answers the refs, and whether there was anything to send. Where the
/// runner holds no repository there, a clone made on the desktop's side only (#3454), it answers
/// no refs and nothing to send: the desktop's clone stays as it is ([`take_work_back`]).
pub fn give_work(
    repo: &Path,
    scratch: &Path,
    have: &[String],
    into: &Path,
) -> Result<(Vec<Ref>, super::Bundled), Refused> {
    if !repo.join(".git").exists() {
        return Ok((Vec::new(), super::Bundled::Nothing));
    }
    let work = work_of(repo, scratch, &[])?;
    let kept = format!("{SNAPSHOTS}{}", work.branch);
    let ran = run(repo, &["update-ref", &kept, &work.snapshot])?;
    if !ran.ok() {
        return Err(git_failed("keep the work for its bundle", &ran));
    }
    let mut refs = super::refs_under(repo, &[HEADS])?;
    refs.push(Ref {
        name: kept,
        oid: work.snapshot.clone(),
    });
    let names: Vec<&str> = refs.iter().map(|one| one.name.as_str()).collect();
    let bundled = super::bundle(repo, &names, have, into)?;
    agree(repo, &work.branch, &work.snapshot, None)?;
    Ok((refs, bundled))
}

/// **The refs a bundle at `bundle` carries, fetched under [`INCOMING`]** in `repo`, where no
/// branch, work tree or index is touched: only what `named` names, each where it says, or the
/// bundle is refused whole. A named commit it does not carry must be in `repo` already, with its
/// history.
fn fetch_incoming(repo: &Path, bundle: Option<&Path>, named: &[Ref]) -> Result<(), Refused> {
    let Some(path) = bundle else {
        return super::history_held(repo, &named.iter().collect::<Vec<_>>());
    };
    let carries = super::heads_of(repo, path)?;
    for one in &carries {
        if !named.contains(one) {
            return Err(not_allowed(format!(
                "the bundle carries `{}`, which was not named, so no work was taken from it",
                one.name
            )));
        }
    }
    super::base_held(repo, path)?;
    let path = path
        .to_str()
        .ok_or_else(|| Refused::Git("the bundle's path is not text".into()))?;
    let mut args: Vec<String> = super::FETCHES_WITH
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    args.extend(
        [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            path,
        ]
        .map(str::to_owned),
    );
    for one in &carries {
        let rest = one
            .name
            .strip_prefix("refs/")
            .ok_or_else(|| not_allowed(format!("`{}` is not a ref", one.name)))?;
        args.push(format!("+{}:{INCOMING}{rest}", one.name));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = super::git::run_network(repo, None, &args).map_err(super::git_missing)?;
    if !ran.ok() {
        return Err(git_failed("take the work's bundle", &ran));
    }
    // What came stands under `INCOMING` alone, which the caller drops, so nothing else moved.
    super::only_commits(repo, &carries.iter().collect::<Vec<_>>())?;
    let not_sent: Vec<&Ref> = named.iter().filter(|one| !carries.contains(one)).collect();
    super::history_held(repo, &not_sent)
}

/// Forgets every ref [`fetch_incoming`] fetched.
fn drop_incoming(repo: &Path) {
    if let Ok(refs) = super::refs_under(repo, &[INCOMING]) {
        for one in refs {
            let _ = run(repo, &["update-ref", "-d", &one.name]);
        }
    }
}

/// **The runner takes the desktop's work over** (`take_code` taking the work tree over, #2048):
/// `refs` must be the branch `checkout` and its snapshot, from the bundle at `bundle` or from
/// what `repo` holds. A repository with nothing checked out is checked out on them fresh
/// ([`super::check_out_fresh`]); one with a work tree is taken over ([`take_over`]). Either way
/// what came is what both ends agree on after. Answers every branch and snapshot `repo` holds.
pub fn receive_over(
    repo: &Path,
    scratch: &Path,
    bundle: Option<&Path>,
    refs: &[Ref],
    checkout: &str,
) -> Result<Vec<Ref>, Refused> {
    let branch = checkout
        .strip_prefix(HEADS)
        .ok_or_else(|| not_allowed(format!("`{checkout}` is not a branch to move work onto")))?;
    let snapshot_name = format!("{SNAPSHOTS}{branch}");
    let head = refs
        .iter()
        .find(|one| one.name == checkout)
        .ok_or_else(|| not_allowed(format!("the move names no commit for {checkout}")))?;
    let snapshot = refs
        .iter()
        .find(|one| one.name == snapshot_name)
        .ok_or_else(|| not_allowed(format!("the move names no work for {checkout}")))?;
    if refs.len() != 2 {
        return Err(not_allowed(
            "a move carries one branch and its work, and nothing else",
        ));
    }
    for one in refs {
        carried(&one.name)?;
        if !an_oid(&one.oid) {
            return Err(not_allowed(format!(
                "`{}` is not a commit's full name, so no work was moved",
                one.oid
            )));
        }
    }
    super::made(repo)?;
    let fresh = !run(repo, &["rev-parse", "--verify", "--quiet", "HEAD"])?.ok();
    let moved = fetch_incoming(repo, bundle, refs).and_then(|()| {
        if fresh {
            for one in refs {
                let ran = run(repo, &["update-ref", &one.name, &one.oid])?;
                if !ran.ok() {
                    return Err(git_failed(&format!("move {}", one.name), &ran));
                }
            }
            super::check_out_fresh(repo, checkout, Some(&snapshot.oid))?;
            agree(repo, branch, &snapshot.oid, None)
        } else {
            take_over(repo, scratch, &[], branch, &head.oid, &snapshot.oid)?;
            let ran = run(repo, &["update-ref", &snapshot_name, &snapshot.oid])?;
            if !ran.ok() {
                return Err(git_failed("keep the work that came", &ran));
            }
            Ok(())
        }
    });
    drop_incoming(repo);
    moved?;
    super::held_refs(repo)
}

/// **The desktop takes a runner chat's work back** (#2048): the runner's branches under
/// `refs/remotes/<pool>/` as a fetch does ([`super::take_back`]), then this clone's work tree
/// taken over onto the runner's work tree's branch, `heads`' snapshot (`refs/purlis/snapshots/
/// <branch>`, exactly one), with the work in it ([`take_over`], `leave_out` as this clone's
/// sends leave out). Refused whole, nothing of the work tree changed, where this clone changed
/// since its work went to the runner. Where the runner holds no copy of the clone (no refs at
/// all, [`give_work`]), it was made on this side only, and stays as it is (#3454).
pub fn take_work_back(
    repo: &Path,
    scratch: &Path,
    leave_out: &[String],
    pool: &str,
    bundle: Option<&Path>,
    heads: &[Ref],
) -> Result<Vec<String>, Refused> {
    if heads.is_empty() && bundle.is_none() {
        return Ok(Vec::new());
    }
    let (branch, head, snapshot, branches) = work_named(heads)?;
    let moved = fetch_incoming(repo, bundle, heads).and_then(|()| {
        // The runner's branches, as a fetch keeps them, from what came.
        super::take_back(repo, pool, None, &branches)?;
        take_over(repo, scratch, leave_out, &branch, &head.oid, &snapshot.oid)
    });
    drop_incoming(repo);
    moved
}

/// **What a runner gave of its work tree, as [`give_work`] names it**: exactly one snapshot,
/// `refs/purlis/snapshots/<branch>`, with its branch among `heads`, every name one a move
/// carries and every commit named in full. Answers the branch's short name, its head, its
/// snapshot, and every branch.
fn work_named(heads: &[Ref]) -> Result<(String, Ref, Ref, Vec<Ref>), Refused> {
    let snapshots: Vec<&Ref> = heads
        .iter()
        .filter(|one| one.name.starts_with(SNAPSHOTS))
        .collect();
    let [snapshot] = snapshots.as_slice() else {
        return Err(not_allowed(
            "the runner sent no work, or more than one, so none was taken",
        ));
    };
    let branch = snapshot
        .name
        .strip_prefix(SNAPSHOTS)
        .unwrap_or_default()
        .to_owned();
    let head = heads
        .iter()
        .find(|one| one.name == format!("{HEADS}{branch}"))
        .ok_or_else(|| {
            not_allowed(format!(
                "the runner sent work for {branch} without the branch, so none was taken"
            ))
        })?;
    for one in heads {
        carried(&one.name)?;
        if !an_oid(&one.oid) {
            return Err(not_allowed(format!(
                "the runner named `{}` for {}, which is not a commit's full name",
                one.oid, one.name
            )));
        }
    }
    let branches: Vec<Ref> = heads
        .iter()
        .filter(|one| one.name.starts_with(HEADS))
        .cloned()
        .collect();
    Ok((branch, head.clone(), (*snapshot).clone(), branches))
}

/// **The desktop makes a clone the runner chat made, fresh** (#3811): where this machine has
/// nothing at `repo`, a repository is made there, the runner's branches kept under
/// `refs/remotes/<pool>/` as a fetch keeps them, and its work tree checked out on the runner's
/// work tree's branch with the work in it, as [`take_over`] moves one from nothing: no
/// attribute read, no submodule reached, no hook run, and git writes no path through a link.
/// What came is what both ends agree on after. Answers what came that the person is to look
/// at, every file of it a local tool runs and every link ([`to_watch`] from the empty tree).
/// Refused where anything is at `repo` already, which is never written into, where its folder
/// is not a folder reached through no link, and at a name the workspace keeps for its own
/// ([`crate::contain::workspace_keeps`]); a clone that does not come leaves nothing at `repo`.
/// A `repo` in a `repos/` not there yet makes it, and one that does not come takes it away again
/// (#5534).
/// No remote of the runner's comes with it.
pub fn take_work_fresh(
    repo: &Path,
    pool: &str,
    bundle: Option<&Path>,
    heads: &[Ref],
) -> Result<Vec<String>, Refused> {
    let (branch, head, snapshot, branches) = work_named(heads)?;
    let not_made = |why: &str| {
        not_allowed(format!(
            "{} {why}, so the runner's clone of it was not made here",
            repo.display()
        ))
    };
    let name = repo
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if !crate::contain::repo_name_ok(name) || crate::contain::workspace_keeps(name) {
        return Err(not_made("is not a name a clone may have"));
    }
    let parent = repo.parent().ok_or_else(|| not_made("has no folder"))?;
    // `repos/`, where a new clone goes (ADR 0114), is made by the clone that needs it, with
    // `mkdir` alone, which follows no link (#5534): by `make_in_repos` alone, which makes it
    // again where another run took it away at any moment before (#5601).
    let in_repos = parent
        .file_name()
        .is_some_and(|name| name == crate::repofolder::REPOS);
    let unmake_repos = |made_repos: bool| {
        if made_repos {
            // Only an empty folder goes, and only the one made here.
            let _ = std::fs::remove_dir(parent);
        }
    };
    match std::fs::symlink_metadata(parent) {
        Ok(meta) if meta.is_dir() => {}
        Err(why) if in_repos && why.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(not_made("is not in a folder here")),
    }
    // Made, or refused where anything is there already: the folder removed below is only ever
    // the one made here.
    let made_repos = match crate::repocmd::clone::make_in_repos(repo) {
        Ok(made_repos) => made_repos,
        Err(why) => {
            return Err(if why.kind() == std::io::ErrorKind::AlreadyExists {
                not_made("is here already")
            } else if !std::fs::symlink_metadata(parent).is_ok_and(|meta| meta.is_dir()) {
                not_made("is not in a folder here")
            } else {
                Refused::Git(format!("{} could not be made: {why}", repo.display()))
            });
        }
    };
    let made = super::made(repo).and_then(|()| {
        fetch_incoming(repo, bundle, heads)?;
        if commit_of(repo, &format!("{}^1", snapshot.oid))? != head.oid {
            return Err(not_allowed(format!(
                "the work that came for {branch} is not on its branch's commit, so it was not \
                 taken"
            )));
        }
        super::take_back(repo, pool, None, &branches)?;
        let empty = empty_tree(repo)?;
        let to_tree = tree_of(repo, &snapshot.oid)?;
        move_tree(repo, &empty, &to_tree, &head.name, &head.oid, || {})?;
        agree(repo, &branch, &snapshot.oid, None)?;
        Ok(to_watch(repo, &empty, &to_tree))
    });
    if made.is_err() {
        // Only what this made: nothing was at `repo` before it.
        let _ = std::fs::remove_dir_all(repo);
        unmake_repos(made_repos);
    } else {
        drop_incoming(repo);
    }
    made
}

/// **The desktop bundles `work` of `repo` for a move** into `into`: the branch at its commit and
/// the work as `refs/purlis/snapshots/<branch>`, leaving out what `have` reaches. The snapshot's
/// ref is kept only while the bundle is made. Answers the refs a `take_code` names.
pub fn bundle_work(
    repo: &Path,
    work: &Work,
    have: &[String],
    into: &Path,
) -> Result<(Vec<Ref>, super::Bundled), Refused> {
    let refs = vec![
        Ref {
            name: format!("{HEADS}{}", work.branch),
            oid: work.head.clone(),
        },
        Ref {
            name: format!("{SNAPSHOTS}{}", work.branch),
            oid: work.snapshot.clone(),
        },
    ];
    let kept = &refs[1].name;
    let ran = run(repo, &["update-ref", kept, &work.snapshot])?;
    if !ran.ok() {
        return Err(git_failed("keep the work for its bundle", &ran));
    }
    let names: Vec<&str> = refs.iter().map(|one| one.name.as_str()).collect();
    let bundled = super::bundle(repo, &names, have, into);
    let _ = run(repo, &["update-ref", "-d", kept]);
    Ok((refs, bundled?))
}

#[cfg(test)]
mod tests;
