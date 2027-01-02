// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A git worktree per chat: cut, listed, merged back and removed through the git binary.
//!
//! **Git is the only registry** (ADR 0027). Nothing here writes charter state. Every listing
//! is `git worktree list --porcelain`, so a worktree made by hand with plain git is visible
//! and one removed by hand cannot leave charter reporting a tree that is not there.
//!
//! The one fact charter must remember — the branch a piece was cut from, which
//! `git merge-base` cannot name, because a commit two branches both reach names neither —
//! lives in git too, as `branch.<branch>.charterBase` in the clone's config.

pub mod confine;
pub mod fresh;
pub mod git;
pub mod link;
pub mod listing;
pub mod name;
pub mod pointer;
pub mod porcelain;
pub mod record;
pub mod standing;
pub mod upstream;
pub(crate) mod walk;

use std::path::{Path, PathBuf};

use confine::within_workspace;

/// The directory under a workspace holding every clone's worktrees.
pub const DIR_NAME: &str = ".worktrees";

/// How a detached-HEAD base is written into the record, so it cannot be mistaken for a
/// branch of that name.
pub const DETACHED_PREFIX: &str = "detached:";

/// The config key holding the branch a piece was cut from.
pub(crate) fn base_key(branch: &str) -> String {
    format!("branch.{branch}.charterBase")
}

/// The branch `branch` was cut from, as the clone at `clone` recorded it: one value, a name
/// purlis would hand git, and not a detached commit. `None` otherwise.
pub fn recorded_base(clone: &Path, branch: &str) -> Option<String> {
    match recorded_base_of(clone, branch) {
        RecordedBase::Base(base) => Some(base),
        RecordedBase::None | RecordedBase::Unread => None,
    }
}

/// **What the clone records of the branch `branch` was cut from**, where telling "none" from
/// "cannot be read" decides whether the branch may be deleted (D9.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedBase {
    /// git says no base is recorded: its `config` answers 1 and nothing else.
    None,
    /// One base, a name purlis would hand git.
    Base(String),
    /// git did not answer, or the record holds two values, a detached commit or a name purlis
    /// would not hand git: nothing can be said the branch reached.
    Unread,
}

/// **The ref a recorded base names in the clone at `clone`** (#8365): the clone's branch
/// (`refs/heads/<base>`) where it has one, else the remote-tracking branch
/// (`refs/remotes/<base>`) where it has that, as `purlis worktree update --base origin/x`
/// records a branch the clone has only on its remote. None where it has neither, or where its
/// refs cannot be read: the caller then asks git nothing of the base, since a name of neither,
/// handed to git, may be read by git's rules for a short name as another ref.
///
/// **Each ref is looked up by its whole name** (#8632), as `git show-ref --verify` does, never
/// by git's rules for a short name: a branch called `refs/heads/origin/x`, whose ref is
/// `refs/heads/refs/heads/origin/x`, does not answer for `refs/heads/origin/x`. Read in this
/// process where [`git::head::clone_refs`] opens the clone, isolated or not, so the sweep's open
/// read starts no program for it (#8631); else with one `git for-each-ref`, which also matches
/// whole names only.
pub fn base_ref(clone: &Path, base: &str) -> Option<String> {
    let local = name::as_ref(base);
    let tracking = format!("refs/remotes/{base}");
    match commits_named(clone, [&local, &tracking]) {
        [true, _] => Some(local),
        [false, true] => Some(tracking),
        [false, false] => None,
    }
}

/// **The branch of the forge a recorded base stands for**: `x` for a base recorded as the
/// remote-tracking branch `origin/x` ([`base_ref`]), else the base as it is recorded.
pub fn base_branch(clone: &Path, base: &str) -> String {
    if !base_ref(clone, base).is_some_and(|found| found.starts_with("refs/remotes/")) {
        return base.to_owned();
    }
    let listed = git::run(clone, &["remote"], git::READ);
    let remotes: Vec<&str> = match &listed {
        Ok(listed) if listed.ok() => listed.out.lines().map(str::trim).collect(),
        _ => Vec::new(),
    };
    fresh::split_remote(base, &remotes).map_or_else(|| base.to_owned(), |(_, b)| b.to_owned())
}

/// Whether each of `full_refs`, by its whole name, is a ref of the clone at `clone` that
/// names a commit, peeled through any tag as `<ref>^{commit}` is. `false` wherever that cannot
/// be read.
fn commits_named<const N: usize>(clone: &Path, full_refs: [&str; N]) -> [bool; N] {
    // A name that is not plain ASCII git may spell otherwise than the disk does
    // (`core.precomposeUnicode`): git's to read.
    let plain = full_refs.iter().all(|full| full.is_ascii());
    if let Some(repo) = plain.then(|| git::head::clone_refs(clone)).flatten() {
        return full_refs.map(|full| {
            repo.try_find_reference(full)
                .ok()
                .flatten()
                // A lookup may try a name under other prefixes where it finds none by itself,
                // as git's rules for a short name do: only the ref of that very name answers.
                .filter(|found| found.name().as_bstr() == full.as_bytes())
                .is_some_and(|mut found| found.peel_to_commit().is_ok())
        });
    }
    let mut args = vec![
        "for-each-ref",
        "--format=%(refname)%00%(objecttype)%00%(*objecttype)",
    ];
    args.extend(full_refs);
    let listed = match git::run(clone, &args, git::READ) {
        Ok(listed) if listed.ok() => listed.out,
        _ => return [false; N],
    };
    // A pattern also matches the refs below it (`refs/heads/a/b` for `refs/heads/a`): only the
    // whole name answers.
    full_refs.map(|full| {
        listed.lines().any(|line| {
            let mut fields = line.split('\0');
            fields.next() == Some(full) && fields.any(|kind| kind == "commit")
        })
    })
}

/// [`RecordedBase`] of `branch` in the clone at `clone`.
pub fn recorded_base_of(clone: &Path, branch: &str) -> RecordedBase {
    let Ok(recorded) = git::run(
        clone,
        &["config", "--get-all", &base_key(branch)],
        git::READ,
    ) else {
        return RecordedBase::Unread;
    };
    if recorded.code == Some(1) && recorded.out.trim().is_empty() && recorded.err.trim().is_empty()
    {
        return RecordedBase::None;
    }
    if !recorded.ok() {
        return RecordedBase::Unread;
    }
    let values: Vec<&str> = recorded
        .out
        .lines()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    match values.as_slice() {
        [base] if !base.starts_with(DETACHED_PREFIX) && name::branch_name_ok(base).is_ok() => {
            RecordedBase::Base((*base).to_owned())
        }
        _ => RecordedBase::Unread,
    }
}

/// Records `base` as the branch `branch` of the clone at `clone` was cut from, in place of what
/// was recorded: what `purlis worktree update --base` moved it onto (#3836). Why not, where
/// git did not write it.
///
/// An empty `branch` is refused: git writes it as `[branch ""]`, and every git that then reads
/// remotes, a fetch or a push among them, stops on that section (#4436). So is a name git
/// itself would not take for a branch (`git check-ref-format`, git's own definition): no
/// branch has it, so a base under it describes nothing (#4775). Either way the config is not
/// touched.
pub fn record_base(clone: &Path, branch: &str, base: &str) -> Result<(), String> {
    let refused = |why: String| format!("no base was recorded for '{branch}': {why}");
    name::branch_name_ok(branch).map_err(|e| refused(e.to_string()))?;
    name::branch_name_ok(base).map_err(|e| refused(e.to_string()))?;
    let checked = git::run(
        clone,
        &["check-ref-format", &name::as_ref(branch)],
        git::READ,
    )
    .map_err(|e| refused(e.to_string()))?;
    if !checked.ok() {
        return Err(refused(format!(
            "git does not take '{branch}' as a branch name"
        )));
    }
    let wrote = git::run(
        clone,
        &["config", "--replace-all", &base_key(branch), base],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if wrote.ok() {
        Ok(())
    } else {
        Err(wrote.err.trim().to_owned())
    }
}

/// Takes a base recorded under no branch, `[branch ""]`, out of the clone's config, and says
/// whether there was one (#4436). No branch has an empty name, so nothing there describes a
/// branch, and git refuses to fetch or push while it is there. `git config` itself still reads
/// such a file, which is what lets purlis repair it.
pub fn mend_nameless_base(clone: &Path) -> Result<bool, String> {
    let found = git::run(
        clone,
        &["config", "--local", "--get-regexp", r"^branch\.\."],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !found.ok() {
        return Ok(false);
    }
    let removed = git::run(
        clone,
        &["config", "--local", "--remove-section", "branch."],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if removed.ok() {
        Ok(true)
    } else {
        Err(removed.err.trim().to_owned())
    }
}

/// The branches in `repo`'s clone that purlis cut: every branch with a base recorded under it,
/// detached bases included (#835).
///
/// The record is how a branch purlis cut is told from one made with plain git, without a
/// second registry (ADR 0027): `add` writes it into the clone's config, and nothing else does.
/// One git call for the whole clone, so a listing pays it once rather than once per branch.
/// A config git will not read answers empty, as no records: this only decides what a row
/// may additionally say, never what exists.
pub fn cut_branches(
    plane: &Path,
    ws: &str,
    repo: &str,
) -> Result<std::collections::BTreeSet<String>, Refusal> {
    let clone = clone_dir(plane, ws, repo)?;
    // git prints the variable name lowercased and the branch, which is a subsection, as it is;
    // `--null` ends each record with a NUL and puts a newline between the name and the value.
    let asked = git::run(
        &clone,
        &[
            "config",
            "--null",
            "--get-regexp",
            r"^branch\..*\.charterbase$",
        ],
        git::READ,
    )?;
    if !asked.ok() {
        return Ok(std::collections::BTreeSet::new());
    }
    Ok(asked
        .out
        .split('\0')
        .filter_map(|record| {
            let key = record.split('\n').next()?;
            let branch = key.strip_prefix("branch.")?.strip_suffix(".charterbase")?;
            (!branch.is_empty()).then(|| branch.to_string())
        })
        .collect())
}

/// What charter refused, with the sentence the operator sees.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("'{0}' does not name a workspace this plane contains")]
    BadWorkspace(String),
    #[error("'{0}' does not name a repo (letters, digits, '.', '_', '-', and not leading)")]
    BadRepo(String),
    #[error(
        "'{0}' does not name a piece (letters, digits, '.', '_', '-', starting with a letter or digit)"
    )]
    BadPiece(String),
    #[error(
        "purlis will not cut a worktree called '{piece}': {why}. A piece's directory name is \
         recorded in the clone's git config and reaches every machine the branch does"
    )]
    PieceGoesElsewhere {
        piece: String,
        why: crate::contain::Elsewhere,
    },
    #[error("{0}")]
    BadBranch(#[from] name::BadBranch),
    #[error("'{0}' is not a name git will accept for a branch")]
    BadBranchName(String),
    #[error(transparent)]
    Outside(#[from] confine::Outside),
    #[error(transparent)]
    GitUnavailable(#[from] git::GitUnavailable),
    // Following a relocated root is #1381's: a root outside the project is a folder no chat's
    // sandbox starts in, so it waits on that call and stays refused by name.
    #[error(
        "this plane relocates its worktree root ([plane] worktrees = {0:?}), and this version \
         of purlis does not follow that yet: unset [plane] worktrees to keep worktrees in the \
         plane"
    )]
    Relocated(String),
    #[error("'{0}' is not a git repository. Clone it into this workspace first: purlis clone {0}")]
    NotARepo(String),
    #[error(
        "branch '{branch}' already exists in {repo}. Pick another piece name, or remove the \
         branch if nothing on it is needed"
    )]
    BranchTaken { repo: String, branch: String },
    /// A branch whose name reads as `<remote>/<branch>` would shadow that remote-tracking
    /// branch wherever a recorded base is looked up ([`base_ref`] tries `refs/heads` first).
    #[error(
        "purlis will not cut branch '{branch}' in {repo}: it reads as a branch of the remote \
         '{remote}', and would stand in for it wherever a base names it. Pick a name that does \
         not start with '{remote}/'"
    )]
    BranchNamesARemote {
        repo: String,
        branch: String,
        remote: String,
    },
    /// A branch whose name starts with `refs/` would answer for the ref it spells wherever
    /// git reads a short name, as `refs/heads/origin/x` does for that remote-tracking branch.
    #[error(
        "purlis will not cut branch '{branch}' in {repo}: a name starting with 'refs/' reads \
         as one of git's own refs. Pick a name that does not start with 'refs/'"
    )]
    BranchNamesARef { repo: String, branch: String },
    #[error(
        "no worktree '{piece}' for {repo} in workspace '{ws}'. See what exists: git -C \
         <clone> worktree list"
    )]
    NoSuchPiece {
        ws: String,
        repo: String,
        piece: String,
    },
    /// A merge's refusal: there is no `--force` past it, so the sentence names none.
    #[error("'{piece}' has uncommitted changes — refusing to merge. Commit or stash them first")]
    Dirty { piece: String },
    /// A removal's refusal, naming what `--force` would discard.
    #[error(
        "'{piece}' has uncommitted changes — refusing to remove. These would be lost:\n{}\n\
         Commit them, or discard with --force",
        listed(.changes, .changes.len())
    )]
    Uncommitted { piece: String, changes: Vec<String> },
    #[error(
        "could not determine whether '{piece}' holds uncommitted changes — refusing to \
         remove. Check the worktree by hand, or discard with --force"
    )]
    DirtUnknown { piece: String },
    #[error(
        "could not determine whether '{piece}' holds commits that exist nowhere else — \
         refusing to remove. Check the worktree by hand, or discard with --force"
    )]
    UniqueUnknown { piece: String },
    #[error("could not read the state of '{what}' ({why}), so purlis will not act on it")]
    Unreadable { what: String, why: String },
    #[error(
        "'{branch}' was cut, but purlis could not record the branch it came from ({why}), so \
         a merge would not know where to land it. The worktree is there; record it \
         by hand: git -C <clone> config --replace-all branch.{branch}.charterBase <base>"
    )]
    BaseNotRecorded { branch: String, why: String },
    /// The cut's own note of the branch could not be written (#7594): without it the app's git
    /// would not act on the piece for a chat, so the cut fails rather than leave a piece nothing
    /// can update.
    #[error(
        "'{branch}' was cut, but purlis could not note the branch it was cut for ({why}), so \
         it would not update or push the folder for a chat. The branch folder is there; remove it \
         and cut it again"
    )]
    BranchNotNoted { branch: String, why: String },
    /// A writing chat's cut whose base could not be recorded, taken back again
    /// ([`crate::chatpiece`]). `kept` is why the take-back failed, when it did, and then the
    /// folder and the branch are still there.
    #[error(
        "purlis could not record the branch '{branch}' was cut from ({why}), so it took the \
         worktree back{}",
        match kept {
            None => ".".to_string(),
            Some(why) => format!(", and could not ({why}): the worktree and its branch remain"),
        }
    )]
    CutTakenBack {
        branch: String,
        why: String,
        kept: Option<String>,
    },
    #[error(
        "'{piece}' has {} that {} nowhere else — refusing to remove. These \
         would be lost:\n{}\nPush the branch or merge it, or discard with --force",
        crate::counts::counted(*.count, "commit", "commits"),
        crate::counts::plural(*.count, "exists", "exist"),
        listed(.commits, *.count as usize)
    )]
    WouldLoseWork {
        piece: String,
        count: u32,
        /// `<short sha> <subject>`, newest first, at most [`NAMED`] of them.
        commits: Vec<String>,
    },
    /// A removal's refusal over the git state the folder alone holds ([`standing::OwnGit`],
    /// #1472): git deletes it with the folder, and neither its own guard nor a branch counts it.
    #[error(
        "'{piece}' holds git state of its own that removing it would delete — refusing to \
         remove. These would be lost:\n{}\nLook at them in the worktree, or discard with --force",
        listed(.held, .held.len())
    )]
    OwnState {
        piece: String,
        /// Each piece of it in words ([`standing::OwnGit::said`]).
        held: Vec<String>,
    },
    #[error(
        "could not determine whether '{piece}' holds git state of its own — refusing to \
         remove. Check the worktree by hand, or discard with --force"
    )]
    OwnUnknown { piece: String },
    /// The folder git still lists at this place is gone, and its commits may be kept by nothing
    /// but that record ([`commits_stay`]), so it is not cleared. `at` is the commit, where known.
    #[error("{}", holds_its_own_commits(.piece, .at.as_deref()))]
    HoldsItsOwnCommits { piece: String, at: Option<String> },
    /// git itself refused a step. `err` is what git printed: the terminal's `Display` keeps
    /// it, and the window never shows it, since it can name a path under the workspace or
    /// carry git's own `--force` advice (#1102). `name` is what the window calls the branch:
    /// the branch a cut asked for, or the piece's name for a removal, as the other removal
    /// refusals say it.
    #[error("git {what} failed:\n{err}")]
    GitRefused {
        what: GitStep,
        name: String,
        err: String,
    },
    /// A refusal charter put in words itself, beside what git did: `terminal` names the
    /// command-line repair `charter worktree` offers, and `window` says the same of a branch
    /// and its folder with no command in it (#989). `Display` reads as [`Refusal::GitRefused`]
    /// did, so the terminal's sentence is unchanged.
    #[error("git {what} failed:\n{terminal}")]
    Stuck {
        what: String,
        terminal: String,
        window: String,
    },
    /// **purlis is removing a folder at this place** (A2.3, design §3.4): its open marker
    /// stands, so nothing cuts a folder there again or clears it until that removal ends.
    #[error(
        "purlis is already removing {repo}'s branch folder '{piece}', so nothing was done \
         there. Use another name, or wait for the removal to end"
    )]
    BeingRemoved { repo: String, piece: String },
    /// Whether purlis is removing a folder at this place cannot be told: held (fail closed).
    #[error(
        "purlis could not tell whether it is removing {repo}'s branch folder '{piece}' \
         ({why}), so nothing was done there"
    )]
    BeingRemovedUnread {
        repo: String,
        piece: String,
        why: String,
    },
    #[error("could not {what} {path}: {why}")]
    Io {
        what: &'static str,
        path: String,
        why: String,
    },
}

