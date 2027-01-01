// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The policy refusals of a chat on a native SSH host** (#10268, #721): a chat started there by
//! its names alone is sandboxed, what purlis runs there on is never its to write, and the desktop
//! hears of a refused write as it hears of a chat's of its own.
//!
//! The chat is the sandboxed one [`super::pushes`] starts, so what is asked here is asked of the
//! profile the host composed, on the machine, by a program that runs in it.

use purlis_core::driver::Place;
use purlis_session_protocol::session::{ProgramKind, Pushed, Since, StartProgram, Told};

use super::pushes::{CODEX, chats_folder, has_a_manifest, ordered, signed_in_to, still_runs};
use super::*;

/// A file of the machine's that no chat writes, and what it is.
struct Held {
    what: &'static str,
    path: String,
}

/// What `command` printed as the machine's root, which must have worked.
pub(super) fn told(machine: &str, command: &str) -> String {
    let (there, said) = as_root(machine, command);
    assert!(there, "{command}: {said}");
    let said = said.trim().to_owned();
    assert!(!said.is_empty(), "{command} printed nothing");
    said
}

/// The number of the host's own process.
fn hosts_process(machine: &str) -> String {
    told(machine, "pgrep -u keeper -o -f 'purlis serve'")
}

/// The files a chat could change what runs outside its sandbox with, each there and writable by
/// the account the chat runs as: so what refuses it is the sandbox, never the file's own mode.
fn held_on(machine: &str, project: &str) -> Vec<Held> {
    let host = hosts_process(machine);
    let one = |what, command: String| Held {
        what,
        path: told(machine, &command),
    };
    let held = vec![
        one(
            "the purlis installed there",
            "find /home/keeper/.config -path '*/server/*' -type f -name purlis | head -n 1".into(),
        ),
        one(
            "the unit that starts its host",
            "find /home/keeper/.config/systemd/user -maxdepth 1 -type f -name 'purlis-runner*.service' \
             | head -n 1"
                .into(),
        ),
        one(
            "git's config",
            format!("find '{project}/.git' -maxdepth 1 -name config"),
        ),
        one(
            "a git hook",
            format!("find '{project}/.git/hooks' -name pre-commit"),
        ),
        one(
            "the switch that ends the host's control group",
            format!(
                "at=/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/{host}/cgroup)/cgroup.kill; \
                 ls \"$at\""
            ),
        ),
    ];
    for file in &held {
        let (writable, said) = as_root(
            machine,
            &format!("runuser -u keeper -- test -w '{}'", file.path),
        );
        assert!(
            writable,
            "{} is the account's to write: {} {said}",
            file.what, file.path
        );
    }
    held
}

/// The project there has a repository of its own, as one whose code crossed to it has.
fn has_a_repository(machine: &str) -> String {
    let project = told(
        machine,
        &format!(
            "find /home/keeper -type d -path '*/{}/{PROJECT}'",
            purlis_core::datahome::PROJECTS
        ),
    );
    let (made, said) = as_root(
        machine,
        &format!(
            "runuser -u keeper -- sh -c 'rm -rf \"{project}/.git\" && git init -q \"{project}\" \
             && mkdir -p \"{project}/.git/hooks\" && : > \"{project}/.git/hooks/pre-commit\"'"
        ),
    );
    assert!(made, "{said}");
    project
}

pub(super) fn starts(rig: &Rig, desktop: &Pinned) -> Place {
    rig.driver
        .start(&Starting::New {
            chat: "01JCHAT0000000000000000000",
            of: FreshOf {
                plane: PROJECT.into(),
                workspace: "app".into(),
                root: None,
            },
            desktop,
        })
        .expect("the chat has a place")
        .place
}

#[test]
fn a_chat_is_refused_what_purlis_runs_on_and_the_desktop_hears_of_it() {
    purlis_core::unsteered!();
    let Some((rig, machine, _config, _pool)) = rig() else {
        return;
    };
    let desktop = rig.desktop();
    rig.driver.prepare(&desktop).expect("the machine is ready");
    signed_in_to(&CODEX, &machine);
    let place = starts(&rig, &desktop);
    let runtime = runtime();
    let (client, mut views, mut events, kept, chat, project) = runtime.block_on(async {
        let (client, views, events, kept) = linked_with_events(&rig, &place).await;
        client.subscribe(Since::new()).await.expect("its events");
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the host holds the project");
        has_a_manifest(&machine);
        let project = has_a_repository(&machine);
        // Its names alone, and nothing said of a sandbox: the host's own default.
        let chat = client
            .start_program(StartProgram {
                harness: Some("codex".into()),
                profile: Some("work".into()),
                program: Some("01JCHAT0000000000000000000".into()),
                run: Some("01JRVN00000000000000000000".into()),
                plane_skills: Some(false),
                ..StartProgram::of(PROJECT, ProgramKind::Harness)
            })
            .await
            .expect("the chat starts on the host");
        (client, views, events, kept, chat, project)
    });
    let folder = chats_folder(&CODEX, &machine, || {
        runtime.block_on(still_runs(&client, &mut views, &chat));
    });
    let host = hosts_process(&machine);

    // It writes where it works, so a refusal below is the file's and not the chat's.
    let (wrote, said) = ordered(&machine, &folder, 1, "echo mine > notes.txt");
    assert!(wrote, "the chat writes its own folder: {said}");

    for (at, file) in held_on(&machine, &project).iter().enumerate() {
        let sum = format!("cksum '{}' 2>&1", file.path);
        let (_, before) = as_root(&machine, &sum);
        let (wrote, said) = ordered(
            &machine,
            &folder,
            at + 2,
            &format!("echo 1 >> '{}'", file.path),
        );
        assert!(!wrote, "the chat wrote {}: {}", file.what, file.path);
        assert!(
            said.contains("Permission denied") || said.contains("Operation not permitted"),
            "{}: {said}",
            file.what
        );
        let (_, after) = as_root(&machine, &sum);
        assert_eq!(before, after, "{} is as it was", file.what);
    }
    assert_eq!(hosts_process(&machine), host, "the host runs on");

    // The first of them, purlis's own folder in the home, as the window is told of it.
    let line = runtime.block_on(async {
        loop {
            match tokio::time::timeout(PATIENCE, events.recv()).await {
                Ok(Some(Told::Pushed(Pushed::Heard { project, line, .. })))
                    if line["blocked"]["sandbox_blocked"]["kind"] == "home" =>
                {
                    assert_eq!(project, PROJECT);
                    break line["blocked"].clone();
                }
                Ok(Some(_)) => {}
                other => panic!("no refusal of the chat's was pushed: {other:?}"),
            }
        }
    });
    assert_eq!(line["sandbox_blocked"]["operation"], "write", "{line}");
    assert_eq!(line["sandbox_blocked"]["ours"], false, "{line}");
    assert_eq!(line["harness"], "codex", "{line}");

    kept.abort();
    rig.driver
        .stop(&place)
        .expect("the chat's place is let go of");
    let (gone, said) = as_root(&machine, &format!("rm -rf '{project}/.git'"));
    assert!(gone, "{said}");
    runtime.shutdown_timeout(Duration::from_secs(5));
}
