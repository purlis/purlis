// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's permission ask waits in `purlis serve` with no window there, and a client answers
//! it** (#10619, ADR 0134): a window holds a project, starts a chat, tells the host what it knows
//! of it and goes. The chat's own permission hook then asks, and what the hook prints is what the
//! client chose.
//!
//! This host is not purlis's app, so it takes no masks and shows no ask whole, whatever a window
//! says its masks know: a client denies one there. An Allow with no window is
//! `purlis_core`'s own test, of the home the app's host has (`a_clients_allow_reaches_the_chat_with_no_window`).
//!
//! It binds sockets and runs a program in a terminal, which a sandboxed agent cannot: it first
//! runs on CI. Linux only, as `purlis_serve_is_this_users_one_session_host` is.

#![cfg(target_os = "linux")]

use crate::support;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_core::decider::{ChatFacts, ProjectFacts, Telling};
use purlis_session_protocol::asks::{AnswerOnce, AskAnswered, AsksSnapshot, OutcomeClass};
use purlis_session_protocol::auth::{Credential, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Client, Command, Events, Launch, ProgramKind, Pushed, Since, StartProgram, Told,
};

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(45);
/// What only the window knows to be a secret.
const VALUE: &str = "wren-harbor-quilt-58213";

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

/// A Claude Code permission hook's payload in `project`, for a Bash call of `command`.
fn asks_to_run(project: &Path, command: &str) -> String {
    serde_json::json!({
        "session_id": "11111111-2222-4333-8444-555555555555",
        "cwd": project,
        "hook_event_name": "PermissionRequest",
        "permission_mode": "default",
        "tool_name": "Bash",
        "tool_input": { "command": command },
    })
    .to_string()
}

/// What the chat runs once the window is gone: `$1` is `purlis`, `$2` the folder that holds what
/// each hook is given and takes what it prints.
const ASKS_ONCE_ALONE: &str = r#"
cd "$2"
for ask in plain secret; do
  while [ ! -e "go-$ask" ]; do sleep 0.1; done
  "$1" hook permissionrequest < "$ask.in" > "$ask.out" 2> "$ask.err"
  touch "done-$ask"
done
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

/// A link of `scope` to the host in `dir`.
async fn a_client(dir: &Path, scope: Scope) -> (Arc<Client>, Events) {
    let socket = purlis_core::hostsocket::here_for(
        Some(dir.join("run").as_os_str()),
        Some(&dir.join("config")),
    );
    let credential = Credential::read(&purlis_core::machine::charterd(&dir.join("config")), scope)
        .expect("its credential");
    let stream = tokio::net::UnixStream::connect(&socket)
        .await
        .expect("the host's socket");
    let link = link::connect(stream, session::speaks(), scope, &credential)
        .await
        .expect("admitted");
    let (client, _views, events) = Client::new(link);
    (Arc::new(client), events)
}

/// A window takes the project, does `work` in it, and goes.
async fn a_window_comes_and_goes<T>(
    dir: &Path,
    project: &Path,
    work: impl AsyncFnOnce(&Client) -> T,
) -> T {
    let (window, events) = a_client(dir, Scope::LocalUi).await;
    window
        .hold_project(PROJECT, project.to_str().unwrap())
        .await
        .expect("held");
    let made = work(&window).await;
    drop((window, events));
    tokio::time::sleep(Duration::from_secs(1)).await;
    made
}

/// Tells the home of chat `number`, whose every value its masks know where `masks_know`.
async fn tells(window: &Client, number: u32, masks_know: bool) {
    let telling = Telling {
        whole: true,
        chats: vec![ChatFacts {
            chat: number,
            name: "ship it".to_owned(),
            harness: Some("claude-code".to_owned()),
            masks_know,
            ..ChatFacts::default()
        }],
        project: Some(ProjectFacts::default()),
        ..Telling::default()
    };
    window
        .call(Command::TellHome {
            project: PROJECT.into(),
            facts: serde_json::to_value(telling).unwrap(),
            masks: None,
        })
        .await
        .expect("the host takes it");
}

