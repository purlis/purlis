// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A held project's open chats are answered by the host** (1.104, H1.1, R-630): `open_chats_of`
//! answers each chat program the host runs in the project that no client has closed, running or
//! ended, with its chat's own id where its start named it, its number and the folder it stands
//! in, so the window's sweeper knows who is open without waiting for its own chats. A chat whose
//! id the host minted is answered with none: no claim could be matched to it. Spoken to over the
//! session protocol on in-memory links; the programs are stand-ins.

#![cfg(unix)]

use purlis_host::standin::StandIns;
use purlis_host::{Compose, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Client, Events, Exit, Launch, OpenChat, ProgramKind, StartProgram,
};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const OTHER: &str = "01J9PRJCT00000000000000001";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

async fn a_window(hosting: &Hosting) -> (Client, Events) {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), hosting.clone(), None));
    let (client, _views, events) = Client::new(client.unwrap());
    client.subscribe(session::Since::new()).await.unwrap();
    (client, events)
}

/// A launch the window composed, standing in `cwd`.
fn in_folder(cwd: Option<&str>) -> Launch {
    Launch {
        program: "/bin/echo".into(),
        args: Vec::new(),
        cwd: cwd.map(Into::into),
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
    }
}

async fn starts(
    window: &Client,
    project: &str,
    number: u32,
    chat: Option<&str>,
    cwd: Option<&str>,
) -> String {
    window
        .start_program(StartProgram {
            number: Some(number),
            program: chat.map(Into::into),
            launch: Some(in_folder(cwd)),
            ..StartProgram::of(project, ProgramKind::Harness)
        })
        .await
        .expect("it starts")
}

#[tokio::test]
async fn each_chat_no_client_has_closed_is_answered_with_its_id_number_and_folder() {
    let runs = StandIns::default();
    let hosting = Hosting::running_with(Echo, runs.clone());
    let (project, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (window, _events) = a_window(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    window
        .hold_project(OTHER, other.path().to_str().unwrap())
        .await
        .unwrap();

    starts(
        &window,
        PROJECT,
        1,
        Some("01J9CHAT0000000000000000001"),
        Some("/p/one"),
    )
    .await;
    starts(&window, PROJECT, 2, None, None).await;
    starts(
        &window,
        PROJECT,
        3,
        Some("01J9CHAT0000000000000000003"),
        Some("/p/three"),
    )
    .await;
    let closed = starts(
        &window,
        PROJECT,
        4,
        Some("01J9CHAT0000000000000000004"),
        Some("/p/four"),
    )
    .await;
    starts(
        &window,
        OTHER,
        5,
        Some("01J9CHAT0000000000000000005"),
        Some("/o/five"),
    )
    .await;
    runs.ran()[2].1.ends(Exit::Code(0));
    window.close(&closed).await.expect("it closes");

    let mut open = window
        .open_chats_of(PROJECT)
        .await
        .expect("who is open is answered");
    open.sort_by_key(|chat| chat.number);
    assert_eq!(
        open,
        [
            OpenChat {
                chat: Some("01J9CHAT0000000000000000001".into()),
                number: 1,
                cwd: Some("/p/one".into()),
                ended: false,
            },
            OpenChat {
                chat: None,
                number: 2,
                cwd: None,
                ended: false,
            },
            OpenChat {
                chat: Some("01J9CHAT0000000000000000003".into()),
                number: 3,
                cwd: Some("/p/three".into()),
                ended: true,
            },
        ],
        "named, minted and ended, never closed, and none of another project's"
    );
}

#[tokio::test]
async fn a_project_the_link_does_not_hold_is_refused() {
    let hosting = Hosting::running_with(Echo, StandIns::default());
    let (window, _events) = a_window(&hosting).await;
    let refused = window
        .open_chats_of(PROJECT)
        .await
        .expect_err("not held on this link");
    assert_eq!(
        refused.refusal().map(|r| r.code.as_str()),
        Some(session::NO_SUCH_PROJECT)
    );
}

/// Starts every program standing in a folder whose path is not UTF-8.
struct InAFolderNotUtf8;

impl Compose for InAFolderNotUtf8 {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        use std::os::unix::ffi::OsStrExt;
        let mut spec = Spec::new("/bin/echo", starting.size);
        spec.cwd = Some(std::ffi::OsStr::from_bytes(b"/p/\xffone").into());
        Ok(spec)
    }
}

/// **A folder the protocol cannot name is never answered as another** (review of #8545): a chat
/// standing in a path that is not UTF-8 would be sent as some other path, and the folder it stands
/// in judged as one no chat stands in. Who is open is refused, so it reads not known.
#[tokio::test]
async fn a_chat_standing_in_a_folder_whose_path_is_not_utf8_refuses_who_is_open() {
    let hosting = Hosting::running_with(InAFolderNotUtf8, StandIns::default());
    let project = tempfile::tempdir().unwrap();
    let (window, _events) = a_window(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    window
        .start_program(StartProgram {
            number: Some(1),
            program: Some("01J9CHAT0000000000000000001".into()),
            ..StartProgram::of(PROJECT, ProgramKind::Harness)
        })
        .await
        .expect("it starts");

    let refused = window
        .open_chats_of(PROJECT)
        .await
        .expect_err("a folder it cannot name is not answered");
    assert_eq!(
        refused.refusal().map(|r| r.code.as_str()),
        Some(session::NOT_ALLOWED)
    );
}
