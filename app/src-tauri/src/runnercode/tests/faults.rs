// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner's link, and what goes wrong with it, on paused time** (#9344, D0 of #9337): the
//! harness every test of a send that meets a fault stands on. The window speaks to its own host,
//! a real relay, which relays to the pool's runner, a real host, over a link this test holds in
//! its hands. Each fault is one call:
//!
//! - [`World::cuts_after`] ends the runner's link once that many more bytes have gone toward
//!   the runner, and [`World::cuts_the_link`] ends it now;
//! - [`World::cuts_the_link`] alone leaves the relay linking again, and [`World::links_again`]
//!   brings up a new link, which the relay carries over to and tells the window `link_back`;
//! - [`World::runner_stops`] ends the link as a runner that stopped would, and
//!   [`World::inspected`] says how it stopped as Docker's `inspect` says it, which the
//!   connector reads ([`purlis_core::dockerpool::stopped`]);
//! - [`World::with_versions`] stands in an older relay (the version the window's link to its
//!   host speaks) or an older peer (the version the relay's link to the runner speaks);
//! - and every test runs on a current-thread runtime whose clock is paused
//!   (`#[tokio::test(start_paused = true)]`), so a wait is moved past with
//!   [`tokio::time::advance`], never slept.
//!
//! Each test here pins what happens today; the phases after it (P2, P3) turn them over.

use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use purlis_host::Hosting;
use purlis_host::standin::StandIns;
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::hostlink::{Down, Linked, Links};
use purlis_session_protocol::link::{self, Acceptor, Link, ProvenDevice};
use purlis_session_protocol::session::{
    self, CallError, Client, CodeHeld, CodeRef, Events, Pushed, Refusal, Since, Told,
};
use purlis_session_protocol::version::{Speaks, Version};
use purlis_session_protocol::view::{Opened, Viewer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};

/// The project the window holds on the runner, by its id.
const PROJECT: &str = "01J9PRJCT00000000000000000";
/// The repository of it each send here goes to.
const REPO: &str = "workspaces/app/web";
/// The workspace whose clones the runner is asked for.
const WORKSPACE: &str = "app";
/// The one clone the runner holds there, and where it came from.
const CLONE: &str = "web";
const ORIGIN: &str = "https://forge.example.invalid/acme/web.git";

/// The longest a take is held, in the machine's own time ([`Takes::wait_while_held`]).
const HOLDS_AT_MOST: Duration = Duration::from_secs(10);

/// How long a test waits for what the world does at once: on paused time, a bound that is
/// reached only where nothing is left to happen.
const PATIENCE: Duration = Duration::from_secs(60);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().expect("credentials"));

/// The branch each send here names.
fn fix() -> CodeRef {
    CodeRef {
        name: "refs/heads/fix".into(),
        oid: "1".repeat(40),
    }
}

/// **How the runner's container stands, as its connector reads it** (`docker inspect`'s
/// `State`): what P2 asks at a link's end, before any wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stands {
    /// Running.
    Running,
    /// Stopped by the kernel for going past its memory limit: exit 137, `OOMKilled`.
    OutOfMemory,
    /// Its program ended on its own, with this exit code.
    Exited(i64),
}

/// **What the runner's host was handed and how far a take has gone**: the bytes of each bundle
/// it took, whether a take is under way, and a gate a test holds a take at.
#[derive(Clone, Default)]
struct Takes {
    bundles: Arc<Mutex<Vec<u64>>>,
    /// Told each time a take begins, its bundle wholly read.
    began: Arc<Notify>,
    /// While `true`, a take that begins waits here until it is let go.
    held: Arc<(Mutex<bool>, Condvar)>,
    /// How many takes have begun.
    begun: Arc<AtomicUsize>,
}

impl Takes {
    fn hold(&self) {
        *self.held.0.lock().unwrap() = true;
    }

    fn let_go(&self) {
        *self.held.0.lock().unwrap() = false;
        self.held.1.notify_all();
    }

