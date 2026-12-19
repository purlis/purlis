// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One login (#7301): a GraphQL document that names several of a chat's repos is sent only when
//! one account serves them all. The accounts are compared by id, never by the token's bytes: a
//! renewal between two lookups gives one account a new token, and two accounts may not be told
//! apart by a token that happens to be equal.

use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
    ForgeProxy, Inbound, Kind, Outcome, RequestHead, TokenKind,
};
use purlis_core::secrets::keyring::Secret;

use crate::support::forge_proxy::{Auth, Objects, graphql, headers};

/// A source whose token and account come from the lookup's number and the repo asked for.
struct Source {
    asked: AtomicUsize,
    token: fn(usize, &str) -> String,
    account: fn(&str) -> Option<String>,
}

impl CredentialSource for Source {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        let n = self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new((self.token)(n, &request.repo)),
            account: (self.account)(&request.repo),
        })
    }
}

const BOTH: &str = r#"{ a: repository(owner: "acme", name: "app") { id }
  b: repository(owner: "acme", name: "lib") { id } }"#;

fn send_both(source: Source) -> Outcome {
    send(source, &graphql(BOTH, serde_json::json!({})))
}

/// A search of both repos, as `gh pr list --search` sends one.
fn search_both(source: Source) -> Outcome {
    let query = "query($q: String!){ search(query: $q, type: ISSUE, first: 30) { issueCount } }";
    send(
        source,
        &graphql(
            query,
            serde_json::json!({"q": "repo:acme/app repo:acme/lib is:pr"}),
        ),
    )
}

fn send(source: Source, body: &[u8]) -> Outcome {
    let proxy = ForgeProxy::new(Box::new(source), Box::new(Objects::default()));
    let chat = ChatId::new("chat");
    let sentinel = proxy.enrol(
        &chat,
        vec![
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main").unwrap(),
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/lib", "main").unwrap(),
        ],
    );
    let head = RequestHead::new("POST", "api.github.com", 443, "/graphql");
    let mut h = headers(Auth::Bearer(sentinel.expose()));
    h.push(("Content-Type".into(), "application/json".into()));
    proxy.handle(
        &chat,
        &Inbound {
            head: &head,
            headers: &h,
            body,
        },
    )
}