impl Refusal {
    /// The refusal as the window says it: of a **branch** and its **folder**, never of a piece
    /// or a worktree (ADR 0072 §3/§4, V23d). `charter worktree` keeps the sentence its
    /// `Display` gives, where the difference between the two is the point.
    ///
    /// Exhaustive on purpose: a refusal added later reaches the window only once someone has
    /// chosen its words. A repo's or branch's own name passes through. When git refuses a step
    /// outright, its words stay in the terminal (#1102).
    pub fn in_window(&self) -> String {
        match self {
            Self::BadWorkspace(ws) => format!("'{ws}' does not name a workspace in this project."),
            // UI.8's start sentence: a branch cut at a folder being removed is a start there.
            Self::BeingRemoved { .. } => crate::sweep::START_ON_A_NEW_BRANCH.to_owned(),
            Self::BeingRemovedUnread { piece, why, .. } => format!(
                "purlis could not tell whether it is removing the folder '{piece}' ({why}), so \
                 it did nothing there. Start the chat on a new branch."
            ),
            Self::BadPiece(name) => format!(
                "'{name}' cannot name a branch's folder: use letters, digits, '.', '_' and '-', \
                 starting with a letter or digit."
            ),
            Self::PieceGoesElsewhere {
                piece,
                why: why @ crate::contain::Elsewhere::Packages,
            } => format!("purlis will not cut a branch called '{piece}': {why}."),
            Self::PieceGoesElsewhere { piece, .. } => format!(
                "purlis will not cut a branch called '{piece}': Windows reads that name as \
                 something else, so its folder would not be where purlis put it. Put a letter \
                 or a digit beside it."
            ),
            Self::Outside(_) => "purlis will not put this branch's folder there: a link or a \
                 '..' on the way would land it somewhere purlis did not check."
                .to_string(),
            // #1381, as the refusal above.
            Self::Relocated(_) => "this project's charter.toml moves where branches' folders go, \
                 which this version of purlis does not follow yet. Remove that setting to keep \
                 them in the project."
                .to_string(),
            Self::NotARepo(repo) => {
                format!("'{repo}' is not a git repository. Clone it into this workspace first.")
            }
            Self::BranchTaken { repo, branch } => format!(
                "branch '{branch}' already exists in {repo}. Pick another name, or delete that \
                 branch if nothing on it is needed."
            ),
            Self::BranchNamesARemote {
                repo,
                branch,
                remote,
            } => format!(
                "purlis will not make branch '{branch}' in {repo}: it reads as a branch of the \
                 remote '{remote}' and would stand in for it. Pick a name that does not start \
                 with '{remote}/'."
            ),
            Self::BranchNamesARef { repo, branch } => format!(
                "purlis will not make branch '{branch}' in {repo}: a name starting with 'refs/' \
                 reads as one of git's own refs. Pick a name that does not start with 'refs/'."
            ),
            Self::NoSuchPiece { ws, repo, piece } => {
                format!("{repo} in workspace '{ws}' has no branch folder called '{piece}'.")
            }
            Self::BranchNotNoted { branch, why } => format!(
                "purlis cut branch '{branch}' but could not note the branch the folder was cut \
                 for ({why}), so it would not update or push it for a chat."
            ),
            Self::BaseNotRecorded { branch, why } => format!(
                "purlis cut branch '{branch}' but could not record the branch it came from \
                 ({why}), so a merge would not know where to land it."
            ),
            Self::CutTakenBack {
                branch,
                why,
                kept: None,
            } => format!(
                "purlis could not record the branch {branch} was cut from ({why}), so it took \
                 {branch} back. Nothing was left behind."
            ),
            Self::CutTakenBack {
                branch,
                why,
                kept: Some(kept),
            } => format!(
                "purlis could not record the branch {branch} was cut from ({why}), and could \
                 not take it back ({kept}): the branch {branch} and its folder remain."
            ),
            // `what` is a path or "the worktrees of <repo>", neither of which is the window's
            // to show; `why` is git's own words.
            Self::Unreadable { why, .. } => format!(
                "purlis could not read what git says about this repo's branches ({why}), so \
                 it did nothing."
            ),
            Self::GitRefused {
                what: GitStep::Add,
                name,
                ..
            } => format!("git would not make branch '{name}' and its folder, so nothing was made."),
            Self::GitRefused {
                what: GitStep::Remove,
                name,
                ..
            } => format!("git would not remove the folder of '{name}', so nothing was removed."),
            Self::Stuck { window, .. } => window.clone(),
            Self::Io { what, why, .. } => format!("could not {what} the branch's folder: {why}"),
            Self::Dirty { piece } => format!(
                "'{piece}' has uncommitted changes, so purlis did not merge it. Commit or stash \
                 them first."
            ),
            Self::Uncommitted { piece, changes } => format!(
                "'{piece}' has uncommitted changes, so purlis left its folder where it is. \
                 These would be lost:\n{}",
                listed(changes, changes.len())
            ),
            Self::DirtUnknown { piece } => format!(
                "purlis could not tell whether '{piece}' holds uncommitted changes, so it left \
                 its folder where it is. Look in it by hand."
            ),
            Self::UniqueUnknown { piece } => format!(
                "purlis could not tell whether '{piece}' holds commits that exist nowhere else, \
                 so it left its folder where it is. Look in it by hand."
            ),
            Self::WouldLoseWork {
                piece,
                count,
                commits,
            } => format!(
                "'{piece}' has {} that {} nowhere else, so purlis left its \
                 folder where it is. These would be lost:\n{}",
                crate::counts::counted(*count, "commit", "commits"),
                crate::counts::plural(*count, "exists", "exist"),
                listed(commits, *count as usize)
            ),
            // What is held is not listed: its names are git's own, of where that state lives.
            Self::OwnState { piece, .. } => format!(
                "'{piece}' holds git state only its folder keeps (a ref only it has, or its own \
                 settings), so purlis left its folder where it is. Look in it by hand."
            ),
            Self::HoldsItsOwnCommits { piece, at } => holds_its_own_commits(piece, at.as_deref()),
            Self::OwnUnknown { piece } => format!(
                "purlis could not tell whether '{piece}' holds git state only its folder keeps, \
                 so it left its folder where it is. Look in it by hand."
            ),
            Self::BadRepo(_)
            | Self::BadBranch(_)
            | Self::BadBranchName(_)
            | Self::GitUnavailable(_) => self.to_string(),
        }
    }
}

/// The git step a [`Refusal::GitRefused`] names. `Display` is the command's own words, for the
/// terminal; the window's sentence is chosen per step in [`Refusal::in_window`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitStep {
    /// `git worktree add`: a cut.
    Add,
    /// `git worktree remove`: a removal, or the clearing of a gone folder's record.
    Remove,
}

impl std::fmt::Display for GitStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Add => "worktree add",
            Self::Remove => "worktree remove",
        })
    }
}

/// What a cut found to say about the branch it made. `Display` is `charter worktree add`'s
/// sentence; [`Note::in_window`] is the window's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// The clone has uncommitted changes, which stay in it.
    Dirty { repo: String },
    /// charter could not read whether the clone is clean.
    DirtUnknown { repo: String },
    /// The layer did not land, and why — a sentence naming the path and the repair.
    Unwired { why: String },
    /// What bringing the base up to its remote found to say ([`fresh::Fresh::notes`]): the
    /// base was behind it and left where it is, or had moved on from it (#3903).
    Fresh(String),
    /// No default branch of the remote could be read, or the clone has none of that name, so
    /// the branch was cut from the clone's HEAD, as `purlis worktree add` does then (#3903). A
    /// dispatch says it only of a clone with no remote: where it has one that does not answer,
    /// its cut is refused instead (#7870).
    FromHead { repo: String },
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dirty { repo } => write!(
                f,
                "{repo} has uncommitted changes — they stay in the clone and are NOT carried \
                 into the worktree."
            ),
            Self::DirtUnknown { repo } => {
                write!(
                    f,
                    "{repo}: purlis could not read whether the clone is clean."
                )
            }
            Self::Unwired { why } => f.write_str(&unwired_warning(why)),
            Self::Fresh(said) => f.write_str(said),
            Self::FromHead { repo } => write!(
                f,
                "purlis could not read which branch {repo}'s remote names its default, or the \
                 clone has no branch of that name, so the new branch is cut from the clone's \
                 current commit."
            ),
        }
    }
}

impl Note {
    /// The note as the window says it, of the branch (ADR 0072 §3/§4).
    ///
    /// An unwired folder is said without the path and repair the CLI names: a chat started on
    /// the branch writes the layer or refuses with its own sentence, so that is where the
    /// detail reaches the operator.
    pub fn in_window(&self) -> String {
        match self {
            Self::Dirty { repo } => format!(
                "{repo} has uncommitted changes. They stay where they are, and the new branch \
                 does not have them."
            ),
            Self::DirtUnknown { repo } => {
                format!("purlis could not read whether {repo} has uncommitted changes.")
            }
            Self::Unwired { .. } => "purlis could not write its layer into the new branch's \
                 folder. A chat started on it writes the layer, or says why it cannot."
                .to_string(),
            Self::Fresh(said) => said.clone(),
            Self::FromHead { repo } => format!(
                "purlis could not read which branch {repo}'s remote names its default, so the \
                 new branch starts from the commit the clone is on."
            ),
        }
    }
}

/// How many changed paths or commits a refusal names before it says how many more there are.
pub const NAMED: usize = 10;

/// A refusal's list: one indented line each for the first [`NAMED`], and a count of the rest
/// out of `total` — which for commits is git's count, not the length of the list read.
fn listed(items: &[String], total: usize) -> String {
    let mut lines: Vec<String> = items
        .iter()
        .take(NAMED)
        .map(|item| format!("    {item}"))
        .collect();
    let shown = lines.len();
    if total > shown {
        lines.push(format!("    … and {} more", total - shown));
    }
    lines.join("\n")
}

/// This workspace's worktree root: `workspaces/<ws>/.worktrees`.
pub fn root_of(plane: &Path, ws: &str) -> PathBuf {
    plane.join("workspaces").join(ws).join(DIR_NAME)
}

/// Where a piece lives, with every component checked BEFORE it is joined.
pub fn path_for(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<PathBuf, Refusal> {
    if !crate::contain::workspace_name_ok(ws) {
        return Err(Refusal::BadWorkspace(ws.to_string()));
    }
    if !crate::contain::repo_name_ok(repo) {
        return Err(Refusal::BadRepo(repo.to_string()));
    }
    if !name::piece_name_ok(piece) {
        return Err(Refusal::BadPiece(piece.to_string()));
    }
    Ok(root_of(plane, ws).join(repo).join(piece))
}

/// A plane that moves its worktree root elsewhere is refused by name, not followed (#1381).
pub(crate) fn relocation_refusal(plane: &Path) -> Result<(), Refusal> {
    if let Some(declared) = crate::steer::var_os("PURLIS_WORKTREES") {
        return Err(Refusal::Relocated(declared.to_string_lossy().into_owned()));
    }
    let Ok(text) = std::fs::read_to_string(crate::names::manifest(plane)) else {
        return Ok(());
    };
    let Ok(doc) = text.parse::<toml::Table>() else {
        return Ok(());
    };
    match doc
        .get("plane")
        .and_then(|p| p.as_table())
        .and_then(|p| p.get("worktrees"))
        .and_then(|w| w.as_str())
    {
        Some(declared) => Err(Refusal::Relocated(declared.to_string())),
        None => Ok(()),
    }
}

/// The clone a piece is cut from, checked to be one.
pub(crate) fn clone_dir(plane: &Path, ws: &str, repo: &str) -> Result<PathBuf, Refusal> {
    // Checked here and not only in `path_for`: `list` and `clone_dir` are public entry
    // points that never call it, and `repo` was being joined straight on — so
    // `list(plane, ws, "../beta/repo")` ran git in another workspace's clone.
    if !crate::contain::workspace_name_ok(ws) {
        return Err(Refusal::BadWorkspace(ws.to_string()));
    }
    if !crate::contain::repo_name_ok(repo) {
        return Err(Refusal::BadRepo(repo.to_string()));
    }
    let clone = clone_within(plane, ws, repo)?;
    let seen = git::run(&clone, &["rev-parse", "--git-dir"], git::READ)?;
    if !seen.ok() {
        return Err(not_read(repo, &seen.err));
    }
    Ok(clone)
}

/// **The folder of `repo`'s clone in workspace `ws`, held to the workspace**: [`clone_folder`],
/// reached without a link or a `..` out of it ([`within_workspace`]), as the listing reads it.
/// Whether it is a repo is not asked.
pub fn clone_within(plane: &Path, ws: &str, repo: &str) -> Result<PathBuf, Refusal> {
    Ok(within_workspace(
        plane,
        ws,
        &clone_folder(plane, ws, repo)?,
    )?)
}

/// **The folder of `repo`'s clone in workspace `ws`**, in either layout ([`crate::repofolder::folder`]),
/// with the resolver's refusal said as this module says it. Nothing about the folder is checked
/// here but its name and its workspace: a caller gates it ([`within_workspace`]) as it gated the
/// path it joined by hand before.
pub fn clone_folder(plane: &Path, ws: &str, repo: &str) -> Result<PathBuf, Refusal> {
    use crate::repofolder::{Refused, Trouble};
    crate::repofolder::folder(plane, ws, repo).map_err(|refused| match refused {
        Refused::NotARepoName(name) => Refusal::BadRepo(name),
        Refused::Trouble(Trouble::Outside(outside)) => Refusal::Outside(outside),
        Refused::Trouble(Trouble::Unreadable { ws, why }) => Refusal::Unreadable { what: ws, why },
        // Only a new repo's place is refused for these, and `folder` never answers them.
        other @ (Refused::RepoNamedRepos { .. } | Refused::ReposNotAFolder { .. }) => {
            Refusal::Unreadable {
                what: ws.to_string(),
                why: other.to_string(),
            }
        }
    })
}

/// Why `repo`'s folder was not read, from what its refused git call wrote: the link check's own
/// sentence where it refused the call (#1476), so the window says why and not that there is no
/// repository; otherwise, that there is none.
pub(crate) fn not_read(repo: &str, said: &str) -> Refusal {
    match link::sentence_in(said) {
        Some(why) => Refusal::Unreadable {
            what: repo.to_string(),
            why: why.to_string(),
        },
        None => Refusal::NotARepo(repo.to_string()),
    }
}

/// Whether a tree holds uncommitted changes — in three states, never two.
///
/// A `git status` that failed writes nothing to stdout, and `""` read as "clean" is how every
/// way this call can fail reached the guards that gate a deletion as *nothing to lose*
/// (charter #917). A `bool` cannot carry the difference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dirt {
    Clean,
    Dirty,
    Unknown,
}

