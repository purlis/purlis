// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The fixture forge, fetched from by a real git over https and asked by a plain TLS client: one
//! test per behaviour, each switch seen both ways.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fixture_forge::{Forge, Options, Repository};
use purlis_core::forge::fetchaddress::FetchAddress;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, ServerName};

/// What a git run printed, and whether it ended well.
#[derive(Debug)]
struct Ran {
    ok: bool,
    err: String,
}

/// `git <args>` in `dir`, reading no configuration but what the arguments give.
fn git(dir: &Path, args: &[&str]) -> Ran {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git runs");
    Ran {
        ok: out.status.success(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A fresh repository on this machine that fetched `oid` from `url`, trusting `ca_file`, with
/// `extra` configuration; whether it now holds the commit.
fn fetch(url: &str, ca_file: Option<&Path>, oid: &str, extra: &[&str]) -> (Ran, bool) {
    let into = tempfile::tempdir().unwrap();
    assert!(git(into.path(), &["init", "--quiet"]).ok);
    let ca = ca_file.map(|file| format!("http.sslCAInfo={}", file.display()));
    let mut args = Vec::new();
    if let Some(ca) = &ca {
        args.extend(["-c", ca.as_str()]);
    }
    for setting in extra {
        args.extend(["-c", setting]);
    }
    args.extend(["fetch", "--no-tags", "--no-write-fetch-head", url, oid]);
    let ran = git(into.path(), &args);
    let held = git(
        into.path(),
        &["cat-file", "-e", &format!("{oid}^{{commit}}")],
    )
    .ok;
    (ran, held)
}

/// A forge holding `acme/app` with two commits on `main`; the repository and the older commit.
fn forge_with_history() -> (Forge, Repository, String) {
    let forge = Forge::start();
    let app = forge.repository("acme/app");
    let older = app.commit("main", "first");
    app.commit("main", "second");
    (forge, app, older)
}

/// `request` sent over TLS to `at`, trusting only `ca_pem`, as `localhost`; the whole answer.
fn exchange(ca_pem: &str, at: SocketAddr, request: &[u8]) -> String {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(ca_pem.as_bytes()).unwrap())
        .unwrap();
    let config =
        rustls::ClientConfig::builder_with_provider(Arc::new(fixture_forge::ring_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
    let connection =
        rustls::ClientConnection::new(Arc::new(config), ServerName::try_from("localhost").unwrap())
            .unwrap();
    let socket = TcpStream::connect(at).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, socket);
    tls.write_all(request).unwrap();
    let mut answer = Vec::new();
    let _ = tls.read_to_end(&mut answer);
    String::from_utf8_lossy(&answer).into_owned()
}

/// `GET <target>` from `at`, trusting only `ca_pem`; the answer's head.
fn get_at(ca_pem: &str, at: SocketAddr, target: &str) -> String {
    let request = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    exchange(ca_pem, at, request.as_bytes())
        .split("\r\n\r\n")
        .next()
        .unwrap_or_default()
        .to_string()
}

/// `GET <target>` over TLS trusting only the forge's CA; the answer's head.
fn get(forge: &Forge, target: &str) -> String {
    get_at(forge.ca_pem(), forge.listening(), target)
}

const ADVERTISEMENT: &str = "/acme/app.git/info/refs?service=git-upload-pack";

#[test]
fn the_fixture_forge_serves_a_fetch_by_exact_oid() {
    let (forge, app, older) = forge_with_history();
    // Through the checked address only a fenced (test) build can make, and its CA alone.
    let address = FetchAddress::fixture(&forge.url(&app), forge.ca_pem())
        .expect("the fixture forge's address");
    assert_eq!(address.host(), "localhost");
    let ca = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(ca.path(), address.ca().expect("the fixture forge's CA")).unwrap();

    let (ran, held) = fetch(address.url(), Some(ca.path()), &older, &[]);
    assert!(ran.ok, "{ran:?}");
    assert!(held, "the commit asked for by its oid is held");
}

#[test]
fn the_fixture_forge_is_trusted_only_by_a_client_given_its_ca() {
    let (forge, app, older) = forge_with_history();
    let (ran, held) = fetch(&forge.url(&app), None, &older, &[]);
    assert!(!ran.ok && !held, "a client without its CA fetched: {ran:?}");
    assert!(
        forge
            .requests()
            .iter()
            .all(|request| !request.starts_with("POST")),
        "no fetch was served to it: {:?}",
        forge.requests()
    );
}

#[test]
fn the_fixture_forge_refuses_an_oid_it_is_switched_to_refuse() {
    let (forge, app, older) = forge_with_history();
    forge.switch(|now| {
        now.refused.insert(older.clone());
    });
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(!ran.ok && !held, "{ran:?}");
    assert!(ran.err.contains("not our ref"), "{}", ran.err);

    forge.switch(|now| now.refused.clear());
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(ran.ok && held, "{ran:?}");
}

#[test]
fn the_fixture_forge_serves_a_force_pushed_away_oid_only_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    let away = app.commit("main", "pushed away");
    app.point("main", &older);

    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &away, &[]);
    assert!(!ran.ok && !held, "served while off: {ran:?}");
    assert!(ran.err.contains("not our ref"), "{}", ran.err);

    forge.switch(|now| now.serves_force_pushed_away = true);
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &away, &[]);
    assert!(ran.ok && held, "{ran:?}");
}

