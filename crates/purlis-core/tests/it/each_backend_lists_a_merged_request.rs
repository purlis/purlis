// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merged request shows up on every backend** (R-212, R-535; design §4.1, C21): each
//! backend's closed list, read over the native transport from a server answering the real page
//! recorded for it (R-601), asks exactly the backend's route, lists the merged request in the
//! page with its number, branch and time, and reads a `304` on the next read as `Unchanged`.
//!
//! GitLab's list is every state, kept on the client to merged and closed; its request builder
//! adds `updated_after` only when given a time.

use std::path::Path;
use std::sync::Arc;

use purlis_core::forge::backend::Transports;
use purlis_core::forge::closed;
use purlis_core::forge::http::{ApiRoot, TokenSource};
use purlis_core::forge::pr::Asking;
use purlis_core::forge::pr::{Closed, Polled};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use serde_json::Value;
use wiremock::matchers::header;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "closedListToken3b7d";

struct Fixed;
impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(SecretString::from(TOKEN))
    }
}

/// The CLI route: never asked here.
struct NoCli;
impl Transport for NoCli {
    fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        Err(NoAnswer::Missing(format!(
            "the CLI was asked: {}",
            call.path()
        )))
    }
    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Err(ForgeError::transport("the CLI was asked"))
    }
}

/// A request whose path and query are exactly these, signed in with [`TOKEN`].
struct Exactly(String);
impl wiremock::Match for Exactly {
    fn matches(&self, request: &Request) -> bool {
        let mut asked = request.url.path().to_string();
        if let Some(query) = request.url.query() {
            asked.push('?');
            asked.push_str(query);
        }
        let token = request
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok());
        asked == self.0 && token == Some(&format!("Bearer {TOKEN}"))
    }
}

