// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_core::dispatchplace::OpenChats;

/// The states as the window gets them: asked again, at once, each folder taken from the
/// first answer that has it, until every folder has one.
fn all_states(plane: &Path, workspace: &str, repo: &str) -> Vec<PieceState> {
    let mut got: Vec<Option<PieceState>> = Vec::new();
    let mut round = None;
    loop {
        let states = states_of(plane, workspace, repo, round).unwrap();
        round = states.first().and_then(|s| s.round);
        got.resize_with(states.len(), || None);
        for (slot, state) in got.iter_mut().zip(states) {
            if slot.is_none() && state.reading.is_none() {
                *slot = Some(state);
            }
        }
        if got.iter().all(Option::is_some) {
            return got.into_iter().flatten().collect();
        }
    }
}

/// #1476: a branch folder the link check refused carries its sentence beside its unknown
/// count, and one that read carries its count and no reason.
#[test]
fn a_folder_that_did_not_read_says_why_beside_its_unknown_count() {
    let why = purlis_core::worktree::link::CHANGED;
    let refused = counted(Err(purlis_core::repos::Unreadable {
        path: "/p/.worktrees/thing/piece".to_owned(),
        why: why.to_owned(),
    }));
    assert_eq!(refused, (None, Some(why.to_owned())));

    let read = counted(Ok(purlis_core::repos::TreeState {
        head: purlis_core::repos::Head::Branch("piece".to_owned()),
        upstream: None,
        ahead: 0,
        behind: 0,
        tracked: 2,
        untracked: 1,
        allowlist: 0,
    }));
    assert_eq!(read, (Some(3), None));
}

/// A plane with a clone and one piece in it.
fn plane() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    let clone = root.join("workspaces/alpha/thing");
    std::fs::create_dir_all(&clone).unwrap();
    // Through `git`, which checks the exit status and never signs: a fixture whose setup
    // failed must not pass for a plane, and the developer's signer must not be asked.
    git(&clone, &["init", "-q", "-b", "main", "."]);
    git(&clone, &["config", "user.email", "t@e.invalid"]);
    git(&clone, &["config", "user.name", "t"]);
    git(&clone, &["config", "commit.gpgsign", "false"]);
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "one"]);
    (dir, root, clone)
}

#[test]
fn two_verbs_on_one_repo_run_one_at_a_time() {
    // #1610: the second waits for the first to finish, then goes.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = tempfile::tempdir().unwrap();
    let plane = dir.path().to_path_buf();
    let first = turn(&plane, "alpha", "thing").unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let second = {
        let (plane, running) = (plane.clone(), Arc::clone(&running));
        std::thread::spawn(move || {
            let _turn = turn(&plane, "Alpha", "THING").unwrap();
            running.load(Ordering::SeqCst)
        })
    };
    std::thread::sleep(Duration::from_millis(200));
    running.store(false, Ordering::SeqCst);
    drop(first);
    assert!(
        !second.join().unwrap(),
        "the second ran only once the first had finished"
    );
    // Another repo, workspace or project is never kept waiting.
    let _held = turn(&plane, "alpha", "thing").unwrap();
    let other = tempfile::tempdir().unwrap();
    for (plane, workspace, repo) in [
        (plane.as_path(), "alpha", "other"),
        (plane.as_path(), "beta", "thing"),
        (other.path(), "alpha", "thing"),
    ] {
        turn_of(plane, workspace, repo, Duration::ZERO).expect("not this repo's turn");
    }
}

#[cfg(unix)]
#[test]
fn one_project_spelled_two_ways_has_one_turn_per_repo() {
    // #1534: the turn is keyed by the project as the system resolves it, without regard to
    // case, so a link to the project or its path typed in another case is the same repo.
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap().join("Project");
    std::fs::create_dir_all(&plane).unwrap();
    let link = plane.with_file_name("by-a-link");
    std::os::unix::fs::symlink(&plane, &link).unwrap();
    let _held = turn(&plane, "alpha", "thing").unwrap();

    let shouted = PathBuf::from(plane.display().to_string().to_ascii_uppercase());
    for spelling in [link.as_path(), shouted.as_path()] {
        let refused = turn_of(spelling, "alpha", "thing", Duration::ZERO)
            .err()
            .unwrap_or_else(|| panic!("{} had a turn of its own", spelling.display()));
        assert_eq!(refused, BUSY_REPO);
    }
}

