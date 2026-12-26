// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's cargo builds in its build slot** (#9561, the design's part 2,
//! `docs/design/build-slots.md`): `purlis build-slot` asks the host's pool for the chat's slot
//! and runs the program under a private jobserver of the slot's width; the slot is the
//! connection, so a killed build frees it; with no host, it still builds no wider than a slot.
//!
//! The host here is the real pool (`buildslots::Slots`), reached over a socket pair: a stand-in
//! for the hook channel reads the asker's one line and hands the connection on, as
//! `hookwire::serve` does once the chat's token checks. No socket is bound, so these run in a
//! sandboxed chat too. The program is a shell script that records the jobserver it was handed,
//! how many tokens its fifo holds, and when it started and ended.

#![cfg(unix)]

use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use purlis_core::buildslots::shim::{Asking, Build, STILL_RUNS_EVERY, STILL_WAITS_EVERY, run};
use purlis_core::buildslots::{Label, Owner, Shape, Slots};

/// The stand-in for cargo: records its jobserver and the tokens its fifo holds, then waits as
/// its second argument says.
const PROGRAM: &str = r#"#!/bin/sh
dir="$1"
echo "start $$" >> "$dir/log"
printf '%s\n' "$CARGO_MAKEFLAGS" > "$dir/flags"
printf '%s cargo=[%s] make=[%s] fifo=[%s] jobs=[%s]\n' "$2" "$CARGO_MAKEFLAGS" "$MAKEFLAGS" \
  "$PURLIS_BUILD_SLOT_FIFO" "$CARGO_BUILD_JOBS" >> "$dir/env"
/usr/bin/env > "$dir/environ-${2:-plain}"
if [ -n "$PURLIS_BUILD_SLOT_FIFO" ]; then
  /usr/bin/perl -e 'use Fcntl; open(my $j, "+<", $ARGV[0]) or die "$!"; fcntl($j, F_SETFL, O_NONBLOCK); my $n = sysread($j, my $b, 1024) || 0; syswrite($j, $b) if $n; print "$n\n"' "$PURLIS_BUILD_SLOT_FIFO" > "$dir/tokens"
fi
case "$2" in
  forever) echo $$ > "$dir/pid"; exec sleep 60 ;;
  sleep) sleep "$3" ;;
  seventy) exit 70 ;;
esac
echo "end $$" >> "$dir/log"
"#;

