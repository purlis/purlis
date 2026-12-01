// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use tokio::io::AsyncReadExt;

use super::*;

#[tokio::test]
async fn a_code_streams_header_is_its_kind_then_the_transfer_read_back_whole() {
    let header = Header {
        transfer: 0x0102_0304_0506_0708,
    };
    let bytes = header.to_bytes();
    assert_eq!(bytes[0], CODE);
    assert_ne!(
        CODE,
        crate::view::VIEW,
        "a code stream is never read as a view"
    );
    let mut rest = &bytes[1..];
    assert_eq!(Header::read_after_kind(&mut rest).await.unwrap(), header);
}

#[tokio::test]
async fn a_bundle_at_the_bound_is_taken_whole() {
    let bundle = vec![7u8; 64];
    let mut into = Vec::new();
    let copied = copy_held_to(&mut bundle.as_slice(), &mut into, 64)
        .await
        .unwrap();
    assert_eq!((copied, into), (64, bundle));
}

#[tokio::test]
async fn a_bundle_past_the_bound_is_refused_in_a_sentence() {
    let bundle = vec![7u8; 65];
    let mut into = Vec::new();
    let refused = copy_held_to(&mut bundle.as_slice(), &mut into, 64)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, Unread::TooLarge { most: 64 }),
        "{refused:?}"
    );
    assert!(
        refused.to_string().contains("larger than 64 bytes"),
        "{refused}"
    );
}

/// What a test's far end does with a send: reads `chunk` bytes every `every` until it has read
/// `stops_after`, then holds the stream open and reads nothing more.
async fn reads_slowly(
    mut far: tokio::io::DuplexStream,
    chunk: usize,
    every: Duration,
    stops_after: usize,
) -> Vec<u8> {
    let mut read = Vec::new();
    let mut buffer = vec![0u8; chunk];
    loop {
        if read.len() >= stops_after {
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(every).await;
        match far.read(&mut buffer).await {
            Ok(0) | Err(_) => return read,
            Ok(n) => read.extend_from_slice(&buffer[..n]),
        }
    }
}

/// **A send that keeps moving is never cut for its length** (#3070): a far end that takes a KiB
/// every 20 seconds, so the send runs past a start's three minutes, gets it all, with each byte
/// counted as it goes.
#[tokio::test(start_paused = true)]
async fn a_send_that_keeps_moving_outlives_a_starts_three_minutes() {
    let bundle = vec![7u8; 20 * 1024];
    let (mut near, far) = tokio::io::duplex(1024);
    let reader = tokio::spawn(reads_slowly(far, 1024, Duration::from_secs(20), usize::MAX));
    let moved = Moved::default();
    let began = tokio::time::Instant::now();

    let copied = copy_moving(
        &mut bundle.as_slice(),
        &mut near,
        64 * 1024,
        STALLS_AFTER,
        &moved,
    )
    .await
    .expect("a send that keeps moving is not given up");
    drop(near);

    assert!(
        began.elapsed() > Duration::from_secs(180),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(copied, 20 * 1024);
    assert_eq!(moved.bytes(), 20 * 1024);
    assert_eq!(reader.await.unwrap(), bundle);
}

/// **A send where nothing moves for [`STALLS_AFTER`] ends, named stalled** (#3070): its far end
/// holds the stream open and reads no more, and the send says so in a sentence with how far it
/// got, half a minute after the last byte moved, never at the end of the send's whole time.
#[tokio::test(start_paused = true)]
async fn a_send_where_nothing_moves_for_the_stall_bound_ends_stalled_naming_it() {
    let bundle = vec![7u8; 64 * 1024];
    let (mut near, far) = tokio::io::duplex(1024);
    let _reader = tokio::spawn(reads_slowly(far, 1024, Duration::from_secs(1), 4 * 1024));
    let moved = Moved::default();
    let began = tokio::time::Instant::now();

    let stalled = copy_moving(
        &mut bundle.as_slice(),
        &mut near,
        1024 * 1024,
        STALLS_AFTER,
        &moved,
    )
    .await
    .expect_err("a send where nothing moves ends");

    assert!(matches!(stalled, Unread::Stalled { .. }), "{stalled:?}");
    let said = stalled.to_string();
    assert!(said.contains("stalled"), "{said}");
    assert!(said.contains("30 seconds"), "{said}");
    let took = began.elapsed();
    assert!(
        took >= STALLS_AFTER && took < STALLS_AFTER + Duration::from_secs(10),
        "{took:?}"
    );
    // What the far end took, and the duplex's own buffer, and nothing past them.
    assert!(
        (4 * 1024..=6 * 1024).contains(&moved.bytes()),
        "{}",
        moved.bytes()
    );
}

/// **A send whose input stops giving bytes is stalled too** (#3070): a bundle read from a file
/// that hangs is no better than a far end that does.
#[tokio::test(start_paused = true)]
async fn a_send_whose_input_gives_nothing_ends_stalled() {
    let (_held_open, mut input) = tokio::io::duplex(1024);
    let mut into = Vec::new();

    let stalled = copy_moving(&mut input, &mut into, 1024, STALLS_AFTER, &Moved::default())
        .await
        .expect_err("an input that gives nothing ends");

    assert!(matches!(stalled, Unread::Stalled { .. }), "{stalled:?}");
}

/// **What moves is held to its bound as [`copy_held_to`] holds it.**
#[tokio::test]
async fn a_moving_send_past_its_bound_is_refused_too_large() {
    let bundle = vec![7u8; 65];
    let mut into = Vec::new();
    let refused = copy_moving(
        &mut bundle.as_slice(),
        &mut into,
        64,
        STALLS_AFTER,
        &Moved::default(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(refused, Unread::TooLarge { most: 64 }),
        "{refused:?}"
    );
}
