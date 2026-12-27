// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner's link, and what goes wrong with it, on paused time** (#9344, D0 of #9337): what
//! [`super::World`] holds between its relay and the pool's runner, so every test of a send that
//! meets a fault goes through the window's own send, real git at both ends. Each fault is one
//! call:
//!
//! - [`Faults::cuts_after`] ends the link that carries the runner that many more bytes;
//! - [`Faults::cuts_the_link`] ends every link now and leaves the runner down, so the relay links
//!   again and a link it makes for a window that comes after is down too, until
//!   [`Faults::links_again`] brings up a new link, which the relay carries over to and tells the
//!   window `link_back`; [`Faults::still_linking_because`] tells the relay why meanwhile;
//! - [`Faults::stops`] ends every link now as one that stopped: the runner gone, its machine's
//!   host key changed, or its machine refusing, as a kept link tells the relay (#9345);
//! - [`Faults::runner_stops`] ends the link as a runner that stopped would, and the window's
//!   send asks the connector ([`Faults::connector`]) how it stands, as Docker's `inspect` says
//!   it ([`purlis_core::dockerpool::stopped`]);
//! - [`Versions`] stands in an older relay (the version the window's link to its host speaks,
//!   and how that relay said a dropped link) or an older peer (the version the relay's link to
//!   the runner speaks);
//! - and a test on paused time builds its world with [`super::World::on_paused_time`], so a wait
//!   is moved past with [`tokio::time::advance`], never slept.
//!
//! The relay keeps a set of links to the runner for every window linked through it, so a world
//! holds more than one window ([`super::World::another_window`]); each fault is every link's.
//!
//! A cut at a byte of the bundle itself, apart from the link's framing, is E3c's (#9337): it
//! resumes from one.
//!
//! Each test here pins what happens today; the phases after it (P2, P3) turn them over.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_core::codelink::kept::Store;
use purlis_host::{Hosting, Relay};
use purlis_session_protocol::hostlink::{Down, Linked, Links};
use purlis_session_protocol::link::{self, ProvenDevice};
use purlis_session_protocol::session::{
    self, Answer, Command, Peer, Pushed, Refusal, RefusalReason, Since,
};
use purlis_session_protocol::version::{Speaks, Version};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};

use super::World;
use crate::hostedsessions::{HostedSessions, RunnerStands};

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

/// The version from which a relay says a command it handed on and had no answer to is
/// `not_answered`, where it said `not_started` before (1.101, #3833).
const SAYS_NOT_ANSWERED: Version = Version {
    major: 1,
    minor: 101,
};

/// No cut: what [`Faults::cuts_after`] holds until a test sets one.
const NO_CUT: u64 = u64::MAX;

/// **Whether the runner's links are down**, and the last reason the relay was told why.
#[derive(Default)]
struct Downed {
    is: bool,
    because: Option<String>,
    /// How they stopped, where they did ([`Faults::stops`]): what a link made meanwhile is told.
    stopped: Option<Down>,
}

/// One window's links to the runner, as the relay keeps them: where it is told of each, and what
/// cuts the one that is up.
struct Kept {
    told: mpsc::Sender<Linked>,
    cut: Arc<Notify>,
}

/// **The runner's links, in the test's hands**: every link the world's relay keeps to the pool's
/// runner, and how the runner stands.
pub(super) struct Faults {
    runner: Hosting,
    peer: Version,
    /// How many more bytes may go toward the runner, over any of its links, before the link
    /// carrying them is cut: [`NO_CUT`] where none is set.
    left: Arc<AtomicU64>,
    kept: Mutex<Vec<Kept>>,
    /// Down since [`Faults::cuts_the_link`] until [`Faults::links_again`]: a link the relay makes
    /// meanwhile is told down, in the last reason told ([`Faults::still_linking_because`]).
    down: Mutex<Downed>,
    stands: Mutex<Stands>,
    /// How many times the window asked the connector how the runner stands.
    asked: AtomicUsize,
    /// Where a link the window opens keeps the bundles of its sends (#10411): nowhere, unless a
    /// test says.
    keeps_code: Mutex<Option<Store>>,
    /// Every byte that went toward the runner, over all of its links.
    went: Arc<AtomicU64>,
}