    /// Waits while the take is held, for at most [`HOLDS_AT_MOST`] of the machine's own time: a
    /// held take is on a blocking thread, which keeps paused time from running on, so a fault
    /// that never comes would otherwise leave its test waiting for ever. Past that the take goes
    /// on, and the test fails on its answer.
    fn wait_while_held(&self) {
        let held = self.held.0.lock().unwrap();
        let _ = self
            .held
            .1
            .wait_timeout_while(held, HOLDS_AT_MOST, |held| *held)
            .unwrap();
    }
}

/// The runner's code mover: it counts each bundle and answers the refs it was named, holds a
/// take where the test holds it, and holds one clone with its origin. What real git does with a
/// bundle is the other tests' of this module (`super::World`).
struct Mover {
    takes: Takes,
}

impl purlis_host::Code for Mover {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        let bytes = bundle
            .and_then(|bundle| std::fs::metadata(bundle).ok())
            .map_or(0, |meta| meta.len());
        self.takes.bundles.lock().unwrap().push(bytes);
        self.takes.begun.fetch_add(1, Ordering::SeqCst);
        self.takes.began.notify_one();
        self.takes.wait_while_held();
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        purlis_host::MovesNoCode.give(project, repo, have, into)
    }

    fn heads_held(&self, _project: &Path, _repo: &str) -> Result<Vec<CodeRef>, Refusal> {
        Ok(Vec::new())
    }

    fn clones_of(&self, _project: &Path, _workspace: &str) -> Result<Vec<String>, Refusal> {
        Ok(vec![CLONE.to_owned()])
    }

    fn origins_of(
        &self,
        _project: &Path,
        _workspace: &str,
        repos: &[String],
    ) -> std::collections::BTreeMap<String, String> {
        repos
            .iter()
            .map(|repo| (repo.clone(), ORIGIN.to_owned()))
            .collect()
    }
}

/// **The versions each link of the world speaks**: the window's link to its own host, the
/// relay (an older relay is one whose link to the window answers an older version), and the
/// relay's link to the runner (an older peer, as the runner sees it).
#[derive(Debug, Clone, Copy)]
pub(super) struct Versions {
    pub(super) relay: Version,
    pub(super) peer: Version,
}

impl Default for Versions {
    fn default() -> Self {
        Versions {
            relay: session::VERSION,
            peer: session::VERSION,
        }
    }
}

/// One link of the relay's to the runner, as this test holds it: how many more bytes may go
/// toward the runner before it is cut, and what cuts it now.
struct Line {
    left: Arc<AtomicU64>,
    cut: Arc<Notify>,
}

/// **The window, its relay and the pool's runner, on paused time, with the runner's link in the
/// test's hands** (#9344).
pub(super) struct World {
    /// The window's client on its own host, which relays to the runner.
    pub(super) client: Client,
    /// The streams the runner opens toward the window, one send's at a time.
    streams: tokio::sync::Mutex<Acceptor>,
    events: Events,
    /// Where the relay is told of each link to the runner, by hand.
    told: mpsc::Sender<Linked>,
    /// The link to the runner that is up, or was last.
    line: Mutex<Line>,
    runner: Hosting,
    takes: Takes,
    stands: Mutex<Stands>,
    versions: Versions,
    next_transfer: AtomicU64,
    _home: tempfile::TempDir,
}

impl Drop for World {
    fn drop(&mut self) {
        // A take held when the test ends finishes, so the runtime's end does not wait on it.
        self.takes.let_go();
    }
}

impl World {
    /// The window holding [`PROJECT`] on a runner, every link of this build's version.
    pub(super) async fn new() -> World {
        World::with_versions(Versions::default()).await
    }

