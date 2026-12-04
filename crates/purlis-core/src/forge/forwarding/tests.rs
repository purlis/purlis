// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use purlis_session_protocol::forge::{Door, Opens};

use super::*;
use crate::sandbox::egress::handoff::{self, Secret};

/// An [`Opens`] whose far ends the test holds, as the window would: each stream opened is told
/// with its door.
fn window() -> (Opens, mpsc::Receiver<(Door, UnixStream)>) {
    let (tell, told) = mpsc::channel();
    let opens: Opens = std::sync::Arc::new(move |door| {
        let (near, far) = UnixStream::pair()?;
        let _ = tell.send((door, far));
        Ok(near)
    });
    (opens, told)
}

/// An [`Opens`] that opens nothing, as a host whose link has gone.
fn no_window() -> Opens {
    std::sync::Arc::new(|_| Err(std::io::Error::other("the link has ended")))
}

fn served() -> Served {
    Served {
        handoff: Secret::random().unwrap(),
        hosts: vec!["github.com".to_owned()],
    }
}

/// What a peer sends until it ends its side.
fn all_of(mut stream: UnixStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut read = String::new();
    let _ = stream.read_to_string(&mut read);
    read
}

/// A head read whole off `stream`, up to its blank line.
fn head_of(stream: &mut UnixStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        assert_eq!(
            stream.read(&mut byte).unwrap(),
            1,
            "the head ended early: {head:?}"
        );
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

/// A client of the `CONNECT` door, served on a thread of its own; the test holds the client's end.
fn connected(served: Served, opens: Opens) -> UnixStream {
    let (client, door) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serve_connect(door, &served, &opens, &a_place()));
    client
}

/// An answer's JSON body saying `said`.
fn body(said: &str) -> String {
    format!("{{\"message\":{}}}", serde_json::Value::from(said))
}

/// A place of doors of its own.
fn a_place() -> Slot {
    Slots::default().take().expect("a place")
}

#[test]
fn a_connection_to_gh_s_socket_is_carried_on_a_plain_stream_both_ways() {
    let (opens, told) = window();
    let (mut client, door) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serve_plain(door, &opens, &a_place()));
    client
        .write_all(b"GET /user HTTP/1.1\r\nHost: api.github.com\r\n\r\n")
        .unwrap();

    let (door, mut far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(door, Door::Plain);
    let mut request = [0u8; 44];
    far.read_exact(&mut request).unwrap();
    assert_eq!(
        &request[..],
        b"GET /user HTTP/1.1\r\nHost: api.github.com\r\n\r\n"
    );
    far.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
        .unwrap();
    drop(far);
    assert_eq!(
        all_of(client),
        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"
    );
}

#[test]
fn a_connection_to_gh_s_socket_with_no_window_to_reach_is_answered_502() {
    let (client, door) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serve_plain(door, &no_window(), &a_place()));
    let mut client = client;
    client
        .write_all(b"GET /user HTTP/1.1\r\nHost: api.github.com\r\n\r\n")
        .unwrap();
    let answer = all_of(client);
    assert!(answer.starts_with("HTTP/1.1 502 "), "{answer}");
}

