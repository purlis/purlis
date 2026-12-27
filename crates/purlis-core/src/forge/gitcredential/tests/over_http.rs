// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A private repository cloned and pushed to by the git the window runs, against a forge
//! stand-in over HTTP that demands credentials, with nothing but purlis's helper to give them.
//!
//! The stand-in is git's own `http-backend` behind a few lines of HTTP/1.1 that answer `401`
//! to any request without the account's login and token. It listens on this machine's loopback,
//! which a test build alone lets the helper answer over plain HTTP ([`super::super::secure`]).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;

use super::*;
use crate::testgit;

/// The forge stand-in: a bare repository under `root`, served at `http://<host>/private.git`.
struct Forge {
    _root: tempfile::TempDir,
    bare: PathBuf,
    host: String,
    /// Every request's `Authorization` header, or `None` for a request without one.
    seen: Arc<Mutex<Vec<Option<String>>>>,
    /// The most bytes of an answer sent in a second, or 0 for as fast as they go.
    link: Arc<AtomicU64>,
}

impl Forge {
    /// A stand-in holding one commit on `main`, that takes `login` with `token` and nothing else.
    fn holding_one_commit(login: &str, token: &str) -> Forge {
        let root = tempfile::tempdir().unwrap();
        let seed = root.path().join("seed");
        std::fs::create_dir(&seed).unwrap();
        let ok = |run: git::Run| assert!(run.ok(), "{run:?}");
        ok(testgit::run(
            &seed,
            &["-c", "init.defaultBranch=main", "init"],
        ));
        ok(testgit::run(
            &seed,
            &[
                "-c",
                "user.name=Seed",
                "-c",
                "user.email=seed@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "first",
            ],
        ));
        ok(testgit::run(
            root.path(),
            &["clone", "--bare", "--", "seed", "private.git"],
        ));
        let bare = root.path().join("private.git");

        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let host = listener.local_addr().unwrap().to_string();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let wanted = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{login}:{token}"))
        );
        let (served, at, records) = (root.path().to_path_buf(), login.to_string(), seen.clone());
        let link = Arc::new(AtomicU64::new(0));
        let rate = link.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &served, &at, &wanted, &records, &rate);
            }
        });
        Forge {
            _root: root,
            bare,
            host,
            seen,
            link,
        }
    }

    fn url(&self) -> String {
        format!("http://{}/private.git", self.host)
    }

    fn subject_on_main(&self) -> String {
        let run = testgit::run(
            self.bare.parent().unwrap(),
            &[
                "--git-dir",
                &self.bare.display().to_string(),
                "log",
                "-1",
                "--format=%s",
                "main",
            ],
        );
        run.out.trim().to_string()
    }
}

/// One request: `401` without the wanted credentials, else `git http-backend`'s answer.
fn answer(
    stream: TcpStream,
    root: &Path,
    login: &str,
    wanted: &str,
    seen: &Mutex<Vec<Option<String>>>,
    link: &AtomicU64,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() || first.trim().is_empty() {
        return;
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let header = |name: &str| {
        headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let body = if header("transfer-encoding").is_some_and(|v| v.contains("chunked")) {
        unchunked(&mut reader)
    } else {
        let length: usize = header("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        body
    };
    let authorization = header("authorization");
    seen.lock().unwrap().push(authorization.clone());
    let mut stream = stream;
    if authorization.as_deref() != Some(wanted) {
        let _ = stream.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"stand-in\"\r\n\
              Content-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut backend = Command::new("git");
    backend
        .arg("http-backend")
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &method)
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("REMOTE_USER", login)
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(kind) = header("content-type") {
        backend.env("CONTENT_TYPE", kind);
    }
    if let Some(encoding) = header("content-encoding") {
        backend.env("HTTP_CONTENT_ENCODING", encoding);
    }
    let mut child = crate::forklock::spawn(&mut backend).expect("git http-backend runs");
    let mut input = child.stdin.take().unwrap();
    let feeding = std::thread::spawn(move || {
        let _ = input.write_all(&body);
    });
    let out = child.wait_with_output().unwrap();
    let _ = feeding.join();
    let cgi = out.stdout;
    let split = cgi
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| (at, 4))
        .or_else(|| cgi.windows(2).position(|w| w == b"\n\n").map(|at| (at, 2)));
    let (head, rest) = match split {
        Some((at, gap)) => (
            String::from_utf8_lossy(&cgi[..at]).into_owned(),
            &cgi[at + gap..],
        ),
        None => (String::new(), &cgi[..]),
    };
    let mut status = "200 OK".to_string();
    let mut reply = String::new();
    for line in head.lines() {
        match line.split_once(':') {
            Some((name, value)) if name.eq_ignore_ascii_case("status") => {
                status = value.trim().to_string();
            }
            Some(_) => {
                reply.push_str(line.trim_end());
                reply.push_str("\r\n");
            }
            None => {}
        }
    }
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 {status}\r\n{reply}Content-Length: {}\r\nConnection: close\r\n\r\n",
            rest.len()
        )
        .as_bytes(),
    );
    let _ = paced(&mut stream, rest, link.load(Ordering::Relaxed));
    let _ = stream.flush();
}

