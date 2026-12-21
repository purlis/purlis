// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat in a GitLab group project makes a new branch its groups' rules leave open** (#10084),
//! on the fake's GitLab, whose `group/proj` lives in the group `group`. Before a push makes a
//! branch, the forge route asks [`Requests::forge_protects_branch`]: a name no rule of the
//! project's covers was read as unreadable in any group project, so a chat there could make no
//! new branch at all. Now the group's own protected branch rules are read too: a name none of
//! them covers is open, as it is in a user's own project and on GitHub, and a name a group rule
//! covers is protected, though no rule of the project's covers it.
//!
//! The fake is asked in-process, through a transport that sends each call as the native one
//! would ([`http::request_for`]), so nothing binds a socket.
//!
//! [`Requests::forge_protects_branch`]: purlis_core::forge::backend::Requests::forge_protects_branch

use std::io::Read;
use std::sync::Arc;

use fake_forge::FakeForge;
use purlis_core::forge::backend::{BranchRules, Caller};
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeBackend, ForgeError, Kind};
use serde_json::{Value, json};

/// The project the fake's GitLab serves, and its group's API.
const PROJECT: &str = "group/proj";
const GROUP_API: &str = "https://gitlab.com/api/v4/groups/7";

/// The fake, asked in-process, its headers (GitLab's `x-next-page`) kept.
struct OverTheFake(Arc<FakeForge>);

impl OverTheFake {
    fn ask(
        &self,
        method: &str,
        url: &str,
        body: Option<&Value>,
    ) -> (u16, String, Vec<(String, String)>) {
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
        (answer.status, out, answer.headers)
    }
}

impl Transport for OverTheFake {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (method, url, body) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let (status, out, headers) = self.ask(method.as_str(), &url, body.as_ref());
        Ok(http::reply_of_for_a_test(call, status, out, headers))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// The fake's GitLab, and a backend that asks it.
fn gitlab() -> (tempfile::TempDir, Arc<OverTheFake>, Box<dyn ForgeBackend>) {
    let dir = tempfile::tempdir().unwrap();
    let over = Arc::new(OverTheFake(FakeForge::new(dir.path())));
    let backend = Forge {
        kind: Kind::GitLab,
        host: "gitlab.com".into(),
    }
    .backend_over(over.clone());
    (dir, over, backend)
}

fn protects(backend: &dyn ForgeBackend, branch: &str) -> Result<BranchRules, ForgeError> {
    backend.forge_protects_branch(&Caller::command(), PROJECT, branch)
}

#[test]
fn a_new_branch_no_rule_of_the_project_or_its_group_covers_is_open() {
    purlis_core::unsteered!();
    let (_dir, _over, backend) = gitlab();
    assert_eq!(protects(backend.as_ref(), "task/x"), Ok(BranchRules::Open));
}

#[test]
fn a_new_branch_a_group_rule_covers_is_protected() {
    purlis_core::unsteered!();
    let (_dir, over, backend) = gitlab();
    let (status, out, _) = over.ask(
        "POST",
        &format!("{GROUP_API}/protected_branches"),
        Some(&json!({"name": "task/*", "push_access_level": 30, "merge_access_level": 30})),
    );
    assert_eq!(status, 201, "{out}");
    assert_eq!(
        protects(backend.as_ref(), "task/x"),
        Ok(BranchRules::Protected)
    );
    assert_eq!(protects(backend.as_ref(), "other/x"), Ok(BranchRules::Open));
}

#[test]
fn the_projects_own_rule_still_protects_its_branch() {
    purlis_core::unsteered!();
    let (_dir, _over, backend) = gitlab();
    assert_eq!(
        protects(backend.as_ref(), "main"),
        Ok(BranchRules::Protected)
    );
}
