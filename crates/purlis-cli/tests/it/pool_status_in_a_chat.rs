// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis pool status` in a chat** (#7865, the person's ruling Q8 of 2026-11-27): a chat may
//! read where a pool's link stands. It asks the app that started it over the chat's hook socket,
//! which is all its sandbox reaches, reads no pool's file, and prints no host, user, path or key,
//! whatever the app sends.
//!
//! The app's half is a stand-in that answers the ask. What the real app answers from the link it
//! keeps is `app/src-tauri/src/poolstatus.rs`'s tests.

#![cfg(unix)]

use crate::support;

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::{Arc, Mutex};

use purlis_core::hookwire::{
    Answer, Ask, CHAT_ENV, ChatToken, Listener, PoolStatusAsk, Reading, SANDBOXED_ENV, SOCKET_ENV,
    TOKEN_ENV,
};
use purlis_core::poolstatus::{Standing, State, StepTime};

const CHAT: u32 = 3;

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

/// `purlis pool status <args>` as the chat runs it inside its sandbox: told it is sandboxed, with
/// a home and a config home that hold nothing, so a read of any pool's file finds none.
fn status_in_the_chat(dir: &Path, app: &App, args: &[&str]) -> Output {
    let empty = dir.join("nothing-here");
    let mut command = support::purlis();
    for rest in purlis_core::envvar::SELECTING {
        for spelling in purlis_core::envvar::spellings(&format!("PURLIS_{rest}")) {
            command.env_remove(spelling);
        }
    }
    command
        .args(["pool", "status"])
        .args(args)
        .current_dir(dir)
        .env("HOME", &empty)
        .env("PURLIS_CONFIG_HOME", &empty)
        .env("PURLIS_HARNESS", "claude-code")
        .env(SANDBOXED_ENV, "1")
        .env(SOCKET_ENV, &app.socket)
        .env(CHAT_ENV, CHAT.to_string())
        .env(TOKEN_ENV, app.token.expose())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

fn unreachable_lab() -> Standing {
    Standing {
        pool: "lab".to_owned(),
        state: State::Unreachable,
        cause: Some("unreachable".to_owned()),
        attempt: 3,
        next_try_in_ms: Some(4200),
        last_link: vec![
            StepTime {
                step: "link_check".to_owned(),
                outcome: "done".to_owned(),
                ms: 40,
            },
            StepTime {
                step: "link_dial".to_owned(),
                outcome: "refused".to_owned(),
                ms: 2210,
            },
        ],
        rtt_ms: None,
        last_found: None,
    }
}

#[test]
fn pool_status_in_a_chats_sandbox_says_where_the_link_stands_as_the_app_holds_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let app = an_app(dir.path(), |_| {
        Answer::PoolStatus(Box::new(unreachable_lab()))
    });

    let out = status_in_the_chat(dir.path(), &app, &["lab"]);

    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "Pool lab: unreachable, and purlis keeps trying.\nCause: unreachable\nAttempt: 3, the next \
         in 5 s\nLast link: link_check 40 ms, link_dial refused after 2210 ms\n"
    );
    assert_eq!(
        *app.asked.lock().unwrap(),
        [Ask::PoolStatus(PoolStatusAsk {
            chat: CHAT,
            pool: "lab".to_owned(),
        })]
    );
}

#[test]
fn pool_status_json_in_a_chat_is_one_object_a_script_reads() {
    let dir = tempfile::tempdir().expect("a directory");
    let app = an_app(dir.path(), |_| {
        Answer::PoolStatus(Box::new(unreachable_lab()))
    });

    let out = status_in_the_chat(dir.path(), &app, &["lab", "--json"]);

    assert!(out.status.success(), "{}", text(&out.stderr));
    let said: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(said["state"], "unreachable");
    assert_eq!(said["attempt"], 3);
    assert_eq!(said["nextTryInMs"], 4200);
    assert_eq!(said["lastLink"][1]["step"], "link_dial");
}

#[test]
fn no_host_user_path_or_key_the_app_sends_reaches_the_output() {
    const LEAKS: [&str; 4] = [
        "me@build.example.com",
        "ssh://me@10.0.0.7:22",
        "/Users/me/.ssh/id_ed25519",
        "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
    ];
    let dir = tempfile::tempdir().expect("a directory");
    let app = an_app(dir.path(), |_| {
        let mut standing = unreachable_lab();
        standing.cause = Some(LEAKS[0].to_owned());
        standing.last_link.push(StepTime {
            step: LEAKS[1].to_owned(),
            outcome: "done".to_owned(),
            ms: 1,
        });
        standing.last_link.push(StepTime {
            step: "link_handshake".to_owned(),
            outcome: LEAKS[2].to_owned(),
            ms: 1,
        });
        standing.last_link.push(StepTime {
            step: LEAKS[3].to_owned(),
            outcome: "done".to_owned(),
            ms: 1,
        });
        Answer::PoolStatus(Box::new(standing))
    });

    for args in [&["lab"][..], &["lab", "--json"][..]] {
        let out = status_in_the_chat(dir.path(), &app, args);

        assert!(out.status.success(), "{}", text(&out.stderr));
        let printed = format!("{}{}", text(&out.stdout), text(&out.stderr));
        for leak in LEAKS {
            assert!(
                !printed.contains(leak),
                "{leak:?} reached {args:?}:\n{printed}"
            );
        }
        assert!(printed.contains("link_dial"), "{printed}");
    }
}

#[test]
fn a_pool_named_like_a_host_is_refused_before_the_app_is_asked() {
    let dir = tempfile::tempdir().expect("a directory");
    let app = an_app(dir.path(), |_| {
        Answer::PoolStatus(Box::new(unreachable_lab()))
    });

    let out = status_in_the_chat(dir.path(), &app, &["me@build.example.com"]);

    assert!(!out.status.success());
    assert!(app.asked.lock().unwrap().is_empty());
}

#[test]
fn a_pool_the_app_has_not_is_refused_in_its_words() {
    let dir = tempfile::tempdir().expect("a directory");
    let app = an_app(dir.path(), |_| Answer::No {
        why: "this machine has no pool named 'nowhere'".to_owned(),
    });

    let out = status_in_the_chat(dir.path(), &app, &["nowhere"]);

    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("this machine has no pool named 'nowhere'"),
        "{}",
        text(&out.stderr)
    );
}
