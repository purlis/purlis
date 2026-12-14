// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixStream;
use std::path::Path;

use super::*;
use crate::buildslots::{How, Said, Shape};

fn words(line: &str) -> Vec<OsString> {
    line.split_whitespace().map(OsString::from).collect()
}

#[test]
fn heavy_cargo_commands_take_a_slot_under_their_label_after_the_global_flags() {
    for (line, label) in [
        ("build --release", "cargo build"),
        ("b", "cargo build"),
        ("+nightly test -p x", "cargo test"),
        ("--locked -C crates/a check", "cargo check"),
        ("--config net.offline=true clippy", "cargo clippy"),
        (
            "--color=always -Zunstable-options nextest run",
            "cargo nextest",
        ),
        ("-v t", "cargo test"),
    ] {
        assert_eq!(
            read_cargo(&words(line)),
            Cargo::Slotted(Label::of(label)),
            "{line}"
        );
    }
}

#[test]
fn light_cargo_commands_and_what_cannot_be_read_run_at_once() {
    for line in [
        "fmt",
        "metadata --format-version 1",
        "my-alias",
        "",
        "--version",
        "tree",
    ] {
        assert_eq!(read_cargo(&words(line)), Cargo::AtOnce, "{line:?}");
    }
}

#[test]
fn cargo_run_is_slotted_as_a_build_of_its_arguments_up_to_its_dashes() {
    assert_eq!(
        read_cargo(&words("--locked run --release -p app -- --port 3000")),
        Cargo::Run {
            build: words("--locked build --release -p app"),
            json: false,
        }
    );
}

/// **Help is never slotted** (#9577's review): `cargo run --help` would print cargo's help
/// twice, once for each half, and wait for a slot to do it. A `--help` after the run's dashes
/// is the program's, and the run stays split.
#[test]
fn a_cargo_commands_help_runs_at_once() {
    for line in ["run --help", "r -h", "build --help", "test -p x -h"] {
        assert_eq!(read_cargo(&words(line)), Cargo::AtOnce, "{line}");
    }
    assert_eq!(
        read_cargo(&words("run -- --help")),
        Cargo::Run {
            build: words("build"),
            json: false,
        }
    );
}

/// **`cargo run` asking for JSON messages says so** (#9577's review): its build half's messages
/// are printed again by its run half, so the build half's are held back.
#[test]
fn cargo_run_asking_for_json_messages_is_read_as_such() {
    for line in [
        "run --message-format=json",
        "run --message-format json-diagnostic-short",
        "run --message-format=short,json-render-diagnostics",
    ] {
        assert!(
            matches!(read_cargo(&words(line)), Cargo::Run { json: true, .. }),
            "{line}"
        );
    }
    for line in [
        "run",
        "run --message-format=short",
        "run -- --message-format=json",
    ] {
        assert!(
            matches!(read_cargo(&words(line)), Cargo::Run { json: false, .. }),
            "{line}"
        );
    }
}

/// **A fifo is never made where a space would split `MAKEFLAGS`** (#9577's review): make and
/// cargo split the variable at whitespace, and quote nothing, so a fifo in a folder named with
/// a space would be read as some other path. The build falls back to `CARGO_BUILD_JOBS`.
#[test]
fn no_fifo_is_made_in_a_folder_whose_name_has_a_space() {
    let dir = tempfile::tempdir().unwrap();
    let spaced = dir.path().join("a folder");
    std::fs::create_dir(&spaced).unwrap();
    assert!(Jobserver::make(&spaced, 3).is_err());
    assert_eq!(std::fs::read_dir(&spaced).unwrap().count(), 0);
    let plain = Jobserver::make(dir.path(), 3).unwrap();
    assert!(!plain.flags().contains("a folder"));
}

