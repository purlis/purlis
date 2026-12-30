// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use futures::future::BoxFuture;
use purlis_session_protocol::auth::Credentials;
use purlis_session_protocol::hostlink::{
    self, Connector, Handshake, Identity, LinkKey, Liveness, Pinned, Zeroizing, keep_linked,
};
use purlis_session_protocol::link::{self, Link};
use purlis_session_protocol::session::{CallError, Client};
use purlis_terminal::session::Spec;
use tokio::io::{DuplexStream, duplex};

use super::*;
use crate::standin::StandIns;
use crate::{Compose, ToCompose};

const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

const DESKTOP: &str = "01JA0DESKT0P00000000000000";
const RUNNER: &str = "01JB0RUNNER0000000000000000";

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// A key's private half, kept so an identity can be made again for each link.
struct Kept {
    device: &'static str,
    private: Zeroizing<[u8; 32]>,
}

impl Kept {
    fn new(device: &'static str) -> Kept {
        Kept {
            device,
            private: LinkKey::generate().unwrap().private_half().unwrap(),
        }
    }

    fn identity(&self) -> Identity {
        Identity {
            device: self.device.into(),
            key: LinkKey::from_private(self.private.clone()).unwrap(),
        }
    }

    fn pinned(&self) -> Pinned {
        let identity = self.identity();
        Pinned {
            device: identity.device,
            key: identity.key.public(),
        }
    }
}

/// The runner's connector, in memory: each connection is answered by the runner's host `b`,
/// as the runner `runner`, admitting the desktop `desktop`.
#[derive(Clone)]
struct ToTheRunner {
    b: Hosting,
    runner: Arc<Kept>,
    desktop: Pinned,
}

impl Connector for ToTheRunner {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        let this = self.clone();
        Box::pin(async move {
            let (a, b) = duplex(256 * 1024);
            tokio::spawn(async move {
                if let Ok(answered) = hostlink::answer(
                    b,
                    Handshake::THIS_BUILD,
                    &this.runner.identity(),
                    &this.desktop,
                    Liveness::default(),
                )
                .await
                {
                    let _ = session::serve(answered.link, this.b.clone(), None).await;
                }
            });
            Ok(a)
        })
    }
}

/// The desktop's host, which relays to the runner kept as `builds` alone, pinning `pinned` for
/// it; and the runner's host.
fn a_desktop(pinned: impl Fn(&Kept) -> Pinned) -> (Hosting, Hosting) {
    a_desktop_waiting(pinned, Arc::new(|| {}))
}

/// [`a_desktop`], each runner looked up only once `waits` returns: as a lookup that takes a while.
fn a_desktop_waiting(
    pinned: impl Fn(&Kept) -> Pinned,
    waits: Arc<dyn Fn() + Send + Sync>,
) -> (Hosting, Hosting) {
    a_desktop_over(
        Hosting::running_with(Echo, StandIns::default()),
        pinned,
        waits,
    )
}

/// [`a_desktop_waiting`], whose runner is the host `b`.
fn a_desktop_over(
    b: Hosting,
    pinned: impl Fn(&Kept) -> Pinned,
    waits: Arc<dyn Fn() + Send + Sync>,
) -> (Hosting, Hosting) {
    let (desktop, runner) = (Arc::new(Kept::new(DESKTOP)), Arc::new(Kept::new(RUNNER)));
    let pinned = pinned(&runner);
    let connector = ToTheRunner {
        b: b.clone(),
        runner,
        desktop: desktop.pinned(),
    };
    let relays: RelaysTo = Arc::new(move |name: &str| {
        waits();
        // `builds/old` is a runner of the pool `builds` that drains (#2865).
        if name != "builds" && name != "builds/old" {
            return Err(format!("no runner named {name} is kept on this machine"));
        }
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    connector.clone(),
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            if name.contains('/') {
                name.to_owned()
            } else {
                format!("{name}/{name}")
            },
        ))
    });
    let a = Hosting::running_with(Echo, StandIns::default()).relaying_with(relays);
    (a, b)
}

/// A link to `host`, admitted as `scope` and routed as the desktop's host routes it.
async fn routed(scope: Scope, host: Hosting) -> Client {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(a, session::speaks(), scope, HELD.of(scope)),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), Routed::new(host), None));
    Client::new(client.unwrap()).0
}

/// A `local-ui` link straight to `host`.
async fn straight(host: Hosting) -> Client {
    let (a, b) = duplex(256 * 1024);
    let (client, served): (Result<Link, _>, _) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), host, None));
    Client::new(client.unwrap()).0
}

fn code(refused: &CallError) -> Option<&str> {
    refused.refusal().map(|refusal| refusal.code.as_str())
}

async fn stopped(host: &Hosting) -> bool {
    straight(host.clone())
        .await
        .kill_switch()
        .await
        .unwrap()
        .stopped
}

#[tokio::test]
async fn a_window_whose_first_command_is_relay_to_reaches_the_runner_its_host_keeps() {
    let (a, b) = a_desktop(Kept::pinned);
    let window = routed(Scope::LocalUi, a.clone()).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .unwrap();
    let switch = tokio::time::timeout(PATIENCE, window.stop_all())
        .await
        .unwrap()
        .unwrap();
    assert!(switch.stopped);
    // The runner's host was stopped, and the desktop's was not.
    assert!(stopped(&b).await);
    assert!(!stopped(&a).await);
}

#[tokio::test]
async fn a_link_that_sends_anything_first_is_the_desktops_own_and_never_relayed() {
    let (a, b) = a_desktop(Kept::pinned);
    let window = routed(Scope::LocalUi, a.clone()).await;
    window.list().await.unwrap();
    let refused = window.relay_to("builds").await.unwrap_err();
    assert_eq!(code(&refused), Some(session::NOT_ALLOWED), "{refused}");
    window.stop_all().await.unwrap();
    assert!(stopped(&a).await);
    assert!(!stopped(&b).await);
}

