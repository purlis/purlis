// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A `git worktree` call that walks every registration of a clone** (#8967): `list`, `lock`,
//! `unlock` and `remove` each read every `<clone>/.git/worktrees/<id>/` before they act, and
//! git dies where one of them loses a file between its check and its read: a sibling's
//! `git worktree remove` deleting that record under it. Such a death is git's walk meeting a
//! removal in flight, before it acted on anything, so the call is made again, a few times, as
//! the record finishes going. A record that stays half there keeps failing, and the last answer
//! is git's, as it was (fail closed).

use std::path::Path;
use std::time::Duration;

use super::git;

/// The most times a walk is made: the first, and one after each wait of [`WAITS`].
const WAITS: [Duration; 6] = [
    Duration::from_millis(5),
    Duration::from_millis(10),
    Duration::from_millis(20),
    Duration::from_millis(40),
    Duration::from_millis(80),
    Duration::from_millis(160),
];

/// `git -C <clone> <args>` ([`git::run`]), made again while it dies on another registration
/// going under it ([`lost_a_record`]).
pub(crate) fn run(
    clone: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<git::Run, git::GitUnavailable> {
    again_while_lost(|| git::run(clone, args, timeout))
}

/// [`run`] with no time limit, for a `remove` that deletes a whole checkout: stopped part-way it
/// leaves a folder whose missing files read as uncommitted changes, which every later removal
/// refuses over (#10245).
pub(crate) fn run_untimed(clone: &Path, args: &[&str]) -> Result<git::Run, git::GitUnavailable> {
    again_while_lost(|| git::run_untimed(clone, args))
}

/// What `walk` answers, asked again while it says it died on a registration going under it.
fn again_while_lost(
    walk: impl Fn() -> Result<git::Run, git::GitUnavailable>,
) -> Result<git::Run, git::GitUnavailable> {
    let mut ran = walk()?;
    for wait in WAITS {
        if ran.ok() || !lost_a_record(&ran.err) {
            break;
        }
        between(wait);
        ran = walk()?;
    }
    Ok(ran)
}

/// Whether git `said` it died on a registration's record, or a file of it, that is not there:
/// what its walk says where a removal deletes that record under it. It says so in two ways:
///
/// - `fatal: failed to read '<git dir>/worktrees/<id>/locked': No such file or directory`, and
///   the same of `commondir`, which git names without quotes;
/// - `fatal: Invalid path '<git dir>/worktrees/<id>': No such file or directory`, where the
///   record itself has gone (#9861).
fn lost_a_record(said: &str) -> bool {
    said.lines().any(|line| {
        ["fatal: failed to read ", "fatal: Invalid path "]
            .iter()
            .find_map(|died| line.strip_prefix(died))
            .and_then(|rest| rest.rsplit_once(": "))
            .map(|(path, why)| (path.trim_matches('\''), why))
            .is_some_and(|(path, why)| {
                (path.starts_with("worktrees/") || path.contains("/worktrees/"))
                    && why.trim() == "No such file or directory"
            })
    })
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in for the wait between two walks: what a sibling's removal does then.
    pub(crate) static BETWEEN: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Waits `wait` before the next walk; in a test, its stand-in where it set one.
fn between(wait: Duration) {
    #[cfg(test)]
    if let Some(mut arrive) = BETWEEN.with(|held| held.borrow_mut().take()) {
        arrive();
        BETWEEN.with(|held| *held.borrow_mut() = Some(arrive));
        return;
    }
    std::thread::sleep(wait);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A clone with two branch folders, `going` and `stays`, beside it.
    fn clone_with_two() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let clone = root.join("clone");
        let git = |at: &Path, args: &[&str]| {
            let ran = git::run(at, args, git::READ).unwrap();
            assert!(ran.ok(), "{args:?}: {}", ran.err);
        };
        std::fs::create_dir(&clone).unwrap();
        git(&clone, &["init", "-q"]);
        git(
            &clone,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "first",
            ],
        );
        for piece in ["going", "stays"] {
            let at = root.join(piece).display().to_string();
            git(&clone, &["worktree", "add", "-q", &at]);
        }
        (dir, clone)
    }

    /// `going`'s record half deleted, as a sibling's `git worktree remove` leaves it while it
    /// works: its `locked` checked there by git's walk, and gone when the walk reads it.
    fn half_deleted(clone: &Path) -> PathBuf {
        let record = clone.join(".git/worktrees/going");
        std::os::unix::fs::symlink(record.join("gone"), record.join("locked")).unwrap();
        record
    }

    #[test]
    fn a_walk_that_meets_a_sibling_s_record_going_lists_once_it_has_gone() {
        let (_dir, clone) = clone_with_two();
        let record = half_deleted(&clone);
        let first = git::run(&clone, &["worktree", "list", "--porcelain"], git::READ).unwrap();
        assert!(lost_a_record(&first.err), "git said: {}", first.err);
        let mut seen = 0;
        let mut finish = Some(record);
        BETWEEN.with(|held| {
            *held.borrow_mut() = Some(Box::new(move || {
                if let Some(record) = finish.take() {
                    std::fs::remove_dir_all(&record).unwrap();
                }
            }))
        });
        let listed = run(&clone, &["worktree", "list", "--porcelain"], git::READ).unwrap();
        BETWEEN.with(|held| held.borrow_mut().take());
        assert!(listed.ok(), "git said: {}", listed.err);
        for row in super::super::porcelain::parse(&listed.out) {
            seen += 1;
            assert!(!row.path.ends_with("going"), "{listed:?}");
        }
        assert_eq!(seen, 2, "the clone and `stays`: {}", listed.out);
    }

    #[test]
    fn a_record_that_stays_half_there_is_git_s_failure_after_a_few_walks() {
        let (_dir, clone) = clone_with_two();
        half_deleted(&clone);
        let walks = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = std::rc::Rc::clone(&walks);
        BETWEEN.with(|held| {
            *held.borrow_mut() = Some(Box::new(move || counted.set(counted.get() + 1)))
        });
        let listed = run(&clone, &["worktree", "list", "--porcelain"], git::READ).unwrap();
        BETWEEN.with(|held| held.borrow_mut().take());
        assert!(!listed.ok());
        assert!(lost_a_record(&listed.err), "{}", listed.err);
        assert_eq!(walks.get(), WAITS.len());
    }

    #[test]
    fn only_a_lost_record_file_is_walked_again() {
        assert!(lost_a_record(
            "fatal: failed to read '.git/worktrees/done-7/locked': No such file or directory\n"
        ));
        assert!(lost_a_record(
            "fatal: failed to read '/p/api/.git/worktrees/done-1/commondir': No such file or \
             directory"
        ));
        // `git worktree remove` names a lost `commondir` without quotes.
        assert!(lost_a_record(
            "git worktree remove failed:\nfatal: failed to read \
             /p/api/.git/worktrees/done-2/commondir: No such file or directory\n"
        ));
        // The whole record gone while git resolved a path through it (#9861), as CI's git said it.
        assert!(lost_a_record(
            "fatal: Invalid path '/tmp/.tmp6aC3ca/workspaces/alpha/api/.git/worktrees/done-7': \
             No such file or directory\n"
        ));
        for not in [
            "fatal: failed to read '.git/worktrees/b/locked': Is a directory",
            "fatal: failed to read '/p/api/.git/HEAD': No such file or directory",
            "fatal: Invalid path '/p/api/.git/worktrees/done-7': Permission denied",
            "fatal: Invalid path '/p/api/.git/modules/done-7': No such file or directory",
            "fatal: Invalid path '/p/api/.worktrees/done-7': No such file or directory",
            "fatal: cannot remove a locked working tree",
            "",
        ] {
            assert!(!lost_a_record(not), "{not}");
        }
    }
}
