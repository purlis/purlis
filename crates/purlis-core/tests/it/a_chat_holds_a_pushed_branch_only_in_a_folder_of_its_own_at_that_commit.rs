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
        title: None,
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

/// A bare repository standing in for a forge, by `file://` address, added to `f`'s clone as
/// remote `name` with the clone's `main` pushed to it, and the address.
fn forge_remote(f: &support::Fixture, dir: &Path, name: &str) -> String {
    let bare = std::fs::canonicalize(dir)
        .unwrap()
        .join(format!("{name}.git"));
    support::git(dir, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    let url = format!("file://{}", bare.display());
    support::git(&f.clone, &["remote", "add", name, &url]);
    support::git(&f.clone, &["push", "-q", name, "HEAD:main"]);
    url
}

/// The app's cut of branch `branch` from `base` for this chat, as the broker answers it.
fn brokered_cut(f: &support::Fixture, branch: &str, base: &str) -> purlis_core::hookwire::Answer {
    purlis_core::gitbroker::answer(
        &f.plane,
        &purlis_core::gitbroker::Asker {
            chat: 7,
            cwd: Some(f.workspace()),
            persona: Some("builder".to_owned()),
            harnessed: true,
            unsandboxed: false,
            open: purlis_core::gitbroker::Open::FromAsker,
            roots_git_held: false,
            policy: None,
            decided_as: purlis_core::policy::decide::ChatFacts {
                workspace: None,
                persona: None,
                sandboxed: false,
                level: None,
                attended: true,
                harness_mode: None,
            },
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
                branch: Some(branch.to_owned()),
                base: Some(base.to_owned()),
            },
        },
        &purlis_core::worktree::git::Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::now(),
    )
}

fn cut_folder(f: &support::Fixture) -> PathBuf {
    f.workspace().join(".worktrees").join(&f.repo).join("mine")
}

fn was_cut(answer: &purlis_core::hookwire::Answer) -> bool {
    matches!(answer, purlis_core::hookwire::Answer::Said { code: 0, .. })
}

/// #8356: a chat's cut is fetched first, `--base HEAD` too, so a branch name the forge has is
/// refused even where the clone had not seen it: the chat cannot cut another pull request's
/// head under a claim that says it originated the name.
#[test]
fn a_chat_s_cut_from_head_of_a_name_the_forge_has_is_refused_though_the_clone_never_saw_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    forge_remote(&f, forge.path(), "origin");
    support::git(&f.clone, &["push", "-q", "origin", "HEAD:theirs-pr"]);
    // The clone has not seen the other pull request's branch.
    support::git(
        &f.clone,
        &["update-ref", "-d", "refs/remotes/origin/theirs-pr"],
    );

    let answer = brokered_cut(&f, "theirs-pr", purlis_core::piececmd::HEAD);

    assert!(
        !was_cut(&answer),
        "the cut took a name the forge has: {answer:?}"
    );
    assert!(!cut_folder(&f).exists(), "{answer:?}");
}

/// #8356: with a fork and its upstream, a cut from a branch that follows `upstream` still
/// fetches `origin`: a name only `origin` has is another pull request's head, and is refused.
#[test]
fn a_chat_s_cut_from_a_branch_of_a_second_remote_sees_a_name_only_origin_has() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    forge_remote(&f, forge.path(), "origin");
    forge_remote(&f, forge.path(), "upstream");
    support::git(&f.clone, &["fetch", "-q", "upstream"]);
    support::git(
        &f.clone,
        &["branch", "-q", "--set-upstream-to", "upstream/main"],
    );
    support::git(&f.clone, &["push", "-q", "origin", "HEAD:theirs-pr"]);
    support::git(
        &f.clone,
        &["update-ref", "-d", "refs/remotes/origin/theirs-pr"],
    );

    let answer = brokered_cut(&f, "theirs-pr", "main");

    assert!(
        !was_cut(&answer),
        "the cut took a name only origin has: {answer:?}"
    );
    assert!(!cut_folder(&f).exists(), "{answer:?}");
}

/// #8356: a cut whose fetch of some remote failed is still made where the cut never needed
/// that fetch, but nothing proved its name free there, so the chat does not hold it as one it
/// originated.
#[test]
fn a_chat_s_cut_with_a_remote_it_could_not_fetch_is_cut_but_not_originated() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    forge_remote(&f, forge.path(), "origin");
    forge_remote(&f, forge.path(), "upstream");
    support::git(&f.clone, &["fetch", "-q", "upstream"]);
    support::git(
        &f.clone,
        &["branch", "-q", "--set-upstream-to", "upstream/main"],
    );
    let gone = forge.path().join("gone.git");
    support::git(
        &f.clone,
        &[
            "remote",
            "set-url",
            "origin",
            &format!("file://{}", gone.display()),
        ],
    );

    let answer = brokered_cut(&f, "fresh-name", "main");

    assert!(was_cut(&answer), "{answer:?}");
    let head = head_of(&cut_folder(&f));
    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "fresh-name",
        &head
    ));
}

/// #8356: a cut from `HEAD` used to need no network; offline it is still made, and is not
/// originated, since no fetch proved its name free.
#[test]
fn an_offline_cut_from_head_is_made_and_is_not_originated() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    let gone = forge.path().join("gone.git");
    support::git(
        &f.clone,
        &[
            "remote",
            "add",
            "origin",
            &format!("file://{}", gone.display()),
        ],
    );

    let answer = brokered_cut(&f, "fresh-name", purlis_core::piececmd::HEAD);

    assert!(was_cut(&answer), "{answer:?}");
    let head = head_of(&cut_folder(&f));
    assert!(!piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "fresh-name",
        &head
    ));
}

/// #8356: a cut whose every remote was fetched, and none had the name, is the chat's own.
#[test]
fn a_cut_after_every_remote_was_fetched_is_originated() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let forge = tempfile::tempdir().unwrap();
    forge_remote(&f, forge.path(), "origin");
    forge_remote(&f, forge.path(), "upstream");

    let answer = brokered_cut(&f, "fresh-name", purlis_core::piececmd::HEAD);

    assert!(was_cut(&answer), "{answer:?}");
    let head = head_of(&cut_folder(&f));
    assert!(piececlaim::holds_branch_at(
        &f.plane,
        CHAT,
        &f.clone,
        "fresh-name",
        &head
    ));
}
