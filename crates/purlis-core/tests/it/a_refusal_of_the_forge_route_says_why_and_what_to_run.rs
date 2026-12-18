// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A refusal of the forge route names its real cause, and what to run instead** (#9393, #8662,
//! #7689 item 1). A chat was told `NoCredential` with nothing after it, a search joined with `OR`
//! was refused as another repo's, a label with a colon was refused under the same name, and
//! `gh issue create --label` was answered with no command to run.

use purlis_core::forge::proxy::{Outcome, Refusal, SearchRef, TokenKind};

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

const SEARCH: &str = "query($q:String!){ search(query:$q, type:ISSUE, first:5){ issueCount } }";

fn scene() -> Scene {
    Scene::with(TokenKind::Oauth, Objects::default())
}

fn search(s: &Scene, q: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(SEARCH, serde_json::json!({ "q": q })),
    )
}

fn rest_search(s: &Scene, q: &str) -> Outcome {
    let q: String = q
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    s.send(
        "GET",
        "api.github.com",
        &format!("/search/issues?q={q}"),
        b"",
    )
}

#[test]
fn a_missing_sign_in_and_a_renewing_one_say_what_to_do() {
    purlis_core::unsteered!();
    let said = Refusal::NoCredential.advice().expect("advice");
    assert!(said.contains("Settings › You › Accounts"), "{said}");
    assert!(said.contains("do not poll"), "{said}");
    let said = Refusal::CredentialRenewing.advice().expect("advice");
    assert!(said.contains("try again"), "{said}");
}

#[test]
fn a_search_of_the_chats_repo_joined_by_an_operator_is_refused_as_that_and_nothing_is_sent() {
    purlis_core::unsteered!();
    let s = scene();
    let cause = Refusal::SearchNotCarried(SearchRef::Operator);
    for q in [
        "repo:acme/app OR is:issue",
        "repo:acme/app or is:issue",
        "repo:acme/app Or is:issue",
        "is:issue OR repo:acme/app",
        "repo:acme/app AND is:issue",
        "repo:acme/app NOT is:closed",
        "repo:acme/app (author:a OR author:b)",
        "repo:acme/app OR is:public",
    ] {
        for out in [search(&s, q), rest_search(&s, q)] {
            assert!(is_refused(&out, cause), "{q}: {out:?}");
        }
    }
    let said = cause.advice().expect("advice");
    assert!(said.contains("one search for each"), "{said}");
    assert!(said.contains("search/issues"), "{said}");
}

#[test]
fn a_search_that_reaches_another_repo_or_owner_is_still_refused_as_that() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "repo:acme/app OR repo:acme/other",
        "repo:acme/app OR org:acme",
        "repo:acme/app OR -user:someone",
        "repo:acme/other OR is:issue",
        "is:issue OR is:pr",
    ] {
        let out = search(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
        let out = rest_search(&s, q);
        assert!(is_refused(&out, Refusal::OtherRepo), "{q}: {out:?}");
    }
}

#[test]
fn a_label_or_a_milestone_with_a_colon_is_searched() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "repo:acme/app label:\"type: bug\" is:pr",
        "repo:acme/app milestone:\"v1: beta\"",
        "repo:acme/app -label:\"area:ui\"",
    ] {
        for out in [search(&s, q), rest_search(&s, q)] {
            assert!(matches!(out, Outcome::Forward(_)), "{q}: {out:?}");
        }
    }
}

#[test]
fn a_quoted_value_that_names_a_scope_is_refused_as_that() {
    purlis_core::unsteered!();
    let s = scene();
    let cause = Refusal::SearchNotCarried(SearchRef::QuotedScope);
    for q in [
        ":\"org:acme\" repo:acme/app",
        "x:\"org:acme\" repo:acme/app",
        "label:\"bug org:acme\" repo:acme/app",
        "label:\"ORG:acme\" repo:acme/app",
        "label:\"x repo:acme/other\" repo:acme/app",
        "label:\"-user:someone\" repo:acme/app",
        "label:\"(owner:acme\" repo:acme/app",
        "label:\"team:a/b\" repo:acme/app",
        "label:\"enterprise:x\" repo:acme/app",
    ] {
        for out in [search(&s, q), rest_search(&s, q)] {
            assert!(!matches!(out, Outcome::Forward(_)), "{q}: {out:?}");
        }
    }
    for q in [
        "x:\"org:acme\" repo:acme/app",
        "label:\"bug org:acme\" repo:acme/app",
        "label:\"ORG:acme\" repo:acme/app",
    ] {
        let out = search(&s, q);
        assert!(is_refused(&out, cause), "{q}: {out:?}");
    }
    assert!(cause.advice().expect("advice").contains("quoted value"));
}

#[test]
fn a_colon_is_read_only_in_a_labels_or_a_milestones_value() {
    purlis_core::unsteered!();
    let s = scene();
    let cause = Refusal::SearchNotCarried(SearchRef::QuotedColon);
    for q in [
        "x:\"a: b\" repo:acme/app",
        "LABEL:\"a: b\" repo:acme/app",
        "--label:\"a: b\" repo:acme/app",
        "author:\"a: b\" repo:acme/app",
        "label:\"тип: баг\" repo:acme/app",
    ] {
        for out in [search(&s, q), rest_search(&s, q)] {
            assert!(is_refused(&out, cause), "{q}: {out:?}");
        }
    }
    assert!(cause.advice().expect("advice").contains("label:"));
    // A name that itself holds a qualifier is refused as reaching past the chat's repo.
    let out = search(&s, "x:org:\"a: b\" repo:acme/app");
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

#[test]
fn an_operator_beside_a_colon_in_a_value_is_refused_as_the_operator() {
    purlis_core::unsteered!();
    let s = scene();
    let cause = Refusal::SearchNotCarried(SearchRef::Operator);
    for q in [
        "repo:acme/app label:\"a OR is:issue\"",
        "repo:acme/app label:\"x: y NOT z\"",
        "repo:acme/app -milestone:\"v1: and v2\"",
        "repo:acme/app label:\"a: || b\"",
    ] {
        for out in [search(&s, q), rest_search(&s, q)] {
            assert!(is_refused(&out, cause), "{q}: {out:?}");
        }
    }
}

#[test]
fn a_query_that_cannot_be_read_is_not_said_to_be_the_operator() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "repo:acme/app OR 'x'",
        "( is:open OR repo:acme/app",
        "repo:acme/app OR is:open )",
    ] {
        let out = search(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
}

#[test]
fn a_colon_beside_a_letter_beyond_ascii_is_not_read() {
    purlis_core::unsteered!();
    let s = scene();
    // A long s folds to `s` in some readings: `uſer:` is not guessed at.
    let out = search(&s, "repo:acme/app label:\"uſer:someone\"");
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_label_by_id_names_the_rest_call_that_takes_names() {
    purlis_core::unsteered!();
    let said = Refusal::LabelById.advice().expect("advice");
    assert!(said.contains("gh api repos/OWNER/REPO/issues "), "{said}");
    assert!(said.contains("repos/OWNER/REPO/issues/N/labels"), "{said}");
    assert!(said.contains("'labels[]=NAME'"), "{said}");
}