/// [`Dirt`] for one tree, for a caller outside this module.
///
/// `charter workspace remove` asks the same question `wt remove` does, and it has to get the
/// same answer: a workspace that deleted a worktree `wt remove` would have refused over is
/// charter#91 again, one command along.
pub fn dirt_of(tree: &Path) -> Dirt {
    match changes(tree) {
        Some(changes) if changes.is_empty() => Dirt::Clean,
        Some(_) => Dirt::Dirty,
        None => Dirt::Unknown,
    }
}

/// How many commits this tree holds that no other ref reaches, or `None` when git would not
/// say. What removing the worktree alone would lose: a clone's own removal asks more
/// ([`crate::wscmd::clone_at_risk`]), for another local branch goes with the clone.
pub fn unique_commits_of(tree: &Path, branch: Option<&str>) -> Option<u32> {
    // A `Refusal` here means git could not be run at all, which is the same "charter does not
    // know" the `Ok(None)` inside stands for.
    unique_commits(tree, branch).ok().flatten()
}

/// The paths `git status --porcelain` reports, as it prints them (`?? new.txt`, ` M a.rs`),
/// or `None` when git could not say — [`Dirt`]'s three states, with the dirt spelled out.
/// What a branch moved under the folder reads as is set aside ([`but_the_move`]).
fn changes(tree: &Path) -> Option<Vec<String>> {
    match git::run(tree, &["status", "--porcelain"], git::READ) {
        Ok(seen) if seen.ok() => Some(but_the_move(
            tree,
            seen.out
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect(),
        )),
        _ => None,
    }
}

/// How far back along HEAD's first parents [`moved_from`] looks for the commit a folder still
/// holds: a branch the steward moves ahead under a folder moves by a fix or a few, and the
/// bound keeps one read of a folder to a fixed number of git calls whatever the history
/// behind it.
const HELD_WITHIN: &str = "16";

/// **The commit a folder still holds where its branch was moved ahead under it** (#8089): the
/// nearest ancestor of HEAD, within [`HELD_WITHIN`] first parents, whose tree the folder's
/// index reads exactly as, where the branch has since been moved from outside the folder
/// (`git update-ref` in the clone, as the steward lands a fix) to a commit after it. `None`
/// otherwise, and where git would not say.
///
/// The folder's HEAD reflog is not asked: whether it holds an entry, and what `HEAD@{0}`
/// names, differ between git versions and `core.logAllRefUpdates` (#8097: Apple git 2.39
/// found the commit there and the Linux runner's git did not). The index is what the folder
/// holds, so it is compared itself, by reads only: `git write-tree` would take the folder's
/// `index.lock` and rewrite its index, under a chat that may be committing there. That the
/// commit is an ancestor of HEAD is what makes setting the move aside sound: every file the
/// index holds is then in a commit the branch reaches, and [`unique_commits`] still guards
/// the branch's own commits.
fn moved_from(tree: &Path) -> Option<String> {
    let answered = |args: &[&str]| {
        git::run(tree, args, git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.line().trim().to_owned())
    };
    // Exit 0 only where the index and that commit's tree are the same; 1 where they differ,
    // and anything else where git could not say, which is not "the same".
    let index_reads_as = |commit: &str| answered(&["diff", "--cached", "--quiet", commit, "--"]);
    // An index that reads as HEAD has no line to set aside: one call, not the walk.
    if index_reads_as("HEAD").is_some() {
        return None;
    }
    let ancestors = answered(&[
        "log",
        "--first-parent",
        "--max-count",
        HELD_WITHIN,
        "--format=%H",
        "HEAD^{commit}",
        "--",
    ])?;
    // The first line is HEAD itself, which the index does not read as.
    ancestors
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|commit| !commit.is_empty())
        .find(|commit| index_reads_as(commit).is_some())
        .map(str::to_owned)
}

/// `lines` of `git status --porcelain` in `tree`, less **what only its branch's move under it
/// put there** (#8089): where [`moved_from`] finds the folder's index reading exactly as an
/// ancestor of HEAD, a line that differs only between the index and HEAD (`M  a.rs`,
/// `D  b.rs`) is that move and nothing else. An edit in the working tree, a new file and a
/// conflict each keep their line, as does every line where the index is anything else.
pub(crate) fn but_the_move(tree: &Path, lines: Vec<String>) -> Vec<String> {
    let only_staged = |line: &String| {
        let mut marks = line.chars();
        matches!(
            (marks.next(), marks.next()),
            (Some(staged), Some(' ')) if !matches!(staged, ' ' | '?' | '!')
        )
    };
    // The walk runs only where there is a line it could set aside.
    if !lines.iter().any(only_staged) || moved_from(tree).is_none() {
        return lines;
    }
    lines
        .into_iter()
        .filter(|line| !only_staged(line))
        .collect()
}

fn dirt(tree: &Path) -> Dirt {
    match git::run(tree, &["status", "--porcelain"], git::READ) {
        Ok(seen) if seen.ok() => {
            if seen.out.trim().is_empty() {
                Dirt::Clean
            } else {
                Dirt::Dirty
            }
        }
        _ => Dirt::Unknown,
    }
}

/// The base a new piece gets: a branch, or a commit when HEAD is detached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    Branch(String),
    Detached(String),
}

fn head_of(tree: &Path) -> Result<Base, Refusal> {
    let branch = git::run(tree, &["branch", "--show-current"], git::READ)?;
    if branch.ok() && !branch.line().is_empty() {
        return Ok(Base::Branch(branch.line().to_string()));
    }
    let sha = git::run(tree, &["rev-parse", "--short", "HEAD"], git::READ)?;
    // A failed `rev-parse` used to become `Detached("")`, which `merge` then reported as
    // "on a detached HEAD at " — an empty sha and the wrong diagnosis for a broken tree.
    //
    // `||` against `&&` here cannot be told apart through git, and the mutation run excludes
    // it on that ground (`.cargo/mutants.toml`): a failed `rev-parse --short HEAD` writes
    // nothing to stdout (measured outside a repository and on an unborn branch, git 2.50),
    // and one that succeeds always writes a sha — even for a HEAD holding the null sha. So
    // the two halves are never apart. Equivalent over git's behaviour, not its contract;
    // `repos::commit_at` rests on the same measurement.
    if !sha.ok() || sha.line().is_empty() {
        return Err(Refusal::Unreadable {
            what: tree.display().to_string(),
            why: if sha.err.trim().is_empty() {
                "git could not read HEAD".into()
            } else {
                sha.err.trim().to_string()
            },
        });
    }
    Ok(Base::Detached(sha.line().to_string()))
}

fn branch_exists(clone: &Path, branch: &str) -> Result<bool, Refusal> {
    // `show-ref --verify`, not `rev-parse --verify`: the latter still applies git's revision
    // grammar, so `refs/heads/@` RESOLVES and a branch named `@` is reported as existing when
    // it does not. `show-ref --verify` asks only whether the ref is there.
    let seen = git::run(
        clone,
        &["show-ref", "--verify", "--quiet", &name::as_ref(branch)],
        git::READ,
    )?;
    Ok(seen.ok())
}

/// Whether any remote of `clone` has a remote-tracking branch of this name.
///
/// A branch purlis cuts is the chat's own for the forge route (it may push it although it is on
/// the forge): so a cut may not take the name of a branch the clone has seen on a remote, or a
/// chat could cut `phase-1-proven` and push over a colleague's branch.
fn branch_on_a_remote(clone: &Path, branch: &str) -> Result<bool, Refusal> {
    let remotes = git::run(clone, &["remote"], git::READ)?;
    for remote in remotes.out.lines().map(str::trim).filter(|r| !r.is_empty()) {
        let seen = git::run(
            clone,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/remotes/{remote}/{branch}"),
            ],
            git::READ,
        )?;
        if seen.ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What a branch's name may not start with, in any case ([`add_vetted`], #8632).
const REFS: &str = "refs/";

/// The remote of the clone at `clone` that `branch` reads as a branch of
/// ([`fresh::split_remote`]), whether that remote has the branch yet or not. Refused where git
/// cannot list the remotes: a name that may shadow one is not minted on a guess.
fn remote_it_names(clone: &Path, branch: &str) -> Result<Option<String>, Refusal> {
    let listed = git::run(clone, &["remote"], git::READ)?;
    if !listed.ok() {
        return Err(Refusal::Unreadable {
            what: "the clone's remotes".to_string(),
            why: crate::gitstate::said(&listed),
        });
    }
    let remotes: Vec<&str> = listed.out.lines().map(str::trim).collect();
    // Case folded (#8632): on a filesystem that folds case, as macOS's does, the loose ref of
    // a branch `Origin/x` answers for `origin/x`.
    let folded: Vec<String> = remotes.iter().map(|remote| remote.to_lowercase()).collect();
    let folded: Vec<&str> = folded.iter().map(String::as_str).collect();
    let branch = branch.to_lowercase();
    Ok(
        fresh::split_remote(&branch, &folded).and_then(|(remote, _)| {
            let at = folded.iter().position(|folded| *folded == remote)?;
            Some(remotes[at].to_owned())
        }),
    )
}

/// A piece, cut.
#[derive(Debug, Clone)]
pub struct Added {
    pub path: PathBuf,
    pub branch: String,
    pub base: Base,
    pub warnings: Vec<Note>,
}

/// What a worktree charter cut does not have, said where the CLI operator will see it.
///
/// Python's `charter wt add` wires the guest layer before it prints `enter: cd <path> &&
/// claude` (charter #951), and since M1.x so does this one — so this sentence is now what a
/// cut says only when the wire did **not** land. The verb is spelled the same as Python's, so
/// a tree that is missing the layer says so rather than letting the operator infer a
/// guarantee from a command name.
pub fn unwired_warning(why: &str) -> String {
    format!(
        "this worktree has no purlis layer: no persona agents, no ask/deny rules, no \
         $CHARTER_HARNESS. A harness started here runs without them. {why}"
    )
}

pub fn add(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    branch: Option<&str>,
) -> Result<Added, Refusal> {
    add_from(plane, ws, repo, piece, branch, None)
}

/// Where a piece is cut from, where that is not the clone's own HEAD (#1472): the branch
/// another worktree of the same clone is on, and that worktree's folder, as the clone's own
/// `git worktree list` reports them. A task asked for by a chat that works in a worktree is
/// cut from that chat's branch, so it sees the chat's commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The branch the piece is cut from, and recorded as its base: what `merge` lands it into.
    pub branch: String,
    /// The worktree that branch is checked out in: what the dirty-tree note is read from.
    /// `None` where no worktree has it checked out, and there is no tree to read.
    pub tree: Option<PathBuf>,
    /// The remote-tracking branch to cut from in the branch's place, where the branch is behind
    /// it and could not be brought up ([`fresh::Fresh::instead`]); `None`, the branch itself.
    pub at: Option<String>,
}

/// [`add`], cut from branch `base` of the clone by name (`purlis worktree add --base`, qw387):
/// the branch is brought up to its remote first where it may be ([`fresh::bring_up`]), the
/// piece is cut from it, and it is recorded as the piece's base. A remote-tracking branch
/// (`origin/main`) is cut from as it is and recorded as the clone's branch of the same name
/// (#3836). Answers what bringing it up did, for the command to say.
pub fn add_based(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    branch: Option<&str>,
    base: &str,
    vet: Option<Vet<'_>>,
) -> Result<(Added, fresh::Fresh), Refusal> {
    relocation_refusal(plane)?;
    path_for(plane, ws, repo, piece)?;
    let clone = clone_dir(plane, ws, repo)?;
    let fresh = fresh::bring_up(&clone, base)?;
    let start = Start {
        branch: fresh.branch.clone(),
        tree: fresh::checked_out_in(&clone, &fresh.branch)?,
        at: fresh.instead.clone(),
    };
    let added = add_vetted(plane, ws, repo, piece, branch, Some(&start), vet)?;
    Ok((added, fresh))
}

/// [`add`], cut from `from` where one is given, and from the clone's HEAD otherwise.
///
/// **The start is a branch of the clone, by name**, fully qualified when git is handed it, so
/// a branch named like a commit or `@` cannot be read as anything else; one the clone does not
/// have is refused before anything is cut. The base recorded is that branch, so [`merge`]
/// lands the piece into it, in whichever tree has it checked out.
pub fn add_from(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    branch: Option<&str>,
    from: Option<&Start>,
) -> Result<Added, Refusal> {
    add_vetted(plane, ws, repo, piece, branch, from, None)
}

/// What judges a cut before git makes it: the clone, the start as git is handed it (`None`,
/// the clone's HEAD), and the folder it will be checked out into; a sentence refuses it.
pub type Vet<'a> = &'a dyn Fn(&Path, &str, &Path) -> Result<(), String>;

