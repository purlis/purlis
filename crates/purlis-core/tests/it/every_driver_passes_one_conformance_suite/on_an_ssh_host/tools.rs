// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's declared tools in a chat on a native SSH host** (#10270): the chat runs the Node
//! its project declares, installed there once through mise, and only from a host the project's
//! policy lets it reach.

use purlis_session_protocol::session;

use super::*;

/// The Node a project here declares, which is not the machine's ([`THE_MACHINES_NODE`]).
const DECLARED_NODE: &str = "24.1.0";

/// What the machine's own `node` answers.
const THE_MACHINES_NODE: &str = "v0.0.1-the-machines";

/// The host a Node install downloads from.
const NODES_HOST: &str = "nodejs.org";

/// The chat, in a stand-in Claude Code: it runs `node` and says what came of it.
const THE_CHATS_SCRIPT: &str = r#"#!/bin/sh
for word in "$@"; do [ "$word" = --version ] && { echo '2.1.283 (Claude Code)'; exit 0; }; done
node --version >node-out 2>node-err; code=$?
{ echo "exit $code"; cat node-out node-err; } >node-said.part
mv node-said.part node-said
exec sleep 6000
"#;

/// Runs `script` on the machine as its root, and answers what it printed.
fn ran(machine: &str, script: &str) -> String {
    let (ran, said) = as_root(machine, script);
    assert!(ran, "{script}\n{said}");
    said
}

/// Puts `text` at `path` on the machine, `owner`'s, with `mode`.
fn put(machine: &str, path: &str, owner: &str, mode: &str, text: &str) {
    use base64::Engine as _;
    let text = base64::engine::general_purpose::STANDARD.encode(text);
    ran(
        machine,
        &format!(
            "echo {text} | base64 -d >'{path}' && chown {owner}: '{path}' \
             && chmod {mode} '{path}'"
        ),
    );
}

/// The machine with the pinned mise, a stand-in Claude Code and a `node` of its own, and no
/// tool installed for any project.
fn with_mise(machine: &str) {
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ssh-runner/mise.sh");
    let there = purlis_core::forklock::output(std::process::Command::new(script).arg(machine))
        .expect("mise.sh runs");
    assert!(
        there.status.success(),
        "{}",
        String::from_utf8_lossy(&there.stderr)
    );
    ran(
        machine,
        "rm -rf /home/keeper/.local/share/purlis/cache-homes",
    );
    put(
        machine,
        "/usr/local/bin/claude",
        "root",
        "0755",
        THE_CHATS_SCRIPT,
    );
    let node = format!("#!/bin/sh\necho {THE_MACHINES_NODE}\n");
    put(machine, "/usr/local/bin/node", "root", "0755", &node);
}

/// Starts a sandboxed chat in a project there that declares [`DECLARED_NODE`] and may reach
/// `hosts`, and answers what its `node` said once it has, or the first hosts purlis's proxy
/// refused it or asks the person about.
fn nodes_answer(rig: &Rig, machine: &str, hosts: &[&str]) -> Result<String, String> {
    let desktop = rig.desktop();
    rig.driver.prepare(&desktop).expect("the machine is ready");
    let started = rig
        .driver
        .start(&Starting::New {
            chat: "01JCHAT0000000000000000000",
            of: FreshOf {
                plane: PROJECT.into(),
                workspace: "app".into(),
                root: None,
            },
            desktop: &desktop,
        })
        .expect("the chat has a place");
    let runtime = runtime();
    let answer = runtime.block_on(async {
        let (client, _views, mut events, kept) = linked_with_events(rig, &started.place).await;
        client
            .subscribe(session::Since::new())
            .await
            .expect("subscribed");
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the runner holds the project");
        let root = ran(
            machine,
            &format!("find /home/keeper -type d -path '*/projects/{PROJECT}' | head -n 1"),
        );
        let root = root.trim();
        assert!(!root.is_empty(), "the runner holds the project somewhere");
        let manifest = format!(
            "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"toolchains\"]\n\
             hosts = {hosts:?}\n"
        );
        let declares = format!("[tools]\nnode = \"{DECLARED_NODE}\"\n");
        for (name, text) in [("purlis.toml", manifest), ("mise.toml", declares)] {
            put(machine, &format!("{root}/{name}"), "keeper", "0644", &text);
        }
        ran(machine, &format!("rm -f {root}/node-said"));
        client
            .keep_profile(session::ProfileToKeep {
                name: "work".into(),
                harness: "claude".into(),
                sandbox_only: true,
                pinned: None,
                settings: None,
                settings_staged: None,
                settings_changed: None,
            })
            .await
            .expect("the runner keeps the profile");
        let chat = client
            .start_program(session::StartProgram {
                program: Some(ulid::Ulid::generate().to_string()),
                run: Some(ulid::Ulid::generate().to_string()),
                profile: Some("work".into()),
                ..session::StartProgram::of(PROJECT, session::ProgramKind::Harness)
            })
            .await
            .expect("the chat starts in its sandbox");
        let deadline = Instant::now() + PATIENCE;
        let answer = loop {
            assert!(Instant::now() < deadline, "node never answered");
            if let Ok(Some(session::Told::Pushed(session::Pushed::Sandbox { told, .. }))) =
                tokio::time::timeout(Duration::from_secs(2), events.recv()).await
            {
                match told {
                    session::SandboxTold::Refused { host, .. } => break Err(host),
                    session::SandboxTold::Asked { targets } => break Err(targets.join(" ")),
                    _ => {}
                }
            }
            let (there, said) = as_root(machine, &format!("cat {root}/node-said"));
            if there {
                break Ok(said);
            }
        };
        client.stop(&chat).await.expect("the chat stops");
        kept.abort();
        answer
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    rig.driver
        .stop(&started.place)
        .expect("the chat's place is let go of");
    answer
}

/// **A declared Node is the one the chat runs, installed once** (#10270): the first chat
/// installs it from nodejs.org, and a second, which may not reach that host, runs it.
#[test]
#[ignore = "waits for a person to pin mise in tests/ssh-runner/mise.sh (#10270)"]
fn a_chat_runs_the_node_its_project_declares_and_a_second_runs_it_without_a_download() {
    purlis_core::unsteered!();
    let Some((rig, machine, _, _)) = rig() else {
        return;
    };
    with_mise(&machine);
    let declared = Ok(format!("exit 0\nv{DECLARED_NODE}\n"));
    assert_eq!(nodes_answer(&rig, &machine, &[NODES_HOST]), declared);
    assert_eq!(nodes_answer(&rig, &machine, &[]), declared, "installed");
}

/// **An install goes only where the policy lets the chat go** (#10270): the refusal names the
/// host.
#[test]
#[ignore = "waits for a person to pin mise in tests/ssh-runner/mise.sh (#10270)"]
fn an_install_from_a_host_the_policy_does_not_allow_is_refused_by_name() {
    purlis_core::unsteered!();
    let Some((rig, machine, _, _)) = rig() else {
        return;
    };
    with_mise(&machine);
    let refused = nodes_answer(&rig, &machine, &[]).expect_err("nothing is installed");
    assert!(refused.contains(NODES_HOST), "{refused}");
}