#[test]
fn one_account_renewed_between_two_lookups_still_serves_a_document_naming_both_repos() {
    purlis_core::unsteered!();
    let out = send_both(Source {
        asked: AtomicUsize::new(0),
        // Every lookup answers a new token: a renewal landed between them.
        token: |n, _| format!("renewed-token-{n}"),
        account: |_| Some("account-1".to_owned()),
    });
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn two_accounts_holding_equal_token_bytes_do_not_serve_one_document() {
    purlis_core::unsteered!();
    let out = send_both(Source {
        asked: AtomicUsize::new(0),
        token: |_, _| "the-same-bytes".to_owned(),
        account: |repo| Some(format!("account-of-{repo}")),
    });
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_search_of_two_recorded_repos_is_sent_when_one_account_serves_both() {
    purlis_core::unsteered!();
    let out = search_both(Source {
        asked: AtomicUsize::new(0),
        token: |_, _| "one-token".to_owned(),
        account: |_| Some("account-1".to_owned()),
    });
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_search_of_two_recorded_repos_on_two_accounts_is_not_sent() {
    purlis_core::unsteered!();
    let out = search_both(Source {
        asked: AtomicUsize::new(0),
        token: |_, _| "one-token".to_owned(),
        account: |repo| Some(format!("account-of-{repo}")),
    });
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
}

/// How a source answers for one repo, by its name.
type Answers = fn(&str) -> Result<Credential, CredentialError>;

/// A source that answers each repo of a document by its name.
struct ByRepo(Answers);

impl CredentialSource for ByRepo {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        (self.0)(&request.repo)
    }
}

#[test]
fn a_document_naming_a_repo_that_is_never_served_is_refused_as_no_sign_in_though_another_is_renewing()
 {
    purlis_core::unsteered!();
    use purlis_core::forge::proxy::Refusal;
    // Whichever repo the document names first: waiting would not serve the other.
    let sources: [Answers; 2] = [
        |repo| match repo {
            "acme/app" => Err(CredentialError::Unavailable),
            _ => Err(CredentialError::Renewing {
                retry_in: std::time::Duration::from_secs(30),
            }),
        },
        |repo| match repo {
            "acme/app" => Err(CredentialError::Renewing {
                retry_in: std::time::Duration::from_secs(30),
            }),
            _ => Err(CredentialError::Unavailable),
        },
    ];
    for answers in sources {
        let proxy = ForgeProxy::new(Box::new(ByRepo(answers)), Box::new(Objects::default()));
        let chat = ChatId::new("chat");
        let sentinel = proxy.enrol(
            &chat,
            vec![
                AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main").unwrap(),
                AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/lib", "main").unwrap(),
            ],
        );
        let head = RequestHead::new("POST", "api.github.com", 443, "/graphql");
        let mut h = headers(Auth::Bearer(sentinel.expose()));
        h.push(("Content-Type".into(), "application/json".into()));
        let body = graphql(BOTH, serde_json::json!({}));
        let out = proxy.handle(
            &chat,
            &Inbound {
                head: &head,
                headers: &h,
                body: &body,
            },
        );
        assert!(
            matches!(out, Outcome::Refused(Refusal::NoCredential)),
            "{out:?}"
        );
    }
}

/// A source with no sign-in for `acme/app`, saying so by the repo, that serves `acme/lib`.
struct NoneForApp;

impl CredentialSource for NoneForApp {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        match request.repo.as_str() {
            "acme/lib" => Ok(Credential {
                token_kind: TokenKind::Oauth,
                secret: Secret::new("lib-token".to_owned()),
                account: Some("account-1".to_owned()),
            }),
            _ => Err(CredentialError::Unavailable),
        }
    }

    fn none_said(&self, request: &CredentialRequest) -> Option<String> {
        Some(format!("no sign-in serves {}", request.repo))
    }
}

/// #9840: why a request had no sign-in is its own. A document over two repos on one host, the
/// first with no credential and the second with one, is told the first's reason, and requests
/// for each repo are each told theirs, whatever was asked between them.
#[test]
fn why_there_was_no_sign_in_travels_with_the_request_it_belongs_to() {
    purlis_core::unsteered!();
    use purlis_core::forge::proxy::Refusal;
    let proxy = ForgeProxy::new(Box::new(NoneForApp), Box::new(Objects::default()));
    let chat = ChatId::new("chat");
    let sentinel = proxy.enrol(
        &chat,
        vec![
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main").unwrap(),
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/lib", "main").unwrap(),
        ],
    );
    let mut h = headers(Auth::Bearer(sentinel.expose()));
    h.push(("Content-Type".into(), "application/json".into()));
    let send = |head: &RequestHead, body: &[u8]| {
        proxy.handle_told(
            &chat,
            &Inbound {
                head,
                headers: &h,
                body,
            },
        )
    };
    let graphql_head = RequestHead::new("POST", "api.github.com", 443, "/graphql");

    let (out, told) = send(&graphql_head, &graphql(BOTH, serde_json::json!({})));
    assert!(
        matches!(out, Outcome::Refused(Refusal::NoCredential)),
        "{out:?}"
    );
    assert_eq!(told.as_deref(), Some("no sign-in serves acme/app"));

    // The repo that is served, asked between two refusals, clears nothing of theirs.
    let lib = RequestHead::new("GET", "api.github.com", 443, "/repos/acme/lib");
    let (out, told) = send(&lib, b"");
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    assert_eq!(told, None, "a request sent has nothing to tell");
    let app = RequestHead::new("GET", "api.github.com", 443, "/repos/acme/app");
    let (out, told) = send(&app, b"");
    assert!(
        matches!(out, Outcome::Refused(Refusal::NoCredential)),
        "{out:?}"
    );
    assert_eq!(told.as_deref(), Some("no sign-in serves acme/app"));
    assert_eq!(
        proxy.no_sign_in_said(&chat, &h, told),
        Some("no sign-in serves acme/app".to_owned())
    );
}
