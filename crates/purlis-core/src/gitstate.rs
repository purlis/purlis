// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The third answer: charter asked git and git could not say. A port of the part of
//! `charter/gitstate.py` that `save` needs — and the one place charter asks whether git has
//! stopped part-way through something ([`stopped`]).
//!
//! A `git add` that failed stages nothing, so the `git diff --cached --quiet` after it says
//! there is no difference. The value that means *charter could not tell* is byte for byte the
//! value that means *there is nothing there* — and charter printed the second (charter #917:
//! `charter save` said "Nothing to save — the control-plane working tree is clean" over
//! thirteen modified files, because a zero-byte `.git/index.lock` twenty-three hours old made
//! every `add` exit 128).
//!
//! **charter reports a lock. It never clears one.** Nothing inside one command can tell a held
//! lock from an abandoned one: the holder may be a `git commit` with an editor open, or another
//! machine's view of a network mount. So charter states the three facts the person deciding
//! needs — the path, the size and the age — and leaves the `rm` to them, `ps` first.
//!
//! The one exception is a lock left by a step purlis itself marked and was cut off inside, old
//! and with no git process working in the root ([`crate::planegit::recover`], #5824 F3).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::counts::counted;
use crate::worktree::git::Run;

/// The name git gives the file. `$GIT_DIR/index.lock` in every git there has ever been.
pub const LOCK_NAME: &str = "index.lock";

/// How long a zero-byte lock must have sat there before charter will call it a crash rather
/// than contention. Fifteen minutes; which side it errs on matters more than the number.
pub const STALE_AFTER: f64 = 15.0 * 60.0;

/// A coarse age — `4s`, `12m`, `23h`, `3d`. Context for a human deciding whether to run `rm`,
/// never an input to a decision charter makes.
pub fn age_phrase(seconds: f64) -> String {
    // `as` from a float saturates: a negative age (a clock that moved back) and NaN are both
    // 0. So no guard for them here: one said `< 0.0` and could not be told from `<= 0.0` or
    // `== 0.0`, since the cast already answered every value it caught.
    let secs = seconds as u64;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}

/// A `$GIT_DIR/index.lock` charter found, and the three facts about it.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexLock {
    /// The lock itself, resolved, so the sentence charter prints can be pasted into an `rm`.
    pub path: PathBuf,
    /// Bytes. Zero means git created the file and never wrote the index into it.
    pub size: u64,
    /// Seconds since its mtime.
    pub age: f64,
}

impl IndexLock {
    /// Zero bytes and older than [`STALE_AFTER`] — a crash, not contention. The conjunction
    /// is the claim: a big lock is a git that got as far as writing an index, and a young one
    /// may still be running.
    pub fn crashed(&self) -> bool {
        self.size == 0 && self.age >= STALE_AFTER
    }

    /// One line naming the lock, its size and its age — the sentence #917 needed.
    pub fn describe(&self) -> String {
        let what = if self.crashed() {
            "a git process crashed here and left it behind"
        } else {
            "something may still be holding it"
        };
        format!(
            "{} — {}, {} old; {what}.",
            self.path.display(),
            counted(self.size, "byte", "bytes"),
            age_phrase(self.age)
        )
    }

    /// What the operator does next, in the order they should do it. The `rm` is second and
    /// labelled, because checking for a holder first is what makes removing the file safe.
    pub fn remedy(&self) -> [String; 2] {
        [
            "who holds it:  ps -eo pid,lstart,command | grep '[g]it'".to_string(),
            format!(
                "nobody does:   rm -f {}   (purlis never removes a lock — a held one is real)",
                crate::shown::shell_path(&self.path)
            ),
        ]
    }
}

/// The index lock inside `git_dir`, or `None` when there is not one — and `None` too when the
/// path cannot be stat-ed at all, because turning an unreadable git directory into a
/// lock-shaped answer would be the same conflation one layer down.
pub fn find(git_dir: &Path) -> Option<IndexLock> {
    let path = git_dir.join(LOCK_NAME);
    let meta = std::fs::metadata(&path).ok()?;
    let age = meta
        .modified()
        .ok()
        .and_then(|mtime| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
            let then = mtime.duration_since(UNIX_EPOCH).ok()?;
            Some(now.as_secs_f64() - then.as_secs_f64())
        })
        .unwrap_or(0.0);
    Some(IndexLock {
        // Resolved, because the whole point of printing it is that it can be pasted: macOS
        // hands out temp and home paths through symlinks (`/var` → `/private/var`).
        path: path.canonicalize().unwrap_or(path),
        size: meta.len(),
        age,
    })
}

