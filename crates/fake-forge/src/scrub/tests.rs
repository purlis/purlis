// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::{Path, PathBuf};

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};

use super::*;

// Every credential below is a fake value, put together at run time so no file of this repo holds
// one in a token's shape: the shapes are what the check is for.
fn fake(prefix: &str) -> String {
    format!("{prefix}{}", "Zx9Q2mVb7Lk4Rt8Yw1Nc6Hp3Jd5Fs0Ga2Ue")
}

/// An e-mail address, put together at run time for the same reason: a push refuses one in a file.
fn at(local: &str, domain: &str) -> String {
    [local, domain].join("\u{40}")
}

/// The ticket's four shapes, and GitHub's other three token prefixes.
fn shapes() -> Vec<String> {
    [
        ["gh", "p_"].concat(),
        ["gh", "o_"].concat(),
        ["gh", "u_"].concat(),
        ["gh", "s_"].concat(),
        ["gh", "r_"].concat(),
        ["github", "_pat_"].concat(),
        ["gl", "pat-"].concat(),
    ]
    .iter()
    .map(|prefix| fake(prefix))
    .collect()
}

fn percent_encoded(text: &str) -> String {
    text.bytes().map(|b| format!("%{b:02X}")).collect()
}

/// The ways a value reaches a transcript: as it is, base64'd (both alphabets), URL-encoded, in a
/// `Basic` header's pair, and inside a JSON document held as a string.
fn encodings(value: &str) -> Vec<(&'static str, String)> {
    vec![
        ("plain", value.to_owned()),
        ("base64", STANDARD.encode(value)),
        ("base64url", URL_SAFE_NO_PAD.encode(value)),
        ("url-encoded", percent_encoded(value)),
        (
            "basic auth",
            format!(
                "Basic {}",
                STANDARD.encode(format!("x-access-token:{value}"))
            ),
        ),
        ("json in a string", json!({ "inner": value }).to_string()),
        (
            "base64 of url-encoded",
            STANDARD.encode(percent_encoded(value)),
        ),
    ]
}

/// A `Basic` header's value is refused as the header it is, before its pair is decoded.
fn by_its_header(how: &str, refusal: &Refusal) -> bool {
    how == "basic auth" && refusal.why == Why::CredentialHeader
}

fn refused(value: &Value, token: Option<&str>) -> Refusal {
    check(value, token).expect_err(&format!("refused: {value}"))
}

#[test]
fn a_body_outside_the_projection_never_reaches_the_output() {
    let token = fake(&["github", "_pat_"].concat());
    let body = json!({
        "number": 7,
        "title": "Fix the thing",
        "head": { "sha": "abc123", "ref": "fix", "repo": { "private": true, "token": token } },
        "user": { "login": "octo", "email": at("octo", "gmail.com") },
        "labels": [
            { "name": "bug", "url": format!("https://x.test/?token={token}") },
            { "name": "p1", "id": 9 }
        ],
        "merged_by": null,
        "body": format!("{token} {}", at("octo", "gmail.com")),
    });
    let projection = Projection::Fields(vec![
        "number".into(),
        "head.sha".into(),
        "labels[].name".into(),
        "merged_by.login".into(),
        "missing.field".into(),
    ]);

    let step = step(
        "read the pull request",
        200,
        &[],
        body.to_string().as_bytes(),
        &projection,
    )
    .expect("the projection is scrubbed");

    assert_eq!(
        step.body,
        json!({
            "number": 7,
            "head": { "sha": "abc123" },
            "labels": [{ "name": "bug" }, { "name": "p1" }],
            "merged_by": null,
        })
    );
    let written = serde_json::to_string(&step).expect("a step serialises");
    assert!(!written.contains(&token), "{written}");
    assert!(!written.contains("gmail"), "{written}");
    assert!(!written.contains("private"), "{written}");
}