impl Faults {
    pub(super) fn new(runner: Hosting, peer: Version) -> Arc<Faults> {
        Arc::new(Faults {
            runner,
            peer,
            left: Arc::new(AtomicU64::new(NO_CUT)),
            kept: Mutex::new(Vec::new()),
            down: Mutex::new(Downed::default()),
            stands: Mutex::new(Stands::Running),
            asked: AtomicUsize::new(0),
            keeps_code: Mutex::new(None),
            went: Arc::default(),
        })
    }

    /// **The relay to the runner, as the window's host is one**: it keeps links of its own to
    /// the runner for each client link, a window's own and each of its projects', as many as
    /// come, told up by this test.
    pub(super) fn relay(self: &Arc<Self>, relay: Version) -> Answering {
        let faults = Arc::clone(self);
        Answering {
            relay: Relay::kept(Arc::new(move || {
                let (told, links) = mpsc::channel(4);
                let at = {
                    let mut kept = faults.kept.lock().unwrap();
                    kept.push(Kept {
                        told,
                        cut: Arc::new(Notify::new()),
                    });
                    kept.len() - 1
                };
                let faults = Arc::clone(&faults);
                tokio::spawn(async move { faults.links_or_says_down(at).await });
                Links::told_by(links)
            })),
            says_not_answered: relay >= SAYS_NOT_ANSWERED,
        }
    }

    /// **The first link for the window's link `at`**: up, unless the runner is down
    /// ([`Faults::cuts_the_link`]), when the relay is told so, in the last reason it was told.
    async fn links_or_says_down(&self, at: usize) {
        let down = {
            let down = self.down.lock().unwrap();
            down.is.then(|| {
                down.stopped.clone().unwrap_or_else(|| {
                    Down::because(
                        down.because
                            .as_deref()
                            .unwrap_or("the runner's link was cut"),
                    )
                })
            })
        };
        let Some(down) = down else {
            return self.link_up(at).await;
        };
        let told = self.kept.lock().unwrap()[at].told.clone();
        let _ = told.send(Linked::Down(down)).await;
    }

    /// A new link from the relay to the runner for the window's link `at`, through a line this
    /// test holds, told to the relay as up.
    async fn link_up(&self, at: usize) {
        let (told, cut) = {
            let kept = self.kept.lock().unwrap();
            (kept[at].told.clone(), Arc::clone(&kept[at].cut))
        };
        let (relays, relays_far) = tokio::io::duplex(1 << 20);
        let (runners_far, runners) = tokio::io::duplex(1 << 20);
        let (left, went) = (Arc::clone(&self.left), Arc::clone(&self.went));
        tokio::spawn(a_line(relays_far, runners_far, left, went, cut));
        let (link, served) = tokio::join!(
            link::connect_as_a_device(relays, Speaks::new([self.peer])),
            link::serve_as_a_device(runners, session::speaks(), ProvenDevice::stand_in())
        );
        let (Ok(link), Ok(served)) = (link, served) else {
            return;
        };
        tokio::spawn(session::serve(served, self.runner.clone(), None));
        // A window's link that ended has no relay to tell.
        let _ = told.send(Linked::Up(Box::new(link))).await;
    }

    /// **The link that carries the runner `bytes` more ends**, counted over all of them: what
    /// each carries, its framing and every command with the bundles. Only that line ends; the
    /// others stay up. The cut is spent once it ends a link: a link that comes up after it is cut
    /// by nothing.
    pub(super) fn cuts_after(&self, bytes: u64) {
        self.left.store(bytes, Ordering::SeqCst);
    }

    /// **The runner's links end now**, and the relay is left linking again until
    /// [`Faults::links_again`].
    pub(super) fn cuts_the_link(&self) {
        self.down.lock().unwrap().is = true;
        for kept in self.kept.lock().unwrap().iter() {
            kept.cut.notify_one();
        }
    }

