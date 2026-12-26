// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sandboxed Claude Code chat on a native SSH host** (#10416): it starts, armed with the plugin
//! of the version whose host started it, which it reads and never writes. The host refuses such a
//! chat where no plugin is beside its binary, so a chat that runs shows that the install put it
//! there.

use std::path::Path;

use purlis_core::plugin_install::bundle_beside;
use purlis_core::runnerinstall::plugin;
use purlis_session_protocol::session::{ProgramKind, StartProgram};

use super::pushes::{CLAUDE_CODE, chats_folder, has_a_manifest, ordered, signed_in_to, still_runs};
use super::refusals::{starts, told};
use super::*;

#[test]
fn a_sandboxed_claude_code_chat_starts_armed_with_its_versions_plugin() {
    purlis_core::unsteered!();
    let Some((rig, machine, _config, _pool)) = rig() else {
        return;
    };
    let desktop = rig.desktop();
    rig.driver.prepare(&desktop).expect("the machine is ready");
    signed_in_to(&CLAUDE_CODE, &machine);
    let place = starts(&rig, &desktop);
    let runtime = runtime();
    let (client, mut views, kept, chat) = runtime.block_on(async {
        let (client, views, kept) = linked_with_views(&rig, &place).await;
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the host holds the project");
        has_a_manifest(&machine);
        // Its names alone, and nothing said of a sandbox: the host's own default.
        let chat = client
            .start_program(StartProgram {
                harness: Some("claude".into()),
                profile: Some("work".into()),
                program: Some("01JCHAT0000000000000000000".into()),
                run: Some("01JRVN00000000000000000000".into()),
                plane_skills: Some(false),
                ..StartProgram::of(PROJECT, ProgramKind::Harness)
            })
            .await
            .expect("the sandboxed Claude Code chat starts on the host");
        (client, views, kept, chat)
    });
    let folder = chats_folder(&CLAUDE_CODE, &machine, || {
        runtime.block_on(still_runs(&client, &mut views, &chat));
    });

    let binary = told(
        &machine,
        &format!("find /home/keeper/.config -path '*/server/{VERSION}/purlis'"),
    );
    let beside = Path::new(&binary).with_file_name(plugin::FOLDER);
    let beside = beside.display();
    let words = told(&machine, &format!("cat '{folder}/orders/args'"));
    let words: Vec<&str> = words.lines().collect();
    let armed = words
        .iter()
        .position(|word| *word == "--plugin-dir")
        .and_then(|at| words.get(at + 1));
    assert_eq!(
        armed.copied(),
        Some(beside.to_string().as_str()),
        "{words:?}"
    );

    // The chat reads each file as this build has it.
    let here = tempfile::tempdir().expect("a folder");
    plugin::place_in(here.path()).expect("this build's own plugin");
    assert!(
        bundle_beside(&here.path().join("purlis")).is_some(),
        "it is a plugin"
    );
    let sums = "find . -type f | LC_ALL=C sort | xargs cksum";
    let ours = purlis_core::forklock::output(
        std::process::Command::new("/bin/sh")
            .args(["-c", sums])
            .current_dir(here.path().join(plugin::FOLDER)),
    )
    .expect("cksum runs");
    let (read, said) = ordered(&machine, &folder, 1, &format!("cd '{beside}' && {sums}"));
    assert!(read, "the chat reads its plugin: {said}");
    assert_eq!(said, String::from_utf8_lossy(&ours.stdout));

    // And changes none of it, though it is its own account's to write.
    let hooks = format!("{beside}/hooks/hooks.json");
    let (writable, said) = as_root(&machine, &format!("runuser -u keeper -- test -w '{hooks}'"));
    assert!(writable, "{said}");
    for (at, change) in [
        format!("echo 1 >> '{hooks}'"),
        format!("echo 1 > '{beside}/more.md'"),
        format!("mv '{beside}' '{beside}.gone'"),
    ]
    .iter()
    .enumerate()
    {
        let (changed, said) = ordered(&machine, &folder, at + 2, change);
        assert!(!changed, "the chat changed its plugin: {change}: {said}");
    }
    let after = told(&machine, &format!("cd '{beside}' && {sums}"));
    assert_eq!(after, String::from_utf8_lossy(&ours.stdout).trim());

    kept.abort();
    rig.driver
        .stop(&place)
        .expect("the chat's place is let go of");
    runtime.shutdown_timeout(Duration::from_secs(5));
}
