// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The server's exchanges, each written to and read from memory: nothing here binds a socket.

use std::io::Cursor;
use std::sync::Arc;

use super::*;

fn fake() -> (tempfile::TempDir, Arc<FakeForge>) {
    let dir = tempfile::tempdir().expect("a directory");
    let fake = FakeForge::new(dir.path());
    (dir, fake)
}

/// The status, headers and body of the answer to the raw request `raw`.
fn asked(fake: &FakeForge, raw: &[u8]) -> (u16, String, Vec<u8>) {
    let mut out = Vec::new();
    exchange(fake, &mut Cursor::new(raw.to_vec()), &mut out);
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("an answer has a head");
    let head = String::from_utf8_lossy(&out[..split]).into_owned();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("a status");
    (status, head, out[split + 4..].to_vec())
}

fn request(method: &str, target: &str, body: &str) -> Vec<u8> {
    format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn json(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice(body).expect("a JSON answer")
}

#[test]
fn a_served_path_names_the_forge_address_its_first_segment_hosts() {
    assert_eq!(
        forge_url("/api.github.com/repos/acme/app/issues?state=all").as_deref(),
        Some("https://api.github.com/repos/acme/app/issues?state=all")
    );
    assert_eq!(
        forge_url("/github.com/acme/app.git/info/refs?service=git-upload-pack").as_deref(),
        Some("https://github.com/acme/app.git/info/refs?service=git-upload-pack")
    );
    assert_eq!(
        forge_url("/api.github.com").as_deref(),
        Some("https://api.github.com/")
    );
    assert_eq!(forge_url("/user"), None, "no host in it");
    assert_eq!(forge_url("relative"), None);
}

#[test]
fn an_issue_opened_through_the_server_is_read_back_through_it() {
    let (_dir, fake) = fake();
    let (status, head, body) = asked(
        &fake,
        &request(
            "POST",
            "/api.github.com/repos/acme/app/issues",
            r#"{"title":"Fix the login page"}"#,
        ),
    );
    assert_eq!(status, 201, "{head}\n{}", String::from_utf8_lossy(&body));
    assert!(head.contains("Connection: close"), "{head}");
    let number = json(&body)["number"].as_u64().expect("a number");
    let (status, _, body) = asked(
        &fake,
        &request(
            "GET",
            &format!("/api.github.com/repos/acme/app/issues/{number}"),
            "",
        ),
    );
    assert_eq!(status, 200);
    assert_eq!(json(&body)["title"], "Fix the login page");
    assert!(fake.unknown().is_empty(), "{:?}", fake.unknown());
}

#[test]
fn git_is_served_its_advertisement_with_the_hop_headers_left_out() {
    let (_dir, fake) = fake();
    let (status, head, body) = asked(
        &fake,
        b"GET /github.com/acme/app.git/info/refs?service=git-upload-pack HTTP/1.1\r\n\
          Host: 127.0.0.1:9\r\nConnection: keep-alive\r\nGit-Protocol: version=2\r\n\r\n",
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(
        head.contains("application/x-git-upload-pack-advertisement"),
        "{head}"
    );
    let seen = fake.seen();
    let headers = &seen.last().expect("the fake was asked").headers;
    assert!(
        headers
            .iter()
            .all(|(n, _)| !n.eq_ignore_ascii_case("host") && !n.eq_ignore_ascii_case("connection")),
        "{headers:?}"
    );
    assert!(
        headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("git-protocol")),
        "{headers:?}"
    );
}

#[test]
fn a_client_sent_here_in_the_forges_place_is_answered_as_the_host_it_names() {
    let (_dir, fake) = fake();
    let asked = |host: &str, target: &str| {
        let mut out = Vec::new();
        let raw = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        exchange_as_the_host(&fake, &mut Cursor::new(raw.into_bytes()), &mut out);
        String::from_utf8_lossy(&out).into_owned()
    };

    let repo = asked("api.github.com", "/repos/acme/app");
    assert!(repo.starts_with("HTTP/1.1 200"), "{repo}");
    let refs = asked(
        "github.com",
        "/acme/app.git/info/refs?service=git-upload-pack",
    );
    assert!(refs.contains("refs/heads/main"), "{refs}");
    assert!(asked("", "/repos/acme/app").starts_with("HTTP/1.1 404"));
    let control = asked("api.github.com", "/_fake/unknown");
    assert!(control.starts_with("HTTP/1.1 404"), "{control}");
}

#[test]
fn a_chunked_body_and_a_gzipped_one_reach_the_fake_whole_and_plain() {
    let (_dir, fake) = fake();
    let body = r#"{"title":"Chunked"}"#;
    let mut raw = b"POST /api.github.com/repos/acme/app/issues HTTP/1.1\r\n\
                    Transfer-Encoding: chunked\r\n\r\n"
        .to_vec();
    // Two chunks, then the last.
    raw.extend(format!("5\r\n{}\r\n", &body[..5]).bytes());
    raw.extend(format!("{:x}\r\n{}\r\n0\r\n\r\n", body.len() - 5, &body[5..]).bytes());
    let (status, _, answered) = asked(&fake, &raw);
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&answered));
    assert_eq!(json(&answered)["title"], "Chunked");

    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(br#"{"title":"Gzipped"}"#).expect("gzipped");
    let gz = gz.finish().expect("gzipped");
    let mut raw = format!(
        "POST /api.github.com/repos/acme/app/issues HTTP/1.1\r\nContent-Encoding: gzip\r\n\
         Content-Length: {}\r\n\r\n",
        gz.len()
    )
    .into_bytes();
    raw.extend(gz);
    let (status, _, answered) = asked(&fake, &raw);
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&answered));
    assert_eq!(json(&answered)["title"], "Gzipped");
}

#[test]
fn the_control_surface_scripts_ci_moves_the_clock_and_lists_the_unknown() {
    let (_dir, fake) = fake();
    let (status, _, body) = asked(
        &fake,
        &request(
            "POST",
            "/_fake/ci",
            r#"{"branch":"1-x","workflow":"CI","jobs":[{"name":"test","conclusion":"failure","seconds":60}]}"#,
        ),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let before = fake.clock().now();
    let (status, _, _) = asked(
        &fake,
        &request("POST", "/_fake/clock", r#"{"advance_seconds":600}"#),
    );
    assert_eq!(status, 200);
    assert_eq!(fake.clock().now() - before, Duration::from_secs(600));

    let (status, _, _) = asked(&fake, &request("GET", "/api.github.com/nothing-here", ""));
    assert_eq!(status, 404);
    let (status, _, body) = asked(&fake, &request("GET", "/_fake/unknown", ""));
    assert_eq!(status, 200);
    assert_eq!(
        json(&body),
        serde_json::json!(["GET api.github.com/nothing-here"])
    );

    let (status, _, _) = asked(
        &fake,
        &request(
            "POST",
            "/_fake/ci",
            r#"{"branch":"b","workflow":"CI","jobs":[{"name":"t","conclusion":"red"}]}"#,
        ),
    );
    assert_eq!(status, 400, "an unknown conclusion is refused");
    let (status, _, _) = asked(&fake, &request("POST", "/_fake/merge-everything", ""));
    assert_eq!(status, 404);
}

#[test]
fn a_request_that_does_not_parse_is_answered_bad_request() {
    let (_dir, fake) = fake();
    let (status, _, _) = asked(&fake, b"this is no request\r\n\r\n");
    assert_eq!(status, 400);
}
