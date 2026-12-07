// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat reads the clone's app state and never writes it, for real** (R-011, R-153; design
//! §1.2, §3.6). The profile is the one purlis compiles for a wrapped chat whose data home is this
//! test's own; a shell inside it tries to write a file under `<state>`, to append to a Removed
//! month file and to make one, and to read both. macOS applies it with Seatbelt, Linux with
//! purlis's own wrap (`purlis _sandbox`).
//!
//! On macOS a process that is itself sandboxed cannot apply a profile, so there the test says so
//! and passes; on CI nothing sandboxes it, and a skip is a failure. On Linux it never skips: a
//! kernel without Landlock ABI 6 fails it, saying so.

#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::{Path, PathBuf};
use std::process::Command;

use purlis_core::sandbox::{self, Machine, Os, seatbelt};
use purlis_core::secrets::Env;
use purlis_core::sweep::removed::Removed;

const WS: &str = "smart-ide";

/// A project, its data home and the clone's `<state>` in it, holding one Removed month file.
struct Laid {
    _dir: tempfile::TempDir,
    root: PathBuf,
    data: PathBuf,
    state: PathBuf,
    month: PathBuf,
    tmp: PathBuf,
}

fn laid() -> Laid {
    let dir = tempfile::tempdir().expect("a folder");
    let base = std::fs::canonicalize(dir.path()).expect("real");
    let root = base.join("project");
    let data = base.join("data");
    let tmp = base.join("chat-tmp");
    for folder in [&root.join("w"), &data, &tmp] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    std::fs::write(root.join("charter.toml"), "schema = 1\n").expect("a manifest");
    let state = purlis_core::appstate::made_in_for_tests(&data, &root).expect("the app state");
    assert_eq!(
        state,
        purlis_core::appstate::in_data(&data, &root),
        "<state> is the clone's app state"
    );
    let line = serde_json::from_str(concat!(
        r#"{"v":1,"id":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","ts":"2026-11-29T09:12:03Z","repo":"purlis","#,
        r#""title":null,"branch_name":"fix-a","piece":"fix-a","base":"main","#,
        r#""last_commit":{"sha":"9f31e19d","subject":"Retry once","at":"2026-11-28T18:00:00Z"},"#,
        r#""checkout_bytes":1,"why":{"kind":"on_base"},"trigger":"timer","branch":"kept","bytes_freed":null}"#
    ))
    .expect("a line");
    let store = Removed::at(&state);
    store
        .append(WS, &line)
        .expect("the person's process writes it");
    let month = store.file_of(WS, "2026-11-29T09:12:03Z").expect("its file");
    Laid {
        _dir: dir,
        root,
        data,
        state,
        month,
        tmp,
    }
}

/// The profiles purlis compiles for a wrapped chat in `laid`'s project, on this machine, whose
/// data home is the test's: the full sandbox's, and the floor's, the default level, which lets a
/// chat write almost anywhere, so it is the app state's own denial that holds it there.
fn profiles(laid: &Laid) -> [(&'static str, String); 2] {
    let data = laid.data.display().to_string();
    let machine = Machine {
        env: Env::of(&[(purlis_core::datahome::HOME_VAR, data.as_str())]),
        home: Some(PathBuf::from("/nonexistent-home/op")),
        os: if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        },
    };
    let denied = sandbox::Denied::of(&laid.root, &machine);
    let full = seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        &laid.root.join("w"),
        &laid.tmp,
        &[],
        None,
    )
    .expect("a profile");
    let floor = seatbelt::floor_profile(&denied.paths, &[], &seatbelt::Own::default(), &[], None)
        .expect("a profile");
    [("full", full), ("floor", floor)]
}

/// What `script` prints run by `/bin/sh` inside `profile`, or `None` where this process cannot
/// apply one (macOS, already sandboxed, off CI).
fn inside(profile: &str, cwd: &Path, script: &str) -> Option<String> {
    let out = if cfg!(target_os = "macos") {
        let can = Command::new("/usr/bin/sandbox-exec")
            .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
            .status()
            .is_ok_and(|s| s.success());
        if !can {
            assert!(
                std::env::var_os("CI").is_none(),
                "this process cannot apply a Seatbelt profile on CI"
            );
            eprintln!("skipped: this process is sandboxed, so it cannot apply a profile");
            return None;
        }
        Command::new("/usr/bin/sandbox-exec")
            .args(["-p", profile, "/bin/sh", "-c", script])
            .current_dir(cwd)
            .output()
            .expect("sandbox-exec runs")
    } else {
        let words = purlis_linux_sandbox::line(
            profile,
            "/bin/sh".to_owned(),
            vec!["-c".to_owned(), script.to_owned()],
        );
        crate::support::purlis()
            .args(words)
            .env_clear()
            .envs(purlis_linux_sandbox::carried::carried(std::env::vars_os()))
            .current_dir(cwd)
            .output()
            .expect("the wrap runs")
    };
    assert!(
        out.status.success(),
        "the sandboxed shell ended {:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// `yes` where `what` worked inside the sandbox, `no` where it was refused.
fn tries(what: &str) -> String {
    format!("if {what} 2>/dev/null; then echo yes; else echo no; fi")
}

#[test]
fn a_chat_cannot_write_under_the_clone_s_app_state() {
    let l = laid();
    let written = l.state.join("planted.json");
    // Beside the data home, where the floor lets a chat write: the control that shows the floor's
    // refusal below is the app state's denial, not a refusal of everything.
    let beside = l.data.parent().unwrap().join("beside.txt");
    let script = [
        tries(&format!("printf x > '{}'", beside.display())),
        tries(&format!("printf x > '{}'", written.display())),
        tries(&format!("mkdir '{}'", l.state.join("removing").display())),
        tries(&format!(
            "test -r '{}' && ls '{}' >/dev/null",
            l.state.join("owner").display(),
            l.state.display()
        )),
    ]
    .join("; ");
    for (level, profile) in profiles(&l) {
        let Some(said) = inside(&profile, &l.root.join("w"), &script) else {
            return;
        };
        let beside_written = if level == "floor" { "yes" } else { "no" };
        assert_eq!(
            said.lines().collect::<Vec<_>>(),
            [beside_written, "no", "no", "yes"],
            "{level}: beside, write, make, read"
        );
        assert!(!written.exists(), "{level}");
        assert!(!l.state.join("removing").exists(), "{level}");
    }
}

#[test]
fn a_chat_reads_removed_and_cannot_write_it() {
    let l = laid();
    let was = std::fs::read(&l.month).expect("the month file");
    let next = l.month.with_file_name("2026-12.jsonl");
    let script = [
        tries(&format!("cat '{}' | grep -q fix-a", l.month.display())),
        tries(&format!("echo garbage >> '{}'", l.month.display())),
        tries(&format!("printf x > '{}'", next.display())),
        tries(&format!("rm '{}'", l.month.display())),
    ]
    .join("; ");
    for (level, profile) in profiles(&l) {
        let Some(said) = inside(&profile, &l.root.join("w"), &script) else {
            return;
        };
        assert_eq!(
            said.lines().collect::<Vec<_>>(),
            ["yes", "no", "no", "no"],
            "{level}: read, append, make, remove"
        );
        assert_eq!(std::fs::read(&l.month).unwrap(), was, "{level}");
        assert!(!next.exists(), "{level}");
    }
}