    /// [`World::new`], its links speaking `versions`.
    pub(super) async fn with_versions(versions: Versions) -> World {
        let home = tempfile::tempdir().unwrap();
        let projects = home.path().canonicalize().unwrap().join("projects");
        std::fs::create_dir_all(&projects).unwrap();
        let takes = Takes::default();
        let runner = Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        )
        .keeping_projects_in(projects)
        .moving_code_with(Mover {
            takes: takes.clone(),
        });
        let (told, links) = mpsc::channel(4);
        let links = Mutex::new(Some(Links::told_by(links)));
        // The relay keeps one client link's links to the runner: the window's.
        let relay = purlis_host::Relay::kept(Arc::new(move || {
            links
                .lock()
                .unwrap()
                .take()
                .expect("one client link, the window's")
        }));
        let line = World::a_line_to(&runner, versions.peer, &told).await;
        let (client, streams, events) = Client::new(window_on(relay, versions.relay).await);
        let world = World {
            client,
            streams: tokio::sync::Mutex::new(streams),
            events,
            told,
            line: Mutex::new(line),
            runner,
            takes,
            stands: Mutex::new(Stands::Running),
            versions,
            next_transfer: AtomicU64::new(1),
            _home: home,
        };
        world
            .client
            .subscribe(Since::new())
            .await
            .expect("the window subscribes");
        world
            .client
            .hold_project(PROJECT, "")
            .await
            .expect("the runner holds the project");
        world
    }

    /// A new link from the relay to `runner`, speaking `peer`, through a line this test holds,
    /// told to the relay as up.
    async fn a_line_to(runner: &Hosting, peer: Version, told: &mpsc::Sender<Linked>) -> Line {
        let (relays, relays_far) = tokio::io::duplex(1 << 20);
        let (runners_far, runners) = tokio::io::duplex(1 << 20);
        let left = Arc::new(AtomicU64::new(u64::MAX));
        let cut = Arc::new(Notify::new());
        tokio::spawn(a_line(
            relays_far,
            runners_far,
            Arc::clone(&left),
            Arc::clone(&cut),
        ));
        let runner = runner.clone();
        let (link, served) = tokio::join!(
            link::connect_as_a_device(relays, Speaks::new([peer])),
            link::serve_as_a_device(runners, session::speaks(), ProvenDevice::stand_in())
        );
        tokio::spawn(session::serve(
            served.expect("the runner admits the relay"),
            runner,
            None,
        ));
        told.send(Linked::Up(Box::new(
            link.expect("the relay links to the runner"),
        )))
        .await
        .expect("the relay hears of its link");
        Line { left, cut }
    }

    /// **The runner's link ends once `bytes` more have gone toward the runner**: what the link
    /// carries, its framing and every command with the bundles.
    pub(super) fn cuts_after(&self, bytes: u64) {
        self.line
            .lock()
            .unwrap()
            .left
            .store(bytes, Ordering::SeqCst);
    }

    /// **The runner's link ends now**, and the relay is left linking again until
    /// [`World::links_again`].
    pub(super) fn cuts_the_link(&self) {
        self.line.lock().unwrap().cut.notify_one();
    }

    /// **The relay is told why it is linking again**, as a kept link tells it of a try that
    /// failed: the window hears it in `link_down`.
    pub(super) async fn still_linking_because(&self, why: &str) {
        self.told
            .send(Linked::Down(Down::because(why)))
            .await
            .expect("the relay hears it");
    }

    /// **A new link to the runner comes up**: the relay carries the window's link over to it,
    /// and tells the window `link_back`.
    pub(super) async fn links_again(&self) {
        let line = World::a_line_to(&self.runner, self.versions.peer, &self.told).await;
        *self.line.lock().unwrap() = line;
    }

    /// **The runner's container stops as `stands` says, which ends its link**: its connector
    /// reads it in [`World::inspected`].
    pub(super) fn runner_stops(&self, stands: Stands) {
        *self.stands.lock().unwrap() = stands;
        self.cuts_the_link();
    }

    /// **What `docker inspect` says of the runner's container**: the shape the Docker
    /// connector reads ([`purlis_core::dockerpool::stopped`]).
    pub(super) fn inspected(&self) -> serde_json::Value {
        let state = match *self.stands.lock().unwrap() {
            Stands::Running => serde_json::json!({"Running": true, "OOMKilled": false,
                "ExitCode": 0, "Error": ""}),
            Stands::OutOfMemory => serde_json::json!({"Running": false, "OOMKilled": true,
                "ExitCode": 137, "Error": ""}),
            Stands::Exited(code) => serde_json::json!({"Running": false, "OOMKilled": false,
                "ExitCode": code, "Error": ""}),
        };
        serde_json::json!([{ "State": state }])
    }

    /// **The runner holds the next take it begins** until the world ends.
    pub(super) fn holds_the_take(&self) {
        self.takes.hold();
    }

    /// Once the runner has begun a take, its bundle wholly read: what a link that ends "under
    /// `take_code`" ends under.
    pub(super) async fn taking(&self) {
        if self.takes.begun.load(Ordering::SeqCst) > 0 {
            return;
        }
        tokio::time::timeout(PATIENCE, self.takes.began.notified())
            .await
            .expect("the runner began a take");
    }

    /// The bytes of each bundle the runner took.
    pub(super) fn bundles_taken(&self) -> Vec<u64> {
        self.takes.bundles.lock().unwrap().clone()
    }

    /// **A `take_code` of `bytes` as the window sends it**: named with its length, its bundle
    /// written on the code stream the runner opens. The write's own end is not waited for.
    pub(super) async fn sends(&self, bytes: usize) -> Result<Vec<CodeRef>, CallError> {
        let transfer = self.next_transfer.fetch_add(1, Ordering::SeqCst);
        let held = CodeHeld {
            most_bytes: 1 << 30,
            within_secs: 3600,
            bytes: Some(bytes as u64),
        };
        let asked =
            self.client
                .take_code_held(PROJECT, REPO, transfer, vec![fix()], None, Some(held));
        let streams = &self.streams;
        let writing = async move {
            let Some(mut stream) = code_stream(&mut *streams.lock().await, transfer).await else {
                return;
            };
            let bundle = vec![b'b'; bytes];
            let _ = stream.write_all(&bundle).await;
            let _ = stream.shutdown().await;
            // Held until the answer, as the window holds it.
            let mut rest = Vec::new();
            let _ = stream.read_to_end(&mut rest).await;
        };
        tokio::pin!(asked, writing);
        tokio::time::timeout(PATIENCE, async {
            tokio::select! {
                answered = &mut asked => answered,
                () = &mut writing => asked.await,
            }
        })
        .await
        .expect("the send was answered")
    }

    /// The heads the runner holds of [`REPO`], through the relay.
    pub(super) async fn heads_held(&self) -> Result<Vec<CodeRef>, CallError> {
        tokio::time::timeout(PATIENCE, self.client.heads_held(PROJECT, REPO))
            .await
            .expect("answered")
    }

    /// The clones the runner holds in [`WORKSPACE`] and where each came from, through the relay.
    pub(super) async fn clones(
        &self,
    ) -> Result<(Vec<String>, std::collections::BTreeMap<String, String>), CallError> {
        tokio::time::timeout(PATIENCE, self.client.clones_of(PROJECT, WORKSPACE))
            .await
            .expect("answered")
    }

    /// The next of the relay's own words to the window about its link: `link_down` or
    /// `link_back`. Every other push is passed over.
    pub(super) async fn hears(&mut self) -> Pushed {
        tokio::time::timeout(PATIENCE, async {
            loop {
                match self.events.recv().await.expect("the window's link is up") {
                    Told::Pushed(pushed @ (Pushed::LinkDown { .. } | Pushed::LinkBack {})) => {
                        return pushed;
                    }
                    Told::Pushed(_) | Told::FellBehind { .. } => {}
                }
            }
        })
        .await
        .expect("the relay told the window of its link")
    }
}

