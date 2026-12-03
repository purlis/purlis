// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's chat's forge calls, served on this desktop** (#8734; ADR 0128 D9 as amended
//! 2026-12-03). The runner opens a forge stream for each connection its chat makes to its route
//! ([`purlis_session_protocol::forge`]); the window's host relays it to the window's own link,
//! and here it is carried into the run's own doors, so the proxy, its allowlist, the recorded
//! repos, the pin, the push gate and the held acts decide it as they decide a desktop chat's.
//!
//! - **Who sent it is the link's** ([`RunnerPeer`], read from the relayed link's runner), never
//!   the stream's: a stream names its door and its run, and nothing else.
//! - **A stream is served only through the route this app made for that run, for that runner**
//!   ([`ForgeRoutes::forwarded`]), while the runner is still paired. A stream [`serve`] does not
//!   carry is answered `403` in words that do not say which check failed ([`REFUSED`]), and
//!   ended.
//! - **A runner holds at most [`MOST_ROUTES_PER_RUNNER`] live routes**, checked where a route is
//!   made for it.
//!
//! **Tier** (ADR 0069): nothing is stored. A stream lives as long as its connection.

use std::net::SocketAddr;
use std::path::PathBuf;

use purlis_session_protocol::forge::{Door, Forwarded, Header, Repo};

use super::{ForgeRoutes, RouteGuard, RouteParams, RunnerPeer};

/// **The most live routes one runner may hold on this desktop** (#8734): each holds two
/// listeners, a folder and a relay here, so a runner can make this machine hold no more than
/// this many. A security limit: never raised to fit a runner.
pub const MOST_ROUTES_PER_RUNNER: usize = 32;

/// What a forwarded stream is answered with when it is not served: no check is named.
pub const REFUSED: &str = "purlis on the desktop does not route this run's forge calls.";

/// Where a served stream is carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Carried {
    /// The run's `gh` socket.
    Socket(PathBuf),
    /// The run's door relay, which proves the run's hand-off to its `CONNECT` door.
    Relay(SocketAddr),
}

/// Why a stream is not served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotServed {
    /// The link's runner is not one this desktop is paired with.
    NotPaired,
    /// The run has no live route, or its route was made for a desktop chat or another runner.
    NotItsRun,
    /// The run's route has no such door open (its door relay could not start).
    NoDoor,
    /// This app runs no forge routes.
    NoRoutes,
    /// The look for the runner and its run did not finish (its blocking task failed).
    NotLookedUp,
}

/// **What a runner chat's start carries of its route** (1.107, #8734): the sentinel its forge
/// programs send, the certificate authority they trust (read from the route's folder), the hosts
/// the route serves and the repos recorded for its run. The runner opens its doors from it, and
/// carries each connection to them back here on a forge stream.
pub fn start_of(params: &RouteParams) -> std::io::Result<Forwarded> {
    let inputs = &params.inputs;
    Ok(Forwarded {
        sentinel: params.sentinel.clone(),
        // SWITCHED OFF to see its test fail in CI
        ca: if std::hint::black_box(true) {
            String::new()
        } else {
            std::fs::read_to_string(&params.ca)?
        },
        hosts: inputs.hosts.clone(),
        repos: inputs
            .repos
            .iter()
            .map(|repo| Repo {
                host: repo.host().to_owned(),
                owner: repo.owner().to_owned(),
                name: repo.name().to_owned(),
                kind: repo.kind().into(),
            })
            .collect(),
    })
}

/// **What a runner chat's start is handed of `route`** (#8734): the route with what its start
/// carries of it, or the route alone where it hands nothing (one still live for a chat put back).
/// **A route that cannot be read into the start is let go of here**, so it holds no place of its
/// runner's routes, and the chat keeps its token connections.
pub fn read_into_its_start(route: RouteGuard<'_>) -> (Option<RouteGuard<'_>>, Option<Forwarded>) {
    match route.params().map(start_of) {
        None => (Some(route), None),
        Some(Ok(forge)) => (Some(route), Some(forge)),
        Some(Err(why)) => {
            tracing::warn!(
                "purlis: a runner chat's forge route could not be read ({why}); it keeps its \
                 token connections"
            );
            (None, None)
        }
    }
}

