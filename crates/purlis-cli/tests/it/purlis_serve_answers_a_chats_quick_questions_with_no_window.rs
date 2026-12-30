// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis serve` answers its chats' quick questions with no window there** (#10617, ADR
//! 0134): a window holds a project, starts a chat, tells the host what it knows of it and goes.
//! The chat's own hooks and commands then ask, and the host answers.
//!
//! `purlis serve` is not purlis's app, so it cannot verify what the person accepted: here the
//! policy runs strict and the chat is told why. An accepted policy read with no window is tested in
//! `purlis_core::decider`, where a test can stand in for the app's keyring.
//!
//! It binds sockets and runs a program in a terminal, which a sandboxed agent cannot: it first
//! runs on CI. Linux only, as `purlis_serve_is_this_users_one_session_host` is.

#![cfg(target_os = "linux")]

use crate::support;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use purlis_core::attendance::{Begun, Fact};
use purlis_core::decider::{ChatFacts, HomeHolds, ProjectFacts, StopsHere, Telling};
use purlis_core::harness::Harness;
use purlis_session_protocol::auth::{Credential, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, Client, Command, Launch, ProgramKind, StartProgram,
};

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(60);

/// Ends the host this test started, by its pid, however the test ends.
struct Ends(Child);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `purlis serve` with its config, data and runtime homes in `dir`, once it says it is ready.
fn serving(dir: &Path) -> Ends {
    for folder in ["run", "config", "data"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    std::fs::set_permissions(dir.join("run"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut serve = support::purlis();
    serve
        .arg("serve")
        .env("PURLIS_CONFIG_HOME", dir.join("config"))
        .env("PURLIS_DATA_HOME", dir.join("data"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("TMPDIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut host = Ends(serve.spawn().expect("purlis serve starts"));
    let mut line = String::new();
    BufReader::new(host.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    if line.trim_end() != "ready" {
        let _ = host.0.kill();
        let mut said = String::new();
        let _ = host.0.stderr.take().unwrap().read_to_string(&mut said);
        panic!("the host did not say it was ready: {line:?}\n{said}");
    }
    host
}

/// A Claude Code hook's payload in `project`, in permission mode `mode`; a Bash call of
/// `command` where there is one.
fn payload(project: &Path, event: &str, mode: &str, command: Option<&str>) -> String {
    let mut said = serde_json::json!({
        "session_id": "11111111-2222-4333-8444-555555555555",
        "cwd": project,
        "hook_event_name": event,
        "permission_mode": mode,
    });
    match command {
        Some(command) => {
            said["tool_name"] = "Bash".into();
            said["tool_input"] = serde_json::json!({ "command": command });
        }
        None => said["prompt"] = "go on".into(),
    }
    said.to_string()
}

/// What the chat runs once the window is gone: `$1` is `purlis`, `$2` the folder that holds what
/// each hook is given and takes what each command says.
const ASKS_ONCE_ALONE: &str = r#"
cd "$2"
while [ ! -e go ]; do sleep 0.1; done
"$1" persona where > where.out 2>&1
{ cat calls.mcp; sleep 5; } | "$1" mcp > chats.out 2> chats.err
"$1" hook pretooluse < branch.in > branch.out 2>&1
"$1" hook pretooluse < publish.in > attended.out 2>&1
"$1" hook pretooluse < bypassing.in > bypassing.out 2>&1
"$1" hook pretooluse < publish.in > attended-still.out 2>&1
"$1" hook userpromptsubmit < bypassing-turn.in > /dev/null 2>&1
"$1" hook pretooluse < publish.in > lowered.out 2>&1
touch done
sleep 60
"#;

/// The chat's program, in `project`, reading and writing in `papers`.
fn a_chat(project: &Path, papers: &Path) -> StartProgram {
    StartProgram {
        launch: Some(Launch {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                ASKS_ONCE_ALONE.into(),
                "sh".into(),
                support::PURLIS.into(),
                papers.display().to_string(),
            ],
            cwd: Some(project.display().to_string()),
            set: vec![
                ("CHARTER_ROOT".into(), project.display().to_string()),
                ("CHARTER_HARNESS".into(), "claude-code".into()),
                ("CHARTER_WORKSPACE".into(), "alpha".into()),
            ],
            strip: Vec::new(),
            pass: Vec::new(),
            declared: Vec::new(),
            harness: None,
            git_hooks: None,
            reporting: None,
            confinement: None,
            prompt_key: None,
            pools_held: None,
        }),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

/// A chat a person started and is at, in workspace alpha, as the window tells the host of it.
fn attended(chat: u32, name: &str) -> ChatFacts {
    ChatFacts {
        chat,
        id: Some(format!("01J9CHAT0000000000000000{chat:02}")),
        name: name.to_owned(),
        persona: Some("ops".to_owned()),
        harness: Some("claude-code".to_owned()),
        workspace: Some("alpha".to_owned()),
        attendance: Some(Fact::at_start(
            Begun::Person,
            Some(Harness::ClaudeCode),
            &[],
        )),
        ..ChatFacts::default()
    }
}

/// A window's link to the host in `dir`.
async fn a_window(dir: &Path) -> Client {
    let socket = purlis_core::hostsocket::here_for(
        Some(dir.join("run").as_os_str()),
        Some(&dir.join("config")),
    );
    let credential = Credential::read(
        &purlis_core::machine::charterd(&dir.join("config")),
        Scope::LocalUi,
    )
    .expect("the window's credential");
    let stream = tokio::net::UnixStream::connect(&socket)
        .await
        .expect("the host's socket");
    let link = link::connect(stream, session::speaks(), Scope::LocalUi, &credential)
        .await
        .expect("admitted as the window");
    Client::new(link).0
}

/// What the host holds that this window does not, once told `chats`.
async fn told(window: &Client, chats: Vec<ChatFacts>) -> HomeHolds {
    let telling = Telling {
        whole: true,
        chats,
        project: Some(ProjectFacts::default()),
        ..Telling::default()
    };
    let answer = window
        .call(Command::TellHome {
            project: PROJECT.into(),
            facts: serde_json::to_value(telling).unwrap(),
            masks: None,
        })
        .await
        .expect("the host takes it");
    match answer {
        Answer::HomeHolds(holds) => serde_json::from_value(holds).expect("what it holds"),
        other => panic!("what the home holds, not {other:?}"),
    }
}

#[test]
fn a_chat_whose_window_went_is_answered_by_its_host() {
    let dir = tempfile::tempdir().unwrap();
    // Both inside the host's own `TMPDIR`, which is the fence of a test build
    // (`purlis_core::fence`): what the chat runs may act on no project outside it.
    let [project, papers] = ["project", "papers"].map(|name| {
        let folder = dir.path().canonicalize().unwrap().join(name);
        std::fs::create_dir(&folder).unwrap();
        folder
    });
    let papers = papers.as_path();
    // The committed template only logs a branch move in the project's root.
    std::fs::write(
        project.join("charter.toml"),
        "schema = 1\n[policy]\ntemplate = \"watch\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(project.join("workspaces/alpha")).unwrap();
    // Committed: the policy is read off the project's last commit, never its working tree, and a
    // project with no commit runs strict with nothing to accept.
    for args in [
        &["init", "-q"][..],
        &["add", "charter.toml"],
        &["commit", "-q", "-m", "settings"],
    ] {
        let made = support::command("git")
            .args(["-c", "user.name=Tester", "-c", "user.email=t@e.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&project)
            .status()
            .unwrap();
        assert!(made.success(), "git {args:?}");
    }

    const PUBLISH: Option<&str> = Some("gh release create v1.0.0");
    let calls = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "chats", "arguments": {}}}),
    ];
    let calls: String = calls.iter().map(|call| format!("{call}\n")).collect();
    for (name, text) in [
        ("calls.mcp", calls),
        (
            "branch.in",
            payload(
                &project,
                "PreToolUse",
                "default",
                Some("git checkout -b topic"),
            ),
        ),
        (
            "publish.in",
            payload(&project, "PreToolUse", "default", PUBLISH),
        ),
        (
            "bypassing.in",
            payload(&project, "PreToolUse", "bypassPermissions", PUBLISH),
        ),
        (
            "bypassing-turn.in",
            payload(&project, "UserPromptSubmit", "bypassPermissions", None),
        ),
    ] {
        std::fs::write(papers.join(name), text).unwrap();
    }

    let _host = serving(dir.path());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    // A window holds the project, starts the chat, says what it knows of it, and goes.
    let number = runtime.block_on(async {
        let window = a_window(dir.path()).await;
        window
            .hold_project(PROJECT, project.to_str().unwrap())
            .await
            .expect("held");
        let started = window
            .start_program_told(a_chat(&project, papers))
            .await
            .expect("it starts");
        let number = started.number.expect("its number");
        let chats = vec![
            attended(number, "ship it"),
            attended(number + 1, "the deploy fix"),
        ];
        let holds = told(&window, chats).await;
        // It can carry a stop out (#2226), and has none under way.
        let stops = holds.stops.as_ref().expect("it carries stops out");
        assert!(!stops.home.is_empty());
        let stops = StopsHere {
            home: stops.home.clone(),
            ..StopsHere::default()
        };
        let nothing_else = HomeHolds {
            stops: Some(stops),
            ..HomeHolds::default()
        };
        assert_eq!(holds, nothing_else);
        number
    });
    // The link's tasks end with their runtime, and with them the link.
    drop(runtime);
    std::thread::sleep(Duration::from_secs(1));

    std::fs::write(papers.join("go"), "").unwrap();
    let until = Instant::now() + PATIENCE;
    while !papers.join("done").exists() {
        assert!(Instant::now() < until, "the chat's commands did not end");
        std::thread::sleep(Duration::from_millis(100));
    }
    let said = |name: &str| std::fs::read_to_string(papers.join(name)).unwrap();

    let place = said("where.out");
    assert!(place.contains("ship it"), "{place}");
    assert!(place.contains("the deploy fix"), "{place}");
    let chats = said("chats.out");
    assert!(
        chats.contains("the deploy fix"),
        "{chats}\n{}",
        said("chats.err")
    );

    let branch = said("branch.out");
    assert!(branch.contains("deny"), "strict: {branch}");
    assert!(
        branch.contains("purlis could not check"),
        "it says why: {branch}"
    );

    const REFUSED: &str = "Publishing is on purlis's floor";
    for (asked, refused) in [
        ("attended.out", false),
        // The line's own word lowers its answer, and not the chat's fact.
        ("bypassing.out", true),
        ("attended-still.out", false),
        // The report the host heard lowered the fact, whatever the line now says.
        ("lowered.out", true),
    ] {
        let said = said(asked);
        assert_eq!(said.contains(REFUSED), refused, "{asked}: {said}");
    }

    // A window that comes back cannot raise it, and is told so.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let window = a_window(dir.path()).await;
        window
            .hold_project(PROJECT, project.to_str().unwrap())
            .await
            .expect("held again");
        let back = attended(number, "ship it");
        let id = back.id.clone();
        assert_eq!(told(&window, vec![back]).await.unattended, [(number, id)]);
    });
}