#[test]
fn a_projection_of_a_list_answer_keeps_each_items_declared_fields() {
    let body = json!([
        { "number": 1, "user": { "login": "a", "email": at("a", "gmail.com") } },
        { "number": 2, "user": { "login": "b", "email": at("b", "gmail.com") } }
    ]);
    let projection = Projection::Fields(vec!["[].number".into(), "[].user.login".into()]);

    let step = step("list", 200, &[], body.to_string().as_bytes(), &projection)
        .expect("the projection is scrubbed");

    assert_eq!(
        step.body,
        json!([
            { "number": 1, "user": { "login": "a" } },
            { "number": 2, "user": { "login": "b" } }
        ])
    );
}

#[test]
fn a_projected_field_that_holds_an_object_or_a_list_is_refused() {
    // A projection names fields, never a subtree: whatever a subtree holds would pass unread.
    let body = json!({ "head": { "sha": "abc", "token": "x" }, "labels": ["a"] });
    for path in ["head", "labels"] {
        let refusal = step(
            "s",
            200,
            &[],
            body.to_string().as_bytes(),
            &Projection::Fields(vec![path.into()]),
        )
        .expect_err(path);
        assert!(matches!(refusal.why, Why::Shape(_)), "{path}: {refusal}");
    }
}

#[test]
fn a_projected_path_that_meets_another_shape_is_refused() {
    let body = json!({ "head": "abc", "labels": { "name": "bug" } });
    for path in ["head.sha", "labels[].name", "[].number"] {
        let refusal = step(
            "s",
            200,
            &[],
            body.to_string().as_bytes(),
            &Projection::Fields(vec![path.into()]),
        )
        .expect_err(path);
        assert!(matches!(refusal.why, Why::Shape(_)), "{path}: {refusal}");
    }
}

#[test]
fn a_body_that_is_not_json_is_refused_and_an_empty_one_is_null() {
    let refusal =
        step("s", 200, &[], b"<html>Sign in</html>", &Projection::Whole).expect_err("not JSON");
    assert_eq!(refusal.why, Why::NotJson);

    let empty = step("s", 204, &[], b"", &Projection::Whole).expect("an empty body");
    assert_eq!(empty.body, Value::Null);
}

