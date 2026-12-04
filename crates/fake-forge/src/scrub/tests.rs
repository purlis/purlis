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

/// `text` cut into lines of `width` columns, as GitHub's contents API (60) and MIME (76) wrap
/// base64.
fn wrapped(text: &str, width: usize, newline: &str) -> String {
    text.as_bytes()
        .chunks(width)
        .map(|line| std::str::from_utf8(line).expect("base64 is ASCII"))
        .collect::<Vec<_>>()
        .join(newline)
}

/// A file as the contents API answers it: base64, wrapped at 60 columns, with the value starting
/// at byte `at` of the file so it straddles a line.
fn in_a_file(value: &str, at: usize) -> String {
    let file = format!(
        "{} {value}\nthe rest of the file, more text\n",
        "x".repeat(at)
    );
    wrapped(&STANDARD.encode(file), 60, "\n") + "\n"
}

/// The ways a value reaches a transcript: as it is, base64'd (both alphabets, and wrapped as the
/// contents API wraps it), URL-encoded, in a `Basic` header's pair, and inside a JSON document
/// held as a string.
fn encodings(value: &str) -> Vec<(&'static str, String)> {
    vec![
        ("wrapped base64", in_a_file(value, 42)),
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
    let written = step.value().to_string();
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
    let written = step.value().to_string();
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
                matches!(refusal.why, Why::Email | Why::UrlCredential)
                    || by_its_header(how, &refusal),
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
    let written = capture.to_blessed_json().expect("it writes");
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
    assert!(capture.to_blessed_json().is_err(), "bless refuses it too");

    let refusal = capture.to_checked_json(token).expect_err("refused");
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
    write(&format!("{RECORDINGS}/README.md"), "# Recordings\n");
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
    assert!(checked.files[0] > 0, "the captures folder {CAPTURES}");
    assert!(
        checked.files[1] > 0,
        "no client capture under {CLIENT_CAPTURES}"
    );
    assert!(
        checked.files[2] > 100,
        "the contract recordings under {RECORDINGS}"
    );
}

// Round 2 (#8836 review): one test per finding, each seen red on 6677b757 first.

/// A JWT, put together at run time: a header, a payload and a signature.
fn a_jwt() -> String {
    format!(
        "{}.{}.{}",
        URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT","kid":"abc"}"#),
        URL_SAFE_NO_PAD.encode(
            r#"{"iss":"https://token.actions.githubusercontent.com","sub":"repo:o/r:ref:refs/heads/main","exp":1}"#
        ),
        URL_SAFE_NO_PAD.encode([7_u8; 64]),
    )
}

fn passes(text: &str) {
    check(&json!({ "t": text }), None).unwrap_or_else(|r| panic!("{text:?}: {r}"));
}

fn refuses(text: &str, token: Option<&str>) -> Refusal {
    check(&json!({ "t": text }), token).expect_err(&format!("refused: {text:?}"))
}

#[test]
fn a_secret_in_line_wrapped_base64_is_refused_wherever_the_lines_break() {
    let mail = at("alice.smith", "realcorp.io");
    for secret in shapes().into_iter().chain([mail]) {
        for start in [37, 39, 41, 42, 43] {
            // The contents API's 60 columns, and MIME's 76 with CRLF.
            let file = format!("{} {secret} tail tail tail\n", "x".repeat(start));
            for content in [
                in_a_file(&secret, start),
                // Glued to the text before it, as the reviewer's probe put it.
                wrapped(
                    &STANDARD.encode(format!("{}{secret}\n", "x".repeat(start))),
                    60,
                    "\n",
                ),
                wrapped(&STANDARD.encode(&file), 76, "\r\n"),
                wrapped(&STANDARD.encode(&file), 60, " "),
            ] {
                let refusal = check(&json!({ "content": content }), None)
                    .expect_err(&format!("{}… at {start}", &secret[..4]));
                assert!(
                    matches!(refusal.why, Why::Token(_) | Why::Email),
                    "{refusal}"
                );
            }
        }
    }
    let token = "Qm9vbXNoYWthbGFrYWZvb2Jhcg1234";
    for start in [37, 39, 41, 42, 43] {
        let refusal = refuses(&in_a_file(token, start), Some(token));
        assert_eq!(refusal.why, Why::NightlyToken, "at {start}");
    }
}

#[test]
fn base64_behind_a_separator_of_its_own_alphabet_is_refused() {
    let mail = at("alice.smith", "realcorp.io");
    for secret in shapes().into_iter().chain([mail]) {
        for encoded in [STANDARD.encode(&secret), URL_SAFE_NO_PAD.encode(&secret)] {
            for text in [
                format!("blob_{encoded}"),
                format!("id-{encoded}"),
                format!("refs/{encoded}"),
                format!("https://h.test/cb/{encoded}"),
                format!("a_b-c/{encoded}"),
            ] {
                let refusal = refuses(&text, None);
                assert!(
                    matches!(refusal.why, Why::Token(_) | Why::Email),
                    "{}…: {refusal}",
                    &text[..6]
                );
            }
        }
    }
}

#[test]
fn a_value_under_a_key_that_names_a_secret_is_refused_whatever_its_shape() {
    for key in [
        "token",
        "Runner_Token",
        "password",
        "db_passwd",
        "client_secret",
        "SECRET",
        "ssh_private_key",
        "credential",
        "private_token",
    ] {
        let refusal = refused(&json!({ "a": { key: "correct horse battery" } }), None);
        assert_eq!(refusal.why, Why::SecretKey, "{key}");
        assert_eq!(refusal.at, "/a", "{key}");
    }
    for fine in [
        json!({ "token": null }),
        json!({ "token_type": "bearer" }),
        json!({ "tokens": 3 }),
        json!({ "token": { "expires_at": "2026" } }),
        // A fixture's stand-in, as the contract recordings of an installation token hold it.
        json!({ "token": "minted-for-api-and-web" }),
        // An empty value holds nothing: GitHub's repository answer has `temp_clone_token: ""`.
        json!({ "token": "" }),
    ] {
        check(&fine, None).unwrap_or_else(|r| panic!("{fine}: {r}"));
    }
    for value in [
        "opaque",
        "xYz1AbC2dEf3GhI4jKl5",
        "0123456789abcdef",
        "for-api-2",
    ] {
        let refusal = refused(&json!({ "token": value }), None);
        assert_eq!(refusal.why, Why::SecretKey, "{value:?}");
    }
    // GitLab's runner registration token, which has no `gl` prefix.
    let runner = fake(&["GR", "1348941"].concat());
    assert!(matches!(refuses(&runner, None).why, Why::Token(_)));
}

#[test]
fn an_address_in_any_script_or_with_any_legal_symbol_is_refused() {
    for address in [
        at("ren\u{e9}", "realcorp.io"),
        at("\u{3b1}\u{3bb}\u{3af}\u{3ba}\u{3b7}", "realcorp.io"),
        at("bob", "m\u{fc}ller.de"),
        at("bob!", "realcorp.io"),
        at("o'brien", "realcorp.io"),
        at("a{b}", "realcorp.io"),
    ] {
        assert_eq!(refuses(&address, None).why, Why::Email, "{address}");
    }
}

#[test]
fn a_jwt_is_refused() {
    let jwt = a_jwt();
    for text in [
        jwt.clone(),
        format!("https://private-user-images.githubusercontent.com/1/2-3.png?jwt={jwt}"),
    ] {
        let refusal = refuses(&text, None);
        assert!(
            matches!(refusal.why, Why::Token(_) | Why::SignedUrl),
            "{refusal}"
        );
    }
    assert_eq!(
        refuses("https://h.test/a.png?jwt=x", None).why,
        Why::SignedUrl
    );
}

/// `Serialize`, asked of a type: the inherent constant wins when the bound holds, the trait's
/// otherwise.
struct Probe<T>(std::marker::PhantomData<T>);
trait NotSerialised {
    const SERIALISES: bool = false;
}
impl<T> NotSerialised for Probe<T> {}
impl<T: serde::Serialize> Probe<T> {
    #[allow(dead_code)]
    const SERIALISES: bool = true;
}

#[test]
fn a_capture_is_serialised_only_through_the_check() {
    // No `Serialize` on a capture's types: `to_checked_json` is the only way one becomes text.
    assert!(
        !std::hint::black_box(Probe::<Capture>::SERIALISES),
        "Capture"
    );
    assert!(
        !std::hint::black_box(Probe::<Captured>::SERIALISES),
        "Captured"
    );
    assert!(!std::hint::black_box(Probe::<Step>::SERIALISES), "Step");
}

#[test]
fn a_duplicate_key_cannot_hide_a_secret_from_the_check() {
    let token = fake(&["gh", "p_"].concat());
    let text = format!(
        r#"{{"captured":{{"date":"d","host":"h","run_id":"1","api_version":"v"}},"steps":[{{"step":"s","status":200,"headers":{{}},"body":"{token}","body":null}}]}}"#
    );
    let refusal = check_capture_text(&text, None).expect_err("refused");
    assert_eq!(refusal.why, Why::DuplicateKey, "{refusal}");
}

#[test]
fn a_credential_in_a_query_is_refused() {
    // The session cookie put together at run time, as the tokens are.
    let session = format!(
        "{}=0123456789abcdef0123456789abcdef; path=/",
        ["_gitlab", "_session"].concat()
    );
    for text in [
        "https://h.test/cb?code=0123456789abcdef0123&state=x",
        "https://h.test/t?client_id=a&client_secret=0123456789abcdef",
        "https://h.test/t?username=a&password=hunter2hunter2",
        "https://h.test/t?key=AAAABBBBCCCCDDDD",
        &session,
    ] {
        assert_eq!(refuses(text, None).why, Why::SignedUrl, "{text}");
    }
}

#[test]
fn a_url_that_holds_a_password_is_refused() {
    for userinfo in [
        "deploy:S3cr3t-pa$$",
        "deploy:S3cr3tpass",
        "hunter2secret:git",
    ] {
        let url = format!("https://{}/g/p.git", at(userinfo, "gitlab.example.com"));
        assert_eq!(refuses(&url, None).why, Why::UrlCredential, "{userinfo}");
    }
}

#[test]
fn only_a_true_noreply_a_reserved_tld_or_a_remote_with_a_path_passes() {
    for text in [
        at("alice", "noreply.realcorp.io"),
        format!("{} is the admin", at("git", "realcorp.io:")),
        format!("{} is the admin", at("git", "realcorp.io")),
        format!("write {}", at("alice", "realcorp.io.test")),
        at("alice", "realcorp.com.example"),
    ] {
        assert_eq!(refuses(&text, None).why, Why::Email, "{text}");
    }
}

#[test]
fn what_is_still_encoded_past_the_depth_or_in_another_encoding_is_refused() {
    let token = fake(&["gh", "p_"].concat());
    let mut five = token.clone();
    for _ in 0..5 {
        five = STANDARD.encode(&five);
    }
    let hex: String = token.bytes().map(|b| format!("{b:02x}")).collect();
    let deep = json!({ "a": json!({ "b": json!({ "c": json!({ "d": json!({ "e": 1 }).to_string() }).to_string() }).to_string() }).to_string() }).to_string();
    for text in [five, hex, format!("{{\"inner\": {deep}}}")] {
        let refusal = refuses(&text, None);
        assert!(
            matches!(refusal.why, Why::Token(_) | Why::TooDeep),
            "{refusal}"
        );
    }
    for text in [
        "alice&#64;realcorp.io".to_owned(),
        "alice&#x40;realcorp.io".to_owned(),
        // A JSON escape inside text that is not JSON as a whole.
        format!(
            r#"log: {{"email":"alice{}realcorp.io"}} done"#,
            ["\\", "u0040"].concat()
        ),
    ] {
        assert_eq!(refuses(&text, None).why, Why::Email, "{text}");
    }
    // A part of the nightly token, as long as twelve characters, is the token.
    let nightly = "Qm9vbXNoYWthbGFrYWZvb2Jhcg1234";
    for part in [&nightly[..12], &nightly[9..21], &nightly[18..]] {
        assert_eq!(
            refuses(part, Some(nightly)).why,
            Why::NightlyToken,
            "{part}"
        );
    }
    check(&json!({ "t": &nightly[..11] }), Some(nightly)).expect("eleven characters pass");
}

#[test]
fn a_short_or_glued_gitlab_token_is_refused() {
    let body = "Zx9Q2mVb7Lk4Rt8Yw1Nc6Hp3Jd5Fs0Ga2Ue";
    for text in [
        format!("{}{}", ["gl", "rt-"].concat(), &body[..10]),
        format!("x_{}{body}", ["gl", "cbt-"].concat()),
        format!("{}{}", ["gl", "dt-"].concat(), &body[..4]),
    ] {
        assert!(
            matches!(refuses(&text, None).why, Why::Token(_)),
            "{}",
            &text[..6]
        );
    }
}

#[test]
fn a_stray_file_among_the_recordings_or_a_missing_corpus_fails_the_tree_check() {
    let root = a_tree();
    plant(root.path(), &format!("{RECORDINGS}/github/dump.txt"), "x");
    let checked = check_tree(root.path());
    assert_eq!(checked.refused.len(), 1, "{:?}", checked.refused);
    assert!(
        checked.refused[0].contains("dump.txt"),
        "{:?}",
        checked.refused
    );

    for corpus in [CAPTURES, CLIENT_CAPTURES, RECORDINGS] {
        let root = a_tree();
        std::fs::remove_dir_all(root.path().join(corpus)).expect("removed");
        let checked = check_tree(root.path());
        assert!(
            checked.refused.iter().any(|line| line.starts_with(corpus)),
            "{corpus}: {:?}",
            checked.refused
        );
    }
}

#[test]
fn bearer_and_basic_in_prose_pass() {
    for text in [
        "Update the basic settings of the repository",
        "This covers basic authentication flows",
        "bearer capabilities are described below",
        "Basic Settings",
    ] {
        passes(text);
    }
    assert_eq!(
        refuses("Bearer abcdefghij0123456789", None).why,
        Why::CredentialHeader
    );
}

#[test]
fn a_header_named_in_prose_passes() {
    for text in [
        "Authorization: required for this endpoint",
        "Set the Cookie: header yourself",
        "PRIVATE-TOKEN: <your_access_token>",
    ] {
        passes(text);
    }
    for text in ["Authorization: token abc", "Cookie: _gh_sess=abc"] {
        assert_eq!(refuses(text, None).why, Why::CredentialHeader, "{text}");
    }
}

#[test]
fn a_word_that_holds_a_token_prefix_passes() {
    for text in [
        "she laughs_at the test",
        "weighs_in_kg",
        "the HIGHS_AND_LOWS",
        "SOUGHS_",
    ] {
        passes(text);
    }
    // A whole token glued to a word is still one.
    for token in shapes() {
        let glued = format!("laughs{token}");
        assert!(
            matches!(refuses(&glued, None).why, Why::Token(_)),
            "{}",
            &token[..4]
        );
    }
}

#[test]
fn a_name_that_looks_like_an_address_passes() {
    for text in [
        at("logo", "2x.png"),
        format!("uses: {}", at("actions/checkout", "v4.1.7")),
        format!(
            "Bump {} to {}",
            at("react", "18.2.0"),
            at("react", "18.3.1")
        ),
        format!("ssh://{}/purlis-fixture/api.git", at("git", "gitlab.com")),
        format!("{}:purlis-fixture/api.git", at("git", "github.com")),
        format!(
            "Co-authored-by: dependabot[bot] <{}>",
            at("49699333+dependabot[bot]", "users.noreply.github.com")
        ),
    ] {
        passes(&text);
    }
}

#[test]
fn a_parameter_named_like_a_signature_passes() {
    for text in [
        "<https://gitlab.com/api/v4/projects/1/issues?id=1&order_by=id&page_token=abc&pagination=keyset&per_page=20>; rel=\"next\"",
        "<https://gitlab.com/api/v4/projects?pagination=keyset&cursor=eyJpZCI6IjEyMyIsIl9rZCI6Im4ifQ%3D%3D>; rel=\"next\"",
        "<https://api.github.com/repositories/1/pulls?state=open&per_page=100&page=2>; rel=\"next\"",
        "https://github.com/login/oauth/authorize?client_id=abc&state=xyz",
        "The design=flat parameter",
        "The commit signature=verified state",
        "query($token: String!) { viewer { login } }",
        "mutation { createToken(input: {token: \"x\"}) }",
        "9fceb02d0ae598e95dc970b74767f19372d61af8",
        "PR_kwDOAbCdEf5Xyz12",
        "Y3Vyc29yOnYyOpK5MjAyNi0xMi0wNFQwMDowMDowMFrOAAE=",
        "task-management-improvements-2026",
        "shelf_life_expectancy_days",
    ] {
        passes(text);
    }
}

// Round 3 (#8836 re-review): one test per finding, each seen red on 7d1f9560 first.

/// A seeded xorshift, so a noise test reads the same values on every run.
/// How many of each random value the noise test reads.
const NOISE: usize = 20_000;

struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick(&mut self, set: &[u8], n: usize) -> String {
        (0..n)
            .map(|_| char::from(set[usize::try_from(self.next() >> 24).expect("fits") % set.len()]))
            .collect()
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next().to_le_bytes()[3]).collect()
    }
}

