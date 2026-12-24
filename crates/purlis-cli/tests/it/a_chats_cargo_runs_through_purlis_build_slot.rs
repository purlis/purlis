// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's `cargo` runs through `purlis build-slot`** (#9561, the design's part 2, and
//! #9577's review): the command line as a chat's shim runs it, with a stand-in cargo that logs
//! each run's arguments and the jobserver it was handed.
//!
//! - It finds the real cargo past the shim, builds under a private jobserver, and exits with
//!   cargo's code.
//! - `cargo run` builds slotted, then runs with no fifo; `--help` runs once, at once; with JSON
//!   messages, the build half's output is shown only where it fails.
//! - cargo stays in its process group: a signal it is sent is passed on to cargo, and it ends
//!   by that signal; a kill of its whole group ends cargo with it.
//! - Killed, it frees its slot for the next chat's build (a host on a bound socket: CI only, as
//!   a task chat's sandbox refuses the bind).

#![cfg(unix)]

use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use purlis_core::buildslots::{Label, Owner, Shape, Slots, shim};
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, WaitIdStatus, kill_process_group, waitid,
};

use crate::support;

/// The stand-in for cargo: logs its arguments and the jobserver it was handed to `$FAKE_LOG`,
/// prints which half it is, and does what `$FAKE_DOES` says.
const FAKE_CARGO: &str = r#"#!/bin/sh
printf '%s | make=[%s] fifo=[%s] jobs=[%s]\n' "$*" "$CARGO_MAKEFLAGS" \
  "$PURLIS_BUILD_SLOT_FIFO" "$CARGO_BUILD_JOBS" >> "$FAKE_LOG"
echo "stdout of $1"
case "$FAKE_DOES" in
  fail-build) [ "$1" = build ] && exit 3 ;;
  hang)
    trap 'echo cargo-term >> "$FAKE_LOG"; trap - TERM; kill -TERM $$' TERM
    /bin/sh -c 'trap "echo child-term >> \"$FAKE_LOG\"; exit 0" TERM
      echo $$ > "$FAKE_LOG.child"; while :; do sleep 0.1; done' &
    echo $$ > "$FAKE_LOG.pid"
    wait
    ;;
esac
exit "${FAKE_EXIT:-0}"
"#;

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().expect("a directory");
        for folder in ["shims", "fake", "tmp"] {
            std::fs::create_dir(dir.path().join(folder)).expect("a folder");
        }
        let runnable = |path: PathBuf, text: &str| {
            std::fs::write(&path, text).expect("a program");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("runnable");
        };
        // A shim that would run a purlis that is not there: found as the real cargo, it fails.
        runnable(
            dir.path().join("shims/cargo"),
            &shim::shim_text(Path::new("/nonexistent/purlis"), "cargo"),
        );
        runnable(dir.path().join("fake/cargo"), FAKE_CARGO);
        Setup { dir }
    }

    fn log(&self) -> PathBuf {
        self.dir.path().join("cargo.log")
    }

    fn logged(&self) -> String {
        std::fs::read_to_string(self.log()).unwrap_or_default()
    }

    /// `purlis build-slot cargo -- <args>` as a chat's shim runs it, with no app to ask
    /// unless `env` names one.
    fn command(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut command = support::purlis();
        support::at_a_terminal(&mut command);
        let path = std::env::join_paths([
            self.dir.path().join("shims"),
            self.dir.path().join("fake"),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
        ])
        .expect("a PATH");
        command
            .args(["build-slot", "cargo", "--"])
            .args(args)
            .current_dir(self.dir.path())
            .env("PATH", path)
            .env("TMPDIR", self.dir.path().join("tmp"))
            .env(shim::SHIM_ENV, self.dir.path().join("shims/cargo"))
            .env("FAKE_LOG", self.log())
            .env_remove("CARGO_MAKEFLAGS")
            .env_remove("MAKEFLAGS")
            .env_remove(shim::FIFO_ENV)
            .env_remove("CARGO_BUILD_JOBS");
        for (name, value) in env {
            command.env(name, value);
        }
        command
    }

    fn output(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.command(args, env).output().expect("purlis runs")
    }
}

