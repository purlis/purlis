// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host given a decider hands it to each held project's hook channel, and to it alone goes
//! what the window tells of its chats (#10617, ADR 0134): spoken to over the session protocol
//! on an in-memory link. The decider here is a stand-in; the core's is
//! `purlis_core::decider`, tested in `purlis-core`, and against a real host in `purlis-cli`.

#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex};

use purlis_host::standin::StandIns;
use purlis_host::{
    Asking, Channel, Compose, Decide, Decided, Decider, HandOn, Hear, Hosting, ToCompose,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, Answer, Client, Command, Reporting};
use purlis_terminal::session::Spec;
use serde_json::{Value, json};
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct NothingRuns;

impl Compose for NothingRuns {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

struct Hears;

impl Hear for Hears {
    fn open(&self, _: &str, _: &Path, _: HandOn) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(Some(Arc::new(AskingChannel::default())))
    }
}

/// A channel that keeps the decider it is given.
#[derive(Default)]
struct AskingChannel(Mutex<Option<Arc<dyn Decider>>>);

impl Channel for AskingChannel {
    fn report_to(&self, number: u32) -> Result<Reporting, String> {
        Ok(Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }
    fn bind(&self, _: u32, _: u32) {}
    fn ended(&self, _: u32, _: u32) {}
    fn forget(&self, _: u32) {}
    fn replied(&self, _: u64, _: Value) {}
    fn window_holds(&self, link: u64) {
        if let Some(decider) = &*self.0.lock().unwrap() {
            decider.held_by(link);
        }
    }
    fn link_let_go(&self, link: u64) {
        if let Some(decider) = &*self.0.lock().unwrap() {
            decider.let_go_by(link);
        }
    }
    fn decides_with(&self, decider: Arc<dyn Decider>) {
        *self.0.lock().unwrap() = Some(decider);
    }
    fn home_told(&self, link: u64, facts: Value) -> Result<Value, String> {
        match &*self.0.lock().unwrap() {
            Some(decider) => decider.told(link, facts),
            None => Ok(Value::Null),
        }
    }
}

/// A decider that says back what it was told, and for which project.
struct SaysBack(String);

/// Each link a [`KeepsLinks`] was told of, in order.
type Links = Arc<Mutex<Vec<(&'static str, u64)>>>;

/// A decider that keeps which links held the project, told it and let it go.
struct KeepsLinks(Links);

impl Decide for KeepsLinks {
    fn open(&self, _: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        Some(Arc::new(KeepsLinks(Arc::clone(&self.0))))
    }
}

impl Decider for KeepsLinks {
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn told(&self, link: u64, _: Value) -> Result<Value, String> {
        self.0.lock().unwrap().push(("told", link));
        Ok(Value::Null)
    }
    fn held_by(&self, link: u64) {
        self.0.lock().unwrap().push(("held", link));
    }
    fn let_go_by(&self, link: u64) {
        self.0.lock().unwrap().push(("let go", link));
    }
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

impl Decide for SaysBack {
    fn open(&self, project: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        Some(Arc::new(SaysBack(project.to_owned())))
    }
}

impl Decider for SaysBack {
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn held_by(&self, _: u64) {}
    fn let_go_by(&self, _: u64) {}
    fn told(&self, _: u64, facts: Value) -> Result<Value, String> {
        if facts == json!("nonsense") {
            return Err("those are no facts of a chat".to_owned());
        }
        Ok(json!({ "project": self.0, "told": facts }))
    }
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

async fn linked(hosting: &Hosting) -> Client {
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
    Client::new(client.unwrap()).0
}

async fn tells(client: &Client, facts: Value) -> Result<Answer, String> {
    client
        .call(Command::TellHome {
            project: PROJECT.into(),
            facts,
        })
        .await
        .map_err(|why| why.to_string())
}

#[tokio::test]
async fn what_the_window_tells_of_its_chats_reaches_the_projects_decider() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears)
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(
        tells(&window, json!({"chats": []})).await.unwrap(),
        Answer::HomeHolds(json!({"project": PROJECT, "told": {"chats": []}}))
    );
    let refused = tells(&window, json!("nonsense")).await.unwrap_err();
    assert!(refused.contains("no facts of a chat"), "{refused}");
}

#[tokio::test]
async fn a_link_that_does_not_hold_the_project_tells_its_home_nothing() {
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears)
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    assert!(tells(&window, json!({"chats": []})).await.is_err());
}

#[tokio::test]
async fn a_host_given_no_decider_keeps_nothing_it_is_told() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears);
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(
        tells(&window, json!({"chats": []})).await.unwrap(),
        Answer::HomeHolds(Value::Null)
    );
}

#[tokio::test]
async fn the_decider_is_told_which_link_holds_the_project_tells_it_and_lets_it_go() {
    let project = tempfile::tempdir().unwrap();
    let links = Links::default();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears)
        .deciding_with(KeepsLinks(Arc::clone(&links)));
    let (one, other) = (linked(&hosting).await, linked(&hosting).await);
    for window in [&one, &other] {
        window
            .hold_project(PROJECT, project.path().to_str().unwrap())
            .await
            .unwrap();
        tells(window, json!({})).await.unwrap();
    }
    one.call(Command::LetGoOfProject {
        project: PROJECT.into(),
    })
    .await
    .unwrap();
    let told = links.lock().unwrap().clone();
    let [(_, first), _, (_, second), ..] = told[..] else {
        panic!("{told:?}");
    };
    assert_ne!(first, second);
    assert_eq!(
        told,
        [
            ("held", first),
            ("told", first),
            ("held", second),
            ("told", second),
            ("let go", first),
        ]
    );
}
