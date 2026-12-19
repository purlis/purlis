// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat started on a profile this machine made (#2034, ADR 0095 §1) runs its harness in the
//! profile's own folder: the harness's declared folder variables are set to it, so the harness
//! finds the settings the profile imported there, and keeps its sign-in and conversations there.
//!
//! The profile store is found through this process's config home and data home, so each body
//! runs in a child whose `PURLIS_CONFIG_HOME` and `PURLIS_DATA_HOME` are the test's own folder,
//! with a stand-in for each harness first on its `PATH`, so the test is about the start and not
//! about what the machine has installed.

use std::fs;
use std::path::{Path, PathBuf};

use purlis_core::profilestore::{self, Homes, MachineSettings};
use purlis_core::start::{self, Start};

/// Set on the child: the data home it was started with.
const DATA: &str = "PROFILE_MADE_HERE_DATA_HOME";

/// Runs `test` again in a child whose data home is a folder of its own, or answers that data
/// home where this is that child.
fn in_a_data_home_of_its_own(test: &str) -> Option<PathBuf> {
    if let Some(data) = std::env::var_os(DATA) {
        return Some(PathBuf::from(data));
    }
    let data = tempfile::tempdir().unwrap();
    // Outside the system's temp folders, which a sandboxed chat may write: a sandboxed start
    // refuses a program there.
    let programs = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    // Each answers `--version` as its harness does, as a sandboxed start asks it to.
    for (harness, version) in [("claude", "2.1.288 (Claude Code)"), ("opencode", "1.18.32")] {
        stand_in::program(
            programs.path(),
            harness,
            &format!("#!/bin/sh\necho '{version}'\n"),
        );
    }
    let path = std::env::join_paths(std::iter::once(programs.path().to_path_buf()).chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))
    .unwrap();
    purlis_core::testrun::rerun_steered(
        &[test],
        &[
            (purlis_core::datahome::HOME_VAR, data.path().as_os_str()),
            (purlis_core::machine::HOME_VAR, data.path().as_os_str()),
            (DATA, data.path().as_os_str()),
            ("PATH", path.as_os_str()),
        ],
    );
    None
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("charter.toml"), "").unwrap();
    dir
}

fn start_on(name: &str, root: &Path) -> Start {
    Start {
        profile: Some(name.to_owned()),
        persona: None,
        name: "ide.7".to_owned(),
        cwd: Some(root.to_path_buf()),
        resume: None,
        show_footer: false,
        resuming: None,
        without_sandbox: None,
        held: None,
        grants: Default::default(),
        made: purlis_core::sandbox::Made::Window,
    }
}

/// Makes the profile `name` of `kind`, with `settings` as this machine's settings folder for
/// `variable`.
fn made(name: &str, kind: &str, variable: &str, settings: &Path) -> profilestore::MachineProfile {
    let store = Homes::here().expect("the test's data home");
    let home = settings.parent().unwrap().to_path_buf();
    let named = settings.display().to_string();
    let env = move |asked: &str| (asked == variable).then(|| named.clone());
    profilestore::create(
        &store,
        name,
        kind,
        &MachineSettings {
            home: &home,
            env: &env,
        },
        1,
    )
    .expect("the profile is made")
    .record
}

#[test]
fn a_claude_chat_on_a_profile_made_here_runs_with_its_config_folder_at_the_profiles() {
    purlis_core::unsteered!();
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::a_claude_chat_on_a_profile_made_here_runs_with_its_config_folder_at_the_profiles",
    ) else {
        return;
    };
    let machine = tempfile::tempdir().unwrap();
    let settings = machine.path().join("claude-settings");
    fs::create_dir_all(&settings).unwrap();
    fs::write(settings.join("settings.json"), "{\"theme\": \"dark\"}\n").unwrap();
    let record = made("work", "claude", "CLAUDE_CONFIG_DIR", &settings);
    let plane = project();
    // What is asked is the folder: on Linux a sandboxed Claude Code chat runs inside purlis's
    // wrap, on a sandbox-only profile, which `work` is not (ADR 0067 as amended 2026-11-10).
    crate::support::no_claude_sandbox_here(plane.path());

    let ready = start::ready(&start_on("work", plane.path()), plane.path()).expect("it starts");

    let config = ready
        .env
        .iter()
        .find(|(name, _)| name == "CLAUDE_CONFIG_DIR")
        .map(|(_, value)| PathBuf::from(value))
        .expect("the harness is pointed at a folder");
    assert_eq!(config, record.folders.config);
    assert_eq!(
        fs::read_to_string(config.join("settings.json")).unwrap(),
        "{\"theme\": \"dark\"}\n",
        "the harness finds the imported settings in its folder"
    );
    assert_eq!(
        ready.harness,
        Some(purlis_core::harness::Harness::ClaudeCode)
    );
    assert!(
        ready
            .env
            .iter()
            .any(|(name, value)| name == "PURLIS_HARNESS_PROFILE" && value == "work"),
        "{:?}",
        ready.env
    );
}