#[test]
fn clean_random_values_and_a_binary_blob_are_never_refused() {
    let mut rng = Seeded(0x9E37_79B9_7F4A_7C15);
    let hex = b"0123456789abcdef";
    let id = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut refused = Vec::new();
    for _ in 0..NOISE {
        for value in [rng.pick(hex, 40), rng.pick(hex, 64), rng.pick(id, 24)] {
            if let Err(refusal) = check(&json!({ "v": value }), None) {
                refused.push(format!("{value}: {refusal}"));
            }
        }
    }
    // A binary file as the contents API answers it, and the same bytes unwrapped.
    let blob = STANDARD.encode(rng.bytes(1 << 20));
    for content in [wrapped(&blob, 60, "\n"), blob] {
        if let Err(refusal) = check(&json!({ "content": content, "encoding": "base64" }), None) {
            refused.push(format!("a binary blob: {refusal}"));
        }
    }
    assert_eq!(refused, Vec::<String>::new());
}

#[test]
fn a_forge_token_glued_to_a_word_is_refused_from_twenty_characters() {
    let body = "Zx9Q2mVb7Lk4Rt8Yw1Nc6Hp3Jd5Fs0Ga2Ue";
    let ghp = fake(&["gh", "p_"].concat());
    for text in [
        format!("x{}{}", ["gl", "pat-"].concat(), &body[..20]),
        format!("x{}{}", ["GR", "1348941"].concat(), &body[..20]),
        format!("x{}", &ghp[..24]),
        format!("x{}", &ghp[..33]),
        format!("TOKEN{}", &ghp[..24]),
    ] {
        assert!(
            matches!(refuses(&text, None).why, Why::Token(_)),
            "{}",
            &text[..7]
        );
    }
}