/// [`add_from`], with `vet` asked about the start just before git cuts from it (qw387): an
/// app-run cut for a sandboxed chat is judged as the chat's own checkout would be.
pub fn add_vetted(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    branch: Option<&str>,
    from: Option<&Start>,
    vet: Option<Vet<'_>>,
) -> Result<Added, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    // `add` is the MINT, and `path_for` — which `list`, `remove` and `merge` also call — is
    // not: a piece cut by an earlier charter under a name Windows resolves elsewhere still
    // has to be listable and removable here (charter-app#96). `piece_name_ok`'s alphabet
    // admits `nul` and `alpha.`, so the rule is asked once, here.
    crate::contain::mintable(piece).map_err(|why| Refusal::PieceGoesElsewhere {
        piece: piece.to_string(),
        why,
    })?;
    let asked = branch.unwrap_or(piece);
    name::branch_name_ok(asked)?;
    // A folder another removal has the place of is never cut there again (A2.3): that
    // removal, rolled forward, would take the new folder for its own.
    not_marked(plane, ws, repo, piece)?;

    let clone = clone_dir(plane, ws, repo)?;

    // `--branch` RESOLVES as well as validating: measured, `@{-1}` prints the previously
    // checked-out branch and exits 0. The name charter uses, records and reports is the one
    // git PRINTED, never the one it was handed.
    let checked = git::run(&clone, &["check-ref-format", "--branch", asked], git::READ)?;
    if !checked.ok() {
        return Err(Refusal::BadBranchName(asked.to_string()));
    }
    let branch = checked.line().to_string();
    name::branch_name_ok(&branch)?;

    if branch_exists(&clone, &branch)? || branch_on_a_remote(&clone, &branch)? {
        return Err(Refusal::BranchTaken {
            repo: repo.to_string(),
            branch,
        });
    }
    // A branch named `refs/heads/x` has the ref `refs/heads/refs/heads/x`, which git's rules
    // for a short name find for `refs/heads/x` where that is not there (#8632).
    if branch
        .get(..REFS.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(REFS))
    {
        return Err(Refusal::BranchNamesARef {
            repo: repo.to_string(),
            branch,
        });
    }
    // A branch named `origin/x` would shadow the remote-tracking `origin/x` wherever a
    // recorded base is looked up ([`base_ref`] reads `refs/heads` first), so a piece cut from
    // that base would read as landed and deletable while its commits are nowhere else.
    if let Some(remote) = remote_it_names(&clone, &branch)? {
        return Err(Refusal::BranchNamesARemote {
            repo: repo.to_string(),
            branch,
            remote,
        });
    }

    let (base, dirt_of) = match from {
        Some(start) => {
            name::branch_name_ok(&start.branch)?;
            if !branch_exists(&clone, &start.branch)? {
                return Err(Refusal::Unreadable {
                    what: format!("the branch '{}'", start.branch),
                    why: format!("{repo} does not have it, so nothing was cut from it"),
                });
            }
            (Base::Branch(start.branch.clone()), start.tree.clone())
        }
        None => (head_of(&clone)?, Some(clone.clone())),
    };
    let mut warnings = Vec::new();
    match dirt_of.as_deref().map(dirt) {
        Some(Dirt::Dirty) => warnings.push(Note::Dirty {
            repo: repo.to_string(),
        }),
        Some(Dirt::Unknown) => warnings.push(Note::DirtUnknown {
            repo: repo.to_string(),
        }),
        Some(Dirt::Clean) | None => {}
    }

    // The confinement checks sit HERE, immediately before the write, and not at the top of
    // the function. Five git subprocesses run above — a window of tens of milliseconds, in
    // which a racer that swapped `.worktrees/<repo>` for a symlink won 8 attempts out of 8.
    // What remains is the structural check-then-open race `contain.rs` documents as accepted;
    // what was here before was a race anyone could win at leisure.
    // One call, not two. `no_link_on_the_way` walks EVERY component below the anchor, so the
    // path check already covers `.worktrees` and `.worktrees/<repo>`; a separate parent check
    // is a call that cannot fail on its own, and a guard no mutation can turn red is a guard
    // nothing is testing.
    let path = within_workspace(plane, ws, &path)?;
    let parent = path
        .parent()
        .expect("a piece path has a parent")
        .to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|why| Refusal::Io {
        what: "create",
        path: parent.display().to_string(),
        why: why.to_string(),
    })?;
    // Untimed: this checks out a tree, and a killed `worktree add` leaves the registration
    // written and the checkout half-done.
    //
    // No `--` separator: `git worktree add` does not take one, and does not need one here.
    // The path is absolute and the piece name cannot start with `-`, so neither argument can
    // be read as an option.
    let shown_path = path.display().to_string();
    // A remote-tracking branch is cut from only as `fresh` named it, by its full name.
    let start_ref = from.map(|start| match &start.at {
        Some(at) if at.starts_with("refs/remotes/") => at.clone(),
        _ => name::as_ref(&start.branch),
    });
    // The start, read once as a commit id: what is judged is what is checked out, whatever a
    // ref names by the time git runs (qw387). The base is recorded by its name below.
    let named = start_ref.as_deref().unwrap_or("HEAD");
    let at = git::run(
        &clone,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{named}^{{commit}}"),
        ],
        git::READ,
    )?;
    let start = at.line().trim().to_owned();
    if !at.ok() || start.is_empty() || start.starts_with('-') {
        return Err(Refusal::Unreadable {
            what: format!("'{named}'"),
            why: format!("{repo} has no commit there, so nothing was cut from it"),
        });
    }
    if let Some(vet) = vet {
        vet(&clone, &start, &path).map_err(|why| Refusal::Stuck {
            what: "worktree add".to_owned(),
            terminal: why.clone(),
            window: why,
        })?;
    }
    let args = ["worktree", "add", "-b", &branch, &shown_path, &start];
    let created = git::run_untimed(&clone, &args)?;
    if !created.ok() {
        return Err(Refusal::GitRefused {
            what: GitStep::Add,
            name: branch.clone(),
            err: created.err,
        });
    }

    // The branch this folder is cut for, in the app's own notes (#7594): the app's git holds
    // `HEAD` to it, never to the folder's name, which `--branch` makes a different string. A
    // piece without the note is noted from the branch it is on at its first use.
    if let Err(why) = record::note_branch(plane, &path, &branch) {
        return Err(Refusal::BranchNotNoted { branch, why });
    }

    // Recorded on the BRANCH, which `--branch` makes a different string from the piece, and
    // with `--replace-all`, because a key already holding two values cannot be overwritten by
    // a plain `git config` (exit 5).
    //
    // A detached HEAD records its sha, so `merge` can say what happened at cut time instead
    // of reporting the piece as one charter never cut.
    let recorded = match &base {
        Base::Branch(b) => b.clone(),
        Base::Detached(sha) => format!("{DETACHED_PREFIX}{sha}"),
    };
    let wrote = git::run(
        &clone,
        &["config", "--replace-all", &base_key(&branch), &recorded],
        git::READ,
    )?;
    if !wrote.ok() {
        // Not dropped with `let _`: this is the one fact ADR 0027 says charter must remember,
        // and without it `merge` is permanently unavailable for this branch. The worktree
        // exists, so the message says so and names the repair rather than pretending.
        return Err(Refusal::BaseNotRecorded {
            branch,
            why: wrote.err.trim().to_string(),
        });
    }

    // The layer, written into the tree that was just cut and hidden in the exclude the clone
    // reads. A cut that could not be wired is still a cut — the tree and the branch exist and
    // saying otherwise would be a lie — so this is a warning naming the repair rather than a
    // refusal that would have to undo a checkout.
    let layered = crate::guest::wire(plane, &path);
    if !layered.complete() {
        warnings.push(Note::Unwired {
            why: layered.refusal(&path),
        });
    }
    // Said once purlis is done writing there, so no chat's look tells this folder as one that
    // appeared (#5702). Outside a sandbox only: a chat that runs this itself can't write it.
    if let Err(why) = crate::sandbox::arrived::made_by_the_app(plane, &path) {
        tracing::debug!(
            "purlis: {} was not recorded as made ({why})",
            path.display()
        );
    }
    Ok(Added {
        path,
        branch,
        base,
        warnings,
    })
}

/// **What [`readd`] checks a folder out on** (design §3.7 steps 4 and 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readd<'a> {
    /// A branch the clone has now, by its name.
    Branch(&'a str),
    /// No branch: detached at this whole commit id.
    Detached(&'a str),
}

/// Whether a file the attributes of the checkout at `tree` give git-lfs's filter is there.
pub(crate) fn names_large_files(tree: &Path) -> bool {
    git::run(tree, &["ls-files", "--", ":(attr:filter=lfs)"], git::READ)
        .is_ok_and(|run| run.ok() && !run.out.trim().is_empty())
}

/// **Whether clearing `stale`, git's record of a folder that is gone, loses no commit** before a
/// folder is checked out at its place on `on`. Only that record's HEAD may reach what the folder
/// was at, and git deletes such commits once it is cleared. So it is at `on` itself, or a
/// branch, a remote's branch or a removal's hidden ref holds its commit. A branch it names that
/// is there holds it, whichever that is. What cannot be told is `false`.
fn commits_stay(clone: &Path, stale: &Piece, on: Readd<'_>) -> bool {
    let at_it = match on {
        Readd::Branch(branch) => stale.branch.as_deref() == Some(branch),
        Readd::Detached(commit) => stale.head.as_deref() == Some(commit),
    };
    at_it
        || stale
            .head
            .as_deref()
            .is_some_and(|head| standing::a_ref_keeps(clone, head))
}

/// What is said of a gone folder whose commits nothing else may keep, and what to do about it.
fn holds_its_own_commits(piece: &str, at: Option<&str>) -> String {
    let then = at.map_or_else(String::new, |at| {
        format!(" Make a branch at its commit `{at}`, then try again.")
    });
    format!(
        "git still lists a folder named `{piece}` that is gone, and it may hold commits nothing \
         else keeps, so nothing was changed.{then}"
    )
}

/// **A removed folder, checked out again on what is there** (R-175, design §3.7 step 4): `git
/// worktree add -- <path> <branch>` on a branch the clone has, or `--detach` at a whole commit,
/// where [`add`] and [`add_from`] would cut a new branch. Nothing is made but the folder: the
/// branch must already be there, its base and layer are Restore's to write. The same checks as
/// a cut before git runs: every name checked, the place under no open mark (A2.3), and the path
/// inside its workspace with no link on the way.
pub fn readd(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    on: Readd<'_>,
) -> Result<PathBuf, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    crate::contain::mintable(piece).map_err(|why| Refusal::PieceGoesElsewhere {
        piece: piece.to_string(),
        why,
    })?;
    not_marked(plane, ws, repo, piece)?;
    let clone = clone_dir(plane, ws, repo)?;
    let named = match on {
        Readd::Branch(branch) => {
            name::branch_name_ok(branch)?;
            if !name::plain_branch(branch) {
                return Err(Refusal::BadBranchName(branch.to_owned()));
            }
            let there = git::run(
                &clone,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "--",
                    &name::as_ref(branch),
                ],
                git::READ,
            )?;
            if !there.ok() {
                return Err(Refusal::Unreadable {
                    what: format!("the branch '{branch}'"),
                    why: format!("{repo} does not have it, so no folder was checked out on it"),
                });
            }
            branch
        }
        Readd::Detached(commit) => {
            if !crate::finished::merged::whole_commit(commit) {
                return Err(Refusal::Unreadable {
                    what: format!("'{commit}'"),
                    why: "it is not a whole commit id, so no folder was checked out at it"
                        .to_owned(),
                });
            }
            commit
        }
    };
    // Checked immediately before the write, as a cut checks it ([`add_vetted`]).
    let path = within_workspace(plane, ws, &path)?;
    let parent = path
        .parent()
        .expect("a piece path has a parent")
        .to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|why| Refusal::Io {
        what: "create",
        path: parent.display().to_string(),
        why: why.to_string(),
    })?;
    // git's record of a folder that is gone from this place would refuse the checkout: this
    // folder's alone is cleared, never every one git could prune, and only where its commits
    // stay without it.
    match stale_at(plane, ws, repo, piece, &path) {
        Ok(stale) if commits_stay(&clone, &stale, on) => {
            clear_found(plane, ws, piece, stale, &clone)?;
        }
        Ok(stale) => {
            return Err(Refusal::HoldsItsOwnCommits {
                piece: piece.to_owned(),
                at: stale
                    .head
                    .filter(|head| crate::finished::merged::whole_commit(head))
                    .filter(|head| head.contains(|c: char| c != '0')),
            });
        }
        Err(Refusal::NoSuchPiece { .. }) => {}
        Err(why) => return Err(why),
    }
    let shown = path.display().to_string();
    let args: Vec<&str> = match on {
        // Never a branch guessed from a remote's: only the branch checked above is checked out.
        Readd::Branch(_) => vec!["worktree", "add", "--no-guess-remote", "--", &shown, named],
        Readd::Detached(_) => vec![
            "worktree",
            "add",
            "--detach",
            "--no-guess-remote",
            "--",
            &shown,
            named,
        ],
    };
    // Untimed, as a cut's: this checks out a tree.
    let added = git::run_untimed(&clone, &args)?;
    if !added.ok() {
        return Err(Refusal::GitRefused {
            what: GitStep::Add,
            name: named.to_owned(),
            err: added.err,
        });
    }
    if let Readd::Branch(branch) = on
        && let Err(why) = record::note_branch(plane, &path, branch)
    {
        return Err(Refusal::BranchNotNoted {
            branch: branch.to_owned(),
            why,
        });
    }
    Ok(path)
}

/// **What may take a folder off the branch a new one is wanted on** ([`add_on`], #10674): asked with
/// that folder and the commit the remote has the branch at, once nothing else refuses the cut. An
/// error says why it was not, and is empty where there is nothing to say.
pub type Frees<'a> = &'a dyn Fn(&Path, &str) -> Result<(), String>;

/// The [`Frees`] that frees none.
pub fn frees_none(_: &Path, _: &str) -> Result<(), String> {
    Err(String::new())
}

/// **A piece on a branch that is there already** (#10313): branch `branch` as
/// `refs/remotes/<remote>/<branch>` has it, checked out in a folder of its own. The clone's own
/// branch of that name is made following it where there is none, and moved forward to it where it
/// is only behind; one that holds commits the remote's does not is refused and left alone, as is
/// one checked out in another folder that `frees` does not take off it. A folder that had it and is
/// gone lets it go ([`let_go_where_gone`]). `base` is recorded as what it was cut from where nothing is
/// recorded for it yet. `vet` judges the commit before anything is written.
pub fn add_on(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    (remote, branch): (&str, &str),
    base: &str,
    (vet, frees): (Vet<'_>, Frees<'_>),
) -> Result<Added, Refusal> {
    let stuck = |why: String| Refusal::Stuck {
        what: "worktree add".to_owned(),
        terminal: why.clone(),
        window: why,
    };
    if !name::plain_branch(branch) {
        return Err(Refusal::BadBranchName(branch.to_owned()));
    }
    let path = path_for(plane, ws, repo, piece)?;
    let clone = clone_dir(plane, ws, repo)?;
    let tracking = format!("refs/remotes/{remote}/{branch}");
    let short = format!("{remote}/{branch}");
    let theirs = fresh::commit_of(&clone, &tracking)?
        .ok_or_else(|| stuck(format!("{repo} has no {short}")))?;
    let checked_out = |tree: &Path, why: &str| {
        let why = if why.is_empty() {
            String::new()
        } else {
            format!(". {why}")
        };
        stuck(format!(
            "{branch} is checked out in {} already, and git checks a branch out in one folder at \
             a time{why}",
            tree.display()
        ))
    };
    let held_by = fresh::checked_out_in(&clone, branch)?
        .filter(|tree| std::fs::symlink_metadata(tree).is_ok());
    let local_ref = name::as_ref(branch);
    let ours = fresh::commit_of(&clone, &local_ref)?;
    if let Some(ours) = &ours {
        let behind = git::run(
            &clone,
            &["merge-base", "--is-ancestor", ours, &theirs],
            git::READ,
        )?;
        if !behind.ok() {
            return Err(stuck(format!(
                "{repo}'s own branch {branch} holds commits {short} does not, so purlis did not \
                 move it. Push them, or name another branch"
            )));
        }
    }
    vet(&clone, &theirs, &path).map_err(stuck)?;
    if let Some(tree) = held_by {
        frees(&tree, &theirs).map_err(|why| checked_out(&tree, &why))?;
    }
    // Once nothing else refuses the cut, so that a refused one clears no record.
    let_go_where_gone(plane, ws, repo, branch)?;
    if let Some(tree) = fresh::checked_out_in(&clone, branch)? {
        return Err(checked_out(&tree, ""));
    }

    // Moved only from the commit it was read at, and made only where there is still none.
    let made = ours.is_none();
    let placed = match &ours {
        None => git::run(
            &clone,
            &["branch", "--quiet", "--track", branch, &tracking],
            git::READ,
        )?,
        Some(ours) => git::run(
            &clone,
            &[
                "update-ref",
                "-m",
                &format!("purlis: brought up to {short}"),
                &local_ref,
                &theirs,
                ours,
            ],
            git::READ,
        )?,
    };
    if !placed.ok() {
        return Err(Refusal::GitRefused {
            what: GitStep::Add,
            name: branch.to_owned(),
            err: placed.err,
        });
    }
    let path = match readd(plane, ws, repo, piece, Readd::Branch(branch)) {
        Ok(path) => path,
        Err(refusal) => {
            if made {
                // Nothing stands on it: git's safe delete, of a branch its remote holds whole.
                let _ = git::run(&clone, &["branch", "--quiet", "-d", branch], git::READ);
            }
            return Err(refusal);
        }
    };
    if recorded_base_of(&clone, branch) == RecordedBase::None
        && let Err(why) = record_base(&clone, branch, base)
    {
        return Err(Refusal::BaseNotRecorded {
            branch: branch.to_owned(),
            why,
        });
    }
    let mut warnings = Vec::new();
    let layered = crate::guest::wire(plane, &path);
    if !layered.complete() {
        warnings.push(Note::Unwired {
            why: layered.refusal(&path),
        });
    }
    if let Err(why) = crate::sandbox::arrived::made_by_the_app(plane, &path) {
        tracing::debug!(
            "purlis: {} was not recorded as made ({why})",
            path.display()
        );
    }
    let base = recorded_base(&clone, branch).unwrap_or_else(|| base.to_owned());
    Ok(Added {
        path,
        branch: branch.to_owned(),
        base: Base::Branch(base),
        warnings,
    })
}

/// Whether `repo`'s clone has a branch `branch` of its own.
pub fn has_branch(plane: &Path, ws: &str, repo: &str, branch: &str) -> Result<bool, Refusal> {
    let clone = clone_dir(plane, ws, repo)?;
    Ok(fresh::commit_of(&clone, &name::as_ref(branch))?.is_some())
}

/// Deletes `repo`'s own branch `branch` where it is still at the very commit its remote-tracking
/// branch has, so that nothing is lost with it (#10313); whether it went.
pub fn drop_the_remotes_copy(plane: &Path, ws: &str, repo: &str, branch: &str) -> bool {
    let theirs = || {
        let clone = clone_dir(plane, ws, repo).ok()?;
        let tracking = fresh::followed(&clone, branch).ok()??;
        fresh::commit_of(&clone, &tracking).ok()?
    };
    theirs().is_some_and(|tip| standing::drop_at(plane, ws, repo, branch, &tip))
}

/// A piece, removed.
#[derive(Debug, Clone)]
pub struct Removed {
    pub branch: Option<String>,
    pub was_stale: bool,
    /// Whether `delete_branch` was asked for and git deleted the branch. `false` when it was
    /// not asked, when there was no branch, or when git refused (`-d` on unmerged work).
    pub branch_deleted: bool,
}

pub fn remove(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    force: bool,
    delete_branch: bool,
) -> Result<Removed, Refusal> {
    remove_as(plane, ws, repo, piece, force, delete_branch, false)
}

