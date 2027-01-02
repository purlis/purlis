// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Steps 12 and 13 of a removal (A2.2, design §3.4), on real git: what only the crate reaches,
//! `clear_stale` and the paced retry of a held ref lock. Every test here is named for the sweep,
//! so the no-sleep lint reads it (R-606): a retry is paced by a closure, never a clock.

use std::path::{Path, PathBuf};

use super::{finish, settle_owned};
use crate::dispatchplace::OpenChats;
use crate::finished::Forges;
use crate::pieces::Who;
use crate::sweep::{
    Asked, Asker, BranchFate, BranchOutcome, BranchPolicy, Folder, LastCommit, Limits, Mark,
    Marked, Memory, Mode, Records, RemovedWhy, Scope, Step, StepKind, Trigger, Writer,
};
use crate::testgit;
use crate::worktree::{self, git::Isolated};

/// The run's time: a fixed one, never the clock's.
pub(super) fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_780_000_000).unwrap()
}

/// A plane with workspace `alpha` holding a clone `api` on `main`, one commit in.
fn a_plane() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let clone = plane.join("workspaces/alpha/api");
    std::fs::create_dir_all(&clone).unwrap();
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Tester"],
        &["config", "user.email", "t@e.invalid"],
    ] {
        assert!(testgit::run(&clone, args).ok());
    }
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    assert!(testgit::run(&clone, &["add", "README.md"]).ok());
    assert!(testgit::run(&clone, &["commit", "-q", "-m", "one"]).ok());
    (dir, plane, clone)
}

