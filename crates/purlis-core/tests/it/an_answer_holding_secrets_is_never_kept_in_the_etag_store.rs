// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An answer that holds secrets never reaches the ETag store** (#7214): GitLab's lock read, as
//! the person's sign-in, through the native transport, whose ETag store is on disk in the
//! machine tier. GitLab answers every `GET` with an `etag`, and its answers hold secrets:
//!
//! - **The CI/CD variables list** holds each variable's value in clear, to a Maintainer.
//! - **The project record** holds its runners' registration token (`runners_token`) on versions
//!   that still have one.
//!
//! After one read no stored file holds either, and the variables page is asked with no
//! `If-None-Match` on the next read. The positive control: the sign-in's own `user`, which holds
//! no secret, is still kept, so the store was there to keep them.

use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::http::{ApiRoot, TokenSource};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

struct Fixed;
impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(SecretString::from("etag-secrets-test-token"))
    }
}

/// The stand-in variable value, and the stand-in registration token.
const VALUE: &str = "stand-in-variable-value-7214";
const RUNNERS_TOKEN: &str = "stand-in-runners-token-7214";

const ETAG: &str = "W/\"gitlab-1\"";

/// The recorded lock read of a project with one protected and one open variable, its value and
/// the project's registration token replaced by the stand-ins: each request's path and query,
/// and its answer.
fn answers() -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/forge_contract/gitlab/lock.ci_variable.json"
    ))
    .unwrap();
    let recording: serde_json::Value = serde_json::from_str(&text).unwrap();
    recording["exchanges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|exchange| {
            let path = exchange["call"]["endpoint"]["rest"]["path"]
                .as_str()
                .unwrap()
                .to_owned();
            let out = exchange["reply"]["out"].as_str().unwrap().to_owned();
            let out = if path.contains("/variables") {
                out.replace("\"stand-in\"", &format!("\"{VALUE}\""))
            } else if path == "projects/acme%2Fapp" {
                let mut project: serde_json::Value = serde_json::from_str(&out).unwrap();
                project["runners_token"] = RUNNERS_TOKEN.into();
                project.to_string()
            } else {
                out
            };
            (path, out)
        })
        .collect()
}

/// What the stand-in was sent: each request's path and query, and its `If-None-Match`.
type Asked = Arc<Mutex<Vec<(String, Option<String>)>>>;

struct StandIn {
    asked: Asked,
    answers: Vec<(String, String)>,
}

impl Respond for StandIn {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let target = match request.url.query() {
            Some(query) => format!("{}?{query}", &request.url.path()[1..]),
            None => request.url.path()[1..].to_owned(),
        };
        let tag = request
            .headers
            .get("if-none-match")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        self.asked
            .lock()
            .unwrap()
            .push((target.clone(), tag.clone()));
        if tag.as_deref() == Some(ETAG) {
            return ResponseTemplate::new(304);
        }
        match self.answers.iter().find(|(path, _)| *path == target) {
            Some((_, out)) => ResponseTemplate::new(200)
                .insert_header("etag", ETAG)
                .set_body_string(out.clone()),
            None => ResponseTemplate::new(404).set_body_string(r#"{"message":"404 Not Found"}"#),
        }
    }
}

fn account() -> Account {
    Account {
        kind: Kind::GitLab,
        host: "forge.example".into(),
        login: "octo-person".into(),
    }
}

/// Every stored file under `root`, read whole.
fn stored(root: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    files
}

#[test]
fn a_gitlab_lock_read_keeps_no_variable_value_and_no_runners_token_in_the_etag_store() {
    purlis_core::unsteered!();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = rt.block_on(MockServer::start());
    let asked = Asked::default();
    rt.block_on(
        Mock::given(wiremock::matchers::method("GET"))
            .respond_with(StandIn {
                asked: asked.clone(),
                answers: answers(),
            })
            .mount(&server),
    );
    let root = tempfile::tempdir().unwrap();
    let resolver = Arc::new(
        Resolver::new(Kind::GitLab, "forge.example")
            .at_root(ApiRoot::at(&server.uri()))
            .clock(Arc::new(VirtualClock::new(1_800_000_000_000, 0)))
            .etags_in(root.path())
            .signed_in(
                &HostScope::for_a_test(),
                account(),
                SignIn {
                    tokens: Arc::new(Fixed),
                    imported_from_cli: false,
                },
            ),
    );
    let caller = Caller::window().as_account(account()).background();
    let forge = Forge::default_of(Kind::GitLab);
    let read = |n: usize| {
        let facts = forge.lock_facts_for(resolver.clone(), &caller, "acme/app", &[]);
        let ci = facts
            .read
            .as_ref()
            .map(|protection| protection.ci.is_some());
        assert_eq!(ci, Ok(true), "read {n}: the CI route was read: {facts:?}");
    };

    read(1);
    let files = stored(root.path());
    assert!(
        files.iter().any(|file| file.contains("octo-person")),
        "the positive control: the sign-in's user, which holds no secret, was kept"
    );
    for file in &files {
        assert!(!file.contains(VALUE), "a variable's value is stored");
        assert!(!file.contains(RUNNERS_TOKEN), "the runners token is stored");
    }

    read(2);
    let asked = asked.lock().unwrap();
    let variables = "projects/acme%2Fapp/variables?per_page=100&page=1";
    let tags: Vec<_> = asked
        .iter()
        .filter(|(path, _)| path == variables)
        .map(|(_, tag)| tag.as_deref())
        .collect();
    assert_eq!(
        tags,
        [None, None],
        "nothing of the variables page was kept to be asked after"
    );
}