#[tokio::test]
async fn relay_to_is_refused_to_every_scope_but_the_windows() {
    let (a, b) = a_desktop(Kept::pinned);
    // Every scope this link admits. `remote-link` is admitted only by a link between hosts'
    // handshake, and is refused it by the grants table (`grants::tests`); `phone` by no link.
    for scope in Scope::WITH_A_CREDENTIAL
        .into_iter()
        .filter(|scope| *scope != Scope::LocalUi)
    {
        let client = routed(scope, a.clone()).await;
        let refused = client.relay_to("builds").await.unwrap_err();
        assert_eq!(code(&refused), Some(session::NOT_ALLOWED), "{scope}");
    }
    assert!(!stopped(&b).await);
}

#[tokio::test]
async fn a_runner_this_machine_does_not_keep_is_refused_and_the_link_stays_the_desktops() {
    let (a, b) = a_desktop(Kept::pinned);
    let window = routed(Scope::LocalUi, a.clone()).await;
    let refused = window.relay_to("nobody").await.unwrap_err();
    assert_eq!(code(&refused), Some(session::NOT_STARTED), "{refused}");
    assert!(
        refused.to_string().contains("no runner named nobody"),
        "{refused}"
    );
    window.stop_all().await.unwrap();
    assert!(stopped(&a).await);
    assert!(!stopped(&b).await);
}

#[tokio::test]
async fn a_host_that_relays_to_no_runner_refuses_relay_to() {
    let a = Hosting::running_with(Echo, StandIns::default());
    let window = routed(Scope::LocalUi, a).await;
    let refused = window.relay_to("builds").await.unwrap_err();
    assert_eq!(code(&refused), Some(session::NOT_STARTED), "{refused}");
}

#[tokio::test]
async fn a_runner_that_answers_with_another_key_is_refused_as_its_key_changed_and_sent_nothing() {
    let (a, b) = a_desktop(|_| Kept::new(RUNNER).pinned());
    let window = routed(Scope::LocalUi, a).await;
    window.relay_to("builds").await.unwrap();
    let refused = tokio::time::timeout(PATIENCE, window.stop_all())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(code(&refused), Some(session::KEY_CHANGED), "{refused}");
    assert!(!stopped(&b).await);
}

#[tokio::test]
async fn a_window_that_names_itself_first_is_still_relayed_and_its_name_goes_with_it() {
    let (a, b) = a_desktop(Kept::pinned);
    let window = routed(Scope::LocalUi, a.clone()).await;
    window
        .call(Command::NameWindow {
            name: purlis_session_protocol::browsing::Secret::new(
                "0123456789abcdef0123456789abcdef".into(),
            ),
        })
        .await
        .unwrap();
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .unwrap();
    // The relay holds the name now: a second one is refused as the relay refuses it.
    let again = window
        .call(Command::NameWindow {
            name: purlis_session_protocol::browsing::Secret::new(
                "fedcba9876543210fedcba9876543210".into(),
            ),
        })
        .await
        .unwrap_err();
    assert_eq!(code(&again), Some(session::MALFORMED), "{again}");
    tokio::time::timeout(PATIENCE, window.stop_all())
        .await
        .unwrap()
        .unwrap();
    assert!(stopped(&b).await);
    assert!(!stopped(&a).await);
}

#[tokio::test]
async fn a_second_name_while_the_link_is_undecided_is_refused_and_the_first_stays() {
    let (a, _b) = a_desktop(Kept::pinned);
    let window = routed(Scope::LocalUi, a).await;
    let name = |text: &str| Command::NameWindow {
        name: purlis_session_protocol::browsing::Secret::new(text.into()),
    };
    window
        .call(name("0123456789abcdef0123456789abcdef"))
        .await
        .unwrap();
    let refused = window
        .call(name("fedcba9876543210fedcba9876543210"))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), Some(session::MALFORMED), "{refused}");
    // A relay_to refused keeps the name for the next one.
    assert!(window.relay_to("nobody").await.is_err());
    window.relay_to("builds").await.unwrap();
    let again = window
        .call(name("0123456789abcdef0123456789abcdef"))
        .await
        .unwrap_err();
    assert_eq!(code(&again), Some(session::MALFORMED), "{again}");
}