/// An operation git stopped in the middle of, by the marker it leaves in the git directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Merge,
    Rebase,
    /// `git am`, which stops in the same `rebase-apply` directory a rebase does.
    Am,
    CherryPick,
    Revert,
    /// A cherry-pick or a revert paused between its picks, whose own record does not say which.
    Sequence,
    Bisect,
}

/// The folder git keeps a cherry-pick or revert of several commits in, until its last one.
const SEQUENCER: &str = "sequencer";

impl Operation {
    /// The markers, in the order they are asked for. One list for every caller (#433): the
    /// save, the pull and `charter sync` each kept their own, and they had drifted apart.
    ///
    /// They are git's own. `REBASE_HEAD` is not one: git leaves it behind when a rebase that
    /// stopped is finished with `--continue`, so alone it says nothing is under way, and read as
    /// a rebase it hid the merge stopped beside it (#10850).
    ///
    /// `sequencer` comes after the two heads, which say which of the two is stopped on a commit:
    /// between commits it is all that git leaves (#10965).
    const MARKERS: [(&'static str, Self); 7] = [
        ("rebase-merge", Self::Rebase),
        ("rebase-apply", Self::Rebase),
        ("MERGE_HEAD", Self::Merge),
        ("CHERRY_PICK_HEAD", Self::CherryPick),
        ("REVERT_HEAD", Self::Revert),
        (SEQUENCER, Self::Sequence),
        ("BISECT_LOG", Self::Bisect),
    ];

    /// The operation stopped in `git_dir`, or `None`. A marker counts whatever it is — a
    /// file, a directory, a dangling link — because git's own test is that the name exists.
    pub(crate) fn in_progress(git_dir: &Path) -> Option<Self> {
        Self::MARKERS
            .into_iter()
            .find(|(marker, _)| std::fs::symlink_metadata(git_dir.join(marker)).is_ok())
            .map(|(marker, op)| {
                // `git am` leaves `rebase-apply/applying`; a rebase never does.
                if marker == "rebase-apply" && git_dir.join(marker).join("applying").exists() {
                    Self::Am
                } else if marker == SEQUENCER {
                    Self::sequence_in(git_dir)
                } else {
                    op
                }
            })
    }

    /// Which sequence `git_dir/sequencer` holds, by the verb its `todo` starts with, as
    /// `git status` tells them apart. No git is run, and no link or pipe is waited on or
    /// followed at the `todo`: a chat may be able to write there.
    pub(crate) fn sequence_in(git_dir: &Path) -> Self {
        use std::io::Read as _;
        let todo = git_dir.join(SEQUENCER).join("todo");
        let mut start = Vec::new();
        let read = crate::contain::nofollow(std::fs::OpenOptions::new().read(true))
            .open(todo)
            .and_then(|file| file.take(256).read_to_end(&mut start));
        let start = String::from_utf8_lossy(&start);
        match (read, start.split_whitespace().next()) {
            (Ok(_), Some("pick" | "p")) => Self::CherryPick,
            (Ok(_), Some("revert")) => Self::Revert,
            _ => Self::Sequence,
        }
    }

    /// Its kind as one plain word, for a reader that decides by it: `merge`, `rebase`, `am`,
    /// `cherry-pick`, `revert`, `sequence` (one of those two) or `bisect`.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::Am => "am",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Sequence => "sequence",
            Self::Bisect => "bisect",
        }
    }

    /// The word for it: "a merge is stopped part-way".
    pub fn word(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::Am => "`git am`",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Sequence => "cherry-pick or revert",
            Self::Bisect => "bisect",
        }
    }

    /// How to finish it, or back out of it, in git's own commands.
    pub(crate) fn way_out(self) -> &'static str {
        match self {
            Self::Merge => "`git commit` to finish the merge, or `git merge --abort`",
            Self::Rebase => "`git rebase --continue`, or `git rebase --abort`",
            Self::Am => "`git am --continue`, or `git am --abort`",
            Self::CherryPick => {
                "`git cherry-pick --continue`, `git cherry-pick --abort`, or `git cherry-pick \
                 --quit` to stop there and keep the commits it made"
            }
            Self::Revert => {
                "`git revert --continue`, `git revert --abort`, or `git revert --quit` to stop \
                 there and keep the commits it made"
            }
            // `--quit` is the one of the three that works whichever it was, `todo` or none.
            Self::Sequence => {
                "`git status` may say which, for its `--continue` or `--abort`; `git cherry-pick \
                 --quit` ends either one there and keeps the commits it made"
            }
            Self::Bisect => "`git bisect reset` once you are done bisecting",
        }
    }
}

