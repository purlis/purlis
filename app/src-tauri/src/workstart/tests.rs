// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_core::forge::backend::{About, Issues, PushProtection, Visibility};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::work::State;
use purlis_core::work::cache::Cached;
use purlis_core::work::log::{Op, append};

use super::*;
use crate::workmodel::{ChatLive, OpenChat};

const DEVICE: &str = "01K6H0Z8Y3V1N3G4QK0A9T5B7C";
/// A chat linked to `acme/api#12`.
const LINKED: &str = "01K6H10000AAAAAAAAAAAAAAAA";
/// A chat linked to nothing.
const UNLINKED: &str = "01K6H10000BBBBBBBBBBBBBBBB";

fn key(text: &str) -> TrackerKey {
    TrackerKey::parse(text).unwrap()
}

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

/// A project with workspace `alpha`, a clone of `acme/api` on GitHub in it (named by its
/// `origin`, as the Work model names it), and an item cache holding the repo's issue `#12`.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cache: ItemCache,
}

fn git(dir: &Path, args: &[&str]) {
    let mut git = std::process::Command::new("git");
    git.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1");
    let done = purlis_core::forklock::output(&mut git).expect("git runs");
    assert!(done.status.success(), "git {args:?}: {done:?}");
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let root = base.join("project");
    let clone = root.join("workspaces/alpha/api");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "--quiet", "--initial-branch=main"]);
    git(
        &clone,
        &["remote", "add", "origin", "https://github.com/acme/api.git"],
    );
    let cache = ItemCache::at(base.join("item-cache"));
    cache
        .set_about(
            &api(),
            &About {
                visibility: Visibility::Private,
                issues: Issues::Open,
                push_protection: PushProtection::Unknown,
                can_push: Some(true),
                can_triage: Some(true),
                uploads_need_sign_in: None,
            },
        )
        .unwrap();
    cache
        .upsert(
            &api(),
            &[Cached {
                key: key("github:github.com/acme/api#12"),
                title: "Fix the login page".to_owned(),
                state: State::Open,
                labels: Vec::new(),
                milestone: None,
                assignees: Vec::new(),
                updated_at: "2026-12-01T10:00:00Z".parse().unwrap(),
                url: "https://github.com/acme/api/issues/12".to_owned(),
            }],
            None,
        )
        .unwrap();
    Fixture {
        _dir: dir,
        root,
        cache,
    }
}

/// A forge no call reaches: a start the window asks for asks the forge nothing, and a call
/// would fail the test.
struct AsksNothing;

impl Transport for AsksNothing {
    fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        panic!("a start the window asked for asked the forge {call:?}")
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        panic!("a start the window asked for asked the forge for its sign-in")
    }
}

fn backend(repo: &Repo) -> Box<dyn ForgeBackend> {
    repo.forge.backend_over(std::sync::Arc::new(AsksNothing))
}

fn planned_for(f: &Fixture, item: &str) -> Result<Planned, String> {
    planned(
        &f.root,
        "alpha",
        item,
        Some(&f.cache),
        &Caller::window(),
        &backend,
    )
}

#[test]
fn a_start_on_an_issue_is_cut_in_the_workspaces_clone_of_its_repo_on_a_branch_named_after_it() {
    let f = fixture();
    let planned = planned_for(&f, "github:github.com/acme/api#12").unwrap();
    assert_eq!(planned.start.branch(), "12-fix-the-login-page");
    assert_eq!(planned.clone, f.root.join("workspaces/alpha/api"));
    assert_eq!(planned.start.closing_line(), "Closes #12");
    assert_eq!(planned.start.item(), &key("github:github.com/acme/api#12"));
}

#[test]
fn an_item_of_a_repo_the_workspace_has_no_clone_of_is_refused_before_anything_is_cut() {
    let f = fixture();
    let refused = planned_for(&f, "github:github.com/acme/web#3").unwrap_err();
    assert!(refused.contains("has no clone of"), "{refused}");
}

#[test]
fn an_item_the_cache_does_not_hold_is_refused_and_told_to_wait_for_the_read() {
    let f = fixture();
    let refused = planned_for(&f, "github:github.com/acme/api#99").unwrap_err();
    assert!(
        refused.contains("not in this machine's item cache"),
        "{refused}"
    );
    let refused = planned(
        &f.root,
        "alpha",
        "github:github.com/acme/api#12",
        None,
        &Caller::window(),
        &backend,
    )
    .unwrap_err();
    assert!(
        refused.contains("not in this machine's item cache"),
        "{refused}"
    );
}

#[test]
fn a_todo_is_refused_as_no_forges_item() {
    let f = fixture();
    let refused = planned_for(&f, "todo:alpha/20261202-090000-name-the-tabs").unwrap_err();
    assert!(
        refused.contains("not an item on GitHub or GitLab"),
        "{refused}"
    );
}

/// A chat working in `folder`, on `branch`.
fn chat(id: &str, folder: &Path, branch: Option<&str>) -> OpenChat {
    OpenChat {
        session: 1,
        id: id.to_owned(),
        name: "a chat".to_owned(),
        branch: branch.map(str::to_owned),
        folder: Some(folder.to_path_buf()),
        live: ChatLive::default(),
    }
}

/// `f`'s link of chat [`LINKED`] to `acme/api#12`, as the work link log folds it.
fn linked(f: &Fixture) -> purlis_core::work::log::Fold {
    append(
        &f.root,
        "alpha",
        DEVICE,
        "2026-12-02T09:00:00Z".parse().unwrap(),
        &Op::link_chat(key("github:github.com/acme/api#12"), LINKED),
    )
    .unwrap();
    purlis_core::work::log::fold(&f.root)
}

#[test]
fn the_push_closes_the_issue_a_chat_is_linked_to_from_the_branch_its_folder_is_on() {
    let f = fixture();
    let api = f.root.join("workspaces/alpha/api");
    let closings = closings(
        &f.root,
        &linked(&f),
        &[
            // Retitled since: the closing names the folder's branch, not one worked out again.
            chat(LINKED, &api, Some("12-fix-the-login")),
            chat(UNLINKED, &api, Some("other-work")),
        ],
        &backend,
    );
    assert_eq!(closings.len(), 1, "{closings:?}");
    assert_eq!(closings[0].branch, "12-fix-the-login");
    assert_eq!(closings[0].line, "Closes #12");
    assert_eq!(closings[0].repo.path, "acme/api");
}

#[test]
fn a_linked_chat_on_no_branch_closes_nothing() {
    let f = fixture();
    let api = f.root.join("workspaces/alpha/api");
    assert!(closings(&f.root, &linked(&f), &[chat(LINKED, &api, None)], &backend).is_empty());
}

#[test]
fn a_chat_linked_by_hand_to_an_issue_of_another_repo_closes_nothing_from_its_own() {
    // Linked to acme/api#12, it works in a clone of acme/web: its request is no place to close
    // the issue, however its branch is named.
    let f = fixture();
    let web = f.root.join("workspaces/alpha/web");
    std::fs::create_dir_all(&web).unwrap();
    git(&web, &["init", "--quiet", "--initial-branch=main"]);
    git(
        &web,
        &["remote", "add", "origin", "https://github.com/acme/web.git"],
    );
    let closings = closings(
        &f.root,
        &linked(&f),
        &[chat(LINKED, &web, Some("12-fix-the-login-page"))],
        &backend,
    );
    assert!(closings.is_empty(), "{closings:?}");
}