/// The recorded page of `kind`: the path it was asked at, its body and its ETag.
fn page(kind: &str) -> (String, String, String) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/forge_contract")
        .join(kind)
        .join("recently_closed.json");
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("the recorded page {}: {e}", file.display()));
    let recording: Value = serde_json::from_str(&text).unwrap();
    let exchange = &recording["exchanges"][0];
    let path = exchange["call"]["endpoint"]["rest"]["path"]
        .as_str()
        .unwrap()
        .to_string();
    let body = exchange["reply"]["out"].as_str().unwrap().to_string();
    let etag = exchange["reply"]["headers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h[0] == "etag")
        .and_then(|h| h[1].as_str())
        .unwrap()
        .to_string();
    (path, body, etag)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn account(kind: Kind) -> Account {
    Account {
        kind,
        host: kind.default_host().into(),
        login: "octocat".into(),
    }
}

fn resolver(kind: Kind, server: &MockServer) -> Resolver {
    Resolver::new(kind, kind.default_host())
        .at_root(ApiRoot::at(&server.uri()))
        .cli_over(Arc::new(NoCli))
        .signed_in(
            &HostScope::for_a_test(),
            account(kind),
            SignIn {
                tokens: Arc::new(Fixed),
                imported_from_cli: false,
            },
        )
}

/// `path` answered once with the recorded page and its ETag, and then only conditionally, with
/// a `304`.
fn serve(rt: &tokio::runtime::Runtime, server: &MockServer, path: &str, body: &str, etag: &str) {
    // Mounted first, so the conditional read meets the 304 and not the page.
    rt.block_on(
        Mock::given(Exactly(format!("/{path}")))
            .and(header("if-none-match", etag))
            .respond_with(ResponseTemplate::new(304))
            .expect(1)
            .mount(server),
    );
    rt.block_on(
        Mock::given(Exactly(format!("/{path}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(body)
                    .insert_header("etag", etag),
            )
            .up_to_n_times(1)
            .expect(1)
            .mount(server),
    );
}

/// Read `repo`'s closed list twice from `kind`'s recorded page: the list, then a `304`.
fn read_twice(kind: Kind, repo: &str) -> Vec<Closed> {
    let (path, body, etag) = page(kind.word());
    let rt = runtime();
    let server = rt.block_on(MockServer::start());
    serve(&rt, &server, &path, &body, &etag);
    let backend = Forge::default_of(kind).backend_for(Arc::new(resolver(kind, &server)));
    let caller = Caller::window().as_account(account(kind));
    let Ok(Polled::Changed(list)) = backend.recently_closed(&caller, repo, Asking::IfChanged)
    else {
        panic!("{kind:?}: the first read is the page");
    };
    assert_eq!(
        backend.recently_closed(&caller, repo, Asking::IfChanged),
        Ok(Polled::Unchanged),
        "{kind:?}: a 304 on the second read"
    );
    rt.block_on(server.verify());
    list
}

fn entry(list: &[Closed], number: u64) -> &Closed {
    list.iter()
        .find(|c| c.number == number)
        .unwrap_or_else(|| panic!("#{number} is not in the list"))
}

#[test]
fn each_backend_lists_a_merged_request() {
    purlis_core::unsteered!();

    // GitHub: purlis/purlis's page. #8456 merged, #8454 closed unmerged; both are listed,
    // since `Closed` says nothing of merging and only `by_head` decides (C3.1).
    let list = read_twice(Kind::GitHub, "purlis/purlis");
    assert_eq!(list.len(), 100, "the whole page");
    assert_eq!(
        entry(&list, 8456),
        &Closed {
            number: 8456,
            head_ref: "8431-review-round-bound-test-and-doc-ew09j1df".into(),
            own: true,
            updated_at: "2026-11-30T19:12:36Z".parse().unwrap(),
        }
    );
    assert_eq!(
        entry(&list, 8454).head_ref,
        "8382-8383-guard-heredoc-text-xcrun-cache-jppfw0k9"
    );

    // GitLab: gitlab-org/cli's page, every state, kept to merged and closed.
    let list = read_twice(Kind::GitLab, "gitlab-org/cli");
    assert_eq!(list.len(), 32, "28 merged and 4 closed");
    assert_eq!(
        list,
        gitlab_expected(),
        "only merged and closed, in page order"
    );
}

/// What gitlab-org/cli's recorded page lists once its open requests are dropped: its 28 merged
/// and 4 closed of 100, in page order. Own is a request from gitlab-org/cli itself (project
/// 34675721); the rest are from forks, Renovate's among them.
fn gitlab_expected() -> Vec<Closed> {
    [
        (
            4615,
            "renovate/gitlab.com-gitlab-org-api-client-go-v3-3.x",
            false,
            "2026-12-01T09:12:06.119Z",
        ),
        (
            4586,
            "feat/ar-login-apt-timer",
            true,
            "2026-12-01T09:08:35.302Z",
        ),
        (
            4578,
            "8803-build-attribution-obtain",
            true,
            "2026-12-01T08:30:59.513Z",
        ),
        (
            4573,
            "user-f-8808-show-wrap-error-details",
            true,
            "2026-12-01T03:59:10.758Z",
        ),
        (
            4299,
            "duo/refactor/8683-shared-context-wait",
            true,
            "2026-12-01T01:39:57.945Z",
        ),
        (
            4087,
            "fix/1122-archived-head-repositories",
            false,
            "2026-12-01T01:36:22.536Z",
        ),
        (
            4478,
            "renovate/github.com-yuin-goldmark-v2-2.x",
            false,
            "2026-12-01T00:24:00.592Z",
        ),
        (
            4547,
            "minder-doctor-stale-hook-path",
            true,
            "2026-11-30T17:08:36.557Z",
        ),
        (
            4608,
            "chore/ar-codeowners",
            true,
            "2026-11-30T15:01:04.539Z",
        ),
        (4605, "df-maven-mvn-alias", true, "2026-11-30T13:45:59.256Z"),
        (4585, "feat/ar-login-apt", true, "2026-11-30T09:40:14.751Z"),
        (4583, "8721-dnf-2-login", true, "2026-11-30T08:53:08.802Z"),
        (
            4587,
            "feat/ar-signing-key-api",
            true,
            "2026-11-30T08:41:12.910Z",
        ),
        (
            4602,
            "renovate/gitlab.com-gitlab-org-api-client-go-v3-3.x",
            false,
            "2026-11-30T08:28:22.951Z",
        ),
        (4546, "revert-0dd7574d", true, "2026-11-30T08:23:13.653Z"),
        (
            4599,
            "fix/8812-single-char-url-path",
            false,
            "2026-11-30T08:03:16.503Z",
        ),
        (
            4559,
            "8803-build-attribution-1-core",
            true,
            "2026-11-30T07:57:30.138Z",
        ),
        (
            4575,
            "user-f-snap-edge-canonical-only",
            true,
            "2026-11-30T07:49:28.424Z",
        ),
        (
            4563,
            "feat-1225-repo-list-pagination",
            false,
            "2026-11-30T07:48:39.343Z",
        ),
        (
            4558,
            "fix-7437-fill-missing-local-refs",
            false,
            "2026-11-30T07:31:16.133Z",
        ),
        (
            4415,
            "duo/fix/8627-cache-background-query",
            true,
            "2026-11-30T07:12:25.755Z",
        ),
        (
            4555,
            "fix-1322-pager-lifecycle",
            false,
            "2026-11-30T04:37:22.839Z",
        ),
        (
            4487,
            "feat-7573-view-full-mr-reference",
            false,
            "2026-11-30T04:14:03.911Z",
        ),
        (
            4307,
            "8593-date-only-relative-values",
            false,
            "2026-11-30T03:36:22.784Z",
        ),
        (
            4535,
            "8789-refactor-update-test-seams",
            false,
            "2026-11-30T03:11:45.686Z",
        ),
        (
            4249,
            "chore/rane-identity-refresh",
            true,
            "2026-11-30T01:30:59.729Z",
        ),
        (
            4574,
            "user-f-contributing-cleanup",
            true,
            "2026-11-29T22:23:33.625Z",
        ),
        (
            4551,
            "user-f-agents-mr-note-resolve-args",
            true,
            "2026-11-29T21:03:29.840Z",
        ),
        (
            4536,
            "user-d/ci-status-live-fewer-requests",
            false,
            "2026-11-27T18:48:43.083Z",
        ),
        (
            4582,
            "8721-dnf-1-foundations",
            true,
            "2026-11-27T16:29:13.021Z",
        ),
        (
            4594,
            "renovate/markdownlint-cli2-0.x",
            false,
            "2026-11-27T08:28:49.659Z",
        ),
        (
            4592,
            "refactor-wraperror-label-style-callers",
            false,
            "2026-11-27T06:48:12.704Z",
        ),
    ]
    .into_iter()
    .map(|(number, head_ref, own, updated_at)| Closed {
        number,
        head_ref: head_ref.into(),
        own,
        updated_at: updated_at.parse().unwrap(),
    })
    .collect()
}

#[test]
fn gitlab_s_list_asks_updated_after_only_when_given_a_time() {
    purlis_core::unsteered!();
    let since: jiff::Timestamp = "2026-11-29T04:13:37Z".parse().unwrap();
    assert_eq!(
        closed::call(Kind::GitLab, "acme/api", None).unwrap().path(),
        "projects/acme%2Fapi/merge_requests?state=all&order_by=updated_at&sort=desc&per_page=100"
    );
    assert_eq!(
        closed::call(Kind::GitLab, "acme/api", Some(since))
            .unwrap()
            .path(),
        "projects/acme%2Fapi/merge_requests?state=all&order_by=updated_at&sort=desc&per_page=100\
         &updated_after=2026-11-29T04%3A13%3A37Z"
    );
    // GitHub's list has no such filter: the paging rule (C3.2) covers what a time would.
    assert_eq!(
        closed::call(Kind::GitHub, "acme/api", Some(since))
            .unwrap()
            .path(),
        "repos/acme/api/pulls?state=closed&sort=updated&direction=desc&per_page=100"
    );

    // Sent as the merge watch sends it, through the account's transport, and read back.
    let rt = runtime();
    let server = rt.block_on(MockServer::start());
    rt.block_on(
        Mock::given(Exactly(
            "/projects/acme%2Fapi/merge_requests?state=all&order_by=updated_at&sort=desc\
             &per_page=100&updated_after=2026-11-29T04%3A13%3A37Z"
                .into(),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"[{"iid": 7, "state": "merged", "source_branch": "b", "source_project_id": 1,
                 "target_project_id": 1, "updated_at": "2026-11-30T10:00:00.000Z"}]"#,
        ))
        .expect(1)
        .mount(&server),
    );
    let resolver = resolver(Kind::GitLab, &server);
    let native = resolver
        .for_caller(&Caller::window().as_account(account(Kind::GitLab)))
        .unwrap();
    let call = closed::call(Kind::GitLab, "acme/api", Some(since)).unwrap();
    let reply = native
        .send(&Forge::default_of(Kind::GitLab), &call)
        .unwrap();
    assert_eq!(
        closed::read(Kind::GitLab, &reply, "reading acme/api's closed list"),
        Ok(Polled::Changed(vec![Closed {
            number: 7,
            head_ref: "b".into(),
            own: true,
            updated_at: "2026-11-30T10:00:00Z".parse().unwrap(),
        }]))
    );
    rt.block_on(server.verify());
}