/// [`remove`] without `--force`, for a piece whose **branch stays**: its commits are held by
/// that branch, so they are not counted as what the removal would lose, and the branch is not
/// deleted. Everything uncommitted still refuses it, by purlis's look and by git's own.
///
/// For a branch whose work is carried in the branch it was cut from by its files and not its
/// commits (a squash merge, [`standing::Landed::Carried`]): its folder can go, and its
/// commits stay where they are.
pub fn remove_keeping_branch(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<Removed, Refusal> {
    remove_as(plane, ws, repo, piece, false, false, true)
}

fn remove_as(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    force: bool,
    delete_branch: bool,
    branch_stays: bool,
) -> Result<Removed, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    // Asked NOW, not remembered from when the piece was created: a path that has become a
    // symlink since is a path git would resolve somewhere else. The CHECKED path is what git
    // is given below — checking one string and passing another is how a link is laundered.
    let path = within_workspace(plane, ws, &path)?;
    let clone = clone_dir(plane, ws, repo)?;
    // A folder another removal holds, there or gone, is that removal's (R-126, R-131): every
    // caller is checked, and only this thread's own mark passes.
    not_marked(plane, ws, repo, piece)?;

    // Asked while it is there: the folder's git directory goes with it.
    let git_dir = git::run(&path, &["rev-parse", "--absolute-git-dir"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| PathBuf::from(run.line().trim()))
        .or_else(|| record_of(&clone, &path));
    let exists = path.symlink_metadata().is_ok();
    let removed = if exists {
        remove_present(&path, &clone, piece, force, delete_branch, branch_stays)
    } else {
        clear_stale(plane, ws, repo, piece, &path, &clone)
    };
    if removed.is_ok()
        && let Some(git_dir) = git_dir
    {
        crate::pieceupdate::forget_notes(plane, &git_dir);
    }
    removed
}

/// **Clears git's record of the folder of `piece`, where git itself finds that folder gone**,
/// and nothing else: whether there was one. Never removes anything at that path. A folder that
/// is there is a refusal.
pub fn clear_gone(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<bool, Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    let path = within_workspace(plane, ws, &path)?;
    let clone = clone_dir(plane, ws, repo)?;
    if path.symlink_metadata().is_ok() {
        // purlis's own finding, not git's: the window says what was found, not "git would not".
        return Err(Refusal::Stuck {
            what: GitStep::Remove.to_string(),
            terminal: format!(
                "something is at the folder of '{piece}' again, so nothing was cleared"
            ),
            window: format!(
                "Something is at the folder of '{piece}' again, so purlis cleared nothing."
            ),
        });
    }
    // A gone folder another removal holds is that removal's to clear (R-131).
    not_marked(plane, ws, repo, piece)?;
    match clear_stale(plane, ws, repo, piece, &path, &clone) {
        Ok(_) => Ok(true),
        Err(Refusal::NoSuchPiece { .. }) => Ok(false),
        Err(other) => Err(other),
    }
}

/// **`Ok` where no other removal holds the folder `piece`** (A2.3, R-131): its open marker is
/// not there, or it is this thread's own removal's ([`standing::current_mark`]). A marker
/// that cannot be read holds it (fail closed).
///
/// **Read without the claims lock, which is safe**: a mark is only ever written under that
/// lock, and a removal never relies on this read. A mark written just after it meets a folder
/// that its own judge reads again in place, and its manifest check, before anything goes
/// (design §3.4, steps 6 to 11). So this read only keeps a cut or a clear from acting where a
/// mark already stands, and a race with a new mark costs no work.
fn not_marked(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<(), Refusal> {
    let folder = crate::sweep::Folder {
        ws: ws.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    match crate::sweep::marker_held_by(plane, &folder) {
        Ok(None) => Ok(()),
        Ok(Some(held))
            if standing::current_mark().is_some_and(|mine| held.trim() == mine.to_string()) =>
        {
            Ok(())
        }
        Ok(Some(_)) => Err(Refusal::BeingRemoved {
            repo: repo.to_owned(),
            piece: piece.to_owned(),
        }),
        Err(why) => Err(Refusal::BeingRemovedUnread {
            repo: repo.to_owned(),
            piece: piece.to_owned(),
            why: why.to_string(),
        }),
    }
}

/// **Step 12 of a removal** (R-582, design §3.4; D9.3): git's registration of `piece` unlocked
/// where purlis's `mark` locked it, then that registration alone cleared ([`clear_stale`]) and
/// its notes forgotten; never a global `git worktree prune`, so another stale registration
/// stays. `Ok(false)` where git lists it no more: already cleared, nothing to do. A lock for
/// any other reason, or a folder still there, is a refusal, and nothing is changed.
pub(crate) fn clear_registration(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    mark: ulid::Ulid,
) -> Result<bool, Refusal> {
    let path = path_for(plane, ws, repo, piece)?;
    clear_registration_at(plane, ws, repo, piece, &path, mark)
}

/// [`clear_registration`] of the folder at `path`, which is where git says it is.
fn clear_registration_at(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    path: &Path,
    mark: ulid::Ulid,
) -> Result<bool, Refusal> {
    relocation_refusal(plane)?;
    let clone = clone_dir(plane, ws, repo)?;
    let Some(found) = registered_at(plane, ws, repo, path)? else {
        return Ok(false);
    };
    if let Some(reason) = &found.locked {
        if crate::sweep::purlis_locked(reason) != Some(mark) {
            return Err(Refusal::Stuck {
                what: "worktree unlock".into(),
                terminal: format!(
                    "git's record of '{piece}' is locked by something other than this removal, \
                     so purlis left it as it is"
                ),
                window: format!(
                    "Something other than this removal locked git's record of '{piece}', so \
                     purlis left it as it is."
                ),
            });
        }
        let at = within_workspace(plane, ws, &found.path)?;
        let unlocked = walk::run(
            &clone,
            &["worktree", "unlock", "--", &at.display().to_string()],
            git::WRITES_RECORD,
        )?;
        if !unlocked.ok() {
            return Err(Refusal::Stuck {
                what: "worktree unlock".into(),
                terminal: unlocked.err.trim().to_owned(),
                window: format!("git would not unlock its record of '{piece}'."),
            });
        }
    }
    clear_with_its_notes(plane, ws, repo, piece, path, &clone)?;
    Ok(true)
}

/// [`clear_stale`], and purlis's notes on that registration forgotten.
fn clear_with_its_notes(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    path: &Path,
    clone: &Path,
) -> Result<(), Refusal> {
    // Read while it is there: it goes with the registration.
    let record = record_of(clone, path);
    clear_stale(plane, ws, repo, piece, path, clone)?;
    if let Some(record) = record {
        crate::pieceupdate::forget_notes(plane, &record);
    }
    Ok(())
}

/// Whether nothing is at `path`, not even a link that leads nowhere.
fn is_gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
}

/// **Git's registration of the folder at `path`, by its whole path** (#10556): [`list`] holds every
/// folder under the repo's own, however deep, so two of them may end in one name. One under the very
/// path comes before one that only leads to the same place.
fn registered_at(
    plane: &Path,
    ws: &str,
    repo: &str,
    path: &Path,
) -> Result<Option<Piece>, Refusal> {
    let mut all = list(plane, ws, repo)?;
    let found = all.iter().position(|p| p.path == path).or_else(|| {
        let at = crate::pypath::realpath_of(path);
        all.iter()
            .position(|p| crate::pypath::realpath_of(&p.path) == at)
    });
    Ok(found.map(|one| all.swap_remove(one)))
}

/// Git's own folder for the registration of the folder at `path`, there or gone: git names it after
/// the last part of that path, with a number added where another has that name already.
/// [`crate::pieceupdate`] finds one the other way about, from a folder that is there.
fn record_of(clone: &Path, path: &Path) -> Option<PathBuf> {
    let at = crate::pypath::realpath_of(&path.join(".git"));
    std::fs::read_dir(clone.join(".git").join("worktrees"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|record| {
            // Whole, or from the record itself (`worktree.useRelativePaths`).
            std::fs::read_to_string(record.join("gitdir")).is_ok_and(|said| {
                crate::pypath::realpath_of(&record.join(said.trim_end_matches('\n'))) == at
            })
        })
}

/// **Lets `branch` go from a folder of this workspace that is gone** (#10472), so that a new one
/// may stand on it: git's record of a folder keeps the folder's branch until the record is
/// cleared, and one purlis's own removal locked and never came back to is never one git prunes.
/// Only a folder that is not on the disk, on this branch, and only its own record
/// ([`clear_stale`]), never a global `git worktree prune`. A folder still being removed is
/// refused ([`not_marked`]), and one someone else locked is left as it is: it may only be away.
pub(crate) fn let_go_where_gone(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
) -> Result<(), Refusal> {
    // Where the folder of all of the repo's branch folders went too, [`list`] has nothing to look
    // under. It is made again, as the cut is about to, only where git still holds this branch.
    let root = within_workspace(plane, ws, &root_of(plane, ws).join(repo))?;
    if is_gone(&root) {
        let clone = clone_dir(plane, ws, repo)?;
        let listed = walk::run(&clone, &["worktree", "list", "--porcelain"], git::READ)?;
        let held = listed.ok()
            && porcelain::parse(&listed.out)
                .iter()
                .any(|row| row.branch.as_deref() == Some(branch) && is_gone(&row.path));
        if !held {
            return Ok(());
        }
        std::fs::create_dir_all(&root).map_err(|why| Refusal::Unreadable {
            what: format!("the worktrees of {repo}"),
            why: why.to_string(),
        })?;
    }
    for held in list(plane, ws, repo)? {
        if held.branch.as_deref() != Some(branch) || !is_gone(&held.path) {
            continue;
        }
        let lock = match held.locked.as_deref().map(crate::sweep::purlis_locked) {
            Some(None) => continue,
            Some(Some(mark)) => Some(mark),
            None => None,
        };
        not_marked(plane, ws, repo, &held.piece)?;
        match lock {
            Some(mark) => {
                clear_registration_at(plane, ws, repo, &held.piece, &held.path, mark)?;
            }
            None => {
                let clone = clone_dir(plane, ws, repo)?;
                clear_with_its_notes(plane, ws, repo, &held.piece, &held.path, &clone)?;
            }
        }
    }
    Ok(())
}

/// **Step 7 of a removal** (A3b.1, R-114, design §3.4): git's registration of `piece` locked
/// with purlis's reason for `mark` (`git worktree lock --reason "purlis is removing this folder
/// (<mark>)"`), so a plain `git worktree prune`, from any process, leaves it while purlis acts.
/// A registration git no longer lists, one already locked (for any reason, this mark's
/// included), and a lock git refuses are each a refusal, and nothing is changed.
pub(crate) fn lock_registration(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    mark: ulid::Ulid,
) -> Result<(), Refusal> {
    relocation_refusal(plane)?;
    let clone = clone_dir(plane, ws, repo)?;
    let stuck = |terminal: String| Refusal::Stuck {
        what: "worktree lock".into(),
        window: format!("git would not lock its record of '{piece}'."),
        terminal,
    };
    let path = path_for(plane, ws, repo, piece)?;
    let Some(found) = registered_at(plane, ws, repo, &path)? else {
        return Err(stuck(format!("git no longer lists '{piece}'")));
    };
    if found.locked.is_some() {
        return Err(stuck(format!(
            "git's record of '{piece}' is already locked"
        )));
    }
    let at = within_workspace(plane, ws, &found.path)?;
    let reason = crate::sweep::lock_reason(mark);
    let locked = walk::run(
        &clone,
        &[
            "worktree",
            "lock",
            "--reason",
            &reason,
            "--",
            &at.display().to_string(),
        ],
        git::WRITES_RECORD,
    )?;
    if !locked.ok() {
        return Err(stuck(locked.err.trim().to_owned()));
    }
    Ok(())
}

/// **What [`unlock_registration`] found.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unlocked {
    /// The mark's lock, taken off.
    TakenOff,
    /// Git lists it no more, or it is not locked.
    NotLocked,
    /// Locked for another reason, git's as it holds it: left as it is (C45).
    ByAnother(String),
}

/// **Takes git's lock off the registration of `piece`** where purlis's `mark` wrote it
/// (A2.3, R-131), and only then: a lock for any other reason is left, and said
/// ([`Unlocked::ByAnother`]). A refusal where git would not unlock it.
pub(crate) fn unlock_registration(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    mark: ulid::Ulid,
) -> Result<Unlocked, Refusal> {
    let path = path_for(plane, ws, repo, piece)?;
    unlock_registration_at(plane, ws, repo, &path, piece, mark)
}

/// [`unlock_registration`] of the folder at `path`, which is where git says it is.
pub(crate) fn unlock_registration_at(
    plane: &Path,
    ws: &str,
    repo: &str,
    path: &Path,
    piece: &str,
    mark: ulid::Ulid,
) -> Result<Unlocked, Refusal> {
    relocation_refusal(plane)?;
    let clone = clone_dir(plane, ws, repo)?;
    let Some(found) = registered_at(plane, ws, repo, path)? else {
        return Ok(Unlocked::NotLocked);
    };
    let Some(reason) = &found.locked else {
        return Ok(Unlocked::NotLocked);
    };
    if crate::sweep::purlis_locked(reason) != Some(mark) {
        return Ok(Unlocked::ByAnother(reason.clone()));
    }
    let at = within_workspace(plane, ws, &found.path)?;
    let unlocked = walk::run(
        &clone,
        &["worktree", "unlock", "--", &at.display().to_string()],
        git::WRITES_RECORD,
    )?;
    if !unlocked.ok() {
        return Err(Refusal::Stuck {
            what: "worktree unlock".into(),
            terminal: unlocked.err.trim().to_owned(),
            window: format!("git would not unlock its record of '{piece}'."),
        });
    }
    Ok(Unlocked::TakenOff)
}

/// [`remove`] of a piece whose folder, at `path`, is gone: git's record of it cleared, where git
/// lists it as one it can prune. Never while git's lock is on it: git lists a locked registration as
/// one it can prune only once its lock is off, so a locked one is not found here (R-582).
pub(crate) fn clear_stale(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    path: &Path,
    clone: &Path,
) -> Result<Removed, Refusal> {
    let stale = stale_at(plane, ws, repo, piece, path)?;
    clear_found(plane, ws, piece, stale, clone)
}

/// The registration of the folder at `path`, where git lists it as one it can prune.
pub(crate) fn stale_at(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    path: &Path,
) -> Result<Piece, Refusal> {
    registered_at(plane, ws, repo, path)?
        .filter(|p| p.prunable.is_some())
        .ok_or_else(|| Refusal::NoSuchPiece {
            ws: ws.to_string(),
            repo: repo.to_string(),
            piece: piece.to_string(),
        })
}

/// Clears `stale`, which [`stale_at`] found gone. **A folder put back there since is a refusal, and
/// stays** (#10556): `git worktree remove` would take one that holds no change.
pub(crate) fn clear_found(
    plane: &Path,
    ws: &str,
    piece: &str,
    stale: Piece,
    clone: &Path,
) -> Result<Removed, Refusal> {
    let is_back = |said: &str| Refusal::Stuck {
        what: "worktree remove".into(),
        terminal: format!(
            "{said}\nSomething exists at that path again, so git will not clear the stale \
             registration. Clear it yourself: git -C {} worktree prune",
            clone.display()
        ),
        window: format!(
            "git still lists a folder for '{piece}' that was gone, and something is at that place \
             again, so git will not clear it. Nothing was removed."
        ),
    };
    // The path git REPORTED, re-checked: it comes from `.git/worktrees/<id>/gitdir`,
    // which anything inside the clone can write, and it is the one git will act on.
    let stale_path = within_workspace(plane, ws, &stale.path)?;
    if !is_gone(&stale_path) {
        return Err(is_back(&format!(
            "{} was gone, and purlis cannot say it is now",
            stale_path.display()
        )));
    }
    let cleared = walk::run(
        clone,
        &[
            "worktree",
            "remove",
            "--",
            &stale_path.display().to_string(),
        ],
        git::READ,
    )?;
    if !cleared.ok() {
        return Err(is_back(cleared.err.trim()));
    }
    Ok(Removed {
        branch: stale.branch,
        was_stale: true,
        branch_deleted: false,
    })
}

/// [`remove`] of a piece whose folder is there, at the checked `path`.
fn remove_present(
    path: &Path,
    clone: &Path,
    piece: &str,
    force: bool,
    delete_branch: bool,
    branch_stays: bool,
) -> Result<Removed, Refusal> {
    let branch = match head_of(path) {
        Ok(Base::Branch(b)) => Some(b),
        _ => None,
    };

    if !force {
        guard(path, piece, branch.as_deref(), branch_stays)?;
        // A folder whose branch moved ahead under it (#8089) is put back on the commit it
        // holds, detached, so git's own guard below reads it as it is: clean, or with
        // whatever was edited since the look above, which git then refuses over (the checkout
        // carries such an edit, and the folder is left there, detached at that commit). The
        // branch stays where it was moved.
        if let Some(held) = moved_from(path) {
            let back = git::run(
                path,
                &["checkout", "--quiet", "--detach", &held, "--"],
                git::WRITES_INDEX,
            )?;
            if !back.ok() {
                return Err(Refusal::Stuck {
                    what: "checkout".into(),
                    terminal: format!(
                        "{}\nThe branch of '{piece}' was moved ahead under its folder, and git \
                         would not put the folder back on the commit it holds, so nothing was \
                         removed",
                        back.err.trim()
                    ),
                    window: format!(
                        "The branch of '{piece}' was moved ahead under its folder, and git would \
                         not put the folder back on the commit it holds, so nothing was removed."
                    ),
                });
            }
        }
    }

    // Read before the folder goes, so a commit made after it keeps the branch (#8048).
    let tip = branch.as_deref().filter(|_| delete_branch).and_then(|b| {
        git::run(
            clone,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("{}^{{commit}}", name::as_ref(b)),
            ],
            git::READ,
        )
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out.trim().to_owned())
        .filter(|sha| !sha.is_empty())
    });

    let mut argv = vec!["worktree", "remove"];
    if force {
        argv.push("--force");
    }
    argv.push("--");
    let shown = path.display().to_string();
    argv.push(&shown);
    let done = walk::run_untimed(clone, &argv)?;
    if !done.ok() {
        return Err(Refusal::GitRefused {
            what: GitStep::Remove,
            name: piece.to_string(),
            err: done.err,
        });
    }

    // By the one delete function (design §3.1): forced, at the tip it was at; else only where
    // that tip reached its recorded base, its upstream or the clone's HEAD, as `-d` asked.
    let mut branch_deleted = false;
    if let (Some(b), Some(tip)) = (&branch, &tip)
        && (force || standing::reached(clone, b, tip))
        && let Some(id) = standing::removal_id()
    {
        branch_deleted = standing::drop_in_clone(clone, b, tip, id, &mut standing::patiently())
            == standing::Dropped::Deleted;
    }
    Ok(Removed {
        branch,
        was_stale: false,
        branch_deleted,
    })
}