    /// **The relay is told why it is linking again**, as a kept link tells it of a try that
    /// failed: the window hears it in `link_down`.
    pub(super) async fn still_linking_because(&self, why: &str) {
        self.down.lock().unwrap().because = Some(why.to_owned());
        let told: Vec<_> = self
            .kept
            .lock()
            .unwrap()
            .iter()
            .map(|kept| kept.told.clone())
            .collect();
        for told in told {
            let _ = told.send(Linked::Down(Down::because(why))).await;
        }
    }

    /// **The runner's links stop now, as `down` says** (#9345): ended, and the relay told so as a
    /// kept link tells it, and a link it makes meanwhile is told the same, until
    /// [`Faults::links_again`].
    pub(super) async fn stops(&self, down: Down) {
        self.down.lock().unwrap().stopped = Some(down.clone());
        self.cuts_the_link();
        let told: Vec<_> = self
            .kept
            .lock()
            .unwrap()
            .iter()
            .map(|kept| kept.told.clone())
            .collect();
        for told in told {
            let _ = told.send(Linked::Down(down.clone())).await;
        }
    }

    /// **A new link to the runner comes up for each window's link**: the relay carries it over
    /// to it, and tells the window `link_back`.
    pub(super) async fn links_again(&self) {
        *self.down.lock().unwrap() = Downed::default();
        let links = {
            let mut kept = self.kept.lock().unwrap();
            for kept in kept.iter_mut() {
                kept.cut = Arc::new(Notify::new());
            }
            kept.len()
        };
        for at in 0..links {
            self.link_up(at).await;
        }
    }

    /// **The runner's container stops as `stands` says, which ends its links**, and the relay's
    /// tries to link again fail, as a kept link tells it: its connector says how it stands when
    /// asked ([`Faults::connector`]).
    pub(super) async fn runner_stops(&self, stands: Stands) {
        *self.stands.lock().unwrap() = stands;
        self.cuts_the_link();
        self.still_linking_because("the runner's container is not running")
            .await;
    }

