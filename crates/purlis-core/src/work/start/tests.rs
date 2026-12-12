// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};

use super::*;
use crate::change::Record;
use crate::change::push::{BLOCK_BEGIN, BLOCK_END, block_closing, splice};
use crate::forge::backend::AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO;
use crate::forge::transport::{Endpoint, NoAnswer, Reply, Transport};
use crate::forge::writelog::{self, Outcome};
use crate::worktree::name::plain_branch;

fn github_issue(number: u64, title: &str) -> WorkItem {
    let key = TrackerKey::github("github.com", "acme/widget", number).unwrap();
    WorkItem::new(key, ItemKind::Issue, title)
}

fn gitlab_issue(number: u64, title: &str) -> WorkItem {
    let key = TrackerKey::gitlab_issue("gitlab.com", "group/sub/widget", number).unwrap();
    WorkItem::new(key, ItemKind::Issue, title)
}

/// Every name a start makes is ASCII, a plain ref name, and bounded.
fn assert_a_safe_branch(name: &str) {
    assert!(name.is_ascii(), "{name:?} is not ASCII");
    assert!(plain_branch(name), "{name:?} is not a plain branch name");
    assert!(name.len() <= 61, "{name:?} is not bounded");
}

#[test]
fn a_branch_is_the_issues_number_and_its_title_as_a_slug() {
    assert_eq!(
        branch_name(12, "Fix the login page"),
        "12-fix-the-login-page"
    );
}

#[test]
fn a_unicode_title_keeps_its_letters_without_their_accents_and_parts_words_at_other_scripts() {
    let name = branch_name(7, "Café crème: ÜBER naïve 修复 login");
    assert_eq!(name, "7-cafe-creme-uber-naive-login");
    assert_a_safe_branch(&name);
    let name = branch_name(8, "日本語のタイトル");
    assert_eq!(name, "8");
    assert_a_safe_branch(&name);
}

#[test]
fn a_very_long_title_makes_a_bounded_branch() {
    let title = "word ".repeat(200);
    let name = branch_name(123_456, &title);
    assert!(name.starts_with("123456-word-word"), "{name}");
    assert!(!name.ends_with('-'), "{name}");
    assert_a_safe_branch(&name);
}

#[test]
fn a_title_of_only_punctuation_makes_a_branch_of_only_the_number() {
    for title in ["", "???", "--- !!! ...", "/// .. @{}", "🚀🔥"] {
        let name = branch_name(42, title);
        assert_eq!(name, "42", "{title:?}");
        assert_a_safe_branch(&name);
    }
}

#[test]
fn ref_unsafe_characters_never_reach_the_branch() {
    for title in [
        "a..b",
        "x~1^2:y?z*[w]\\v",
        "@{upstream}",
        "ends.lock",
        "-leading dash",
        "spaces\tand\nnewlines",
        "refs/heads/main",
        "HEAD",
        "bidi \u{202e}txt.exe",
        "zero\u{200b}width",
    ] {
        let name = branch_name(5, title);
        assert!(name.starts_with('5'), "{title:?} → {name:?}");
        assert_a_safe_branch(&name);
    }
}

#[test]
fn the_plan_names_the_repo_the_branch_and_the_closing_line_on_github() {
    let start = plan(&github_issue(12, "Fix the login page")).unwrap();
    assert_eq!(start.repo.forge.kind, Kind::GitHub);
    assert_eq!(start.repo.forge.host, "github.com");
    assert_eq!(start.repo.path, "acme/widget");
    assert_eq!(start.branch, "12-fix-the-login-page");
    assert_eq!(start.closing_line(), "Closes #12");
    assert_eq!(
        start.closing(start.branch()),
        Closing {
            repo: start.repo.clone(),
            branch: "12-fix-the-login-page".into(),
            line: "Closes #12".into(),
        }
    );
}

#[test]
fn a_retitled_item_still_closes_on_the_branch_its_start_cut() {
    let cut = plan(&github_issue(12, "Fix the login page")).unwrap();
    let branch = cut.branch().to_string();
    // The issue is retitled after its branch was cut: worked out again, the branch would differ.
    let now = plan(&github_issue(12, "Login page: redirect loop")).unwrap();
    assert_ne!(now.branch(), branch);
    let closing = now.closing(&branch);
    assert_eq!(closing.branch, branch);
    assert_eq!(closing.line, "Closes #12");
    assert!(closing.of(cut.repo(), &branch), "{closing:?}");
    assert!(!closing.of(cut.repo(), now.branch()), "{closing:?}");
}