fn wait_for(what: &str, until: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !until() {
        assert!(Instant::now() < deadline, "waited 30 s for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The pid a stand-in wrote to `path`, once the whole line is there: the file exists from the
/// moment the shell opens it, before the number is written.
fn written_pid(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let line = text.strip_suffix('\n')?;
    line.parse::<u32>().is_ok().then(|| line.to_owned())
}

/// Waits, for at most 30 s, for the stand-in's pid in `path`. The stand-in writes cargo's pid
/// after it starts cargo's child, so the child's pid can be there first.
fn wait_for_pid(what: &str, path: &Path) -> String {
    wait_for(&format!("{what} in {}", path.display()), || {
        written_pid(path).is_some()
    });
    written_pid(path).expect("a pid, once written")
}

/// Whether a process with this pid runs.
fn runs(pid: &str) -> bool {
    Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// `purlis build-slot` as a test started it, leading a process group of its own with its
/// stand-ins in it. The group is ended on every way out of the test, a panic's included, so that
/// nothing it started outlives the test.
struct Started {
    child: Child,
}

impl Started {
    fn new(command: &mut Command) -> Started {
        Started {
            child: command
                .stdout(Stdio::null())
                .process_group(0)
                .spawn()
                .expect("purlis starts"),
        }
    }

    /// Waits for the command to end, for at most 30 s, and leaves it unreaped: until `Drop`
    /// reaps it, its pid, and so its group's, is not dealt out again.
    fn ended(&self) -> WaitIdStatus {
        let pid = Pid::from_child(&self.child);
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = waitid(WaitId::Pid(pid), how).expect("a status") {
                return status;
            }
            assert!(Instant::now() < deadline, "the build did not end in 30 s");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // Before the command is reaped, so the group is still its own.
        let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        let _ = self.child.wait();
    }
}

/// **From the command line, the real cargo past the shim builds under a private jobserver of
/// a slot's width, and its exit code is the command's.**
#[test]
fn the_command_line_runs_the_real_cargo_under_a_slots_jobserver() {
    let setup = Setup::new();
    let out = setup.output(&["build", "--release"], &[("FAKE_EXIT", "3")]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    let width = Shape::of_this_machine().width;
    let logged = setup.logged();
    assert!(
        logged.starts_with(&format!(
            "build --release | make=[-j{width} --jobserver-auth=fifo:"
        )),
        "{logged}\n{stderr}"
    );
    assert!(stderr.contains("building without a build slot"), "{stderr}");
}

/// **`cargo run` builds in its slot, then runs with no fifo** (#9577's review): a cargo its
/// program starts asks for its own slot, and the run half's own check runs `CARGO_BUILD_JOBS`
/// wide.
#[test]
fn cargo_run_builds_slotted_and_runs_with_no_fifo() {
    let setup = Setup::new();
    let out = setup.output(&["run", "--release", "--", "--port", "1"], &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let width = Shape::of_this_machine().width;
    let logged = setup.logged();
    let lines: Vec<&str> = logged.lines().collect();
    assert_eq!(lines.len(), 2, "{logged}");
    assert!(
        lines[0].starts_with("build --release | make=[-j"),
        "{logged}"
    );
    assert_eq!(
        lines[1],
        format!("run --release -- --port 1 | make=[] fifo=[] jobs=[{width}]"),
    );
}

/// **`cargo run --help` runs once, at once** (#9577's review): not once per half.
#[test]
fn cargo_run_help_runs_once_and_at_once() {
    let setup = Setup::new();
    for help in ["--help", "-h"] {
        let _ = std::fs::remove_file(setup.log());
        let out = setup.output(&["run", help], &[]);
        assert!(out.status.success());
        assert_eq!(
            setup.logged(),
            format!("run {help} | make=[] fifo=[] jobs=[]\n"),
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "stdout of run\n");
    }
}

/// **`cargo run` with JSON messages prints its messages once** (#9577's review): the run half
/// prints every message again, so the build half's output is held back, and shown only where
/// the build fails, when no run half follows.
#[test]
fn cargo_run_with_json_messages_prints_them_once() {
    let setup = Setup::new();
    let out = setup.output(&["run", "--message-format=json"], &[]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "stdout of run\n");
    let failed = setup.output(
        &["run", "--message-format=json"],
        &[("FAKE_DOES", "fail-build")],
    );
    assert_eq!(failed.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&failed.stdout), "stdout of build\n");
}

/// **A signal the command is sent is passed on to cargo, and the command ends by it**
/// (#9577's review; the design's item 5): a TERM sent to `purlis build-slot` alone reaches
/// cargo, and the command's parent reads a TERM, not an exit code.
#[test]
fn a_term_is_passed_on_to_cargo_and_ends_the_command_by_it() {
    let setup = Setup::new();
    let pids = [
        PathBuf::from(format!("{}.pid", setup.log().display())),
        PathBuf::from(format!("{}.child", setup.log().display())),
    ];
    let started = Started::new(&mut setup.command(&["build"], &[("FAKE_DOES", "hang")]));
    wait_for_pid("cargo's child's pid", &pids[1]);
    wait_for_pid("cargo's pid", &pids[0]);
    let sent = Command::new("/bin/kill")
        .args(["-TERM", &started.child.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(sent.success());
    let status = started.ended();
    let reached = Instant::now() + Duration::from_secs(5);
    while !setup.logged().contains("cargo-term") && Instant::now() < reached {
        std::thread::sleep(Duration::from_millis(20));
    }
    let logged = setup.logged();
    assert!(
        logged.contains("cargo-term"),
        "the TERM was not passed on to cargo:\n{logged}"
    );
    assert_eq!(
        status.terminating_signal(),
        Some(15),
        "the command did not end by the TERM: {status:?}"
    );
}

/// **A kill of the command's whole process group ends cargo with it** (#9579's re-review):
/// cargo stays in the command's group, so a SIGKILL of that group, which no process can catch
/// or pass on, ends cargo too. In a group of its own, cargo would run on uncounted, its slot
/// freed, holding the target folder's lock that the chat's next cargo would then wait on.
#[test]
fn a_kill_of_the_commands_process_group_ends_cargo_with_it() {
    let setup = Setup::new();
    let pids = [
        PathBuf::from(format!("{}.pid", setup.log().display())),
        PathBuf::from(format!("{}.child", setup.log().display())),
    ];
    let started = Started::new(&mut setup.command(&["build"], &[("FAKE_DOES", "hang")]));
    wait_for_pid("cargo's child's pid", &pids[1]);
    let cargo = wait_for_pid("cargo's pid", &pids[0]);
    let sent = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", started.child.id())])
        .status()
        .expect("kill runs");
    assert!(sent.success());
    let status = started.ended();
    assert_eq!(status.terminating_signal(), Some(9), "{status:?}");
    let gone_by = Instant::now() + Duration::from_secs(5);
    while runs(&cargo) && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(20));
    }
    let survived = runs(&cargo);
    assert!(
        !survived,
        "cargo ran on after its command's process group was killed"
    );
}

/// **Nothing a test here started outlives it** (#10221): not even where the command itself was
/// killed first, as the test below does, and its cargo ran on in its group.
#[test]
fn what_a_test_started_ends_with_it() {
    purlis_core::unsteered!();
    let setup = Setup::new();
    let mut started = Started::new(&mut setup.command(&["build"], &[("FAKE_DOES", "hang")]));
    let left = wait_for_pid(
        "cargo's child's pid",
        &PathBuf::from(format!("{}.child", setup.log().display())),
    );
    started.child.kill().expect("SIGKILL sent");
    started.ended();
    assert!(runs(&left), "cargo's child ended with the command alone");
    drop(started);
    let gone_by = Instant::now() + Duration::from_secs(5);
    while runs(&left) && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(20));
    }
    let outlived = runs(&left);
    if outlived {
        // It holds this test's stderr, which the run around the test reads to its end: left
        // running, it would hang the test where it should fail.
        let _ = Command::new("/bin/kill").args(["-KILL", &left]).status();
    }
    assert!(!outlived, "cargo's child outlived the test");
}

/// The hook channel's part, stood in for on a bound socket: each connection's one line read,
/// and the connection handed to `slots` as its chat's lease.
fn host(listener: UnixListener, slots: Slots) {
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(connection) = connection else { return };
            let slots = slots.clone();
            std::thread::spawn(move || take(connection, &slots));
        }
    });
}