/// **What keeps the folder of `piece`, at the checked `path` on `branch`, from a removal not
/// forced**, in the order a removal reads it: uncommitted changes, commits no other ref
/// reaches (less its own branch's where `branch_stays`), the git state only it keeps.
fn guard(
    path: &Path,
    piece: &str,
    branch: Option<&str>,
    branch_stays: bool,
) -> Result<(), Refusal> {
    // What would be lost is NAMED, not only counted: `--force` is the operator's call, and
    // it is an informed one only if they can see which files and which commits it takes.
    match changes(path) {
        Some(changes) if changes.is_empty() => {}
        Some(changes) => {
            return Err(Refusal::Uncommitted {
                piece: piece.to_string(),
                changes,
            });
        }
        None => {
            return Err(Refusal::DirtUnknown {
                piece: piece.to_string(),
            });
        }
    }
    // A branch that stays keeps its own commits: only what no branch at all reaches is
    // lost then.
    let not_counted = if branch_stays { None } else { branch };
    match unique_commits(path, not_counted)? {
        None => {
            // Its own refusal: "could not determine whether this holds uncommitted
            // changes" is not what failed, and telling the operator the wrong thing about
            // a guard that stopped a deletion is worse than saying nothing.
            return Err(Refusal::UniqueUnknown {
                piece: piece.to_string(),
            });
        }
        Some(0) => {}
        Some(count) => {
            return Err(Refusal::WouldLoseWork {
                piece: piece.to_string(),
                count,
                commits: commits_alone(path, branch),
            });
        }
    }
    // What git keeps for this folder alone goes with it, and no branch holds it (#1472):
    // a ref only it has, its own settings. A commit only its HEAD's history still reaches
    // was amended or rebased away, and does not count. Where git would not say, that is
    // not "nothing".
    match standing::own_state(path) {
        None => {
            return Err(Refusal::OwnUnknown {
                piece: piece.to_string(),
            });
        }
        Some(own) if own.is_empty() => {}
        Some(own) => {
            return Err(Refusal::OwnState {
                piece: piece.to_string(),
                held: own.said(),
            });
        }
    }
    Ok(())
}