/// The window's `local-ui` link to `relay`, the relay answering as `relay_speaks`.
async fn window_on(relay: purlis_host::Relay, relay_speaks: Version) -> Link {
    let (windows, hosts) = tokio::io::duplex(1 << 20);
    let (client, served) = tokio::join!(
        link::connect(
            windows,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(hosts, Speaks::new([relay_speaks]), &HELD)
    );
    tokio::spawn(session::serve(
        served.expect("the relay admits the window"),
        relay,
        None,
    ));
    client.expect("the window links to its host")
}

/// **The line between the relay and the runner**: every byte both ways, until `left` bytes have
/// gone toward the runner or `cut` is told. Then both ends are let go of, which each reads as
/// its link's end.
async fn a_line(
    relays: tokio::io::DuplexStream,
    runners: tokio::io::DuplexStream,
    left: Arc<AtomicU64>,
    cut: Arc<Notify>,
) {
    let (mut from_relay, mut to_relay) = tokio::io::split(relays);
    let (mut from_runner, mut to_runner) = tokio::io::split(runners);
    let toward_runner = async {
        let mut chunk = vec![0u8; 8 * 1024];
        loop {
            let read = match from_relay.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(read) => read as u64,
            };
            let may = left.load(Ordering::SeqCst).min(read);
            if to_runner.write_all(&chunk[..may as usize]).await.is_err() {
                return;
            }
            if left.fetch_sub(may, Ordering::SeqCst) == may || may < read {
                return;
            }
        }
    };
    let toward_relay = tokio::io::copy(&mut from_runner, &mut to_relay);
    tokio::select! {
        () = toward_runner => {}
        _ = toward_relay => {}
        () = cut.notified() => {}
    }
}

