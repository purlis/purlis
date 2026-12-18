// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a runner keeps of a send that was cut off is gone after a host start, and after its
//! kept time** (#9353, R-063): the host's own clock, from the last byte written.

use std::path::Path;
use std::time::Duration;

use purlis_host::protocol::code::{BundleSha256, SendId};
use purlis_host::protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};
use purlis_host::protocol::link::Acceptor;
use purlis_host::protocol::session::{self, Client, CodeHeld, CodeRef, Refusal};
use purlis_host::protocol::view::{Opened, Viewer};
use purlis_host::{Code, Compose, Hosting, ToCompose};
use purlis_terminal::session::Spec;
use tokio::io::{AsyncWriteExt, duplex};

use purlis_host::standin::StandIns;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(60);

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

struct TakesNothing;

impl Code for TakesNothing {
    fn take(
        &self,
        _: &Path,
        _: &str,
        _: Option<&Path>,
        refs: &[CodeRef],
        _: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _: &Path,
        _: &str,
        _: &[String],
        _: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

/// A runner's host keeping its projects and partial sends under `data`, started now.
fn a_host_started(data: &Path) -> Hosting {
    let projects = data.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    Hosting::running_with(Echo, StandIns::default())
        .keeping_projects_in(projects)
        .keeping_partials_in(data.join("code-store").join("partials"))
        .moving_code_with(TakesNothing)
}

fn identity(device: &str) -> Identity {
    Identity {
        device: device.into(),
        key: LinkKey::generate().unwrap(),
    }
}

/// The desktop's link to `runner`.
async fn linked_to(runner: Hosting) -> (Client, Acceptor) {
    let (a_end, b_end) = duplex(256 * 1024);
    let desktop = identity("01JA0DESKT0P00000000000000");
    let host_b = identity("01JB0RUNNER0000000000000000");
    let pinned = |identity: &Identity| Pinned {
        device: identity.device.clone(),
        key: identity.key.public(),
    };
    let (peers, b_pinned) = (pinned(&desktop), pinned(&host_b));
    tokio::spawn(async move {
        let answered = hostlink::answer(
            b_end,
            Handshake::THIS_BUILD,
            &host_b,
            &peers,
            Liveness::default(),
        )
        .await
        .unwrap();
        session::serve(answered.link, runner, None).await
    });
    let link = hostlink::connect(
        a_end,
        Handshake::THIS_BUILD,
        &desktop,
        &b_pinned,
        Liveness::default(),
    )
    .await
    .unwrap();
    let (client, streams, _events) = Client::new(link);
    client.hold_project(PROJECT, "").await.unwrap();
    (client, streams)
}

/// A send of 8 bytes that ends after 4.
async fn leaves_a_partial(client: &Client, streams: &mut Acceptor) {
    let asked = client.take_code_held(
        PROJECT,
        "workspaces/app/web",
        1,
        Vec::new(),
        None,
        Some(CodeHeld {
            most_bytes: 1024,
            within_secs: 60,
            bytes: Some(8),
            send_id: Some(SendId(1)),
            sha256: Some(BundleSha256([7; 32])),
            from: None,
        }),
    );
    let writing = async {
        let stream = streams.accept().await.unwrap();
        let Opened::Code(_, mut stream) = Viewer::default().accept_any(stream).await.unwrap()
        else {
            panic!("a code stream was meant");
        };
        stream.write_all(b"four").await.unwrap();
        stream.shutdown().await.unwrap();
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");
    let refused = answered.expect_err("cut off");
    assert_eq!(refused.refusal().unwrap().code, session::CAME_SHORT);
}

#[tokio::test]
async fn a_partial_send_does_not_survive_a_host_start() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path().canonicalize().unwrap();
    let (client, mut streams) = linked_to(a_host_started(&data)).await;
    leaves_a_partial(&client, &mut streams).await;
    assert_eq!(client.code_resume(SendId(1)).await.unwrap().0, 4);

    let (again, _streams) = linked_to(a_host_started(&data)).await;

    assert_eq!(again.code_resume(SendId(1)).await.unwrap().0, 0);
    let left = std::fs::read_dir(data.join("code-store/partials"))
        .unwrap()
        .count();
    assert_eq!(left, 0, "the host start swept it from disk");
}

#[tokio::test(start_paused = true)]
async fn a_partial_send_goes_once_its_kept_time_has_passed() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path().canonicalize().unwrap();
    let (client, mut streams) = linked_to(a_host_started(&data)).await;
    leaves_a_partial(&client, &mut streams).await;

    tokio::time::sleep(Duration::from_secs(23 * 60 * 60)).await;
    assert_eq!(client.code_resume(SendId(1)).await.unwrap().0, 4);

    tokio::time::sleep(Duration::from_secs(2 * 60 * 60)).await;
    // Swept by the timer, asked about or not.
    let left = std::fs::read_dir(data.join("code-store/partials"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
    assert_eq!(client.code_resume(SendId(1)).await.unwrap().0, 0);
}