/// **Sets aside the files already gone from the folder of `piece`**, where deletions are all it
/// has changed: what a removal stopped part-way leaves (#10245). True where that was so, and
/// a removal not forced then reads the folder as clean. False, with nothing changed, where the
/// folder holds anything new, edited or staged, or git would not say.
///
/// For a folder no chat has started in ([`crate::chatpiece::undo`]): the deletions are then
/// purlis's own, and every file is still in the commit the folder is at. The files are marked in
/// the folder's index, which goes with the folder, so git's own guard still judges the rest and
/// nothing is forced.
pub(crate) fn set_aside_deleted(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<bool, Refusal> {
    let path = within_workspace(plane, ws, &path_for(plane, ws, repo, piece)?)?;
    let only_deletions = changes(&path)
        .is_some_and(|all| !all.is_empty() && all.iter().all(|one| one.starts_with(" D ")));
    if !only_deletions {
        return Ok(false);
    }
    let gone = git::run_with_input(
        &path,
        &["ls-files", "--deleted", "-z"],
        Vec::new(),
        git::READ,
    )?;
    if gone.code != Some(0) || gone.out.is_empty() {
        return Ok(false);
    }
    let marked = git::run_with_input(
        &path,
        &["update-index", "--skip-worktree", "-z", "--stdin"],
        gone.out,
        git::WRITES_INDEX,
    )?;
    Ok(marked.code == Some(0))
}

/// **The refusal a removal of `piece` not forced would meet, read without removing it**
/// (#4500): `None` where its folder is gone or nothing keeps it. A chat's removal refused for
/// what git ignores names this too, so the person meets every reason in one try.
pub fn would_refuse(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    branch_stays: bool,
) -> Option<Refusal> {
    let path = path_for(plane, ws, repo, piece).ok()?;
    let path = within_workspace(plane, ws, &path).ok()?;
    if path.symlink_metadata().is_err() {
        return None;
    }
    let branch = match head_of(&path) {
        Ok(Base::Branch(b)) => Some(b),
        _ => None,
    };
    guard(&path, piece, branch.as_deref(), branch_stays).err()
}

/// Commits reachable from HEAD and from no other ref — the work that would cease to exist.
///
/// `None` when git could not answer, which callers treat as a refusal. "Has no upstream" is
/// the wrong test: it fires on a piece created a minute ago with nothing to lose, and a guard
/// that fires on the harmless common case is how `--force` becomes a habit (charter #104).
fn unique_commits(tree: &Path, branch: Option<&str>) -> Result<Option<u32>, Refusal> {
    let exclude;
    let mut argv = vec!["rev-list", "--count", "HEAD", "--not"];
    if let Some(b) = branch {
        // The pattern is read RELATIVE to refs/heads before `--branches`, so it is the bare
        // name: `refs/heads/<b>` would silently exclude nothing, and the failure mode is the
        // guard reporting zero unique commits for work that is genuinely unique.
        exclude = format!("--exclude={b}");
        argv.push(&exclude);
    }
    argv.push("--branches");
    argv.push("--remotes");
    let seen = git::run(tree, &argv, git::READ)?;
    if !seen.ok() {
        return Ok(None);
    }
    Ok(seen.line().trim().parse::<u32>().ok())
}

/// The commits [`unique_commits`] counts, as `<short sha> <subject>`, newest first and at most
/// one more than [`NAMED`] — enough for the refusal to say there are more. Empty when git
/// would not say, which leaves the count to speak alone.
fn commits_alone(tree: &Path, branch: Option<&str>) -> Vec<String> {
    let most = format!("--max-count={}", NAMED + 1);
    let exclude;
    let mut argv = vec!["log", "--format=%h %s", &most, "HEAD", "--not"];
    if let Some(b) = branch {
        exclude = format!("--exclude={b}");
        argv.push(&exclude);
    }
    argv.push("--branches");
    argv.push("--remotes");
    match git::run(tree, &argv, git::READ) {
        Ok(seen) if seen.ok() => seen.out.lines().map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// One piece of this workspace, as git reports it.
#[derive(Debug, Clone)]
pub struct Piece {
    pub piece: String,
    pub path: PathBuf,
    pub branch: Option<String>,
    /// The commit its `HEAD` names, as git's listing says it (#9112): what a folder on no branch
    /// is at, since it has no branch to read it from.
    pub head: Option<String>,
    pub prunable: Option<String>,
    /// git's lock on its registration (`git worktree lock`), with the reason it gives, empty
    /// where it gives none; `None` where it is not locked (C45).
    pub locked: Option<String>,
    /// Whether charter's harness layer is in this tree.
    ///
    /// Since M1.x a worktree charter cuts is wired as it is cut, so `false` is no longer the
    /// ordinary state — it is a tree cut by plain git, or one whose wire did not land. A chat
    /// started in such a tree runs without the plane's ask/deny rules, without its persona's
    /// agents and without `$CHARTER_HARNESS`, so the UI says so on the row and
    /// [`crate::start::ready`] writes the layer or refuses.
    ///
    /// Read from the tree rather than remembered, so a worktree the Python wired reads as
    /// wired and one that becomes wired later stops showing the label with no code to delete.
    pub wired: bool,
}

/// This workspace's pieces for one repo.
///
/// Filtered to registrations under this workspace's worktree root: git also reports the clone
/// itself, a bare repository's own entry, and every worktree registered anywhere else on the
/// machine, none of which are charter's — and without the filter one of them could be handed
/// to `remove`.
pub fn list(plane: &Path, ws: &str, repo: &str) -> Result<Vec<Piece>, Refusal> {
    relocation_refusal(plane)?;
    let clone = clone_dir(plane, ws, repo)?;
    list_of(plane, ws, repo, &clone)
}

/// [`list`], of the repository at `clone`, for a caller that has one by its path: two can have
/// the name `repo` in one workspace, `<repo>` beside `repos/<repo>`, and [`list`] answers for the
/// second alone.
pub(crate) fn list_of(
    plane: &Path,
    ws: &str,
    repo: &str,
    clone: &Path,
) -> Result<Vec<Piece>, Refusal> {
    relocation_refusal(plane)?;
    let listed = walk::run(clone, &["worktree", "list", "--porcelain"], git::READ)?;
    if !listed.ok() {
        // An empty list used to be returned for this, so "git did not answer" and "there are
        // no pieces" were the same answer — and `remove`'s stale path turned that into "no
        // such piece".
        return Err(Refusal::Unreadable {
            what: format!("the worktrees of {repo}"),
            why: listed.err.trim().to_string(),
        });
    }
    let root = within_workspace(plane, ws, &root_of(plane, ws).join(repo))?;
    let base = match std::fs::canonicalize(&root) {
        Ok(base) => base,
        // Nothing has been cut for this repo yet: the root does not exist, so there are no
        // pieces. That is a real empty answer, unlike the one above.
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for row in porcelain::parse(&listed.out) {
        // No separate `bare` skip: a bare repository's reported path is its git directory,
        // which the filter below already excludes because it is never under this workspace's
        // worktree root. A second check for it could never fail on its own.
        //
        // `prunable` means the directory is gone, so it cannot be canonicalised; compare the
        // path git reported as it stands in that case.
        let resolved = std::fs::canonicalize(&row.path).unwrap_or_else(|_| row.path.clone());
        if !resolved.starts_with(&base) {
            continue;
        }
        let Some(piece) = resolved
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            continue;
        };
        let record = crate::guest::marker_at(&resolved);
        let wired = row.prunable.is_none() && !record.is_empty();
        out.push(Piece {
            piece,
            path: row.path,
            branch: row.branch,
            head: row.head,
            prunable: row.prunable,
            locked: row.locked,
            wired,
        });
    }
    // One git call for the whole listing, and only where something claims a layer.
    //
    // A `.charter-generated` git TRACKS is content some cloned repository committed, and says
    // nothing about this tree: without this, any repo carrying one would make every piece of
    // it read as wired, silencing the `unwired` label on a repo the operator merely cloned.
    // But it is a fact about the REPOSITORY, not about each piece — and `worktree_of_chat`
    // runs on every sidebar render, so asking per piece is a subprocess per row. Asked once,
    // here, and only when the answer could change something.
    //
    // A call that failed to run at all is not evidence the layer is charter's either, so only
    // a clear "tracked" takes the label away.
    // Under any name the record has had: a committed `.charter-generated` is read as a record
    // as surely as a committed `.purlis-generated`.
    if out.iter().any(|p| p.wired)
        && crate::names::GENERATED_SIDECAR
            .spellings()
            .any(|name| crate::guest::tracked(clone, name))
    {
        for piece in &mut out {
            piece.wired = false;
        }
    }
    Ok(out)
}

/// A piece, landed.
#[derive(Debug, Clone)]
pub struct Merged {
    pub was: String,
    pub now: String,
    pub branch: String,
}

pub fn merge(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<Merged, Refusal> {
    merge_at(plane, ws, repo, piece, None)
}

/// **A branch folder and the exclude file its wire writes, both confined** ([`confined`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confined {
    /// The folder, as checked.
    pub folder: PathBuf,
    /// The workspace clone's own `.git/info/exclude`, checked down to the file: the one file
    /// [`crate::guest::wire_to`] is to write.
    pub exclude: PathBuf,
}

/// **The folder of `piece`, confined for a caller that writes into it** (the contract
/// [`crate::guest::wire`] states): no relocated worktrees, inside workspace `ws`, and reached
/// through no link, the same checks [`merge_at`] makes. And its git directory: the `gitdir`
/// its `.git` file names must be inside the workspace, and the common directory that names
/// (`commondir`) must be the workspace clone's own `.git`, compared as written, links never
/// resolved; each of the two must also resolve on disk to the path it folds to, so the
/// directory checked is the one git uses. Answers the folder and that clone's `info/exclude`,
/// checked down to the file, which are the paths to write through
/// ([`crate::guest::wire_to`]).
///
/// A check before the write, as [`merge_at`]'s is: a folder swapped for a link between this
/// answer and the write is not caught here (`guest::wire` confines each path below the folder
/// as it opens it, not the folder itself). The answer is not a held handle.
pub fn confined(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<Confined, Refusal> {
    relocation_refusal(plane)?;
    let folder = within_workspace(plane, ws, &path_for(plane, ws, repo, piece)?)?;
    let own = clone_folder(plane, ws, repo)?.join(".git");
    let outside = |path: &Path| {
        Refusal::Outside(confine::Outside::NotInWorkspace {
            path: path.display().to_string(),
            ws: ws.to_string(),
        })
    };
    // git writes the plane's real path; the plane as given may be reached through a link above
    // it (macOS's `/var`), which confinement never judges. Only that prefix is rebased.
    let real_plane = plane.canonicalize().ok();
    let as_given = |path: PathBuf| match real_plane
        .as_deref()
        .and_then(|real| path.strip_prefix(real).ok())
    {
        Some(below) => plane.join(below),
        None => path,
    };
    let dot = folder.join(".git");
    // Read as git reads it: the literal `gitdir: `, then the pointer to the end with only its
    // trailing line ends taken off.
    let named = std::fs::read(&dot)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| {
            text.strip_prefix("gitdir: ")
                .and_then(as_git_reads)
                .map(PathBuf::from)
        })
        .ok_or_else(|| outside(&dot))?;
    // Folded lexically to be checked, and held to what the filesystem makes of the path as
    // written, which is what git and the kernel follow: a link before a `..` folds away
    // lexically but is followed on disk, so a path that resolves anywhere but its fold is
    // refused. git's own relative pointers (`../..`, `worktree.useRelativePaths`) resolve to
    // their fold and pass.
    let held = |written: PathBuf| -> Result<PathBuf, Refusal> {
        let folded = as_given(crate::guest::normalise(&written));
        match written.canonicalize() {
            Ok(real) if as_given(real.clone()) == folded => Ok(folded),
            _ => Err(outside(&written)),
        }
    };
    let gitdir = within_workspace(plane, ws, &held(folder.join(named))?)?;
    // As git reads it too: a commondir that is not there, or is empty, is none; one that cannot
    // be read, or is not text, or whose pointer git would read otherwise than written, is
    // refused rather than taken as none.
    let commondir = gitdir.join("commondir");
    let common = match std::fs::read(&commondir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => gitdir.clone(),
        Err(_) => return Err(outside(&commondir)),
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|_| outside(&commondir))?;
            if text.trim_end_matches(['\n', '\r']).is_empty() {
                gitdir.clone()
            } else {
                let pointer = as_git_reads(&text).ok_or_else(|| outside(&commondir))?;
                held(gitdir.join(pointer))?
            }
        }
    };
    if common != own {
        return Err(outside(&common));
    }
    let exclude = within_workspace(plane, ws, &own.join("info").join("exclude"))?;
    Ok(Confined { folder, exclude })
}

/// **A pointer in a `.git` file or a `commondir`, as git reads it**: everything up to the end,
/// with only trailing `\n` and `\r` taken off. `None` for one git would read otherwise than it
/// looks: empty, holding another line, or with white space at either end, which git keeps as
/// part of the path where a reader that trims would not.
fn as_git_reads(text: &str) -> Option<&str> {
    let pointer = text.trim_end_matches(['\n', '\r']);
    let plain = !pointer.is_empty() && !pointer.contains(['\n', '\r']) && pointer.trim() == pointer;
    plain.then_some(pointer)
}

/// Whether `commit` is a full commit id as git prints one: 40 or 64 lowercase hex digits.
fn full_commit_id(commit: &str) -> bool {
    matches!(commit.len(), 40 | 64)
        && commit
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **The folder, the clone and the branch a merge of `piece` is about**, refused as the merge
/// refuses them: one rule for [`merge_at`] and the question asked before it ([`merge_asked`]).
fn to_merge(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<(PathBuf, PathBuf, String), Refusal> {
    relocation_refusal(plane)?;
    let path = path_for(plane, ws, repo, piece)?;
    let path = within_workspace(plane, ws, &path)?;
    let clone = clone_dir(plane, ws, repo)?;
    // A piece that is not there is said to be not there, as `remove` says it, rather than as
    // whatever git answers about a directory it cannot change into.
    if path.symlink_metadata().is_err() {
        return Err(Refusal::NoSuchPiece {
            ws: ws.to_string(),
            repo: repo.to_string(),
            piece: piece.to_string(),
        });
    }

    let branch = match head_of(&path)? {
        Base::Branch(b) => b,
        Base::Detached(sha) => {
            return Err(Refusal::Stuck {
                what: "merge".into(),
                terminal: format!(
                    "'{piece}' is on a detached HEAD at {sha}, so there is no branch to merge. \
                     Give it one: git -C {} switch -c <name>",
                    path.display()
                ),
                window: format!(
                    "'{piece}' is on no branch (a detached HEAD at {sha}), so there is nothing \
                     to merge. Give it a branch first."
                ),
            });
        }
    };
    // A branch of a cross-repo change lands with the change, in order, and never alone
    // (R-611): `mergeWorktree` and a task's merge both come through here.
    if let Some(refused) = crate::provenance::merge_alone_refused(plane, ws, repo, &branch) {
        return Err(Refusal::Stuck {
            what: "merge".into(),
            terminal: refused.clone(),
            window: refused,
        });
    }
    Ok((path, clone, branch))
}

/// What a merge of a piece would land, read before the person is asked (#11264).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeAsked {
    /// The branch the folder is on.
    pub branch: String,
    /// The commit that branch is at, by its full id: what [`merge_at`] is to be given.
    pub tip: String,
    /// The uncommitted paths in the folder. A merge is refused while there are any.
    pub uncommitted: Vec<String>,
}

/// What [`merge`] of `piece` would land, read now and nothing changed.
pub fn merge_asked(plane: &Path, ws: &str, repo: &str, piece: &str) -> Result<MergeAsked, Refusal> {
    let (path, _, branch) = to_merge(plane, ws, repo, piece)?;
    let unread = || Refusal::Stuck {
        what: "merge".into(),
        terminal: format!("git would not say what '{piece}' holds, so nothing was merged"),
        window: format!(
            "purlis could not read what the folder of '{branch}' holds, so it will not merge \
             it. Nothing was merged."
        ),
    };
    let uncommitted = standing::at_risk(plane, ws, repo, piece)?
        .and_then(|risk| risk.changes)
        .ok_or_else(unread)?;
    let head = git::run(
        &path,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        git::READ,
    )?;
    let tip = head.line().to_string();
    if !head.ok() || !full_commit_id(&tip) {
        return Err(unread());
    }
    Ok(MergeAsked {
        branch,
        tip,
        uncommitted,
    })
}

/// [`merge`], landing exactly `commit` where one is given, and not whatever the piece's branch
/// points at by the time git runs (#1511): the person's merge of a task's branch lands the
/// commit they were shown, so a commit made on the branch since is not taken with it.
/// `commit` must be a full commit id; anything else is refused before git is asked.
pub fn merge_at(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    commit: Option<&str>,
) -> Result<Merged, Refusal> {
    if let Some(commit) = commit.filter(|commit| !full_commit_id(commit)) {
        return Err(Refusal::Stuck {
            what: "merge".into(),
            terminal: format!("'{commit}' is not a full commit id, so nothing was merged"),
            window: "purlis was not given a commit it can merge exactly. Nothing was merged."
                .to_owned(),
        });
    }
    let (path, clone, branch) = to_merge(plane, ws, repo, piece)?;

    // `--get-all`, never `--get`: a key can hold more than one value, `--get` returns the
    // LAST with exit 0 and no warning, and `.git/config` is writable by anything in the
    // clone — so a second line is somebody else choosing what charter merges into.
    let recorded = git::run(
        &clone,
        &["config", "--get-all", &base_key(&branch)],
        git::READ,
    )?;
    let values: Vec<&str> = recorded
        .out
        .lines()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let base = match values.as_slice() {
        [] => {
            return Err(Refusal::Stuck {
                what: "merge".into(),
                terminal: format!(
                    "the base '{branch}' was cut from was not recorded, so purlis does not \
                     know what to merge it into. (A piece cut by an older purlis has no \
                     such record.) Merge it yourself, or record it: git -C {} config \
                     {} <branch>",
                    clone.display(),
                    base_key(&branch)
                ),
                window: format!(
                    "purlis has no record of the branch '{branch}' was cut from (a branch \
                     cut by an older purlis has none), so it does not know what to merge it \
                     into. Nothing was merged."
                ),
            });
        }
        [one] if one.starts_with(DETACHED_PREFIX) => {
            let sha = one.trim_start_matches(DETACHED_PREFIX);
            return Err(Refusal::Stuck {
                what: "merge".into(),
                terminal: format!(
                    "'{piece}' was cut from a detached HEAD at {sha}, so there is no branch to \
                     merge it into. Merge it yourself, or record a base: git -C {} config \
                     --replace-all {} <branch>",
                    clone.display(),
                    base_key(&branch)
                ),
                window: format!(
                    "'{branch}' was cut from a detached HEAD at {sha}, so there is no branch \
                     to merge it into. Nothing was merged."
                ),
            });
        }
        [one] => (*one).to_string(),
        many => {
            return Err(Refusal::Stuck {
                what: "merge".into(),
                terminal: format!(
                    "'{}' holds more than one value ({}), so purlis cannot say which base \
                     '{branch}' was cut from. Fix it: git -C {} config --replace-all {} \
                     <branch>",
                    base_key(&branch),
                    many.join(", "),
                    clone.display(),
                    base_key(&branch)
                ),
                window: format!(
                    "purlis has more than one record of the branch '{branch}' was cut from \
                     ({}), so it cannot say which to merge it into. Nothing was merged.",
                    many.join(", ")
                ),
            });
        }
    };

    // Three states, not two: an unreadable tree is not a dirty one, and reporting a timed-out
    // `git status` as "has uncommitted changes" sends the operator looking for changes that
    // are not there.
    match dirt(&path) {
        Dirt::Clean => {}
        Dirt::Dirty => {
            return Err(Refusal::Dirty {
                piece: piece.to_string(),
            });
        }
        Dirt::Unknown => {
            return Err(Refusal::DirtUnknown {
                piece: piece.to_string(),
            });
        }
    }
    // **Where `base` is checked out** (#1472): the clone, or another worktree of it, as the
    // clone's own `git worktree list` reports it. A piece cut from a chat's worktree lands
    // there, in the tree that branch is on, as one cut from the clone lands in the clone.
    let on_base = |tree: &Path| matches!(head_of(tree), Ok(Base::Branch(on)) if on == base);
    let (into, into_name) = if on_base(&clone) {
        (clone.clone(), repo.to_string())
    } else {
        match list(plane, ws, repo)?.into_iter().find(|other| {
            other.prunable.is_none()
                && other.piece != piece
                && other.branch.as_deref() == Some(base.as_str())
        }) {
            Some(other) => (other.path, other.piece),
            None => (clone.clone(), repo.to_string()),
        }
    };
    match dirt(&into) {
        Dirt::Clean => {}
        Dirt::Dirty => {
            return Err(Refusal::Dirty { piece: into_name });
        }
        Dirt::Unknown => {
            return Err(Refusal::DirtUnknown { piece: into_name });
        }
    }
    match head_of(&into)? {
        Base::Branch(on) if on == base => {}
        other => {
            return Err(Refusal::Stuck {
                what: "merge".into(),
                terminal: format!(
                    "'{piece}' was cut from '{base}', and {repo} is on {other:?}. Switch it \
                     back first: git -C {} switch {base}",
                    clone.display()
                ),
                window: format!(
                    "'{branch}' was cut from '{base}', and {repo} is not on {base} now. Switch \
                     {repo} back to {base} first. Nothing was merged."
                ),
            });
        }
    }

    let was = git::run(&into, &["rev-parse", "HEAD"], git::READ)?
        .line()
        .to_string();
    // Fully qualified: `@` is a legal branch name and `git merge --ff-only @` resolves HEAD,
    // printing "Already up to date" at exit 0 while landing nothing.
    // The exact commit where one was given; else the branch, fully qualified.
    let target = commit.map_or_else(|| name::as_ref(&branch), str::to_owned);
    let merged = git::run_untimed(&into, &["merge", "--ff-only", "--", &target])?;
    if !merged.ok() {
        return Err(Refusal::Stuck {
            what: "merge".into(),
            terminal: format!(
                "'{branch}' does not fast-forward into {base} — {base} has moved on.\n  Update \
                 the piece where its conflicts belong:\n    git -C {} merge {base}",
                path.display()
            ),
            window: format!(
                "'{branch}' does not fast-forward into {base}: {base} has moved on. Merge {base} \
                 into '{branch}' where its conflicts belong, then merge again. Nothing was merged."
            ),
        });
    }
    let now = git::run(&into, &["rev-parse", "HEAD"], git::READ)?
        .line()
        .to_string();
    if was == now {
        // git reports "Already up to date" at exit 0 when there was nothing to land. Charter
        // reporting that as a successful merge is the same lie the `@` case produced one
        // level down, so it is caught here as well as prevented there.
        return Err(Refusal::Stuck {
            what: "merge".into(),
            terminal: format!(
                "'{branch}' had nothing to land in {base}: {repo} is already at {now}. Nothing \
                 was merged"
            ),
            window: format!(
                "'{branch}' has nothing to land in {base}: {repo} is already at it. Nothing was \
                 merged."
            ),
        });
    }
    if commit.is_some_and(|commit| commit != now) {
        // A fast-forward lands its target or fails: anything else is a merge purlis did not
        // ask for, and it says so rather than report one.
        return Err(Refusal::Stuck {
            what: "merge".into(),
            terminal: format!("{repo} is at {now}, not at the commit asked for"),
            window: format!(
                "{repo} is at {now} after the merge, not at the commit you were shown. Look at \
                 {base} by hand."
            ),
        });
    }
    Ok(Merged { was, now, branch })
}

/// Which piece a path is standing in, or `None` for a path outside every worktree.
///
/// **Path arithmetic, and no subprocess.** This is asked for every chat on every sidebar
/// render, and fifty rows times a `git` call is the kind of cost that shows up as the app
/// feeling slow. Python's `worktree.locate` is filesystem-only for the same reason
/// (`charter/worktree.py:37`), and the layout it reads is a contract `docs/plane-format.md`
/// records as stable.
///
/// It answers where the path SITS, not whether charter cut it: naming the piece is enough to
/// ask git the questions that need git.
pub fn locate(plane: &Path, path: &Path) -> Option<Located> {
    let here = std::fs::canonicalize(path).ok()?;
    let workspaces = std::fs::canonicalize(plane.join("workspaces")).ok()?;
    let rest = here.strip_prefix(&workspaces).ok()?;
    let parts: Vec<&str> = rest
        .components()
        .map(|c| c.as_os_str().to_str().unwrap_or_default())
        .collect();
    // `<ws>/.worktrees/<repo>/<piece>`, and anything deeper is inside that piece.
    match parts.as_slice() {
        [ws, dir, repo, piece, ..] if *dir == DIR_NAME => Some(Located {
            workspace: (*ws).to_string(),
            repo: (*repo).to_string(),
            piece: (*piece).to_string(),
        }),
        _ => None,
    }
}

/// The most a `.git` file that points at a git folder holds: `gitdir: `, a path, a new line.
const LARGEST_POINTER: u64 = 8 * 1024;

/// **The git folder of the clone a branch folder was cut from**, as git in `folder` finds it:
/// the record its `.git` file names, and the common folder that record's `commondir` names,
/// with its links resolved. `None` where any of it cannot be read, and where `.git` is not a
/// regular file of at most [`LARGEST_POINTER`] bytes: a pipe there is never waited on.
pub fn clone_git_dir_of(folder: &Path) -> Option<PathBuf> {
    let pointer = crate::sandbox::arrived::read_regular(&folder.join(".git"), LARGEST_POINTER + 1)
        .filter(|bytes| bytes.len() as u64 <= LARGEST_POINTER)
        .and_then(|bytes| String::from_utf8(bytes).ok())?;
    let record = pointer
        .trim_end_matches(['\n', '\r'])
        .strip_prefix("gitdir: ")?;
    let record = folder.join(record);
    let common = common_dir(&record).ok()??;
    std::fs::canonicalize(common).ok()
}

/// Whether `dot_git` is a clone's own git folder: a real folder, never a link to one, nor a
/// `.git` file pointing elsewhere (#3831).
pub fn is_own_git_dir(dot_git: &Path) -> bool {
    std::fs::symlink_metadata(dot_git).is_ok_and(|meta| meta.file_type().is_dir())
}

/// **The first link among the files git writes as it records a ref's move** in the repository
/// whose git directory is `git_dir`: `packed-refs` and everything under `logs/`, there and in
/// the common directory it shares. These are files of the repository's own, and the app's git
/// moves a ref only where each of them is one: never a link, nor a file with a second name.
/// `None` where there is none.
///
/// What cannot be looked at is answered as a link: a `commondir` that is a link or cannot be
/// read, one naming no folder, and a `logs/` folder, or one below it, that cannot be listed.
pub fn ref_records_linked(git_dir: &Path) -> Option<PathBuf> {
    let common = match common_dir(git_dir) {
        Ok(common) => common,
        Err(unread) => return Some(unread),
    };
    std::iter::once(git_dir.to_path_buf())
        .chain(common)
        .find_map(|dir| {
            let packed = dir.join("packed-refs");
            if linked(&packed) {
                return Some(packed);
            }
            linked_below(&dir.join("logs"))
        })
}

/// The most a `commondir` holds that is read: a path as long as a system takes, and its line's end.
const COMMONDIR_READ: u64 = 4096 + 2;

/// The common directory `git_dir`'s `commondir` names, as git reads it (relative to `git_dir`,
/// or absolute), `None` where there is no `commondir`, or the path that could not be read.
fn common_dir(git_dir: &Path) -> Result<Option<PathBuf>, PathBuf> {
    let file = git_dir.join("commondir");
    match std::fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(meta) if meta.is_file() && !linked(&file) => {}
        _ => return Err(file),
    }
    // Read as it is once open, with no link followed and no wait: a name swapped for a link or
    // a pipe after the look above reaches nothing. A path and its newline, no more.
    let said = crate::sandbox::arrived::read_regular(&file, COMMONDIR_READ + 1)
        .filter(|bytes| bytes.len() as u64 <= COMMONDIR_READ)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(|| file.clone())?;
    let said = said.trim_end_matches(['\n', '\r']);
    if said.is_empty() {
        return Err(file);
    }
    let common = git_dir.join(said);
    if std::fs::metadata(&common).is_ok_and(|meta| meta.is_dir()) {
        Ok(Some(common))
    } else {
        Err(file)
    }
}

/// Whether `path` is a link, or a file with a second name.
fn linked(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    meta.file_type().is_symlink() || has_second_name(&meta)
}

/// Whether `meta` is a file's with a second name: a hard link.
fn has_second_name(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        meta.is_file() && meta.nlink() > 1
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

/// Whether the file `path` names, through a link, has a second name.
fn second_name(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| has_second_name(&meta))
}

/// The files and folders of a git directory that git reads its settings, its hooks and its
/// tree from. git writes them by renaming a new file over the old, so the app's git never
/// writes through one; but a second name already there stays until then, and whoever may
/// write that name changes what git reads and runs in the meantime.
const READ_FROM: [&str; 7] = [
    "config",
    "config.worktree",
    "HEAD",
    "index",
    "hooks",
    "info",
    "objects/info/alternates",
];

/// **The first file git reads its settings, hooks or tree from that has a second name**, in
/// the repository whose git directory is `git_dir` ([`READ_FROM`]), there and in the common
/// directory it shares: a file there, or one in a folder of them. A link is left to git, as
/// the person's own arrangement (a hook linked to a script the repository tracks), unless the
/// file it names has a second name. A folder there that cannot be listed is answered as one.
/// `None` where there is none.
fn read_from_second_named(git_dir: &Path) -> Option<PathBuf> {
    let common = common_dir(git_dir).ok().flatten();
    std::iter::once(git_dir.to_path_buf())
        .chain(common)
        .find_map(|dir| {
            READ_FROM
                .iter()
                .find_map(|name| second_named_at(&dir.join(name)))
        })
}

/// `path` where it is a file with a second name, or the first such file below it where it is
/// a folder (never through a link to one below it), or a folder there that cannot be listed.
fn second_named_at(path: &Path) -> Option<PathBuf> {
    let Ok(meta) = std::fs::metadata(path) else {
        return None;
    };
    if !meta.is_dir() {
        return has_second_name(&meta).then(|| path.to_path_buf());
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return Some(path.to_path_buf());
    };
    entries.into_iter().find_map(|entry| {
        let Ok(entry) = entry else {
            return Some(path.to_path_buf());
        };
        let below = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => second_named_at(&below),
            Ok(_) => second_name(&below).then_some(below),
            Err(_) => Some(below),
        }
    })
}