/// Asks for a slot on `host`'s end of a socket pair, on a thread, with short limits: what the
/// asking came to, or `None` where it did not end within 5 s.
fn asked_of(host: impl FnOnce(UnixStream) + Send + 'static) -> Option<(usize, How)> {
    let (mine, theirs) = UnixStream::pair().unwrap();
    std::thread::spawn(move || host(theirs));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut mine = Some(mine);
        let mut connect = move || mine.take();
        let mut asking = Asking {
            connect: &mut connect,
            chat: 1,
            token: None,
            reconnects_for: Duration::from_millis(100),
            first_answer_within: Duration::from_millis(300),
            quiet_at_most: Duration::from_millis(900),
        };
        let asked = ask(
            Some(&mut asking),
            Label::of("cargo build"),
            Shape::of(12),
            &mut |_| {},
        );
        let _ = tx.send((asked.width, asked.how));
    });
    rx.recv_timeout(Duration::from_secs(5)).ok()
}

/// **An app that takes the line and never answers does not hold the build for ever** (#9577's
/// review): past [`FIRST_ANSWER_WITHIN`] the build runs unslotted, a slot wide.
#[test]
fn an_app_that_never_answers_lets_the_build_run_a_slot_wide() {
    let asked = asked_of(|host| {
        std::thread::sleep(Duration::from_secs(30));
        drop(host);
    });
    assert_eq!(asked, Some((4, How::Unslotted)), "the asking hung");
}

/// **An app that says a place and then nothing more lets the build go narrow** (#9577's
/// review): past [`QUIET_AT_MOST`] of silence, though the host says each place again every
/// minute, the build runs as one past its wait would, narrow.
#[test]
fn an_app_that_falls_silent_after_a_place_lets_the_build_run_narrow() {
    let asked = asked_of(|mut host| {
        let _ = host.write_all(
            &Said::Place {
                place: 2,
                held: 3,
                slots: 3,
            }
            .line(),
        );
        std::thread::sleep(Duration::from_secs(30));
    });
    assert_eq!(asked, Some((2, How::Unslotted)), "the asking hung");
}

fn runnable(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_real_program_is_the_next_on_path_that_is_no_shim() {
    let dir = tempfile::tempdir().unwrap();
    let (shims, other_shims, real) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("c"),
    );
    for folder in [&shims, &other_shims, &real] {
        std::fs::create_dir(folder).unwrap();
    }
    let shim = shims.join("cargo");
    runnable(&shim, "#!/bin/sh\nexec true\n");
    runnable(
        &other_shims.join("cargo"),
        &shim_text(Path::new("/x/purlis"), "cargo"),
    );
    runnable(&real.join("cargo"), "#!/bin/sh\n");
    let path = std::env::join_paths([&shims, &other_shims, &real]).unwrap();
    assert_eq!(
        real_program("cargo", Some(&path), Some(&shim)),
        Ok(real.join("cargo")),
        "skips the shim by identity and another by its mark"
    );
    let only_shims = std::env::join_paths([&shims, &other_shims]).unwrap();
    assert!(real_program("cargo", Some(&only_shims), Some(&shim)).is_err());
}

#[test]
fn a_shim_runs_purlis_build_slot_by_its_absolute_path_and_names_itself() {
    let text = shim_text(Path::new("/Applications/pur lis/purlis"), "cargo");
    assert!(text.starts_with("#!/bin/sh\n"));
    assert!(text.contains(MARK));
    assert!(
        text.contains("PURLIS_BUILD_SLOT_SHIM=\"$0\" exec '/Applications/pur lis/purlis' build-slot cargo -- \"$@\""),
        "{text}"
    );
}

#[test]
fn a_build_inside_a_slotted_build_finds_its_fifo_while_it_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let jobserver = Jobserver::make(dir.path(), 3).unwrap();
    let flags = jobserver.flags();
    let fifo = jobserver.path().to_owned();
    let by_flags = |name: &str| (name == "CARGO_MAKEFLAGS").then(|| OsString::from(&flags));
    let by_name = |name: &str| (name == FIFO_ENV).then(|| fifo.clone().into_os_string());
    assert_eq!(inherited_fifo(&by_flags), Some(fifo.clone()));
    assert_eq!(inherited_fifo(&by_name), Some(fifo.clone()));
    assert_eq!(inherited_fifo(&|_| None), None);
    drop(jobserver);
    assert!(!fifo.exists());
    assert_eq!(
        inherited_fifo(&by_flags),
        None,
        "a fifo that is gone is no build's"
    );
}