/// A plain folder `name` of `api`, cut from the clone's HEAD as the terminal cuts one.
fn plain(plane: &Path, name: &str) -> PathBuf {
    let code = crate::piececmd::add(
        plane,
        "alpha",
        "api",
        name,
        None,
        Some(crate::piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        at(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "{name} was not cut");
    plane.join("workspaces/alpha/.worktrees/api").join(name)
}

/// Whether git lists a folder `piece` of `api`.
fn registered(plane: &Path, piece: &str) -> bool {
    worktree::list(plane, "alpha", "api")
        .unwrap()
        .iter()
        .any(|p| p.piece == piece)
}

/// What `git rev-parse` says of `name` in `clone`, where it names a commit.
fn commit_of(clone: &Path, name: &str) -> Option<String> {
    let ran = testgit::run(clone, &["rev-parse", "--verify", "--quiet", name]);
    ran.ok().then(|| ran.out.trim().to_owned())
}

#[test]
fn step_twelve_clears_only_its_own_registration() {
    // R-582: purlis's own lock on the registration, as step 7 leaves it, and a second stale
    // registration whose folder path is gone, as on an unmounted volume.
    let (_dir, plane, clone) = a_plane();
    let mine = plain(&plane, "mine");
    let other = plain(&plane, "other");
    let mark = ulid::Ulid::from_parts(1_795_943_523_000, 7);
    let reason = crate::sweep::lock_reason(mark);
    let path = mine.display().to_string();
    assert!(testgit::run(&clone, &["worktree", "lock", "--reason", &reason, &path]).ok());
    std::fs::remove_dir_all(&mine).unwrap();
    std::fs::remove_dir_all(&other).unwrap();

    // Clearing before the unlock is refused: git lists a locked registration as one it can
    // prune only once its lock is off, and will not remove it while it is locked.
    assert!(worktree::clear_stale(&plane, "alpha", "api", "mine", &mine, &clone).is_err());
    assert!(!testgit::run(&clone, &["worktree", "remove", "--", &path]).ok());
    assert!(registered(&plane, "mine"));

    // Step 12 unlocks it and clears it alone: the other stale registration survives.
    assert!(matches!(
        worktree::clear_registration(&plane, "alpha", "api", "mine", mark),
        Ok(true)
    ));
    assert!(!registered(&plane, "mine"));
    assert!(registered(&plane, "other"), "no global prune ran");

    // A re-run is a no-op.
    assert!(matches!(
        worktree::clear_registration(&plane, "alpha", "api", "mine", mark),
        Ok(false)
    ));
    assert!(registered(&plane, "other"));

    // A lock that is not this mark's is never taken off.
    let theirs = plain(&plane, "theirs");
    let at = theirs.display().to_string();
    assert!(
        testgit::run(
            &clone,
            &["worktree", "lock", "--reason", "for my own reasons", &at]
        )
        .ok()
    );
    std::fs::remove_dir_all(&theirs).unwrap();
    assert!(worktree::clear_registration(&plane, "alpha", "api", "theirs", mark).is_err());
    assert!(registered(&plane, "theirs"));
}

/// The path of each folder of `api` git has a record of, by what is past the repo's own folder, and
/// whether it is locked.
fn on_record(plane: &Path) -> Vec<(String, bool)> {
    let within = plane.join("workspaces/alpha/.worktrees/api");
    let mut all: Vec<(String, bool)> = worktree::list(plane, "alpha", "api")
        .unwrap()
        .iter()
        .map(|p| {
            let at = p.path.strip_prefix(&within).unwrap();
            (at.display().to_string(), p.locked.is_some())
        })
        .collect();
    all.sort();
    all
}

/// A folder `mine` of `api`, and one of the same name deeper, on the branch `deep`.
fn two_of_one_name(plane: &Path, clone: &Path) -> [PathBuf; 2] {
    let mine = plain(plane, "mine");
    let deeper = mine.parent().unwrap().join("a/mine");
    let at = deeper.display().to_string();
    assert!(testgit::run(clone, &["worktree", "add", "-q", "-b", "deep", &at]).ok());
    [mine, deeper]
}

/// #10556: which of the two git lists first is git's to say, so each is cleared with the other there.
#[test]
fn a_gone_folders_record_is_cleared_by_its_path_and_not_by_its_name() {
    let clears_mine = |plane: &Path| {
        assert!(matches!(
            worktree::clear_gone(plane, "alpha", "api", "mine"),
            Ok(true)
        ));
    };
    let clears_deeper = |plane: &Path| {
        assert!(worktree::let_go_where_gone(plane, "alpha", "api", "deep").is_ok());
    };
    for (clears, left) in [
        (&clears_mine as &dyn Fn(&Path), "a/mine"),
        (&clears_deeper, "mine"),
    ] {
        let (_dir, plane, clone) = a_plane();
        for folder in two_of_one_name(&plane, &clone) {
            std::fs::remove_dir_all(folder).unwrap();
        }

        clears(&plane);

        assert_eq!(on_record(&plane), [(left.to_owned(), false)]);
    }
}

/// #10781: purlis's notes of its updates go with the folder they are of, and with no other.
#[test]
fn a_gone_folders_update_notes_are_forgotten_by_its_path_and_not_by_its_name() {
    let clears_mine = |plane: &Path| {
        assert!(worktree::remove(plane, "alpha", "api", "mine", false, false).is_ok());
    };
    let clears_deeper = |plane: &Path| {
        assert!(worktree::let_go_where_gone(plane, "alpha", "api", "deep").is_ok());
    };
    for (clears, left) in [
        (&clears_mine as &dyn Fn(&Path), [false, true]),
        (&clears_deeper, [true, false]),
    ] {
        let (_dir, plane, clone) = a_plane();
        let folders = two_of_one_name(&plane, &clone);
        let notes = folders.each_ref().map(|folder| {
            let git_dir = testgit::run(folder, &["rev-parse", "--absolute-git-dir"]);
            let notes = crate::pieceupdate::notes_of(&plane, Path::new(git_dir.line().trim()));
            crate::pieceupdate::note(&plane, &notes, "updated", "a note").unwrap();
            notes
        });
        assert_ne!(notes[0], notes[1]);
        for folder in &folders {
            std::fs::remove_dir_all(folder).unwrap();
        }

        clears(&plane);

        assert_eq!(notes.map(|at| at.exists()), left, "of mine, and of a/mine");
    }
}

/// #10556: so is the lock a removal puts on one, and takes off again.
#[test]
fn step_seven_locks_the_record_of_its_own_folder_and_not_of_one_of_its_name() {
    let (_dir, plane, clone) = a_plane();
    let [_, deeper] = two_of_one_name(&plane, &clone);
    let mark = ulid::Ulid::from_parts(1_795_943_523_000, 7);
    let locked = |deeper: bool, mine: bool| {
        assert_eq!(
            on_record(&plane),
            [("a/mine".to_owned(), deeper), ("mine".to_owned(), mine)]
        );
    };

    worktree::lock_registration(&plane, "alpha", "api", "mine", mark).unwrap();
    locked(false, true);

    let at = deeper.display().to_string();
    let reason = crate::sweep::lock_reason(mark);
    assert!(testgit::run(&clone, &["worktree", "lock", "--reason", &reason, &at]).ok());
    worktree::unlock_registration(&plane, "alpha", "api", "mine", mark).unwrap();
    locked(true, false);

    // A leftover on the deeper one is found by git's list, and so is taken off by its path.
    worktree::unlock_registration_at(&plane, "alpha", "api", &deeper, "mine", mark).unwrap();
    locked(false, false);
}

/// #10556: git takes a folder that holds no change, so one that came back since the look stays only
/// where it is looked at again.
#[test]
fn a_folder_put_back_after_it_was_found_gone_is_not_removed() {
    let (_dir, plane, clone) = a_plane();
    let mine = plain(&plane, "mine");
    let away = plane.join("away");
    std::fs::rename(&mine, &away).unwrap();
    let found = worktree::stale_at(&plane, "alpha", "api", "mine", &mine).unwrap();
    std::fs::rename(&away, &mine).unwrap();

    let cleared = worktree::clear_found(&plane, "alpha", "mine", found, &clone);

    assert!(cleared.is_err());
    assert!(mine.join("README.md").is_file(), "it is there still");
    assert!(registered(&plane, "mine"));
}

/// The `marked` of a removal of the gone folder `piece` on `branch`, judged at `tip`, its
/// branch to be deleted.
pub(super) fn marked(piece: &str, branch: &str, tip: &str) -> Marked {
    Marked {
        ts: at().to_string(),
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
        branch: branch.to_owned(),
        judged_tip: tip.to_owned(),
        upstream: Default::default(),
        base: "main".to_owned(),
        fate: BranchFate::Deleted,
        last_commit: LastCommit {
            sha: tip.to_owned(),
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: RemovedWhy::OnBase,
        trigger: Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: Writer {
            pid: std::process::id(),
        },
    }
}

/// A mark `n` of `piece`, minted at the run's time, its `marked` written.
fn marking(records: &Memory, n: u128, marked: &Marked) -> Mark {
    let mark = Mark {
        id: ulid::Ulid::from_parts(u64::try_from(at().as_millisecond()).unwrap(), n),
        folder: Folder {
            ws: marked.ws.clone(),
            repo: marked.repo.clone(),
            piece: marked.piece.clone(),
        },
    };
    records
        .step(&mark, Step::Marked(Box::new(marked.clone())))
        .unwrap();
    mark
}

/// The outcomes `mark`'s `branch` lines wrote, in order.
fn outcomes(records: &Memory, mark: &Mark) -> Vec<BranchOutcome> {
    records
        .steps()
        .into_iter()
        .filter(|(m, _)| m.id == mark.id)
        .filter_map(|(_, step)| match step {
            Step::Branch { fate, .. } => Some(fate),
            _ => None,
        })
        .collect()
}

#[test]
fn each_branch_outcome_is_recorded_and_a_restore_ends_a_pending_delete() {
    // R-583: one case per outcome of step 13, each written as its `branch` line and carried
    // into its Removed line.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let mut never = || false;
    for branch in ["deleted", "moved", "pending", "restored", "retried"] {
        assert!(testgit::run(&clone, &["branch", branch]).ok());
    }
    plain(&plane, "open");
    // `moved` goes on past the commit it was judged at.
    assert!(testgit::run(&clone, &["commit", "-q", "--allow-empty", "-m", "two"]).ok());
    let second = commit_of(&clone, "HEAD").unwrap();
    assert!(testgit::run(&clone, &["branch", "-f", "moved", &second]).ok());

    let mut finished = |n: u128, branch: &str| {
        let mark = marking(
            &records,
            n,
            &marked(&format!("gone-{branch}"), branch, &first),
        );
        let line = finish(
            &plane,
            &records,
            &mark,
            &marked(&format!("gone-{branch}"), branch, &first),
            &who,
            at(),
            &mut never,
            &mut |_| {},
        )
        .unwrap();
        (mark, line)
    };

    let (deleted, line) = finished(1, "deleted");
    assert_eq!(outcomes(&records, &deleted), [BranchOutcome::Deleted]);
    assert_eq!(line.branch, BranchFate::Deleted);
    assert_eq!(commit_of(&clone, "refs/heads/deleted"), None);
    assert_eq!(
        commit_of(&clone, &format!("refs/purlis/removed/{}", deleted.id)),
        Some(first.clone()),
        "the hidden ref holds the judged tip"
    );

    let (moved, line) = finished(2, "moved");
    assert_eq!(outcomes(&records, &moved), [BranchOutcome::Kept]);
    assert_eq!(line.branch, BranchFate::Kept);
    assert_eq!(commit_of(&clone, "refs/heads/moved"), Some(second.clone()));

    let (open, _) = finished(3, "open");
    assert_eq!(
        outcomes(&records, &open),
        [BranchOutcome::Kept],
        "open elsewhere"
    );
    assert!(commit_of(&clone, "refs/heads/open").is_some());

    let (gone, line) = finished(4, "never-was");
    assert_eq!(outcomes(&records, &gone), [BranchOutcome::Gone]);
    assert_eq!(line.branch, BranchFate::Gone);

    // A held `<ref>.lock` through every retry gives `pending`; the Removed line says `kept`.
    let refs = clone.join(".git/refs/heads");
    for branch in ["pending", "restored", "retried"] {
        std::fs::write(refs.join(format!("{branch}.lock")), "").unwrap();
    }
    let (pending, line) = finished(5, "pending");
    assert_eq!(outcomes(&records, &pending), [BranchOutcome::Pending]);
    assert_eq!(line.branch, BranchFate::Kept);
    let (restored, _) = finished(6, "restored");
    let (retried, _) = finished(7, "retried");

    // A Restore of one writes `restoring`; the locks are let go of; the next run retries the
    // others' deletes, and ends the restored one `kept`, its branch not deleted.
    records.begin_restore(restored.id);
    std::fs::remove_file(refs.join("restored.lock")).unwrap();
    std::fs::remove_file(refs.join("retried.lock")).unwrap();
    let still_held = refs.join("pending.lock");
    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Auto,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::Timer,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );

    assert_eq!(
        outcomes(&records, &restored),
        [BranchOutcome::Pending, BranchOutcome::Kept]
    );
    assert_eq!(
        commit_of(&clone, "refs/heads/restored"),
        Some(first.clone())
    );
    assert_eq!(
        outcomes(&records, &retried),
        [BranchOutcome::Pending, BranchOutcome::Deleted]
    );
    assert_eq!(commit_of(&clone, "refs/heads/retried"), None);
    // Its lock still held, one stays owed, and nothing more is written of it.
    assert!(still_held.exists());
    assert_eq!(outcomes(&records, &pending), [BranchOutcome::Pending]);
    assert_eq!(
        records.corrected(),
        [
            (restored.id, BranchFate::Kept),
            (retried.id, BranchFate::Deleted)
        ]
    );

    // The retries end when the mark expires: a run past `keep_for` touches none.
    std::fs::remove_file(&still_held).unwrap();
    let later = at()
        .checked_add(jiff::SignedDuration::try_from(limits.keep_for).unwrap())
        .unwrap()
        .checked_add(jiff::SignedDuration::from_secs(1))
        .unwrap();
    settle_owned(
        &plane,
        "alpha",
        &asked,
        later,
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(outcomes(&records, &pending), [BranchOutcome::Pending]);
    assert!(commit_of(&clone, "refs/heads/pending").is_some());
}

#[test]
fn a_sweep_leaves_a_pending_delete_whose_mark_another_process_holds() {
    // Fail closed: a mark whose lock is held elsewhere is not read, nor finished, nor retried.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    assert!(testgit::run(&clone, &["branch", "held"]).ok());
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let refs = clone.join(".git/refs/heads");
    std::fs::write(refs.join("held.lock"), "").unwrap();
    let the_mark = marked("gone-held", "held", &first);
    let mark = marking(&records, 1, &the_mark);
    finish(
        &plane,
        &records,
        &mark,
        &the_mark,
        &who,
        at(),
        &mut || false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(outcomes(&records, &mark), [BranchOutcome::Pending]);
    std::fs::remove_file(refs.join("held.lock")).unwrap();

    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Auto,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::Timer,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    let elsewhere = records.lock_mark(&mark).unwrap().expect("its lock");
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(outcomes(&records, &mark), [BranchOutcome::Pending]);
    assert_eq!(commit_of(&clone, "refs/heads/held"), Some(first.clone()));

    // Let go of, the next run retries it.
    drop(elsewhere);
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(
        outcomes(&records, &mark),
        [BranchOutcome::Pending, BranchOutcome::Deleted]
    );
}

#[test]
fn a_sweep_leaves_a_pending_delete_whose_restore_record_cannot_be_read() {
    // Fail closed: a Restore that may have begun deletes nothing.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    assert!(testgit::run(&clone, &["branch", "kept"]).ok());
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let refs = clone.join(".git/refs/heads");
    std::fs::write(refs.join("kept.lock"), "").unwrap();
    let the_mark = marked("gone-kept", "kept", &first);
    let mark = marking(&records, 1, &the_mark);
    finish(
        &plane,
        &records,
        &mark,
        &the_mark,
        &who,
        at(),
        &mut || false,
        &mut |_| {},
    )
    .unwrap();
    std::fs::remove_file(refs.join("kept.lock")).unwrap();
    let mut wait = || false;
    records.unreadable();
    super::retry_pending(
        &plane,
        &records,
        &mark,
        &the_mark,
        at(),
        &mut wait,
        &mut |_| {},
    );
    assert_eq!(commit_of(&clone, "refs/heads/kept"), Some(first));
}

#[test]
fn a_failed_step_twelve_keeps_the_branch_and_records_the_removal() {
    // The folder is gone however step 12 goes: a registration it cannot clear (locked for
    // another reason) keeps the branch, saying why, and the removal is recorded all the same.
    let (_dir, plane, clone) = a_plane();
    let theirs = plain(&plane, "theirs");
    let first = commit_of(&clone, "refs/heads/theirs").unwrap();
    let path = theirs.display().to_string();
    assert!(testgit::run(&clone, &["worktree", "lock", "--reason", "mine", &path]).ok());
    std::fs::remove_dir_all(&theirs).unwrap();
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let the_mark = marked("theirs", "theirs", &first);
    let mark = marking(&records, 1, &the_mark);
    let line = finish(
        &plane,
        &records,
        &mark,
        &the_mark,
        &who,
        at(),
        &mut || false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(line.branch, BranchFate::Kept);
    let why: Vec<Option<String>> = records
        .steps()
        .into_iter()
        .filter_map(|(_, step)| match step {
            Step::Branch { why, .. } => Some(why),
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            why.as_slice(),
            [Some(why)] if why.starts_with("git's record of its folder could not be cleared")
        ),
        "{why:?}"
    );
    assert_eq!(commit_of(&clone, "refs/heads/theirs"), Some(first));
    assert!(registered(&plane, "theirs"), "its lock is not this mark's");
    assert_eq!(records.lines().len(), 1);
}

#[test]
fn a_mark_another_process_left_after_its_branch_line_is_finished() {
    // Liveness is the mark's lock alone: a mark whose writer was another process, stopped after
    // its `branch` line, is finished by the next run that takes its lock.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let mut the_mark = marked("gone", "", &first);
    the_mark.fate = BranchFate::Kept;
    the_mark.writer = Writer { pid: 1 };
    let mark = marking(&records, 1, &the_mark);
    records
        .step(
            &mark,
            Step::Branch {
                fate: BranchOutcome::Kept,
                why: None,
            },
        )
        .unwrap();
    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Auto,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::Timer,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(records.lines().len(), 1);
    assert!(records.markers().is_empty());
    // And once: a second run writes nothing more.
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(records.lines().len(), 1);
    assert_eq!(
        records
            .steps()
            .iter()
            .filter(|(_, s)| matches!(s, Step::Removed { .. }))
            .count(),
        1
    );
}

#[test]
fn a_chat_s_removal_claims_its_folder_and_lets_it_go() {
    // A chat's brokered removal claims the folder under the claims lock, as any write does, so
    // no second chat writes there while it goes (#3901, #8024); the folder gone, the claim goes.
    let (_dir, plane, _clone) = a_plane();
    plain(&plane, "done");
    let chat = Who::here(None, None, None).for_chat(Some("chat-4".to_owned()));
    let records = Memory::new().unwrap();
    let isolation = Isolated::default();
    let limits = Limits::default();
    let live = [crate::piececlaim::Live {
        id: "chat-4".to_owned(),
        chat: Some(4),
        back: true,
        title: None,
    }];
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::You {
            judge: crate::sweep::Judge::Finished,
        },
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &chat,
            live: Some(&live),
            brokered: true,
            stands_in: None,
        },
        who: &chat,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::You,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    let swept = crate::sweep::run(&plane, &asked, at(), &mut |_| {});
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    let events: Vec<String> = crate::pieces::events(&plane, "alpha")
        .iter()
        .filter(|e| e.get("piece").and_then(|v| v.as_str()) == Some("done"))
        .filter_map(|e| e.get("event").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
    let at = |event: &str| events.iter().position(|e| e == event);
    assert!(
        at("claimed").is_some() && at("claimed") < at("removed"),
        "{events:?}"
    );
    assert!(at("released") > at("claimed"), "{events:?}");
}

/// A run of `who`, Auto, over workspace `alpha`, through `records`; `brokered` where a chat's
/// run goes through the app.
fn auto<'a>(
    who: &'a Who,
    records: &'a Memory,
    isolation: &'a Isolated,
    limits: &'a Limits,
    brokered: bool,
) -> Asked<'a> {
    Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Auto,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who,
            live: Some(&[]),
            brokered,
            stands_in: None,
        },
        who,
        isolation,
        forge: Forges::none(),
        records,
        limits,
        trigger: Trigger::Timer,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    }
}

#[test]
fn the_pending_delete_retry_runs_in_the_checked_clone_as_the_other_brokered_steps_do() {
    // A brokered run's retry of a `pending` delete runs its git in the checked clone, as steps
    // 12 to 15 do: a clone whose own config names a program runs none of it, so the branch
    // stays and the delete stays owed.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    assert!(testgit::run(&clone, &["branch", "owed"]).ok());
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let refs = clone.join(".git/refs/heads");
    std::fs::write(refs.join("owed.lock"), "").unwrap();
    let the_mark = marked("gone-owed", "owed", &first);
    let mark = marking(&records, 1, &the_mark);
    finish(
        &plane,
        &records,
        &mark,
        &the_mark,
        &who,
        at(),
        &mut || false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(outcomes(&records, &mark), [BranchOutcome::Pending]);
    std::fs::remove_file(refs.join("owed.lock")).unwrap();
    assert!(testgit::run(&clone, &["config", "core.sshCommand", "/bin/false"]).ok());

    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = auto(&who, &records, &isolation, &limits, true);
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(commit_of(&clone, "refs/heads/owed"), Some(first));
    assert_eq!(outcomes(&records, &mark), [BranchOutcome::Pending]);

    // The person's own run, not brokered, retries it.
    assert!(testgit::run(&clone, &["config", "--unset", "core.sshCommand"]).ok());
    let asked = auto(&who, &records, &isolation, &limits, false);
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );
    assert_eq!(
        outcomes(&records, &mark),
        [BranchOutcome::Pending, BranchOutcome::Deleted]
    );
}

#[test]
fn a_mark_that_stopped_at_git_removing_is_finished_or_released_by_where_its_folder_is() {
    // A mark whose `git_removing` line is its last stopped while git removed its folder: the
    // next run that takes its lock finishes it where the folder is gone (steps 12 to 15, its
    // Removed line written), and releases it where the folder still stands. Never released
    // with its folder gone.
    let (_dir, plane, clone) = a_plane();
    let first = commit_of(&clone, "HEAD").unwrap();
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let gone = plain(&plane, "gone");
    let stands = plain(&plane, "stands");
    let mut marks = Vec::new();
    for (n, piece) in [(1, "gone"), (2, "stands")] {
        let the_mark = marked(piece, piece, &first);
        let mark = marking(&records, n, &the_mark);
        records
            .step(
                &mark,
                Step::GitRemoving {
                    ts: at().to_string(),
                },
            )
            .unwrap();
        marks.push(mark);
    }
    std::fs::remove_dir_all(&gone).unwrap();

    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = auto(&who, &records, &isolation, &limits, false);
    settle_owned(
        &plane,
        "alpha",
        &asked,
        at(),
        &|| Box::new(|| false),
        &mut |_| {},
    );

    let kinds = |mark: &Mark| -> Vec<StepKind> {
        records
            .steps()
            .into_iter()
            .filter(|(m, _)| m.id == mark.id)
            .map(|(_, step)| step.kind())
            .collect()
    };
    assert_eq!(
        kinds(&marks[0]),
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ]
    );
    let lines = records.lines();
    assert!(
        matches!(lines.as_slice(), [line] if line.piece == "gone"),
        "{lines:?}"
    );
    assert!(!registered(&plane, "gone"), "step 12 ran");
    assert_eq!(commit_of(&clone, "refs/heads/gone"), None, "step 13 ran");

    assert_eq!(
        kinds(&marks[1]),
        [StepKind::Marked, StepKind::GitRemoving, StepKind::Released]
    );
    assert!(stands.is_dir());
    assert!(commit_of(&clone, "refs/heads/stands").is_some());
    assert!(records.markers().is_empty());
}

