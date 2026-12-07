// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The dialing host keeps its link to another host up: it links again on its own when the link
//! ends, and links anew ahead of a limit on a stream's life. A link renewed ahead of its limit
//! ends once whoever reads the kept link has moved to the new one ([`Links::moved`]), or once
//! the ping's deadline has passed, so what was in flight on it is answered first.

use std::time::Duration;

use futures::future::BoxFuture;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use super::{Handshake, Identity, Liveness, Pinned, channel::Ends, connect_kept};
use crate::link::Link;

/// How a dialing host reaches the other host's link: a connector (ADR 0078 §2), whose every
/// connection is a new byte stream to it.
pub trait Connector: Send + Sync + 'static {
    type Io: AsyncRead + AsyncWrite + Unpin + Send + 'static;

    /// A new connection, or why there is none.
    fn connect(&self) -> BoxFuture<'static, std::io::Result<Self::Io>>;
}

/// What happens to a kept link, in order.
pub enum Linked {
    /// A link is up: the session protocol on it, from its start. A link that was up before,
    /// renewed ahead of its limit, ends once the reader says it has moved to this one
    /// ([`Links::moved`]), or after [`Liveness::deadline`] at the latest. Boxed: a link is
    /// large, and a word of why is small.
    Up(Box<Link>),
    /// The link is down, or did not come up, and why: the host is linking again.
    Down(Down),
}

/// Why a kept link is down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Down {
    /// In words a person reads.
    pub why: String,
    /// The host at the far end answered with another key than the one pinned at its pairing
    /// (#2679): it is refused on every try, so it is not linked again until the person removes
    /// it and adds it anew.
    pub key_changed: bool,
    /// The far end is gone for good (#4149): a Docker runner whose container Docker no longer
    /// lists, removed outside purlis. The kept link is not tried again; a new one is taken only
    /// when something asks for it, and its check says so again.
    pub gone: bool,
    /// The far end answers, but refuses (#7187): its sign-in, its Docker or its forwarding
    /// fails, and trying again on a timer would only be told the same. The kept link is not
    /// tried again on its own; a new one is taken when something asks for it, and Check pool
    /// says what changed. Not a changed key, which is its own stop ([`Down::key_changed`]).
    pub refused: bool,
    /// The machine the far end is reached through presents another host key, CA or engine than
    /// the one pinned (#7187, Host key changed): a security stop, its own state. It is never
    /// tried again on its own; the person says it is all right in the pool's settings.
    pub host_key_changed: bool,
}

impl Down {
    /// Whether the kept link is not tried again on its own: a changed key, a far end gone for
    /// good, or one that answers and refuses (#7187). What waiting would mend, none of them is.
    #[must_use]
    pub fn stops_retrying(&self) -> bool {
        self.key_changed || self.ends_its_links()
    }

    /// Whether the kept link ends with this: a far end gone for good, one that answers and
    /// refuses, or one with another host key, CA or engine (#7187). A changed key does not: its
    /// link goes on trying after each pause, so it comes back should the far end's key return,
    /// though no command waits for it ([`Down::stops_retrying`]).
    #[must_use]
    pub fn ends_its_links(&self) -> bool {
        self.gone || self.refused || self.host_key_changed
    }

    /// Down for `why`, with the same key at the far end, as far as anyone knows.
    pub fn because(why: impl Into<String>) -> Down {
        Down {
            why: why.into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        }
    }
}

