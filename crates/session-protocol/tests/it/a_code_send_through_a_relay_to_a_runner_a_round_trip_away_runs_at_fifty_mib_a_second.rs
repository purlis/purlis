// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A code send to a pool's runner is not held to one window a round trip** (#9627): a 256 MiB
//! bundle from the window, through its host's relay, to a runner whose link has a real round trip
//! of 50 ms, arrives at 50 MiB/s or better.
//!
//! **Why 50 ms.** The local Docker pool's carrier is `docker exec … purlis bridge`. A 256 MiB send
//! over it ran at about 4.5 MiB/s on CI (B2's rows, 2026-12-12), what a 256 KiB window gives once
//! every 55 ms or so; over SSH with netem's 40 ms each way it ran at 2.2 MiB/s. Yamux grows a
//! stream's window towards the link's bandwidth-delay product only within the room the connection
//! leaves it, and while that room was nil every stream stayed at 256 KiB: here, 4.7 MiB/s.
//!
//! **Real time, on purpose.** Yamux measures the round trip with its own clock, so tokio's paused
//! clock (`common::netsim`) cannot stand in. The bar sits far from both sides of it: the fixed
//! window gives about a tenth of it, and the grown window over twice it (about 120 MiB/s, debug,
//! on a loaded machine). It runs with the cores to itself on CI (`.config/nextest.toml`).
//! The ends are the crate's own: the window's [`code::copy_moving`] and the runner's
//! [`code::copy_held_to`]; the relay joins its two streams as the host's does, with
//! `copy_bidirectional`.

use std::time::{Duration, Instant};

use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::code;
use purlis_session_protocol::link::{self, Link};
use purlis_session_protocol::steps::Moved;
use purlis_session_protocol::version::{Speaks, Version};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, duplex};
use tokio::sync::mpsc;

use crate::common::HELD;

/// The bundle: B2's generated size.
const BUNDLE: u64 = 256 * 1024 * 1024;

/// The runner's link, each way.
const ONE_WAY: Duration = Duration::from_millis(25);

/// The rate the send must reach (#9627's bar).
const AT_LEAST_MIB_A_SECOND: f64 = 50.0;

fn v1() -> Speaks {
    Speaks::new([Version { major: 1, minor: 0 }])
}

/// Two ends of a carrier that delivers each byte `one_way` after it was written, each way, at
/// any rate: a pipe a round trip long.
fn a_round_trip_apart(one_way: Duration) -> (DuplexStream, DuplexStream) {
    let (near, near_inside) = duplex(1 << 20);
    let (far, far_inside) = duplex(1 << 20);
    let (near_reads, near_writes) = tokio::io::split(near_inside);
    let (far_reads, far_writes) = tokio::io::split(far_inside);
    delay(near_reads, far_writes, one_way);
    delay(far_reads, near_writes, one_way);
    (near, far)
}

fn delay(
    mut from: impl AsyncRead + Unpin + Send + 'static,
    mut to: impl AsyncWrite + Unpin + Send + 'static,
    by: Duration,
) {
    let (on_the_wire, mut arriving) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        let mut piece = vec![0u8; 256 * 1024];
        while let Ok(read @ 1..) = from.read(&mut piece).await {
            let due = tokio::time::Instant::now() + by;
            if on_the_wire.send((due, piece[..read].to_vec())).is_err() {
                return;
            }
        }
    });
    tokio::spawn(async move {
        while let Some((due, bytes)) = arriving.recv().await {
            tokio::time::sleep_until(due).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    });
}

/// A client's link and its host's, over `io`'s two ends.
async fn linked(io: (DuplexStream, DuplexStream)) -> (Link, Link) {
    let (client, host) = tokio::join!(
        link::connect(io.0, v1(), Scope::LocalUi, HELD.of(Scope::LocalUi)),
        link::serve_any(io.1, v1(), &HELD)
    );
    (client.unwrap(), host.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_256_mib_send_through_the_relay_to_a_runner_50_ms_away_runs_at_fifty_mib_a_second() {
    // The window and its own host, on this machine; that host and the runner's, a round trip
    // apart. As in a take, each host opens the stream towards its client.
    let (mut window, windows_host) = linked(duplex(64 * 1024)).await;
    let (mut relay, runners_host) = linked(a_round_trip_apart(ONE_WAY)).await;

    let began = Instant::now();
    // The runner's host opens the code stream with its header, as for a take; the relay joins
    // it to one towards the window under the same header (`relay.rs`'s `join_code`).
    let header = code::Header { transfer: 1 };
    let mut runners_end = runners_host.opener().open().await.unwrap();
    runners_end.write_all(&header.to_bytes()).await.unwrap();
    let to_window = windows_host.opener();
    tokio::spawn(async move {
        let mut from_runner = relay.accept().await.unwrap();
        assert_eq!(from_runner.read_u8().await.unwrap(), code::CODE);
        let joined = code::Header::read_after_kind(&mut from_runner)
            .await
            .unwrap();
        let mut to_window = to_window.open().await.unwrap();
        to_window.write_all(&joined.to_bytes()).await.unwrap();
        let _ = tokio::io::copy_bidirectional(&mut from_runner, &mut to_window).await;
        drop((relay, windows_host));
    });
    let mut windows_end = window.accept().await.unwrap();
    assert_eq!(windows_end.read_u8().await.unwrap(), code::CODE);
    assert_eq!(
        code::Header::read_after_kind(&mut windows_end)
            .await
            .unwrap(),
        header
    );
    let moved = Moved::default();
    let counted = moved.clone();
    let sending = tokio::spawn(async move {
        let mut bundle = tokio::io::repeat(7).take(BUNDLE);
        let sent = code::copy_moving(
            &mut bundle,
            &mut windows_end,
            BUNDLE,
            code::STALLS_AFTER,
            &counted,
        )
        .await
        .unwrap();
        windows_end.shutdown().await.unwrap();
        drop(window);
        sent
    });

    // The send is given the time 50 MiB/s takes, and no more: at a fixed window it would take
    // about a minute.
    let most = Duration::from_secs_f64((BUNDLE >> 20) as f64 / AT_LEAST_MIB_A_SECOND);
    let taken = tokio::time::timeout(
        most,
        code::copy_held_to(&mut runners_end, &mut tokio::io::sink(), BUNDLE),
    )
    .await;
    let took = began.elapsed();
    let taken = taken
        .unwrap_or_else(|_| {
            panic!(
                "256 MiB did not reach the runner in {most:?}, so slower than \
                 {AT_LEAST_MIB_A_SECOND} MiB/s: {} MiB had gone, {:.1} MiB/s",
                moved.bytes() >> 20,
                (moved.bytes() >> 20) as f64 / most.as_secs_f64()
            )
        })
        .unwrap();
    drop(runners_host);
    assert_eq!(taken, BUNDLE);
    assert_eq!(sending.await.unwrap(), BUNDLE);
    eprintln!(
        "256 MiB through the relay, 50 ms round trip: {took:?}, {:.0} MiB/s",
        (BUNDLE >> 20) as f64 / took.as_secs_f64()
    );
}
