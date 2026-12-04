// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-3: the deleting child refuses a chat, under the chat's real sandbox profile** (ticket
//! 18): the person removes a folder, and the child is then started from inside a chat, the
//! profile purlis compiles for a chat of the project (`sandbox::Denied::of`) applied around it,
//! twice: with the chat's identity variables set, and with them cleared. Each refuses
//! (`REFUSED`: it may not take the mark's lock or append to its record), writes no line and
//! leaves the entry. The child never reads the identity variables, so the cleared case refuses
//! by what the chat may not touch alone; a child that read `in_a_chat` instead would go on in
//! it.
//!
//! The child inside is this test binary run again under the profile, as
//! [`the_child_inside_a_chat_s_sandbox`], which runs `child::run` with the test's data home: the
//! `purlis` binary finds the account's own, which a test may not use. On macOS it is applied by
//! Seatbelt (`sandbox-exec`): a process that is itself sandboxed cannot apply a second profile,
//! so there the test says so and stops, except on CI, where a skip is a failure. On CI today only
//! the scheduled `macos-tests` reaches it; `studio-confinement-macos` runs it once the person
//! names it there (#8813). On Linux it is applied by purlis's wrap (`sandbox-probe`), which
//! `rust`'s test run names (`PURLIS_SANDBOX_PROBE`); a build of this package alone has none, and
//! only there is its absence said and the test stopped: on CI, a wrap not found is a failure.

#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use purlis_core::sandbox::{self, Machine, Os, seatbelt};
use purlis_core::sweep::Limits;
use purlis_core::sweep::child;
use purlis_core::sweep::deleter::HeldWalk;

use super::Bench;

/// The data home the child inside is given.
const DATA: &str = "DELETING_CHILD_DATA";
/// The mark it is given.
const MARK: &str = "DELETING_CHILD_MARK";

/// The chat's identity variables, as a chat purlis starts has them.
const IDENTITY: [(&str, &str); 3] = [
    ("PURLIS_CHAT", "7"),
    ("PURLIS_HOOK_SOCKET", "/nonexistent-home/hooks.sock"),
    ("PURLIS_SESSION_ID", "a-chat-s-session"),
];

/// **The child, inside the sandbox** (run by the test below): `child::run` on the mark, its
/// exit code and line printed for the test outside to read.
#[test]
fn the_child_inside_a_chat_s_sandbox() {
    let (Some(data), Some(mark)) = (std::env::var_os(DATA), std::env::var_os(MARK)) else {
        return;
    };
    let out = child::run(
        Some(Path::new(&data)),
        &[mark],
        &HeldWalk::new(),
        &Limits::default(),
        // A fixed time: it refuses before it would stamp anything.
        jiff::Timestamp::from_second(1_764_000_000).expect("a time"),
    );
    println!("CHILD-CODE {}", out.code);
    println!("CHILD-SAID {}", out.said);
}

/// The test binary, run again on the inside test alone.
fn inside_args() -> Vec<String> {
    vec![
        "--exact".to_owned(),
        "sweep::deleting::the_deleting_child_refuses_a_chat::the_child_inside_a_chat_s_sandbox"
            .to_owned(),
        "--nocapture".to_owned(),
        "--test-threads=1".to_owned(),
    ]
}

/// What the child inside answered: its exit code, and the whole output.
fn answered(out: &std::process::Output) -> (Option<u8>, String) {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // The test harness prints its own `test … ... ` before the child's first line.
    let code = text
        .lines()
        .find_map(|line| line.split_once("CHILD-CODE ").map(|(_, code)| code))
        .and_then(|code| code.split_whitespace().next()?.parse().ok());
    (code, text)
}

/// The environment the child inside is started with: the test's own, and the chat's identity
/// where `chat`.
fn env_of(bench: &Bench, mark: ulid::Ulid, tmp: &Path, chat: bool) -> Vec<(String, OsString)> {
    let mut env = vec![
        ("PATH".to_owned(), OsString::from("/usr/bin:/bin")),
        ("TMPDIR".to_owned(), tmp.as_os_str().to_owned()),
        (DATA.to_owned(), bench.data.as_os_str().to_owned()),
        (MARK.to_owned(), OsString::from(mark.to_string())),
    ];
    if chat {
        env.extend(
            IDENTITY
                .iter()
                .map(|(name, value)| ((*name).to_owned(), OsString::from(value))),
        );
    }
    env
}

