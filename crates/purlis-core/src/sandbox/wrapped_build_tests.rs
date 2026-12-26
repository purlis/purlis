// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat inside purlis's own wrap on Linux, every sandboxed chat on a runner, builds in a build
//! slot as one inside Claude Code's own sandbox does (#10429, #9561).

use super::forge_route_tests::started_as;
use super::*;

/// `folder` and the folders above it made, as the profile store makes a profile's.
fn made(folder: &Path) {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .expect("a profile's folder");
}

/// What a chat of `harness` on Linux is started with, and its confinement.
fn started_line(harness: Harness, program: &str) -> (Line, Confinement) {
    let mut it = started_as(harness, Os::Linux, Some("dev"));
    // Each starts only on a profile's folder purlis can hold: Claude Code on any, and Codex on
    // the one purlis made for a sandbox-only profile, under this machine's profiles.
    let elsewhere = tempfile::tempdir().expect("a profile's folder");
    let (config, sandbox_only) = match &*it.applied.form {
        Form::Codex(wrap) => {
            let profiles = wrap.profiles.as_ref().expect("this machine's profiles");
            let folder = profiles.join("codex-sandbox/config");
            made(&folder);
            (folder, Some("codex-sandbox".to_owned()))
        }
        _ => (elsewhere.path().canonicalize().expect("a real path"), None),
    };
    it.applied.on_profile(&signin::ProfileFolders {
        config: Some(config),
        sandbox_only,
        ..signin::ProfileFolders::default()
    });
    let confinement = it.applied.confine().expect("confined").expect("a proxy");
    let line = it
        .applied
        .line(
            Words {
                program: program.to_owned(),
                command: Vec::new(),
                armed: Vec::new(),
                charters: Vec::new(),
            },
            &At {
                cwd: Some(&it.cwd),
                confinement: Some(&confinement),
                purlis: Some(Path::new("/opt/purlis/purlis")),
                ..At::default()
            },
        )
        .expect("a line");
    (line, confinement)
}

fn set<'a>(line: &'a Line, name: &str) -> Option<&'a str> {
    line.env
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Run by the one below with a `purlis` found.
#[test]
fn a_wrapped_chats_cargo_is_the_shim_that_asks_for_a_slot() {
    if crate::envvar::var_os("PURLIS_BINARY").is_none() {
        return;
    }
    for (harness, program) in [(Harness::ClaudeCode, "claude"), (Harness::Codex, "codex")] {
        let (line, confinement) = started_line(harness, program);
        let tmp = confinement.tmp().expect("a temp folder");
        let first = set(&line, tools::FIRST_ON_PATH).expect("a folder first on its PATH");
        let shim = Path::new(first.split(':').next().unwrap()).join("cargo");
        assert!(shim.starts_with(tmp), "{}", shim.display());
        let text = std::fs::read_to_string(&shim).expect("its cargo");
        assert!(text.contains("build-slot"), "{text}");
        // And what a build that never meets the shim runs by, unless this machine says.
        if crate::envvar::var_os("CARGO_BUILD_JOBS").is_some() {
            continue;
        }
        let width = crate::buildslots::Shape::of_this_machine().width;
        assert_eq!(
            set(&line, "CARGO_BUILD_JOBS"),
            Some(width.to_string().as_str())
        );
    }
}

#[test]
fn a_wrapped_chat_builds_in_a_slot_with_a_purlis_found() {
    // Any program outside every folder a chat writes, which a temporary folder is not.
    let purlis = std::env::current_exe().expect("this test");
    crate::testrun::rerun(
        &["sandbox::wrapped_build_tests::a_wrapped_chats_cargo_is_the_shim_that_asks_for_a_slot"],
        &[("PURLIS_BINARY", purlis.as_os_str())],
    );
}