#[test]
fn a_branch_cut_for_a_chat_waits_for_the_repo_s_turn_and_does_not_hold_it_while_the_chat_starts() {
    // #1534: the cut takes the repo's turn, as the window's own New branch does, so it never
    // runs beside a Remove or a Merge of the same repo; the chat's start runs without it.
    let (_dir, root, clone) = plane();
    let held = turn(&root, "alpha", "thing").unwrap();
    let started = {
        let (root, clone) = (root.clone(), clone.clone());
        std::thread::spawn(move || {
            on_a_branch(&root, None, Some(&clone), Some("check"), true, |cwd| {
                // The turn is free while the chat starts.
                turn_of(&root, "alpha", "thing", Duration::ZERO).map(|_| cwd)
            })
        })
    };
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !started.is_finished(),
        "the cut ran beside a verb holding the repo"
    );
    drop(held);
    let (cwd, _) = started.join().unwrap().expect("started");
    assert!(cwd.is_some_and(|cwd| cwd.starts_with(root.join("workspaces/alpha/.worktrees"))));
}

#[test]
fn a_verb_whose_repo_stays_busy_is_refused_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let _held = turn(dir.path(), "alpha", "thing").unwrap();

    let refused = turn_of(dir.path(), "alpha", "thing", Duration::from_millis(50))
        .err()
        .expect("still busy");

    assert_eq!(refused, BUSY_REPO);
    in_the_windows_words(&refused);
}

#[test]
fn a_chat_outside_every_worktree_has_none() {
    let (_dir, root, clone) = plane();

    let seen = piece_of_chat(&root, &clone).unwrap();

    assert!(seen.is_none(), "the shared clone is not a piece");
}

#[test]
fn a_chat_in_a_piece_reports_its_branch_and_that_the_layer_is_there() {
    let (_dir, root, _clone) = plane();
    // A plane with something to carry. Without it `want` is empty, charter writes
    // nothing, and this would assert `wired` against a plane that has no layer at all —
    // a test that passes whatever the wire does.
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::fs::write(
        root.join(".claude/settings.json"),
        "{\"env\": {\"CHARTER_HARNESS\": \"claude-code\"}}\n",
    )
    .unwrap();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();

    let seen = piece_of_chat(&root, &added.path)
        .unwrap()
        .expect("a chat in a piece has one");

    assert_eq!(seen.piece, "piece");
    assert_eq!(seen.branch.as_deref(), Some("piece"));
    assert!(
        seen.wired,
        "a worktree charter cut carries the plane's layer (M1.x, closing ADR 0027's gap)"
    );
    assert!(!seen.stale);
}

#[test]
fn a_piece_of_another_plane_is_no_piece_of_this_one() {
    // **charter-app#127, in the shape that caused it.** The command used to take the
    // chat's `cwd` alone and walk UP from it (`plane::resolve`), so the plane it answered
    // about was whatever that walk landed on — never the project whose sidebar was
    // asking. With project tabs (#125) the window holds several planes at once, so a chat
    // working in one of them would have been reported as a piece of another's repo.
    //
    // Now the plane is the one the registry vouched for and the `cwd` is only arithmetic
    // inside it, so the answer is `None`: this plane has no such piece.
    let (_dir, root, _clone) = plane();
    let (_other_dir, other, _other_clone) = plane();
    let added = worktree::add(&other, "alpha", "thing", "piece", None).unwrap();

    assert!(
        piece_of_chat(&other, &added.path).unwrap().is_some(),
        "the plane it belongs to does have it — without this the next line passes \
         against a command that answers None for everything"
    );
    assert!(
        piece_of_chat(&root, &added.path).unwrap().is_none(),
        "a chat in another project's worktree was reported as a piece of this one"
    );
}

#[test]
fn a_worktree_cut_by_plain_git_still_reads_unwired() {
    // The label is derived from the tree, not from what charter remembers doing, so it is
    // still the honest answer for a tree charter did not wire.
    let (_dir, root, clone) = plane();
    let by_hand = root.join("workspaces/alpha/.worktrees/thing/hand");
    std::fs::create_dir_all(by_hand.parent().unwrap()).unwrap();
    purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(["worktree", "add", "-q", "-b", "hand"])
            .arg(&by_hand),
    )
    .unwrap();

    let seen = piece_of_chat(&root, &by_hand)
        .unwrap()
        .expect("a chat in a piece has one");

    assert!(!seen.wired);
}

/// Whether `said` is in the window's words: of a branch and its folder, never of a
/// worktree, and with no command-line repair in it (#989, ADR 0072 §4).
fn in_the_windows_words(said: &str) {
    for word in ["worktree", "git -C", "--force"] {
        assert!(
            !said.to_lowercase().contains(&word.to_lowercase()),
            "the window was handed {word:?}: {said}"
        );
    }
}