    /// **What `docker inspect` says of the runner's container**: the shape the Docker
    /// connector reads ([`purlis_core::dockerpool::stopped`]).
    fn inspected(&self) -> serde_json::Value {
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

    /// **The runner's connector, as the window's send asks it**: how its container stands, read
    /// from what `docker inspect` says of it, each ask counted.
    pub(super) fn connector(self: &Arc<Self>) -> RunnerStands {
        let faults = Arc::clone(self);
        Arc::new(move || {
            faults.asked.fetch_add(1, Ordering::SeqCst);
            purlis_core::dockerpool::stopped(&faults.inspected())
        })
    }

    /// **Each project link the window opens from now on keeps its bundles in `store`** (#10411),
    /// as one to a pool does outside tests.
    pub(super) fn keeps_code_in(&self, store: Store) {
        *self.keeps_code.lock().unwrap() = Some(store);
    }

    /// How many bytes went toward the runner so far, over all of its links.
    pub(super) fn went(&self) -> u64 {
        self.went.load(Ordering::SeqCst)
    }

    pub(super) fn keeps_code(&self) -> Option<Store> {
        self.keeps_code.lock().unwrap().clone()
    }

    /// How many times the window asked the connector.
    pub(super) fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

/// **The world's relay, answering as its version did**: a relay before 1.101 said a command it
/// handed on and had no answer to was `not_started`; this relay says `not_answered`.
#[derive(Clone)]
pub(super) struct Answering {
    relay: Relay,
    says_not_answered: bool,
}

impl session::Host for Answering {
    async fn call(&self, command: Command, peer: &Peer) -> Result<Answer, Refusal> {
        let answer = self.relay.call(command, peer).await;
        match answer {
            Err(refusal) if !self.says_not_answered && refusal.code == session::NOT_ANSWERED => {
                Err(Refusal {
                    code: session::NOT_STARTED.into(),
                    ..refusal
                })
            }
            answer => answer,
        }
    }

    fn elicits_a_secret(
        &self,
        chat: &str,
        ask: &str,
    ) -> impl std::future::Future<Output = bool> + Send {
        self.relay.elicits_a_secret(chat, ask)
    }

    fn link_ended(&self, peer: &Peer) -> impl std::future::Future<Output = ()> + Send {
        self.relay.link_ended(peer)
    }

    fn answered(&self, word: &'static str, waited: Duration, ran: Duration) {
        self.relay.answered(word, waited, ran);
    }

    fn subscribe(
        &self,
        since: Since,
        peer: &Peer,
    ) -> impl std::future::Future<Output = Result<mpsc::Receiver<Pushed>, Refusal>> + Send {
        self.relay.subscribe(since, peer)
    }
}

/// **The line between the relay and the runner**: every byte both ways, until `left` runs out
/// of bytes toward the runner or `cut` is told. Then both ends are let go of, which each reads as
/// its link's end.
async fn a_line(
    relays: tokio::io::DuplexStream,
    runners: tokio::io::DuplexStream,
    left: Arc<AtomicU64>,
    went: Arc<AtomicU64>,
    cut: Arc<Notify>,
) {
    let (mut from_relay, mut to_relay) = tokio::io::split(relays);
    let (mut from_runner, mut to_runner) = tokio::io::split(runners);
    let toward_runner = async {
        let mut chunk = vec![0u8; 8 * 1024];
        loop {
            let read = match from_relay.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(read) => read,
            };
            let wanted = read as u64;
            // Taken from what is left in one step, so lines that carry bytes at once never
            // take more than it holds between them. The cut it makes spends it: what is left goes
            // back to no cut in that step, so a link brought up again is cut by nothing.
            let before = left.try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                (left != NO_CUT).then(|| {
                    if left <= wanted {
                        NO_CUT
                    } else {
                        left - wanted
                    }
                })
            });
            let cut = before.is_ok_and(|before| before <= wanted);
            let may = match before {
                // At most `read`, so it is a `usize`.
                Ok(before) if cut => before as usize,
                _ => read,
            };
            if to_runner.write_all(&chunk[..may]).await.is_err() {
                return;
            }
            went.fetch_add(may as u64, Ordering::SeqCst);
            if cut {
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

/// **A send that waits for the link is still at work after a second of real time** (#9347): the
/// window's own thread waits there, and paused time stands still meanwhile.
async fn still_waits<T>(sending: &tokio::task::JoinHandle<T>) {
    tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_secs(1)))
        .await
        .unwrap();
    assert!(!sending.is_finished(), "it waits for the link");
}

/// **2026-12-09's failure, turned over** (#9347, R-039 of #9337): the relay's link to the runner
/// ends while the runner takes the code it had whole. The window waits for the link, asks the
/// runner what it holds, and never sends the bundle again.
#[tokio::test(start_paused = true)]
async fn a_link_ended_under_take_code_waits_and_asks_what_the_runner_holds() {
    let world = World::on_paused_time().await;
    world.taken.hold();

    let mut sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    world.taken.taking(&mut sending).await;
    world.faults.cuts_the_link();
    still_waits(&sending).await;
    world.taken.let_go();
    world.faults.links_again().await;

    sending.await.unwrap().expect("the runner holds it");
    assert_eq!(world.taken.bundles(), 1, "the bundle went once");
}

/// **A link cut part way through a send** (#9344, #9347): the relay's link to the runner ends
/// once 16 KiB more have gone toward it, under a start's send of a bundle larger than that. The
/// runner takes nothing of it, and the window waits for the link and sends it again.
#[tokio::test(start_paused = true)]
async fn a_link_cut_part_way_through_a_send_takes_nothing_until_link_back() {
    let world = World::on_paused_time().await;
    world.holds_bytes_that_do_not_compress(256 * 1024);
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.cuts_after(16 * 1024);

    let sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    still_waits(&sending).await;
    assert_eq!(world.taken.bundles(), 0, "the runner took nothing");
    world.faults.links_again().await;

    sending
        .await
        .unwrap()
        .expect("sent again over the new link");
    assert_eq!(world.taken.bundles(), 1, "the runner took the code once");
}

/// **A cut by bytes is spent once it ends a link** (#9344): the link brought up again after it
/// carries the send it cut, and the next one, as the line it is on is cut by nothing.
#[tokio::test(start_paused = true)]
async fn a_link_cut_part_way_links_again_and_the_next_send_lands_whole() {
    let world = World::on_paused_time().await;
    world.holds_bytes_that_do_not_compress(256 * 1024);
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.cuts_after(16 * 1024);
    let sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    still_waits(&sending).await;
    world.faults.links_again().await;
    sending.await.unwrap().expect("the send that was cut");

    super::committed(&world.root, "second", "two\n");
    let other = Arc::new(world.on_the_window(World::another_window).await.unwrap());
    world
        .on_the_window(move |_| other.hold_with_the_code())
        .await
        .unwrap()
        .expect("the next send");
    assert_eq!(world.taken.bundles(), 2);
}

/// **The relay's refusal of the window's `heads_held` of `web`**, its code and data as the
/// window's link was told them (#9345).
fn refused_heads_held(world: &World) -> Refusal {
    refused_heads_held_of(&world.sessions)
}

/// [`refused_heads_held`], as the window `sessions` is told it.
fn refused_heads_held_of(sessions: &HostedSessions) -> Refusal {
    let (link, project) = sessions.link_in_a_test().expect("held");
    link.call_refused_within(
        Command::HeadsHeld {
            project,
            repo: "workspaces/app/web".to_owned(),
            waits: false,
        },
        Duration::from_secs(30),
    )
    .expect_err("refused")
}

/// A link that stopped, as a kept link tells the relay: `how` sets which way.
fn stopped(how: impl FnOnce(&mut Down)) -> Down {
    let mut down = Down::because("the runner's link stopped");
    how(&mut down);
    down
}

/// **A link that is down and being linked again is refused `not_linked`** (#9345, D8.5 of
/// #9337): read by its code, with no data, and nothing waits for `link_down` to tell it apart.
#[tokio::test(start_paused = true)]
async fn a_link_that_is_down_and_being_linked_again_is_refused_not_linked() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.cuts_the_link();
    world
        .faults
        .still_linking_because("the runner's machine did not answer")
        .await;

