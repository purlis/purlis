// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one delete function** (map #7990, A1; R-062, R-066, R-520; design §3.4 step 13): every
//! branch purlis deletes goes through `standing::drop_carried`, which refuses a branch open in
//! any folder, writes `refs/purlis/removed/<id>` and deletes the branch at the judged tip in one
//! `git update-ref --stdin` transaction (both or neither), takes the branch's config section,
//! and waits out a held ref lock before it answers `Pending`.
//!
//! Real git, on a plane with one clone.

use crate::support;

use std::path::Path;

use purlis_core::change::{self, Member, Record};
use purlis_core::worktree::standing::{self, Dropped};

use support::folders::has_branch;
use support::git;

/// The commit `rev` names in `dir`.
fn sha(dir: &Path, rev: &str) -> String {
    let out = git(dir, &["rev-parse", rev]);
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Every ref under `refs/purlis/removed/`, as `<sha> <name>` lines.
fn hidden(clone: &Path) -> String {
    let out = git(
        clone,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            "refs/purlis/removed/",
        ],
    );
    String::from_utf8(out.stdout).unwrap()
}

/// A branch `name` of the clone at its HEAD, with a base recorded as purlis records one.
fn cut(f: &support::Fixture, name: &str) -> String {
    git(&f.clone, &["branch", name]);
    git(
        &f.clone,
        &["config", &format!("branch.{name}.charterBase"), "main"],
    );
    sha(&f.clone, &format!("refs/heads/{name}"))
}

fn id() -> ulid::Ulid {
    ulid::Ulid::from_parts(1_780_000_000_000, 7)
}

fn dropped(f: &support::Fixture, branch: &str, tip: &str) -> Dropped {
    standing::drop_carried(&f.plane, &f.ws, &f.repo, branch, tip, id())
}

#[test]
fn a_branch_at_its_judged_tip_is_deleted_and_its_commit_kept_under_the_hidden_ref() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert!(!has_branch(&f.clone, "lane"));
    assert_eq!(
        hidden(&f.clone),
        format!("{tip} refs/purlis/removed/{}\n", id())
    );
}

/// The change a chat's start writes for `branch` of the fixture's clone: named after the
/// branch, with that one member (the app's `workstart::registered`, #9505).
fn as_started(f: &support::Fixture, branch: &str) -> Record {
    let mut record = Record::new(
        branch,
        "Fix the login page",
        "Fixture",
        "2026-12-11T10:00:00+00:00",
    );
    record.members.push(Member {
        repo: f.repo.clone(),
        branch: branch.to_owned(),
        needs: Vec::new(),
    });
    record
}

/// A start of `branch` in workspace `ws`, as `workstart::registered` makes one: the change
/// written, then what it wrote noted in the app's own state.
fn started_in(f: &support::Fixture, ws: &str, branch: &str) -> Record {
    let record = as_started(f, branch);
    change::store::write(&f.plane, ws, &record).unwrap();
    change::started::record(
        &f.plane,
        ws,
        branch,
        &f.repo,
        branch,
        "2026-12-11T10:00:00Z".parse().unwrap(),
    )
    .unwrap();
    record
}

fn started(f: &support::Fixture, branch: &str) -> Record {
    started_in(f, &f.ws, branch)
}

#[test]
fn the_change_a_start_wrote_goes_with_its_branch_and_the_removal_is_told() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    started(&f, "lane");

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert!(
        !change::store::exists(&f.plane, &f.ws, "lane"),
        "the untouched change a start made is gone with its branch"
    );
    assert_eq!(
        standing::take_let_go().as_deref(),
        Some("Removed the empty change lane its start made")
    );
}

#[test]
fn a_person_s_own_change_of_the_same_shape_is_kept_when_its_branch_goes() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    // `purlis change create lane`, `purlis change add lane api --branch lane`: no start made it.
    let own = as_started(&f, "lane");
    change::store::write(&f.plane, &f.ws, &own).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        own,
        "a change no start noted is the person's"
    );
    assert_eq!(standing::take_let_go(), None);
}