fn program(dir: &Path) -> PathBuf {
    let path = dir.join("cargo");
    std::fs::write(&path, PROGRAM).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn build(dir: &Path, shape: Shape, how: &[&str]) -> Build {
    let mut args: Vec<OsString> = vec![dir.as_os_str().to_owned()];
    args.extend(how.iter().map(OsString::from));
    Build {
        program: program(dir),
        args,
        then: None,
        label: Label::of("cargo build"),
        temp: dir.to_path_buf(),
        shape,
        jobs: None,
        forwards_signals: false,
        holds_build_output: false,
        still_runs_every: STILL_RUNS_EVERY,
    }
}

/// The hook channel's part, stood in for: each connection's one line read, byte by byte so
/// nothing past it is taken, and the connection handed to the pool as chat `chat`'s lease.
fn reaching(slots: &Slots) -> impl FnMut() -> Option<UnixStream> + Send + 'static {
    let slots = slots.clone();
    move || {
        let (mine, theirs) = UnixStream::pair().ok()?;
        let slots = slots.clone();
        std::thread::spawn(move || {
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            while let Ok(1) = (&theirs).read(&mut byte) {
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
            slots.take(Owner { house: 1, chat }, label, theirs);
        });
        Some(mine)
    }
}

/// Runs `build` as chat `chat`, reaching the pool with `connect`, on a thread: its exit code
/// arrives on the receiver.
fn running(
    build: Build,
    chat: u32,
    mut connect: impl FnMut() -> Option<UnixStream> + Send + 'static,
) -> mpsc::Receiver<i32> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut asking = Asking {
            connect: &mut connect,
            chat,
            token: None,
            reconnects_for: Duration::from_millis(200),
            first_answer_within: Duration::from_secs(10),
            quiet_at_most: Duration::from_secs(60),
            still_waits_every: STILL_WAITS_EVERY,
        };
        let code = run(&build, Some(&mut asking), &mut |said| {
            let _ = writeln!(std::io::stderr(), "chat {chat}: {said}");
        })
        .code();
        let _ = tx.send(code);
    });
    rx
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn wait_for(what: &str, until: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !until() {
        assert!(Instant::now() < deadline, "waited 30 s for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A way to reach the host, or none.
type Connect = Box<dyn FnMut() -> Option<UnixStream> + Send>;

/// The most builds the log shows running at once.
fn most_at_once(log: &str) -> usize {
    let (mut running, mut most) = (0usize, 0usize);
    for line in log.lines() {
        if line.starts_with("start") {
            running += 1;
            most = most.max(running);
        } else if line.starts_with("end") {
            running = running.saturating_sub(1);
        }
    }
    most
}

/// **The shim's cargo sees a jobserver of the slot's width**: its fifo, named in
/// `CARGO_MAKEFLAGS`, holds `width - 1` tokens, cargo's implicit one making the width.
#[test]
fn the_shims_cargo_sees_a_jobserver_of_its_slots_width() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let shape = Shape { slots: 2, width: 3 };
    let slots = Slots::new(shape);
    let code = running(build(dir.path(), shape, &[]), 7, reaching(&slots))
        .recv_timeout(Duration::from_secs(30))
        .expect("the build ended");
    assert_eq!(code, 0);
    let flags = read(&dir.path().join("flags"));
    assert!(
        flags.contains("--jobserver-auth=fifo:") && flags.starts_with("-j3 "),
        "cargo was handed no jobserver of 3: {flags:?}"
    );
    assert_eq!(
        read(&dir.path().join("tokens")).trim(),
        "2",
        "the slot's fifo holds width - 1 tokens"
    );
    let fifo = flags.trim().rsplit("fifo:").next().unwrap_or_default();
    assert!(
        !Path::new(fifo).exists(),
        "the fifo is removed as the build ends"
    );
    wait_for("the slot to be let go", || slots.counts().held == 0);
}

/// **A chat that asks for fewer jobs builds narrower than its slot** (#10429): what it is told to do
/// once a build of its was ended for want of memory. One that asks for more gets its slot's width.
#[test]
fn a_build_asked_for_with_fewer_jobs_runs_narrower_than_its_slot() {
    purlis_core::unsteered!();
    let shape = Shape { slots: 1, width: 4 };
    for (jobs, tokens) in [(2, "1"), (9, "3")] {
        let dir = tempfile::tempdir().unwrap();
        let mut build = build(dir.path(), shape, &[]);
        build.jobs = Some(jobs);
        let code = running(build, 7, reaching(&Slots::new(shape)))
            .recv_timeout(Duration::from_secs(30))
            .expect("the build ended");
        assert_eq!(code, 0);
        assert_eq!(read(&dir.path().join("tokens")).trim(), tokens, "{jobs}");
    }
}

/// **Two chats' builds never take more than the pool's slots**: four chats, two slots, and at
/// most two builds running at any moment, every one of them run.
#[test]
fn chats_builds_never_run_more_at_once_than_the_pools_slots() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let shape = Shape { slots: 2, width: 2 };
    let slots = Slots::new(shape);
    // Every chat's program is written before any chat starts: a build that execs its program
    // while another rewrites it, or while a sibling's fork still holds the write open, fails
    // with "Text file busy" (#9588's red).
    let builds: Vec<_> = (1..=4)
        .map(|chat| (chat, build(dir.path(), shape, &["sleep", "0.4"])))
        .collect();
    let ends: Vec<_> = builds
        .into_iter()
        .map(|(chat, build)| running(build, chat, reaching(&slots)))
        .collect();
    for end in ends {
        assert_eq!(end.recv_timeout(Duration::from_secs(30)), Ok(0));
    }
    let log = read(&dir.path().join("log"));
    assert_eq!(
        log.lines().filter(|l| l.starts_with("start")).count(),
        4,
        "{log}"
    );
    assert!(
        most_at_once(&log) <= 2,
        "more builds ran at once than the pool has slots:\n{log}"
    );
}

/// **A killed cargo frees its slot**: the shim ends with it, its connection closes, and the
/// chat waiting behind it builds.
#[test]
fn a_killed_cargo_frees_its_slot_for_the_next_chat() {
    purlis_core::unsteered!();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let shape = Shape { slots: 1, width: 2 };
    let slots = Slots::new(shape);
    // The second program is written before the first build starts (see the test above).
    let second_build = build(second.path(), shape, &[]);
    let killed = running(
        build(first.path(), shape, &["forever"]),
        1,
        reaching(&slots),
    );
    let pid = first.path().join("pid");
    wait_for("the first build to start", || !read(&pid).trim().is_empty());
    let next = running(second_build, 2, reaching(&slots));
    wait_for("the second chat to wait", || slots.counts().waiting == 1);
    assert!(
        read(&second.path().join("log")).is_empty(),
        "the second chat built while the first held the one slot"
    );
    let killed_by = purlis_core::forklock::output(
        std::process::Command::new("kill").args(["-9", read(&pid).trim()]),
    )
    .unwrap();
    assert!(killed_by.status.success());
    assert_eq!(
        killed.recv_timeout(Duration::from_secs(30)),
        Ok(128 + 9),
        "the shim ends with its killed cargo's signal"
    );
    assert_eq!(next.recv_timeout(Duration::from_secs(30)), Ok(0));
    assert!(read(&second.path().join("log")).contains("end"));
}

/// **With the app gone, the build runs at once, capped at a slot's width**: no socket that
/// answers, a host that ends the request unanswered, or one that names a width wider than a
/// slot: each builds under a jobserver of the slot's width, never the core count.
#[test]
fn with_the_app_gone_a_build_runs_at_once_no_wider_than_a_slot() {
    purlis_core::unsteered!();
    let shape = Shape::of(12);
    assert_eq!(shape.width, 4);
    let nothing = || None::<UnixStream>;
    let hangs_up = || {
        let (mine, theirs) = UnixStream::pair().ok()?;
        drop(theirs);
        Some(mine)
    };
    let too_wide = || {
        let (mine, theirs) = UnixStream::pair().ok()?;
        std::thread::spawn(move || {
            let mut line = [0u8; 512];
            let _ = (&theirs).read(&mut line);
            purlis_core::buildslots::refuse(theirs, "an older app", 64);
        });
        Some(mine)
    };
    let hosts: Vec<(&str, Connect)> = vec![
        ("no socket", Box::new(nothing)),
        ("a host that hangs up", Box::new(hangs_up)),
        ("a host naming 64 cores", Box::new(too_wide)),
    ];
    for (host, connect) in hosts {
        let dir = tempfile::tempdir().unwrap();
        let code = running(build(dir.path(), shape, &[]), 3, connect)
            .recv_timeout(Duration::from_secs(30))
            .expect("the build ended");
        assert_eq!(code, 0, "{host}");
        assert!(
            read(&dir.path().join("flags")).starts_with("-j4 "),
            "{host}: {:?}",
            read(&dir.path().join("flags"))
        );
        assert_eq!(read(&dir.path().join("tokens")).trim(), "3", "{host}");
        assert!(
            dir.path()
                .join(purlis_core::buildslots::shim::TOLD_UNSLOTTED)
                .exists(),
            "{host}: the chat is told once that it builds unslotted"
        );
    }
}

/// **A build's exit is its own, and it runs once** (#8558, #9626's review): under the clamp below
/// the window, a build that exits 70 is not read as the wrapper's refusal and run again plain,
/// and a program that cannot be started says so as purlis says it, with 127, and not in the
/// wrapper's words.
#[test]
fn a_build_that_exits_70_runs_once_and_a_missing_program_says_purlis_could_not_start_it() {
    purlis_core::unsteered!();
    let shape = Shape::of(12);
    let dir = tempfile::tempdir().unwrap();
    let mut said = Vec::new();
    let code = run(&build(dir.path(), shape, &["seventy"]), None, &mut |line| {
        said.push(line.to_owned());
    })
    .code();
    assert_eq!(code, 70, "{said:?}");
    assert_eq!(
        read(&dir.path().join("log")).matches("start").count(),
        1,
        "the build ran more than once"
    );

    let gone = tempfile::tempdir().unwrap();
    let mut missing = build(gone.path(), shape, &[]);
    missing.program = gone.path().join("no-such-cargo");
    let mut said = Vec::new();
    let code = run(&missing, None, &mut |line| said.push(line.to_owned())).code();
    assert_eq!(code, 127, "{said:?}");
    assert!(
        said.iter()
            .any(|line| line.starts_with("purlis: ") && line.contains("did not start")),
        "{said:?}"
    );
}

/// **The run half of `cargo run` is handed no fifo** (#9577's review): its program may start a
/// cargo of its own, which must ask for its own slot. Handed the fifo, that cargo would read
/// itself as nested, run at once and go uncounted. So the run half gets no fifo variable at
/// all, and `CARGO_BUILD_JOBS` of the slot's width for its own fresh check.
#[test]
fn the_run_half_of_cargo_run_is_handed_no_fifo() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let shape = Shape { slots: 1, width: 3 };
    let slots = Slots::new(shape);
    let mut split = build(dir.path(), shape, &["build-half"]);
    split.then = Some(vec![
        dir.path().as_os_str().to_owned(),
        OsString::from("run-half"),
    ]);
    let code = running(split, 4, reaching(&slots))
        .recv_timeout(Duration::from_secs(30))
        .expect("the build ended");
    assert_eq!(code, 0);
    let env = read(&dir.path().join("env"));
    let lines: Vec<&str> = env.lines().collect();
    assert_eq!(lines.len(), 2, "{env}");
    assert!(
        lines[0].starts_with("build-half cargo=[-j3 --jobserver-auth=fifo:"),
        "{env}"
    );
    assert_eq!(
        lines[1], "run-half cargo=[] make=[] fifo=[] jobs=[3]",
        "the run half is handed the slot's jobserver"
    );
}