    let refused = world.on_the_window(refused_heads_held).await.unwrap();

    assert_eq!(refused.code, session::NOT_LINKED, "{refused:?}");
    assert_eq!(refused.data, None, "{refused:?}");
    assert_eq!(world.taken.heads_asked(), 0, "nothing reached the runner");
}

/// **A runner gone is refused `link_stopped`, its reason `gone`** (#9345).
#[tokio::test(start_paused = true)]
async fn a_runner_gone_is_refused_link_stopped_gone() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.stops(stopped(|down| down.gone = true)).await;

    let refused = world.on_the_window(refused_heads_held).await.unwrap();

    assert_eq!(refused.code, session::LINK_STOPPED, "{refused:?}");
    assert_eq!(refused.data().reason, Some(RefusalReason::Gone));
}

/// **A machine whose host key changed is refused `link_stopped`, its reason
/// `host_key_changed`** (#9345).
#[tokio::test(start_paused = true)]
async fn a_machine_whose_host_key_changed_is_refused_link_stopped_host_key_changed() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world
        .faults
        .stops(stopped(|down| down.host_key_changed = true))
        .await;

    let refused = world.on_the_window(refused_heads_held).await.unwrap();

    assert_eq!(refused.code, session::LINK_STOPPED, "{refused:?}");
    assert_eq!(refused.data().reason, Some(RefusalReason::HostKeyChanged));
}

/// **A machine that refuses is refused `link_stopped`, its reason `refused`** (#9345).
#[tokio::test(start_paused = true)]
async fn a_machine_that_refuses_is_refused_link_stopped_refused() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world
        .faults
        .stops(stopped(|down| down.refused = true))
        .await;

    let refused = world.on_the_window(refused_heads_held).await.unwrap();

    assert_eq!(refused.code, session::LINK_STOPPED, "{refused:?}");
    assert_eq!(refused.data().reason, Some(RefusalReason::Refused));
}

