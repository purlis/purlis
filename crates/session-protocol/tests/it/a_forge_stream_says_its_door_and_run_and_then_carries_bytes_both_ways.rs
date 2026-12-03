// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's chat forwards a forge call on a stream of its own** (1.106, #8734, ADR 0128 as
//! amended 2026-12-03): the runner opens it, says which door the chat's connection came in by
//! and the run it is of, and then carries the connection's bytes both ways, untouched. The
//! window tells it from a view's stream and a code stream by its kind.

use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::forge::{Door, Header};
use purlis_session_protocol::link;
use purlis_session_protocol::session;
use purlis_session_protocol::view::{Opened, Viewer};
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

use crate::common::HELD;

async fn linked() -> (link::Link, link::Link) {
    let (a, b) = duplex(64 * 1024);
    let (window, runner) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    (window.unwrap(), runner.unwrap())
}

#[tokio::test]
async fn a_forge_stream_is_told_by_its_door_and_run_and_carries_the_connection_both_ways() {
    let (mut window, mut runner) = linked().await;
    for (door, run) in [
        (Door::Plain, "01JC0RUN0000000000000000A1"),
        (Door::Connect, "01JC0RUN0000000000000000B2"),
    ] {
        let header = Header::new(door, run).expect("a run id is a header");
        let mut opened = runner.open().await.unwrap();
        opened.write_all(&header.to_bytes()).await.unwrap();
        opened
            .write_all(b"GET /user HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        opened.flush().await.unwrap();

        let accepted = window.accept().await.unwrap();
        let Ok(Opened::Forge(said, mut stream)) = Viewer::default().accept_any(accepted).await
        else {
            panic!("a forge stream is told as one");
        };
        assert_eq!((said.door(), said.run()), (door, run));
        let mut request = [0u8; 22];
        stream.read_exact(&mut request).await.unwrap();
        assert_eq!(&request, b"GET /user HTTP/1.1\r\n\r\n");

        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        stream.flush().await.unwrap();
        let mut answer = [0u8; 19];
        opened.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer, b"HTTP/1.1 200 OK\r\n\r\n");
    }
}

#[test]
fn a_run_that_is_empty_too_long_or_not_plain_letters_and_digits_makes_no_header() {
    for run in [
        "",
        &"a".repeat(Header::MOST_RUN_BYTES + 1),
        "../run",
        "run id",
        "run\n",
    ] {
        assert!(Header::new(Door::Plain, run).is_none(), "{run:?}");
    }
    assert!(Header::new(Door::Plain, &"a".repeat(Header::MOST_RUN_BYTES)).is_some());
}

#[tokio::test]
async fn a_forge_stream_whose_door_or_run_is_not_one_is_refused() {
    use purlis_session_protocol::forge::FORGE;
    for bad in [
        // A door that is none.
        vec![FORGE, 9, 1, b'r'],
        // A run of no bytes.
        vec![FORGE, 0, 0],
        // A run that is not letters and digits.
        vec![FORGE, 1, 3, b'a', b'/', b'b'],
    ] {
        let (mut window, mut runner) = linked().await;
        let mut opened = runner.open().await.unwrap();
        opened.write_all(&bad).await.unwrap();
        opened.flush().await.unwrap();
        let accepted = window.accept().await.unwrap();
        assert!(
            Viewer::default().accept_any(accepted).await.is_err(),
            "{bad:?}"
        );
    }
}
