// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Starting work on an issue** (W14, #739), on the fake forge: from an issue of `acme/app` to
//! its branch pushed and its pull request opened, the request's description carrying
//! `Closes #n` once, however many times it is pushed. A trigger's start on the fake's repo, which
//! is public, is refused by the forge seam's check and listed in the forge-write log.
//!
//! The fake is asked in-process, through a transport that sends each call as the native one
//! would ([`http::request_for`]), so nothing binds a socket. git pushes to the fake's own bare
//! repo, which is what it reads its branches from.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use fake_forge::FakeForge;
use purlis_core::change::push::{push_closing_with, push_with};
use purlis_core::change::{Member, Record, store};
use purlis_core::forge::backend::{AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO, Caller};
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::pr::Repo;
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError, Kind};
use purlis_core::repocmd::Say;
use purlis_core::work::start::{self, Refused};
use purlis_core::work::{Kind as ItemKind, TrackerKey, WorkItem};
use serde_json::{Value, json};

use crate::support::git;

/// The fake, asked in-process.
struct OverTheFake(Arc<FakeForge>);

impl OverTheFake {
    fn ask(&self, method: &str, url: &str, body: Option<&Value>) -> (u16, String) {
        let answer = self
            .0
            .send(UpstreamRequest {
                method: method.to_owned(),
                url: url.to_owned(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: body.map(Value::to_string).unwrap_or_default().into_bytes(),
            })
            .expect("the fake answers");
        let mut out = String::new();
        let mut read = answer.body;
        read.read_to_string(&mut out).unwrap();
        (answer.status, out)
    }
}

impl Transport for OverTheFake {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (method, url, body) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let (status, out) = self.ask(method.as_str(), &url, body.as_ref());
        Ok(http::reply_of_for_a_test(call, status, out, Vec::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn text(dir: &Path, args: &[&str]) -> String {
    String::from_utf8(git(dir, args).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// The issue the fake opens for `title`, as the item cache would hold it.
fn issue(fake: &OverTheFake, title: &str) -> WorkItem {
    let (status, out) = fake.ask(
        "POST",
        "https://api.github.com/repos/acme/app/issues",
        Some(&json!({"title": title})),
    );
    assert_eq!(status, 201, "{out}");
    let number = serde_json::from_str::<Value>(&out).unwrap()["number"]
        .as_u64()
        .unwrap();
    let key = TrackerKey::github("github.com", "acme/app", number).unwrap();
    WorkItem::new(key, ItemKind::Issue, title)
}

/// A plane with workspace `alpha` holding a clone `app` of the fake, on `branch` one commit ahead
/// of `main`, and a change `w14` whose one member is that branch.
fn plane_on_branch(top: &Path, bare: &Path, branch: &str) -> std::path::PathBuf {
    let plane = top.join("plane");
    std::fs::create_dir_all(plane.join("workspaces/alpha")).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let clone = plane.join("workspaces/alpha/app");
    git(
        top,
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &clone.display().to_string(),
        ],
    );
    git(
        &clone,
        &["remote", "set-url", "origin", "git@github.com:acme/app.git"],
    );
    git(&clone, &["config", "user.name", "Fixture"]);
    git(&clone, &["config", "user.email", "fixture@example.invalid"]);
    git(&clone, &["switch", "-q", "-c", branch]);
    std::fs::write(clone.join("login.rs"), "pub fn login() {}\n").unwrap();
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "fix the login page"]);
    let mut record = Record::new(
        "w14",
        "fix the login page",
        "t",
        "2026-12-10T00:00:00+00:00",
    );
    record.members.push(Member {
        repo: "app".into(),
        branch: branch.into(),
        needs: Vec::new(),
    });
    store::write(&plane, "alpha", &record).unwrap();
    plane
}

#[test]
fn starting_work_on_an_issue_pushes_its_branch_and_its_request_says_closes_once() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let fake = FakeForge::new(&top);
    let over = Arc::new(OverTheFake(fake.clone()));
    let item = issue(&over, "Fix the login page: crème brûlée");
    let number = item.key.locator().rsplit_once('#').unwrap().1.to_owned();

    let github = Forge {
        kind: Kind::GitHub,
        host: "github.com".into(),
    };
    let start = start::begin(
        &Caller::window(),
        &item,
        github.backend_over(over.clone()).as_ref(),
    )
    .expect("a person's start goes ahead");
    assert_eq!(
        start.branch(),
        format!("{number}-fix-the-login-page-creme-brulee")
    );

    let plane = plane_on_branch(&top, fake.bare(), start.branch());
    let bare = format!("file://{}", fake.bare().display());
    let backend_of = |repo: &Repo| repo.forge.backend_over(over.clone());
    let push = || {
        let mut said = String::new();
        let code = push_closing_with(
            &plane,
            "alpha",
            "w14",
            &[start.closing(start.branch())],
            &backend_of,
            &|_: &str| bare.clone(),
            &mut |line: Say| {
                said.push_str(&line.to_string());
                said.push('\n');
            },
        );
        (code, said)
    };

    let (code, said) = push();
    assert_eq!(code, 0, "{said}");
    let head = text(
        &plane.join("workspaces/alpha/app"),
        &["rev-parse", start.branch()],
    );
    assert_eq!(fake.tip(start.branch()), Some(head), "the branch is pushed");

    let request = || {
        let (status, out) = over.ask(
            "GET",
            &format!(
                "https://api.github.com/repos/acme/app/pulls?state=all&head=acme:{}",
                start.branch()
            ),
            None,
        );
        assert_eq!(status, 200, "{out}");
        let listed: Value = serde_json::from_str(&out).unwrap();
        let pulls = listed.as_array().unwrap().clone();
        assert_eq!(pulls.len(), 1, "one request from the branch: {out}");
        pulls[0]["body"].as_str().unwrap_or_default().to_owned()
    };
    let closes = format!("Closes #{number}");
    let body = request();
    assert_eq!(body.matches(&closes).count(), 1, "{body}");

    let (code, said) = push();
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already current in 1"), "{said}");
    let body = request();
    assert_eq!(
        body.matches(&closes).count(),
        1,
        "a re-push writes no second: {body}"
    );

    // A plain `purlis change push`, handed no closing, keeps the line.
    let mut said = String::new();
    let code = push_with(
        &plane,
        "alpha",
        "w14",
        &backend_of,
        &|_: &str| bare.clone(),
        &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        },
    );
    assert_eq!(code, 0, "{said}");
    let body = request();
    assert_eq!(
        body.matches(&closes).count(),
        1,
        "a plain push keeps it: {body}"
    );
    assert!(fake.unknown().is_empty(), "{:?}", fake.unknown());
}

#[test]
fn a_start_a_trigger_asks_for_on_the_fakes_public_repo_is_refused_before_anything_is_made() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let fake = FakeForge::new(&top);
    let over = Arc::new(OverTheFake(fake.clone()));
    let item = issue(&over, "Fix the login page");
    let before = fake.seen().len();
    let github = Forge {
        kind: Kind::GitHub,
        host: "github.com".into(),
    };
    let refused = start::begin(
        &Caller::trigger(),
        &item,
        github.backend_over(over).as_ref(),
    )
    .expect_err("a trigger's start on a public repo is refused");
    assert!(
        matches!(&refused, Refused::Forge(e) if e.to_string() == AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO),
        "{refused}"
    );
    let asked: Vec<String> = fake.seen()[before..]
        .iter()
        .map(|r| format!("{} {}", r.method, r.url))
        .collect();
    assert_eq!(
        asked,
        ["GET https://api.github.com/repos/acme/app"],
        "only the repo's visibility was read"
    );
}