/// **A relay before 1.109 keeps today's reading of its refusals** (#9345, D8.11 of #9337): to a
/// window whose link to it speaks 1.108, a link that is down and one that stopped are both
/// `not_started` with no data, which that window takes at its word, as before.
#[tokio::test(start_paused = true)]
async fn a_relay_before_typed_refusals_says_a_link_down_or_stopped_was_not_started() {
    let world = World::speaking(Versions {
        relay: BEFORE_TYPED_REFUSALS,
        ..Versions::default()
    })
    .await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.cuts_the_link();
    world
        .faults
        .still_linking_because("the runner's machine did not answer")
        .await;

    let down = world.on_the_window(refused_heads_held).await.unwrap();
    assert_eq!(down.code, session::NOT_STARTED, "{down:?}");
    assert_eq!(down.data, None, "{down:?}");

    world.faults.stops(stopped(|down| down.gone = true)).await;
    let gone = world.on_the_window(refused_heads_held).await.unwrap();
    assert_eq!(gone.code, session::NOT_STARTED, "{gone:?}");
    assert_eq!(gone.data, None, "{gone:?}");
}

/// The version before the typed refusals and `heads_held`'s abilities (1.109, #9345).
const BEFORE_TYPED_REFUSALS: Version = Version {
    major: 1,
    minor: 108,
};

/// **`heads_held` answers the runner's abilities to the window, and a relay before 1.109 none**
/// (#9345, D10.6 of #9337): what the window learns what the runner can do from.
#[tokio::test(start_paused = true)]
async fn the_window_learns_the_runners_abilities_from_heads_held_and_none_through_an_older_relay() {
    fn abilities(world: &World) -> Vec<session::Ability> {
        let (link, project) = world.sessions.link_in_a_test().expect("held");
        link.heads_held(&project, "workspaces/app/web")
            .expect("answered")
            .expect("a host of 1.100 or later")
            .abilities
    }
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    assert_eq!(
        world.on_the_window(abilities).await.unwrap(),
        [
            session::Ability::TypedRefusals,
            session::Ability::FetchForge,
            session::Ability::Resumes,
            session::Ability::CutsShallow
        ]
    );

    let older = World::speaking(Versions {
        relay: BEFORE_TYPED_REFUSALS,
        ..Versions::default()
    })
    .await;
    older
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    assert!(older.on_the_window(abilities).await.unwrap().is_empty());
}

/// **The relay held linking again, then `link_back`** (#9344, R-037 of #9337): while no link is
/// up the relay refuses in its words with the last reason it was told, nothing reaches the
/// runner, and the window's send waits; once a new link is up that send lands.
#[tokio::test(start_paused = true)]
async fn a_relay_linking_again_holds_a_send_until_link_back() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold().expect("held"))
        .await
        .unwrap();
    world.faults.cuts_the_link();
    world
        .faults
        .still_linking_because("the runner's machine did not answer")
        .await;

    let refused = world.on_the_window(refused_heads_held).await.unwrap();
    assert!(
        refused
            .why
            .contains("Runner not linked (the runner's machine did not answer)"),
        "{refused:?}"
    );
    // Over the link already held: a hold made while the link is down is refused at once.
    let (link, project) = world.sessions.link_in_a_test().expect("held");
    let sending = world.on_the_window(move |world| {
        crate::runnercode::send(&link, &project, &world.root, "", &Default::default())
    });
    still_waits(&sending).await;
    assert_eq!(world.taken.bundles(), 0);

    world.faults.links_again().await;
    sending.await.unwrap().expect("sent once the link is back");
    assert_eq!(world.taken.bundles(), 1);
}

/// **A runner that stopped, as its connector reads it** (#9344): the runner ran out of memory
/// while it took the code, which ended its link. The window's send asks the connector, which
/// says so; today the send says only that the relay was not answered.
#[tokio::test(start_paused = true)]
async fn today_a_runner_out_of_memory_under_a_take_says_only_not_answered() {
    let world = World::on_paused_time().await;
    world.taken.hold();

    let mut sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    world.taken.taking(&mut sending).await;
    world.faults.runner_stops(Stands::OutOfMemory).await;
    let said = sending
        .await
        .unwrap()
        .expect_err("the runner stopped under the take");

    assert!(
        said.ends_with(&format!("({})", session::NOT_ANSWERED)),
        "{said}"
    );
    assert_eq!(world.faults.asked(), 1, "the send asked the connector");
    let stopped = (world.faults.connector())().expect("stopped");
    assert!(stopped.oom_killed, "{stopped:?}");
    assert!(!said.contains("memory"), "{said}");
}