/// **One link of the desktop's host holds a window's name at a time** (#2623, #2744), across the
/// relays its links make: a second link that names itself so is refused `relay_to`
/// `not_allowed` while the first holds the name, and keeps the name, so the same `relay_to`
/// sent again once the first link has ended is relayed.
#[tokio::test]
async fn a_name_another_relayed_link_holds_is_refused_until_that_link_ends() {
    let (a, _b) = a_desktop(Kept::pinned);
    let name = purlis_session_protocol::browsing::Secret::new("ab".repeat(16));
    let first = routed(Scope::LocalUi, a.clone()).await;
    first
        .call(Command::NameWindow { name: name.clone() })
        .await
        .unwrap();
    tokio::time::timeout(PATIENCE, first.relay_to("builds"))
        .await
        .unwrap()
        .expect("the first link is relayed");

    let second = routed(Scope::LocalUi, a.clone()).await;
    second
        .call(Command::NameWindow { name })
        .await
        .expect("kept while the link is undecided");
    let refused = tokio::time::timeout(PATIENCE, second.relay_to("builds"))
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(code(&refused), Some(session::NOT_ALLOWED), "{refused}");

    drop(first);
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while let Err(refused) = second.relay_to("builds").await {
        assert_eq!(code(&refused), Some(session::NOT_ALLOWED), "{refused}");
        assert!(
            tokio::time::Instant::now() < deadline,
            "the name was never let go of"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    second.list().await.expect("relayed");
}

/// **A link that ends while its `relay_to` is taken holds no name** (#2744): the name it gave is
/// let go of with it, so the window's next link, named the same, is relayed. Here the runner's
/// lookup waits until the first link has ended.
#[tokio::test]
async fn a_link_that_ends_while_it_is_relayed_lets_go_of_its_name() {
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let waits: Arc<dyn Fn() + Send + Sync> = {
        let gate = Arc::clone(&gate);
        Arc::new(move || {
            let (open, changed) = &*gate;
            let mut open = open.lock().unwrap();
            while !*open {
                open = changed.wait(open).unwrap();
            }
        })
    };
    let (a, _b) = a_desktop_waiting(Kept::pinned, waits);
    let name = purlis_session_protocol::browsing::Secret::new("cd".repeat(16));

    let first = routed(Scope::LocalUi, a.clone()).await;
    first
        .call(Command::NameWindow { name: name.clone() })
        .await
        .unwrap();
    let relaying = tokio::spawn(async move {
        let _ = first.relay_to("builds").await;
    });
    // The link ends while its runner is being looked up, then the lookup goes on.
    tokio::time::sleep(Duration::from_millis(100)).await;
    relaying.abort();
    let _ = relaying.await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    {
        let (open, changed) = &*gate;
        *open.lock().unwrap() = true;
        changed.notify_all();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;

    let second = routed(Scope::LocalUi, a).await;
    second
        .call(Command::NameWindow { name })
        .await
        .expect("kept while the link is undecided");
    tokio::time::timeout(PATIENCE, second.relay_to("builds"))
        .await
        .unwrap()
        .expect("the name the ended link gave is free");
}

/// **A suspended runner is asked to run again by the window's steps towards a chat, and by nothing
/// else** (#3980): a redial or a check is not a command of the window's, and a list is not a step.
#[tokio::test]
async fn the_windows_steps_towards_a_chat_ask_a_runner_to_run_again() {
    let (a, _b) = a_desktop(Kept::pinned);
    let asked = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let a = a.running_again_with({
        let asked = Arc::clone(&asked);
        Arc::new(move |name: &str| {
            asked.lock().unwrap().push(name.to_owned());
            None
        })
    });
    let window = routed(Scope::LocalUi, a).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    assert_eq!(asked.lock().unwrap().len(), 1, "relaying the link asks");
    window.list().await.expect("its chats are listed");
    assert_eq!(asked.lock().unwrap().len(), 1, "a list does not");
    let _ = window.hold_project("01J9PRJCT00000000000000000", "").await;
    assert_eq!(asked.lock().unwrap().len(), 2, "a hold does, up or down");
    let start =
        session::StartProgram::of("01J9PRJCT00000000000000000", session::ProgramKind::Shell);
    let _ = window.start_program(start).await;
    assert_eq!(asked.lock().unwrap().len(), 3, "a start does");
    // Named as the link reached it, `<pool>/<runner>`, as a draining runner is.
    assert!(
        asked
            .lock()
            .unwrap()
            .iter()
            .all(|name| name.starts_with("builds")),
        "{asked:?}"
    );
}

/// A runner on its way back: each link is refused, as [`Self::refused_with`] says, for the first
/// `refusals` tries, then answered.
#[derive(Clone)]
struct ComingBack {
    to: ToTheRunner,
    refusals: u32,
    tries: Arc<std::sync::atomic::AtomicU32>,
    refused_with: fn() -> std::io::Error,
}

impl Connector for ComingBack {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        let tried = self.tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if tried < self.refusals {
            let refused = (self.refused_with)();
            return Box::pin(async move { Err(refused) });
        }
        self.to.connect()
    }
}

/// The desktop's host, relaying `builds` to a runner that refuses its first `refusals` links with
/// `refused_with`, whose start waits for `patience` where it is given one.
fn a_desktop_whose_runner_comes_back(
    refusals: u32,
    refused_with: fn() -> std::io::Error,
    runs_again: RunsAgain,
) -> Hosting {
    let (desktop, runner) = (Arc::new(Kept::new(DESKTOP)), Arc::new(Kept::new(RUNNER)));
    let pinned = runner.pinned();
    let connector = ComingBack {
        to: ToTheRunner {
            b: Hosting::running_with(Echo, StandIns::default()),
            runner,
            desktop: desktop.pinned(),
        },
        refusals,
        tries: Arc::default(),
        refused_with,
    };
    let relays: RelaysTo = Arc::new(move |name: &str| {
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    connector.clone(),
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            format!("{name}/{name}"),
        ))
    });
    Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .running_again_with(runs_again)
}

/// Every word of a window's brings the runner back, and a start waits `patience`.
fn waiting(patience: Option<Duration>) -> RunsAgain {
    Arc::new(move |_: &str| patience)
}

fn not_vouched_yet() -> std::io::Error {
    std::io::Error::other("the cluster operator no longer vouches for this runner")
}

fn its_key_changed() -> std::io::Error {
    std::io::Error::other(hostlink::KeyNoLongerHeld("another key".to_owned()))
}

/// What a link opened as a window opens one, relayed to `host`'s runner, was refused with first:
/// its subscription or its hold; and what its start was refused with.
async fn refused_a_hold_and_a_start(host: Hosting) -> (Option<String>, Option<String>) {
    let window = routed(Scope::LocalUi, host).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    // As a window's link opens: its log's end, which may be refused, then its subscription.
    let _ = window.log_end().await;
    let subscribed = window.subscribe(session::Since::default()).await;
    if let Err(refused) = subscribed {
        return (code(&refused).map(str::to_owned), None);
    }
    let held = tokio::time::timeout(
        PATIENCE,
        window.hold_project("01J9PRJCT00000000000000000", ""),
    )
    .await
    .expect("the hold is answered");
    let start =
        session::StartProgram::of("01J9PRJCT00000000000000000", session::ProgramKind::Shell);
    let started = tokio::time::timeout(PATIENCE, window.start_program(start))
        .await
        .expect("the start is answered");
    (
        held.err().as_ref().and_then(code).map(str::to_owned),
        started.err().as_ref().and_then(code).map(str::to_owned),
    )
}

