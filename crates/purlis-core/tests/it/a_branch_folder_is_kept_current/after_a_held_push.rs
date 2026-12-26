// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10487: a runner chat's CI-file push is held, and the person approves it. The forge then has
//! **one commit of its own making** with the files of the tip that was held, which the runner's
//! branch does not have: the app moves only a branch of its own machine's clone
//! (`heldact::follow_published`). The runner's next `purlis worktree push` or `update` puts the
//! branch on that commit, with what the chat committed since on top, so it only adds to it.
//!
//! The forge here is a bare repository whose `pre-receive` hook refuses the push in the words the
//! chat's forge route says of a held one.

use super::*;
use purlis_core::heldact::{NOBODY_HERE, Refused, Requested, said as held_said};
use purlis_core::mergehold::{Base, HeadSha, Repo};

/// What the route's 403 says of a held push of `p1`.
fn held_words() -> String {
    held_said::asked(&the_push())
}

fn the_push() -> Requested {
    Requested::CiPush {
        repo: Repo::try_from("acme/widget").unwrap(),
        branch: Base::try_from("p1").unwrap(),
        tip: HeadSha::try_from("a".repeat(40).as_str()).unwrap(),
    }
}

/// The forge refuses every push, saying `words`, until [`takes_pushes`].
fn refuses_saying(w: &World, words: &str) {
    let hooks = w.forge.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("pre-receive");
    std::fs::write(&hook, format!("#!/bin/sh\necho '{words}' >&2\nexit 1\n")).unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn takes_pushes(w: &World) {
    std::fs::remove_file(w.forge.join("hooks/pre-receive")).unwrap();
}

/// The person's press: the forge's API makes one commit on `parent` with the files of `tip`, and
/// puts `p1` on it. The forge has the files because the press uploads them.
fn published(w: &World, piece: &Path, tip: &str, parent: &str) -> String {
    let url = format!("file://{}", w.forge.display());
    git(
        piece,
        &["push", "-q", &url, &format!("{tip}:refs/heads/uploaded")],
    );
    let tree = format!("{tip}^{{tree}}");
    let tree = out(&w.forge, &["rev-parse", &tree]);
    let made = out(
        &w.forge,
        &[
            "commit-tree",
            &tree,
            "-p",
            parent,
            "-m",
            "as the forge made it",
        ],
    );
    git(&w.forge, &["update-ref", "refs/heads/p1", &made]);
    git(&w.forge, &["update-ref", "-d", "refs/heads/uploaded"]);
    assert_ne!(made, tip);
    made
}

fn is_ancestor(dir: &Path, old: &str, new: &str) -> bool {
    support::git_tried(dir, &["merge-base", "--is-ancestor", old, new])
        .status
        .success()
}

/// `p1` pushed once, then a CI-file commit whose push the forge held. The folder, what the forge
/// had then, and the held tip.
fn held(w: &World) -> (PathBuf, String, String) {
    let piece = pushed_piece(w, "p1");
    let base = forge_has(w, "p1");
    commit_in(&piece, "ci.yml", "on: push\n");
    let tip = out(&piece, &["rev-parse", "HEAD"]);
    refuses_saying(w, &held_words());
    let (code, said) = push(w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("purlis holds pushes"), "{said}");
    takes_pushes(w);
    (piece, base, tip)
}

#[test]
fn a_second_push_after_a_held_one_was_approved_adds_to_the_commit_the_forge_made() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, tip) = held(&w);
    let made = published(&w, &piece, &tip, &base);
    commit_in(&piece, "fix.txt", "a review fix\n");
    // Work not committed stays as it is.
    write(&piece, "wip.txt", "not yet\n");

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    let head = out(&piece, &["rev-parse", "HEAD"]);
    assert_eq!(forge_has(&w, "p1"), head);
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), made, "{said}");
    assert_eq!(out(&piece, &["log", "-1", "--format=%s"]), "fix.txt");
    assert_eq!(out(&piece, &["branch", "--show-current"]), "p1");
    assert_eq!(out(&piece, &["status", "--porcelain"]), "?? wip.txt");
}

#[test]
fn a_push_with_nothing_new_puts_the_branch_on_the_commit_the_forge_made() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, tip) = held(&w);
    let made = published(&w, &piece, &tip, &base);

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), made);
    assert_eq!(forge_has(&w, "p1"), made);
}

/// The chat brought `main` in after its push was held (#10439): the merge keeps its two sides,
/// and the commits of `main` are not made again.
#[test]
fn a_merge_made_after_the_held_push_goes_on_top_as_a_merge() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, tip) = held(&w);
    let made = published(&w, &piece, &tip, &base);
    w.they_commit("theirs.txt", "theirs\n");
    let main = out(&w.theirs, &["rev-parse", "HEAD"]);
    git(&piece, &["fetch", "-q", "origin", "main"]);
    git(&piece, &["merge", "-q", "--no-edit", "origin/main"]);

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["log", "-1", "--format=%P"]),
        format!("{made} {main}")
    );
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

