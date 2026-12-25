// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's "not there" is the status its refusal ends with** (#10393): a failure whose
//! message quotes a `404` or a `403` is a failure, over either transport, and so is `gh`'s bare
//! `HTTP 404`, which names no message of GitHub's.

use std::sync::Arc;

use serde_json::{Value, json};

use super::GitHub;
use crate::forge::backend::{
    Asker, BranchRules, Caller, Fixed, ForkPlace, MadeRepo, Making, Owner, Repos, Requests,
};
use crate::forge::transport::{Call, Endpoint, Method, NoAnswer, Reply, Transport};
use crate::forge::{Forge, ForgeError, ForgeRef, Kind};

/// A host that answers each call by its method and REST path; GraphQL is `graphql`.
struct Host<F>(F);

impl<F: Fn(Option<Method>, &str) -> Reply + Send + Sync> Transport for Host<F> {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        Ok(match &call.endpoint {
            Endpoint::Rest { method, path } => (self.0)(*method, path),
            Endpoint::Graphql => (self.0)(None, "graphql"),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn github(answer: impl Fn(Option<Method>, &str) -> Reply + Send + Sync + 'static) -> GitHub {
    GitHub(Asker {
        forge: Forge::default_of(Kind::GitHub),
        transports: Arc::new(Fixed(Arc::new(Host(answer)))),
    })
}

fn ok(body: &Value) -> Reply {
    Reply::of(0, body.to_string(), String::new())
}

fn refused(status: Option<u16>, out: &str, err: &str) -> Reply {
    Reply {
        status,
        ..Reply::of(1, out.to_owned(), err.to_owned())
    }
}

/// GitHub's own refusal, as `gh` says it and as purlis's own transport does.
fn said(status: u16, message: &str) -> [Reply; 2] {
    let body = json!({"message": message, "status": status.to_string()}).to_string();
    [
        refused(None, &body, &format!("gh: {message} (HTTP {status})\n")),
        refused(Some(status), &body, &format!("{message} (HTTP {status})")),
    ]
}

/// Failures that are no `status` of GitHub's, though each says one: a 502 whose message quotes
/// it, in each stream and over each transport, and `gh`'s bare line.
fn quoting(status: u16, message: &str) -> Vec<Reply> {
    let quote = format!("upstream said {message} (HTTP {status})");
    let body = json!({"message": message, "status": status.to_string()}).to_string();
    vec![
        refused(None, "", &format!("gh: {quote} (HTTP 502)\n")),
        refused(None, &body, &format!("gh: {quote} (HTTP 502)\n")),
        refused(None, &quote, "gh: HTTP 502\n"),
        refused(None, "", &format!("gh: {quote}\ngh: HTTP 502\n")),
        refused(None, "", &format!("gh: HTTP {status}\n")),
        refused(Some(502), &body, &format!("{quote} (HTTP 502)")),
    ]
}

/// Every reply of `replies` that `read` does not answer with an error.
fn not_errors<T: std::fmt::Debug>(
    replies: Vec<Reply>,
    read: impl Fn(Reply) -> Result<T, ForgeError>,
) -> Vec<String> {
    replies
        .into_iter()
        .filter_map(|reply| {
            let got = read(reply.clone());
            got.is_ok().then(|| format!("{reply:?}: {got:?}"))
        })
        .collect()
}

/// Takes back repo 3, whose `GET` and `DELETE` are answered with these.
fn deleted(get: Reply, delete: Reply) -> Result<(), ForgeError> {
    let made = MadeRepo::answered(
        ForgeRef("3".to_owned()),
        "acme/api".to_owned(),
        String::new(),
        "https://github.com/acme/api.git".to_owned(),
    );
    github(move |method, _| match method {
        Some(Method::Delete) => delete.clone(),
        _ => get.clone(),
    })
    .delete_created_repo(&Caller::command(), &made)
}

#[test]
fn a_made_repo_is_gone_only_by_github_s_own_404() {
    let there = || ok(&json!({"id": 3}));
    for gone in said(404, "Not Found") {
        assert_eq!(deleted(gone.clone(), there()), Ok(()), "{gone:?}");
        assert_eq!(deleted(there(), gone.clone()), Ok(()), "{gone:?}");
    }
    let mut wrong = not_errors(quoting(404, "Not Found"), |reply| deleted(reply, there()));
    wrong.extend(not_errors(quoting(404, "Not Found"), |reply| {
        deleted(there(), reply)
    }));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Where the fork of `acme/api` goes for `me`, who has none, when `me/api` is answered with this.
fn fork_place(at: Reply) -> Result<ForkPlace, ForgeError> {
    github(move |_, path| match path {
        "user" => ok(&json!({"login": "me"})),
        "repos/acme/api" => ok(&json!({"name": "api", "private": false, "visibility": "public"})),
        "graphql" => ok(&json!({"data": {"repository": {"forks": {"nodes": []}}}})),
        "repos/me/api" => at.clone(),
        _ => panic!("no read of {path}"),
    })
    .fork_for(&Caller::command(), "acme/api")
}

#[test]
fn a_fork_s_place_is_free_only_by_github_s_own_404() {
    for free in said(404, "Not Found") {
        let got = fork_place(free);
        assert!(matches!(got, Ok(ForkPlace::ToMake { .. })), "{got:?}");
    }
    let wrong = not_errors(quoting(404, "Not Found"), fork_place);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The repos of `solo`, a personal account with none, when its organisation probe is answered
/// with this.
fn owned(probe: Reply) -> Result<usize, ForgeError> {
    github(move |_, path| {
        if path.starts_with("orgs/solo/") {
            probe.clone()
        } else {
            ok(&json!([]))
        }
    })
    .owned(&Caller::command(), &Owner::new("solo"))
    .map(|repos| repos.len())
}

#[test]
fn an_owner_is_no_organisation_only_by_github_s_own_404() {
    for no_org in said(404, "Not Found") {
        assert_eq!(owned(no_org), Ok(0));
    }
    let wrong = not_errors(quoting(404, "Not Found"), owned);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The rules of an unprotected `main` with no ruleset, when its classic protection is answered
/// with this.
fn rules(protection: Reply) -> Result<BranchRules, ForgeError> {
    github(move |_, path| {
        if path.contains("/rules/branches/") {
            ok(&json!([]))
        } else if path.ends_with("/protection") {
            protection.clone()
        } else {
            ok(&json!({"protected": false}))
        }
    })
    .forge_protects_branch(&Caller::command(), "acme/api", "main")
}

#[test]
fn a_branch_has_no_classic_protection_only_by_github_s_own_refusal() {
    for (status, message) in [
        (404, "Branch not protected"),
        (404, "Branch not found"),
        (404, "Not Found"),
        (403, "Resource not accessible by integration"),
    ] {
        for reply in said(status, message) {
            assert_eq!(rules(reply.clone()), Ok(BranchRules::Open), "{reply:?}");
        }
    }
    let mut wrong = Vec::new();
    for (status, message) in [
        (404, "Branch not protected"),
        (404, "Branch not found"),
        (404, "Not Found"),
        (403, "Resource not accessible by integration"),
    ] {
        wrong.extend(not_errors(quoting(status, message), rules));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