/// **A start on a runner on its way back waits for it, with no second try** (#4403): each link is
/// refused until the operator vouches for it, and neither the hold nor the start hears of that.
#[tokio::test]
async fn a_start_on_a_runner_on_its_way_back_waits_for_it() {
    let host = a_desktop_whose_runner_comes_back(3, not_vouched_yet, waiting(Some(PATIENCE)));
    let (held, started) = refused_a_hold_and_a_start(host).await;
    assert_ne!(held.as_deref(), Some(session::NOT_STARTED), "the hold");
    assert_ne!(started.as_deref(), Some(session::NOT_STARTED), "the start");
}

/// **A start on a runner whose link is down waits for it, whatever the pool** (#7187): a Docker
/// pool's runner is not asked to run again, and its start used to be refused the moment its
/// link was down, one second before the link came back.
#[tokio::test]
async fn a_start_on_a_runner_whose_link_is_merely_down_waits_for_it() {
    let host = a_desktop_whose_runner_comes_back(3, not_vouched_yet, waiting(None))
        .waiting_for_a_down_link(PATIENCE);
    let (held, started) = refused_a_hold_and_a_start(host).await;
    assert_ne!(held.as_deref(), Some(session::NOT_STARTED), "the hold");
    assert_ne!(started.as_deref(), Some(session::NOT_STARTED), "the start");
}

/// **What is asked just before a start waits as the start does** (#10845): which host it goes to is
/// asked over the same link, so a link that is down for a moment refuses neither.
#[tokio::test]
async fn an_ask_of_which_host_a_start_goes_to_waits_for_a_link_that_is_merely_down() {
    let host = a_desktop_whose_runner_comes_back(3, not_vouched_yet, waiting(None))
        .waiting_for_a_down_link(PATIENCE);
    let window = routed(Scope::LocalUi, host).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let answered = tokio::time::timeout(PATIENCE, window.call(session::Command::WhichHost))
        .await
        .expect("it is answered");
    assert!(
        matches!(answered, Ok(session::Answer::ThisHost { .. })),
        "{answered:?}"
    );
}

/// The wait for a link that stays down ends, and a start says why it is down.
#[tokio::test]
async fn a_start_on_a_runner_whose_link_stays_down_is_refused_when_the_wait_ends() {
    let host = a_desktop_whose_runner_comes_back(u32::MAX, not_vouched_yet, waiting(None))
        .waiting_for_a_down_link(Duration::from_millis(300));
    let began = std::time::Instant::now();
    let (held, _) = refused_a_hold_and_a_start(host).await;
    assert_eq!(held.as_deref(), Some(session::NOT_LINKED));
    assert!(
        began.elapsed() >= Duration::from_millis(300),
        "it waited before it refused"
    );
}

/// The wait has an end, and what ends it says what any start on a down runner says.
#[tokio::test]
async fn a_runner_that_does_not_come_back_in_time_refuses_the_start() {
    let host = a_desktop_whose_runner_comes_back(
        u32::MAX,
        not_vouched_yet,
        waiting(Some(Duration::from_millis(300))),
    );
    let (held, _) = refused_a_hold_and_a_start(host).await;
    assert_eq!(held.as_deref(), Some(session::NOT_LINKED));
}

/// **A wake is the runner's, not the link's** (#4403): a second link's start waits for the wake the
/// first asked for, though its own word finds the runner no longer idle.
#[tokio::test]
async fn a_second_links_start_waits_for_the_same_wake() {
    let first_word = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let host = a_desktop_whose_runner_comes_back(
        3,
        not_vouched_yet,
        Arc::new(move |_: &str| {
            first_word
                .swap(false, std::sync::atomic::Ordering::SeqCst)
                .then_some(PATIENCE)
        }),
    );
    let first = routed(Scope::LocalUi, host.clone()).await;
    tokio::time::timeout(PATIENCE, first.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let (held, _) = refused_a_hold_and_a_start(host).await;
    assert_ne!(held.as_deref(), Some(session::NOT_STARTED));
}

/// **A stopped host wakes nothing** (#2051, #4403): neither its relaying nor its hold asks.
#[tokio::test]
async fn a_stopped_desktop_asks_no_runner_to_run_again() {
    let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let host = a_desktop_whose_runner_comes_back(0, not_vouched_yet, {
        let asked = Arc::clone(&asked);
        Arc::new(move |_: &str| {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            None
        })
    });
    straight(host.clone()).await.stop_all().await.unwrap();
    let window = routed(Scope::LocalUi, host).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let _ = tokio::time::timeout(
        PATIENCE,
        window.hold_project("01J9PRJCT00000000000000000", ""),
    )
    .await
    .expect("the hold is answered");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// **A changed key is never waited out** (#4403): it is the person's to answer, at once, however
/// long the runner was given.
#[tokio::test]
async fn a_changed_key_is_refused_at_once_however_long_the_wait() {
    let host = a_desktop_whose_runner_comes_back(
        u32::MAX,
        its_key_changed,
        waiting(Some(Duration::from_secs(3600))),
    );
    let (held, _) = refused_a_hold_and_a_start(host).await;
    assert_eq!(held.as_deref(), Some(session::KEY_CHANGED));
}

/// **A link relayed to a draining runner keeps its chats and starts no new one** (#2865): the
/// window answers and watches what runs there, and a start is refused in words that say where
/// new chats start. Asked at each start: a link relayed by its pool's name before the runner was
/// replaced is refused too, once it drains.
#[tokio::test]
async fn a_link_to_a_draining_runner_reaches_its_chats_and_starts_none() {
    let (a, _b) = a_desktop(Kept::pinned);
    let draining = Arc::new(std::sync::Mutex::new(vec!["builds/old".to_owned()]));
    let a = a.draining_with({
        let draining = Arc::clone(&draining);
        Arc::new(move |name: &str| draining.lock().unwrap().iter().any(|one| one == name))
    });
    let start =
        || session::StartProgram::of("01J9PRJCT00000000000000000", session::ProgramKind::Shell);
    let refused_as_draining = |started: &Result<String, CallError>| {
        started.as_ref().err().is_some_and(|why| {
            code(why) == Some(session::NOT_ALLOWED)
                && why
                    .to_string()
                    .contains("new chats start on its pool's runner")
        })
    };

    let old = routed(Scope::LocalUi, a.clone()).await;
    assert_eq!(
        tokio::time::timeout(PATIENCE, old.relay_to("builds/old"))
            .await
            .unwrap()
            .expect("a draining runner is reached")
            .as_deref(),
        Some("builds/old"),
        "the window is told the runner its link reached (1.48)"
    );
    old.list().await.expect("its chats are listed");
    assert!(refused_as_draining(&old.start_program(start()).await));

    // Relayed by the pool's name while its runner is the pool's: it starts chats.
    let now = routed(Scope::LocalUi, a).await;
    assert_eq!(
        tokio::time::timeout(PATIENCE, now.relay_to("builds"))
            .await
            .unwrap()
            .unwrap()
            .as_deref(),
        Some("builds/builds"),
        "a pool's name is answered with the runner it resolved to"
    );
    assert!(!refused_as_draining(&now.start_program(start()).await));
    // The pool moves to a new runner: that same link starts no new chat there.
    draining.lock().unwrap().push("builds/builds".to_owned());
    assert!(refused_as_draining(&now.start_program(start()).await));
}

#[test]
fn a_runner_is_named_without_the_key_its_link_reports() {
    assert_eq!(super::runner_named("team/team@abcd"), "team/team");
    assert_eq!(super::runner_named("builds/builds-1"), "builds/builds-1");
}

/// A runner's connector whose check finds the runner removed outside purlis (#4149), counting
/// each time it is asked.
#[derive(Clone)]
struct ToAGoneRunner {
    checks: Arc<std::sync::atomic::AtomicUsize>,
}

impl Connector for ToAGoneRunner {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        self.checks
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(std::io::Error::other(hostlink::FarEndGone(
                "pool builds's runner builds was removed outside purlis".into(),
            )))
        })
    }
}

