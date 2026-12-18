// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat a runner composes for a start that carries a forge route opens forge streams to the
//! window that started it** (1.107, #8734, ADR 0128 D9 as amended 2026-12-03): what composes it
//! is given an opener, whose every stream reaches, under the chat's run, the link its start came
//! on, or the link that window's host made after it (#9702), and what it
//! holds for the chat (its doors) ends with the chat's confinement. A start with no forge route
//! is given no opener. A Probe's doors (1.108, #8288) end when its program does, with no close,
//! before the window is told it ended: no route outlives the probe. The binary's composition is a
//! stand-in here; the core's doors are tested in `purlis_core::forge::forwarding`.

#![cfg(unix)]

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use purlis_host::standin::{StandInConfines, StandIns};
use purlis_host::{Channel, Compose, HandOn, Hear, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::forge::{Door, Forwarded, Opens};
use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};
use purlis_session_protocol::link::{self, Acceptor};
use purlis_session_protocol::session::{
    self, Beside, Client, Command, ConfinePlan, Events, Exit, ProgramKind, Pushed, StartProgram,
    Told,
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
    calls_back: CallsBack,
    ends_slowly: Arc<AtomicBool>,
}

/// The host a composition's doors call back into as they end, where a test names one.
type CallsBack = Arc<OnceLock<Hosting>>;

/// What a composition holds for its chat, its opener with it: told when it ends. Where a test
/// named a host, it calls back into it first, as a confinement's proxy tells the host what it
/// reached as it ends; where a test asked, it takes a while to end, as a proxy waits on its
/// listeners.
struct Doors(
    Arc<AtomicBool>,
    #[allow(dead_code)] Opens,
    CallsBack,
    Arc<AtomicBool>,
);

/// How long doors asked to end slowly take.
const ENDING_SLOWLY: Duration = Duration::from_millis(300);