/// The asks the host holds, once there is one.
async fn an_ask(client: &Client, events: &mut Events) -> AsksSnapshot {
    let until = Instant::now() + PATIENCE;
    loop {
        client.follow_asks(None).await.expect("it follows");
        let snapshot = loop {
            match tokio::time::timeout(PATIENCE, events.recv()).await {
                Ok(Some(Told::Pushed(Pushed::Asks(snapshot)))) => break snapshot,
                Ok(Some(_)) => {}
                other => panic!("no asks came: {other:?}"),
            }
        };
        if !snapshot.asks.is_empty() {
            return snapshot;
        }
        assert!(Instant::now() < until, "the chat's ask did not come");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `answer` to the one ask of `asks`, as this test's `nth` answer: each has an id of its own.
async fn answers(client: &Client, asks: &AsksSnapshot, answer: &str, nth: u8) -> AskAnswered {
    let ask = &asks.asks[0];
    let once = AnswerOnce {
        action: format!("01JB2Z3V5K7M9P1R3T5W7Y9A{nth:02}"),
        store: asks.store.clone(),
        project: PROJECT.into(),
        digest: ask.digest.clone(),
        seen_at: asks.now,
    };
    client
        .answer_once(ask.shown.chat, &ask.shown.ask, answer, once)
        .await
        .expect("it is answered")
}

/// What the chat's hook printed for `ask`, once it ended.
async fn printed(papers: &Path, ask: &str) -> String {
    let until = Instant::now() + PATIENCE;
    while !papers.join(format!("done-{ask}")).exists() {
        assert!(Instant::now() < until, "the hook of {ask} did not end");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let read = |end: &str| std::fs::read_to_string(papers.join(format!("{ask}.{end}"))).unwrap();
    assert_eq!(read("err"), "", "the hook of {ask}");
    read("out")
}

#[tokio::test]
async fn a_chats_ask_waits_with_no_window_and_the_answer_reaches_its_hook() {
    let dir = tempfile::tempdir().unwrap();
    // Both inside the host's own `TMPDIR`, which is the fence of a test build
    // (`purlis_core::fence`): what the chat runs may act on no project outside it.
    let [project, papers] = ["project", "papers"].map(|name| {
        let folder = dir.path().canonicalize().unwrap().join(name);
        std::fs::create_dir(&folder).unwrap();
        folder
    });
    std::fs::write(project.join("charter.toml"), "schema = 1\n").unwrap();
    let secret = format!("deploy --with {VALUE}");
    for (name, command) in [("plain.in", "npm test"), ("secret.in", secret.as_str())] {
        std::fs::write(papers.join(name), asks_to_run(&project, command)).unwrap();
    }
    let _host = serving(dir.path());
    let number = a_window_comes_and_goes(dir.path(), &project, async |window| {
        let started = window
            .start_program_told(a_chat(&project, &papers))
            .await
            .expect("it starts");
        let number = started.number.expect("its number");
        tells(window, number, true).await;
        number
    })
    .await;
    let (client, mut heard) = a_client(dir.path(), Scope::Approval).await;
    client.subscribe(Since::new()).await.unwrap();

    std::fs::write(papers.join("go-plain"), "").unwrap();
    let asked = an_ask(&client, &mut heard).await;
    let shown = &asked.asks[0].shown;
    assert_eq!(shown.chat, number);
    assert_eq!(shown.says, purlis_core::secrets::forphone::MASK);

    // A window that opens and closes meanwhile leaves it waiting, and what it tells next holds.
    a_window_comes_and_goes(dir.path(), &project, async |window| {
        tells(window, number, true).await;
    })
    .await;
    let still = an_ask(&client, &mut heard).await;
    assert_eq!(still.asks, asked.asks);

    let allowed = answers(&client, &still, "allow", 1).await;
    assert_ne!(allowed.class, OutcomeClass::Done, "{allowed:?}");
    let answered = answers(&client, &still, "deny", 4).await;
    assert_eq!(answered.class, OutcomeClass::Done, "{answered:?}");
    let said = printed(&papers, "plain").await;
    assert!(said.contains(r#""behavior":"deny""#), "{said}");

    // One that may repeat a value the host does not know shows no word of itself.
    a_window_comes_and_goes(dir.path(), &project, async |window| {
        tells(window, number, false).await;
    })
    .await;
    std::fs::write(papers.join("go-secret"), "").unwrap();
    let asked = an_ask(&client, &mut heard).await;
    let whole = serde_json::to_string(&asked).unwrap();
    assert!(!whole.contains(VALUE), "{whole}");
    assert!(!whole.contains("deploy"), "{whole}");
    let refused = answers(&client, &asked, "allow", 2).await;
    assert_ne!(refused.class, OutcomeClass::Done, "{refused:?}");
    let denied = answers(&client, &asked, "deny", 3).await;
    assert_eq!(denied.class, OutcomeClass::Done, "{denied:?}");
    let said = printed(&papers, "secret").await;
    assert!(said.contains(r#""behavior":"deny""#), "{said}");
}