#[test]
fn a_start_s_change_the_person_edited_is_kept_when_its_branch_goes() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let mut edited = started(&f, "lane");
    edited.why = "Fix the login page, and the session timeout with it".into();
    change::store::write(&f.plane, &f.ws, &edited).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        edited,
        "a record that is no longer what the start wrote is kept"
    );
}

#[test]
fn a_landed_start_change_is_kept_for_its_revert() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let record = started(&f, "lane");
    let landing = change::landing::Landing::new(
        "lane",
        &f.repo,
        12,
        &tip,
        &tip,
        "2026-12-11T11:00:00Z".parse().unwrap(),
    );
    change::landing::append(&f.plane, &f.ws, "laptop", &landing).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        record,
        "`purlis change revert lane` reads this record"
    );
}

#[test]
fn a_start_change_with_a_pending_landing_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let record = started(&f, "lane");
    let pending = change::pending::Pending::new(
        "lane",
        &f.repo,
        12,
        &tip,
        change::pending::Via::Queue,
        change::pending::Stage::Asked,
        "2026-12-11T11:00:00Z".parse().unwrap(),
    );
    change::pending::append(&f.plane, &f.ws, "laptop", &pending).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        record,
        "a land in flight reads this record"
    );
}

/// `workspaces/<ws>/changes/log/` and below, made, for a test to put a log file in.
fn log_folder(f: &support::Fixture, below: &[&str]) -> std::path::PathBuf {
    let mut dir = f.plane.join("workspaces").join(&f.ws).join("changes/log");
    for sub in below {
        dir = dir.join(sub);
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A landing log that cannot be read whole (a torn append left bytes that are not UTF-8) may
/// hold a landing of the change: it is kept, never read as "nothing landed it" (#9512's review).
#[test]
fn a_start_change_is_kept_while_a_landing_log_cannot_be_read() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let record = started(&f, "lane");
    let mut torn = br#"{"change":"lane","repo":"api"}"#.to_vec();
    torn.extend_from_slice(b"\n{\"change\":\"la\xff\xfe");
    std::fs::write(log_folder(&f, &[]).join("desk.jsonl"), torn).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        record,
        "a log that can't be read may hold its landing"
    );
    assert_eq!(standing::take_let_go(), None);
}

/// A line naming the change in a shape the landing reader would not take (another build's, or
/// a hand edit's) still says something landed it, or started to: it keeps the change.
#[test]
fn a_start_change_named_by_an_odd_shaped_log_line_is_kept() {
    purlis_core::unsteered!();
    for below in [&[][..], &["pending"][..]] {
        let f = support::plane_with_clone("api");
        let tip = cut(&f, "lane");
        let record = started(&f, "lane");
        std::fs::write(
            log_folder(&f, below).join("desk.jsonl"),
            "{\"change\":\"lane\",\"note\":\"landed by hand\"}\n",
        )
        .unwrap();

        assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

        assert_eq!(
            change::store::read(&f.plane, &f.ws, "lane").unwrap(),
            record,
            "a line in log/{below:?} names it"
        );
    }
}

/// A person's change of the same shape is kept even where a start's note names that change,
/// once its bytes are not the ones the note's hash was taken of.
#[test]
fn a_person_s_change_beside_a_start_note_of_another_hash_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    started(&f, "lane");
    let mut own = as_started(&f, "lane");
    own.why = "The person's own change".into();
    own.by = "Person".into();
    change::store::write(&f.plane, &f.ws, &own).unwrap();

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, &f.ws, "lane").unwrap(),
        own,
        "the note's hash is of other bytes"
    );
    assert_eq!(standing::take_let_go(), None);
}

#[test]
fn a_start_change_of_another_workspace_is_untouched() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    std::fs::create_dir_all(f.plane.join("workspaces").join("other")).unwrap();
    let theirs = started_in(&f, "other", "lane");

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(
        change::store::read(&f.plane, "other", "lane").unwrap(),
        theirs,
        "only the deleting clone's workspace is looked in"
    );
}