impl Drop for Doors {
    fn drop(&mut self) {
        if let Some(host) = self.2.get() {
            host.a_window_linked_from(std::process::id());
        }
        if self.3.load(Ordering::SeqCst) {
            std::thread::sleep(ENDING_SLOWLY);
        }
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
            Arc::clone(&self.calls_back),
            Arc::clone(&self.ends_slowly),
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
    events: Events,
    hosting: Hosting,
    runs: StandIns,
    confines: StandInConfines,
    held_ended: Arc<AtomicBool>,
    opener: OpenerSeen,
    calls_back: CallsBack,
    ends_slowly: Arc<AtomicBool>,
    _project: tempfile::TempDir,
}

/// A window's link to a runner's host, holding a project.
async fn linked() -> Linked {
    let held_ended = Arc::new(AtomicBool::new(false));
    let opener = OpenerSeen::default();
    let calls_back = CallsBack::default();
    let ends_slowly = Arc::new(AtomicBool::new(false));
    let (runs, confines) = (StandIns::default(), StandInConfines::default());
    let hosting = Hosting::with(
        ComposesWithItsDoors {
            held_ended: Arc::clone(&held_ended),
            opener: Arc::clone(&opener),
            calls_back: Arc::clone(&calls_back),
            ends_slowly: Arc::clone(&ends_slowly),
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
    tokio::spawn(session::serve(served.unwrap(), hosting.clone(), None));
    let (client, streams, events) = Client::new(client.unwrap());
    let project = tempfile::tempdir().unwrap();
    client
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .expect("held");
    Linked {
        client,
        streams,
        events,
        hosting,
        runs,
        confines,
        held_ended,
        opener,
        calls_back,
        ends_slowly,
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

/// A Probe of [`RUN`] with the forge route, pushing from `purlis`.
fn a_probe() -> StartProgram {
    let mut probe = start(Some(forwarded()));
    probe.kind = ProgramKind::Probe;
    probe.probe_clone = Some("purlis".into());
    probe
}

/// What the window is told of the end of `program`, waiting at most [`PATIENCE`].
async fn its_end_told(events: &mut Events, program: &str) -> Exit {
    tokio::time::timeout(PATIENCE, async {
        loop {
            if let Some(Told::Pushed(Pushed::Ended {
                program: ended,
                exit,
                ..
            })) = events.recv().await
                && ended == program
            {
                return exit;
            }
        }
    })
    .await
    .expect("the window is told its end")
}

/// **#8288: a Probe's route ends when its program does, before the window is told it ended**,
/// with no close: by the time its end is told, its confinement has ended, what its composition
/// held for it is gone, and with it the only opener of its forge streams, so no forge stream can
/// be opened for it after its end. Its doors take a while to end, so an end told before they
/// went would be seen. A chat's stays until it is closed.
#[tokio::test]
async fn no_route_outlives_a_probe_whose_program_ended() {
    let Linked {
        client,
        streams,
        mut events,
        runs,
        confines,
        held_ended,
        opener,
        ends_slowly,
        _project,
        ..
    } = linked().await;
    ends_slowly.store(true, Ordering::SeqCst);
    client.subscribe(Default::default()).await.unwrap();
    let window = answers_one_forge_stream(streams);

    let program = client.start_program(a_probe()).await.expect("started");
    let _streams = window.await.unwrap();
    let confinement = confines.seen()[0].confine.confinement.clone();
    assert!(
        !held_ended.load(Ordering::SeqCst),
        "held while its probe runs"
    );

    let probe = runs.last();
    std::thread::spawn(move || probe.ends(Exit::Code(0)));
    assert_eq!(its_end_told(&mut events, &program).await, Exit::Code(0));

    assert!(
        confines.ended(&confinement),
        "its confinement ended before its end was told"
    );
    assert!(
        held_ended.load(Ordering::SeqCst),
        "its doors went before its end was told"
    );
    let opener = opener.lock().unwrap().clone().expect("it was given one");
    assert!(
        opener.upgrade().is_none(),
        "nothing keeps an opener of its forge streams once its end is told"
    );
}

/// **#8288: a Probe whose confinement tells the host as it ends is still told ended**, and the
/// host answers on: its confinement ends with nothing of the host's held, as a real one's proxy
/// tells the host what it reached as it ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_probe_whose_confinement_tells_the_host_as_it_ends_is_told_ended_and_the_host_answers_on()
{
    let Linked {
        client,
        streams,
        mut events,
        hosting,
        runs,
        held_ended,
        calls_back,
        _project,
        ..
    } = linked().await;
    calls_back.set(hosting).ok().expect("named once");
    client.subscribe(Default::default()).await.unwrap();
    let window = answers_one_forge_stream(streams);

    let program = client.start_program(a_probe()).await.expect("started");
    let _streams = window.await.unwrap();
    // Its end is told on the thread it ends on: one of its own, which a host that hangs there
    // holds and nothing else.
    let probe = runs.last();
    std::thread::spawn(move || probe.ends(Exit::Code(0)));

    assert_eq!(its_end_told(&mut events, &program).await, Exit::Code(0));
    assert!(held_ended.load(Ordering::SeqCst), "its doors went");
    let next = StartProgram {
        program: Some("01J9CHAT000000000000000001".into()),
        ..start(None)
    };
    tokio::time::timeout(PATIENCE, client.start_program(next))
        .await
        .expect("the host answers on")
        .expect("started");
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

/// The desktop's relay's names for two windows it relays to the runner.
const WINDOW: &str = "01JA0WNDW0000000000000000";
const ANOTHER_WINDOW: &str = "01JA0WNDW0000000000000001";

/// A link between hosts to the runner, as its desktop's relay makes one for `window`: held, and
/// named to it with `take_back`.
async fn relayed_link(
    runner: &Hosting,
    project: &Path,
    window: &str,
) -> (Client, Acceptor, Events) {
    let identity = |device: &str| Identity {
        device: device.into(),
        key: LinkKey::generate().unwrap(),
    };
    let (desktop, ours) = (
        identity("01JA0DESKT0P00000000000000"),
        identity("01JB0RUNNER0000000000000000"),
    );
    let pinned = |identity: &Identity| Pinned {
        device: identity.device.clone(),
        key: identity.key.public(),
    };
    let (peer, runner_pinned) = (pinned(&desktop), pinned(&ours));
    let (a_end, b_end) = duplex(256 * 1024);
    let serving = runner.clone();
    tokio::spawn(async move {
        let answered = hostlink::answer(
            b_end,
            Handshake::THIS_BUILD,
            &ours,
            &peer,
            Liveness::default(),
        )
        .await
        .unwrap();
        session::serve(answered.link, serving, None).await
    });
    let linked = hostlink::connect(
        a_end,
        Handshake::THIS_BUILD,
        &desktop,
        &runner_pinned,
        Liveness::default(),
    )
    .await
    .unwrap();
    let (client, streams, events) = Client::new(linked);
    client
        .hold_project(PROJECT, project.to_str().unwrap())
        .await
        .expect("held");
    client
        .call(Command::TakeBack {
            window: window.into(),
        })
        .await
        .expect("named");
    (client, streams, events)
}

/// Sends `ping` on a new plain forge stream of the chat and reads what comes back, off the
/// runtime, as the chat's door does.
async fn what_a_forge_call_hears(opener: &OpenerSeen) -> String {
    let opens = opener
        .lock()
        .unwrap()
        .as_ref()
        .and_then(Weak::upgrade)
        .expect("the chat's doors keep its opener");
    tokio::task::spawn_blocking(move || {
        let mut stream = opens(Door::Plain).expect("opened");
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        stream.write_all(b"ping").unwrap();
        let mut back = [0u8; 4];
        stream.read_exact(&mut back).expect("answered");
        String::from_utf8_lossy(&back).into_owned()
    })
    .await
    .unwrap()
}

/// **#9702: a runner chat's forge call reaches its window over the link that window has now.**
/// A link between hosts is renewed ahead of its limit and made again when it drops; the chat
/// outlives both, so its forge streams must not be bound to the link its start came on. Another
/// window's link is never handed one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_chats_forge_call_reaches_its_window_on_the_link_made_after_its_start() {
    let opener = OpenerSeen::default();
    let runs = StandIns::default();
    let runner = Hosting::with(
        ComposesWithItsDoors {
            held_ended: Arc::default(),
            opener: Arc::clone(&opener),
            calls_back: CallsBack::default(),
            ends_slowly: Arc::default(),
        },
        runs.clone(),
        Hears,
        StandInConfines::default(),
    );
    let project = tempfile::tempdir().unwrap();

    let (first, streams, first_events) = relayed_link(&runner, project.path(), WINDOW).await;
    let window = answers_one_forge_stream(streams);
    first
        .start_program(start(Some(forwarded())))
        .await
        .expect("started");
    let streams = window.await.unwrap();

    // The relay renews the window's link, and the one the start came on ends. Another window's
    // link is made after it, the newest the runner serves.
    let (_next, next_streams, _next_events) = relayed_link(&runner, project.path(), WINDOW).await;
    let (_other, mut other_streams, _other_events) =
        relayed_link(&runner, project.path(), ANOTHER_WINDOW).await;
    drop((first, first_events, streams));
    // The runner sees the link end as its bytes stop: nothing tells the test when.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let window = answers_one_forge_stream(next_streams);
    assert_eq!(what_a_forge_call_hears(&opener).await, "pong");
    window.await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(100), other_streams.accept())
            .await
            .is_err(),
        "no other window is handed the chat's forge call"
    );
}