/// A broker that runs each read where it is, and at its first lets chat 9 claim `done`: a chat
/// that starts there while step 6 reads the links.
struct ClaimingAtFirstRead {
    plane: PathBuf,
    claimed: std::sync::atomic::AtomicBool,
}

impl crate::sweep::reading::Broker for ClaimingAtFirstRead {
    fn in_folder(
        &self,
        _: &Path,
        _: &Folder,
        _: &Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String> {
        if !self.claimed.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let nine =
                Who::here(None, Some("9".to_owned()), None).for_chat(Some("chat-9".to_owned()));
            crate::pieces::record(
                &self.plane,
                "alpha",
                crate::pieces::Event::Claimed,
                "api",
                "done",
                None,
                &nine,
                at(),
            )
            .expect("its claim");
        }
        read();
        Ok(())
    }
}

#[test]
fn step_six_reads_the_holder_last_so_a_claim_made_while_it_reads_keeps_the_folder() {
    // Step 6 reads who holds the folder after the task record and the links, the reads that
    // take longest: a chat that claims it while they are read is still found.
    let (_dir, plane, _clone) = a_plane();
    let done = plain(&plane, "done");
    plain(&plane, "other");
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let isolation = Isolated::default();
    let limits = Limits::default();
    let nine = [crate::piececlaim::Live {
        id: "chat-9".to_owned(),
        chat: Some(9),
        back: true,
        title: None,
    }];
    let open = || OpenChats {
        live: Some(nine.to_vec()),
        ..OpenChats::nobody()
    };
    let mut asked = auto(&who, &records, &isolation, &limits, false);
    asked.open = &open;
    asked.asker.live = Some(&nine);
    let broker = ClaimingAtFirstRead {
        plane: plane.clone(),
        claimed: std::sync::atomic::AtomicBool::new(false),
    };
    let folder = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "done".to_owned(),
    };
    let at = worktree::Located {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "done".to_owned(),
    };
    let kept = super::confirm_in_place(&plane, &asked, &folder, &at, Some(&done), &broker);
    assert_eq!(
        kept,
        Some(crate::sweep::PruneKept::HeldBy {
            by: "chat 9".to_owned(),
            // Found after the folder was judged: design §3.6's words (R-157), the chat named.
            why: "a chat started in it meanwhile".to_owned(),
        })
    );
}

