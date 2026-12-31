// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Seatbelt profiles purlis emits, written out to be applied** (#2128).
//!
//! `tools/seatbelt-case.sh` applies, on the macOS runner, the profiles a wrapped chat (Codex,
//! opencode) starts under: the full sandbox's and the floor's, each built here the way a start
//! builds it ([`sandbox::decide`], then the harness's own `profile`), never copied by hand. So a
//! change in how a profile is assembled, a rule's order or a later allow among them, is applied
//! where it ships.
//!
//! With `PURLIS_SEATBELT_OUT` set, everything is written there and kept: for each level a sample
//! project at `<out>/<level>/project`, its chat's temporary folder at `<out>/<level>/tmp`, and
//! each profile at `<out>/<harness>-<level>.sb`. Without it, the same is built in a temporary
//! folder and only checked here.
//!
//! Besides those, each wrapped harness's profile in a project that keeps its chats to their own
//! terminal (`own-terminal-only = true`) at `<out>/<harness>-strict.sb`, which the script applies
//! to terminals it opens: none but the chat's own is read or written.
//!
//! The read-here spool's two macOS tests (#9961) are here too, since the merge queue runs this
//! module on macOS and not the core's other tests.

use std::fs;
use std::path::{Path, PathBuf};

use purlis_core::harness::Harness;
use purlis_core::sandbox::{self, Decided, Form, Level, Machine, Os};

/// Each level, its folder's name and the manifest of a project that starts its chats there.
const LEVELS: [(Level, &str, &str); 2] = [
    (
        Level::Full,
        "on",
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    ),
    (Level::Floor, "floor", "schema = 1\n"),
];

/// The project whose chats keep to their own terminal, at the full sandbox, and its folder.
const STRICT: (&str, &str) = (
    "strict",
    "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\nown-terminal-only = true\n",
);

/// Each wrapped harness and its profile's name.
const HARNESSES: [(Harness, &str); 2] =
    [(Harness::Codex, "codex"), (Harness::Opencode, "opencode")];

/// A sample project at `root` with `manifest`: a vault, a folder of what macOS starts at login
/// and one beside it, and a file nothing holds.
fn lay_out(root: &Path, manifest: &str) {
    fs::create_dir_all(root.join(".purlis/vaults")).expect("the vaults folder");
    fs::create_dir_all(root.join("Library/LaunchAgents")).expect("a held folder");
    fs::create_dir_all(root.join("Library/LaunchAgentz")).expect("a folder beside it");
    fs::write(root.join(".purlis/vaults/ops.json"), "{}\n").expect("a vault");
    fs::write(root.join("notes.json"), "{}\n").expect("a file nothing holds");
    fs::write(root.join("purlis.toml"), manifest).expect("the manifest");
}

/// The profile a chat of `harness` in the project at `root`, with its temporary folder `tmp`,
/// starts under on `machine`, and the level it starts at.
fn emitted(harness: Harness, root: &Path, tmp: &Path, machine: &Machine) -> (Level, String) {
    let decided = sandbox::decide(harness, root, machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    // No hook socket (the last argument): no app listens in this test, and a socket only adds
    // that one path to what a command may connect to, beside what the profile already holds,
    // which no probe of `tools/seatbelt-case.sh` touches.
    let profile = match applied.form() {
        Form::Codex(wrap) => sandbox::codex::profile(wrap, root, tmp, &[4040], None),
        Form::Opencode(wrap) => sandbox::opencode::profile(wrap, root, tmp, &[4040], None),
        Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => {
            panic!("Claude Code is not wrapped off a runner")
        }
    }
    .expect("a profile");
    (applied.level(), profile)
}

#[test]
fn the_profiles_a_wrapped_chat_starts_under_are_written_out() {
    purlis_core::unsteered!();
    let kept = std::env::var_os("PURLIS_SEATBELT_OUT").map(PathBuf::from);
    let scratch = tempfile::tempdir().expect("a folder");
    let out = kept.clone().unwrap_or_else(|| scratch.path().to_path_buf());
    fs::create_dir_all(&out).expect("the folder written to");
    let out = out.canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    fs::create_dir_all(&home).expect("a home");
    fs::create_dir_all(&bin).expect("a folder on the PATH");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home),
        os: Os::MacOs,
    };
    let mut written = 0;
    for (level, name, manifest) in LEVELS {
        let root = out.join(name).join("project");
        let tmp = out.join(name).join("tmp");
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        for (harness, called) in HARNESSES {
            let (at, profile) = emitted(harness, &root, &tmp, &machine);
            assert_eq!(at, level, "{called} in the {name} project");
            // The floor starts from everything allowed and the full sandbox from nothing.
            let base = match level {
                Level::Floor => "(allow default)",
                _ => "(deny default)",
            };
            assert!(profile.starts_with("(version 1)\n"), "{called}-{name}");
            assert!(profile.contains(base), "{called}-{name}: {base}");
            // No project's vaults are read, last of all.
            let last = sandbox::seatbelt::vaults_everywhere_rules()
                .expect("rules")
                .pop()
                .expect("a rule");
            assert!(
                profile.trim_end().ends_with(&last),
                "{called}-{name} ends with what no later rule gives back"
            );
            fs::write(out.join(format!("{called}-{name}.sb")), profile).expect("the profile");
            written += 1;
        }
    }
    assert_eq!(written, 4, "each wrapped harness at each level");
    let (name, manifest) = STRICT;
    let root = out.join(name).join("project");
    let tmp = out.join(name).join("tmp");
    lay_out(&root, manifest);
    fs::create_dir_all(&tmp).expect("a temporary folder");
    for (harness, called) in HARNESSES {
        let (at, profile) = emitted(harness, &root, &tmp, &machine);
        assert_eq!(at, Level::Full, "{called} in the {name} project");
        if cfg!(target_os = "macos") {
            assert!(
                profile.contains("(deny file-read-data file-write* file-ioctl (regex"),
                "{called}-{name} keeps to its own terminal:\n{profile}"
            );
        }
        fs::write(out.join(format!("{called}-{name}.sb")), profile).expect("the profile");
    }
}