/// **A runner still running is never asked after, and one that exited is said so by its
/// connector** (#9344): a send that lands asks nothing; once the runner's program ends, the next
/// send's link ends, and the connector says how it ended.
#[tokio::test(start_paused = true)]
async fn a_runner_that_exited_ends_the_next_send_and_its_connector_says_how() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold_with_the_code())
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(world.faults.asked(), 0, "a send that landed asks nothing");

    let (link, project) = world.sessions.link_in_a_test().expect("held");
    world.faults.runner_stops(Stands::Exited(143)).await;
    // Over the link already held: a start would first hold the project again, or not, by
    // whether the window had heard yet that the link was down.
    let said = world
        .on_the_window(move |world| {
            crate::runnercode::send_workspace(
                &link,
                &project,
                &world.root,
                "app",
                None,
                &Default::default(),
            )
        })
        .await
        .unwrap()
        .expect_err("the runner's link ended");

    assert!(said.contains("did not reach the runner"), "{said}");
    assert_eq!(world.faults.asked(), 1, "{said}");
    let stopped = (world.faults.connector())().expect("stopped");
    assert_eq!((stopped.oom_killed, stopped.exit_code), (false, Some(143)));
}

/// **A link made after the runner stopped is down until `link_back`** (#9344): another window,
/// open before the stop but holding nothing, dials its project's link at its first send, after
/// the stop. The relay's link to the runner for it is down as the others are, in the last reason
/// the relay was told, and nothing is sent; once the runner links again it lands. (A window
/// opened after the stop is refused before it opens: its own link is down too.)
#[tokio::test(start_paused = true)]
async fn a_window_linked_after_the_runner_stopped_is_refused_until_link_back() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold_with_the_code())
        .await
        .unwrap()
        .expect("sent before the stop");
    let other = Arc::new(world.on_the_window(World::another_window).await.unwrap());
    world.faults.runner_stops(Stands::Exited(143)).await;

    let again = Arc::clone(&other);
    let said = world
        .on_the_window(move |_| again.hold_with_the_code())
        .await
        .unwrap()
        .expect_err("the runner is down for a link made after the stop");
    assert!(
        said.contains("Runner not linked (the runner's container is not running)"),
        "{said}"
    );
    assert_eq!(world.taken.bundles(), 1, "nothing more reached the runner");

    world.faults.links_again().await;
    let again = Arc::clone(&other);
    world
        .on_the_window(move |_| again.hold_with_the_code())
        .await
        .unwrap()
        .expect("sent once the runner is linked again");
}

/// **A take held while paused time moves on, then let go** (#9344): a held take is on a
/// blocking thread, which keeps paused time from moving on by itself, so a test moves it with
/// [`tokio::time::advance`]; the send waits through it and lands once the take is let go.
#[tokio::test(start_paused = true)]
async fn a_take_held_while_time_is_advanced_lands_once_let_go() {
    let world = World::on_paused_time().await;
    world.taken.hold();
    let mut sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    world.taken.taking(&mut sending).await;

    let before = tokio::time::Instant::now();
    tokio::time::advance(Duration::from_secs(5)).await;
    assert_eq!(before.elapsed(), Duration::from_secs(5));
    assert!(!sending.is_finished(), "the take is still held");

    world.taken.let_go();
    sending.await.unwrap().expect("taken once let go");
    assert_eq!(world.taken.bundles(), 1);
}