#[test]
fn an_open_mark_whose_branch_cannot_be_read_holds_every_branch() {
    let mark = Mark {
        id: ulid::Ulid::from_parts(1, 9),
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "done".to_owned(),
        },
    };
    // The control: a mark that begins with its marking holds its branch alone.
    assert_eq!(
        super::branch_a_mark_holds(
            &mark,
            Ok(Some(vec![Step::Marked(Box::new(marked("done", "b", "t")))]))
        ),
        Ok(Some(("api".to_owned(), "b".to_owned())))
    );
    // A clearing (#8206) keeps its folder and its branch: prune waits for neither.
    assert_eq!(
        super::branch_a_mark_holds(
            &mark,
            Ok(Some(vec![Step::Clearing {
                ts: at().to_string(),
                ws: "alpha".to_owned(),
                repo: "api".to_owned(),
                piece: "done".to_owned(),
                line: None,
            }]))
        ),
        Ok(None)
    );
    // Listed as open, but with no steps to read.
    assert!(super::branch_a_mark_holds(&mark, Ok(None)).is_err());
    // Its steps do not begin with its marking.
    assert!(
        super::branch_a_mark_holds(
            &mark,
            Ok(Some(vec![Step::GitRemoving {
                ts: at().to_string()
            }]))
        )
        .is_err()
    );
    assert!(super::branch_a_mark_holds(&mark, Err(std::io::Error::other("unread"))).is_err());
}