#[test]
fn only_the_allowlisted_headers_reach_the_output() {
    let token = fake(&["gh", "p_"].concat());
    let headers: Vec<(String, String)> = [
        ("authorization", format!("token {token}")),
        ("Cookie", "_gh_sess=abc; user_session=def".to_owned()),
        ("Set-Cookie", "logged_in=yes; Path=/".to_owned()),
        ("X-GitHub-Request-Id", "AB12:3C4D".to_owned()),
        ("content-type", "application/json; charset=utf-8".to_owned()),
        (
            "link",
            "<https://api.github.com/x?page=2>; rel=\"next\"".to_owned(),
        ),
        ("X-OAuth-Scopes", "repo, workflow".to_owned()),
        ("Location", "https://github.com/o/r".to_owned()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();

    let step = step("s", 200, &headers, b"{}", &Projection::Whole).expect("scrubbed");

    let names: Vec<&str> = step.headers.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["Content-Type", "Link", "Location", "X-OAuth-Scopes"]
    );
    let written = serde_json::to_string(&step).expect("a step serialises");
    for gone in [token.as_str(), "_gh_sess", "logged_in", "AB12"] {
        assert!(!written.contains(gone), "{gone}: {written}");
    }
}

#[test]
fn each_token_shape_is_refused_however_it_is_encoded() {
    for token in shapes() {
        for (how, text) in encodings(&token) {
            let refusal = refused(&json!({ "a": [{ "b": text }] }), None);
            assert!(
                matches!(refusal.why, Why::Token(_)) || by_its_header(how, &refusal),
                "{how} of {}…: {refusal}",
                &token[..6]
            );
            assert_eq!(refusal.at, "/a/0/b", "{how}");
        }
    }
}

#[test]
fn the_nightly_tokens_value_is_refused_however_it_is_encoded() {
    // A value in no known shape: only the nightly's own knowledge of it catches it.
    let token = "Qm9vbXNoYWthbGFrYWZvb2Jhcg1234";
    for (how, text) in encodings(token) {
        let refusal = refused(&json!({ "out": text }), Some(token));
        assert!(
            refusal.why == Why::NightlyToken || by_its_header(how, &refusal),
            "{how}: {refusal}"
        );
    }
    check(&json!({ "out": "nothing of it" }), Some(token)).expect("another value passes");
}

#[test]
fn a_signed_query_string_is_refused() {
    let urls = [
        // An Actions job log, as `logs` redirects to it.
        "https://productionresultssa1.blob.core.windows.net/actions-results/x/logs/job.txt?rscd=attachment&se=2026-12-04T10%3A00%3A00Z&sig=AbCdEf123%3D&sp=r&spr=https&sr=b&st=2026-12-04&sv=2021-12-02",
        "https://github-production-repository-file.s3.amazonaws.com/1/log.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAEXAMPLE&X-Amz-Signature=0a1b2c3d",
        "https://gitlab.com/api/v4/jobs/1/trace?private_token=abcdef",
        "https://pipelines.actions.githubusercontent.com/x/_apis/pipelines/1/runs/2/signedlogcontent/3?urlExpires=2026&urlSigningMethod=HMACV1&urlSignature=abc",
        "wss://x.test/socket?token=abc",
    ];
    for url in urls {
        for (how, text) in encodings(url) {
            let refusal = refused(&json!({ "Location": text }), None);
            assert!(
                matches!(refusal.why, Why::SignedUrl | Why::Token(_))
                    || by_its_header(how, &refusal),
                "{how} of {url}: {refusal}"
            );
        }
    }
}

#[test]
fn an_e_mail_address_that_is_not_a_noreply_one_is_refused() {
    for address in [
        at("octo", "gmail.com"),
        at("sam.smith+work", "corp.co.uk"),
        format!("https://{}/o/r.git", at("user:hunter2", "github.com")),
    ] {
        for (how, text) in encodings(&address) {
            let refusal = refused(&json!({ "commit": { "author": { "email": text } } }), None);
            assert!(
                refusal.why == Why::Email || by_its_header(how, &refusal),
                "{how} of {address}: {refusal}"
            );
        }
    }
}

#[test]
fn a_noreply_address_a_reserved_domain_and_an_ssh_remote_pass() {
    for text in [
        at("12345+octo", "users.noreply.github.com"),
        at("noreply", "github.com"),
        at("41898282+github-actions[bot]", "users.noreply.github.com"),
        at("octo-noreply", "users.noreply.gitlab.com"),
        at("no-reply", "gitlab.com"),
        // RFC 2606 and 6761 reserve these: no one can hold an address there.
        at("sam", "billing.example.org"),
        at("octocat", "example.invalid"),
        at("ci", "runner.test"),
        format!("{}:<owner>/<repo>.git", at("git", "github.com")),
        format!("{}:group/proj.git", at("git", "gitlab.com")),
    ] {
        check(&json!({ "email": text }), None).unwrap_or_else(|r| panic!("{text}: {r}"));
    }
}

#[test]
fn a_credential_header_is_refused_wherever_it_stands() {
    let token = "abcdefghij0123456789";
    let documents = [
        json!({ "headers": { "Authorization": "x" } }),
        json!({ "headers": { "cookie": "x" } }),
        json!({ "headers": { "Set-Cookie": "x" } }),
        json!({ "headers": { "PRIVATE-TOKEN": "x" } }),
        json!({ "request": "GET / HTTP/1.1\r\nAuthorization: token abc\r\n" }),
        json!({ "request": "Cookie: _gh_sess=abc" }),
        json!({ "note": format!("sent Bearer {token}") }),
        json!({ "note": STANDARD.encode(format!("Authorization: Basic {token}")) }),
    ];
    for document in documents {
        let refusal = refused(&document, None);
        assert_eq!(refusal.why, Why::CredentialHeader, "{document}");
    }
}

#[test]
fn a_refusal_names_where_and_why_and_never_the_value() {
    let token = fake(&["github", "_pat_"].concat());
    let refusal = refused(
        &json!({ "steps": [{ "body": { "x": token } }] }),
        Some(&token),
    );

    let shown = refusal.to_string();
    assert!(shown.contains("/steps/0/body/x"), "{shown}");
    assert!(!shown.contains(&token[..12]), "{shown}");
    let email = refused(&json!({ "e": at("octo", "gmail.com") }), None).to_string();
    assert!(
        !email.contains("octo") && !email.contains("gmail"),
        "{email}"
    );
}

#[test]
fn a_secret_in_a_key_is_refused_without_naming_the_key() {
    let token = fake(&["gh", "p_"].concat());
    let refusal = refused(&json!({ "a": { token.clone(): 1 } }), None);
    assert!(matches!(refusal.why, Why::Token(_)), "{refusal}");
    assert!(!refusal.to_string().contains(&token[..8]), "{refusal}");
}

fn capture_with(step: Value) -> Value {
    json!({
        "captured": {
            "date": "2026-12-04",
            "host": "api.github.com",
            "run_id": "123",
            "api_version": "2022-11-28"
        },
        "steps": [step]
    })
}

fn a_step() -> Value {
    json!({
        "step": "read",
        "status": 200,
        "headers": { "Content-Type": "application/json" },
        "body": { "number": 1 }
    })
}

#[test]
fn a_capture_in_its_shape_passes_and_reads_back() {
    let text = capture_with(a_step()).to_string();
    let capture = check_capture_text(&text, None).expect("a clean capture");
    assert_eq!(capture.steps[0].status, 200);
    let written = capture.to_checked_json(None).expect("it writes");
    assert_eq!(
        check_capture_text(&written, None).expect("it reads back"),
        capture
    );
}

#[test]
fn a_capture_with_a_field_outside_its_shape_is_refused() {
    let mut extra = a_step();
    extra["request_headers"] = json!({ "User-Agent": "gh" });
    let mut top = capture_with(a_step());
    top["notes"] = json!("x");
    let mut status = a_step();
    status["status"] = json!("200");
    for document in [capture_with(extra), top, capture_with(status), json!([])] {
        let refusal = check_capture_text(&document.to_string(), None).expect_err("refused");
        assert!(
            matches!(refusal.why, Why::Shape(_)),
            "{document}: {refusal}"
        );
    }
    let refusal = check_capture_text("{ not json", None).expect_err("refused");
    assert_eq!(refusal.why, Why::NotJson);
}

#[test]
fn a_capture_with_a_header_outside_the_allowlist_is_refused() {
    for name in ["X-GitHub-Request-Id", "content-type", "Authorization"] {
        let mut step = a_step();
        step["headers"] = json!({ name: "x" });
        let refusal = check_capture_text(&capture_with(step).to_string(), None).expect_err(name);
        assert!(
            matches!(refusal.why, Why::Shape(_) | Why::CredentialHeader),
            "{name}: {refusal}"
        );
    }
}

#[test]
fn a_capture_is_written_only_when_it_passes_the_check() {
    let token = "Qm9vbXNoYWthbGFrYWZvb2Jhcg1234";
    let mut step = a_step();
    step["body"] = json!({ "log": format!("https://x.test/?sig={token}") });
    let capture: Capture = serde_json::from_value(capture_with(step)).expect("a capture's shape");

    let refusal = capture.to_checked_json(Some(token)).expect_err("refused");
    assert!(
        matches!(refusal.why, Why::NightlyToken | Why::SignedUrl),
        "{refusal}"
    );
}

/// A tree laid out as the repository is, with one clean file in each corpus.
fn a_tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a temporary folder");
    let write = |path: &str, text: &str| {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
        std::fs::write(path, text).expect("written");
    };
    write(&format!("{CAPTURES}/README.md"), "# Captures\n");
    write(
        &format!("{CAPTURES}/github/pr-lifecycle.json"),
        &capture_with(a_step()).to_string(),
    );
    write(
        &format!("{CLIENT_CAPTURES}/gh.json"),
        r#"[{"command": "gh pr list", "variables": {}, "query": "{ viewer { login } }"}]"#,
    );
    write(&format!("{CLIENT_CAPTURES}/README.md"), "# Documents\n");
    write(
        &format!("{RECORDINGS}/github/about.json"),
        r#"{"source": "docs", "exchanges": [{"reply": {"code": 0, "out": "{\"id\": 7}"}}]}"#,
    );
    write(
        &format!("{RECORDINGS}/live.rs"),
        "// code, not a recording\n",
    );
    root
}