#[test]
fn an_opencode_chat_on_a_profile_made_here_has_both_its_folders_at_the_profiles() {
    purlis_core::unsteered!();
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::an_opencode_chat_on_a_profile_made_here_has_both_its_folders_at_the_profiles",
    ) else {
        return;
    };
    let machine = tempfile::tempdir().unwrap();
    let settings = machine.path().join("xdg-config");
    fs::create_dir_all(settings.join("opencode")).unwrap();
    let record = made("work", "opencode", "XDG_CONFIG_HOME", &settings);
    let plane = project();

    let ready = start::ready(&start_on("work", plane.path()), plane.path()).expect("it starts");

    let set = |variable: &str| {
        ready
            .env
            .iter()
            .find(|(name, _)| name == variable)
            .map(|(_, value)| PathBuf::from(value))
    };
    assert_eq!(set("XDG_CONFIG_HOME"), Some(record.folders.config));
    assert_eq!(set("XDG_DATA_HOME"), record.folders.data);
}

#[test]
fn a_sandboxed_claude_chat_on_a_profile_made_here_keeps_its_sign_in_file_from_its_commands() {
    purlis_core::unsteered!();
    // Claude Code's own sandbox keeps the file from its commands. On Linux every sandboxed Claude
    // Code chat runs inside purlis's wrap instead, on a sandbox-only profile, whose commands are
    // held to the same wrap as the harness that reads the file (ADR 0067 as amended
    // 2026-11-10), which the test below starts.
    if purlis_core::sandbox::Machine::this().purlis_wraps(purlis_core::harness::Harness::ClaudeCode)
    {
        return;
    }
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::a_sandboxed_claude_chat_on_a_profile_made_here_keeps_its_sign_in_file_from_its_commands",
    ) else {
        return;
    };
    let machine = tempfile::tempdir().unwrap();
    let settings = machine.path().join("claude-settings");
    fs::create_dir_all(&settings).unwrap();
    let record = made("work", "claude", "CLAUDE_CONFIG_DIR", &settings);
    let plane = project();
    fs::write(
        plane.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n",
    )
    .unwrap();

    let ready = start::ready(&start_on("work", plane.path()), plane.path()).expect("it starts");

    let file = record.folders.config.join(".credentials.json");
    let applied = ready.sandbox.as_ref().expect("sandboxed");
    assert!(
        applied
            .confines()
            .denied
            .iter()
            .any(|denial| denial.path == file
                && denial.access == purlis_core::sandbox::Access::ReadWrite),
        "{:?}",
        applied.confines().denied
    );
    let purlis_core::sandbox::Form::ClaudeCode(settings) = applied.form() else {
        panic!("Claude Code's settings");
    };
    assert!(
        settings
            .deny
            .contains(&format!("Read(/{})", file.display())),
        "{:?}",
        settings.deny
    );
}

#[test]
fn a_chat_on_a_sandbox_only_profile_never_starts_without_the_sandbox() {
    purlis_core::unsteered!();
    // #2037, ruled 2026-10-15: a profile for sandboxed chats only runs no chat outside it,
    // whether the project runs it at the floor or the full sandbox, when the person opts out.
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::a_chat_on_a_sandbox_only_profile_never_starts_without_the_sandbox",
    ) else {
        return;
    };
    let store = Homes::here().expect("the test's data home");
    profilestore::create_sandbox_only(&store, "sandboxed", "claude", 1).expect("made");
    for toml in ["", "[sandbox]\nmode = \"on\"\n"] {
        let plane = project();
        fs::write(plane.path().join("charter.toml"), toml).unwrap();
        let start = Start {
            without_sandbox: Some(purlis_core::sandbox::OptOut { reason: None }),
            ..start_on("sandboxed", plane.path())
        };

        let refused = start::ready(&start, plane.path()).expect_err("refused");

        assert!(
            refused.contains("for sandboxed chats only"),
            "{toml:?}: {refused}"
        );
        assert!(
            refused.contains("Start it sandboxed"),
            "{toml:?}: {refused}"
        );
    }
}

/// #9794: Your level is about this machine, so where it is no sandbox a profile for sandboxed
/// chats only is refused here and readied for a pool's runner.
#[test]
fn a_sandbox_only_profile_at_level_off_is_refused_here_and_readied_for_a_runner() {
    purlis_core::unsteered!();
    use purlis_core::sandbox::personal;
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::a_sandbox_only_profile_at_level_off_is_refused_here_and_readied_for_a_runner",
    ) else {
        return;
    };
    let store = Homes::here().expect("the test's data home");
    profilestore::create_sandbox_only(&store, "sandboxed", "claude", 1).expect("made");
    let plane = project();
    fs::write(
        plane.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n",
    )
    .unwrap();
    fs::write(
        plane.path().join(purlis_core::profiles::LOCAL_FILE),
        "[sandbox]\nlevel = \"off\"\n",
    )
    .unwrap();
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    let start = Start {
        made: purlis_core::sandbox::Made::Window,
        ..start_on("sandboxed", plane.path())
    };

    let refused = start::ready(&start, plane.path()).expect_err("refused here");
    assert!(refused.contains("for sandboxed chats only"), "{refused}");

    let there = start::ready_for_a_runner(&start, plane.path()).expect("readied for a runner");
    assert!(there.for_a_runner);
}