#[test]
fn on_gitlab_the_closing_line_is_its_default_closing_pattern_for_the_issues_iid() {
    let start = plan(&gitlab_issue(3, "Pipeline red")).unwrap();
    assert_eq!(start.repo.forge.kind, Kind::GitLab);
    assert_eq!(start.repo.path, "group/sub/widget");
    assert_eq!(start.branch, "3-pipeline-red");
    assert_eq!(start.closing_line(), "Closes #3");
}

#[test]
fn on_gitlab_the_bare_iid_reaches_only_a_merge_request_of_the_issues_own_project() {
    // GitLab reads `#3` in a merge request's description against the project the request
    // targets, so the closing is handed only to a request in the issue's own project, where a
    // bare iid names the issue and no project-qualified reference is needed.
    let start = plan(&gitlab_issue(3, "Pipeline red")).unwrap();
    let closing = start.closing(start.branch());
    assert_eq!(closing.line, "Closes #3");
    assert!(closing.of(start.repo(), "3-pipeline-red"), "{closing:?}");
    let elsewhere = |path: &str, host: &str, kind: Kind| Repo {
        forge: Forge {
            kind,
            host: host.into(),
        },
        path: path.into(),
    };
    for other in [
        elsewhere("group/widget", "gitlab.com", Kind::GitLab),
        elsewhere("group/sub/other", "gitlab.com", Kind::GitLab),
        elsewhere("group/sub/widget", "gitlab.example.com", Kind::GitLab),
        elsewhere("group/sub/widget", "gitlab.com", Kind::GitHub),
    ] {
        assert!(!closing.of(&other, "3-pipeline-red"), "{other:?}");
    }
}

#[test]
fn the_link_is_the_chats_line_in_the_work_link_log() {
    let start = plan(&github_issue(12, "x")).unwrap();
    let chat = "01JABCDEFGHJKMNPQRSTVWXYZ0";
    assert_eq!(start.link(chat), Op::link_chat(start.item.clone(), chat));
}

#[test]
fn a_todo_an_epic_and_an_extensions_item_are_not_started() {
    let todo = WorkItem::new(
        TrackerKey::todo("smart-ide", "20261002-081200-port").unwrap(),
        ItemKind::Todo,
        "port",
    );
    let epic = WorkItem::new(
        TrackerKey::gitlab_epic("gitlab.com", "group", 3).unwrap(),
        ItemKind::Epic,
        "epic",
    );
    for item in [todo, epic] {
        assert!(
            matches!(plan(&item), Err(Refused::NotAnIssue(_))),
            "{:?}",
            item.key
        );
    }
}

/// A change with one member, `widget`.
fn record() -> Record {
    let mut record = Record::new("api-2", "bump the api", "t", "2026-10-02T00:00:00+00:00");
    record.members.push(crate::change::Member {
        repo: "widget".into(),
        branch: "12-fix-the-login-page".into(),
        needs: Vec::new(),
    });
    record
}

#[test]
fn the_closing_line_rides_inside_the_block_so_a_re_push_writes_it_once() {
    let start = plan(&github_issue(12, "Fix the login page")).unwrap();
    let line = start.closing_line();
    let block = block_closing(&record(), &|_| None, "github.com", Some(&line));
    let (begin, end) = (
        block.find(BLOCK_BEGIN).unwrap(),
        block.find(BLOCK_END).unwrap(),
    );
    let inside = &block[begin..end];
    assert!(inside.contains("\n\nCloses #12\n"), "{block}");
    let body = format!("Somebody's words.\n\n{block}\n");
    let once = splice(&body, &block).unwrap();
    let twice = splice(&once, &block).unwrap();
    assert_eq!(once, body);
    assert_eq!(twice, body);
    assert_eq!(twice.matches("Closes #12").count(), 1, "{twice}");
}