/// #9586: a process that outlived its slotted build keeps the build's marker after the fifo
/// is gone, and a cargo it runs later asks for a slot of its own. The marker alone counts only
/// where no fifo is named (the build half that could name none).
#[test]
fn a_cargo_run_by_a_process_that_outlived_its_slotted_build_asks_for_a_slot_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let jobserver = Jobserver::make(dir.path(), 3).unwrap();
    let flags = OsString::from(jobserver.flags());
    let fifo = jobserver.path().to_owned().into_os_string();
    let built = |name: &str| match name {
        INSIDE_ENV => Some(OsString::from("1")),
        FIFO_ENV => Some(fifo.clone()),
        "CARGO_MAKEFLAGS" | "MAKEFLAGS" => Some(flags.clone()),
        _ => None,
    };
    assert!(inside_a_slotted_build(&built), "while its build runs");
    drop(jobserver);
    assert!(
        !inside_a_slotted_build(&built),
        "the fifo is gone, so the marker it was set beside says nothing"
    );
    let by_flags_only = |name: &str| (name != FIFO_ENV).then(|| built(name)).flatten();
    assert!(!inside_a_slotted_build(&by_flags_only));
    let marked_alone = |name: &str| (name == INSIDE_ENV).then(|| OsString::from("1"));
    assert!(
        inside_a_slotted_build(&marked_alone),
        "a build half that could name no fifo"
    );
    assert!(!inside_a_slotted_build(&|_| None));
}

#[test]
fn places_are_said_as_ordinals() {
    let said: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 101].map(ordinal).to_vec();
    assert_eq!(
        said,
        [
            "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st"
        ]
    );
    assert_eq!(spoken(Duration::from_secs(100)), "1m 40s");
    assert_eq!(spoken(Duration::from_secs(40)), "40s");
}