#[test]
fn on_linux_a_sandboxed_claude_code_chat_starts_inside_purlis_s_wrap_and_only_on_a_sandbox_only_profile()
 {
    purlis_core::unsteered!();
    // On a person's own Linux machine, a sandboxed Claude Code chat runs whole inside purlis's
    // wrap, as on a runner (#4083), and on a profile for sandboxed chats only (#2037), as a
    // sandboxed Codex chat does: on a profile for every chat it is refused, and the project waits
    // for one (ADR 0067 as amended 2026-11-10). The picker compiles what the start compiles.
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::on_linux_a_sandboxed_claude_code_chat_starts_inside_purlis_s_wrap_and_only_on_a_sandbox_only_profile",
    ) else {
        return;
    };
    let store = Homes::here().expect("the test's data home");
    profilestore::create_sandbox_only(&store, "sandboxed", "claude", 1).expect("made");
    let elsewhere = tempfile::tempdir().unwrap();
    let settings = elsewhere.path().join("claude-settings");
    fs::create_dir_all(&settings).unwrap();
    made("every", "claude", "CLAUDE_CONFIG_DIR", &settings);
    let home = tempfile::tempdir().unwrap();
    let linux = purlis_core::sandbox::Machine {
        env: purlis_core::secrets::Env::of(&[]),
        home: Some(home.path().to_path_buf()),
        os: purlis_core::sandbox::Os::Linux,
    };
    assert!(!linux.is_a_runner());
    let plane = project();
    fs::write(
        plane.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n",
    )
    .unwrap();
    let declared = purlis_core::harness_declaration::read(plane.path());
    let started = |name: &str| {
        start::ready_on(
            &start_on(name, plane.path()),
            plane.path(),
            &declared,
            &linux,
            &|_| true,
        )
    };

    let applied = started("sandboxed")
        .unwrap_or_else(|why| panic!("it starts: {why}"))
        .sandbox
        .expect("sandboxed");
    assert!(
        matches!(applied.form(), purlis_core::sandbox::Form::ClaudeWrapped(_)),
        "wrapped by purlis"
    );
    let Err(refused) = started("every") else {
        panic!("refused on a profile for every chat");
    };
    assert!(
        refused.contains("Claude Code needs a sandbox-only profile here"),
        "{refused}"
    );

    // The picker compiles each profile as its start does: the wrap needs the kernel alone.
    let set = purlis_core::profiles::current(plane.path());
    let landlock_only = |program: &str| program == purlis_core::sandbox::backend::LANDLOCK;
    let ahead = |name: &str| {
        start::sandbox_ahead(
            set.get(name).expect("listed"),
            plane.path(),
            &linux,
            &landlock_only,
            None,
        )
        .expect("an answer")
    };
    for name in ["sandboxed", "every"] {
        assert!(
            matches!(ahead(name), purlis_core::sandbox::Ahead::Sandboxed),
            "{name}: the wrap needs the kernel alone"
        );
    }
}

#[test]
fn a_profile_the_project_declares_under_the_same_name_is_the_one_its_chats_run() {
    purlis_core::unsteered!();
    let Some(_data) = in_a_data_home_of_its_own(
        "a_chat_on_a_profile_made_here_runs_in_its_folder::a_profile_the_project_declares_under_the_same_name_is_the_one_its_chats_run",
    ) else {
        return;
    };
    let machine = tempfile::tempdir().unwrap();
    let settings = machine.path().join("claude-settings");
    fs::create_dir_all(&settings).unwrap();
    made("work", "claude", "CLAUDE_CONFIG_DIR", &settings);
    let plane = project();
    fs::write(
        plane.path().join(purlis_core::profiles::LOCAL_FILE),
        "[harness.work]\nkind = \"claude\"\ncommand = [\"claude\"]\nenv = { CLAUDE_CONFIG_DIR = \"/elsewhere\" }\n",
    )
    .unwrap();

    let set = purlis_core::profiles::current(plane.path());

    let work = set.get("work").expect("work is a profile");
    assert_eq!(work.source, purlis_core::profiles::Source::Local);
    assert_eq!(
        work.env,
        [("CLAUDE_CONFIG_DIR".to_owned(), "/elsewhere".to_owned())]
    );
}
