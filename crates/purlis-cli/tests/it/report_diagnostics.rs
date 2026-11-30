// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis report diagnostics`** (#7865 part 4): a local file of the last seven days' step
//! lines, each pool's standing and last check, the link's tries and the versions. It sends
//! nothing, and holds no host, user, path or key, whatever the log or the app holds.
//!
//! In a chat the pools come from the app that started it, over the chat's hook socket (a
//! stand-in here). In the person's own terminal with no window running, each pool is not linked.

#![cfg(unix)]

use crate::support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use purlis_core::hookwire::{
    Answer, Ask, CHAT_ENV, ChatToken, Listener, PoolStandingsAsk, Reading, SANDBOXED_ENV,
    SOCKET_ENV, TOKEN_ENV,
};
use purlis_core::poolstatus::{Standing, State};

const CHAT: u32 = 5;

const LEAKS: [&str; 5] = [
    "me@build.example.com",
    "build.example.com",
    "/Users/me/.ssh/id_ed25519",
    "ssh://",
    "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
];

/// A log folder holding a day of step lines: one with a host and a path in its fields.
fn a_log(dir: &Path) -> PathBuf {
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let today = jiff::Timestamp::now();
    let stamp =
        |back_minutes: i64| (today - jiff::SignedDuration::from_mins(back_minutes)).to_string();
    std::fs::write(
        logs.join(format!(
            "charter.{}.log",
            today.to_zoned(jiff::tz::TimeZone::UTC).date()
        )),
        format!(
            "{}  WARN purlis::step: purlis: step link_dial refused after 9 ms step=\"link_dial\" \
             outcome=\"refused\" ms=9 pool=\"lab\" cause=\"unreachable\" attempt=2\n\
             {}  WARN purlis::step: purlis: step link_check refused after 3 ms \
             step=\"link_check\" outcome=\"refused\" ms=3 pool=\"{}\" cause=\"{}\" parent=\"{}\"\n\
             {}  INFO purlis_app::chats: a chat on {} started\n",
            stamp(3),
            stamp(2),
            LEAKS[0],
            LEAKS[2],
            LEAKS[4],
            stamp(1),
            LEAKS[1],
        ),
    )
    .unwrap();
    logs
}

/// `purlis report diagnostics --out <out>`, with the chat's and the window's variables cleared.
fn diagnostics(dir: &Path, logs: &Path, out: &Path) -> Command {
    let empty = dir.join("nothing-here");
    let mut command = support::purlis();
    // Run from a chat, the test's own chat would be this one's: none of purlis's variables is
    // handed on.
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if name.starts_with("PURLIS_") || name.starts_with("CHARTER_") {
            command.env_remove(&*name);
        }
    }
    command
        .args(["report", "diagnostics", "--out"])
        .arg(out)
        .current_dir(dir)
        .env("HOME", &empty)
        .env("XDG_RUNTIME_DIR", &empty)
        .env("PURLIS_CONFIG_HOME", &empty)
        .env("PURLIS_LOG_DIR", logs)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

/// The file written, read, and checked to hold none of [`LEAKS`].
fn written(out: &Output, file: &Path) -> serde_json::Value {
    assert!(out.status.success(), "{}", text(&out.stderr));
    let kept = std::fs::read_to_string(file).expect("the file is written");
    let printed = format!("{kept}{}{}", text(&out.stdout), text(&out.stderr));
    for leak in LEAKS {
        assert!(!printed.contains(leak), "{leak:?} reached:\n{printed}");
    }
    serde_json::from_str(&kept).expect("one JSON object")
}

/// A stand-in app on its own socket, the token it gave the chat, and what it was asked.
struct App {
    socket: PathBuf,
    token: ChatToken,
    asked: Arc<Mutex<Vec<Ask>>>,
    _reading: Reading,
}

fn an_app(dir: &Path, answer: impl Fn(&Ask) -> Answer + Send + Sync + 'static) -> App {
    let within = dir.join("app");
    std::fs::create_dir_all(&within).expect("a directory");
    let socket = within.join("s").join("hooks.sock");
    let listener = Listener::bind(&within, &socket).expect("a socket");
    let token = listener
        .tokens()
        .issue_to_this_process(CHAT)
        .expect("a token");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let reading = listener.each_answering(Box::new(|_| {}), {
        let asked = Arc::clone(&asked);
        Box::new(move |_, ask| {
            asked.lock().unwrap().push(ask.clone());
            answer(&ask)
        })
    });
    App {
        socket,
        token,
        asked,
        _reading: reading,
    }
}