fn plant(root: &Path, path: &str, text: &str) -> PathBuf {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
    std::fs::write(&path, text).expect("written");
    path
}

#[test]
fn a_clean_tree_passes() {
    let root = a_tree();
    let checked = check_tree(root.path());
    assert_eq!(checked.refused, Vec::<String>::new());
    assert_eq!(checked.files, [2, 2, 1]);
}

#[test]
fn a_planted_secret_in_any_corpus_fails_the_tree_check() {
    let pat = fake(&["github", "_pat_"].concat());
    let log = "https://results.blob.core.windows.net/logs/1.txt?sv=2021&sig=AbC%3D";
    let plants = [
        (format!("{CAPTURES}/github/planted.json"), {
            let mut step = a_step();
            step["body"] = json!({ "title": pat.clone() });
            capture_with(step).to_string()
        }),
        (format!("{CAPTURES}/github/planted.json"), {
            let mut step = a_step();
            step["body"] = json!({ "author": { "email": at("sam", "corp.co.uk") } });
            capture_with(step).to_string()
        }),
        (format!("{CAPTURES}/github/planted.json"), {
            let mut step = a_step();
            step["headers"] = json!({ "Location": log });
            capture_with(step).to_string()
        }),
        (format!("{CAPTURES}/notes.txt"), "nothing secret".to_owned()),
        (format!("{CAPTURES}/README.md"), format!("see {pat}")),
        (
            format!("{CLIENT_CAPTURES}/gh-planted.json"),
            json!([{ "command": "gh", "variables": { "t": STANDARD.encode(&pat) }, "query": "q" }])
                .to_string(),
        ),
        (
            format!("{CLIENT_CAPTURES}/README.md"),
            format!("mail {}", at("sam", "corp.co.uk")),
        ),
        (
            format!("{RECORDINGS}/gitlab/planted.json"),
            json!({ "exchanges": [{ "reply": { "out": json!({ "web_url": log }).to_string() } }] })
                .to_string(),
        ),
        (format!("{RECORDINGS}/gitlab/broken.json"), "{".to_owned()),
    ];
    for (path, text) in plants {
        let root = a_tree();
        plant(root.path(), &path, &text);

        let checked = check_tree(root.path());

        assert_eq!(checked.refused.len(), 1, "{path}: {:?}", checked.refused);
        assert!(
            checked.refused[0].starts_with(&path),
            "{:?}",
            checked.refused
        );
        assert!(
            !checked.refused[0].contains(&pat[..12]),
            "{:?}",
            checked.refused
        );
    }
}

/// The PR test (spec-verified-forge §4.1, #8836): every committed capture, every client capture
/// and every contract recording passes the check. A capture lands only through it.
#[test]
fn no_capture_client_capture_or_contract_recording_holds_a_secret() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    let checked = check_tree(&root);

    assert_eq!(
        checked.refused,
        Vec::<String>::new(),
        "a file a capture's check refuses: scrub it, never relax the check"
    );
    // A corpus that moved would be checked as empty: each one is where the check reads it.
    assert!(
        checked.files[1] > 0,
        "no client capture under {CLIENT_CAPTURES}"
    );
    assert!(
        checked.files[2] > 100,
        "the contract recordings under {RECORDINGS}"
    );
}
