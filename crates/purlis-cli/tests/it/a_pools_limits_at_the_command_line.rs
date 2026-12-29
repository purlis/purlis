// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis pool`** (#4284, spec #4275): the limits with the window's and the file's names and
//! words. In a chat it writes nothing: the value is handed to the app as a proposal, and a chat
//! that can't reach the app is refused.
#![cfg(unix)]

use crate::support;

use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::{Mutex, mpsc};

use purlis_core::hookwire::{self, Answer, Ask, CHAT_ENV, Listener, SOCKET_ENV, TOKEN_ENV};
use purlis_core::poollimits::LimitId;
use purlis_core::runners;

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A config home keeping the Docker pool `builds`.
fn a_machine() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let pool = runners::Pool::new(
        "builds",
        purlis_core::dockerpool::Image::pinned(IMAGE).unwrap(),
        runners::Set::default(),
    )
    .unwrap();
    runners::record_pool(dir.path(), &pool).unwrap();
    dir
}

/// A config home keeping the native SSH host `box` (#10847), as Pool setup adds one.
pub fn a_machine_with_a_native_host() -> tempfile::TempDir {
    use purlis_core::sshroute::{HostKey, Route};
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let dir = tempfile::tempdir().unwrap();
    let pinned = |device: &str| Pinned {
        device: device.to_owned(),
        key: LinkKey::generate().unwrap().public(),
    };
    let pool = runners::HostPool::new(
        "box",
        Route::parse("ssh://ada@build-box").unwrap(),
        HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap(),
    )
    .unwrap();
    let kept = runners::HostKept {
        name: "box".to_owned(),
        version: "1.2.3".to_owned(),
        binary: "/home/ada/.config/purlis/server/1.2.3/purlis".to_owned(),
        pinned: pinned("01JB0RUNNER0000000000000000"),
        paired: 1,
        landlock: None,
    };
    let locked = runners::lock(dir.path());
    let ours = pinned("01JA0DESKT0P00000000000000");
    runners::sshhost::keep_host_locked(dir.path(), &pool, &kept, &ours, &locked).unwrap();
    dir
}

