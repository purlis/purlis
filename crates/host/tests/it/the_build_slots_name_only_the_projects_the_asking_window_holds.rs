// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The build slots name only the projects the asking window holds** (1.110, #9561): the host
//! answers `build_slots` with its pool, each build's project named only where the link that asks
//! holds it, so a window learns no other project's name. The pool is a stand-in here; the real
//! one is the core's (`purlis_core::buildslots`).

#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;

use purlis_host::{Channel, Compose, HandOn, Hear, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, BuildSlots, BuildStanding, Client, SlottedBuild};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const HELD_HERE: &str = "01J9PRJCT00000000000000000";
const HELD_ELSEWHERE: &str = "01J9PRJCT00000000000000001";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

fn build(project: &str, chat: u32, standing: BuildStanding, place: Option<u32>) -> SlottedBuild {
    SlottedBuild {
        project: Some(project.to_owned()),
        chat,
        label: "cargo test".to_owned(),
        standing,
        place,
        for_secs: 60,
    }
}

/// A pool with a build of each project, held and waiting.
struct Pooled;

impl Hear for Pooled {
    fn open(
        &self,
        _project: &str,
        _path: &Path,
        _hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(None)
    }

    fn build_slots(&self) -> Option<BuildSlots> {
        Some(BuildSlots {
            slots: 1,
            width: 4,
            builds: vec![
                build(HELD_ELSEWHERE, 3, BuildStanding::Held, None),
                build(HELD_HERE, 3, BuildStanding::Waiting, Some(1)),
            ],
        })
    }
}

async fn a_window(hosting: &Hosting) -> Client {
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
    let (client, _views, _events) = Client::new(client.unwrap());
    client
}

#[tokio::test]
async fn a_build_of_a_project_the_window_does_not_hold_is_answered_without_its_name() {
    let hosting = Hosting::hearing_with(Echo, purlis_host::standin::StandIns::default(), Pooled);
    let project = tempfile::tempdir().unwrap();
    let window = a_window(&hosting).await;
    window
        .hold_project(HELD_HERE, project.path().to_str().unwrap())
        .await
        .unwrap();
    let slots = window.build_slots().await.expect("the slots are answered");
    assert_eq!(slots.slots, 1);
    assert_eq!(slots.width, 4);
    assert_eq!(
        slots.builds,
        [
            SlottedBuild {
                project: None,
                ..build(HELD_ELSEWHERE, 3, BuildStanding::Held, None)
            },
            build(HELD_HERE, 3, BuildStanding::Waiting, Some(1)),
        ],
        "its own project named, the other's not"
    );
}

#[tokio::test]
async fn a_host_that_keeps_no_build_slots_answers_none() {
    let hosting = Hosting::new(Echo);
    let window = a_window(&hosting).await;
    let slots = window.build_slots().await.expect("answered");
    assert_eq!(slots.slots, 0);
    assert!(slots.builds.is_empty());
}