#[test]
fn the_fixture_forge_serves_a_sibling_forks_oid_through_the_parent_only_when_switched_to() {
    let (forge, app, _) = forge_with_history();
    let fork = forge.fork(&app, "someone/app");
    let forks_own = fork.commit("main", "only in the fork");
    assert!(
        !git(app.git_dir(), &["cat-file", "-e", &forks_own]).ok,
        "the parent does not hold it itself"
    );

    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &forks_own, &[]);
    assert!(!ran.ok && !held, "served while off: {ran:?}");
    assert!(ran.err.contains("not our ref"), "{}", ran.err);

    forge.switch(|now| now.serves_forks_through_parent = true);
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &forks_own, &[]);
    assert!(ran.ok && held, "{ran:?}");
}

#[test]
fn the_fixture_forge_redirects_to_the_same_path_under_moved_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    forge.switch(|now| now.redirects = true);

    let head = get(&forge, ADVERTISEMENT);
    assert!(head.starts_with("HTTP/1.1 302"), "{head}");
    assert!(
        head.contains(&format!("Location: {}/moved{ADVERTISEMENT}", forge.base())),
        "{head}"
    );
    let (ran, held) = fetch(
        &forge.url(&app),
        Some(forge.ca_file()),
        &older,
        &["http.followRedirects=false"],
    );
    assert!(
        !ran.ok && !held,
        "a client that follows none fetched: {ran:?}"
    );
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(ran.ok && held, "a client that follows it fetches: {ran:?}");

    forge.switch(|now| now.redirects = false);
    assert!(get(&forge, ADVERTISEMENT).starts_with("HTTP/1.1 200"));
}

#[test]
fn the_fixture_forge_sends_sideband_text_that_git_prints_as_remote_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    let (ran, _) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(ran.ok && !ran.err.contains("from the fixture"), "{ran:?}");

    forge.switch(|now| now.sideband = Some("a word from the fixture".to_string()));
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(ran.ok && held, "{ran:?}");
    assert!(
        ran.err.contains("remote: a word from the fixture"),
        "{}",
        ran.err
    );
}

#[test]
fn the_fixture_forge_goes_silent_on_a_fetch_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    forge.switch(|now| now.silent = true);
    let started = Instant::now();
    // git gives up on a transfer that moves under a byte a second for two seconds.
    let (ran, held) = fetch(
        &forge.url(&app),
        Some(forge.ca_file()),
        &older,
        &["http.lowSpeedLimit=1", "http.lowSpeedTime=2"],
    );
    assert!(!ran.ok && !held, "{ran:?}");
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "it ended on git's own clock"
    );
    assert!(
        forge
            .requests()
            .iter()
            .any(|request| request.starts_with("POST /acme/app.git/git-upload-pack")),
        "the fetch reached it and had no answer: {:?}",
        forge.requests()
    );

    forge.switch(|now| now.silent = false);
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(ran.ok && held, "{ran:?}");
}

#[test]
fn the_fixture_forge_answers_429_with_retry_after_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    forge.switch(|now| now.limited = Some(120));
    let head = get(&forge, ADVERTISEMENT);
    assert!(head.starts_with("HTTP/1.1 429"), "{head}");
    assert!(head.contains("Retry-After: 120"), "{head}");
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(!ran.ok && !held, "{ran:?}");
    assert!(ran.err.contains("429"), "git saw the 429: {}", ran.err);

    forge.switch(|now| now.limited = None);
    assert!(get(&forge, ADVERTISEMENT).starts_with("HTTP/1.1 200"));
}

#[test]
fn the_fixture_forge_answers_503_when_switched_to() {
    let (forge, app, older) = forge_with_history();
    forge.switch(|now| now.unavailable = true);
    let head = get(&forge, ADVERTISEMENT);
    assert!(head.starts_with("HTTP/1.1 503"), "{head}");
    let (ran, held) = fetch(&forge.url(&app), Some(forge.ca_file()), &older, &[]);
    assert!(!ran.ok && !held, "{ran:?}");
    assert!(ran.err.contains("503"), "git saw the 503: {}", ran.err);

    forge.switch(|now| now.unavailable = false);
    assert!(get(&forge, ADVERTISEMENT).starts_with("HTTP/1.1 200"));
}