/// The environment the program saw in its run named `half`, read as `name=value` lines.
fn environ(dir: &Path, half: &str) -> std::collections::HashMap<String, OsString> {
    read(&dir.join(format!("environ-{half}")))
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.to_owned(), OsString::from(value)))
        .collect()
}

/// **A build in a temp folder whose path has a space is still read as nested inside it**
/// (#9579's re-review): no fifo can be named there, so the build half runs with
/// `CARGO_BUILD_JOBS` alone, and a cargo started inside it must still know it runs inside a
/// slotted build, or it would ask for its chat's one slot and wait behind its own parent.
/// The run half of a `cargo run` is not inside one: its cargo asks for a slot of its own.
#[test]
fn a_build_whose_temp_folder_has_a_space_is_still_read_as_nested_inside_it() {
    purlis_core::unsteered!();
    let outer = tempfile::tempdir().unwrap();
    let dir = outer.path().join("a folder");
    std::fs::create_dir(&dir).unwrap();
    let shape = Shape { slots: 1, width: 3 };
    let slots = Slots::new(shape);
    let mut split = build(&dir, shape, &["build-half"]);
    split.then = Some(vec![dir.as_os_str().to_owned(), OsString::from("run-half")]);
    let code = running(split, 5, reaching(&slots))
        .recv_timeout(Duration::from_secs(30))
        .expect("the build ended");
    assert_eq!(code, 0);
    let (built, ran) = (environ(&dir, "build-half"), environ(&dir, "run-half"));
    assert_eq!(
        built.get("CARGO_BUILD_JOBS"),
        Some(&OsString::from("3")),
        "no fifo, so the slot's width by CARGO_BUILD_JOBS: {built:?}"
    );
    assert!(!built.contains_key("PURLIS_BUILD_SLOT_FIFO"), "{built:?}");
    assert!(
        purlis_core::buildslots::shim::inside_a_slotted_build(&|name| built.get(name).cloned()),
        "a cargo inside the build half would wait behind its own parent: {built:?}"
    );
    assert!(
        !purlis_core::buildslots::shim::inside_a_slotted_build(&|name| ran.get(name).cloned()),
        "a cargo the run half starts must ask for its own slot: {ran:?}"
    );
}