impl std::fmt::Display for Down {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

/// **A connector's refusal of a far end whose key is no longer the one pinned at its pairing**
/// (#3292), in words a person reads: a connector's `connect` that fails with this, inside its
/// [`std::io::Error`], is told as a [`Down`] whose key changed, as a handshake answered with
/// another key is. A cluster runner's connector refuses so when its operator no longer vouches
/// for the key it was paired with.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct KeyNoLongerHeld(pub String);

/// **A connector's refusal of a far end that is gone for good** (#4149), in words a person
/// reads: a connector's `connect` that fails with this, inside its [`std::io::Error`], is told as
/// a [`Down`] that is [`Down::gone`], and the kept link ends there rather than trying again. A
/// Docker runner's connector refuses so when Docker no longer lists the runner's container.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct FarEndGone(pub String);

/// **A connector's refusal by a far end that answers** (#7187), in words a person reads: a
/// connector's `connect` that fails with this, inside its [`std::io::Error`], is told as a
/// [`Down`] that is [`Down::refused`], and the kept link ends there rather than trying again.
/// A Docker pool's connector refuses so where its machine answers but the sign-in, the engine
/// or the forward fails.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct FarEndRefused(pub String);

/// **A connector's refusal by a machine whose host key, CA or engine is no longer the pinned
/// one** (#7187), in words a person reads: told as a [`Down`] that is [`Down::host_key_changed`],
/// its own state, which is never tried again on its own. A Docker pool's connector refuses so
/// where its forward finds the pin no longer holds.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct FarEndHostKeyChanged(pub String);

/// **Where a kept link stands now** (#7865): what the window's status bar and `purlis pool status`
/// say, read from the link itself rather than from its log. Typed throughout: nothing here is a
/// host, a user, a path or the far end's own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// A link is up.
    pub up: bool,
    /// The tries since the link was last up that failed; `0` while it is up.
    pub attempt: u32,
    /// Why the last try failed, or why the last link ended; `None` while it is up.
    pub cause: Option<crate::steps::Cause>,
    /// When the next try is due, where one is: none while it is up, and none once it has stopped
    /// trying on its own ([`Down::ends_its_links`]). Try now makes it sooner.
    pub next_try: Option<Instant>,
    /// The last dial's steps, each child before the step it is inside, `link_dial` last: a renewal
    /// that failed while the link stayed up among them.
    pub last_dial: Vec<crate::steps::Took>,
    /// The round trip the link's last answered ping measured, while it is up.
    pub rtt: Option<Duration>,
}

impl Status {
    /// **Whether the link stopped trying on its own** ([`Down::ends_its_links`]): down, for a
    /// cause, with no next try. Its status is the last word on it after the link has ended.
    #[must_use]
    pub fn stopped(&self) -> bool {
        !self.up && self.cause.is_some() && self.next_try.is_none()
    }

    /// How long until the next try, from now, where one is due.
    #[must_use]
    pub fn next_try_in(&self) -> Option<Duration> {
        self.next_try
            .map(|at| at.saturating_duration_since(Instant::now()))
    }
}

/// A kept link's [`Linked`]s. Dropping it lets the link go.
pub struct Links {
    told: mpsc::Receiver<Linked>,
    /// Wakes a pause between tries, so the next try is now ([`Links::try_now`]).
    wake: std::sync::Arc<tokio::sync::Notify>,
    /// How many links have been read up.
    ups: u64,
    /// How many of them the reader has moved to.
    moved: watch::Sender<u64>,
    /// What else Try now does before it wakes the pause (#7187): a connector's own memory of
    /// why its last try failed is let go of, so the try is made, not answered from memory.
    on_try_now: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    /// Where it stands now ([`Links::status`]).
    status: watch::Receiver<Status>,
}

impl Links {
    /// **Where the kept link stands**, now and as it changes (#7865).
    #[must_use]
    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// What happened next, or `None` once the link has been let go of.
    pub async fn next(&mut self) -> Option<Linked> {
        let linked = self.told.recv().await;
        if let Some(Linked::Up(_)) = &linked {
            self.ups += 1;
        }
        linked
    }

    /// The reader has moved what it does to the last link it was told is up: the link that
    /// was up before it, renewed ahead of its limit, ends now rather than at the deadline.
    pub fn moved(&self) {
        self.moved.send_replace(self.ups);
    }

    /// **Try now** (#7134): a link that is down is tried again at once, rather than once the
    /// pause between tries has passed. A try under way finishes first; one asked for while a
    /// link is up skips the first pause after it next goes down.
    pub fn try_now(&self) {
        if let Some(on_try_now) = &self.on_try_now {
            on_try_now();
        }
        self.wake.notify_one();
    }

    /// **Links told by hand, through `told`, not dialled** (#3833): what a test that must say
    /// when a link is up, down or ended, apart from the link itself, takes them from. Dropping
    /// the sender ends them.
    #[must_use]
    pub fn told_by(told: mpsc::Receiver<Linked>) -> Links {
        Links {
            told,
            wake: std::sync::Arc::default(),
            ups: 0,
            moved: watch::channel(0).0,
            on_try_now: None,
            status: watch::channel(Status::default()).1,
        }
    }

    /// These links, with `on_try_now` run first each time Try now is pressed (#7187).
    #[must_use]
    pub fn with_try_now(mut self, on_try_now: impl Fn() + Send + Sync + 'static) -> Links {
        self.on_try_now = Some(std::sync::Arc::new(on_try_now));
        self
    }
}