/// A forge whose repo read answers `visibility`, keeping every request it was sent.
struct Answers {
    visibility: &'static str,
    sent: Mutex<Vec<Call>>,
}

impl Transport for Answers {
    fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.sent.lock().unwrap().push(call.clone());
        let out = format!(r#"{{"visibility":"{}"}}"#, self.visibility);
        Ok(Reply::of(0, out, String::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// [`begin`] for `caller` on a repo of `visibility`: what it answered, what the forge was asked,
/// and what the forge-write log lists.
fn start_as(
    caller: &Caller,
    visibility: &'static str,
) -> (Result<Start, Refused>, Vec<Call>, Vec<writelog::Written>) {
    start_on(
        caller,
        visibility,
        &github_issue(12, "Fix the login page"),
        Kind::GitHub,
        "github.com",
    )
}

/// [`start_as`], on `item` of a repo on `kind`'s forge at `host`.
fn start_on(
    caller: &Caller,
    visibility: &'static str,
    item: &WorkItem,
    kind: Kind,
    host: &str,
) -> (Result<Start, Refused>, Vec<Call>, Vec<writelog::Written>) {
    let store = tempfile::tempdir().unwrap();
    let forge = Arc::new(Answers {
        visibility,
        sent: Mutex::new(Vec::new()),
    });
    let backend = Forge {
        kind,
        host: host.into(),
    }
    .backend_over(forge.clone());
    let begun = writelog::listed_under(store.path(), || begin(caller, item, backend.as_ref()));
    let sent = forge.sent.lock().unwrap().clone();
    (begun, sent, writelog::entries(store.path()))
}

#[test]
fn a_start_a_trigger_asks_for_on_a_public_repo_is_refused_by_the_seam_and_listed() {
    let (begun, sent, listed) = start_as(&Caller::trigger(), "public");
    let refused = begun.expect_err("a triggered start on a public repo is refused");
    assert_eq!(refused.to_string(), AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO);
    let paths: Vec<&str> = sent.iter().map(Call::path).collect();
    assert!(
        sent.iter()
            .all(|c| matches!(c.endpoint, Endpoint::Rest { method: None, .. })),
        "only the repo was read, nothing written: {paths:?}"
    );
    assert_eq!(listed.len(), 1, "{listed:?}");
    let line = &listed[0];
    assert_eq!(line.by, "trigger");
    assert_eq!(line.outcome, Outcome::Refused);
    assert_eq!(line.repo.as_deref(), Some("acme/widget"));
    assert_eq!(line.method, "POST");
    assert_eq!(
        line.why.as_deref(),
        Some(AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO)
    );
}

#[test]
fn a_triggered_start_on_a_private_repo_and_a_persons_on_a_public_one_go_ahead_unlisted() {
    let (begun, _, listed) = start_as(&Caller::trigger(), "private");
    assert_eq!(begun.unwrap().branch, "12-fix-the-login-page");
    assert_eq!(listed, Vec::new());
    let (begun, sent, listed) = start_as(&Caller::window(), "public");
    assert!(begun.is_ok());
    assert!(sent.is_empty(), "a person's start asks the forge nothing");
    assert_eq!(listed, Vec::new());
}

#[test]
fn on_gitlab_a_triggered_start_on_a_public_project_is_refused_as_opening_its_merge_request() {
    let item = gitlab_issue(3, "Pipeline red");
    let (begun, _, listed) = start_on(
        &Caller::trigger(),
        "public",
        &item,
        Kind::GitLab,
        "gitlab.com",
    );
    let refused = begun.expect_err("a triggered start on a public project is refused");
    assert_eq!(refused.to_string(), AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO);
    assert_eq!(listed.len(), 1, "{listed:?}");
    let line = &listed[0];
    assert_eq!(line.host, "gitlab.com");
    assert_eq!(line.repo.as_deref(), Some("group/sub/widget"));
    assert_eq!(line.method, "POST");
    assert_eq!(line.outcome, Outcome::Refused);
    let (begun, _, listed) = start_on(
        &Caller::trigger(),
        "private",
        &item,
        Kind::GitLab,
        "gitlab.com",
    );
    assert_eq!(begun.unwrap().branch, "3-pipeline-red");
    assert_eq!(listed, Vec::new());
}
