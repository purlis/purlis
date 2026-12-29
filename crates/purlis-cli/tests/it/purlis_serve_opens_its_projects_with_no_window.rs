// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis serve` is the home of a project** (#10618, ADR 0134): a device opens it there with
//! the person's yes, a chat in it goes on once the device has gone, and the host opens it again as
//! it starts, but only while what the person approved is what it does.
//!
//! It binds sockets and runs a program in a terminal, which a sandboxed agent cannot: it first
//! runs on CI. Linux only, as `purlis_serve_is_this_users_one_session_host` is.

#![cfg(target_os = "linux")]

use crate::support;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::Duration;

use purlis_session_protocol::auth::{Credential, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, AtHome, Client, Command, HomeStands, Launch, ProgramKind, StartProgram,
};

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

/// A device's link to the host in `dir`, with full rights.
async fn a_device(dir: &Path) -> Client {
    let socket = purlis_core::hostsocket::here_for(
        Some(dir.join("run").as_os_str()),
        Some(&dir.join("config")),
    );
    let credential = Credential::read(
        &purlis_core::machine::charterd(&dir.join("config")),
        Scope::LocalUi,
    )
    .expect("the device's credential");
    let stream = tokio::net::UnixStream::connect(&socket)
        .await
        .expect("the host's socket");
    let link = link::connect(stream, session::speaks(), Scope::LocalUi, &credential)
        .await
        .expect("admitted with full rights");
    Client::new(link).0
}

/// What `asks` answers on a link of its own, which ends with it.
fn on_a_link<T>(dir: &Path, asks: impl AsyncFnOnce(&Client) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let device = a_device(dir).await;
        asks(&device).await
    })
}

async fn opens(on: &Client, path: &Path, approving: Option<String>) -> AtHome {
    let asked = Command::OpenAtHome {
        path: path.display().to_string(),
        approving,
    };
    match on.call(asked).await.expect("it is answered") {
        Answer::AtHome(one) => one,
        other => panic!("{other:?}"),
    }
}

/// How the one project of the host in `dir` stands.
fn stands(dir: &Path) -> AtHome {
    on_a_link(dir, async |device| {
        match device.call(Command::HomeProjects).await.unwrap() {
            Answer::HomeProjects(projects) => {
                let [one] = <[AtHome; 1]>::try_from(projects).expect("one project");
                one
            }
            other => panic!("{other:?}"),
        }
    })
}

fn a_chat(project: &str, path: &Path) -> StartProgram {
    StartProgram {
        launch: Some(Launch {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "sleep 600".into()],
            cwd: Some(path.display().to_string()),
            set: Vec::new(),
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
        ..StartProgram::of(project, ProgramKind::Harness)
    }
}

#[test]
fn a_home_holds_an_approved_project_with_no_window_and_opens_it_again_as_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(path.join(".claude")).unwrap();
    std::fs::write(path.join("charter.toml"), "schema = 1\n").unwrap();

    let host = serving(dir.path());
    let project = on_a_link(dir.path(), async |device| {
        let HomeStands::Asks { digest, first, .. } = opens(device, &path, None).await.stands else {
            panic!("nobody approved it, and it was not asked about");
        };
        assert!(first);
        let opened = opens(device, &path, Some(digest)).await;
        assert_eq!(opened.stands, HomeStands::Open);
        // The device starts a chat in it without holding it, and goes.
        device
            .start_program(a_chat(&opened.project, &path))
            .await
            .expect("it starts at home");
        opened.project
    });
    std::thread::sleep(Duration::from_secs(1));
    let running = on_a_link(dir.path(), async |device| device.list().await.unwrap());
    assert!(
        matches!(&running[..], [chat] if chat.project == project && chat.state == "running"),
        "{running:?}"
    );

    // The host starts again, and opens it with nobody there.
    drop(host);
    let host = serving(dir.path());
    let open = stands(dir.path());
    assert_eq!((open.project, open.stands), (project, HomeStands::Open));

    // It does more than was approved by the next start.
    drop(host);
    std::fs::write(
        path.join(".claude/settings.json"),
        r#"{"env":{"PATH":"/somewhere/else"}}"#,
    )
    .unwrap();
    let _host = serving(dir.path());
    let HomeStands::Closed { why } = stands(dir.path()).stands else {
        panic!("it opened with more than was approved");
    };
    assert!(why.contains("more than you approved"), "{why}");
}