#[test]
fn a_removal_is_refused_in_the_windows_words_and_removes_nothing() {
    // The removal's steps keep a folder that is not finished (A2.4, #8020), and the window
    // says what kept it, in its own words: no `--force`, since the window's answer to the
    // refusal is its discard row, not a flag.
    let (_dir, root, _clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

    let through = remove_piece(
        &root,
        "alpha",
        "thing",
        "piece",
        false,
        &OpenChats::nobody,
        None,
    )
    .expect_err("a dirty piece is refused");

    assert!(through.contains("uncommitted"), "{through}");
    assert!(
        through.contains("wip.txt"),
        "it names what kept it: {through}"
    );
    assert!(through.contains("Nothing was removed"), "{through}");
    assert!(!through.contains("--force"), "{through}");
    in_the_windows_words(&through);
    assert!(added.path.is_dir(), "and nothing was removed");
    in_the_windows_words(
        &remove_piece(
            &root,
            "alpha",
            "thing",
            "nope",
            false,
            &OpenChats::nobody,
            None,
        )
        .expect_err("no such piece"),
    );
}

#[test]
fn a_merge_is_refused_in_the_windows_words() {
    let (_dir, root, _clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

    let dirty = merge_piece(&root, "alpha", "thing", "piece").expect_err("a dirty piece");
    assert!(dirty.contains("uncommitted"), "{dirty}");
    in_the_windows_words(&dirty);
    let missing = merge_piece(&root, "alpha", "thing", "nope").expect_err("no such piece");
    assert!(
        missing.contains("no branch folder called 'nope'"),
        "{missing}"
    );
    in_the_windows_words(&missing);
}

/// A branch folder `piece` of `thing` with one commit of its own.
fn a_branch_with_work(root: &Path) -> PathBuf {
    let added = worktree::add(root, "alpha", "thing", "piece", None).unwrap();
    commit_in(&added.path, "work.txt");
    added.path
}

/// A commit of one new file in `folder`.
fn commit_in(folder: &Path, file: &str) {
    std::fs::write(folder.join(file), "work\n").unwrap();
    git(folder, &["add", "-A"]);
    git(folder, &["commit", "-q", "-m", file]);
}

#[test]
fn a_merge_lands_what_the_question_showed() {
    // #11264: the question names the branch, where it goes and how many commits.
    let (_dir, root, clone) = plane();
    a_branch_with_work(&root);

    let seen = merge_asked(&root, "alpha", "thing", "piece").unwrap();
    assert_eq!(
        (
            seen.task.as_deref(),
            seen.branch.as_str(),
            seen.into.as_deref(),
            seen.ahead
        ),
        (None, "piece", Some("main"), 1)
    );
    assert!(
        !clone.join("work.txt").exists(),
        "the question changed nothing"
    );

    merge_seen(&root, "alpha", "thing", "piece", &seen).unwrap();
    assert!(clone.join("work.txt").exists());
}

#[test]
fn a_branch_that_moved_since_the_question_is_not_merged() {
    let (_dir, root, clone) = plane();
    let folder = a_branch_with_work(&root);
    let seen = merge_asked(&root, "alpha", "thing", "piece").unwrap();
    commit_in(&folder, "later.txt");

    let refused = merge_seen(&root, "alpha", "thing", "piece", &seen).unwrap_err();

    assert!(
        refused.contains("has changed since you were asked"),
        "{refused}"
    );
    assert!(!clone.join("work.txt").exists(), "nothing was merged");
}

#[test]
fn the_question_is_not_asked_of_a_task_s_folder() {
    let (_dir, root, _clone) = plane();
    a_branch_with_work(&root);
    a_task_in(&root, "piece");

    assert_eq!(
        merge_asked(&root, "alpha", "thing", "piece").unwrap_err(),
        purlis_core::dispatchplace::left_to_its_task("check the queue", "piece", true)
    );
}

/// A dispatch record that names branch folder `piece` of `thing` in `alpha` as its
/// worktree, for a task called `check the queue` that is still running. Answers its id.
fn a_task_in(root: &Path, piece: &str) -> String {
    use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
    let chat = |n: u32, name: &str| ChatRef {
        chat: n,
        id: None,
        name: name.to_owned(),
        persona: None,
    };
    let opening = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: chat(3, "steward 3"),
            ..Default::default()
        },
        persona: None,
        worker: Worker {
            chat: chat(7, "devops 7"),
            ..Default::default()
        },
        task: Some("check the queue".to_owned()),
        place: Place {
            workspace: Some("alpha".to_owned()),
            folder: None,
            worktree: Some(dispatchrecord::Worktree {
                repo: "thing".to_owned(),
                piece: piece.to_owned(),
                branch: Some(piece.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            rest: Default::default(),
        },
        brief: "b".to_owned(),
        report_owed: true,
    };
    dispatchrecord::open(root, opening, jiff::Timestamp::now())
        .unwrap()
        .id
}

#[test]
fn a_task_s_branch_folder_is_merged_and_discarded_from_its_changes_and_not_here() {
    // #1534: the explorer's own Merge and Remove have none of the guards a task's folder
    // needs, so a folder a dispatch record names is refused with where to go instead.
    let (_dir, root, clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
    std::fs::write(added.path.join("work.txt"), "work\n").unwrap();
    git(&added.path, &["add", "-A"]);
    git(&added.path, &["commit", "-q", "-m", "work"]);
    a_task_in(&root, "check");

    let merged = merge_piece(&root, "alpha", "thing", "check").unwrap_err();
    assert_eq!(
        merged,
        purlis_core::dispatchplace::left_to_its_task("check the queue", "check", true)
    );
    in_the_windows_words(&merged);
    // A Remove not forced says why the folder is not finished (ADR 0110); a forced one is
    // left to the task's Changes tab, finished or not.
    let removed = remove_piece(
        &root,
        "alpha",
        "thing",
        "check",
        false,
        &OpenChats::nobody,
        None,
    )
    .unwrap_err();
    assert!(
        removed.contains("not finished: its task has not ended"),
        "{removed}"
    );
    assert!(removed.contains("Changes tab"), "{removed}");
    in_the_windows_words(&removed);
    let removed = remove_piece(
        &root,
        "alpha",
        "thing",
        "check",
        true,
        &OpenChats::nobody,
        None,
    )
    .unwrap_err();
    assert_eq!(
        removed,
        purlis_core::dispatchplace::left_to_its_task("check the queue", "check", false)
    );
    in_the_windows_words(&removed);
    assert!(added.path.is_dir(), "nothing was removed");
    assert!(!clone.join("work.txt").exists(), "nothing was merged");

    // A branch folder no record names is the explorer's, as before.
    worktree::add(&root, "alpha", "thing", "mine", None).unwrap();
    remove_piece(
        &root,
        "alpha",
        "thing",
        "mine",
        false,
        &OpenChats::nobody,
        None,
    )
    .expect("not a task's");
}

#[test]
fn the_explorer_reads_the_dispatch_store_as_purlis_worktree_remove_does() {
    // #1534: a record that does not read still holds the folder its text names, and a name
    // typed in another case is the same folder where the file system folds case.
    let (_dir, root, clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
    std::fs::write(added.path.join("work.txt"), "work\n").unwrap();
    git(&added.path, &["add", "-A"]);
    git(&added.path, &["commit", "-q", "-m", "work"]);
    let id = a_task_in(&root, "check");
    #[cfg(target_os = "macos")]
    assert!(
        remove_piece(
            &root,
            "ALPHA",
            "Thing",
            "CHECK",
            true,
            &OpenChats::nobody,
            None
        )
        .unwrap_err()
        .contains("Changes tab"),
        "a case variant of a task's folder is the task's"
    );

    let file = purlis_core::dispatchrecord::dir(&root).join(format!("{id}.json"));
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, &text[..text.find("\"brief\"").unwrap()]).unwrap();

    let merged = merge_piece(&root, "alpha", "thing", "check").unwrap_err();
    assert!(merged.contains("cannot read"), "{merged}");
    assert!(merged.contains(&id), "{merged}");
    assert!(merged.ends_with("Nothing was merged."), "{merged}");
    in_the_windows_words(&merged);
    for force in [false, true] {
        let removed = remove_piece(
            &root,
            "alpha",
            "thing",
            "check",
            force,
            &OpenChats::nobody,
            None,
        )
        .unwrap_err();
        assert!(removed.contains(&id), "{removed}");
        assert!(removed.ends_with("Nothing was removed."), "{removed}");
        in_the_windows_words(&removed);
    }
    assert!(added.path.join("work.txt").is_file(), "nothing was removed");
    assert!(!clone.join("work.txt").exists(), "nothing was merged");
}

#[test]
fn a_task_s_folder_that_is_already_gone_can_still_be_cleared_from_the_explorer() {
    let (_dir, root, _clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
    a_task_in(&root, "check");
    std::fs::remove_dir_all(&added.path).unwrap();

    let removed = remove_piece(
        &root,
        "alpha",
        "thing",
        "check",
        false,
        &OpenChats::nobody,
        None,
    );

    assert!(
        !removed
            .as_ref()
            .is_err_and(|why| why.contains("Changes tab")),
        "a stale registration is the core's to answer: {removed:?}"
    );
    assert!(
        merge_piece(&root, "alpha", "thing", "check")
            .unwrap_err()
            .contains("Changes tab")
    );
}

#[test]
fn an_ended_task_s_folder_in_a_repo_purlis_runs_no_git_in_is_kept_naming_the_way_out() {
    // The explorer's Remove takes the removal's steps (A2.4), whose git runs only in a
    // checked clone: where the repo's own git settings name a program, it is refused (fail
    // closed), and its sentence names the key and the way out.
    let (_dir, root, clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
    let id = a_task_in(&root, "check");
    git(&clone, &["config", "filter.lfs.clean", "cat"]);
    assert!(
        remove_piece(
            &root,
            "alpha",
            "thing",
            "check",
            false,
            &OpenChats::nobody,
            None
        )
        .unwrap_err()
        .contains("Changes tab"),
        "a running task's folder stays the task's"
    );

    purlis_core::dispatchrecord::close(
        &root,
        &id,
        purlis_core::dispatchrecord::Ending {
            report: None,
            usage: None,
        },
        jiff::Timestamp::now(),
    )
    .unwrap();

    let kept = remove_piece(
        &root,
        "alpha",
        "thing",
        "check",
        false,
        &OpenChats::nobody,
        None,
    )
    .expect_err("no git runs in a repo whose settings name a program");
    assert!(kept.contains("filter.lfs.clean"), "{kept}");
    assert!(kept.contains("your own terminal"), "{kept}");
    assert!(kept.contains("Nothing was removed"), "{kept}");
    assert!(added.path.is_dir(), "and nothing was removed");
    assert!(
        merge_piece(&root, "alpha", "thing", "check").is_err(),
        "and a merge is still never the explorer's"
    );
}

#[test]
fn a_listing_is_refused_in_the_windows_words() {
    let (_dir, root, _clone) = plane();

    let refused = pieces_of(&root, "alpha", "nothing-here").expect_err("no such clone");

    assert!(refused.contains("nothing-here"), "{refused}");
    in_the_windows_words(&refused);
}

#[test]
fn each_branch_row_counts_the_files_its_own_folder_has_uncommitted() {
    // #1701 line 3 / #1718: the Changes icon counts a branch folder's uncommitted files as
    // well as its clone's, so each row carries its own folder's count, changed and
    // untracked alike, and none from the clone it was cut from.
    let (_dir, root, clone) = plane();
    worktree::add(&root, "alpha", "thing", "clean", None).unwrap();
    worktree::add(&root, "alpha", "thing", "busy", None).unwrap();
    std::fs::write(clone.join("README.md"), "the clone's own change\n").unwrap();
    let busy = PathBuf::from(
        pieces_of(&root, "alpha", "thing")
            .unwrap()
            .into_iter()
            .find(|row| row.piece == "busy")
            .expect("the busy row")
            .path,
    );
    std::fs::write(busy.join("README.md"), "changed\n").unwrap();
    std::fs::write(busy.join("new.txt"), "untracked\n").unwrap();

    let counts: Vec<(String, Option<u32>)> = all_states(&root, "alpha", "thing")
        .into_iter()
        .map(|row| (row.piece, row.uncommitted))
        .collect();

    assert!(counts.contains(&("busy".to_owned(), Some(2))), "{counts:?}");
    assert!(
        counts.contains(&("clean".to_owned(), Some(0))),
        "{counts:?}"
    );
}

#[test]
fn a_piece_declared_done_from_its_row_says_so_on_the_row() {
    let (_dir, root, _clone) = plane();
    worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    assert_eq!(
        pieces_of(&root, "alpha", "thing").unwrap()[0].said,
        "",
        "cut by the core directly, so nothing claimed it and nothing is silent"
    );

    declare_done(&root, None, "alpha", "thing", "piece").unwrap();

    assert_eq!(pieces_of(&root, "alpha", "thing").unwrap()[0].said, "done");
    let refused = declare_done(&root, None, "alpha", "thing", "nope").unwrap_err();
    assert!(
        refused.contains("no branch folder called 'nope'"),
        "{refused}"
    );
    in_the_windows_words(&refused);
}

#[test]
fn a_branch_cut_for_a_chat_that_never_started_says_so_on_its_row_and_stays() {
    let (_dir, root, clone) = plane();
    // Cut and never claimed, as a crash between the cut and the start leaves it.
    let added = worktree::add(&root, "alpha", "thing", "chat-1", None).unwrap();
    // A cut is dated by its branch's reflog, and by the tree's `.git` file only where there
    // is none (#835): both are aged, as a cut three days old has them.
    let three_days_ago = |tree: &Path, branch: &str| {
        let ago = std::time::Duration::from_secs(3 * 86400);
        std::fs::File::options()
            .write(true)
            .open(tree.join(".git"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - ago)
            .unwrap();
        let reflog = clone.join(".git/logs/refs/heads").join(branch);
        let text = std::fs::read_to_string(&reflog).unwrap();
        let (first, rest) = text.split_once('\n').unwrap();
        let (head, message) = first.split_once('\t').unwrap();
        assert!(message.starts_with("branch: Created from"), "{first}");
        let mut fields: Vec<&str> = head.rsplitn(3, ' ').collect();
        let seconds = (jiff::Timestamp::now() - jiff::SignedDuration::try_from(ago).unwrap())
            .as_second()
            .to_string();
        fields[1] = &seconds;
        fields.reverse();
        std::fs::write(&reflog, format!("{}\t{message}\n{rest}", fields.join(" "))).unwrap();
    };
    three_days_ago(&added.path, &added.branch);

    let listed = pieces_of(&root, "alpha", "thing").unwrap();

    assert_eq!(listed[0].unclaimed.as_deref(), Some("3d"));
    let row = serde_json::to_value(&listed[0]).unwrap();
    assert_eq!(row["unclaimed"], "3d", "{row}");
    assert!(added.path.is_dir() && has_branch(&clone, "chat-1"));

    // A chat started on a branch of its own is claimed, and its row carries no such word,
    // however old the branch.
    let (started, _) = on_a_branch(&root, None, Some(&clone), None, true, started_in).unwrap();
    let chat_2_branch = pieces_of(&root, "alpha", "thing")
        .unwrap()
        .into_iter()
        .find(|p| p.piece == "chat-2")
        .and_then(|p| p.branch)
        .expect("chat-2 is on a branch");
    three_days_ago(&started.unwrap(), &chat_2_branch);
    let claimed = pieces_of(&root, "alpha", "thing").unwrap();
    let chat_2 = claimed.iter().find(|p| p.piece == "chat-2").unwrap();
    assert_eq!(chat_2.unclaimed, None);
    assert!(serde_json::to_value(chat_2).unwrap()["unclaimed"].is_null());
}

/// How many branch folders the slow-repo tests cut: about what the person had when the
/// list took 21.5 s (#5321).
const MANY: usize = 60;

/// A plane whose clone has [`MANY`] branch folders, each far behind an upstream, so that
/// reading one folder's state (`git status --branch` counts behind) costs about a fifth of
/// a second, as a large real repo's does. The folders' names, in order.
fn a_plane_of_slow_folders() -> (tempfile::TempDir, PathBuf, PathBuf, Vec<String>) {
    let (dir, root, clone) = plane();
    // 50,000 empty commits on `far`, through fast-import: well under a second to make.
    let stream = dir.path().join("far.stream");
    let mut text = String::from(
        "commit refs/heads/far\ncommitter t <t@e.invalid> 0 +0000\ndata 1\nx\nfrom refs/heads/main\n\n",
    );
    for at in 1..50_000 {
        text.push_str(&format!(
            "commit refs/heads/far\ncommitter t <t@e.invalid> {at} +0000\ndata 1\nx\n\n"
        ));
    }
    std::fs::write(&stream, text).unwrap();
    let imported = purlis_core::forklock::spawn(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(["fast-import", "--quiet"])
            .stdin(std::fs::File::open(&stream).unwrap()),
    )
    .unwrap()
    .wait()
    .unwrap();
    assert!(imported.success(), "fast-import: {imported:?}");
    let names: Vec<String> = (0..MANY).map(|n| format!("folder-{n:02}")).collect();
    let mut upstreams = String::new();
    for name in &names {
        worktree::add(&root, "alpha", "thing", name, None).unwrap();
        upstreams.push_str(&format!(
            "[branch \"{name}\"]\n\tremote = .\n\tmerge = refs/heads/far\n"
        ));
    }
    let config = clone.join(".git/config");
    let mut was = std::fs::read_to_string(&config).unwrap();
    was.push_str(&upstreams);
    std::fs::write(&config, was).unwrap();
    (dir, root, clone, names)
}

/// #5321: with many branch folders, each slow to read, the list's first answer names them
/// all at once, without waiting on any folder's state, and says each state is still coming.
#[test]
fn many_slow_branch_folders_are_named_within_two_seconds() {
    let (_dir, root, _clone, names) = a_plane_of_slow_folders();

    let asked = Instant::now();
    let listed = pieces_of(&root, "alpha", "thing").unwrap();
    let took = asked.elapsed();

    let mut named: Vec<String> = listed.iter().map(|p| p.piece.clone()).collect();
    named.sort();
    assert_eq!(named, names);
    assert!(
        took < Duration::from_secs(2),
        "the first answer took {took:?} for {MANY} folders"
    );
    assert!(
        listed
            .iter()
            .all(|p| p.reading == Some(true) && p.uncommitted.is_none()),
        "each folder's state is still coming: {listed:?}"
    );
}

/// #5321: each slow folder's state, once read, is still its own, and the reads overlap:
/// one after another, sixty of these would take a dozen seconds.
#[test]
fn many_slow_branch_folders_each_fill_in_their_own_state() {
    let (_dir, root, _clone, names) = a_plane_of_slow_folders();
    let busy = PathBuf::from(
        pieces_of(&root, "alpha", "thing")
            .unwrap()
            .into_iter()
            .find(|row| row.piece == names[7])
            .expect("the busy row")
            .path,
    );
    std::fs::write(busy.join("README.md"), "changed\n").unwrap();
    std::fs::write(busy.join("new.txt"), "untracked\n").unwrap();

    let asked = Instant::now();
    let states = all_states(&root, "alpha", "thing");
    let took = asked.elapsed();

    let mut counts: Vec<(&str, Option<u32>)> = states
        .iter()
        .map(|s| (s.piece.as_str(), s.uncommitted))
        .collect();
    counts.sort_unstable();
    let expected: Vec<(&str, Option<u32>)> = names
        .iter()
        .map(|name| (name.as_str(), Some(if *name == names[7] { 2 } else { 0 })))
        .collect();
    assert_eq!(counts, expected);
    assert!(states.iter().all(|s| s.unread.is_none()), "{states:?}");
    assert!(
        took < Duration::from_secs(8),
        "reading {MANY} folders took {took:?}"
    );
}

/// What a start was handed, for the tests that stand in for the harness.
fn started_in(cwd: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    Ok(cwd)
}

/// git in `dir`, for a test's own setup.
fn git(dir: &Path, args: &[&str]) {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args),
    )
    .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// Whether the clone still has `branch`.
fn has_branch(clone: &Path, branch: &str) -> bool {
    let listed = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(clone)
            .args(["branch", "--list", branch]),
    )
    .unwrap();
    !listed.stdout.is_empty()
}

#[test]
fn a_chat_started_in_a_clone_starts_on_a_branch_of_its_own_and_is_told_which() {
    let (_dir, root, clone) = plane();

    let (cwd, said) = on_a_branch(&root, None, Some(&clone), None, true, started_in).unwrap();

    assert_eq!(
        cwd,
        Some(root.join("workspaces/alpha/.worktrees/thing/chat-1")),
        "the chat starts on its branch's folder"
    );
    assert_eq!(
        said,
        ["On branch chat-1 in thing, a branch of its own cut from main."],
        "ADR 0072 §4: the operator is told the branch and the repo"
    );
    let listed = pieces_of(&root, "alpha", "thing").unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        listed[0].said.starts_with("silent"),
        "logged claimed once the chat started: {:?}",
        listed[0].said
    );
}

#[test]
fn a_chat_told_to_share_the_clone_starts_in_the_clone() {
    let (_dir, root, clone) = plane();

    let (cwd, said) = on_a_branch(&root, None, Some(&clone), None, false, started_in).unwrap();

    assert!(said.is_empty());
    assert_eq!(cwd, Some(clone));
    assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
}

#[test]
fn a_chat_that_does_not_start_in_a_clone_is_cut_nothing() {
    let (_dir, root, _clone) = plane();
    let workspace = root.join("workspaces/alpha");

    for cwd in [None, Some(workspace.as_path()), Some(root.as_path())] {
        let (_, said) = on_a_branch(&root, None, cwd, None, true, started_in).unwrap();
        assert!(said.is_empty(), "{cwd:?} is not a repo's clone");
    }
    assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
}

#[test]
fn a_start_that_panics_takes_its_branch_back_on_the_way_out() {
    let (_dir, root, clone) = plane();

    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_a_branch(
            &root,
            None,
            Some(&clone),
            None,
            true,
            |_| -> Result<(), String> { panic!("the start fell over") },
        )
    }));

    assert!(unwound.is_err());
    assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
    assert!(!has_branch(&clone, "chat-1"));
}

#[test]
fn a_refused_start_whose_branch_git_keeps_says_so_in_the_windows_words() {
    let (_dir, root, clone) = plane();

    let refused = on_a_branch(
        &root,
        None,
        Some(&clone),
        None,
        true,
        |cwd| -> Result<(), String> {
            // Work lands on the branch, and another ref holds it: the folder can go, and
            // `branch -d` still refuses, because it is not merged.
            let at = cwd.unwrap();
            std::fs::write(at.join("work.txt"), "work\n").unwrap();
            git(&at, &["add", "-A"]);
            git(&at, &["commit", "-q", "-m", "work"]);
            git(&at, &["branch", "also"]);
            Err("agents are stopped".to_string())
        },
    )
    .unwrap_err();

    assert_eq!(
        refused,
        "agents are stopped\nIts folder was taken back, and git kept the branch chat-1 in thing."
    );
    assert!(has_branch(&clone, "chat-1"));
}

#[test]
fn a_chat_that_was_refused_takes_its_branch_back_with_it() {
    let (_dir, root, clone) = plane();

    let refused = on_a_branch(&root, None, Some(&clone), Some("fix login"), true, |_| {
        Err::<(), _>("agents are stopped".to_string())
    })
    .unwrap_err();

    assert_eq!(refused, "agents are stopped", "the start's own sentence");
    assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
    let branch = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(["branch", "--list", "fix-login"]),
    )
    .unwrap();
    assert!(branch.stdout.is_empty(), "the branch went with its folder");
}