/// `bytes` written at `rate` of them a second, a tenth of a second's at a time, or at once where
/// it is 0.
fn paced(to: &mut impl Write, bytes: &[u8], rate: u64) -> std::io::Result<()> {
    if rate == 0 {
        return to.write_all(bytes);
    }
    let started = Instant::now();
    let mut sent = 0;
    for piece in bytes.chunks((rate / 10).max(1) as usize) {
        to.write_all(piece)?;
        sent += piece.len() as u64;
        let due = Duration::from_millis(sent * 1000 / rate);
        std::thread::sleep(due.saturating_sub(started.elapsed()));
    }
    Ok(())
}

/// A chunked request body, put back together.
fn unchunked(reader: &mut impl BufRead) -> Vec<u8> {
    let mut body = Vec::new();
    loop {
        let mut size = String::new();
        reader.read_line(&mut size).unwrap();
        let size =
            usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if size == 0 {
            let mut end = String::new();
            let _ = reader.read_line(&mut end);
            return body;
        }
        let mut chunk = vec![0; size + 2];
        reader.read_exact(&mut chunk).unwrap();
        body.extend_from_slice(&chunk[..size]);
    }
}

#[test]
fn a_private_repo_is_cloned_and_pushed_to_with_purlis_sign_in_and_no_forge_cli() {
    let forge = Forge::holding_one_commit("octocat", TOKEN);
    let machine = Machine::signed_in_on(&forge.host);
    let helper = Helper::new("");
    let on = crate::forge::Forge {
        kind: Kind::GitHub,
        host: forge.host.clone(),
    };
    let work = tempfile::tempdir().unwrap();
    let clone = work.path().join("private");
    let url = forge.url();
    // The stand-in speaks plain HTTP on the loopback, which the network rule refuses: the test
    // allows it on its own command line, after the rule.
    let http = "protocol.http.allow=always";

    let (cloned, named) = as_the_window(
        &HostScope::for_a_test(),
        &helper.exe,
        machine.config(),
        || {
            let named = helper_for(&on);
            let cloned = git::run_network(
                work.path(),
                Some(&named),
                &["-c", http, "clone", "--", &url, "private"],
            )
            .expect("git runs");
            (cloned, named)
        },
    );
    assert!(cloned.ok(), "the clone: {cloned:?}");
    assert!(
        !named.contains("auth git-credential"),
        "no forge CLI is asked: {named}"
    );

    let committed = testgit::run(
        &clone,
        &[
            "-c",
            "user.name=Person",
            "-c",
            "user.email=person@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "from the window",
        ],
    );
    assert!(committed.ok(), "{committed:?}");
    let pushed = as_the_window(
        &HostScope::for_a_test(),
        &helper.exe,
        machine.config(),
        || {
            git::run_network(
                &clone,
                Some(&helper_for(&on)),
                &["-c", http, "push", &url, "HEAD:refs/heads/main"],
            )
            .expect("git runs")
        },
    );
    assert!(pushed.ok(), "the push: {pushed:?}");
    assert_eq!(forge.subject_on_main(), "from the window");

    let seen = forge.seen.lock().unwrap().clone();
    assert_eq!(
        seen.first(),
        Some(&None),
        "git asked without a credential first"
    );
    assert!(
        seen.iter().flatten().count() >= 2,
        "the clone and the push each sent the account's: {seen:?}"
    );
}

/// The base of a held push fetched the way [`crate::heldact::FromForge`] does, with the one
/// difference a stand-in on plain HTTP needs: the network rule's refusal of `http` lifted on this
/// command line, after the rule.
struct OverLoopback {
    url: String,
    helper: String,
}

impl crate::heldact::BaseObjects for OverLoopback {
    fn fetch(&self, into: &Path, base: &crate::mergehold::HeadSha) -> Result<(), String> {
        let run = git::run_network(
            into,
            Some(&self.helper),
            &[
                "-c",
                "protocol.http.allow=always",
                "fetch",
                "--quiet",
                "--no-tags",
                &self.url,
                base.as_str(),
            ],
        )
        .map_err(|why| why.to_string())?;
        if run.ok() {
            Ok(())
        } else {
            Err(format!("{run:?}"))
        }
    }
}

/// Every file under `root` whose bytes hold `needle`.
fn files_holding(root: &Path, needle: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut more = vec![root.to_path_buf()];
    while let Some(dir) = more.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => more.push(path),
                Ok(kind)
                    if kind.is_file()
                        && std::fs::read(&path).is_ok_and(|bytes| {
                            bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
                        }) =>
                {
                    found.push(path);
                }
                _ => {}
            }
        }
    }
    found
}

