// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The model's clock, its ref events, its ref refusals and its `must_not_see` flag, each driven
//! through [`Upstream::send`] as the listener drives the fake.

use std::io::Read;
use std::time::Duration;

use super::*;

pub(crate) const PUSH_URL: &str = "https://github.com/acme/app.git/git-receive-pack";
pub(crate) const ZERO: &str = "0000000000000000000000000000000000000000";

fn send(forge: &FakeForge, request: UpstreamRequest) -> (u16, Vec<u8>) {
    let mut response = forge.send(request).expect("the fake forge answers");
    let mut body = Vec::new();
    response.body.read_to_end(&mut body).expect("a body");
    (response.status, body)
}

fn pkt(out: &mut Vec<u8>, data: &[u8]) {
    out.extend(format!("{:04x}", data.len() + 4).bytes());
    out.extend(data);
}

/// A receive-pack request body: `commands` (`old new ref`), the first carrying `caps`, then a
/// pack of no objects unless every command deletes.
pub(crate) fn push_body(forge: &FakeForge, commands: &[(&str, &str, &str)], caps: &str) -> Vec<u8> {
    let mut body = Vec::new();
    for (n, (old, new, name)) in commands.iter().enumerate() {
        let line = if n == 0 {
            format!("{old} {new} {name}\0{caps}\n")
        } else {
            format!("{old} {new} {name}\n")
        };
        pkt(&mut body, line.as_bytes());
    }
    body.extend(b"0000");
    if commands.iter().any(|(_, new, _)| *new != ZERO) {
        body.extend(git_bytes(forge.bare(), &["pack-objects", "--stdout"], b""));
    }
    body
}

fn git_bytes(bare: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut all = vec!["--git-dir=."];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(bare, &all, input.to_vec(), GIT_TIME)
        .expect("git ran");
    assert_eq!(out.code, Some(0), "{}", String::from_utf8_lossy(&out.err));
    out.out
}

pub(crate) fn post(forge: &FakeForge, body: Vec<u8>) -> (u16, String) {
    let (status, bytes) = send(
        forge,
        UpstreamRequest {
            method: "POST".into(),
            url: PUSH_URL.into(),
            headers: vec![],
            body,
        },
    );
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

/// A commit on top of `main`, written straight into the forge's object store, as a push whose
/// objects the forge has already would leave it.
fn a_commit_on_main(forge: &FakeForge) -> String {
    let main = forge.tip("main").expect("main");
    let tree = git_in(
        forge.bare(),
        &["rev-parse", &format!("{main}^{{tree}}")],
        b"",
    );
    git_in(
        forge.bare(),
        &["commit-tree", &tree, "-p", &main, "-m", "two"],
        b"",
    )
}

#[test]
fn the_clock_is_the_tests_and_starts_at_zero() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());

    assert_eq!(forge.clock().now(), Duration::ZERO);
    forge.clock().advance(Duration::from_secs(90));
    forge.clock().advance(Duration::from_secs(10));

    assert_eq!(forge.clock().now(), Duration::from_secs(100));
}

#[test]
fn a_push_that_makes_moves_and_deletes_branches_is_a_ref_event_each_at_the_clocks_time() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    let main = forge.tip("main").unwrap();
    let next = a_commit_on_main(&forge);

    forge.clock().advance(Duration::from_secs(5));
    let (status, said) = post(
        &forge,
        push_body(
            &forge,
            &[(ZERO, &main, "refs/heads/task/x")],
            "report-status",
        ),
    );
    assert_eq!(status, 200, "{said}");
    forge.clock().advance(Duration::from_secs(5));
    post(
        &forge,
        push_body(
            &forge,
            &[(&main, &next, "refs/heads/task/x")],
            "report-status",
        ),
    );
    forge.clock().advance(Duration::from_secs(5));
    post(
        &forge,
        push_body(
            &forge,
            &[(&next, ZERO, "refs/heads/task/x")],
            "report-status delete-refs",
        ),
    );

    let secs = Duration::from_secs;
    assert_eq!(
        forge.events(),
        [
            RefEvent {
                at: secs(5),
                branch: "task/x".into(),
                change: Change::Created { tip: main.clone() },
            },
            RefEvent {
                at: secs(10),
                branch: "task/x".into(),
                change: Change::Moved {
                    from: main.clone(),
                    to: next.clone(),
                },
            },
            RefEvent {
                at: secs(15),
                branch: "task/x".into(),
                change: Change::Deleted { was: next },
            },
        ]
    );
    assert_eq!(forge.tip("task/x"), None);
}

#[test]
fn a_refused_branch_is_answered_in_gits_report_status_and_nothing_of_the_push_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    let main = forge.tip("main").unwrap();
    let next = a_commit_on_main(&forge);
    forge.refuse("main", "protected branch hook declined");

    let (status, said) = post(
        &forge,
        push_body(
            &forge,
            &[
                (&main, &next, "refs/heads/main"),
                (ZERO, &next, "refs/heads/task/x"),
            ],
            "report-status",
        ),
    );

    assert_eq!(status, 200);
    assert!(said.contains("unpack ok\n"), "{said}");
    assert!(
        said.contains("ng refs/heads/main protected branch hook declined\n"),
        "{said}"
    );
    assert!(
        said.contains("ng refs/heads/task/x pre-receive hook declined\n"),
        "the push is taken whole or not at all, as a pre-receive hook takes it: {said}"
    );
    assert_eq!(forge.tip("main"), Some(main), "main did not move");
    assert_eq!(forge.tip("task/x"), None, "no part of the push was taken");
    assert!(forge.events().is_empty(), "{:?}", forge.events());
}