/// The window's side of one transfer: the code stream the runner opens for `transfer`, or none
/// where the link ended first.
async fn code_stream(streams: &mut Acceptor, transfer: u64) -> Option<link::Stream> {
    let stream = streams.accept().await.ok()?;
    match Viewer::default().accept_any(stream).await.ok()? {
        Opened::Code(header, stream) if header.transfer == transfer => Some(stream),
        _ => None,
    }
}

/// The refusal a call met, where it was one.
fn refusal(answered: Result<impl std::fmt::Debug, CallError>) -> Refusal {
    match answered {
        Err(why) => why
            .refusal()
            .cloned()
            .unwrap_or_else(|| panic!("no refusal: {why}")),
        Ok(answer) => panic!("answered, not refused: {answer:?}"),
    }
}

/// **2026-12-09's failure, as it is today** (D9.4 of #9337): the relay's link to the runner
/// ends while the runner takes the code, and the relay says the command was not answered. P2's
/// pull request turns this over.
#[tokio::test(start_paused = true)]
async fn today_a_link_ended_under_take_code_says_not_answered() {
    let world = World::new().await;
    world.holds_the_take();

    let sent = {
        let sending = world.sends(64 * 1024);
        tokio::pin!(sending);
        tokio::select! {
            sent = &mut sending => panic!("answered while the runner held its take: {sent:?}"),
            () = world.taking() => {}
        }
        world.cuts_the_link();
        sending.await
    };

    let refused = refusal(sent);
    assert_eq!(refused.code, session::NOT_ANSWERED, "{refused:?}");
    assert!(refused.why.contains("did not answer"), "{refused:?}");
    assert_eq!(world.bundles_taken(), [64 * 1024], "the runner had it all");
}

/// **A link cut part way through a send** (#9344): the relay's link to the runner ends once
/// 16 KiB of a 256 KiB send have gone. Today the relay says it was not answered, the runner
/// takes nothing, and the window hears the link is down.
#[tokio::test(start_paused = true)]
async fn a_link_cut_part_way_through_a_send_takes_nothing_and_says_not_answered() {
    let mut world = World::new().await;
    world.cuts_after(16 * 1024);

    let refused = refusal(world.sends(256 * 1024).await);

    assert_eq!(refused.code, session::NOT_ANSWERED, "{refused:?}");
    assert!(
        world.bundles_taken().is_empty(),
        "{:?}",
        world.bundles_taken()
    );
    assert!(
        matches!(world.hears().await, Pushed::LinkDown { .. }),
        "the window is told the link is down"
    );
}

