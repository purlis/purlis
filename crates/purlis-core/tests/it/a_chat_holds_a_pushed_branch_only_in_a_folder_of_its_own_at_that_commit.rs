// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8356: what the forge route asks before a chat may update a pull request whose head the
//! person pushed for it ([`piececlaim::holds_branch_at`]): the branch is checked out in a branch
//! folder of the clone that this chat holds by its claim, at exactly the commit the forge has.
//! Another chat's folder, a folder let go of, another branch and another commit are each no.

use crate::support;

use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::{self, Declaration, Who};
use purlis_core::worktree::{self, Located};

const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const OTHER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";

fn who(id: &str) -> Who {
    Who {
        session: Some("7".into()),
        persona: Some("builder".into()),
        chat: Some(id.to_owned()),
        host: "box".into(),
        log: "box".into(),
    }
}

/// A clone with a branch folder `piece` on branch `revert-8270`, which `holder` holds, and the
/// commit the folder has checked out.
fn held_by(holder: &str) -> (support::Fixture, String) {
    let f = support::plane_with_clone("thing");
    let path = worktree::add(&f.plane, &f.ws, &f.repo, "piece", Some("revert-8270"))
        .expect("a piece is cut")
        .path;
    let at = Located {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: "piece".to_owned(),
    };
    let live = [Live {
        id: holder.to_owned(),
        chat: Some(7),
        back: true,
    }];
    piececlaim::take(
        &f.plane,
        &at,
        &who(holder),
        Some(&live),
        Act::Commit,
        jiff::Timestamp::now(),
    )
    .expect("the folder is taken");
    let head = String::from_utf8(support::git(&path, &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_owned();
    (f, head)
}

#[test]
fn the_holder_holds_its_folder_s_branch_at_the_commit_it_has_checked_out() {
    purlis_core::unsteered!();
    let (f, head) = held_by(CHAT);

    assert!(piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "revert-8270",
        &head
    ));
    assert!(piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "revert-8270",
        &head.to_uppercase()
    ));
}

#[test]
fn another_chat_another_branch_or_another_commit_is_not_held() {
    purlis_core::unsteered!();
    let (f, head) = held_by(OTHER);
    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "revert-8270",
        &head
    ));
    assert!(piececlaim::holds_branch_at(
        &f.plane,
        OTHER,
        &f.clone,
        "revert-8270",
        &head
    ));
    assert!(!piececlaim::holds_branch_at(
        &f.plane, OTHER, &f.clone, "piece", &head
    ));
    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        OTHER,
        &f.clone,
        "revert-8270",
        &"0".repeat(40)
    ));
    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        "",
        &f.clone,
        "revert-8270",
        &head
    ));
}

#[test]
fn a_folder_its_holder_declared_done_is_held_no_more() {
    purlis_core::unsteered!();
    let (f, head) = held_by(CHAT);

    pieces::declare(
        &f.plane,
        &f.ws,
        &f.repo,
        "piece",
        Declaration::Done,
        &who(CHAT),
        jiff::Timestamp::now(),
    )
    .expect("declared");

    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "revert-8270",
        &head
    ));
}

#[test]
fn a_path_that_is_not_the_clone_itself_holds_nothing() {
    purlis_core::unsteered!();
    let (f, head) = held_by(CHAT);
    let deep = f.clone.join("sub");
    std::fs::create_dir_all(&deep).unwrap();

    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &deep,
        "revert-8270",
        &head
    ));
}
