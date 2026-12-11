// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The fixture forge, fetched from by a real git over https and asked by a plain TLS client: one
//! test per behaviour, each switch seen both ways.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fixture_forge::{Forge, Repository};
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

/// `GET <target>` over TLS trusting only the forge's CA; the answer's head.
fn get(forge: &Forge, target: &str) -> String {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(forge.ca_pem().as_bytes()).unwrap())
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
    let socket = TcpStream::connect(forge.listening()).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, socket);
    tls.write_all(
        format!("GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .unwrap();
    let mut answer = Vec::new();
    let _ = tls.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    answer
        .split("\r\n\r\n")
        .next()
        .unwrap_or_default()
        .to_string()
}

const ADVERTISEMENT: &str = "/acme/app.git/info/refs?service=git-upload-pack";

#[test]
fn the_fixture_forge_serves_a_fetch_by_exact_oid() {
    let (forge, app, older) = forge_with_history();
    // Through the checked address a test build makes, and its CA alone.
    let address = forge.address(&app);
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

    forge.switch(|now| now.unavailable = false);
    assert!(get(&forge, ADVERTISEMENT).starts_with("HTTP/1.1 200"));
}