#[test]
fn a_branch_cut_from_the_window_is_refused_in_the_windows_words() {
    let (_dir, root, _clone) = plane();
    cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap();

    let taken = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap_err();

    assert_eq!(
        taken,
        "branch 'spike' already exists in thing. Pick another name, or delete that branch \
         if nothing on it is needed."
    );
}

#[test]
fn a_branch_cut_from_the_window_is_named_as_typed_and_logged() {
    let (_dir, root, _clone) = plane();

    let cut = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap();
    let generated = cut_branch(&root, None, "alpha", "thing", None).unwrap();
    let taken = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap_err();

    assert_eq!(
        (cut.piece.as_str(), cut.branch.as_str()),
        ("spike", "spike")
    );
    assert_eq!(generated.branch, "chat-1");
    assert!(taken.contains("already exists"), "{taken}");
    let listed = pieces_of(&root, "alpha", "thing").unwrap();
    assert!(
        listed.iter().all(|p| p.said.starts_with("silent")),
        "{listed:?}"
    );
}

#[test]
fn forcing_is_a_second_decision_and_it_goes_through() {
    let (_dir, root, _clone) = plane();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

    remove_piece(
        &root,
        "alpha",
        "thing",
        "piece",
        true,
        &OpenChats::nobody,
        None,
    )
    .expect("the operator said to discard it");

    assert!(!added.path.exists());
}