/// **The shim's folder goes first on `PATH` inside the chat's sandbox alone** (#9561): where
/// the shim cannot be touched, as the sandbox refuses it (a `uchg` flag stands in for it), the
/// file Claude Code reads puts its folder first; outside, the person's `PATH` is left as it was.
#[cfg(target_os = "macos")]
#[test]
fn the_shims_folder_goes_first_on_path_inside_the_chats_sandbox_alone() {
    let dir = tempfile::tempdir().unwrap();
    let bin = write_shims(dir.path(), Path::new("/usr/bin/true")).unwrap();
    let file = dir.path().join("claude-env.sh");
    std::fs::write(&file, path_script(&bin)).unwrap();
    let path_after = |shell: &str, sourced: bool| {
        let line = if sourced {
            format!(". '{}'; printf %s \"$PATH\"", file.display())
        } else {
            "printf %s \"$PATH\"".to_owned()
        };
        let out = crate::forklock::output(
            std::process::Command::new(shell)
                .args(["-c", &line])
                .env_clear()
                .env("PATH", "/usr/bin:/bin"),
        )
        .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let chflags = |flag: &str| {
        crate::forklock::output(
            std::process::Command::new("/usr/bin/chflags")
                .arg(flag)
                .arg(bin.join("cargo")),
        )
        .unwrap()
    };
    let shells = ["/bin/sh", "/bin/zsh", "/bin/bash"];
    // What each shell's own start files make of the PATH, without the file.
    let own: Vec<String> = shells
        .iter()
        .map(|shell| path_after(shell, false))
        .collect();
    for (shell, own) in shells.iter().zip(&own) {
        assert_eq!(&path_after(shell, true), own, "{shell}, outside");
    }
    assert!(chflags("uchg").status.success());
    let inside: Vec<String> = shells.iter().map(|shell| path_after(shell, true)).collect();
    chflags("nouchg");
    for ((shell, own), said) in shells.iter().zip(&own).zip(inside) {
        assert_eq!(said, format!("{}:{own}", bin.display()), "{shell}, inside");
    }
}

/// **A waiter held past the old ceiling keeps waiting while the host speaks, and gives up only
/// on its silence** (#9579's re-review): with the one narrow seat taken, a healthy host holds a
/// build past 22 minutes of its clock, repeating its place each minute. The shim waits as long
/// as lines keep coming, however long that is, and goes narrow only once the host has said
/// nothing for its silence window (here 1.5 s of real time; the host's clock is a test's).
#[test]
fn a_waiter_keeps_waiting_while_the_host_speaks_and_gives_up_on_its_silence() {
    use crate::buildslots::{Owner, Slots, WAITS_AT_MOST};
    use std::io::BufRead as _;
    use std::sync::{Arc, Mutex};
    let start = Instant::now();
    let now = Arc::new(Mutex::new(start));
    let clock = {
        let now = Arc::clone(&now);
        Arc::new(move || *now.lock().expect("the time"))
    };
    let slots = Slots::with_clock(Shape { slots: 1, width: 4 }, clock);
    let chat = |chat| Owner { house: 1, chat };
    let held = |owner| {
        let (asker, host) = UnixStream::pair().unwrap();
        slots.take(owner, Label::ABuild, host);
        let mut asker = std::io::BufReader::new(asker);
        let mut first = String::new();
        asker.read_line(&mut first).unwrap();
        asker
    };
    // Chat 1 holds the slot; chat 2 waits, and takes the one narrow seat at 20 minutes.
    let _holder = held(chat(1));
    let _narrow = held(chat(2));
    let (mine, theirs) = UnixStream::pair().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let said = Arc::new(Mutex::new(Vec::<String>::new()));
    let heard = Arc::clone(&said);
    std::thread::spawn(move || {
        let mut mine = Some(mine);
        let mut connect = move || mine.take();
        let mut asking = Asking {
            connect: &mut connect,
            chat: 3,
            token: None,
            reconnects_for: Duration::from_millis(100),
            first_answer_within: Duration::from_secs(5),
            quiet_at_most: Duration::from_millis(1500),
        };
        let asked = ask(
            Some(&mut asking),
            Label::ABuild,
            Shape { slots: 1, width: 4 },
            &mut |line| heard.lock().unwrap().push(line.to_owned()),
        );
        let _ = tx.send((asked.width, asked.how, asked.why));
    });
    // The hook channel's part: the asker's one line read, then its connection handed on.
    let mut byte = [0u8; 1];
    while let Ok(1) = std::io::Read::read(&mut &theirs, &mut byte) {
        if byte[0] == b'\n' {
            break;
        }
    }
    slots.take(chat(3), Label::ABuild, theirs);
    // 40 minutes of the host's clock, a minute each 150 ms: 6 s of real time, four times the
    // silence window, with a line each minute.
    for minute in 1..=40u32 {
        *now.lock().unwrap() = start + Duration::from_secs(60) * minute;
        slots.look_now();
        std::thread::sleep(Duration::from_millis(150));
        assert!(
            rx.try_recv().is_err(),
            "the waiter gave up at minute {minute} while the host spoke: {:?}",
            said.lock().unwrap()
        );
    }
    assert!(Duration::from_secs(60) * 40 > WAITS_AT_MOST + Duration::from_secs(2 * 60));
    assert_eq!(slots.counts().overflow, 1);
    assert_eq!(slots.counts().waiting, 1);
    // The host falls silent: the waiter goes narrow once its window has passed.
    let silent = Instant::now();
    let (width, how, why) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the waiter gave up on the silence");
    assert!(
        silent.elapsed() >= Duration::from_millis(1200),
        "{:?}",
        silent.elapsed()
    );
    assert_eq!((width, how), (2, How::Unslotted));
    assert!(why.unwrap_or_default().contains("said nothing"));
}