#[test]
fn a_held_pushs_base_is_fetched_with_the_helper_and_the_token_is_in_no_file_of_the_route_root() {
    let forge = Forge::holding_one_commit("octocat", TOKEN);
    let machine = Machine::signed_in_on(&forge.host);
    let helper = Helper::new("");
    let account = machine.account.clone();
    let named = helper_for_account(
        &HostScope::for_a_test(),
        &helper.exe,
        machine.config(),
        &account,
    )
    .expect("a helper for the account");
    assert!(
        !named.contains(TOKEN),
        "the helper's command line is no place for the token"
    );
    let base = crate::mergehold::HeadSha::try_from(
        testgit::run(
            forge.bare.parent().unwrap(),
            &[
                "--git-dir",
                &forge.bare.display().to_string(),
                "rev-parse",
                "main",
            ],
        )
        .out
        .trim(),
    )
    .expect("a commit id");
    let route_root = tempfile::tempdir().unwrap();
    let parent = route_root.path().join("quarantine");

    // A watcher reads every file under the root for as long as the fetch runs.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watching = {
        let (stop, root) = (stop.clone(), route_root.path().to_path_buf());
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                seen.extend(files_holding(&root, TOKEN));
            }
            seen
        })
    };
    let quarantine = crate::heldact::Quarantine::open(
        &parent,
        &base,
        &OverLoopback {
            url: forge.url(),
            helper: named,
        },
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let seen = watching.join().unwrap();

    let quarantine = quarantine.expect("the base is fetched through the helper");
    assert!(
        seen.is_empty(),
        "the token was in a file of the route root: {seen:?}"
    );
    assert!(files_holding(route_root.path(), TOKEN).is_empty());
    assert!(
        forge.seen.lock().unwrap().iter().flatten().count() >= 1,
        "the forge was asked with the account's credentials"
    );
    drop(quarantine);
}

/// `len` bytes that do not compress, as a picture's do not, the same on every run.
fn a_picture(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut bytes = Vec::with_capacity(len + 8);
    while bytes.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

/// #10494: a `main` that gained 30 MB of pictures arrives over a link of 1 MB a second. This is
/// the fetch `purlis worktree update` makes ([`git::fetch`]), held to ten seconds of silence where
/// that one is given three minutes: git goes on saying how far it has got for as long as bytes
/// come, so a slow link is never taken for a stuck one. The pictures are few on purpose: a pack
/// of under a hundred objects is the one git unpacked without a word.
#[test]
fn a_main_that_gained_thirty_megabytes_arrives_over_a_link_of_one_megabyte_a_second() {
    const PICTURES: u64 = 20;
    const EACH: usize = 1_500_000;
    const LINK: u64 = 1_000_000;
    let forge = Forge::holding_one_commit("octocat", TOKEN);
    let machine = Machine::signed_in_on(&forge.host);
    let helper = Helper::new("");
    let on = crate::forge::Forge {
        kind: Kind::GitHub,
        host: forge.host.clone(),
    };
    let work = tempfile::tempdir().unwrap();
    let url = forge.url();
    let fetch = |stall: Duration| {
        as_the_window(
            &HostScope::for_a_test(),
            &helper.exe,
            machine.config(),
            || {
                git::run_network_stalling(
                    work.path(),
                    Some(&helper_for(&on)),
                    &[
                        "fetch",
                        "--progress",
                        &url,
                        "+refs/heads/main:refs/remotes/origin/main",
                    ],
                    git::FETCH_AT_MOST,
                    Some(stall),
                    (None, None),
                )
                .expect("git runs")
            },
        )
    };
    assert!(testgit::run(work.path(), &["init", "-q", "."]).ok());
    let first = fetch(git::FETCH_STALL);
    assert!(first.ok(), "{first:?}");

    let seed = forge.bare.parent().unwrap().join("seed");
    for picture in 0..PICTURES {
        let at = seed.join(format!("story-{picture}.png"));
        std::fs::write(at, a_picture(picture + 1, EACH)).unwrap();
    }
    let bare = forge.bare.display().to_string();
    for args in [
        &["add", "--all"][..],
        &[
            "-c",
            "user.name=Seed",
            "-c",
            "user.email=seed@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "pictures",
        ],
        &["push", "-q", &bare, "HEAD:refs/heads/main"],
    ] {
        let ran = testgit::run(&seed, args);
        assert!(ran.ok(), "{args:?}: {ran:?}");
    }
    forge.link.store(LINK, Ordering::Relaxed);

    let started = Instant::now();
    let fetched = fetch(Duration::from_secs(10));
    let took = started.elapsed();

    assert!(fetched.ok(), "after {took:?}: {fetched:?}");
    let came = testgit::run(
        work.path(),
        &["log", "-1", "--format=%s", "refs/remotes/origin/main"],
    );
    assert_eq!(came.out.trim(), "pictures");
    let least = Duration::from_secs(PICTURES * EACH as u64 / LINK - 2);
    assert!(took >= least, "the link was not slow: {took:?}");
    println!("30 MB at 1 MB/s arrived in {took:?}");
}
