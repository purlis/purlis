// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8364: `purlis worktree update --continue` commits the whole resolution of a stopped merge or
//! rebase, every tracked change in the folder and not only the files git named as conflicted,
//! and a merge takes the message it is given.

use super::*;

fn merge() -> UpdateStep {
    UpdateStep::Merge {
        base: None,
        take_base_baselines: false,
    }
}

/// A piece with `other.txt` of its own, stopped by `step` on a conflict in `shared.txt`.
fn stopped_on_a_conflict(w: &World, step: &UpdateStep) -> PathBuf {
    let (code, cut) = add(w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "other.txt", "other\n");
    commit_in(&piece, "shared.txt", "a\nmine\nc\n");
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    let (code, said) = update(w, "p1", step, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("conflict in shared.txt"), "{said}");
    piece
}

#[test]
fn a_merges_continue_commits_every_tracked_change_and_names_the_untracked_files() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &merge());
    write(&piece, "shared.txt", "a\nboth\nc\n");
    write(&piece, "other.txt", "adapted\n");
    std::fs::remove_file(piece.join("README.md")).unwrap();
    write(&piece, "scratch.txt", "not mine to commit\n");

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["show", "HEAD:shared.txt"]), "a\nboth\nc");
    assert_eq!(out(&piece, &["show", "HEAD:other.txt"]), "adapted");
    assert_eq!(
        out(&piece, &["ls-tree", "--name-only", "HEAD", "README.md"]),
        "",
        "the deleted file is deleted in the merge commit"
    );
    assert_eq!(
        out(&piece, &["log", "-1", "--format=%s"]),
        "Merge main into p1"
    );
    assert_eq!(
        out(&piece, &["status", "--porcelain"]),
        "?? scratch.txt",
        "nothing tracked is left out"
    );
    assert!(said.contains("scratch.txt"), "{said}");
}

#[test]
fn a_merges_continue_takes_the_message_it_is_given() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &merge());
    write(&piece, "shared.txt", "a\nboth\nc\n");

    let step = UpdateStep::ContinueWith {
        message: "Merge main: keep both lines\n\nThe body.".to_owned(),
    };
    let (code, said) = update(&w, "p1", &step, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["log", "-1", "--format=%B"]),
        "Merge main: keep both lines\n\nThe body."
    );
    assert_eq!(
        out(&piece, &["log", "-1", "--format=%P"])
            .split(' ')
            .count(),
        2,
        "it is still a merge"
    );
}

#[test]
fn a_rebases_continue_carries_every_tracked_change_into_the_commit_it_replays() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &start(None));
    write(&piece, "shared.txt", "a\nboth\nc\n");
    write(&piece, "other.txt", "adapted\n");

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["show", "HEAD:shared.txt"]), "a\nboth\nc");
    assert_eq!(out(&piece, &["show", "HEAD:other.txt"]), "adapted");
    assert_eq!(out(&piece, &["status", "--porcelain"]), "");
}

#[test]
fn a_rebases_continue_refuses_a_message_and_stays_stopped() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &start(None));
    write(&piece, "shared.txt", "a\nboth\nc\n");

    let step = UpdateStep::ContinueWith {
        message: "mine".to_owned(),
    };
    let (code, said) = update(&w, "p1", &step, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("own message"), "{said}");
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_tracked_change_still_marked_is_refused_and_the_merge_stays_stopped() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &merge());
    write(&piece, "shared.txt", "a\nboth\nc\n");
    write(&piece, "other.txt", "<<<<<<< HEAD\nadapted\n");
    let head = out(&piece, &["rev-parse", "HEAD"]);

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("other.txt"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        out(&piece, &["show", ":other.txt"]),
        "other",
        "the refused file is not staged"
    );
}

#[test]
fn a_merge_message_carrying_purlis_provenance_is_refused_and_nothing_is_staged() {
    purlis_core::unsteered!();
    let w = world();
    let piece = stopped_on_a_conflict(&w, &merge());
    write(&piece, "shared.txt", "a\nboth\nc\n");
    write(&piece, "other.txt", "adapted\n");
    let head = out(&piece, &["rev-parse", "HEAD"]);

    for message in [
        "Merge main\n\nPurlis-Chat: 01J0000000000000000000000\n",
        "Merge main\n\nPurlis-Persona: steward\n",
        "Merge main\0with a NUL",
    ] {
        let step = UpdateStep::ContinueWith {
            message: message.to_owned(),
        };
        let (code, said) = update(&w, "p1", &step, &Reach::default());
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("Nothing was staged"), "{said}");
        assert_eq!(out(&piece, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            out(&piece, &["ls-files", "-u", "--", "shared.txt"])
                .lines()
                .count(),
            3,
            "the conflicted file is not staged"
        );
        assert_eq!(out(&piece, &["show", ":other.txt"]), "other");
    }

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_clone_the_chat_resumes_refuses_a_message_and_moves_nothing() {
    purlis_core::unsteered!();
    let w = world();
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);
    let chat = w.plane.join("workspaces").join(WS);
    let reach = sandboxed(&chat);
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(the_chat_runs_the_named_step(&w, &said), "{said}");

    let step = UpdateStep::ContinueWith {
        message: "mine".to_owned(),
    };
    let (code, said) = update_clone(&w, &step, &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("message"), "{said}");

    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "main"]), theirs);
}
