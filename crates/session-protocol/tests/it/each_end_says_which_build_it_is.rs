// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each end of a link says which build of purlis it is as the two agree on a version, and reads
//! the other's (#10478). An end from before it was said still links, and is told apart by saying
//! none; and nothing an end says there has a link refused.

use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link::{self, Link};
use purlis_session_protocol::session::{self, Client};
use purlis_session_protocol::version::{Build, Speaks, Version, answer, offer};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

fn build(version: &str, commit: Option<&str>) -> Build {
    Build {
        version: version.into(),
        commit: commit.map(str::to_owned),
    }
}

async fn linked(client: Speaks, host: Speaks) -> (Link, Link) {
    let (a, b) = duplex(64 * 1024);
    let (client, host) = tokio::join!(
        link::connect(a, client, Scope::LocalUi, HELD.of(Scope::LocalUi)),
        link::serve_any(b, host, &HELD)
    );
    (client.unwrap(), host.unwrap())
}

#[tokio::test]
async fn each_end_reads_the_others_build() {
    let window = build("0.5.3", Some("2fd6bb42533c1ad9c36aa90ab29b34dabb0ed9b5"));
    let host = build("0.5.2-dev.41", None);

    let (a, b) = linked(
        session::speaks().of_build(window.clone()),
        session::speaks().of_build(host.clone()),
    )
    .await;

    assert_eq!(a.build(), Some(&host), "what the window reads");
    assert_eq!(b.build(), Some(&window), "what the host reads");
    assert_eq!(Client::new(a).0.build(), Some(&host));
}

#[tokio::test]
async fn an_end_that_says_no_build_is_told_apart_and_still_linked_to() {
    let ours = build("0.5.3", None);

    let (a, b) = linked(session::speaks().of_build(ours.clone()), session::speaks()).await;

    assert_eq!(a.build(), None, "the host says none");
    assert_eq!(b.build(), Some(&ours));
    assert_eq!(a.version(), session::VERSION);
}

#[test]
fn a_build_reads_as_its_version_and_the_start_of_its_commit() {
    assert_eq!(
        build("0.5.3", Some("2fd6bb42533c1ad9c36aa90ab29b34dabb0ed9b5")).to_string(),
        "0.5.3 (2fd6bb4253)"
    );
    assert_eq!(build("0.5.3", None).to_string(), "0.5.3");
}

/// Writes `message` as an opening message is framed.
async fn opens_with(end: &mut DuplexStream, message: &Value) {
    let body = serde_json::to_vec(message).unwrap();
    end.write_all(purlis_session_protocol::version::MAGIC)
        .await
        .unwrap();
    end.write_all(&(body.len() as u16).to_be_bytes())
        .await
        .unwrap();
    end.write_all(&body).await.unwrap();
}

/// The opening message the other end wrote.
async fn opening(end: &mut DuplexStream) -> Value {
    let mut head = vec![0u8; purlis_session_protocol::version::MAGIC.len() + 2];
    end.read_exact(&mut head).await.unwrap();
    let long = u16::from_be_bytes([head[head.len() - 2], head[head.len() - 1]]);
    let mut body = vec![0u8; long.into()];
    end.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

const V: Version = Version { major: 1, minor: 4 };

/// What a build from before the field reads and writes: the versions, and the one agreed on, at
/// the same places as ever, with the build beside them for an end that knows it.
#[tokio::test]
async fn the_build_is_beside_what_an_older_build_reads() {
    let ours = Speaks::new([V]).of_build(build("0.5.3", Some("2fd6bb4253")));

    let (a, mut b) = duplex(64 * 1024);
    let (client, hello) = tokio::join!(offer(a, &ours), async {
        let hello = opening(&mut b).await;
        opens_with(&mut b, &json!({"accept": {"major": 1, "minor": 4}})).await;
        hello
    });
    assert_eq!(client.unwrap().0, V, "an older host is linked to");
    assert_eq!(
        hello,
        json!({
            "versions": [{"major": 1, "minor": 4}],
            "build": {"version": "0.5.3", "commit": "2fd6bb4253"},
        })
    );

    let (mut a, b) = duplex(64 * 1024);
    let (host, accepted) = tokio::join!(answer(b, &ours), async {
        opens_with(&mut a, &json!({"versions": [{"major": 1, "minor": 2}]})).await;
        opening(&mut a).await
    });
    assert_eq!(host.unwrap().0, Version { major: 1, minor: 2 });
    assert_eq!(
        accepted,
        json!({"accept": {
            "major": 1,
            "minor": 2,
            "build": {"version": "0.5.3", "commit": "2fd6bb4253"},
        }})
    );
}

/// A build is said for people and for choosing a host: one that does not read as a build is as
/// none, so no build of purlis can ever lock another out by how it names itself.
#[tokio::test]
async fn a_build_that_does_not_read_is_as_none_and_never_refuses_the_link() {
    for said in [
        json!("0.5.3"),
        json!({"commit": "2fd6bb4253"}),
        json!({"version": ""}),
        json!({"version": "0.5.3\nforged line"}),
        json!({"version": "9".repeat(Build::MOST_BYTES + 1)}),
        json!({"version": "0.5.3", "commit": "\u{1b}[2J"}),
    ] {
        let (mut a, b) = duplex(64 * 1024);
        let host = tokio::spawn(link::serve_any(b, session::speaks(), &HELD));
        opens_with(
            &mut a,
            &json!({"versions": [session::VERSION], "build": said}),
        )
        .await;
        let accepted = opening(&mut a).await;
        assert!(accepted.get("accept").is_some(), "{said}: {accepted}");
        host.abort();
    }
}
