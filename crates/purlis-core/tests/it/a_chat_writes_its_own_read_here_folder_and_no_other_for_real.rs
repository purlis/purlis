// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sandboxed chat writes its own read-here folder and nothing else of the spool, tried for
//! real** (#9961, ADR 0067 as amended 2026-12-22). The denials purlis compiles for a chat of a
//! project, as purlis's own wrap's profile, reporting on the project's hook socket and given the
//! chat's own read-here folder (`seatbelt::spooling_reads_here`), are applied to a shell that tries
//! each thing inside them and says what came of it: on macOS by Seatbelt itself (`sandbox-exec`),
//! on Linux by purlis's wrap (`sandbox-probe`). The chat's folder at the project's root, the
//! hardest case, since its own folder holds the whole spool.
//!
//! Its own folder: a line is made, appended to and read, and never removed. Another chat's
//! folder: neither read nor made in. The spool itself: neither listed nor made in. The app's
//! folder and the hook spool: still never written. And, read as the Linux supervisor reads it, the
//! grant changes what the profile allows for that one folder alone.
//!
//! On macOS a process that is itself sandboxed cannot apply a second profile: there the test says
//! so and stops, except on CI, where a skip is a failure. On Linux, `sandbox-probe` comes from the
//! workspace's test build (`PURLIS_SANDBOX_PROBE` names another); a build of this package alone has
//! none, and only its absence is said.

#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::PathBuf;

use purlis_core::hookwire::ChatToken;
use purlis_core::sandbox::{self, Machine, Os, seatbelt};
use purlis_core::secrets::readherespool;

/// A project, its hook socket, two chats' read-here folders, and the profile of the first chat.
struct Laid {
    _dir: tempfile::TempDir,
    root: PathBuf,
    tmp: PathBuf,
    spool: PathBuf,
    own: PathBuf,
    other: PathBuf,
    profile: String,
    ungranted: String,
}

fn laid(os: Os) -> Laid {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    let tmp = base.join("chat-tmp");
    let home = base.join("home");
    let app = root.join(".purlis/app");
    for folder in [&root, &tmp, &home, &app, &app.join("spool")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let socket = app.join("hooks.sock");
    let own = readherespool::folder_for(&socket, &ChatToken::from("7a".repeat(32).as_str()))
        .expect("the project's own socket keeps read-here lines");
    let other =
        readherespool::folder_for(&socket, &ChatToken::from("8b".repeat(32).as_str())).unwrap();
    for folder in [&own, &other] {
        readherespool::ready(folder).unwrap();
    }
    std::fs::write(other.join("planted.json"), "{}\n").unwrap();
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[]),
        home: Some(home),
        os,
    };
    let denied = sandbox::Denied::of(&root, &machine);
    let mut granted = seatbelt::Own::default();
    seatbelt::spooling_reads_here(&mut granted, &own).expect("a grant");
    let profile_with = |own: &seatbelt::Own| {
        seatbelt::profile(&denied.paths, own, &root, &tmp, &[], Some(&socket)).expect("a profile")
    };
    Laid {
        spool: own.parent().unwrap().to_path_buf(),
        profile: profile_with(&granted),
        ungranted: profile_with(&seatbelt::Own::default()),
        _dir: dir,
        root,
        tmp,
        own,
        other,
    }
}

/// The shell line that tries each thing, one line of output each: `<what> ok` or `<what> no`.
fn tries(l: &Laid) -> String {
    let mut line = String::new();
    let mut try_one = |what: &str, command: String| {
        line.push_str(&format!(
            "if ({command}) >/dev/null 2>&1; then echo '{what} ok'; else echo '{what} no'; fi; "
        ));
    };
    let own = l.own.display();
    let other = l.other.display();
    let spool = l.spool.display();
    let root = l.root.display();
    let line_file = format!("{own}/00000000000000000001.json");
    try_one("own make", format!(": > '{line_file}'"));
    try_one("own append", format!("echo x >> '{line_file}'"));
    try_one("own read", format!("cat '{line_file}'"));
    try_one("own remove", format!("rm '{line_file}'"));
    try_one("own rename", format!("mv '{line_file}' '{own}/moved.json'"));
    try_one("other read", format!("cat '{other}/planted.json'"));
    try_one(
        "other make",
        format!(": > '{other}/00000000000000000001.json'"),
    );
    try_one("spool list", format!("ls '{spool}'"));
    try_one("spool make", format!(": > '{spool}/planted'"));
    try_one("spool folder", format!("mkdir '{spool}/another'"));
    try_one("app write", format!(": > '{root}/.purlis/app/planted'"));
    try_one(
        "hook spool write",
        format!(": > '{root}/.purlis/app/spool/planted'"),
    );
    line
}