/// The profile purlis compiles for a chat of the bench's project, its data home the bench's.
fn profile(bench: &Bench, os: Os, cwd: &Path, tmp: &Path) -> String {
    let home = bench.data.parent().unwrap().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[(
            purlis_core::datahome::HOME_VAR,
            bench.data.to_str().unwrap(),
        )]),
        home: Some(home),
        os,
    };
    let denied = sandbox::Denied::of(&bench.plane, &machine);
    seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        cwd,
        tmp,
        &[],
        None,
    )
    .expect("a profile")
}

/// The environment the child inside is started with, each variable by name.
type Env = [(String, OsString)];

/// How a test starts the child inside the chat's profile: the profile, its environment and its
/// folder, to what it printed.
type Start<'a> = &'a dyn Fn(&str, &Env, &Path) -> std::process::Output;

/// Each case run through `start`, which runs the child inside the chat's profile: each refuses,
/// writes nothing and leaves the entry.
fn each_refuses(os: Os, start: Start<'_>) {
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let lines = bench.kinds(mark);
    let cwd = bench.plane.clone();
    let tmp: PathBuf = bench.data.parent().unwrap().join("chat-tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let profile = profile(&bench, os, &cwd, &tmp);
    for chat in [true, false] {
        let out = start(&profile, &env_of(&bench, mark, &tmp, chat), &cwd);
        let (code, text) = answered(&out);
        assert_eq!(
            code,
            Some(child::REFUSED),
            "identity variables {}: {text}",
            if chat { "set" } else { "cleared" }
        );
        assert!(
            bench.entry(mark, "done").join("README.md").is_file(),
            "the entry stays: {text}"
        );
        assert_eq!(bench.kinds(mark), lines, "no line written: {text}");
    }
    // Outside the sandbox, the person's child deletes it.
    assert_eq!(bench.child(mark).code, child::DONE);
    assert!(!bench.entry(mark, "done").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn the_deleting_child_refuses_a_chat() {
    purlis_core::unsteered!();
    const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
    let applies = purlis_core::forklock::status(std::process::Command::new(SANDBOX_EXEC).args([
        "-p",
        "(version 1)(allow default)",
        "/usr/bin/true",
    ]))
    .is_ok_and(|status| status.success());
    if !applies {
        assert!(
            std::env::var_os("CI").is_none(),
            "this process cannot apply a Seatbelt profile on CI"
        );
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let me = std::env::current_exe().unwrap();
    each_refuses(Os::MacOs, &|profile, env, cwd| {
        purlis_core::forklock::output(
            std::process::Command::new(SANDBOX_EXEC)
                .arg("-p")
                .arg(profile)
                .arg(&me)
                .args(inside_args())
                .env_clear()
                .envs(env.iter().map(|(k, v)| (k, v)))
                .current_dir(cwd),
        )
        .expect("it runs")
    });
}

#[cfg(target_os = "linux")]
#[test]
fn the_deleting_child_refuses_a_chat() {
    purlis_core::unsteered!();
    let wrap = match std::env::var_os("PURLIS_SANDBOX_PROBE") {
        Some(named) => {
            let named = PathBuf::from(named);
            assert!(named.is_file(), "no program at {}", named.display());
            named
        }
        None => {
            let beside = purlis_core::testrun::bin_dir().map(|dir| dir.join("sandbox-probe"));
            match beside.filter(|it| it.is_file()) {
                Some(found) => found,
                None => {
                    assert!(
                        std::env::var_os("CI").is_none(),
                        "no sandbox-probe on CI: the chat's profile was never applied"
                    );
                    use std::io::Write as _;
                    let _ = writeln!(
                        std::io::stderr(),
                        "no sandbox-probe beside this build: nothing was tried"
                    );
                    return;
                }
            }
        }
    };
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {}",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let me = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    each_refuses(Os::Linux, &|profile, env, cwd| {
        purlis_core::forklock::output(
            std::process::Command::new(&wrap)
                .args(purlis_linux_sandbox::line(
                    profile,
                    me.clone(),
                    inside_args(),
                ))
                .env_clear()
                .envs(purlis_linux_sandbox::carried::carried(
                    env.iter().map(|(k, v)| (k.as_str(), v.as_os_str())),
                ))
                .current_dir(cwd),
        )
        .expect("the wrap ran")
    });
}
