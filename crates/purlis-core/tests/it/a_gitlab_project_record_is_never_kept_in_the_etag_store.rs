// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No GitLab project record is kept in the ETag store** (#9674), however its reader asked
//! for it. A project record, and each entry of a listing of them, may hold the project's runners
//! registration token (`runners_token`) for a Maintainer, and the native transport's ETag store
//! is on disk in the machine tier. #9672 marked the lock's reads; this covers the rest: a
//! group's project listing and the fork reads, which build a plain `GET`.
//!
//! The positive control: the sign-in's own `user`, which holds no secret, is still kept, so the
//! store was there to keep them. And a store an earlier build left, in the layout before #9674,
//! is removed when the store is opened.

use std::sync::{Arc, Mutex};

use purlis_core::forge::backend::{ForkPlace, Owner};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::http::{ApiRoot, TokenSource};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

struct Fixed;
impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(SecretString::from("project-record-test-token"))
    }
}

/// The stand-in registration token.
const RUNNERS_TOKEN: &str = "stand-in-runners-token-9674";

const ETAG: &str = "W/\"gitlab-9674\"";

/// A project record as GitLab answers it to a Maintainer: with the stand-in token.
fn project(id: u64, namespace: &str, forked_from: Option<u64>) -> serde_json::Value {
    let mut record = serde_json::json!({
        "id": id,
        "path": "api",
        "name": "api",
        "path_with_namespace": format!("{namespace}/api"),
        "visibility": "private",
        "default_branch": "main",
        "archived": false,
        "http_url_to_repo": format!("https://forge.example/{namespace}/api.git"),
        "web_url": format!("https://forge.example/{namespace}/api"),
        "runners_token": RUNNERS_TOKEN,
    });
    if let Some(from) = forked_from {
        record["forked_from_project"] = serde_json::json!({"id": from});
    }
    record
}

/// What the stand-in was sent: each request's path and query.
type Asked = Arc<Mutex<Vec<String>>>;

struct StandIn {
    asked: Asked,
}

impl Respond for StandIn {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let target = match request.url.query() {
            Some(query) => format!("{}?{query}", &request.url.path()[1..]),
            None => request.url.path()[1..].to_owned(),
        };
        self.asked.lock().unwrap().push(target.clone());
        let path = target.split('?').next().unwrap_or_default();
        let out = match path {
            "user" => serde_json::json!({"username": "octo-person", "id": 7}),
            "projects/acme%2Fapi" => project(1, "acme", None),
            "projects/octo-person%2Fapi" => project(2, "octo-person", Some(1)),
            "groups/acme/projects" if target.contains("page=1&") => {
                serde_json::json!([project(1, "acme", None)])
            }
            "groups/acme/projects" => serde_json::json!([]),
            _ => {
                return ResponseTemplate::new(404)
                    .set_body_string(r#"{"message":"404 Not Found"}"#);
            }
        };
        ResponseTemplate::new(200)
            .insert_header("etag", ETAG)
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

fn resolver(server: &MockServer, config: &std::path::Path) -> Resolver {
    Resolver::new(Kind::GitLab, "forge.example")
        .at_root(ApiRoot::at(&server.uri()))
        .clock(Arc::new(VirtualClock::new(1_800_000_000_000, 0)))
        .etags_in(config)
        .signed_in(
            &HostScope::for_a_test(),
            account(),
            SignIn {
                tokens: Arc::new(Fixed),
                imported_from_cli: false,
            },
        )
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
fn a_gitlab_project_listing_or_fork_read_keeps_no_runners_token_in_the_etag_store() {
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
            })
            .mount(&server),
    );
    let config = tempfile::tempdir().unwrap();
    let backend =
        Forge::default_of(Kind::GitLab).backend_for(Arc::new(resolver(&server, config.path())));
    let caller = Caller::window().as_account(account());

    let owned = backend
        .owned(&caller, &Owner::new("acme"))
        .expect("the group's projects are listed");
    assert_eq!(owned.len(), 1, "{owned:?}");
    let place = backend
        .fork_for(&caller, "acme/api")
        .expect("the fork's place is read");
    assert!(matches!(place, ForkPlace::Yours(_)), "{place:?}");

    let asked = asked.lock().unwrap().clone();
    for read in ["user", "projects/acme%2Fapi", "projects/octo-person%2Fapi"] {
        assert!(
            asked.iter().any(|a| a == read),
            "{read} was read: {asked:?}"
        );
    }
    assert!(
        asked.iter().any(|a| a.starts_with("groups/acme/projects?")),
        "the listing was read: {asked:?}"
    );

    let files = stored(config.path());
    assert!(
        files.iter().any(|file| file.contains("octo-person")),
        "the positive control: the sign-in's user, which holds no secret, was kept"
    );
    for file in &files {
        assert!(
            !file.contains("runners_token"),
            "a project record is stored"
        );
        assert!(!file.contains(RUNNERS_TOKEN), "the runners token is stored");
    }
}

#[test]
fn a_store_an_earlier_layout_left_is_removed_when_the_store_is_opened() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let root = purlis_core::forge::etag::root(config.path());
    let earlier = root.join("native-gitlab-forge.example-octo-person");
    std::fs::create_dir_all(&earlier).unwrap();
    let left = earlier.join("0123abcd.json");
    std::fs::write(
        &left,
        format!(r#"{{"etag":"W/\"1\"","link":null,"body":"{{\"runners_token\":\"{RUNNERS_TOKEN}\"}}","whole":true}}"#),
    )
    .unwrap();
    let stray = root.join("stray.json");
    std::fs::write(&stray, "{}").unwrap();
    let current = root
        .join(purlis_core::forge::etag::LAYOUT)
        .join("native-gitlab-forge.example-octo-person");
    std::fs::create_dir_all(&current).unwrap();
    let kept = current.join("4567cdef.json");
    std::fs::write(&kept, "{}").unwrap();

    let _ = Resolver::new(Kind::GitLab, "forge.example").etags_in(config.path());

    assert!(!earlier.exists(), "the earlier layout's store is removed");
    assert!(!stray.exists(), "a file beside the layouts is removed");
    assert!(kept.exists(), "the current layout's store is kept");
    assert!(
        stored(config.path())
            .iter()
            .all(|file| !file.contains(RUNNERS_TOKEN)),
        "no stored file holds the token"
    );
}