#[test]
fn a_query_parameter_named_like_a_token_is_refused_but_a_page_token_passes() {
    let value = "xYz91AbC2dEf3GhI4jKl";
    for name in [
        "feed_token",
        "rss_token",
        "job_token",
        "oauth_token",
        "registration_token",
        "authenticity_token",
        "runner_token",
        "X-Amz-Security-Token",
        "api_key",
        "apikey",
        "passwd",
    ] {
        let url = format!("https://h.test/p?x=1&{name}={value}");
        assert_eq!(refuses(&url, None).why, Why::SignedUrl, "{name}");
    }
    for text in [
        format!("a=1\ntoken={value}\n"),
        "login with password=hunter2hunter2 please".to_owned(),
    ] {
        assert_eq!(refuses(&text, None).why, Why::SignedUrl, "{text}");
    }
    for name in ["page_token", "next_page_token", "continuation_token"] {
        passes(&format!("https://h.test/p?x=1&{name}={value}"));
    }
}

#[test]
fn an_empty_or_placeholder_value_under_a_telling_key_passes() {
    for fine in [
        json!({ "id": 1, "temp_clone_token": "" }),
        json!({ "next_page_token": "" }),
        json!({ "variables": { "token": "$TOKEN" } }),
        json!({ "has_secret": "false" }),
    ] {
        check(&fine, None).unwrap_or_else(|r| panic!("{fine}: {r}"));
    }
}

