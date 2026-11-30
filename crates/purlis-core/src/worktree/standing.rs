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

/// [`own_state`] and the commits only the folder's HEAD reflog reaches, or `None` where git
/// would not say: what [`at_risk`] names, for Tidy and Discard.
fn own_git(tree: &Path) -> Option<OwnGit> {
    let mut own = own_state(tree)?;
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
        let mut args = vec!["log", "--format=%h %s", &named];
        args.extend(seen.iter().copied());
        // `--all` is every ref, this HEAD and every other worktree's.
        args.extend(["--not", "--all", "--"]);
        answered(&args)?.lines().map(str::to_owned).collect()
    };
    own.reflog_only = reflog_only;
    Some(own)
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
        own: own_git(&path),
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

/// Deletes `branch` in `repo`'s clone **where git finds it merged, and only then**
/// (`git branch -d`: merged into the clone's HEAD, or into its upstream). Whether it went.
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
    git::run(&clone, &["branch", "-d", "--", branch], git::READ).is_ok_and(|seen| seen.ok())
}

/// Deletes `branch`, **read as losing nothing**, in `repo`'s clone with `git branch -D` (ADR
/// 0110): [`Landed::Carried`], whose every file reads in its base as it has it though git's `-d`
/// never finds a squash-landed branch merged; or inside a merged request's head, or on its base
/// with its folder gone (#5439). git takes the branch's section of the clone's config with it. The local branch only; a remote branch
/// is the forge's. Whether it went.
///
/// **Only at `judged`**, the commit [`tip`] read before it was judged so: a branch that has
/// moved since (a chat's commit amid the removal) holds what the judge never read, and stays
/// (#8048).
pub fn drop_carried(plane: &Path, ws: &str, repo: &str, branch: &str, judged: &str) -> bool {
    if name::branch_name_ok(branch).is_err() {
        return false;
    }
    let Ok(clone) = clone_dir(plane, ws, repo) else {
        return false;
    };
    if tip(plane, ws, repo, branch).as_deref() != Some(judged) {
        return false;
    }
    git::run(&clone, &["branch", "-D", "--", branch], git::READ).is_ok_and(|seen| seen.ok())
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
    let asked = git::run(
        &clone,
        &[
            "merge-base",
            "--is-ancestor",
            &name::as_ref(branch),
            &name::as_ref(base),
        ],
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
        into.push(name::as_ref(base));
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
    carried_in_refs(clone, &name::as_ref(branch), &name::as_ref(base))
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