/// `purlis worktree update` first, as the chat is told to after a refusal: the base comes in on
/// top of the forge's commit, and a plain push follows.
#[test]
fn an_update_after_a_held_push_was_approved_starts_from_the_commit_the_forge_made() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, tip) = held(&w);
    let made = published(&w, &piece, &tip, &base);
    w.they_commit("theirs.txt", "theirs\n");

    let (code, said) = update(&w, "p1", &start(None), &for_a_chat());
    assert_eq!(code, 0, "{said}");
    assert!(is_ancestor(&piece, &made, "HEAD"), "{said}");
    assert!(!is_ancestor(&piece, &tip, "HEAD"), "{said}");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert!(is_ancestor(&w.forge, &made, "refs/heads/p1"));
}

/// Of two pushes held one after the other, the person approved the first.
#[test]
fn an_earlier_held_push_is_followed_when_it_is_the_one_approved() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, first) = held(&w);
    commit_in(&piece, "more.txt", "more\n");
    refuses_saying(&w, &held_words());
    assert_eq!(push(&w, "p1").0, 1);
    takes_pushes(&w);
    let made = published(&w, &piece, &first, &base);

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), made);
}

/// #8356: a folder never lands on commits someone else pushed under its name. One with the very
/// files of the chat's own commit is no different where no push of that commit was held.
#[test]
fn a_commit_with_the_same_files_is_not_followed_where_no_push_was_held() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    let base = forge_has(&w, "p1");
    commit_in(&piece, "ci.yml", "on: push\n");
    let tip = out(&piece, &["rev-parse", "HEAD"]);
    // Refused, but not held.
    refuses_saying(&w, "purlis: a chat pushes only a branch it made");
    assert_eq!(push(&w, "p1").0, 1);
    takes_pushes(&w);
    let made = published(&w, &piece, &tip, &base);

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 1, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), tip);
    assert_eq!(forge_has(&w, "p1"), made);
}

#[test]
fn a_forge_commit_with_other_files_or_on_other_work_is_not_followed() {
    purlis_core::unsteered!();
    let w = world();
    let (piece, base, tip) = held(&w);
    // Someone else's commit, with other files.
    let other = published(&w, &piece, &base, &base);
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), tip);
    assert_eq!(forge_has(&w, "p1"), other);

    // The held tip's files, on a commit the chat never had.
    let made = published(&w, &piece, &tip, &other);
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), tip);
    assert_eq!(forge_has(&w, "p1"), made);
}

/// A held push nobody was asked about will not happen, so it is not one the person approved.
#[test]
fn only_a_push_that_waits_on_the_person_is_told_as_held() {
    let push = the_push();
    let queued = held_said::not_asked(&push, &Refused::Unattended { queued: true });
    let refused = held_said::not_asked(&push, &Refused::Forge("the forge is away".to_owned()));
    assert!(queued.contains(NOBODY_HERE), "{queued}");
    assert!(refused.contains("Nobody was asked"), "{refused}");

    assert!(held_said::is_a_held_push(&held_words()));
    assert!(held_said::is_a_held_push(&queued));
    assert!(!held_said::is_a_held_push(&refused));
}

/// The chat updates while its push waits: the held tip stays in the branch, so the commit the
/// forge makes of it is still followed.
#[test]
fn an_update_before_the_held_push_is_approved_keeps_the_held_tip() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    let base = out(&piece, &["rev-parse", "HEAD"]);
    commit_in(&piece, "ci.yml", "on: push\n");
    let tip = out(&piece, &["rev-parse", "HEAD"]);
    refuses_saying(&w, &held_words());
    assert_eq!(push(&w, "p1").0, 1);
    takes_pushes(&w);
    w.they_commit("theirs.txt", "theirs\n");

    let (code, said) = update(&w, "p1", &start(None), &for_a_chat());
    assert_eq!(code, 0, "{said}");
    assert!(is_ancestor(&piece, &tip, "HEAD"), "rebased away: {said}");

    let made = published(&w, &piece, &tip, &base);
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert!(is_ancestor(&w.forge, &made, "refs/heads/p1"));
}

/// The runner could not push, so the person's machine did, with the branch as it last fetched it
/// (#10175), and that push was held: its answer names the commit, which the runner notes.
#[test]
fn a_held_push_the_persons_machine_made_for_the_runner_is_followed_there() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    let base = forge_has(&w, "p1");
    commit_in(&piece, "ci.yml", "on: push\n");
    let tip = out(&piece, &["rev-parse", "HEAD"]);
    git(&w.clone, &["update-ref", "refs/remotes/builds/p1", &tip]);
    // Committed since the machine fetched it.
    commit_in(&piece, "fix.txt", "a review fix\n");
    refuses_saying(&w, &held_words());
    let mut lines = Vec::new();
    let (code, _) = brokered(|| {
        pieceupdate::push_from_a_runner(
            &pieceupdate::FromARunner {
                root: &w.plane,
                ws: WS,
                repo: REPO,
                pool: "builds",
                branch: "p1",
            },
            &Reach::default(),
            &mut |line| lines.push(line),
        )
    });
    assert_eq!(code, 1, "{}", said(&lines));
    takes_pushes(&w);
    let here = pieceupdate::Piece {
        root: &w.plane,
        ws: WS,
        repo: REPO,
        piece: "p1",
    };
    let warned = pieceupdate::note_held_by_the_window(&here, &lines);
    assert!(warned.is_empty(), "{}", said(&warned));
    let made = published(&w, &piece, &tip, &base);

    let (code, said) = push(&w, "p1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), made);
}