/// A tree git has stopped part-way through something in: an [`Operation`] left unfinished,
/// files it still calls unmerged, or both. **A save refuses while there is one** (#433):
/// `git add -A` would stage the conflict markers as if they were the resolution, and the
/// commit would land them — or land a half-replayed rebase on a detached HEAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    /// `None` when only unmerged files are left — a `git stash pop` that conflicted.
    pub operation: Option<Operation>,
    /// The files git calls unmerged, sorted.
    pub unmerged: Vec<String>,
}

impl Stopped {
    /// What is wrong and how to get out of it, as one clause — the Blocked line, the
    /// journal's detail and the refusal all say this.
    pub fn why(&self) -> String {
        let files = (!self.unmerged.is_empty())
            .then(|| format!(" with conflicts in {}", self.unmerged.join(", ")));
        let settle = if self.unmerged.is_empty() {
            ""
        } else {
            "settle the conflicts and `git add` the files, then "
        };
        match self.operation {
            Some(op) => format!(
                "a {} is stopped part-way{}; {settle}{}",
                op.word(),
                files.unwrap_or_default(),
                op.way_out()
            ),
            None => format!(
                "the tree has conflicts to settle first in {}; settle them and `git add` the \
                 files",
                self.unmerged.join(", ")
            ),
        }
    }
}

/// Whether git has stopped part-way through something in the work tree at `tree` — the one
/// check every save, the pull and `charter sync` ask (#433). `None` when it has not, and when
/// git cannot say: a caller that cannot read the tree refuses on that, in its own words.
pub fn stopped(tree: &Path) -> Option<Stopped> {
    // Asked of git, not joined onto `.git`: a linked worktree keeps its merge and rebase
    // markers in `<main>/.git/worktrees/<name>`.
    let git_dir = crate::worktree::git::run(
        tree,
        &["rev-parse", "--absolute-git-dir"],
        crate::worktree::git::READ,
    )
    .ok()
    .filter(Run::ok)
    .map_or_else(|| tree.join(".git"), |r| PathBuf::from(r.line().trim()));
    let operation = Operation::in_progress(&git_dir);
    let unmerged = unmerged(tree);
    (operation.is_some() || !unmerged.is_empty()).then_some(Stopped {
        operation,
        unmerged,
    })
}

/// The files git calls unmerged in `tree`, sorted.
///
/// **Read from the index alone** (#5486): an unmerged path is one the index holds at a stage
/// above 0, so `ls-files --unmerged` answers without looking at the work tree. The standing asks
/// this on every look, and `diff-files --diff-filter=U` gave the same names only after an
/// `lstat` of every tracked file: 24 s of each look on the scale run's macOS runner, at 200,000
/// files. Neither command writes the index, so neither takes `index.lock` from under a save's
/// `git add -A` (the title bar asks this every ten seconds).
pub fn unmerged(tree: &Path) -> Vec<String> {
    unmerged_read(tree).unwrap_or_default()
}

/// [`unmerged`], or what went wrong where git could not answer: for a caller that acts on the
/// list, where "none" and "not read" must not look alike (`--continue` staging a resolution).
pub fn unmerged_read(tree: &Path) -> Result<Vec<String>, String> {
    let run = crate::worktree::git::run(
        tree,
        &["--no-optional-locks", "ls-files", "--unmerged", "-z"],
        crate::worktree::git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !run.ok() {
        return Err(said(&run));
    }
    // `<mode> <object> <stage>\t<path>`, one entry a stage, NUL-separated: a path in
    // conflict is listed once for each side it has.
    let mut out: Vec<String> = run
        .out
        .split('\0')
        .filter_map(|entry| entry.split_once('\t'))
        .map(|(_, path)| path.to_string())
        .filter(|path| !path.is_empty())
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// The first line git actually wrote, or `""`.
///
/// Kept and printed rather than replaced with charter's own guess at what went wrong: "a
/// command that failed for a stated reason arrives as a command that failed" is how a full
/// disk read as a broken sweep for a day. git's stderr under a held lock is four lines of
/// which the first names the file.
pub fn said(run: &Run) -> String {
    run.err
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests;