/// **A take is waited for from when it is asked after** (#9344): once one send's take has begun,
/// [`super::Taken::taking`] for the next send waits until that send's own take begins. A window
/// sends the project's code once on its link, so the next send is another window's, of a commit
/// the runner lacks.
#[tokio::test(start_paused = true)]
async fn taking_waits_for_the_next_take_once_one_has_begun() {
    let world = World::on_paused_time().await;
    world.taken.hold();
    let mut first = world.on_the_window(|world| world.sessions.hold_with_the_code());
    world.taken.taking(&mut first).await;
    world.taken.let_go();
    first.await.unwrap().expect("the first send landed");

    super::committed(&world.root, "second", "two\n");
    let other = Arc::new(world.on_the_window(World::another_window).await.unwrap());
    let before = world.taken.begun.load(Ordering::SeqCst);
    world.taken.hold();
    let mut second = world.on_the_window(move |_| other.hold_with_the_code());
    world.taken.taking(&mut second).await;

    assert!(
        world.taken.begun.load(Ordering::SeqCst) > before,
        "the second send's take had begun"
    );
    world.taken.let_go();
    second.await.unwrap().expect("the second send landed");
}

/// **Two windows through one relay** (#9344): each window's links are the relay's to keep, and
/// a cut ends the links of both.
#[tokio::test(start_paused = true)]
async fn one_relay_holds_two_windows_and_a_cut_ends_both() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| world.sessions.hold_with_the_code())
        .await
        .unwrap()
        .expect("the first window sent");
    let other = world.on_the_window(World::another_window).await.unwrap();
    let other = Arc::new(other);
    let again = Arc::clone(&other);
    world
        .on_the_window(move |_| again.hold_with_the_code())
        .await
        .unwrap()
        .expect("the second window sent");

    world.faults.cuts_the_link();
    world
        .faults
        .still_linking_because("the runner's machine did not answer")
        .await;
    let first = world.on_the_window(refused_heads_held).await.unwrap();
    let again = Arc::clone(&other);
    let second = world
        .on_the_window(move |_| refused_heads_held_of(&again))
        .await
        .unwrap();

    assert_eq!(first.code, session::NOT_LINKED, "the first: {first:?}");
    assert_eq!(second.code, session::NOT_LINKED, "the second: {second:?}");
}

/// **An older peer** (#9344): the runner answers the relay's link as the version it speaks,
/// here one before 1.54, so it names no clone's origin to the window.
#[tokio::test(start_paused = true)]
async fn a_runner_answers_an_older_peer_as_that_version() {
    let older = World::speaking(Versions {
        peer: Version {
            major: 1,
            minor: 53,
        },
        ..Versions::default()
    })
    .await;
    let current = World::on_paused_time().await;
    older.runner_holds_web();
    current.runner_holds_web();

    let (repos, origins) = older.on_the_window(World::clones).await.unwrap();
    assert_eq!(repos, ["web"]);
    assert!(origins.is_empty(), "{origins:?}");
    let (_, origins) = current.on_the_window(World::clones).await.unwrap();
    assert_eq!(
        origins.get("web").map(String::as_str),
        Some(super::RUNNERS_ORIGIN)
    );
}

/// **An older relay reads a dropped link its own way** (#9344): through a relay before 1.101,
/// whose link to the window speaks 1.100, the same link ended under `take_code` is said as a
/// command that was not started, which the window takes at its word; through this build's relay
/// it is `not_answered` ([`a_link_ended_under_take_code_waits_and_asks_what_the_runner_holds`]).
#[tokio::test(start_paused = true)]
async fn an_older_relay_says_a_link_ended_under_take_code_was_not_started() {
    let world = World::speaking(Versions {
        relay: Version {
            major: 1,
            minor: 100,
        },
        ..Versions::default()
    })
    .await;
    world.taken.hold();

    let mut sending = world.on_the_window(|world| world.sessions.hold_with_the_code());
    world.taken.taking(&mut sending).await;
    world.faults.cuts_the_link();
    let said = sending
        .await
        .unwrap()
        .expect_err("the link ended under the take");

    assert!(said.contains("did not reach the runner"), "{said}");
    assert!(
        said.ends_with(&format!("({})", session::NOT_STARTED)),
        "{said}"
    );
    assert_eq!(world.taken.bundles(), 1, "the runner had it all");
}