#[test]
fn a_local_url_beside_a_remote_is_no_url_password() {
    passes(r#"{"url":"http://localhost:3000","remote":"git@github.com:o/r.git"}"#);
    passes("see http://localhost:8080,cc:@octocat");
    passes("proxy=http://127.0.0.1:8080;owner=@purlis-fixture");
}

#[test]
fn an_escape_deep_in_a_document_costs_no_layer_for_the_rest() {
    let three =
        json!({ "b": json!({ "c": json!({ "d": "a%20b" }).to_string() }).to_string() }).to_string();
    let four = json!({ "a": three.clone() }).to_string();
    let entity =
        json!({ "a": json!({ "b": json!({ "c": json!({ "d": "a&amp;b" }).to_string() }).to_string() }).to_string() })
            .to_string();
    for text in [three, four, entity] {
        passes(&text);
    }
}

#[test]
fn a_secret_under_a_telling_key_in_a_list_an_object_or_a_fragment_is_refused() {
    let opaque = "AABBCCDDEEFFGGHHIIJJKKLLMMNNO";
    for value in [
        json!({ "tokens": [opaque] }),
        json!({ "token": { "value": opaque } }),
        json!({ "api_key": opaque }),
        json!({ "secret_key": opaque }),
        json!({ "token_value": opaque }),
        json!(format!(r#"reply {{"token":"{opaque}"}} ok"#)),
    ] {
        assert_eq!(refused(&value, None).why, Why::SecretKey, "{value}");
    }
}

#[test]
fn a_duplicate_key_is_refused_whatever_its_first_value() {
    let token = fake(&["gh", "p_"].concat());
    let head = r#"{"captured":{"date":"d","host":"h","run_id":"1","api_version":"v"},"steps":[{"step":"s","status":200,"headers":{},"#;
    for body in [
        format!(r#""body":"{}","body":null"#, STANDARD.encode(&token)),
        r#""body":{"token":"AABBCCDDEEFFGGHHIIJJKKLLMMNNO","token":null}"#.to_owned(),
        r#""body":{"a":1,"a":1}"#.to_owned(),
    ] {
        let text = format!("{head}{body}}}]}}");
        check_capture_text(&text, None).expect_err(&body);
    }
    // Inside a string that holds a JSON document, too.
    let inner = r#"{"token":"AABBCCDDEEFFGGHHIIJJKKLLMMNNO","token":null}"#;
    refuses(inner, None);
}

#[test]
fn base64_wrapped_by_an_escape_a_quote_or_a_mail_quote_and_hex_with_colons_are_refused() {
    let token = fake(&["gh", "p_"].concat());
    let file = format!(
        "{}{token}\nrest of the file, some more text here\n",
        "x".repeat(43)
    );
    let b64 = STANDARD.encode(&file);
    for text in [
        format!(r#"log: {{"content":"{}"}} end"#, wrapped(&b64, 60, "\\n")),
        wrapped(&b64, 60, "\" +\n  \""),
        wrapped(&b64, 60, "\n> "),
        token
            .bytes()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":"),
    ] {
        assert!(
            matches!(refuses(&text, None).why, Why::Token(_)),
            "{}",
            &text[..12]
        );
    }
}

#[test]
fn a_commit_authors_host_a_lookalike_noreply_and_an_odd_local_part_are_refused() {
    for text in [
        at("jane.doe", "Janes-MacBook-Pro.local"),
        at("jdoe", "build7.corp.internal"),
        format!("pushed to {}", at("user", "host.docker.internal")),
        at("noreplyjane", "realcorp.io"),
        at("jane", "realcorp.io.2"),
        format!("reach {} was the year", at("jane", "realcorp.io.2026")),
        at("\"jane doe\"", "realcorp.io"),
        at("jane=", "realcorp.io"),
        "jane\u{ff20}realcorp.io".to_owned(),
    ] {
        assert_eq!(refuses(&text, None).why, Why::Email, "{text}");
    }
}

#[test]
fn a_code_or_key_parameter_shorter_than_eight_characters_passes() {
    for text in [
        "https://gitlab.com/api/v4/projects?search=a&key=value",
        "https://github.com/login/device?code=",
        "Use `?code=...` from the callback",
    ] {
        passes(text);
    }
    assert_eq!(
        refuses("https://h.test/t?key=AAAABBBB", None).why,
        Why::SignedUrl
    );
}

// #8948 (the A6a review's follow-ups): one test per item, each seen red on 9ea6da59 first.

#[test]
fn an_address_with_a_suffix_glued_after_its_tld_is_refused() {
    let mail = at("jane", "realcorp.io");
    for text in [
        format!("{mail}-notes"),
        format!("fix/{mail}-2"),
        format!("{mail}2"),
    ] {
        assert_eq!(refuses(&text, None).why, Why::Email, "{text}");
    }
    // A version or a digest after an `@` is still no address, nor is a reserved one glued.
    for text in [
        at("lib", "1.4.beta2"),
        at("pkg", "2.0.0-rc1"),
        at("blob", "objects.deadbeef0123"),
        at("jane", "realcorp.example-notes"),
        format!("{}-notes", at("jane", "example.com")),
    ] {
        passes(&text);
    }
}

#[test]
fn nested_percent_escapes_are_read_in_linear_time() {
    // `%25` decodes to `%`, so each reading peels one `%25` off a 100 KB run of them.
    let text = format!("%{}41", "25".repeat(50_000));
    let started = std::time::Instant::now();
    assert_eq!(refuses(&text, None).why, Why::TooDeep);
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(20), "took {took:?}");
}

#[test]
fn a_query_credential_after_a_quote_an_apostrophe_or_a_bracket_is_refused() {
    let value = "xYz91AbC2dEf3GhI4jKl";
    for text in [
        format!(r#"curl -d "token={value}" https://h.test/"#),
        format!("requests.post(url, data='api_key={value}')"),
        format!("open(sig={value})"),
    ] {
        assert_eq!(refuses(&text, None).why, Why::SignedUrl, "{text}");
    }
}

#[test]
fn a_secret_under_a_single_quoted_yaml_or_nested_plaintext_key_is_refused() {
    let opaque = "AABBCCDDEEFFGGHHIIJJKKLLMMNNO";
    let hex = format!("${}", "DEADBEEF0123456789ABCDEF");
    for value in [
        json!(format!("got {{'token': '{opaque}'}} back")),
        json!("deploy:\n  api_token: xYz91AbC2dEf3GhI4jKl\n"),
        json!("- client_secret: \"xYz91AbC2dEf3GhI4jKl\"  # set"),
        json!({ "secret": { "plaintext": opaque } }),
        json!({ "token": { "data": { "plaintext": opaque } } }),
        json!({ "token": hex }),
        json!({ "token": "$A1B2C3D4E5F6A7B8" }),
    ] {
        assert_eq!(refused(&value, None).why, Why::SecretKey, "{value}");
    }
    for fine in [
        json!({ "token": { "scopes": ["repo"], "expires_at": "2026-01-01" } }),
        json!({ "token": "$GH_TOKEN_2" }),
        json!("token: required for this endpoint"),
        json!("env:\n  GH_TOKEN: ${{ secrets.GH_TOKEN }}\n  api_token: minted-for-api\n"),
        json!("It's the 'token': 'it' of the docs"),
    ] {
        check(&fine, None).unwrap_or_else(|r| panic!("{fine}: {r}"));
    }
}