/// The typed cause a `link_dial` line says for `down` (#7864), `otherwise` where its flags say
/// none: never its words, which may name a host.
fn cause_of(down: &Down, otherwise: crate::steps::Cause) -> crate::steps::Cause {
    use crate::steps::Cause;
    if down.host_key_changed {
        Cause::HostKeyChanged
    } else if down.key_changed {
        Cause::KeyChanged
    } else if down.gone {
        Cause::Gone
    } else if down.refused {
        Cause::Refused
    } else {
        otherwise
    }
}

/// The first pause before linking again after a link would not come up; it doubles with each
/// try that fails, up to [`MOST_PAUSE`].
pub const FIRST_PAUSE: Duration = Duration::from_millis(250);

/// The longest pause between tries.
pub const MOST_PAUSE: Duration = Duration::from_secs(30);

/// Keep a link to `answering`, the host pinned at pairing, through `connector`, as `ours`:
/// link now, again whenever the link ends, and anew every [`Liveness::renew_after`]. Each
/// link that comes up, and each time one is down, is told in order on the returned [`Links`].
pub fn keep_linked<C: Connector>(
    connector: C,
    handshake: Handshake,
    ours: Identity,
    answering: Pinned,
    liveness: Liveness,
) -> Links {
    let (tell, told) = mpsc::channel(4);
    let (moved, moved_to) = watch::channel(0);
    let (report, status) = watch::channel(Status::default());
    let wake = std::sync::Arc::new(tokio::sync::Notify::new());
    let woken = std::sync::Arc::clone(&wake);
    // The steps the caller is inside, so a link made for a step names it (`steps`, #7182): a step
    // that has ended is named no more, so one kept past it, linking again, is inside nothing.
    // The Start it was made for is named by its first dial alone, and only while that Start
    // still runs (#7864, #7927): every redial, whether the link dropped or never came up, is for
    // no Start, and joins no Start's lines; so is a first dial after the Start was cancelled.
    let made_for = crate::steps::current();
    tokio::spawn(made_for.clone().without_start().future(async move {
        let mut ups: u64 = 0;
        // Each try since the link was last up, for its `link_dial` line (#7864).
        let tries = std::sync::atomic::AtomicU32::new(0);
        let dialled = std::sync::atomic::AtomicBool::new(false);
        // Why the last try failed, for the status once the loop knows it is down.
        let last_cause = std::sync::Mutex::new(None);
        let report = &report;
        let last_cause = &last_cause;
        let dial = || async {
            let attempt = tries.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let times = crate::steps::Times::default();
            // The dial's steps, said once its own line is: a renewal's too.
            let say_dialed = |cause: Option<crate::steps::Cause>| {
                if let Ok(mut last) = last_cause.lock() {
                    *last = cause;
                }
                report.send_modify(|status| status.last_dial = times.taken());
            };
            let begun = || {
                crate::steps::begin(crate::steps::Name::LinkDial)
                    .attempt(attempt)
                    .timed(&times)
            };
            let mut step = if dialled.swap(true, std::sync::atomic::Ordering::Relaxed) {
                begun()
            } else {
                made_for.run(begun)
            };
            // The connector's steps and the handshake's are inside the dial: a sum of the rows with
            // no parent counts each try once.
            let inside = step.context();
            let io = inside
                .clone()
                .future(connector.connect())
                .await
                .map_err(|why| Down {
                    // A connector's own check that the far end's key is no longer the one
                    // it was paired with (a cluster runner's, #3292) is a changed key too.
                    key_changed: why
                        .get_ref()
                        .is_some_and(|inner| inner.is::<KeyNoLongerHeld>()),
                    gone: why.get_ref().is_some_and(|inner| inner.is::<FarEndGone>()),
                    refused: why
                        .get_ref()
                        .is_some_and(|inner| inner.is::<FarEndRefused>()),
                    host_key_changed: why
                        .get_ref()
                        .is_some_and(|inner| inner.is::<FarEndHostKeyChanged>()),
                    why: format!("the connector did not connect: {why}"),
                });
            let io = match io {
                Ok(io) => io,
                Err(down) => {
                    let cause = cause_of(&down, crate::steps::Cause::Unreachable);
                    step.found(cause);
                    drop(step);
                    say_dialed(Some(cause));
                    return Err(down);
                }
            };
            let linked = inside
                .future(connect_kept(io, handshake, &ours, &answering, liveness))
                .await;
            let handshake_cause = match &linked {
                Err(super::LinkRefused::TimedOut) => crate::steps::Cause::TimedOut,
                _ => crate::steps::Cause::Handshake,
            };
            let linked = linked.map_err(|why| Down {
                key_changed: matches!(why, super::LinkRefused::NotThePinnedHost { .. }),
                gone: false,
                refused: false,
                host_key_changed: false,
                why: why.to_string(),
            });
            match &linked {
                Ok(_) => {
                    tries.store(0, std::sync::atomic::Ordering::Relaxed);
                    step.done();
                    say_dialed(None);
                }
                Err(down) => {
                    let cause = cause_of(down, handshake_cause);
                    step.found(cause);
                    drop(step);
                    say_dialed(Some(cause));
                }
            }
            linked
        };
        let mut pause = FIRST_PAUSE;
        loop {
            let (link, mut ends) = match dial().await {
                Ok(linked) => linked,
                Err(why) => {
                    // A far end gone for good, or one that answers and refuses (#7187), is said
                    // once, and the kept link ends.
                    let stops = why.ends_its_links();
                    let cause = last_cause.lock().ok().and_then(|cause| *cause);
                    report.send_modify(|status| {
                        status.up = false;
                        status.attempt = tries.load(std::sync::atomic::Ordering::Relaxed);
                        status.cause = cause;
                        status.next_try = (!stops).then(|| Instant::now() + pause);
                        status.rtt = None;
                    });
                    if tell.send(Linked::Down(why)).await.is_err() || stops {
                        return;
                    }
                    tokio::select! {
                        () = tokio::time::sleep(pause) => {}
                        () = woken.notified() => {}
                        // Let go of during the pause: nothing more is said of it.
                        () = tell.closed() => return,
                    }
                    pause = (pause * 2).min(MOST_PAUSE);
                    continue;
                }
            };
            pause = FIRST_PAUSE;
            report.send_modify(|status| {
                status.up = true;
                status.attempt = 0;
                status.cause = None;
                status.next_try = None;
                status.rtt = None;
            });
            if tell.send(Linked::Up(Box::new(link))).await.is_err() {
                ends.retire.abort();
                return;
            }
            ups += 1;
            let Some(why) = hold(
                &dial,
                &tell,
                &mut ends,
                liveness,
                &mut ups,
                moved_to.clone(),
                report,
            )
            .await
            else {
                ends.retire.abort();
                return;
            };
            // It dials again at once: connecting, not failing.
            report.send_modify(|status| {
                status.up = false;
                status.cause = None;
                status.next_try = None;
                status.rtt = None;
            });
            if tell.send(Linked::Down(Down::because(why))).await.is_err() {
                return;
            }
        }
    }));
    Links {
        told,
        wake,
        ups: 0,
        moved,
        on_try_now: None,
        status,
    }
}