#[test]
fn a_branch_that_is_kept_keeps_the_change_its_start_wrote() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let judged = cut(&f, "lane");
    started(&f, "lane");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &["worktree", "add", "-q", lane.to_str().unwrap(), "lane"],
    );

    let answer = dropped(&f, "lane", &judged);

    assert!(matches!(answer, Dropped::Kept(_)), "{answer:?}");
    assert!(change::store::exists(&f.plane, &f.ws, "lane"));
}

#[test]
fn the_branch_s_config_section_goes_with_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["config", "branch.lane.remote", "origin"]);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    let left = support::git_tried(&f.clone, &["config", "--get-regexp", r"^branch\.lane\."]);
    assert!(
        left.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&left.stdout)
    );
}

#[test]
fn the_one_delete_function_writes_both_refs_or_neither() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let judged = cut(&f, "lane");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &["worktree", "add", "-q", lane.to_str().unwrap(), "lane"],
    );
    f.commit(&lane, "after the judge");
    git(
        &f.clone,
        &["worktree", "remove", "--force", lane.to_str().unwrap()],
    );
    let moved = sha(&f.clone, "refs/heads/lane");

    let answer = dropped(&f, "lane", &judged);

    assert!(matches!(answer, Dropped::Kept(_)), "{answer:?}");
    assert_eq!(sha(&f.clone, "refs/heads/lane"), moved);
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_branch_checked_out_in_another_folder_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &["worktree", "add", "-q", lane.to_str().unwrap(), "lane"],
    );

    assert_eq!(
        dropped(&f, "lane", &tip),
        Dropped::Kept("`lane` is open in another folder".to_owned())
    );

    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_branch_checked_out_in_the_clone_itself_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["checkout", "-q", "lane"]);

    assert_eq!(
        dropped(&f, "lane", &tip),
        Dropped::Kept("`lane` is open in another folder".to_owned())
    );

    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn the_same_delete_run_twice_is_done_the_second_time_and_writes_nothing_more() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);
    let after_once = hidden(&f.clone);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(hidden(&f.clone), after_once);
    assert!(!has_branch(&f.clone, "lane"));
}

#[test]
fn a_branch_something_else_deleted_with_no_hidden_ref_is_gone() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["branch", "-q", "-D", "lane"]);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Gone);
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_held_ref_lock_is_waited_on_and_then_answers_pending() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lock = f.clone.join(".git/refs/heads/lane.lock");
    std::fs::write(&lock, "").unwrap();
    let mut waits = 0;

    let answer =
        standing::drop_carried_with(&f.plane, &f.ws, &f.repo, "lane", &tip, id(), &mut || {
            waits += 1;
            waits < 3
        });

    assert_eq!(answer, Dropped::Pending);
    assert_eq!(waits, 3, "it waited, then gave up");
    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_ref_lock_let_go_during_the_wait_lets_the_delete_through() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lock = f.clone.join(".git/refs/heads/lane.lock");
    std::fs::write(&lock, "").unwrap();

    let answer =
        standing::drop_carried_with(&f.plane, &f.ws, &f.repo, "lane", &tip, id(), &mut || {
            std::fs::remove_file(&lock).unwrap();
            true
        });

    assert_eq!(answer, Dropped::Deleted);
    assert!(!has_branch(&f.clone, "lane"));
}

#[test]
fn a_hidden_ref_already_there_with_the_branch_back_keeps_the_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(
        &f.clone,
        &["update-ref", &format!("refs/purlis/removed/{}", id()), &tip],
    );

    let answer = dropped(&f, "lane", &tip);

    assert!(matches!(answer, Dropped::Kept(_)), "{answer:?}");
    assert!(has_branch(&f.clone, "lane"));
}

