// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether the cluster enforces network policies**, as a runner finds it: two ports on the
//! operator's own pod, used for nothing else. A runner's egress lets it reach [`ALLOWED_PORT`]
//! ([`egress_policy`]) and no policy names [`FORBIDDEN_PORT`]; the chart's ingress lets runner
//! namespaces reach both, so only the runner's own egress tells them apart. The desktop runs the
//! try in its own runner and judges it (`purlis_core::networktry`).
//!
//! Each port takes a connection and closes it at once: nothing is sent, read or logged of it.
//!
//! A Pool's status says which operator pod answers, and its address ([`said_of`]): only where the
//! address is in a range upstream's default policy leaves out ([`LEFT_OUT_UPSTREAM`]). At any
//! other address a try would tell nothing.

use crate::mint::limits::{AtMostEvery, PerSource, SourceSlot, plain};
use crate::resources::NetworkTry;
use k8s_openapi::api::networking::v1::NetworkPolicy;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The port a runner's egress policy names.
pub const ALLOWED_PORT: u16 = 8444;

/// The port no egress policy names.
pub const FORBIDDEN_PORT: u16 = 8445;

/// The NetworkPolicy the operator makes in each runner namespace: the way out to
/// [`ALLOWED_PORT`] of its own pod, and nothing else.
pub const EGRESS_POLICY: &str = "purlis-network-try";

/// The variables the chart tells the operator its own pod by.
pub const POD_UID_VAR: &str = "PURLIS_POD_UID";
pub const POD_IP_VAR: &str = "PURLIS_POD_IP";

/// **The ranges upstream's default policy leaves out of what a runner's template allows**
/// (agent-sandbox v1.0.6), each as its address and prefix length. The kind run holds them to the
/// policy the pinned controller makes; moving the pin moves them.
pub const LEFT_OUT_UPSTREAM: &[(&str, u32)] = &[
    ("10.0.0.0", 8),
    ("172.16.0.0", 12),
    ("192.168.0.0", 16),
    ("fc00::", 7),
];

/// The most connections held at once over both ports, [`crate::mint::limits::MOST_FROM_ONE_SOURCE`]
/// of them from one address; one more is dropped as it is taken.
pub const CONNECTIONS: usize = 16;

/// How long closing one may take.
const CLOSED_WITHIN: Duration = Duration::from_secs(2);

/// How often full ports are said in the log at most.
const SAID_EVERY: Duration = Duration::from_secs(60);

/// How long a failed accept is waited on before the next.
const ACCEPT_AGAIN: Duration = Duration::from_millis(500);

/// **How many connections both ports hold at once**: [`CONNECTIONS`] in all, and
/// [`crate::mint::limits::MOST_FROM_ONE_SOURCE`] from one address.
pub struct Room {
    open: Arc<Semaphore>,
    per_source: Arc<PerSource>,
}

/// One connection [`Room`] let in, given back as it is dropped.
pub struct Held {
    _source: SourceSlot,
    _permit: OwnedSemaphorePermit,
}

impl Default for Room {
    fn default() -> Room {
        Room {
            open: Arc::new(Semaphore::new(CONNECTIONS)),
            per_source: Arc::new(PerSource::default()),
        }
    }
}

impl Room {
    /// Room for one more connection from `from`, or `None` where there is none.
    pub fn admit(&self, from: IpAddr) -> Option<Held> {
        Some(Held {
            _source: self.per_source.admit(from)?,
            _permit: self.open.clone().try_acquire_owned().ok()?,
        })
    }
}

/// Both ports, bound.
pub struct Ports {
    allowed: TcpListener,
    forbidden: TcpListener,
}

async fn bound(port: u16) -> std::io::Result<TcpListener> {
    match TcpListener::bind(("::", port)).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(("0.0.0.0", port)).await,
    }
}

impl Ports {
    /// Both ports or neither: one nothing listens on would look like one a policy forbids.
    pub async fn bind(allowed: u16, forbidden: u16) -> std::io::Result<Ports> {
        Ok(Ports {
            allowed: bound(allowed).await?,
            forbidden: bound(forbidden).await?,
        })
    }

