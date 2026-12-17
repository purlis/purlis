// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab's ETag store keeps only what its caller marked keepable** (#9685). A GitLab `GET`
//! its reader did not mark is never kept, so a new endpoint, whatever it answers, leaves nothing
//! in the store, which is on disk in the machine tier. The read here is the listing of the
//! groups the sign-in may make a project in, which nothing marks.
//!
//! The positive control: the sign-in's own `user`, which its reader marks keepable, is kept in
//! the same run, with the same `etag`, so the store was there to keep the listing.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::http::{ApiRoot, TokenSource};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

struct Fixed;
impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(SecretString::from("unmarked-read-test-token"))
    }
}

/// What the unmarked listing answers: a stand-in no stored file may hold.
const UNMARKED: &str = "stand-in-unmarked-listing-9685";

/// What the marked `user` read answers: the stored file the positive control finds.
const MARKED: &str = "stand-in-marked-user-9685";

struct StandIn;

impl Respond for StandIn {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let page_one = request.url.query().is_some_and(|q| q.contains("page=1"));
        let out = match &request.url.path()[1..] {
            "user" => serde_json::json!({"username": MARKED, "name": MARKED, "id": 7}),
            "groups" if page_one => serde_json::json!([
                {"id": 5, "full_path": "acme", "full_name": UNMARKED},
            ]),
            "groups" => serde_json::json!([]),
            _ => {
                return ResponseTemplate::new(404)
                    .set_body_string(r#"{"message":"404 Not Found"}"#);
            }
        };
        ResponseTemplate::new(200)
            .insert_header("etag", "W/\"gitlab-9685\"")
            .insert_header("content-type", "application/json")
            .set_body_string(out.to_string())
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
fn a_gitlab_read_nobody_marked_keepable_leaves_nothing_in_the_etag_store() {
    purlis_core::unsteered!();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = rt.block_on(MockServer::start());
    rt.block_on(
        Mock::given(wiremock::matchers::method("GET"))
            .respond_with(StandIn)
            .mount(&server),
    );
    let config = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Kind::GitLab, "forge.example")
        .at_root(ApiRoot::at(&server.uri()))
        .clock(Arc::new(VirtualClock::new(1_800_000_000_000, 0)))
        .etags_in(config.path())
        .signed_in(
            &HostScope::for_a_test(),
            account(),
            SignIn {
                tokens: Arc::new(Fixed),
                imported_from_cli: false,
            },
        );
    let backend = Forge::default_of(Kind::GitLab).backend_for(Arc::new(resolver));
    let caller = Caller::window().as_account(account());

    let owners = backend
        .owners_to_create_under(&caller)
        .expect("the sign-in and its groups are read");
    assert!(
        owners.iter().any(|o| o.title == UNMARKED),
        "the unmarked listing was read: {owners:?}"
    );

    let files = stored(config.path());
    assert!(
        files.iter().any(|file| file.contains(MARKED)),
        "the positive control: the marked user read was kept"
    );
    for file in &files {
        assert!(
            !file.contains(UNMARKED),
            "a GitLab read nobody marked keepable is stored"
        );
    }
}