fn purlis(config: &Path, args: &[&str], env: &[(String, String)]) -> Output {
    support::purlis()
        .args(args)
        .current_dir(config)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", config)
        .env("PURLIS_CONFIG_HOME", config)
        .env("TMPDIR", std::env::temp_dir())
        .env("NO_COLOR", "1")
        .env("CHARTER_NO_BACKGROUND_CHECKS", "1")
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .output()
        .expect("purlis runs")
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn set(config: &Path) -> Option<u64> {
    runners::chosen_limits_of(config, "builds")
        .unwrap()
        .get(LimitId::SignInWait)
}

#[test]
fn a_limit_is_set_listed_and_reset() {
    let machine = a_machine();
    let config = machine.path();
    let out = purlis(
        config,
        &["pool", "limit", "builds", "signInWait", "30"],
        &[],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(set(config), Some(30));

    let listed = purlis(config, &["pool", "limits", "builds", "--json"], &[]);
    let json: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let rows = json["limits"].as_array().unwrap();
    let row = rows.iter().find(|row| row["key"] == "signInWait").unwrap();
    assert_eq!(row["set"], 30);
    assert_eq!(row["inForce"], 30);
    assert!(
        rows.iter().all(|row| row["key"] != "vouchWait"),
        "a Docker pool has no vouch wait"
    );

    let out = purlis(
        config,
        &["pool", "limit", "builds", "signInWait", "--reset"],
        &[],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(set(config), None);
}

/// #10847: a native SSH host's limit is set, listed and reset as a Docker pool's is, and it has none
/// that shapes a runner and no wait for a cluster.
#[test]
fn a_native_ssh_hosts_limit_is_set_listed_and_reset() {
    let machine = a_machine_with_a_native_host();
    let config = machine.path();
    let out = purlis(config, &["pool", "limit", "box", "codeSize", "2944"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("2944 MiB"), "{}", said(&out));

    let listed = purlis(config, &["pool", "limits", "box", "--json"], &[]);
    let json: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let rows = json["limits"].as_array().unwrap();
    let keys: Vec<&str> = rows
        .iter()
        .map(|row| row["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "profileSize",
            "profileFiles",
            "codeSize",
            "codeSendTime",
            "signInWait",
            "answerWait"
        ]
    );
    assert_eq!(rows[2]["inForce"], 2944);

    let shape = purlis(config, &["pool", "limit", "box", "cpus", "4"], &[]);
    assert!(!shape.status.success());
    assert!(
        said(&shape).contains("a machine without Docker"),
        "{}",
        said(&shape)
    );

    let out = purlis(
        config,
        &["pool", "limit", "box", "codeSize", "--reset"],
        &[],
    );
    assert!(out.status.success(), "{}", said(&out));
    let chosen = runners::chosen_limits_of(config, "box").unwrap();
    assert_eq!(chosen.get(LimitId::CodeSize), None);
}

/// The parity the ticket asks for: the command refuses in the check's own words, which are the
/// window's (`pool_limit_check`) and the file's (`Chosen::read_row`, tested beside it).
#[test]
fn a_bad_value_is_refused_in_the_checks_own_words_and_nothing_changes() {
    let machine = a_machine();
    let config = machine.path();
    let limit = LimitId::SignInWait.limit();
    for typed in ["0", "121", "lots", "-1", "1.5"] {
        let out = purlis(
            config,
            &["pool", "limit", "builds", "signInWait", typed],
            &[],
        );
        assert!(!out.status.success(), "{typed}");
        let why = limit.check_typed(typed, None).unwrap_err();
        assert!(said(&out).contains(&why), "{typed}: {}", said(&out));
        assert_eq!(set(config), None, "{typed}");
    }
    let unknown = purlis(config, &["pool", "limit", "builds", "nothing", "1"], &[]);
    assert!(
        said(&unknown).contains("no limit named"),
        "{}",
        said(&unknown)
    );
    let no_pool = purlis(config, &["pool", "limit", "none", "signInWait", "30"], &[]);
    assert!(
        said(&no_pool).contains("no pool named"),
        "{}",
        said(&no_pool)
    );
    let docker = purlis(config, &["pool", "limit", "builds", "vouchWait", "10"], &[]);
    let why = LimitId::VouchWait
        .limit()
        .not_on(purlis_core::poollimits::PoolKind::Docker, "builds")
        .unwrap();
    assert!(said(&docker).contains(&why), "{}", said(&docker));
}

/// #4281: a limit that can't change is refused by name, with why and what to do instead.
#[test]
fn a_fixed_limit_is_refused_saying_why() {
    let machine = a_machine();
    let config = machine.path();
    let before = std::fs::read_to_string(
        purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE),
    )
    .unwrap();
    for fixed in purlis_core::poollimits::fixed() {
        let out = purlis(config, &["pool", "limit", "builds", fixed.key, "60"], &[]);
        assert!(!out.status.success(), "{}", fixed.key);
        assert!(said(&out).contains(&fixed.said()), "{}", said(&out));
    }
    let after = std::fs::read_to_string(
        purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE),
    )
    .unwrap();
    assert_eq!(before, after);
}

/// In a chat the value goes to the app, and nothing is written here.
#[test]
fn in_a_chat_the_value_is_handed_to_the_app_and_nothing_is_written() {
    let machine = a_machine();
    let config = machine.path();
    let socket = config.join("app").join("hooks.sock");
    let (tx, asked) = mpsc::channel();
    let tx = Mutex::new(tx);
    let listener = Listener::bind(config, &socket).unwrap();
    let token = listener.tokens().issue_to_this_process(3).unwrap();
    let _reading: hookwire::Reading = listener.each_answering(
        Box::new(|_| {}),
        Box::new(move |_, ask| {
            tx.lock().unwrap().send(ask.clone()).unwrap();
            Answer::Said {
                lines: vec![purlis_core::repocmd::Say::Done("shown".into())],
                code: 0,
            }
        }),
    );
    let env = [
        (SOCKET_ENV.to_owned(), socket.display().to_string()),
        (CHAT_ENV.to_owned(), "3".to_owned()),
        (TOKEN_ENV.to_owned(), token.expose().to_owned()),
    ];
    let out = purlis(
        config,
        &["pool", "limit", "builds", "signInWait", "30"],
        &env,
    );
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(set(config), None, "only the person applies it");
    match asked.try_recv() {
        Ok(Ask::ProposeLimit(ask)) => {
            assert_eq!(ask.chat, 3);
            assert_eq!(ask.pool, "builds");
            assert_eq!(ask.key, "signInWait");
            assert_eq!(ask.value, Some(30));
        }
        _ => panic!("the app was asked nothing"),
    }
}

/// **Clearing only the chat's number doesn't make it a terminal**: the socket still says chat.
#[test]
fn a_chat_with_its_number_cleared_still_writes_nothing() {
    let machine = a_machine();
    let config = machine.path();
    let env = [
        (
            SOCKET_ENV.to_owned(),
            config.join("none.sock").display().to_string(),
        ),
        (CHAT_ENV.to_owned(), String::new()),
    ];
    let out = purlis(
        config,
        &["pool", "limit", "builds", "signInWait", "30"],
        &env,
    );
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(set(config), None);
}

/// **Story 27**: a project that names a limit, however it is spelled, changes nothing, and a
/// project this purlis can't write doesn't stop a machine's pool being read.
#[test]
fn a_projects_files_change_no_limit_and_a_read_only_project_stops_nothing() {
    let machine = a_machine();
    let config = machine.path();
    let project = config.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("purlis.toml"),
        "schema = 9999\n[pool.builds]\nsignInWait = 120\n[pools.builds]\nsignInWait = 120\n",
    )
    .unwrap();
    let out = support::purlis()
        .args(["pool", "limits", "builds", "--json"])
        .current_dir(&project)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", config)
        .env("PURLIS_CONFIG_HOME", config)
        .env("CHARTER_ROOT", &project)
        .env("CHARTER_NO_BACKGROUND_CHECKS", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", said(&out));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = json["limits"].as_array().unwrap();
    let row = rows.iter().find(|row| row["key"] == "signInWait").unwrap();
    assert_eq!(row["set"], serde_json::Value::Null);
    assert_eq!(row["inForce"], 15);
}

/// A chat the app doesn't answer is refused: it never falls back to writing the file.
#[test]
fn a_chat_that_cannot_reach_the_app_writes_nothing() {
    let machine = a_machine();
    let config = machine.path();
    let env = [
        (
            SOCKET_ENV.to_owned(),
            config.join("none.sock").display().to_string(),
        ),
        (CHAT_ENV.to_owned(), "3".to_owned()),
        (TOKEN_ENV.to_owned(), "0".repeat(64)),
    ];
    let out = purlis(
        config,
        &["pool", "limit", "builds", "signInWait", "30"],
        &env,
    );
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(set(config), None);
}