/// The first link at or below `dir` ([`linked`]), never through one, or the first folder there
/// that cannot be listed. `None` where `dir` is not there.
fn linked_below(dir: &Path) -> Option<PathBuf> {
    if linked(dir) {
        return Some(dir.to_path_buf());
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        // A file git keeps there is a file, not a folder of records: a link it is not.
        Err(_) if std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_file()) => {
            return None;
        }
        Err(_) => return Some(dir.to_path_buf()),
    };
    entries
        .map(|entry| entry.map_err(|_| dir.to_path_buf()))
        .find_map(|entry| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(unread) => return Some(unread),
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => linked_below(&path),
                Ok(_) => linked(&path).then_some(path),
                Err(_) => Some(path),
            }
        })
}

/// Why the app's git does not record a ref's move in the repository whose git directory is
/// `git_dir` ([`ref_records_linked`]), or nothing where it may.
///
/// Nor where a file git reads its settings, hooks or tree from has a second name
/// ([`read_from_second_named`]).
pub fn ref_records_refused(git_dir: &Path) -> Result<(), String> {
    match ref_records_linked(git_dir).or_else(|| read_from_second_named(git_dir)) {
        None => Ok(()),
        Some(link) => Err(refusal(&link, "move a ref")),
    }
}

/// Why purlis does not `act` in a repository where `found` is a link, a file with a second
/// name, or cannot be read, naming which and what to do.
fn refusal(found: &Path, act: &str) -> String {
    let what = match std::fs::symlink_metadata(found) {
        Ok(meta) if meta.file_type().is_symlink() && meta_is_dir(found) => {
            "is a link to a folder, as git-new-workdir makes one to share another repository's. \
             `git worktree add` shares a repository without one"
        }
        Ok(meta) if meta.file_type().is_symlink() => "is a link",
        Ok(_) if second_name(found) => "is a file with a second name (a hard link)",
        _ => "cannot be read",
    };
    format!(
        "{} {what}, where git keeps a file of the repository's own, so purlis does not {act} \
         there. Remove the link, or make it readable, then run the command again",
        found.display()
    )
}

fn meta_is_dir(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The files of a git directory that a commit, merge, rebase, pull or fetch writes where they
/// are rather than by renaming a new file over them: a message, a pseudo-ref, the fetch's
/// record.
const WRITTEN_IN_PLACE: [&str; 14] = [
    "COMMIT_EDITMSG",
    "MERGE_MSG",
    "MERGE_HEAD",
    "MERGE_MODE",
    "MERGE_RR",
    "SQUASH_MSG",
    "ORIG_HEAD",
    "FETCH_HEAD",
    "AUTO_MERGE",
    "REBASE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
    "gc.log",
];

/// The folders of a git directory those commands write files in: a rebase's and a sequence's
/// state, recorded resolutions, and the refs themselves.
const WRITTEN_IN: [&str; 5] = [
    "rebase-merge",
    "rebase-apply",
    "sequencer",
    "rr-cache",
    "refs",
];

/// **The first link among the files the app's git writes in the repository whose git
/// directory is `git_dir`** as it commits, merges, rebases, pulls or fetches: its ref records
/// ([`ref_records_linked`]), the files of [`WRITTEN_IN_PLACE`], and everything in the folders
/// of [`WRITTEN_IN`], there and in the common directory it shares. Or the first file it reads
/// its settings, hooks or tree from that has a second name ([`read_from_second_named`]).
/// `None` where there is none.
///
/// What cannot be looked at is answered as a link, as [`ref_records_linked`] answers it.
pub fn git_files_linked(git_dir: &Path) -> Option<PathBuf> {
    if let Some(linked) = ref_records_linked(git_dir).or_else(|| read_from_second_named(git_dir)) {
        return Some(linked);
    }
    let common = common_dir(git_dir).ok().flatten();
    std::iter::once(git_dir.to_path_buf())
        .chain(common)
        .find_map(|dir| {
            WRITTEN_IN_PLACE
                .iter()
                .map(|name| dir.join(name))
                .find(|file| linked(file) || unreadable_entry(file))
                .or_else(|| {
                    WRITTEN_IN
                        .iter()
                        .find_map(|name| linked_below(&dir.join(name)))
                })
        })
}

/// Whether `path` is there but cannot be looked at.
fn unreadable_entry(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() != std::io::ErrorKind::NotFound)
}

/// Why the app's git does not commit, merge, rebase, pull or fetch in the repository whose git
/// directory is `git_dir` ([`git_files_linked`]), or nothing where it may.
pub fn git_files_refused(git_dir: &Path) -> Result<(), String> {
    match git_files_linked(git_dir) {
        None => Ok(()),
        Some(link) => Err(refusal(&link, "run git")),
    }
}

/// Which workspace's clone a path stands in, as `(workspace, repo)`, or `None` for a path in no
/// clone (#3831): a repo's folder in either layout ([`crate::repofolder::locate`]) or below it,
/// where that folder holds a `.git` folder of its own, and never a branch folder. Nor an old
/// `<repo>` that a `repos/<repo>` shadows, which is not the repo of that name. Path arithmetic,
/// as [`locate`] is; git is asked the rest by the command that runs there.
pub fn locate_clone(plane: &Path, path: &Path) -> Option<(String, String)> {
    let found = crate::repofolder::locate(plane, path)?;
    let repo = found.repo.name;
    if repo == DIR_NAME
        || !crate::contain::workspace_name_ok(&found.ws)
        || found.git != crate::repofolder::Git::Directory
        || crate::repofolder::folder(plane, &found.ws, &repo).ok()? != found.repo.path
    {
        return None;
    }
    Some((found.ws, repo))
}

/// Where a path sits, when it sits in a piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub workspace: String,
    pub repo: String,
    pub piece: String,
}

#[cfg(all(test, unix))]
mod ref_records_tests;

#[cfg(test)]
mod locate_tests {
    use super::*;

    /// A `.git` that is not a small regular file is no pointer to a record: a pipe there is
    /// answered at once with nothing, and so is a file larger than any pointer.
    #[cfg(unix)]
    #[test]
    fn a_dot_git_that_is_a_pipe_or_too_large_names_no_clone_and_holds_nothing_up() {
        let dir = tempfile::tempdir().unwrap();
        let piped = dir.path().join("piped");
        std::fs::create_dir(&piped).unwrap();
        let made =
            crate::forklock::status(std::process::Command::new("mkfifo").arg(piped.join(".git")))
                .unwrap();
        assert!(made.success());
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = piped.clone();
        std::thread::spawn(move || {
            let _ = tx.send(clone_git_dir_of(&asked));
        });
        let answered = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(answered.ok(), Some(None), "a pipe named .git held the call");

        let large = dir.path().join("large");
        std::fs::create_dir(&large).unwrap();
        let mut pointer = format!("gitdir: {}", "x/".repeat(64 * 1024));
        pointer.push('\n');
        std::fs::write(large.join(".git"), pointer).unwrap();
        assert_eq!(clone_git_dir_of(&large), None);
    }

    #[test]
    fn a_folder_the_link_check_refused_says_why_and_not_that_there_is_no_repository() {
        // #1476: the explorer and Changes show the sentence, not an empty state.
        let refused = not_read("thing", &format!("{}\n", link::ELSEWHERE));
        assert!(refused.to_string().contains(link::ELSEWHERE), "{refused}");
        assert!(matches!(refused, Refusal::Unreadable { .. }));
        assert!(matches!(
            not_read("thing", "fatal: not a git repository"),
            Refusal::NotARepo(_)
        ));
    }

    #[test]
    fn a_merge_of_an_exact_commit_takes_only_a_full_commit_id() {
        assert!(full_commit_id(&"a".repeat(40)));
        assert!(full_commit_id(&"0123456789abcdef".repeat(4)));
        for not_one in [
            "",
            "HEAD",
            "main",
            "abc123",
            &"A".repeat(40),
            &"g".repeat(40),
        ] {
            assert!(!full_commit_id(not_one), "{not_one}");
        }
        // Refused before anything is read: no project is needed to say so.
        let refused = merge_at(Path::new("/nowhere"), "alpha", "api", "p", Some("--all"))
            .expect_err("not a commit id");
        assert_eq!(
            refused.in_window(),
            "purlis was not given a commit it can merge exactly. Nothing was merged."
        );
    }

    fn plane() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let here = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(here.join("workspaces/alpha/.worktrees/thing/piece/deep/er"))
            .unwrap();
        std::fs::create_dir_all(here.join("workspaces/alpha/thing")).unwrap();
        dir
    }

    #[test]
    fn a_path_in_a_piece_names_its_workspace_repo_and_piece() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();

        let found = locate(&root, &root.join("workspaces/alpha/.worktrees/thing/piece")).unwrap();

        assert_eq!(found.workspace, "alpha");
        assert_eq!(found.repo, "thing");
        assert_eq!(found.piece, "piece");
    }

    #[test]
    fn a_path_deep_inside_a_piece_still_names_it() {
        // A chat's cwd is wherever the operator left it, not the piece's root.
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();

        let found = locate(
            &root,
            &root.join("workspaces/alpha/.worktrees/thing/piece/deep/er"),
        )
        .unwrap();

        assert_eq!(found.piece, "piece");
    }

    #[test]
    fn a_path_in_the_clone_itself_is_in_no_piece() {
        // The shared checkout is exactly what a piece exists to keep a chat out of, so it
        // must never read as one.
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();

        assert_eq!(locate(&root, &root.join("workspaces/alpha/thing")), None);
        assert_eq!(locate(&root, &root.join("workspaces/alpha")), None);
        assert_eq!(locate(&root, &root), None);
    }

    #[test]
    fn a_path_in_a_clone_names_its_workspace_and_repo_and_nothing_else_does() {
        // #3831: `purlis worktree update` standing in a clone updates that clone.
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/thing/.git")).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/thing/src")).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/notes")).unwrap();
        let alpha_thing = Some(("alpha".to_owned(), "thing".to_owned()));

        assert_eq!(
            locate_clone(&root, &root.join("workspaces/alpha/thing")),
            alpha_thing
        );
        assert_eq!(
            locate_clone(&root, &root.join("workspaces/alpha/thing/src")),
            alpha_thing
        );
        assert_eq!(
            locate_clone(&root, &root.join("workspaces/alpha/notes")),
            None
        );
        assert_eq!(locate_clone(&root, &root.join("workspaces/alpha")), None);
        assert_eq!(locate_clone(&root, &root), None);
        assert_eq!(
            locate_clone(&root, &root.join("workspaces/alpha/.worktrees/thing/piece")),
            None
        );
    }

    #[test]
    fn a_path_in_a_clone_in_repos_names_its_workspace_and_repo_and_a_shadowed_one_does_not() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/repos/thing/.git")).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/repos/thing/src")).unwrap();
        // An old `thing` beside it, which `repos/thing` shadows.
        std::fs::create_dir_all(root.join("workspaces/alpha/thing/.git")).unwrap();
        let alpha_thing = Some(("alpha".to_owned(), "thing".to_owned()));

        for path in [
            "workspaces/alpha/repos/thing",
            "workspaces/alpha/repos/thing/src",
        ] {
            assert_eq!(locate_clone(&root, &root.join(path)), alpha_thing, "{path}");
        }
        for path in ["workspaces/alpha/repos", "workspaces/alpha/thing"] {
            assert_eq!(locate_clone(&root, &root.join(path)), None, "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_clone_whose_git_folder_is_a_link_is_no_clone() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let elsewhere = root.join("elsewhere.git");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(root.join("workspaces/alpha/linked")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join("workspaces/alpha/linked/.git")).unwrap();

        assert_eq!(
            locate_clone(&root, &root.join("workspaces/alpha/linked")),
            None
        );
        assert!(!is_own_git_dir(&root.join("workspaces/alpha/linked/.git")));
        assert!(is_own_git_dir(&elsewhere));
    }

    #[test]
    fn a_path_outside_the_plane_is_in_no_piece() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let outside = tempfile::tempdir().unwrap();

        assert_eq!(locate(&root, outside.path()), None);
    }

    #[test]
    fn a_worktrees_root_with_nothing_under_it_names_nothing() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();

        assert_eq!(
            locate(&root, &root.join("workspaces/alpha/.worktrees")),
            None
        );
        assert_eq!(
            locate(&root, &root.join("workspaces/alpha/.worktrees/thing")),
            None
        );
    }

    #[test]
    fn four_levels_deep_in_the_clone_is_still_in_no_piece() {
        // The shape of a piece's path, but under the clone rather than under `.worktrees/`.
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let deep = root.join("workspaces/alpha/thing/src/module");
        std::fs::create_dir_all(&deep).unwrap();

        assert_eq!(locate(&root, &deep), None);
    }

    #[test]
    fn a_plane_that_moves_its_worktree_root_is_refused_by_name() {
        let dir = plane();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        assert!(
            relocation_refusal(&root).is_ok(),
            "no charter.toml says anything"
        );
        std::fs::write(root.join("charter.toml"), "[plane]\nname = \"x\"\n").unwrap();
        assert!(relocation_refusal(&root).is_ok());
        std::fs::write(
            root.join("charter.toml"),
            "[plane]\nworktrees = \"/elsewhere\"\n",
        )
        .unwrap();
        match relocation_refusal(&root) {
            Err(Refusal::Relocated(to)) => assert_eq!(to, "/elsewhere"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            list(&root, "alpha", "thing"),
            Err(Refusal::Relocated(_))
        ));
    }

    #[test]
    fn a_cut_without_its_layer_says_what_the_tree_lacks_and_why() {
        assert_eq!(
            unwired_warning("The guest layer could not be written: disk full."),
            "this worktree has no purlis layer: no persona agents, no ask/deny rules, no \
             $CHARTER_HARNESS. A harness started here runs without them. The guest layer \
             could not be written: disk full."
        );
    }
}