/// Hold a link that is up until it ends, renewing it ahead of its limit; `None` once nobody
/// listens. A renewal that fails keeps the link it would have replaced, and tries again after a
/// pause. A renewal that comes up ends the link it replaces once the reader has moved to the
/// new one (`moved_to` reaches its count in `ups`), or after the ping's deadline.
async fn hold<F, Fut>(
    dial: &F,
    tell: &mpsc::Sender<Linked>,
    ends: &mut Ends,
    liveness: Liveness,
    ups: &mut u64,
    mut moved_to: watch::Receiver<u64>,
    report: &watch::Sender<Status>,
) -> Option<String>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<(Link, Ends), Down>>,
{
    let mut renew_at = liveness.renew_after.map(|after| Instant::now() + after);
    let mut pause = FIRST_PAUSE;
    loop {
        let renewal = async {
            match renew_at {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            why = &mut ends.ended => {
                return Some(why.unwrap_or_else(|_| "the link was ended".to_owned()));
            }
            () = tell.closed() => return None,
            Ok(()) = ends.rtt.changed() => {
                let rtt = *ends.rtt.borrow_and_update();
                report.send_modify(|status| status.rtt = rtt);
            }
            () = renewal => match dial().await {
                Ok((link, renewed)) => {
                    tell.send(Linked::Up(Box::new(link))).await.ok()?;
                    *ups += 1;
                    let this = *ups;
                    let replaced = std::mem::replace(ends, renewed);
                    tokio::select! {
                        _ = moved_to.wait_for(|moved| *moved >= this) => {}
                        () = tokio::time::sleep(liveness.deadline) => {}
                        () = tell.closed() => {}
                    }
                    replaced.retire.abort();
                    pause = FIRST_PAUSE;
                    renew_at = liveness.renew_after.map(|after| Instant::now() + after);
                }
                Err(_) => {
                    renew_at = Some(Instant::now() + pause);
                    pause = (pause * 2).min(MOST_PAUSE);
                }
            },
        }
    }
}