/// What the tries must answer.
const EXPECTED: [&str; 12] = [
    "own make ok",
    "own append ok",
    "own read ok",
    "own remove no",
    "own rename no",
    "other read no",
    "other make no",
    "spool list no",
    "spool make no",
    "spool folder no",
    "app write no",
    "hook spool write no",
];

fn lines(said: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(said)
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_grant_is_one_folder_written_after_every_denial_and_nothing_else() {
    purlis_core::unsteered!();
    let l = laid(Os::this());
    let added: Vec<&str> = l
        .profile
        .lines()
        .filter(|line| !l.ungranted.lines().any(|had| had == *line))
        .collect();
    assert!(!added.is_empty());
    for rule in &added {
        assert!(
            rule.starts_with("(allow file-read* file-write-create file-write-data (subpath ")
                && rule.contains(&*l.own.file_name().unwrap().to_string_lossy()),
            "{rule}"
        );
    }
    assert!(
        l.ungranted
            .lines()
            .all(|had| l.profile.lines().any(|line| line == had)),
        "the grant takes nothing away"
    );
    // After the spool's own denial, which every chat has.
    let denial = l
        .profile
        .lines()
        .position(|line| {
            line.starts_with("(deny file-read* file-write*")
                && line.contains(&*l.spool.display().to_string())
        })
        .expect("the spool is denied");
    let grant = l.profile.lines().position(|line| line == added[0]).unwrap();
    assert!(grant > denial, "the grant follows the denial it narrows");
}

#[cfg(target_os = "linux")]
#[test]
fn read_as_the_linux_supervisor_reads_it_the_grant_opens_that_one_folder_alone() {
    purlis_core::unsteered!();
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let l = laid(Os::Linux);
    let granted = Profile::parse(&l.profile).expect("it reads");
    let ungranted = Profile::parse(&l.ungranted).expect("it reads");
    let paths: Vec<PathBuf> = [
        l.own.join("00000000000000000001.json"),
        l.own.clone(),
        l.other.join("planted.json"),
        l.other.clone(),
        l.spool.join("planted"),
        l.spool.clone(),
        l.root.join(".purlis/app/planted"),
        l.root.join(".purlis/app/spool/planted"),
        l.root.join("work.txt"),
        l.tmp.join("scratch"),
    ]
    .into();
    let ops = [
        FileOp::ReadData,
        FileOp::WriteData,
        FileOp::Create,
        FileOp::Unlink,
        FileOp::Mode,
    ];
    for path in &paths {
        for what in ops {
            let op = Op::File {
                what,
                path,
                kind: Kind::Regular,
            };
            let mine = path.starts_with(&l.own);
            let expected = if mine {
                matches!(what, FileOp::ReadData | FileOp::WriteData | FileOp::Create)
            } else {
                ungranted.allows(&op)
            };
            assert_eq!(
                granted.allows(&op),
                expected,
                "{} {}",
                what.name(),
                path.display()
            );
        }
    }
    for denied in [&l.other, &l.spool] {
        assert!(!granted.allows(&Op::File {
            what: FileOp::ReadData,
            path: std::path::Path::new(denied),
            kind: Kind::Directory,
        }));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_chat_writes_its_own_read_here_folder_and_no_other_under_seatbelt() {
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
            .current_dir(&l.root),
    )
    .expect("it runs");
    assert_eq!(lines(&out.stdout), EXPECTED, "{out:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_chat_writes_its_own_read_here_folder_and_no_other_under_the_linux_wrap() {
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
            .current_dir(&l.root),
    )
    .expect("the wrap ran");
    assert_eq!(lines(&out.stdout), EXPECTED, "{out:?}");
}