    /// The numbers bound, the allowed one first.
    pub fn numbers(&self) -> std::io::Result<(u16, u16)> {
        Ok((
            self.allowed.local_addr()?.port(),
            self.forbidden.local_addr()?.port(),
        ))
    }

    /// Takes and closes connections on both, until the process ends.
    pub async fn serve(self) {
        let room = Room::default();
        let said_full = AtMostEvery::new(SAID_EVERY);
        loop {
            let taken = tokio::select! {
                taken = self.allowed.accept() => taken,
                taken = self.forbidden.accept() => taken,
            };
            let Ok((stream, from)) = taken else {
                tokio::time::sleep(ACCEPT_AGAIN).await;
                continue;
            };
            let Some(held) = room.admit(from.ip()) else {
                if said_full.due(Instant::now()) {
                    tracing::warn!("the network try ports are full: connections are being dropped");
                }
                continue;
            };
            tokio::spawn(async move {
                let _held = held;
                close(stream).await;
            });
        }
    }
}

async fn close(mut stream: TcpStream) {
    let _ = tokio::time::timeout(CLOSED_WITHIN, stream.shutdown()).await;
}

/// **Serves both ports in a task of their own**, so a runner that keeps them busy holds up nothing
/// else the operator does. Ports that cannot be served are said once: a try then tells nothing,
/// and the operator goes on.
pub fn start() {
    tokio::spawn(async {
        match Ports::bind(ALLOWED_PORT, FORBIDDEN_PORT).await {
            Ok(ports) => {
                tracing::info!(
                    allowed = ALLOWED_PORT,
                    forbidden = FORBIDDEN_PORT,
                    "serving the network try ports"
                );
                ports.serve().await;
            }
            Err(why) => tracing::error!(
                %why,
                "the network try ports are not served: purlis can't say whether network policies are enforced"
            ),
        }
    });
}

/// The NetworkPolicy that lets the pods of the runner namespace `namespace` reach
/// [`ALLOWED_PORT`] of the operator's pod, in `operator_namespace`, and nothing else. The policy on
/// runner namespaces holds the operator to exactly this.
pub fn egress_policy(namespace: &str, operator_namespace: &str) -> NetworkPolicy {
    crate::mint::way_out(EGRESS_POLICY, namespace, operator_namespace, ALLOWED_PORT)
}

/// Whether `address` is in one of [`LEFT_OUT_UPSTREAM`].
fn left_out_upstream(address: IpAddr) -> bool {
    LEFT_OUT_UPSTREAM
        .iter()
        .any(|(range, length)| match (range.parse::<IpAddr>(), address) {
            (Ok(IpAddr::V4(range)), IpAddr::V4(address)) => {
                (u32::from(range) ^ u32::from(address)) >> (32 - length) == 0
            }
            (Ok(IpAddr::V6(range)), IpAddr::V6(address)) => {
                (u128::from(range) ^ u128::from(address)) >> (128 - length) == 0
            }
            _ => false,
        })
}

/// **What a Pool's status says of the operator pod a try is made to**: its uid, and its address
/// where a try there would tell anything ([`LEFT_OUT_UPSTREAM`]). `None` for an operator not told
/// its own pod.
pub fn said_of(pod: Option<&str>, address: Option<&str>) -> Option<NetworkTry> {
    let pod = pod.filter(|pod| !pod.is_empty())?;
    let address = plain(address?.parse().ok()?);
    Some(NetworkTry {
        pod: pod.to_owned(),
        address: left_out_upstream(address).then(|| address.to_string()),
    })
}

/// [`said_of`], for this pod, as the chart's variables name it.
pub fn said_here() -> Option<NetworkTry> {
    let var = |name: &str| std::env::var(name).ok();
    said_of(var(POD_UID_VAR).as_deref(), var(POD_IP_VAR).as_deref())
}