fn take(connection: UnixStream, slots: &Slots) {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while let Ok(1) = (&connection).read(&mut byte) {
        if byte[0] == b'\n' {
            break;
        }
        line.push(byte[0]);
    }
    let Ok(said) = serde_json::from_slice::<serde_json::Value>(&line) else {
        return;
    };
    let chat = u32::try_from(said["chat"].as_u64().unwrap_or(0)).unwrap_or(0);
    let label = Label::of(said["build_slot"].as_str().unwrap_or_default());
    slots.take(Owner { house: 1, chat }, label, connection);
}

/// **A killed `purlis build-slot` frees its slot** (#9577's review): SIGKILL can be neither
/// caught nor passed on, but the kernel closes the command's connection, so the host frees the
/// slot and the next chat's build runs.
#[test]
fn a_killed_build_slot_command_frees_its_slot_for_the_next_chat() {
    let first = Setup::new();
    let second = Setup::new();
    let socket = first.dir.path().join("hook.sock");
    let listener = UnixListener::bind(&socket).expect("the stand-in host binds its socket");
    let slots = Slots::new(Shape { slots: 1, width: 2 });
    host(listener, slots.clone());
    let socket = socket.display().to_string();
    let pids = [
        PathBuf::from(format!("{}.pid", first.log().display())),
        PathBuf::from(format!("{}.child", first.log().display())),
    ];
    let mut holder = Started::new(&mut first.command(
        &["build"],
        &[
            ("FAKE_DOES", "hang"),
            (purlis_core::hookwire::SOCKET_ENV, &socket),
            (purlis_core::hookwire::CHAT_ENV, "1"),
        ],
    ));
    wait_for_pid("the first build's cargo's child's pid", &pids[1]);
    wait_for_pid("the first build's cargo's pid", &pids[0]);
    let next = Started::new(&mut second.command(
        &["build"],
        &[
            (purlis_core::hookwire::SOCKET_ENV, &socket),
            (purlis_core::hookwire::CHAT_ENV, "2"),
        ],
    ));
    wait_for("the second chat to wait", || slots.counts().waiting == 1);
    assert!(
        second.logged().is_empty(),
        "the second chat built while the first held the one slot"
    );
    holder.child.kill().expect("SIGKILL sent");
    let status = next.ended();
    assert_eq!(status.exit_status(), Some(0), "{status:?}");
    assert!(
        second.logged().starts_with("build | make=[-j2 "),
        "{}",
        second.logged()
    );
}
