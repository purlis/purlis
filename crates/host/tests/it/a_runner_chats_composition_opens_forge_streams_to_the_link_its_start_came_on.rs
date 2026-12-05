// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat a runner composes for a start that carries a forge route opens forge streams to the
//! link its start came on** (1.107, #8734, ADR 0128 D9 as amended 2026-12-03): what composes it
//! is given an opener, whose every stream reaches that link under the chat's run, and what it
//! holds for the chat (its doors) ends with the chat's confinement. A start with no forge route
//! is given no opener. A Probe's doors (1.108, #8288) end when its program does, with no close:
//! no route outlives the probe. The binary's composition is a stand-in here; the core's doors are
//! tested in `purlis_core::forge::forwarding`.

#![cfg(unix)]

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use purlis_host::standin::{StandInConfines, StandIns};
use purlis_host::{Channel, Compose, HandOn, Hear, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::forge::{Door, Forwarded, Opens};
use purlis_session_protocol::link::{self, Acceptor};
use purlis_session_protocol::session::{
    self, Beside, Client, ConfinePlan, Exit, ProgramKind, StartProgram,
};
use purlis_session_protocol::view::{Opened, Viewer};
use purlis_terminal::session::Spec;
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

const PROJECT: &str = "01J9PRJCT00000000000000000";
const RUN: &str = "01J9RUN0000000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// The opener a composition was given, held weakly: gone once nothing keeps it.
type OpenerSeen = Arc<
    Mutex<
        Option<Weak<dyn Fn(Door) -> std::io::Result<std::os::unix::net::UnixStream> + Send + Sync>>,
    >,
>;

/// Composes a start as its binary would: with a forge route, it sends `ping` on a plain forge
/// stream, says what came back, and holds what ends with the chat, the opener among it, as the
/// core's doors hold theirs; without one, it says whether it was given an opener.
struct ComposesWithItsDoors {
    held_ended: Arc<AtomicBool>,
    opener: OpenerSeen,
}

/// What a composition holds for its chat, its opener with it: told when it ends.
struct Doors(Arc<AtomicBool>, #[allow(dead_code)] Opens);

impl Drop for Doors {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Compose for ComposesWithItsDoors {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        let mut spec = Spec::new("/bin/echo", starting.size);
        let opens = starting.beside.forge_streams();
        if starting.start.forge.is_none() {
            spec.env
                .push(("OPENER".into(), opens.is_some().to_string().into()));
            return Ok(spec);
        }
        let opens = opens.ok_or("a start with a forge route is given an opener")?;
        *self.opener.lock().unwrap() = Some(Arc::downgrade(&opens));
        starting.beside.hold(Box::new(Doors(
            Arc::clone(&self.held_ended),
            Arc::clone(&opens),
        )));
        let mut stream = opens(Door::Plain).map_err(|why| why.to_string())?;
        stream.write_all(b"ping").map_err(|why| why.to_string())?;
        let mut back = [0u8; 4];
        stream
            .read_exact(&mut back)
            .map_err(|why| why.to_string())?;
        spec.env.push((
            "BACK".into(),
            String::from_utf8_lossy(&back).into_owned().into(),
        ));
        starting.beside.confine(&plan())?;
        Ok(spec)
    }
}

fn plan() -> ConfinePlan {
    ConfinePlan {
        listed: Vec::new(),
        never: Vec::new(),
        withdrawn: Vec::new(),
        anything: false,
        tunnel_ports: vec![443],
        plain_ports: Vec::new(),
        any_port: false,
        beside: Beside::Wrapped,
        given: Vec::new(),
        forge: None,
    }
}

struct Hears;

impl Hear for Hears {
    fn open(
        &self,
        _project: &str,
        _path: &Path,
        _hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(None)
    }
}

struct Linked {
    client: Client,
    streams: Acceptor,
    runs: StandIns,
    confines: StandInConfines,
    held_ended: Arc<AtomicBool>,
    opener: OpenerSeen,
    _project: tempfile::TempDir,
}

/// A window's link to a runner's host, holding a project.
async fn linked() -> Linked {
    let held_ended = Arc::new(AtomicBool::new(false));
    let opener = OpenerSeen::default();
    let (runs, confines) = (StandIns::default(), StandInConfines::default());
    let hosting = Hosting::with(
        ComposesWithItsDoors {
            held_ended: Arc::clone(&held_ended),
            opener: Arc::clone(&opener),
        },
        runs.clone(),
        Hears,
        confines.clone(),
    );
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
    tokio::spawn(session::serve(served.unwrap(), hosting, None));
    let (client, streams, _events) = Client::new(client.unwrap());
    let project = tempfile::tempdir().unwrap();
    client
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .expect("held");
    Linked {
        client,
        streams,
        runs,
        confines,
        held_ended,
        opener,
        _project: project,
    }
}

fn start(forge: Option<Forwarded>) -> StartProgram {
    StartProgram {
        program: Some("01J9CHAT000000000000000000".into()),
        run: Some(RUN.into()),
        forge,
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

fn forwarded() -> Forwarded {
    Forwarded {
        sentinel: "purlis-sentinel".into(),
        ca: "-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n".into(),
        hosts: vec!["github.com".into()],
        repos: Vec::new(),
    }
}

fn env_of(spec: &Spec, name: &str) -> Option<String> {
    spec.env
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.to_string_lossy().into_owned())
}

#[tokio::test]
async fn a_forge_stream_a_composition_opens_reaches_the_link_its_start_came_on_under_its_run() {
    let Linked {
        client,
        mut streams,
        runs,
        confines,
        held_ended,
        _project,
        ..
    } = linked().await;

    let window = tokio::spawn(async move {
        let accepted = tokio::time::timeout(PATIENCE, streams.accept())
            .await
            .expect("a stream is opened")
            .unwrap();
        let Ok(Opened::Forge(header, mut stream)) = Viewer::default().accept_any(accepted).await
        else {
            panic!("a forge stream");
        };
        let mut ping = [0u8; 4];
        stream.read_exact(&mut ping).await.unwrap();
        stream.write_all(b"pong").await.unwrap();
        stream.flush().await.unwrap();
        (header.door(), header.run().to_owned(), ping)
    });
    let program = client
        .start_program(start(Some(forwarded())))
        .await
        .expect("started");
    let (door, run, ping) = window.await.unwrap();

    assert_eq!((door, run.as_str(), &ping), (Door::Plain, RUN, b"ping"));
    let (spec, _) = runs.ran().pop().expect("it ran");
    assert_eq!(env_of(&spec, "BACK").as_deref(), Some("pong"));
    assert!(
        !held_ended.load(Ordering::SeqCst),
        "held while its chat runs"
    );

    let confinement = confines.seen()[0].confine.confinement.clone();
    client.close(&program).await.expect("closed");
    let deadline = std::time::Instant::now() + PATIENCE;
    while !(confines.ended(&confinement) && held_ended.load(Ordering::SeqCst)) {
        assert!(
            std::time::Instant::now() < deadline,
            "what it held never ended with its confinement"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_start_with_no_forge_route_is_given_no_opener() {
    let linked = linked().await;
    linked
        .client
        .start_program(start(None))
        .await
        .expect("started");
    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    assert_eq!(env_of(&spec, "OPENER").as_deref(), Some("false"));
}

/// The window's side of one forge stream: answers its `ping` with `pong`.
fn answers_one_forge_stream(mut streams: Acceptor) -> tokio::task::JoinHandle<Acceptor> {
    tokio::spawn(async move {
        let accepted = tokio::time::timeout(PATIENCE, streams.accept())
            .await
            .expect("a stream is opened")
            .unwrap();
        let Ok(Opened::Forge(_, mut stream)) = Viewer::default().accept_any(accepted).await else {
            panic!("a forge stream");
        };
        let mut ping = [0u8; 4];
        stream.read_exact(&mut ping).await.unwrap();
        stream.write_all(b"pong").await.unwrap();
        stream.flush().await.unwrap();
        streams
    })
}

/// **#8288: a Probe's route ends when its program does**, with no close: its confinement ends,
/// what its composition held for it goes, and with it the only opener of its forge streams, so no
/// forge stream can be opened for it after its end. A chat's stays until it is closed.
#[tokio::test]
async fn no_route_outlives_a_probe_whose_program_ended() {
    let Linked {
        client,
        streams,
        runs,
        confines,
        held_ended,
        opener,
        _project,
    } = linked().await;
    let window = answers_one_forge_stream(streams);
    let mut probe = start(Some(forwarded()));
    probe.kind = ProgramKind::Probe;
    probe.probe_clone = Some("purlis".into());

    client.start_program(probe).await.expect("started");
    let _streams = window.await.unwrap();
    let confinement = confines.seen()[0].confine.confinement.clone();
    assert!(
        !held_ended.load(Ordering::SeqCst),
        "held while its probe runs"
    );

    runs.last().ends(Exit::Code(0));

    let deadline = std::time::Instant::now() + PATIENCE;
    while !(confines.ended(&confinement) && held_ended.load(Ordering::SeqCst)) {
        assert!(
            std::time::Instant::now() < deadline,
            "its route outlived its probe"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let opener = opener.lock().unwrap().clone().expect("it was given one");
    assert!(
        opener.upgrade().is_none(),
        "nothing keeps an opener of its forge streams"
    );
}

/// **#8288: a chat whose program ended keeps its route until it is closed**, as before: only a
/// Probe's ends with its program.
#[tokio::test]
async fn a_chat_whose_program_ended_keeps_its_route_until_it_is_closed() {
    let Linked {
        client,
        streams,
        runs,
        confines,
        held_ended,
        _project,
        ..
    } = linked().await;
    let window = answers_one_forge_stream(streams);

    let program = client
        .start_program(start(Some(forwarded())))
        .await
        .expect("started");
    let _streams = window.await.unwrap();
    let confinement = confines.seen()[0].confine.confinement.clone();
    runs.last().ends(Exit::Code(0));
    tokio::time::sleep(Duration::from_millis(200)).await;

    assert!(!confines.ended(&confinement), "its confinement stays");
    assert!(!held_ended.load(Ordering::SeqCst), "its route stays");
    client.close(&program).await.expect("closed");
}