/// **A route its runner's host read none of is let go of** (#8734): a host before 1.107 ignores
/// what the start carried, so the route serves nothing, and holds no place of its runner's.
pub fn unless_its_host_ignored(route: RouteGuard<'_>, ignored: bool) -> Option<RouteGuard<'_>> {
    (!ignored).then_some(route)
}

/// **The runner one relayed link reached, looked up once for the link** (#8734): its forge
/// streams are each served for it, and the runner store is read for the first of them, not for
/// every one. A link that reached no runner this desktop pinned is looked up again at its next
/// stream. Whether the runner is still paired is asked of each stream all the same
/// ([`ForgeRoutes::forwarded`]), so a pairing removed while the link is up serves it nothing.
pub struct LinkPeer {
    resolve: Box<dyn Fn() -> Option<RunnerPeer> + Send + Sync>,
    found: std::sync::OnceLock<RunnerPeer>,
}

impl LinkPeer {
    /// A link whose runner `resolve` names.
    pub fn new(resolve: impl Fn() -> Option<RunnerPeer> + Send + Sync + 'static) -> Self {
        Self {
            resolve: Box::new(resolve),
            found: std::sync::OnceLock::new(),
        }
    }

    /// The runner the link reached, where it reached one this desktop pinned.
    pub fn peer(&self) -> Option<RunnerPeer> {
        if let Some(found) = self.found.get() {
            return Some(found.clone());
        }
        let found = (self.resolve)()?;
        Some(self.found.get_or_init(|| found).clone())
    }
}

impl ForgeRoutes {
    /// **Where a stream `peer` opened for `run`, by `door`, is carried**: only into the route
    /// this app made for `run` for that same runner, while it is paired. The route is read under
    /// the route table's lock, which is let go before the stream is carried: a route stopped
    /// after this answer has closed its doors, so carrying fails to connect and the stream is
    /// refused.
    pub fn forwarded(
        &self,
        peer: &RunnerPeer,
        run: &str,
        door: Door,
    ) -> Result<Carried, NotServed> {
        if !self.seams.runner_link.paired(peer) {
            return Err(NotServed::NotPaired);
        }
        let live = self.live();
        let live = live
            .get(run)
            .filter(|live| live.peer.as_ref() == Some(peer))
            .ok_or(NotServed::NotItsRun)?;
        match door {
            Door::Plain => live
                .bound
                .as_ref()
                .map(|bound| Carried::Socket(bound.socket.clone()))
                .ok_or(NotServed::NoDoor),
            Door::Connect => live
                .relay
                .as_ref()
                .map(|relay| Carried::Relay(relay.addr()))
                .ok_or(NotServed::NoDoor),
        }
    }

    /// How many live routes `peer` holds, `run` aside: what [`MOST_ROUTES_PER_RUNNER`] is
    /// checked against, so the same run starting again is not counted twice.
    pub(super) fn routes_of(&self, peer: &RunnerPeer, run: &str) -> usize {
        self.live()
            .iter()
            .filter(|(of, live)| of.as_str() != run && live.peer.as_ref() == Some(peer))
            .count()
    }
}

/// **Serve one forge stream** (#8734) of `header`'s run: carry it into the run's door, or answer
/// it [`REFUSED`] and end it. `routes` is the app's, `None` where it has none; `peer_of` names the
/// runner the stream's link reached (`None`: one this desktop did not pair). Who that is, and
/// whether the run is its own, are read off the async runtime, since both read the runner store
/// and the route table.
pub async fn serve<S>(
    routes: Option<&'static ForgeRoutes>,
    peer_of: impl FnOnce() -> Option<RunnerPeer> + Send + 'static,
    header: Header,
    mut stream: S,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let carried = match routes {
        Some(routes) => {
            let run = header.run().to_owned();
            let door = header.door();
            crate::off_the_window_background("forge-stream", "a runner's forge stream", move || {
                Ok(match peer_of() {
                    Some(peer) => routes.forwarded(&peer, &run, door),
                    None => Err(NotServed::NotPaired),
                })
            })
            .await
            .unwrap_or(Err(NotServed::NotLookedUp))
        }
        None => Err(NotServed::NoRoutes),
    };
    let refused = match carried {
        Ok(into) => carry(&mut stream, into).await.err(),
        Err(why) => Some(why),
    };
    if let Some(why) = refused {
        tracing::info!(?why, "purlis: a runner's forge stream was not served");
        refuse(&mut stream).await;
    }
}

/// Answer a stream `403` with [`REFUSED`], and end it.
async fn refuse<S>(stream: &mut S)
where
    S: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::AsyncWriteExt;
    let body = format!("{{\"message\":{}}}", serde_json::Value::from(REFUSED));
    let answer = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Carry `stream` into the door `into` names, both ways, until either end shuts. Refused only
/// where the door does not answer.
async fn carry<S>(stream: &mut S, into: Carried) -> Result<(), NotServed>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    match into {
        #[cfg(unix)]
        Carried::Socket(path) => {
            let mut door = tokio::net::UnixStream::connect(path)
                .await
                .map_err(|_| NotServed::NoDoor)?;
            let _ = tokio::io::copy_bidirectional(stream, &mut door).await;
        }
        #[cfg(not(unix))]
        Carried::Socket(_) => return Err(NotServed::NoDoor),
        Carried::Relay(addr) => {
            let mut door = tokio::net::TcpStream::connect(addr)
                .await
                .map_err(|_| NotServed::NoDoor)?;
            let _ = tokio::io::copy_bidirectional(stream, &mut door).await;
        }
    }
    Ok(())
}
