// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use super::*;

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
            build: words("--locked build --release -p app")
        }
    );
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