/// **The relay held linking again, an hour of paused time, then `link_back`** (#9344): while
/// no link is up a command is refused as one nothing was started for, in the relay's words;
/// once a new link is up the window hears `link_back` and the runner answers again.
#[tokio::test(start_paused = true)]
async fn a_relay_linking_again_refuses_until_link_back_and_then_answers() {
    let mut world = World::new().await;
    world.cuts_the_link();
    assert!(matches!(world.hears().await, Pushed::LinkDown { .. }));
    world
        .still_linking_because("the runner's machine did not answer")
        .await;
    let Pushed::LinkDown { why, .. } = world.hears().await else {
        panic!("the window is told why it is still down");
    };
    assert_eq!(why, "the runner's machine did not answer");

    tokio::time::advance(Duration::from_secs(3600)).await;
    let refused = refusal(world.heads_held().await);
    assert_eq!(refused.code, session::NOT_STARTED, "{refused:?}");
    assert!(refused.why.contains("Runner not linked"), "{refused:?}");

    world.links_again().await;
    assert!(matches!(world.hears().await, Pushed::LinkBack {}));
    assert_eq!(world.heads_held().await.expect("answered"), Vec::new());
}

/// **A runner that stopped, as its connector reads it** (#9344): the runner ran out of memory
/// while it took the code, which ended its link. Docker's `inspect` says so; today nothing asks
/// it, and the send says only that the relay was not answered.
#[tokio::test(start_paused = true)]
async fn today_a_runner_out_of_memory_under_a_take_says_only_not_answered() {
    let world = World::new().await;
    world.holds_the_take();

    let sent = {
        let sending = world.sends(64 * 1024);
        tokio::pin!(sending);
        tokio::select! {
            sent = &mut sending => panic!("answered while the runner held its take: {sent:?}"),
            () = world.taking() => {}
        }
        world.runner_stops(Stands::OutOfMemory);
        sending.await
    };

    let stopped = purlis_core::dockerpool::stopped(&world.inspected()).expect("stopped");
    assert!(stopped.oom_killed, "{stopped:?}");
    assert_eq!(stopped.exit_code, Some(137));
    let refused = refusal(sent);
    assert_eq!(refused.code, session::NOT_ANSWERED, "{refused:?}");
    assert!(!refused.why.contains("memory"), "{refused:?}");
}

/// **A runner still running reads as running to its connector** (#9344).
#[tokio::test(start_paused = true)]
async fn a_runner_still_running_is_not_stopped_to_its_connector() {
    let world = World::new().await;

    assert_eq!(purlis_core::dockerpool::stopped(&world.inspected()), None);
    world.runner_stops(Stands::Exited(143));
    let stopped = purlis_core::dockerpool::stopped(&world.inspected()).expect("stopped");
    assert_eq!((stopped.oom_killed, stopped.exit_code), (false, Some(143)));
}

/// **An older peer** (#9344): the runner answers the relay's link as the version it speaks,
/// here one before 1.54, so it says no clone's origin to it.
#[tokio::test(start_paused = true)]
async fn a_runner_answers_an_older_peer_as_that_version() {
    let older = World::with_versions(Versions {
        peer: Version {
            major: 1,
            minor: 53,
        },
        ..Versions::default()
    })
    .await;
    let current = World::new().await;

    let (repos, origins) = older.clones().await.expect("answered");
    assert_eq!(repos, [CLONE]);
    assert!(origins.is_empty(), "{origins:?}");
    let (_, origins) = current.clones().await.expect("answered");
    assert_eq!(origins.get(CLONE).map(String::as_str), Some(ORIGIN));
}

/// **An older relay** (#9344): the window's link to its own host speaks the relay's version,
/// here 1.100, before a relay said `not_answered` (1.101), which the window reads the relay's
/// refusals by.
#[tokio::test(start_paused = true)]
async fn a_window_through_an_older_relay_speaks_that_relays_version() {
    let older = Version {
        major: 1,
        minor: 100,
    };
    let world = World::with_versions(Versions {
        relay: older,
        ..Versions::default()
    })
    .await;

    assert_eq!(world.client.version(), older);
    assert_eq!(world.heads_held().await.expect("answered"), Vec::new());
}