/// **A runner removed outside purlis is refused, in plain words, and never linked to in a loop**
/// (#4149): each command tries the check at most twice, and is refused saying so.
#[tokio::test]
async fn a_runner_removed_outside_purlis_is_refused_in_plain_words_and_not_tried_in_a_loop() {
    let checks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let connector = ToAGoneRunner {
        checks: Arc::clone(&checks),
    };
    let desktop = Arc::new(Kept::new(DESKTOP));
    let pinned = Kept::new(RUNNER).pinned();
    let relays: RelaysTo = Arc::new(move |_: &str| {
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    connector.clone(),
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            "builds/builds".to_owned(),
        ))
    });
    let a = Hosting::running_with(Echo, StandIns::default()).relaying_with(relays);
    let window = routed(Scope::LocalUi, a).await;
    window.relay_to("builds").await.unwrap();

    for _ in 0..3 {
        let refused = tokio::time::timeout(PATIENCE, window.list())
            .await
            .expect("refused, not left waiting")
            .unwrap_err();
        assert_eq!(code(&refused), Some(session::LINK_STOPPED), "{refused}");
        assert_eq!(
            refused.refusal().map(|refusal| refusal.data().reason),
            Some(Some(session::RefusalReason::Gone)),
            "{refused}"
        );
        assert!(
            refused
                .to_string()
                .contains("Runner removed outside purlis"),
            "{refused}"
        );
    }
    // Seen red: with the Down that ended the links not kept, the commands looped on the check.
    let asked = checks.load(std::sync::atomic::Ordering::SeqCst);
    assert!(asked <= 7, "the check was asked {asked} times");
}

/// A runner's connector whose check finds its machine answering and refusing (#7187).
#[derive(Clone)]
struct ToARefusingMachine {
    checks: Arc<std::sync::atomic::AtomicUsize>,
}

impl Connector for ToARefusingMachine {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        self.checks
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(std::io::Error::other(hostlink::FarEndRefused(
                "pool builds's machine refused the sign-in".into(),
            )))
        })
    }
}

/// **A start on a refused machine does not wait the 30 seconds a link that is merely down does**
/// (#7187): it is refused at once, saying the machine refused and that purlis stopped trying, and
/// the check is not asked in a loop.
#[tokio::test]
async fn a_start_on_a_machine_that_refuses_is_refused_at_once_and_not_tried_in_a_loop() {
    let checks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let connector = ToARefusingMachine {
        checks: Arc::clone(&checks),
    };
    let desktop = Arc::new(Kept::new(DESKTOP));
    let pinned = Kept::new(RUNNER).pinned();
    let relays: RelaysTo = Arc::new(move |_: &str| {
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    connector.clone(),
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            "builds/builds".to_owned(),
        ))
    });
    let a = Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .waiting_for_a_down_link(Duration::from_secs(30));
    let window = routed(Scope::LocalUi, a).await;
    window.relay_to("builds").await.unwrap();

    let began = std::time::Instant::now();
    for _ in 0..3 {
        let refused = tokio::time::timeout(PATIENCE, window.list())
            .await
            .expect("refused, not left waiting")
            .unwrap_err();
        assert_eq!(code(&refused), Some(session::LINK_STOPPED), "{refused}");
        assert_eq!(
            refused.refusal().map(|refusal| refusal.data().reason),
            Some(Some(session::RefusalReason::Refused)),
            "{refused}"
        );
        assert!(refused.to_string().contains("machine refused"), "{refused}");
    }
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "a refusal does not wait the link's 30 seconds: {:?}",
        began.elapsed()
    );
    let asked = checks.load(std::sync::atomic::Ordering::SeqCst);
    assert!(asked <= 7, "the check was asked {asked} times");
}

/// A runner's connector whose check finds its machine answering with another host key (#7187).
#[derive(Clone)]
struct ToAMachineWithAnotherKey {
    checks: Arc<std::sync::atomic::AtomicUsize>,
}

impl Connector for ToAMachineWithAnotherKey {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        self.checks
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(std::io::Error::other(hostlink::FarEndHostKeyChanged(
                "pool builds's machine presented another host key".into(),
            )))
        })
    }
}