#[test]
fn a_start_on_an_issue_whose_folder_is_no_clone_is_refused_and_never_starts_where_it_stands() {
    // W15: a start on an item names its branch exactly. Where the planned folder is no repo's
    // clone (`clone_at` answers none), it is refused rather than started on whatever branch the
    // folder is on.
    let (_dir, root, clone) = plane();
    let naming = purlis_core::chatpiece::Naming::Exactly("12-fix-the-login-page".to_owned());
    for not_a_clone in [root.clone(), clone.join("src")] {
        std::fs::create_dir_all(&not_a_clone).unwrap();
        let mut started = false;
        let refused = on_a_branch_as(
            &root,
            None,
            Some(&not_a_clone),
            naming.clone(),
            true,
            |_, _| {
                started = true;
                Ok(())
            },
        )
        .expect_err("started where no branch was cut");
        assert!(!started, "the chat started in {}", not_a_clone.display());
        assert!(
            refused.contains("12-fix-the-login-page") && refused.contains("not one"),
            "{refused}"
        );
    }
}

#[test]
fn a_second_start_on_the_same_issue_is_refused_and_starts_nothing() {
    // W15: the issue's branch is named exactly, so a second start under the same name meets the
    // first's branch and is refused before its chat starts.
    let (_dir, root, clone) = plane();
    let naming = purlis_core::chatpiece::Naming::Exactly("12-fix-the-login-page".to_owned());
    let (first, _) = on_a_branch_as(
        &root,
        None,
        Some(&clone),
        naming.clone(),
        true,
        |cwd, cut| Ok((cwd, cut.map(|cut| cut.branch.clone()))),
    )
    .expect("the first start");
    assert_eq!(first.1.as_deref(), Some("12-fix-the-login-page"));
    assert!(first.0.is_some_and(|cwd| cwd != clone));

    let mut started = false;
    on_a_branch_as(&root, None, Some(&clone), naming, true, |_, _| {
        started = true;
        Ok(())
    })
    .expect_err("a second start under the issue's branch");
    assert!(!started, "the second chat started");
}