#[test]
fn a_proven_connect_to_a_served_host_reaches_the_window_as_a_plain_connect_and_its_answer_is_proved()
 {
    let served = served();
    let handoff = served.handoff.clone();
    let (opens, told) = window();
    let mut client = connected(served, opens);
    let (proof, nonce) = handoff.ask("github.com", 443).unwrap();
    write!(
        client,
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();

    let (door, mut far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(door, Door::Connect);
    // The window is sent the CONNECT alone: no proof of the runner's secret crosses the link.
    assert_eq!(
        head_of(&mut far),
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n"
    );
    far.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .unwrap();

    let answer = head_of(&mut client);
    assert!(
        answer.starts_with("HTTP/1.1 200 Connection Established\r\n"),
        "{answer}"
    );
    let said = handoff::header_of(&answer, handoff::REPLY_HEADER).expect("the door proves itself");
    assert!(handoff.answers(&nonce, said));

    client.write_all(b"\x16\x03\x01tls").unwrap();
    let mut hello = [0u8; 6];
    far.read_exact(&mut hello).unwrap();
    assert_eq!(&hello, b"\x16\x03\x01tls");
    far.write_all(b"back").unwrap();
    drop(far);
    assert_eq!(all_of(client), "back");
}

#[test]
fn a_connect_without_the_runs_proof_is_refused_407_and_reaches_no_window() {
    let served = served();
    let handoff = served.handoff.clone();
    let (opens, told) = window();
    // No proof, then a proof made for another target.
    let (other, _) = handoff.ask("gitlab.com", 443).unwrap();
    for proof_line in [String::new(), format!("{}: {other}\r\n", handoff::HEADER)] {
        let mut client = connected(served.clone(), opens.clone());
        write!(
            client,
            "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n{proof_line}\r\n"
        )
        .unwrap();
        let answer = all_of(client);
        assert!(answer.starts_with("HTTP/1.1 407 "), "{answer}");
        assert!(
            answer.ends_with(&body(crate::sandbox::egress::NOT_ITS_PROXY)),
            "{answer}"
        );
        assert!(
            handoff::header_of(&answer, handoff::REPLY_HEADER).is_none(),
            "{answer}"
        );
    }
    assert!(
        told.recv_timeout(Duration::from_millis(200)).is_err(),
        "no stream was opened"
    );
}

#[test]
fn a_proven_connect_to_a_host_the_route_does_not_serve_is_refused_403_and_reaches_no_window() {
    let served = served();
    let handoff = served.handoff.clone();
    let (opens, told) = window();
    let mut client = connected(served, opens);
    let (proof, nonce) = handoff.ask("example.com", 443).unwrap();
    write!(
        client,
        "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();
    let answer = all_of(client);
    assert!(answer.starts_with("HTTP/1.1 403 "), "{answer}");
    assert!(
        answer.ends_with(&body(crate::sandbox::egress::NOT_A_FORGE_OF_ITS_REPOS)),
        "{answer}"
    );
    let said = handoff::header_of(&answer, handoff::REPLY_HEADER).expect("the door proves itself");
    assert!(handoff.answers(&nonce, said));
    assert!(
        told.recv_timeout(Duration::from_millis(200)).is_err(),
        "no stream was opened"
    );
}

#[test]
fn the_windows_refusal_of_a_connect_reaches_the_chat_whole_and_proved() {
    let served = served();
    let handoff = served.handoff.clone();
    let (opens, told) = window();
    let mut client = connected(served, opens);
    let (proof, nonce) = handoff.ask("github.com", 443).unwrap();
    write!(
        client,
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();
    let (_, mut far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    let _ = head_of(&mut far);
    let body = r#"{"message":"purlis on the desktop does not route this run's forge calls."}"#;
    write!(
        far,
        "HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    drop(far);
    let answer = all_of(client);
    assert!(answer.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{answer}");
    assert!(answer.ends_with(body), "{answer}");
    let said = handoff::header_of(&answer, handoff::REPLY_HEADER).expect("the door proves itself");
    assert!(handoff.answers(&nonce, said));
}

#[test]
fn a_proven_connect_with_no_window_to_reach_is_answered_502_and_proved() {
    let served = served();
    let handoff = served.handoff.clone();
    let mut client = connected(served, no_window());
    let (proof, nonce) = handoff.ask("github.com", 443).unwrap();
    write!(
        client,
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();
    let answer = all_of(client);
    assert!(answer.starts_with("HTTP/1.1 502 "), "{answer}");
    let said = handoff::header_of(&answer, handoff::REPLY_HEADER).expect("the door proves itself");
    assert!(handoff.answers(&nonce, said));
}

#[test]
fn the_doors_hold_at_most_their_cap_of_connections_and_a_connection_that_ends_gives_its_place_back()
{
    let slots = Slots::default();
    let held: Vec<_> = (0..MOST_CONNECTIONS)
        .map(|_| slots.take().expect("a place"))
        .collect();
    assert!(slots.take().is_none(), "one over the cap");
    drop(held);
    assert!(slots.take().is_some(), "places come back");
}

#[test]
fn the_repos_a_start_carries_are_the_wirings_and_one_it_cannot_name_refuses_the_route() {
    use purlis_session_protocol::forge::{Repo, RepoKind};
    let repo = |host: &str, owner: &str, name: &str, kind| Repo {
        host: host.into(),
        owner: owner.into(),
        name: name.into(),
        kind,
    };
    let named = repos_of(&[
        repo("GitHub.com", "purlis", "purlis", RepoKind::GitHub),
        repo("gitlab.example", "group/sub", "tool", RepoKind::GitLab),
    ])
    .expect("both are named");
    assert_eq!(named.len(), 2);
    assert!(named[0].is_url("https://github.com/purlis/purlis"));
    assert_eq!(named[0].kind(), crate::forgewire::ForgeKind::GitHub);
    assert!(named[1].is_url("https://gitlab.example/group/sub/tool"));
    assert_eq!(named[1].kind(), crate::forgewire::ForgeKind::GitLab);
    for bad in [
        repo("github.com", "group/sub", "tool", RepoKind::GitHub),
        repo("github.com", "..", "tool", RepoKind::GitHub),
        repo("github.com", "purlis", "", RepoKind::GitHub),
    ] {
        assert!(repos_of(std::slice::from_ref(&bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn a_request_that_is_not_one_or_not_a_connect_is_answered_400_or_405_and_reaches_no_window() {
    for (sent, status) in [
        ("nonsense\r\n\r\n", "400 "),
        ("GET /user HTTP/1.1\r\nHost: github.com\r\n\r\n", "405 "),
    ] {
        let (opens, told) = window();
        let mut client = connected(served(), opens);
        client.write_all(sent.as_bytes()).unwrap();
        let answer = all_of(client);
        assert!(
            answer.starts_with(&format!("HTTP/1.1 {status}")),
            "{sent:?}: {answer}"
        );
        assert!(
            handoff::header_of(&answer, handoff::REPLY_HEADER).is_none(),
            "nothing proves the door to a connection that proved nothing: {answer}"
        );
        assert!(told.try_recv().is_err(), "no stream opened for {sent:?}");
    }
}

#[test]
fn a_head_sent_a_byte_at_a_time_is_given_up_on_at_one_deadline_for_the_whole_head() {
    let (mut door, mut client) = UnixStream::pair().unwrap();
    std::thread::spawn(move || {
        for _ in 0..40 {
            if client.write_all(b"C").is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let began = std::time::Instant::now();

    let head = read_head_within(&mut door, Duration::from_millis(300));

    assert_eq!(head, Err(HeadEnd::Unread));
    assert!(
        began.elapsed() < Duration::from_millis(1500),
        "given up at its deadline, not once the sender stopped: {:?}",
        began.elapsed()
    );
}

#[test]
fn doors_that_go_end_the_connections_they_still_carry() {
    let (opens, told) = window();
    let slots = Slots::default();
    let (client, door) = UnixStream::pair().unwrap();
    let slot = slots.take().expect("a place");
    std::thread::spawn(move || serve_plain(door, &opens, &slot));
    (&client)
        .write_all(b"GET /user HTTP/1.1\r\nHost: api.github.com\r\n\r\n")
        .unwrap();
    let (_, far) = told
        .recv_timeout(Duration::from_secs(5))
        .expect("a stream to the window");

    slots.end_all();

    // Neither the chat nor the window is left holding the connection.
    assert!(ended(client), "the chat's side ends");
    assert!(ended(far), "the window's side ends");
}

/// Whether `stream`'s peer ended it within a few seconds: an end read, not a wait that ran out.
fn ended(mut stream: UnixStream) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut rest = Vec::new();
    stream.read_to_end(&mut rest).is_ok()
}

#[test]
fn a_head_past_its_most_is_answered_400_and_reaches_no_window() {
    let (opens, told) = window();
    let mut client = connected(served(), opens);
    let long = format!(
        "CONNECT github.com:443 HTTP/1.1\r\nX-Pad: {}",
        "a".repeat(MOST_HEAD)
    );
    let _ = client.write_all(long.as_bytes());

    let answer = all_of(client);

    assert!(answer.starts_with("HTTP/1.1 400 "), "{answer}");
    assert!(told.try_recv().is_err(), "no stream opened");
}

#[test]
fn a_connect_to_port_zero_is_proved_by_nothing_and_refused_407_as_the_desktops_door_refuses_it() {
    let served = served();
    let handoff = served.handoff.clone();
    let (opens, told) = window();
    let mut client = connected(served, opens);
    let (proof, _) = handoff.ask("github.com", 0).unwrap();
    write!(
        client,
        "CONNECT github.com:0 HTTP/1.1\r\nHost: github.com:0\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();

    let answer = all_of(client);

    assert!(answer.starts_with("HTTP/1.1 407 "), "{answer}");
    assert!(told.try_recv().is_err(), "no stream opened");
}

#[test]
fn a_place_taken_before_the_doors_went_ends_its_connection_as_it_names_it_and_none_is_given_after()
{
    let slots = Slots::default();
    let slot = slots.take().expect("a place");

    slots.end_all();

    let (socket, peer) = UnixStream::pair().unwrap();
    slot.ends(&socket);
    assert!(
        ended(peer),
        "a connection named after the doors went is ended at once"
    );
    assert!(
        slots.take().is_none(),
        "the doors give no place once they have gone"
    );
}

#[test]
fn a_head_on_gh_s_socket_past_its_most_is_answered_400_and_reaches_no_window() {
    let (opens, told) = window();
    let (mut client, door) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serve_plain(door, &opens, &a_place()));
    let long = format!("GET /user HTTP/1.1\r\nX-Pad: {}", "a".repeat(MOST_HEAD));
    let _ = client.write_all(long.as_bytes());

    let answer = all_of(client);

    assert!(answer.starts_with("HTTP/1.1 400 "), "{answer}");
    assert!(told.try_recv().is_err(), "no stream opened");
}

#[test]
fn a_connection_to_gh_s_socket_whose_stream_takes_no_head_is_answered_502() {
    // A stream that opened and went at once: its far end is gone before the head is written.
    let opens: Opens = std::sync::Arc::new(|_| {
        let (near, far) = UnixStream::pair()?;
        drop(far);
        Ok(near)
    });
    let (mut client, door) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serve_plain(door, &opens, &a_place()));
    client
        .write_all(b"GET /user HTTP/1.1\r\nHost: api.github.com\r\n\r\n")
        .unwrap();

    let answer = all_of(client);

    assert!(answer.starts_with("HTTP/1.1 502 "), "{answer:?}");
    assert!(answer.ends_with(&body(NO_WINDOW)), "{answer:?}");
}