#[test]
fn a_refusal_comes_in_the_side_band_the_client_asked_for_and_a_pattern_refuses_its_branches() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    let main = forge.tip("main").unwrap();
    forge.refuse("release/*", "creating this branch is restricted");

    let (status, said) = post(
        &forge,
        push_body(
            &forge,
            &[(ZERO, &main, "refs/heads/release/1")],
            "report-status side-band-64k",
        ),
    );

    assert_eq!(status, 200);
    // Band 1 carries the report, inside a pkt-line of its own: `<len>\x01<report>`.
    let at = said.find('\u{1}').expect("a band-1 packet");
    assert!(
        said[at..].contains("ng refs/heads/release/1 creating this branch is restricted"),
        "{said}"
    );
    assert!(said.ends_with("0000"), "{said}");
    assert_eq!(forge.tip("release/1"), None);
    // A branch the pattern does not name is taken.
    let (_, said) = post(
        &forge,
        push_body(
            &forge,
            &[(ZERO, &main, "refs/heads/releases")],
            "report-status",
        ),
    );
    assert!(said.contains("ok refs/heads/releases"), "{said}");
}

#[test]
fn a_request_carrying_a_sentinel_the_forge_must_not_see_is_flagged_wherever_it_is() {
    use base64::Engine as _;
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    forge.must_not_see("SENTINELvalue42");
    let basic = base64::engine::general_purpose::STANDARD.encode("x-access-token:SENTINELvalue42");

    for (headers, url, body) in [
        (vec![], "https://api.github.com/user", ""),
        (
            vec![(
                "Authorization".to_owned(),
                "token SENTINELvalue42".to_owned(),
            )],
            "https://api.github.com/user",
            "",
        ),
        (
            vec![("Authorization".to_owned(), format!("Basic {basic}"))],
            "https://api.github.com/user",
            "",
        ),
        (vec![], "https://api.github.com/user?t=SENTINELvalue42", ""),
        (
            vec![],
            "https://api.github.com/graphql",
            "{\"t\":\"SENTINELvalue42\"}",
        ),
    ] {
        send(
            &forge,
            UpstreamRequest {
                method: if body.is_empty() { "GET" } else { "POST" }.into(),
                url: url.into(),
                headers,
                body: body.as_bytes().to_vec(),
            },
        );
    }

    let seen = forge.saw_what_it_must_not();
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(
        seen.iter().all(|row| !row.contains("SENTINELvalue42")),
        "a row names the request, never the sentinel: {seen:?}"
    );
    assert!(seen[0].starts_with("GET api.github.com/user"), "{seen:?}");
}

#[test]
fn a_branchs_ref_is_read_as_the_rest_api_answers_it_and_a_missing_one_is_githubs_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    let main = forge.tip("main").unwrap();
    post(
        &forge,
        push_body(
            &forge,
            &[(ZERO, &main, "refs/heads/task/x")],
            "report-status",
        ),
    );
    let get = |url: &str| {
        let (status, body) = send(
            &forge,
            UpstreamRequest {
                method: "GET".into(),
                url: url.into(),
                headers: vec![],
                body: vec![],
            },
        );
        (status, String::from_utf8_lossy(&body).into_owned())
    };

    let (status, body) = get("https://api.github.com/repos/acme/app/git/ref/heads/task/x");
    assert_eq!(status, 200, "{body}");
    let record: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(record["ref"], "refs/heads/task/x");
    assert_eq!(record["object"]["sha"], main.as_str());
    assert_eq!(record["object"]["type"], "commit");

    let (status, body) = get("https://api.github.com/repos/acme/app/git/ref/heads/no-such");
    assert_eq!(status, 404, "{body}");
    assert!(body.contains("Not Found"), "{body}");
    assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
}

fn advertise(forge: &FakeForge, authorization: Option<String>) -> u16 {
    send(
        forge,
        UpstreamRequest {
            method: "GET".into(),
            url: "https://github.com/acme/app.git/info/refs?service=git-upload-pack".into(),
            headers: authorization
                .map(|value| vec![("Authorization".into(), value)])
                .unwrap_or_default(),
            body: vec![],
        },
    )
    .0
}

#[test]
fn a_git_request_without_the_expected_token_is_answered_401_and_one_with_it_is_served() {
    use base64::Engine as _;
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    assert_eq!(advertise(&forge, None), 200, "no token is expected yet");

    forge.expect_token("the-real-token");
    assert_eq!(advertise(&forge, None), 401, "no credential");
    assert_eq!(
        advertise(&forge, Some("token another-token".into())),
        401,
        "another credential"
    );
    assert_eq!(
        advertise(&forge, Some("token the-real-token-and-more".into())),
        401,
        "a credential that only starts with the token"
    );
    assert_eq!(advertise(&forge, Some("token the-real-token".into())), 200);
    let basic = base64::engine::general_purpose::STANDARD.encode("x-access-token:the-real-token");
    assert_eq!(advertise(&forge, Some(format!("Basic {basic}"))), 200);
    assert_eq!(post(&forge, Vec::new()).0, 401, "a push carries none");
}

#[test]
fn the_repo_the_rest_api_reads_has_the_id_the_journeys_confirm() {
    let dir = tempfile::tempdir().unwrap();
    let forge = FakeForge::new(dir.path());
    let (status, body) = send(
        &forge,
        UpstreamRequest {
            method: "GET".into(),
            url: "https://api.github.com/repos/acme/app".into(),
            headers: vec![],
            body: vec![],
        },
    );
    assert_eq!(status, 200);
    let repo: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(repo["id"], 41);
}