/// The build script each crate of [`a_real_cargo_told_8_jobs_runs_its_slots_width`] runs: it
/// logs its start and end to the file `SLOT_LOG` names, sleeping between.
const BUILD_SCRIPT: &str = r#"use std::io::Write as _;
fn line(what: &str) {
    let path = env!("SLOT_LOG");
    let mut log = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
    // One write a line: two scripts start together, and `writeln!` on a file writes in pieces.
    log.write_all(format!("{what} {}\n", std::process::id()).as_bytes()).unwrap();
}
fn main() {
    line("start");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    line("end");
}
"#;

/// **A real cargo told `-j 8` runs no more than its slot's width at once** (#9577's review):
/// six crates whose build scripts each log their start and end and sleep, built by the cargo
/// that runs these tests, in a slot 2 wide. cargo honours the jobserver over its own `-j`.
#[test]
fn a_real_cargo_told_8_jobs_runs_its_slots_width() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    let log = dir.path().join("scripts.log");
    let members: Vec<String> = (1..=6).map(|n| format!("c{n}")).collect();
    std::fs::create_dir_all(&ws).unwrap();
    let listed: Vec<String> = members.iter().map(|m| format!("{m:?}")).collect();
    std::fs::write(
        ws.join("Cargo.toml"),
        format!(
            "[workspace]\nresolver = \"2\"\nmembers = [{}]\n",
            listed.join(", ")
        ),
    )
    .unwrap();
    for member in &members {
        let crate_dir = ws.join(member);
        std::fs::create_dir_all(crate_dir.join("src")).unwrap();
        std::fs::write(
            crate_dir.join("Cargo.toml"),
            format!("[package]\nname = {member:?}\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )
        .unwrap();
        std::fs::write(crate_dir.join("src/lib.rs"), "").unwrap();
        std::fs::write(crate_dir.join("build.rs"), BUILD_SCRIPT).unwrap();
    }
    let cargo = std::env::var_os("CARGO").map_or_else(|| PathBuf::from("cargo"), PathBuf::from);
    let shape = Shape { slots: 1, width: 2 };
    let slots = Slots::new(shape);
    let manifest = ws.join("Cargo.toml");
    let target = dir.path().join("target");
    let mut args: Vec<OsString> = ["build", "-j", "8", "--offline", "--quiet"]
        .iter()
        .map(OsString::from)
        .collect();
    // The log's path reaches the build scripts as they are compiled: `env!` in each.
    args.extend([
        OsString::from("--config"),
        OsString::from(format!("env.SLOT_LOG={:?}", log.display().to_string())),
        OsString::from("--manifest-path"),
        manifest.into_os_string(),
        OsString::from("--target-dir"),
        target.into_os_string(),
    ]);
    let real = Build {
        program: cargo,
        args,
        then: None,
        label: Label::of("cargo build"),
        temp: dir.path().to_path_buf(),
        shape,
        jobs: None,
        forwards_signals: false,
        holds_build_output: false,
        still_runs_every: STILL_RUNS_EVERY,
    };
    let code = running(real, 5, reaching(&slots))
        .recv_timeout(Duration::from_secs(300))
        .expect("the build ended");
    assert_eq!(code, 0);
    let ran = read(&log);
    assert_eq!(
        ran.lines().filter(|l| l.starts_with("start")).count(),
        6,
        "{ran}"
    );
    assert!(
        most_at_once(&ran) <= 2,
        "cargo ran more build scripts at once than its slot's width:\n{ran}"
    );
}