/// **A start on a machine with another host key does not wait the 30 seconds a link that is merely down does**
/// (#7187): it is refused at once, saying the key changed and that it must be trusted again, and
/// the check is not asked in a loop.
#[tokio::test]
async fn a_start_on_a_machine_with_another_host_key_is_refused_at_once_and_not_tried_in_a_loop() {
    let checks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let connector = ToAMachineWithAnotherKey {
        checks: Arc::clone(&checks),
    };
    let desktop = Arc::new(Kept::new(DESKTOP));
    let pinned = Kept::new(RUNNER).pinned();
    let relays: RelaysTo = Arc::new(move |_: &str| {
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    connector.clone(),
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            "builds/builds".to_owned(),
        ))
    });
    let a = Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .waiting_for_a_down_link(Duration::from_secs(30));
    let window = routed(Scope::LocalUi, a).await;
    window.relay_to("builds").await.unwrap();

    let began = std::time::Instant::now();
    for _ in 0..3 {
        let refused = tokio::time::timeout(PATIENCE, window.list())
            .await
            .expect("refused, not left waiting")
            .unwrap_err();
        assert_eq!(code(&refused), Some(session::LINK_STOPPED), "{refused}");
        assert_eq!(
            refused.refusal().map(|refusal| refusal.data().reason),
            Some(Some(session::RefusalReason::HostKeyChanged)),
            "{refused}"
        );
        assert!(refused.to_string().contains("another key"), "{refused}");
    }
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "a refusal does not wait the link's 30 seconds: {:?}",
        began.elapsed()
    );
    let asked = checks.load(std::sync::atomic::Ordering::SeqCst);
    assert!(asked <= 7, "the check was asked {asked} times");
}

/// **A window's name is held once on each runner** (#4248): its link to a draining runner and its
/// link to the pool's runner now share the one name it keeps, and a second link to either runner
/// under that name is refused while the first holds it.
#[tokio::test]
async fn one_name_is_held_once_on_each_runner() {
    let (a, _b) = a_desktop(Kept::pinned);
    let name = purlis_session_protocol::browsing::Secret::new("ef".repeat(16));
    let named_to = |runner: &'static str| {
        let (a, name) = (a.clone(), name.clone());
        async move {
            let link = routed(Scope::LocalUi, a).await;
            link.call(Command::NameWindow { name }).await.unwrap();
            let relayed = tokio::time::timeout(PATIENCE, link.relay_to(runner))
                .await
                .unwrap();
            (link, relayed)
        }
    };
    let held = |relayed: &Result<Option<String>, CallError>| {
        relayed
            .as_ref()
            .err()
            .is_some_and(|why| code(why) == Some(session::NOT_ALLOWED))
    };

    let (_old, relayed) = named_to("builds/old").await;
    relayed.expect("the draining runner takes the name");
    let (_now, relayed) = named_to("builds").await;
    relayed.expect("the pool's runner takes it too");

    let (_again, relayed) = named_to("builds").await;
    assert!(held(&relayed), "{relayed:?}");
    let (_again, relayed) = named_to("builds/old").await;
    assert!(held(&relayed), "{relayed:?}");
}

/// A connector whose connection never comes and never fails: a link that stays Linking.
#[derive(Clone)]
struct Hangs;

impl Connector for Hangs {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        Box::pin(futures::future::pending())
    }
}

/// **A start that cannot finish is stopped, and says which step it was stuck on** (#7187): the
/// limit is three minutes in the host, and a test holds it to a moment.
#[tokio::test]
async fn a_start_that_takes_too_long_is_stopped_naming_the_step_it_was_stuck_on() {
    let (desktop, runner) = (Arc::new(Kept::new(DESKTOP)), Arc::new(Kept::new(RUNNER)));
    let pinned = runner.pinned();
    let relays: RelaysTo = Arc::new(move |name: &str| {
        let (desktop, pinned) = (Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    Hangs,
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            format!("{name}/{name}"),
        ))
    });
    let host = Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .waiting_for_a_down_link(PATIENCE)
        .starting_within(Duration::from_millis(300));
    let window = routed(Scope::LocalUi, host).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let start =
        session::StartProgram::of("01J9PRJCT00000000000000000", session::ProgramKind::Shell);
    let began = std::time::Instant::now();
    let refused = tokio::time::timeout(PATIENCE, window.start_program(start))
        .await
        .expect("the start is answered, not left hanging")
        .expect_err("a start that cannot finish is refused");
    assert!(began.elapsed() >= Duration::from_millis(300));
    // Still linking, so nothing was sent on: it did not start (#3833).
    assert_eq!(code(&refused), Some(session::NOT_STARTED));
    let said = refused.to_string();
    assert!(said.contains("300 milliseconds"), "{said}");
    assert!(said.contains("linking to the runner"), "{said}");
}

/// A runner whose start takes `0` to compose: it began, and answers after the desktop gave up.
struct SlowEcho(Duration);