/// The text of `path` under the crate, with each line's `//` comment cut off, and nothing
/// from its first `#[cfg(test)]` on: the code that runs, not what is said of it or its tests.
fn code_of(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    let text = text.split("#[cfg(test)]").next().unwrap_or("");
    text.lines()
        .map(|line| match line.find("//") {
            Some(at) if !line[..at].contains('"') => &line[..at],
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn crate_path(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[test]
fn no_branch_delete_is_left_in_a_removal_path() {
    purlis_core::unsteered!();
    // R-062: every branch purlis deletes goes through the one delete function, never by `git
    // branch -d` or `-D` (at 7b8920d0ae: worktree/mod.rs:1269, worktree/standing.rs:268,
    // dispatchplace.rs:2052). Read across the whole core and the app host: an argv that names
    // `branch` and then a delete flag, or a flag chosen into it.
    let mut files = Vec::new();
    rust_files(&crate_path("src"), &mut files);
    rust_files(&crate_path("../../app/src-tauri/src"), &mut files);
    let shapes = [
        "\"branch\", \"-d\"",
        "\"branch\", \"-D\"",
        "\"branch\", \"--delete\"",
        "\"branch\", flag",
        "branch -d --",
        "branch -D --",
    ];
    for path in files {
        let name = path.to_string_lossy();
        if name.ends_with("tests.rs") || name.contains("/tests/") || name.ends_with("_tests.rs") {
            continue;
        }
        let code: String = code_of(&path)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for shape in shapes {
            assert!(
                !code.contains(shape),
                "{name} deletes a branch by git's own `branch`: {shape}"
            );
        }
    }
}

#[test]
fn drop_carried_is_the_one_delete_function() {
    purlis_core::unsteered!();
    // R-494: the delete is `standing::drop_carried`, changed in place: its one body is the only
    // ref write in standing.rs, and finished.rs says so where `OnBase` is.
    let standing = code_of(&crate_path("src/worktree/standing.rs"));
    let body_from = standing
        .find("pub(crate) fn drop_in_clone(")
        .expect("drop_carried's body");
    let body = &standing[body_from..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert_eq!(standing.matches("update-ref").count(), 1, "one ref write");
    assert!(body.contains("\"update-ref\", \"--stdin\""), "{body}");
    let carried = code_of(&crate_path("src/worktree/standing.rs"));
    let wrapper_from = carried.find("pub fn drop_carried(").unwrap();
    let wrapper = &carried[wrapper_from..];
    let wrapper = &wrapper[..wrapper.find("\n}\n").unwrap()];
    assert!(wrapper.contains("drop_carried_with("), "{wrapper}");
    let finished = std::fs::read_to_string(crate_path("src/finished.rs")).unwrap();
    assert!(
        finished.contains("the one delete function at the judged tip"),
        "finished.rs's OnBase still names git's own delete"
    );
    assert!(
        !finished.contains("git branch -d"),
        "finished.rs names `git branch -d`"
    );
    assert!(
        !finished.contains("git branch -D"),
        "finished.rs names `git branch -D`"
    );
}

/// Every `.rs` file below `dir`.
fn rust_files(dir: &Path, into: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn only_the_one_delete_function_and_restore_write_refs_purlis_removed() {
    purlis_core::unsteered!();
    // R-165: the namespace's name is written once, in standing.rs, and any other file names it
    // only to leave it out of a reading (`--exclude=`), never to write it.
    let mut files = Vec::new();
    rust_files(&crate_path("src"), &mut files);
    rust_files(&crate_path("../../app/src-tauri/src"), &mut files);
    let standing = crate_path("src/worktree/standing.rs");
    for path in files {
        let name = path.to_string_lossy();
        if name.ends_with("tests.rs") || name.contains("/tests/") || name.ends_with("_tests.rs") {
            continue;
        }
        let code = code_of(&path);
        if path == standing {
            assert_eq!(
                code.matches("refs/purlis/removed").count(),
                1,
                "one spelling"
            );
            continue;
        }
        assert!(
            !code.contains("refs/purlis/removed"),
            "{name} spells the hidden refs' namespace"
        );
        let derives = path == crate_path("src/sweep/removed.rs");
        for (at, _) in code.match_indices("standing::REMOVED") {
            let before = &code[at.saturating_sub(40)..at];
            // R-158: the one name a removal's hidden ref has, derived from the mark's id for
            // Restore and expiry, and from nothing else.
            if derives && before.contains("format!(\"{}{id}\", crate::worktree::") {
                continue;
            }
            assert!(
                before.contains("--exclude="),
                "{name} names the hidden refs other than to leave them out: {}",
                &code[at.saturating_sub(40)..(at + 20).min(code.len())]
            );
        }
    }
}

#[test]
fn a_commit_only_a_hidden_ref_holds_counts_as_unreachable() {
    purlis_core::unsteered!();
    // R-168: `unique_commits` reads `--branches --remotes`, never `refs/purlis/`: a folder's
    // commit a hidden ref holds is still the folder's alone.
    let f = support::plane_with_clone("api");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lane",
            lane.to_str().unwrap(),
        ],
    );
    f.commit(&lane, "only here");
    let held = sha(&lane, "HEAD");
    git(
        &f.clone,
        &[
            "update-ref",
            &format!("refs/purlis/removed/{}", id()),
            &held,
        ],
    );

    assert_eq!(
        purlis_core::worktree::unique_commits_of(&lane, Some("lane")),
        Some(1)
    );
}

#[test]
fn a_commit_only_a_hidden_ref_holds_is_still_listed_as_only_in_the_folder_s_reflog() {
    purlis_core::unsteered!();
    // R-168: the reflog-only list reads `--not --exclude=refs/purlis/removed/* --all`, and leaves
    // out what a pool was sent (#9793) the same way.
    let f = support::plane_with_clone("api");
    let code = purlis_core::piececmd::add(
        &f.plane,
        &f.ws,
        &f.repo,
        "lane",
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_780_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0);
    let lane = f.workspace().join(".worktrees").join(&f.repo).join("lane");
    f.commit(&lane, "dropped");
    let dropped = sha(&lane, "HEAD");
    git(&lane, &["reset", "-q", "--hard", "HEAD~"]);
    git(
        &f.clone,
        &[
            "update-ref",
            &format!("refs/purlis/removed/{}", id()),
            &dropped,
        ],
    );
    git(
        &f.clone,
        &["update-ref", "refs/purlis/sent-to/builds/lane", &dropped],
    );

    let risk = standing::at_risk(&f.plane, &f.ws, &f.repo, "lane")
        .unwrap()
        .unwrap();

    let own = risk.own.expect("the folder's own git is read");
    assert!(
        own.reflog_only
            .iter()
            .any(|line| line.ends_with(" dropped")),
        "{:?}",
        own.reflog_only
    );
}

#[test]
fn the_broker_takes_no_ask_that_names_a_ref() {
    purlis_core::unsteered!();
    // R-165: a chat's git reaches `refs/purlis/` only through its own git line, which the Bash
    // guard reads (A9c): no ask of the app's broker names a ref. `branch` is a new branch's
    // name, written under `refs/heads/`, and `base` a start point it is read from. A field
    // added here is a question for that guard first.
    let source = std::fs::read_to_string(crate_path("src/hookwire.rs")).unwrap();
    let from = source.find("pub enum GitWork {").expect("GitWork");
    let body = &source[from..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let mut fields: Vec<&str> = body
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (name, _) = line.split_once(':')?;
            (!line.starts_with("//") && name.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
                .then_some(name)
        })
        .collect();
    fields.sort_unstable();
    fields.dedup();
    assert_eq!(
        fields,
        [
            "act",
            "base",
            "branch",
            "delete_branch",
            "dry_run",
            "keep_branches",
            "lease",
            "message",
            "no_push",
            "piece",
            "pull",
            "reason",
            "repo",
            "repos",
            "sign",
            "step",
            "vision",
        ]
    );
}

#[test]
fn a_branch_its_recorded_base_lacks_is_kept_by_a_removal_asked_to_delete_it() {
    purlis_core::unsteered!();
    // D9.1: where a base is recorded, it alone says whether the branch reached it. The clone
    // standing on another branch that holds it, as `git branch -d` would ask, is not its base.
    let f = support::plane_with_clone("api");
    let code = purlis_core::piececmd::add(
        &f.plane,
        &f.ws,
        &f.repo,
        "lane",
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_780_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0);
    let lane = f.workspace().join(".worktrees").join(&f.repo).join("lane");
    f.commit(&lane, "only on lane");
    git(&f.clone, &["checkout", "-q", "-b", "side"]);
    git(&f.clone, &["merge", "-q", "--ff-only", "lane"]);

    let removed =
        purlis_core::worktree::remove(&f.plane, &f.ws, &f.repo, "lane", false, true).unwrap();

    assert!(!removed.branch_deleted);
    assert!(has_branch(&f.clone, "lane"));
}

#[test]
fn a_judged_tip_or_a_name_that_could_carry_another_line_writes_nothing() {
    purlis_core::unsteered!();
    // The transaction is git's input: a tip that is not a whole commit id, or a name holding a
    // line break, never reaches it.
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    for (branch, judged) in [
        ("lane", format!("{tip}\ndelete refs/heads/main {tip}")),
        ("lane", "HEAD".to_owned()),
        ("lane\ndelete refs/heads/main", tip.clone()),
    ] {
        let answer = dropped(&f, branch, &judged);
        assert!(
            matches!(answer, Dropped::Kept(_)),
            "{branch:?} {judged:?}: {answer:?}"
        );
    }
    assert!(has_branch(&f.clone, "lane") && has_branch(&f.clone, "main"));
    assert_eq!(hidden(&f.clone), "");
}

/// A plain folder `name`, cut from the clone's HEAD as the terminal cuts one, with one commit of
/// its own; its path.
fn a_lane(f: &support::Fixture, name: &str) -> std::path::PathBuf {
    let code = purlis_core::piececmd::add(
        &f.plane,
        &f.ws,
        &f.repo,
        name,
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_780_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0);
    let lane = f.workspace().join(".worktrees").join(&f.repo).join(name);
    f.commit(&lane, &format!("only on {name}"));
    lane
}

#[test]
fn a_recorded_base_that_cannot_be_read_keeps_the_branch() {
    purlis_core::unsteered!();
    // D9.1, failing closed: two bases recorded, or a detached one, say nothing the branch
    // reached, so the clone's HEAD holding it is never asked in their place.
    for (name, record) in [
        (
            "doubled",
            &["config", "--add", "branch.doubled.charterBase", "release"][..],
        ),
        (
            "detached",
            &["config", "branch.detached.charterBase", "detached:0123abc"][..],
        ),
    ] {
        let f = support::plane_with_clone("api");
        a_lane(&f, name);
        git(&f.clone, record);
        git(&f.clone, &["merge", "-q", "--ff-only", name]);

        let removed =
            purlis_core::worktree::remove(&f.plane, &f.ws, &f.repo, name, false, true).unwrap();

        assert!(!removed.branch_deleted, "{name}");
        assert!(has_branch(&f.clone, name), "{name}");
    }
}

#[test]
fn refs_that_cannot_be_read_keep_the_branch() {
    purlis_core::unsteered!();
    // drop_in_clone's second read: `git for-each-ref` failing is not "both gone".
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let packed = f.clone.join(".git/packed-refs");
    std::fs::write(&packed, "garbage line\n").unwrap();

    let answer = dropped(&f, "lane", &tip);

    std::fs::remove_file(&packed).unwrap();
    let Dropped::Kept(why) = &answer else {
        panic!("{answer:?}");
    };
    assert!(why.contains("would not read the branch's refs"), "{why}");
    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}