#[test]
fn a_hung_git_inside_a_mark_fails_git_busy_at_two_minutes() {
    // R-115 (design §3.4 step 9): every git call inside a mark is held to `git_timeout`, two
    // minutes, on the mark's clock; a git that never answers is stopped there and the removal
    // fails `GitBusy`, its mark released, its registration not left locked, its folder in place.
    // The clock is a test's: it moves a second each time the runner looks, once the hung git
    // has said it started, so no test waits on the wall clock.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_dir, plane, _clone) = a_plane();
    let done = plain(&plane, "done");
    let bin = tempfile::tempdir().unwrap();
    let started = bin.path().join("started");
    let stand_in = bin.path().join("git");
    std::fs::write(
        &stand_in,
        format!(
            "#!/bin/sh\ncase \"$*\" in *\"worktree lock\"*) : > '{}'; exec sleep 600;; esac\nexec '{}' \"$@\"\n",
            started.display(),
            worktree::git::real_binary().display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();

    let limits = Limits::default();
    let timeout_ms = u64::try_from(limits.git_timeout.as_millis()).unwrap();
    let clock = Arc::new(AtomicU64::new(0));
    let stopped_at = Arc::new(AtomicU64::new(0));
    let up = {
        let (clock, stopped_at, started) = (clock.clone(), stopped_at.clone(), started.clone());
        let hung = Arc::new(std::sync::Mutex::new(None::<u32>));
        Arc::new(move |pid: u32| {
            if !started.exists() {
                return false;
            }
            // The clock runs for the hung call alone: the unlock after it is a call of its own.
            if *hung.lock().unwrap().get_or_insert(pid) != pid {
                return false;
            }
            let now = clock.fetch_add(1_000, Ordering::SeqCst);
            let up = now >= timeout_ms;
            if up && stopped_at.load(Ordering::SeqCst) == 0 {
                stopped_at.store(now, Ordering::SeqCst);
            }
            up
        })
    };
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let isolation = Isolated::default();
    let asked = Asked {
        mode: Mode::You {
            judge: crate::sweep::Judge::Finished,
        },
        trigger: Trigger::You,
        ..auto(&who, &records, &isolation, &limits, false)
    };
    super::MARK_CLOCK.with(|held| {
        *held.borrow_mut() = Some(worktree::git::mark::Within::When(up));
    });
    let swept = worktree::git::with_stand_in(&stand_in, || {
        crate::sweep::run(&plane, &asked, at(), &mut |_| {})
    });
    super::MARK_CLOCK.with(|held| *held.borrow_mut() = None);

    assert!(started.exists(), "the hung git never ran: {swept:?}");
    assert_eq!(
        stopped_at.load(Ordering::SeqCst),
        timeout_ms,
        "stopped at two minutes on the mark's clock, not before"
    );
    assert!(
        swept
            .failed
            .iter()
            .any(|(f, failure)| f.piece == "done" && failure.why == crate::sweep::FailWhy::GitBusy),
        "{swept:?}"
    );
    assert!(done.join("README.md").is_file(), "{swept:?}");
    let steps: Vec<StepKind> = records.steps().iter().map(|(_, s)| s.kind()).collect();
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{swept:?}");
    let listed = worktree::list(&plane, "alpha", "api").unwrap();
    let piece = listed.iter().find(|p| p.piece == "done").unwrap();
    assert_eq!(piece.locked, None, "{piece:?}");
}

/// The person's Remove of `done`, with `arrive` run after the judge and the unlock, before the
/// walk compared with M0: what the run swept, and the mark's steps.
fn removed_with_arrival_after_the_judge(
    plane: &Path,
    arrive: impl FnOnce() + 'static,
) -> (crate::sweep::Swept, Vec<StepKind>) {
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        mode: Mode::You {
            judge: crate::sweep::Judge::Finished,
        },
        trigger: Trigger::You,
        ..auto(&who, &records, &isolation, &limits, false)
    };
    super::AFTER_THE_JUDGE.with(|held| *held.borrow_mut() = Some(Box::new(arrive)));
    let swept = crate::sweep::run(plane, &asked, at(), &mut |_| {});
    let left = super::AFTER_THE_JUDGE.with(|held| held.borrow_mut().take());
    assert!(left.is_none(), "it never arrived: {swept:?}");
    let steps = records.steps().iter().map(|(_, s)| s.kind()).collect();
    (swept, steps)
}

#[test]
fn a_change_after_the_judge_is_found_by_the_walk_alone() {
    // R-114, R-109: a file touched after the judge, its bytes as committed, which git's
    // reading sees as no change; only the walk compared with M0 before the move keeps it.
    let (_dir, plane, _clone) = a_plane();
    let done = plain(&plane, "done");
    let readme = done.join("README.md");
    let (swept, steps) = removed_with_arrival_after_the_judge(&plane, move || {
        let file = std::fs::File::options().write(true).open(&readme).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
            .unwrap();
    });
    assert!(done.join("README.md").is_file(), "{swept:?}");
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{swept:?}");
    assert_eq!(
        swept.kept.iter().map(|(_, k)| k.why()).collect::<Vec<_>>(),
        [super::CHANGED_WHILE_REMOVING],
        "{swept:?}"
    );
}

#[test]
fn a_repository_made_in_a_build_output_after_the_judge_keeps_the_folder() {
    // A `__pycache__/` is read by its identity alone while it is a build output; a `.git`
    // made in it after the judge makes it one no more, which the walk before the move asks
    // again with no git, and keeps the folder whose repository would otherwise go with it.
    let (_dir, plane, clone) = a_plane();
    std::fs::write(clone.join(".gitignore"), "__pycache__/\n").unwrap();
    assert!(testgit::run(&clone, &["add", ".gitignore"]).ok());
    assert!(testgit::run(&clone, &["commit", "-q", "-m", "ignore"]).ok());
    let done = plain(&plane, "done");
    std::fs::create_dir_all(done.join("__pycache__")).unwrap();
    std::fs::write(done.join("__pycache__/a.pyc"), "built\n").unwrap();
    let inner = done.join("__pycache__/inner/.git");
    let (swept, steps) = removed_with_arrival_after_the_judge(&plane, move || {
        std::fs::create_dir_all(&inner).unwrap();
    });
    assert!(done.join("__pycache__/inner/.git").is_dir(), "{swept:?}");
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{swept:?}");
    assert_eq!(
        swept.kept.iter().map(|(_, k)| k.why()).collect::<Vec<_>>(),
        [super::CHANGED_WHILE_REMOVING],
        "{swept:?}"
    );
}

#[test]
fn a_release_after_git_refuses_the_remove_lets_the_manifest_go() {
    // R-110: past the judge, git's own remove refused with the folder still there: the mark is
    // released and its manifest, kept at step 8, goes with it, as at every release.
    let (_dir, plane, _clone) = a_plane();
    let done = plain(&plane, "done");
    let bin = tempfile::tempdir().unwrap();
    let stand_in = bin.path().join("git");
    std::fs::write(
        &stand_in,
        format!(
            "#!/bin/sh\ncase \"$*\" in *\"worktree remove\"*) echo 'fatal: refused' >&2; exit 128;; esac\nexec '{}' \"$@\"\n",
            worktree::git::real_binary().display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    let who = Who::here(None, None, None);
    let records = Memory::new().unwrap();
    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        mode: Mode::You {
            judge: crate::sweep::Judge::Finished,
        },
        trigger: Trigger::You,
        ..auto(&who, &records, &isolation, &limits, false)
    };
    let swept = worktree::git::with_stand_in(&stand_in, || {
        crate::sweep::run(&plane, &asked, at(), &mut |_| {})
    });
    assert!(done.join("README.md").is_file(), "{swept:?}");
    let steps: Vec<StepKind> = records.steps().iter().map(|(_, s)| s.kind()).collect();
    assert_eq!(
        steps,
        [StepKind::Marked, StepKind::GitRemoving, StepKind::Released],
        "{swept:?}"
    );
    assert!(records.manifests().is_empty(), "{:?}", records.manifests());
}
