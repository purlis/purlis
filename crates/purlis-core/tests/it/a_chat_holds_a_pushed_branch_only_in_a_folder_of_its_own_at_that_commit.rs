// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8356: what the forge route asks before a chat may update a pull request whose head the
//! person pushed for it ([`piececlaim::holds_branch_at`]): the branch is one the chat originated,
//! cut for it by the app after a fetch, checked out in a branch folder of the clone that this
//! chat holds by that claim, at exactly the commit the forge has. Another chat's folder, a folder
//! let go of, a name the chat did not originate, a branch checked out by hand, another branch and
//! another commit are each no.

use crate::support;

use std::path::{Path, PathBuf};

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

fn head_of(dir: &Path) -> String {
    String::from_utf8(support::git(dir, &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// A clone with a branch folder `piece` on branch `revert-8270`, cut by the app for `holder` as
/// a chat's cut is (so its claim says the chat originated the name), and the commit the folder
/// has checked out.
fn held_by(holder: &str) -> (support::Fixture, String) {
    let f = support::plane_with_clone("thing");
    let path = cut_for_a_chat(&f, holder);
    let head = head_of(&path);
    (f, head)
}

fn cut_for_a_chat(f: &support::Fixture, holder: &str) -> PathBuf {
    let code = purlis_core::piececmd::add_for_a_chat(
        &f.plane,
        &f.ws,
        &f.repo,
        "piece",
        Some("revert-8270"),
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &who(holder),
        jiff::Timestamp::now(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "the piece is cut");
    f.workspace().join(".worktrees").join(&f.repo).join("piece")
}

/// A folder cut by plain `worktree::add`, then taken by `holder`'s first write: a claim, but
/// not a name the chat originated.
fn taken_by(holder: &str) -> (support::Fixture, String) {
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
    let head = head_of(&path);
    (f, head)
}

#[test]
fn a_name_the_chat_did_not_originate_is_not_held_even_at_the_forge_s_commit() {
    purlis_core::unsteered!();
    // The folder's branch was cut without the app's fetch and taken by a write since: the
    // name may be another pull request's head, which the chat landed its folder on.
    let (f, head) = taken_by(CHAT);

    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "revert-8270",
        &head
    ));
}

#[test]
fn a_branch_checked_out_by_hand_in_an_originated_folder_is_not_held() {
    purlis_core::unsteered!();
    let (f, _) = held_by(CHAT);
    let folder = f.workspace().join(".worktrees").join(&f.repo).join("piece");
    support::git(&folder, &["checkout", "-q", "-b", "someone-elses"]);
    let head = head_of(&folder);

    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "someone-elses",
        &head
    ));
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

/// #8356: a chat's cut is fetched first, `--base HEAD` too, so a branch name the forge has is
/// refused even where the clone had not seen it: the chat cannot cut another pull request's
/// head under a claim that says it originated the name.
#[test]
fn a_chat_s_cut_from_head_of_a_name_the_forge_has_is_refused_though_the_clone_never_saw_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    let bare = std::fs::canonicalize(forge.path())
        .unwrap()
        .join("forge.git");
    support::git(
        forge.path(),
        &["init", "-q", "--bare", bare.to_str().unwrap()],
    );
    let url = format!("file://{}", bare.display());
    support::git(&f.clone, &["remote", "add", "origin", &url]);
    support::git(
        &f.clone,
        &["push", "-q", "origin", "HEAD:main", "HEAD:theirs-pr"],
    );
    // The clone has not seen the other pull request's branch.
    support::git(
        &f.clone,
        &["update-ref", "-d", "refs/remotes/origin/theirs-pr"],
    );

    let answer = purlis_core::gitbroker::answer(
        &f.plane,
        &purlis_core::gitbroker::Asker {
            chat: 7,
            cwd: Some(f.workspace()),
            persona: Some("builder".to_owned()),
            harnessed: true,
            unsandboxed: false,
            roots_git_held: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: Some(CHAT.to_owned()),
            live: None,
        },
        &purlis_core::hookwire::GitAsk {
            chat: 7,
            workspace: f.ws.clone(),
            alive: false,
            work: purlis_core::hookwire::GitWork::WorktreeCut {
                repo: f.repo.clone(),
                piece: "mine".to_owned(),
                branch: Some("theirs-pr".to_owned()),
                base: Some(purlis_core::piececmd::HEAD.to_owned()),
            },
        },
        &purlis_core::worktree::git::Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::now(),
    );

    let cut = matches!(&answer, purlis_core::hookwire::Answer::Said { code: 0, .. });
    assert!(!cut, "the cut took a name the forge has: {answer:?}");
    assert!(
        !f.workspace()
            .join(".worktrees")
            .join(&f.repo)
            .join("mine")
            .exists(),
        "{answer:?}"
    );
}