#[test]
fn diagnostics_in_a_chats_sandbox_hold_the_apps_pools_and_the_logs_steps_and_no_host() {
    let dir = tempfile::tempdir().expect("a directory");
    let logs = a_log(dir.path());
    let app = an_app(dir.path(), |_| {
        let mut lab = Standing::of("lab", None).expect("a pool's name");
        lab.state = State::Unreachable;
        lab.attempt = 2;
        lab.cause = Some(LEAKS[0].to_owned());
        lab.last_found = Some(LEAKS[1].to_owned());
        let mut wrong = Standing::of("lab", None).expect("a pool's name");
        wrong.pool = LEAKS[0].to_owned();
        Answer::PoolStandings(vec![lab, wrong])
    });
    let file = dir.path().join("d.json");

    let out = diagnostics(dir.path(), &logs, &file)
        .env("PURLIS_HARNESS", "claude-code")
        .env(SANDBOXED_ENV, "1")
        .env(SOCKET_ENV, &app.socket)
        .env(CHAT_ENV, CHAT.to_string())
        .env(TOKEN_ENV, app.token.expose())
        .output()
        .expect("the binary runs");
    let said = written(&out, &file);

    assert_eq!(
        *app.asked.lock().unwrap(),
        [Ask::PoolStandings(PoolStandingsAsk { chat: CHAT })]
    );
    assert_eq!(said["pools"].as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(said["pools"][0]["pool"], "lab");
    assert_eq!(said["pools"][0]["state"], "unreachable");
    assert_eq!(said["steps"].as_array().map(Vec::len), Some(2), "{said}");
    assert_eq!(said["linkAttempts"][0]["attempt"], 2);
    assert_eq!(said["versions"]["linkProtocol"], "1.0");
}

#[test]
fn diagnostics_in_a_terminal_with_no_window_say_each_pool_is_not_linked_by_its_name_alone() {
    let dir = tempfile::tempdir().expect("a directory");
    let logs = a_log(dir.path());
    let config = dir.path().join("config");
    let route =
        purlis_core::sshroute::Route::parse(&format!("ssh://me@{}/var/run/docker.sock", LEAKS[1]))
            .unwrap();
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let pool =
        purlis_core::runners::Pool::new("builds", image, purlis_core::runners::Set::default())
            .unwrap()
            .on(Some(purlis_core::runners::Remote {
                route,
                pin: purlis_core::sshroute::Pin {
                    host_key: purlis_core::sshroute::HostKey::parse(
                        "ssh-ed25519 \
                         AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
                    )
                    .unwrap(),
                    engine: purlis_core::sshroute::EnginePin::Docker("ABCD:EFGH:IJKL".to_owned()),
                },
            }));
    purlis_core::runners::record_pool(&config, &pool).unwrap();
    let file = dir.path().join("d.json");

    let out = diagnostics(dir.path(), &logs, &file)
        .env("PURLIS_CONFIG_HOME", &config)
        .output()
        .expect("the binary runs");
    let said = written(&out, &file);

    assert_eq!(said["pools"][0]["pool"], "builds", "{said}");
    assert_eq!(said["pools"][0]["state"], "not-linked");
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "only its owner reads it");
    }
    assert_eq!(said["steps"].as_array().map(Vec::len), Some(2), "{said}");
    assert!(
        text(&out.stderr).contains("purlis sent it nowhere")
            && text(&out.stderr).contains("purlis save"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn diagnostics_never_write_over_a_file_already_there() {
    let dir = tempfile::tempdir().expect("a directory");
    let logs = a_log(dir.path());
    let file = dir.path().join("d.json");
    std::fs::write(&file, "kept").unwrap();

    let out = diagnostics(dir.path(), &logs, &file)
        .output()
        .expect("the binary runs");

    assert!(!out.status.success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept");
}