impl Compose for SlowEcho {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        std::thread::sleep(self.0);
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// **A start that gave up does not leave its chat on the runner** (#7187, the steward's decision
/// 2): the runner began the program, the three minutes ran out before it answered, and the
/// window was told the start failed. The desktop's host closes what it began there, so no chat
/// the window never heard of is left running on the runner.
#[tokio::test]
async fn a_start_given_up_on_is_closed_on_the_runner_if_it_began_after_all() {
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    const PROGRAM: &str = "01J9PROGRAM000000000000000";
    let b = Hosting::running_with(SlowEcho(Duration::from_millis(900)), StandIns::default());
    let (a, b) = a_desktop_over(b, Kept::pinned, Arc::new(|| {}));
    let a = a
        .waiting_for_a_down_link(PATIENCE)
        .starting_within(Duration::from_millis(300));
    let window = routed(Scope::LocalUi, a).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let folder = tempfile::tempdir().expect("a folder for the project");
    window
        .hold_project(PROJECT, &folder.path().to_string_lossy())
        .await
        .expect("held");
    let mut start = session::StartProgram::of(PROJECT, session::ProgramKind::Shell);
    start.program = Some(PROGRAM.into());
    let refused = window
        .start_program(start)
        .await
        .expect_err("the start was given up on");
    // It reached the runner, so it may have run: not answered, never not started (#3833).
    assert_eq!(code(&refused), Some(session::NOT_ANSWERED), "{refused}");
    // It began there all the same: the runner answers late, and the program is closed.
    let there = straight(b).await;
    there
        .hold_project(PROJECT, &folder.path().to_string_lossy())
        .await
        .expect("held there too");
    let began = std::time::Instant::now();
    let mut seen = false;
    loop {
        let held = there
            .programs_of(PROJECT)
            .await
            .expect("the runner answers");
        seen |= !held.is_empty();
        if seen && held.is_empty() {
            break;
        }
        assert!(
            began.elapsed() < PATIENCE,
            "the runner began it ({seen}) and a program the window never heard of is left: {held:?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// **A hold gets the start's three minutes too** (#7187): a hold on a link that never comes up
/// used to wait out its own 30 seconds, uncapped, and the start another 30 after it. It is refused
/// at the start's limit, naming the step.
#[tokio::test]
async fn a_hold_on_a_link_that_never_comes_up_is_stopped_at_the_starts_limit() {
    let (desktop, runner) = (Arc::new(Kept::new(DESKTOP)), Arc::new(Kept::new(RUNNER)));
    let pinned = runner.pinned();
    let relays: RelaysTo = Arc::new(move |name: &str| {
        let (desktop, pinned) = (Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                keep_linked(
                    Hangs,
                    Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    Liveness::default(),
                )
            }) as Keep,
            format!("{name}/{name}"),
        ))
    });
    let host = Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .waiting_for_a_down_link(PATIENCE)
        .starting_within(Duration::from_millis(300));
    let window = routed(Scope::LocalUi, host).await;
    tokio::time::timeout(PATIENCE, window.relay_to("builds"))
        .await
        .unwrap()
        .expect("relayed");
    let began = std::time::Instant::now();
    let refused = tokio::time::timeout(
        PATIENCE,
        window.hold_project("01J9PRJCT00000000000000000", ""),
    )
    .await
    .expect("the hold is answered, not left waiting its own wait")
    .expect_err("a hold on a link that cannot come up is refused");
    assert!(began.elapsed() < PATIENCE, "it ended at the start's limit");
    assert_eq!(code(&refused), Some(session::NOT_STARTED));
    assert!(
        refused.to_string().contains("300 milliseconds"),
        "{refused}"
    );
}

/// **A hold and its start share one budget** (#7187): the start has what the hold left, and a
/// budget that ran out is not carried to a start made later.
#[tokio::test]
async fn a_hold_and_its_start_share_one_budget() {
    let routed = Routed::new(Hosting::running_with(Echo, StandIns::default()));
    let within = Duration::from_millis(400);
    let first = routed.start_budget(within);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        routed.start_budget(within),
        first,
        "the start has the hold's"
    );
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        routed.start_budget(within) > first,
        "a spent one is not carried on"
    );
}

/// **A cluster's vouch wait is not cut by the start's limit** (#7187, #4403): the person set how
/// long to wait for the cluster to vouch for the runner, and the three minutes begin once that
/// wait ends. Here the limit is 300 ms and the runner is vouched for after about 1.75 s.
#[tokio::test]
async fn a_start_waiting_for_the_cluster_to_vouch_is_not_cut_short_by_the_starts_limit() {
    let host = a_desktop_whose_runner_comes_back(3, not_vouched_yet, waiting(Some(PATIENCE)))
        .starting_within(Duration::from_millis(300));
    let began = std::time::Instant::now();
    let (held, started) = refused_a_hold_and_a_start(host).await;
    assert!(
        began.elapsed() > Duration::from_millis(300),
        "it waited past the limit"
    );
    assert_ne!(held.as_deref(), Some(session::NOT_STARTED), "the hold");
    assert_ne!(started.as_deref(), Some(session::NOT_STARTED), "the start");
}

/// A runner whose start says it began, then takes `1` to compose: it is out on the link until
/// long after the desktop's limit.
struct BeginsSlowly(Arc<tokio::sync::Notify>, Duration);

impl Compose for BeginsSlowly {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        self.0.notify_one();
        std::thread::sleep(self.1);
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// A desktop whose links to the runner the test tells by hand (#3833): each time the relay takes
/// links, what tells them is handed to the test, with a real link up to `b` it may tell.
struct ToldByHand {
    a: Hosting,
    /// What tells each set of links the relay takes, in order.
    handed: tokio::sync::mpsc::UnboundedReceiver<tokio::sync::mpsc::Sender<hostlink::Linked>>,
    /// Real links to `b`, kept here so each stays up whatever the relay is told.
    real: hostlink::Links,
    /// Real links to a runner that answers nothing, likewise.
    silent: hostlink::Links,
}

/// A runner's host that answers nothing it is asked: what is carried over to it never ends.
#[derive(Clone)]
struct AnswersNothing;

impl session::Host for AnswersNothing {
    async fn call(&self, _command: Command, _peer: &session::Peer) -> Result<Answer, Refusal> {
        std::future::pending().await
    }