/// `/bin/ln from to` under `profile`: `Ok` where the link was made, else what `ln` said.
#[cfg(target_os = "macos")]
fn linked(profile: &str, from: &Path, to: &Path) -> Result<(), String> {
    let done = purlis_core::forklock::output(
        std::process::Command::new("/usr/bin/sandbox-exec")
            .args(["-p", profile, "/bin/ln"])
            .arg(from)
            .arg(to),
    )
    .expect("sandbox-exec runs");
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

/// `/bin/cat path` under `profile`: whether the file was read.
#[cfg(target_os = "macos")]
fn read_under(profile: &str, path: &Path) -> bool {
    purlis_core::forklock::output(
        std::process::Command::new("/usr/bin/sandbox-exec")
            .args(["-p", profile, "/bin/cat"])
            .arg(path),
    )
    .expect("sandbox-exec runs")
    .status
    .success()
}

/// **A second name is made only for a file in what a chat may write**: under the full sandbox's
/// profile and the floor's, applied for real, `ln` from a folder held from the chat into the
/// folder it works in is refused with `EPERM`, and from a folder the full sandbox does not let
/// it write too, while a link inside the folder it works in is made as ever (git, cargo and npm
/// make those in their own folders).
///
/// A file the chat reads but may not write, the project's manifest and a workspace's, is given
/// no second name in the folder it works in either. `ln` looks at its source before it links,
/// so a source held from reading is refused before any link is asked for; these sources are
/// read under the same profile first, so the refusal is the link rule's.
#[cfg(target_os = "macos")]
#[test]
fn the_macos_profiles_limit_file_link_to_the_folders_a_chat_may_write() {
    purlis_core::unsteered!();
    let applies =
        purlis_core::forklock::status(std::process::Command::new("/usr/bin/sandbox-exec").args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !applies {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    let elsewhere = out.join("elsewhere");
    fs::create_dir_all(&home).expect("a home");
    fs::create_dir_all(&bin).expect("a folder on the PATH");
    fs::create_dir_all(&elsewhere).expect("a folder no chat works in");
    fs::write(elsewhere.join("notes.txt"), "elsewhere\n").expect("a file there");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home),
        os: Os::MacOs,
    };
    let refused = |said: Result<(), String>, what: &str| match said {
        Ok(()) => panic!("{what}: the link was made"),
        Err(said) => assert!(said.contains("Operation not permitted"), "{what}: {said}"),
    };
    for (level, name, manifest) in LEVELS {
        let root = out.join(name).join("project");
        let tmp = out.join(name).join("tmp");
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        let workspace = root.join("workspaces/demo");
        fs::create_dir_all(&workspace).expect("a workspace");
        fs::write(workspace.join("workspace.json"), "{}\n").expect("its manifest");
        for (harness, called) in HARNESSES {
            let (_, profile) = emitted(harness, &root, &tmp, &machine);
            let what = format!("{called} at {name}");

            let again = root.join("notes.again");
            assert_eq!(
                linked(&profile, &root.join("notes.json"), &again),
                Ok(()),
                "{what}: a link inside the folder it works in"
            );
            fs::remove_file(&again).expect("the link taken away");

            refused(
                linked(
                    &profile,
                    &root.join(".purlis/vaults/ops.json"),
                    &root.join("ops.again"),
                ),
                &format!("{what}: a link from a held folder"),
            );
            assert!(!root.join("ops.again").exists(), "{what}");
            if level == Level::Full {
                refused(
                    linked(
                        &profile,
                        &elsewhere.join("notes.txt"),
                        &root.join("elsewhere.again"),
                    ),
                    &format!("{what}: a link from a folder it may not write"),
                );
            }

            for (held, kept) in [
                (root.join("purlis.toml"), "the project's manifest"),
                (workspace.join("workspace.json"), "a workspace's manifest"),
            ] {
                assert!(read_under(&profile, &held), "{what}: {kept} is read");
                let again = root.join("x");
                refused(
                    linked(&profile, &held, &again),
                    &format!("{what}: a link from {kept}"),
                );
                assert!(!again.exists(), "{what}: no second name for {kept}");
            }
        }
    }
}

/// **What a wrapped chat at the floor can make in a home with no `~/.local` or `~/.config`**
/// (#4357), under each profile, applied for real, once its start has made what it makes: the
/// shared folders are there for tools to use, and no other harness's folder is made or planted.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapped_chat_at_the_floor_makes_its_tools_folders_in_a_bare_home() {
    purlis_core::unsteered!();
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/standard-home-paths.sh"
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    for (harness, called, others) in [
        (
            Harness::Codex,
            "codex",
            [".claude", ".local/share/opencode"],
        ),
        (Harness::Opencode, "opencode", [".claude", ".codex"]),
    ] {
        let at = out.join(called);
        let home = at.join("home");
        let bin = at.join("bin");
        let root = at.join("project");
        let tmp = at.join("tmp");
        for folder in [&home, &bin, &tmp] {
            fs::create_dir_all(folder).expect("a folder");
        }
        lay_out(&root, "schema = 1\n");
        let machine = Machine {
            env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
            home: Some(home.clone()),
            os: Os::MacOs,
        };
        let decided = sandbox::decide(harness, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        let (level, profile) = emitted(harness, &root, &tmp, &machine);
        applied.make_usual_folders();
        assert_eq!(level, Level::Floor);
        let done = purlis_core::forklock::output(
            std::process::Command::new("/usr/bin/sandbox-exec")
                .args(["-p", &profile, "/bin/sh", script])
                .arg(&home)
                .arg(called)
                .args(others)
                .current_dir(&root)
                .env("TMPDIR", &tmp),
        )
        .expect("sandbox-exec runs");
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(
            done.status.success() && said.contains(" 0 wrong"),
            "{called}:\n{said}\n{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// #9961: the wrap's profile, with a chat's own read-here folder given back, applied by Seatbelt.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapped_chat_writes_its_own_read_here_folder_and_no_other_under_seatbelt() {
    purlis_core::unsteered!();
    crate::a_chat_writes_its_own_read_here_folder_and_no_other_for_real::tried_under_seatbelt();
}

/// #9961: what macOS lets a file's owner do to the read-here spool's own two folders, each by the
/// system's own tool. The spool is read again after every one of them, and a start still makes its
/// folder there.
#[cfg(target_os = "macos")]
#[test]
fn the_read_here_spools_folders_shut_by_mode_flag_or_access_list_are_put_back() {
    purlis_core::unsteered!();
    use purlis_core::hookwire::{ChatToken, VaultReadHereAsk, spool};
    use purlis_core::secrets::readherespool;
    use purlis_core::skillspan::PromptSalt;

    const CHAT: &str = "01J9CHAT000000000000000007";
    let shut = |program: &str, words: &[&str], at: &Path| {
        let done =
            purlis_core::forklock::status(std::process::Command::new(program).args(words).arg(at));
        assert!(done.expect("it runs").success(), "{program} {words:?}");
    };
    let dir = tempfile::tempdir().expect("a folder");
    let root = dir.path().join("project");
    let keys = root.join(".purlis/app/spool");
    fs::create_dir_all(root.join(".purlis/app")).expect("the app's folder");
    let token = ChatToken::from("7777777777777777777777777777777777777777777777777777777777777777");
    spool::remember(&keys, 7, &token).expect("the chat's key");
    let key = PromptSalt::of_key(&"7a".repeat(32)).expect("a key");
    let another_start = PromptSalt::of_key(&"9c".repeat(32)).expect("a key");
    let all = purlis_core::hoststart::read_here_in(&dir.path().join("data"));
    let own = readherespool::ready(&all, &root, CHAT, &key).expect("its folder");
    readherespool::keep_started_as(&keys, &own, &key, None, None).expect("its record");
    let project = readherespool::project_in(&all, &root);
    let read = VaultReadHereAsk {
        chat: 7,
        vault: "team".to_owned(),
        keys: vec!["TOKEN".to_owned()],
    };
    for (program, words) in [
        ("/bin/chmod", &["000"][..]),
        ("/usr/bin/chflags", &["uchg"][..]),
        ("/bin/chmod", &["+a", "everyone deny list,search"][..]),
        (
            "/bin/chmod",
            &["+a", "everyone deny add_file,add_subdirectory,delete_child"][..],
        ),
    ] {
        for folder in [&all, &project] {
            readherespool::append(&own, &token, &key, &read).expect("the chat keeps its line");
            shut(program, words, folder);
            let drained = readherespool::drain(&project, &keys, &mut |_| {}).expect("it reads");
            assert_eq!(drained.claims, 1, "{words:?} on {}", folder.display());
            shut(program, words, folder);
            readherespool::ready(&all, &root, CHAT, &another_start).expect("a start's folder");
        }
    }
}
