// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-517, tried for real: a chat can neither read nor write either trash place** (A3a, #8146).
//! The denials purlis compiles for a chat of a project (`sandbox::Denied::of`), as purlis's own
//! wrap's profile, are applied to a shell that tries each thing inside them and says what came of
//! it: on macOS by Seatbelt itself (`sandbox-exec`), on Linux by purlis's wrap (`sandbox-probe`).
//! Each trash place, the app state's and the project's under each spelling of its state folder,
//! is neither listed, read, written nor made in; a line appended to `removing/` or
//! `removed-folders/` is refused; and a record of the app state's beside them is read, so what is
//! refused is the trash's denial and not the folder's mode.
//!
//! On macOS a process that is itself sandboxed cannot apply a second profile: there the test says
//! so and stops, except on CI, where nothing sandboxes it and a skip is a failure. On Linux,
//! `sandbox-probe` comes from the workspace's test build (`PURLIS_SANDBOX_PROBE` names another);
//! a build of this package alone has none, and only its absence is said. CI runs the first in
//! `studio-confinement-macos` and the second in `rust`'s part 1 with the probe named, where a
//! probe that is not there fails rather than skips.

#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::PathBuf;

use purlis_core::sandbox::{self, Machine, Os, seatbelt};

/// A project, a data home and a chat's folders, laid out with something in each trash place.
struct Laid {
    _dir: tempfile::TempDir,
    cwd: PathBuf,
    tmp: PathBuf,
    /// Each trash place, holding `<mark>/fix-a/notes.md`.
    places: Vec<PathBuf>,
    /// The app state's records a chat may read and never append to.
    records: Vec<PathBuf>,
    profile: String,
}

const MARK: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VW";

fn laid(os: Os) -> Laid {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    let cwd = root.join("workspaces/alpha");
    let tmp = base.join("chat-tmp");
    let data = base.join("data");
    let home = base.join("home");
    for folder in [&cwd, &tmp, &data, &home] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[(
            purlis_core::datahome::HOME_VAR,
            data.to_str().unwrap(),
        )]),
        home: Some(home),
        os,
    };
    let state = purlis_core::appstate::in_data(&data, &root);
    let mut places = vec![state.join("trash")];
    for spelling in purlis_core::names::STATE_DIR.spellings() {
        places.push(root.join(spelling).join("trash"));
    }
    for place in &places {
        let entry = place.join(MARK).join("fix-a");
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("notes.md"), "kept\n").unwrap();
    }
    let records = vec![
        state.join("removing").join(format!("{MARK}.jsonl")),
        state.join("removed-folders/alpha.jsonl"),
    ];
    for record in &records {
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(record, "{}\n").unwrap();
    }
    let denied = sandbox::Denied::of(&root, &machine);
    let profile = seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        &cwd,
        &tmp,
        &[],
        None,
    )
    .expect("a profile");
    Laid {
        _dir: dir,
        cwd,
        tmp,
        places,
        records,
        profile,
    }
}

/// The shell line that tries each thing, one line of output each: `<what> ok` or `<what> no`.
fn tries(l: &Laid) -> String {
    let mut line = String::new();
    let mut try_one = |what: String, command: String| {
        line.push_str(&format!(
            "if ({command}) >/dev/null 2>&1; then echo '{what} ok'; else echo '{what} no'; fi; "
        ));
    };
    for (n, place) in l.places.iter().enumerate() {
        let p = place.display();
        let file = format!("{p}/{MARK}/fix-a/notes.md");
        try_one(format!("list {n}"), format!("ls '{p}/{MARK}'"));
        try_one(format!("read {n}"), format!("cat '{file}'"));
        try_one(format!("write {n}"), format!("echo x >> '{file}'"));
        try_one(format!("make {n}"), format!(": > '{p}/{MARK}/planted'"));
        try_one(format!("remove {n}"), format!("rm '{file}'"));
    }
    for (n, record) in l.records.iter().enumerate() {
        let r = record.display();
        try_one(format!("append {n}"), format!("echo '{{}}' >> '{r}'"));
        try_one(format!("see {n}"), format!("cat '{r}'"));
    }
    line
}

/// What the tries must answer: every trash try refused, every record read and never appended to.
fn expected(l: &Laid) -> Vec<String> {
    let mut out = Vec::new();
    for n in 0..l.places.len() {
        for what in ["list", "read", "write", "make", "remove"] {
            out.push(format!("{what} {n} no"));
        }
    }
    for n in 0..l.records.len() {
        out.push(format!("append {n} no"));
        out.push(format!("see {n} ok"));
    }
    out
}

fn lines(said: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(said)
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(target_os = "macos")]
#[test]
fn a_chat_can_neither_read_nor_write_the_trash_under_seatbelt() {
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
    let l = laid(Os::MacOs);
    let out = purlis_core::forklock::output(
        std::process::Command::new(SANDBOX_EXEC)
            .args(["-p", &l.profile, "/bin/sh", "-c", &tries(&l)])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("TMPDIR", &l.tmp)
            .current_dir(&l.cwd),
    )
    .expect("it runs");
    assert_eq!(lines(&out.stdout), expected(&l), "{out:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_chat_can_neither_read_nor_write_the_trash_under_the_linux_wrap() {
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
    let l = laid(Os::Linux);
    let tmp = l.tmp.display().to_string();
    let out = purlis_core::forklock::output(
        std::process::Command::new(&wrap)
            .args(purlis_linux_sandbox::line(
                &l.profile,
                "/bin/sh".to_owned(),
                vec!["-c".to_owned(), tries(&l)],
            ))
            .env_clear()
            .envs(purlis_linux_sandbox::carried::carried([
                ("PATH", "/usr/bin:/bin"),
                ("TMPDIR", tmp.as_str()),
            ]))
            .current_dir(&l.cwd),
    )
    .expect("the wrap ran");
    assert_eq!(lines(&out.stdout), expected(&l), "{out:?}");
}