#[test]
fn the_fixture_forge_refuses_a_fetch_whose_wants_it_cannot_read() {
    let (forge, _app, _) = forge_with_history();
    let post = |headers: &str, body: &[u8]| {
        let mut request = format!(
            "POST /acme/app.git/git-upload-pack HTTP/1.1\r\nHost: localhost\r\n\
             Content-Type: application/x-git-upload-pack-request\r\n{headers}\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        request.extend_from_slice(body);
        exchange(forge.ca_pem(), forge.listening(), &request)
    };
    let refusal = "ERR fixture forge: the fetch's wants could not be read";
    let answer = post("Content-Encoding: gzip\r\n", b"not gzip at all");
    assert!(
        answer.contains(refusal),
        "a body that is not the gzip it says: {answer}"
    );
    let answer = post("", b"0032want 0123");
    assert!(answer.contains(refusal), "a frame cut short: {answer}");
}

#[test]
fn the_fixture_forge_refuses_a_want_that_is_not_a_commit() {
    let (forge, app, _) = forge_with_history();
    // A blob only this repository holds: not the empty tree, which git knows without asking.
    let mut writing = Command::new("git")
        .args(["--git-dir", &app.git_dir().display().to_string()])
        .args(["hash-object", "-w", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writing
        .stdin
        .take()
        .unwrap()
        .write_all(b"a blob the forge holds\n")
        .unwrap();
    let blob = String::from_utf8(writing.wait_with_output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(blob.len(), 40, "a blob's oid: {blob:?}");
    let (ran, _) = fetch(&forge.url(&app), Some(forge.ca_file()), &blob, &[]);
    assert!(!ran.ok, "{ran:?}");
    assert!(ran.err.contains("not our ref"), "{}", ran.err);
}

#[test]
fn the_fixture_forge_answers_on_both_loopbacks_its_name_may_resolve_to() {
    if std::net::TcpListener::bind("[::1]:0").is_err() {
        // This machine has no IPv6 loopback, so `localhost` cannot resolve to one.
        return;
    }
    let forge = Forge::start();
    forge.repository("acme/app").commit("main", "first");
    let port = forge.listening().port();
    for at in ["127.0.0.1", "::1"] {
        let at = SocketAddr::new(at.parse().unwrap(), port);
        let head = get_at(forge.ca_pem(), at, ADVERTISEMENT);
        assert!(head.starts_with("HTTP/1.1 200"), "on {at}: {head}");
    }
}

#[test]
#[should_panic(expected = "loopback only")]
fn a_fixture_forge_does_not_listen_beyond_this_machines_loopback() {
    let root = tempfile::tempdir().unwrap();
    let _forge = Forge::serving(
        root.path(),
        &Options {
            listen: SocketAddr::from(([0, 0, 0, 0], 0)),
            ..Options::default()
        },
    );
}

#[test]
fn the_fixture_forge_binary_serves_a_folder_and_prints_where_and_its_ca() {
    use std::io::BufRead as _;
    use std::process::Stdio;

    // A folder of bare repositories, made the way a rig makes one.
    let seeded = Forge::start();
    let app = seeded.repository("acme/app");
    let older = app.commit("main", "first");
    app.commit("main", "second");
    let root = app
        .git_dir()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let mut process = Command::new(env!("CARGO_BIN_EXE_fixture-forge"))
        .args(["--root", &root.display().to_string()])
        .args([
            "--listen",
            "127.0.0.1:0",
            "--refuse",
            &older.to_ascii_uppercase(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    std::io::BufReader::new(process.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    let said: serde_json::Value = serde_json::from_str(&said).expect("one line of JSON");
    let base = said["base"].as_str().expect("its base");
    let ca_file = Path::new(said["ca_file"].as_str().expect("its CA's file"));
    assert!(base.starts_with("https://localhost:"), "{base}");

    let url = format!("{base}/acme/app.git");
    let (ran, held) = fetch(&url, Some(ca_file), &app_tip(&app), &[]);
    assert!(ran.ok && held, "it serves the folder: {ran:?}");
    let (ran, held) = fetch(&url, Some(ca_file), &older, &[]);
    assert!(
        !ran.ok && !held,
        "--refuse in upper case refused it: {ran:?}"
    );
    assert!(ran.err.contains("not our ref"), "{}", ran.err);

    drop(process.stdin.take());
    assert!(
        process.wait().unwrap().success(),
        "it ends when its input closes"
    );

    let refused = Command::new(env!("CARGO_BIN_EXE_fixture-forge"))
        .args([
            "--root",
            &root.display().to_string(),
            "--listen",
            "0.0.0.0:0",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        refused.status.code(),
        Some(2),
        "a listen beyond loopback is refused"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("loopback"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

/// The commit `main` of `repository` points at.
fn app_tip(repository: &Repository) -> String {
    String::from_utf8(
        Command::new("git")
            .args(["--git-dir", &repository.git_dir().display().to_string()])
            .args(["rev-parse", "main"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string()
}