    async fn subscribe(
        &self,
        _since: session::Since,
        _peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, Refusal> {
        std::future::pending().await
    }
}

/// [`ToTheRunner`], each connection answered by [`AnswersNothing`].
#[derive(Clone)]
struct ToASilentRunner {
    runner: Arc<Kept>,
    desktop: Pinned,
}

impl Connector for ToASilentRunner {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        let this = self.clone();
        Box::pin(async move {
            let (a, b) = duplex(256 * 1024);
            tokio::spawn(async move {
                if let Ok(answered) = hostlink::answer(
                    b,
                    Handshake::THIS_BUILD,
                    &this.runner.identity(),
                    &this.desktop,
                    Liveness::default(),
                )
                .await
                {
                    let _ = session::serve(answered.link, AnswersNothing, None).await;
                }
            });
            Ok(a)
        })
    }
}

fn a_desktop_told_by_hand(b: Hosting) -> ToldByHand {
    let (desktop, runner) = (Arc::new(Kept::new(DESKTOP)), Arc::new(Kept::new(RUNNER)));
    let real = keep_linked(
        ToTheRunner {
            b,
            runner: Arc::clone(&runner),
            desktop: desktop.pinned(),
        },
        Handshake::THIS_BUILD,
        desktop.identity(),
        runner.pinned(),
        Liveness::default(),
    );
    let silent = keep_linked(
        ToASilentRunner {
            runner: Arc::clone(&runner),
            desktop: desktop.pinned(),
        },
        Handshake::THIS_BUILD,
        desktop.identity(),
        runner.pinned(),
        Liveness::default(),
    );
    let (hand, handed) = tokio::sync::mpsc::unbounded_channel();
    let relays: RelaysTo = Arc::new(move |name: &str| {
        let hand = hand.clone();
        Ok((
            Arc::new(move || {
                let (tell, told) = tokio::sync::mpsc::channel(8);
                let _ = hand.send(tell);
                hostlink::Links::told_by(told)
            }) as Keep,
            format!("{name}/{name}"),
        ))
    });
    let a = Hosting::running_with(Echo, StandIns::default())
        .relaying_with(relays)
        .waiting_for_a_down_link(PATIENCE)
        .starting_within(Duration::from_millis(400));
    ToldByHand {
        a,
        handed,
        real,
        silent,
    }
}

/// The window's link to `told`'s desktop, relayed to `builds` over a real link to the runner,
/// holding the project; and what tells that link's standing.
async fn relayed_and_held(
    told: &mut ToldByHand,
    folder: &std::path::Path,
) -> (Client, tokio::sync::mpsc::Sender<hostlink::Linked>) {
    let window = routed(Scope::LocalUi, told.a.clone()).await;
    window.relay_to("builds").await.expect("relayed");
    let path = folder.to_string_lossy().into_owned();
    let held = window.hold_project(PROJECT_OF_A_START, &path);
    let up = async {
        let tell = told.handed.recv().await.expect("the relay takes links");
        let Some(hostlink::Linked::Up(link)) = told.real.next().await else {
            panic!("the real link comes up");
        };
        tell.send(hostlink::Linked::Up(link)).await.unwrap();
        tell
    };
    let (held, tell) = tokio::time::timeout(PATIENCE, async { tokio::join!(held, up) })
        .await
        .expect("held in time");
    held.expect("held on the runner");
    (window, tell)
}

const PROJECT_OF_A_START: &str = "01J9PRJCT00000000000000000";

/// **A start sent on, whose link is then said to be down, is not answered when its limit
/// ends** (#3833): it reached the runner, so it may have run there; that the link stood down
/// as the limit ended says nothing of whether it was sent.
#[tokio::test]
async fn a_start_sent_on_whose_link_then_goes_down_is_not_answered_when_its_limit_ends() {
    let reached = Arc::new(tokio::sync::Notify::new());
    let b = Hosting::running_with(
        BeginsSlowly(Arc::clone(&reached), Duration::from_secs(2)),
        StandIns::default(),
    );
    let mut told = a_desktop_told_by_hand(b);
    let folder = tempfile::tempdir().unwrap();
    let (window, tell) = relayed_and_held(&mut told, folder.path()).await;

    let start = window.start_program(session::StartProgram::of(
        PROJECT_OF_A_START,
        session::ProgramKind::Shell,
    ));
    let goes_down = async {
        reached.notified().await;
        tell.send(hostlink::Linked::Down(hostlink::Down::because(
            "said down by the test",
        )))
        .await
        .unwrap();
    };
    let (refused, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(start, goes_down) })
        .await
        .expect("the start is answered at its limit");

    let refused = refused.expect_err("given up on at its limit");
    assert_eq!(code(&refused), Some(session::NOT_ANSWERED), "{refused}");
}

/// **A start sent on, whose relay then stands linking, is not answered when its limit ends**
/// (#3833): its link went down and the next is still being carried over to as the limit ends, but
/// the start went out on the link before, so it may have run there.
#[tokio::test]
async fn a_start_sent_on_whose_relay_then_stands_linking_is_not_answered_when_its_limit_ends() {
    let reached = Arc::new(tokio::sync::Notify::new());
    let b = Hosting::running_with(
        BeginsSlowly(Arc::clone(&reached), Duration::from_secs(2)),
        StandIns::default(),
    );
    let mut told = a_desktop_told_by_hand(b);
    let folder = tempfile::tempdir().unwrap();
    let (window, tell) = relayed_and_held(&mut told, folder.path()).await;

    let start = window.start_program(session::StartProgram::of(
        PROJECT_OF_A_START,
        session::ProgramKind::Shell,
    ));
    let stands_linking = async {
        reached.notified().await;
        tell.send(hostlink::Linked::Down(hostlink::Down::because(
            "said down by the test",
        )))
        .await
        .unwrap();
        // The next link comes up, and the held project is carried over to a runner that never
        // answers: the relay stands linking from here on.
        let Some(hostlink::Linked::Up(next)) = told.silent.next().await else {
            panic!("the silent runner's link comes up");
        };
        tell.send(hostlink::Linked::Up(next)).await.unwrap();
        tell
    };
    let (refused, _tell) =
        tokio::time::timeout(PATIENCE, async { tokio::join!(start, stands_linking) })
            .await
            .expect("the start is answered at its limit");

    let refused = refused.expect_err("given up on at its limit");
    assert!(
        refused.to_string().contains("while linking to the runner"),
        "{refused}"
    );
    assert_eq!(code(&refused), Some(session::NOT_ANSWERED), "{refused}");
}
