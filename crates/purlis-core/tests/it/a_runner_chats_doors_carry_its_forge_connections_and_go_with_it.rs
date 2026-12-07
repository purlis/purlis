// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's doors on a runner carry its forge connections to the window, and go with it**
//! (#8734, ADR 0128 D9 as amended 2026-12-03): `gh`'s socket and the `CONNECT` door the chat's
//! egress proxy hands to, made from what its start carried, each connection carried on a forge
//! stream of its own; once dropped, the doors' folder is gone and neither door answers.

#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use purlis_core::forge::forwarding::route_for;
use purlis_core::sandbox::egress::handoff;
use purlis_session_protocol::forge::{Door, Forwarded, Opens, Repo, RepoKind};

fn forwarded() -> Forwarded {
    Forwarded {
        sentinel: "purlis-sentinel-of-the-run".into(),
        ca: "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n".into(),
        hosts: vec!["github.com".into()],
        repos: vec![Repo {
            host: "github.com".into(),
            owner: "purlis".into(),
            name: "purlis".into(),
            kind: RepoKind::GitHub,
        }],
    }
}

fn window() -> (Opens, mpsc::Receiver<(Door, UnixStream)>) {
    let (tell, told) = mpsc::channel();
    let opens: Opens = std::sync::Arc::new(move |door| {
        let (near, far) = UnixStream::pair()?;
        let _ = tell.send((door, far));
        Ok(near)
    });
    (opens, told)
}

#[test]
fn a_chats_doors_carry_each_connection_to_the_window_and_go_once_dropped() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let (opens, told) = window();
    let (doors, inputs) =
        route_for(&forwarded(), opens, root.path(), "/usr/bin/purlis".into()).expect("open");

    assert_eq!(inputs.gh_socket, doors.socket());
    assert!(inputs.gh_socket.starts_with(root.path()));
    assert_eq!(
        std::fs::read_to_string(&inputs.ca_cert).unwrap(),
        forwarded().ca
    );
    assert_eq!(inputs.hosts, ["github.com"]);
    assert_eq!(inputs.repos.len(), 1);
    assert!(inputs.door.ip().is_loopback());

    // gh's socket.
    let mut gh = UnixStream::connect(&inputs.gh_socket).unwrap();
    gh.write_all(b"GET /user HTTP/1.1\r\n\r\n").unwrap();
    let (door, mut far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(door, Door::Plain);
    let mut asked = [0u8; 22];
    far.read_exact(&mut asked).unwrap();
    assert_eq!(&asked, b"GET /user HTTP/1.1\r\n\r\n");

    // The CONNECT door, proved as the chat's egress proxy proves it.
    let mut proxy = TcpStream::connect(inputs.door).unwrap();
    let (proof, _) = inputs.handoff.ask("github.com", 443).unwrap();
    write!(
        proxy,
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    )
    .unwrap();
    let (door, connect_far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(door, Door::Connect);

    let (dir, door) = (doors.dir().to_path_buf(), inputs.door);
    drop(doors);
    assert!(!dir.exists(), "the doors' folder goes with them");
    // Every connection they carried ends before they go, at the chat's side and the window's.
    for (end, said) in [
        (ended_unix(gh), "gh's connection"),
        (ended_unix(far), "its stream"),
        (ended_tcp(proxy), "the proxy's connection"),
        (ended_unix(connect_far), "its stream"),
    ] {
        assert!(end, "{said} ends with the doors");
    }
    assert!(UnixStream::connect(&inputs.gh_socket).is_err());
    assert!(TcpStream::connect_timeout(&door, Duration::from_millis(500)).is_err());
}

/// Whether `stream`'s peer ended it within a few seconds: an end or a reset read (a socket
/// closed with a head still unread in it is reset), not a wait that ran out.
fn ended_unix(mut stream: UnixStream) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    ended(stream.read_to_end(&mut Vec::new()))
}

fn ended_tcp(mut stream: TcpStream) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    ended(stream.read_to_end(&mut Vec::new()))
}

fn ended(read: std::io::Result<usize>) -> bool {
    !matches!(
        read.map_err(|e| e.kind()),
        Err(std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
    )
}

#[test]
fn a_chats_doors_are_in_a_folder_only_its_user_opens() {
    purlis_core::unsteered!();
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let (opens, _told) = window();
    let (doors, _) =
        route_for(&forwarded(), opens, root.path(), "/usr/bin/purlis".into()).expect("open");

    let mode = std::fs::metadata(doors.dir()).unwrap().permissions().mode();

    assert_eq!(mode & 0o777, 0o700, "{mode:o}");
}

#[test]
fn a_chats_doors_carry_at_most_their_cap_of_connections_at_once() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let (opens, told) = window();
    let (doors, inputs) =
        route_for(&forwarded(), opens, root.path(), "/usr/bin/purlis".into()).expect("open");
    let most = purlis_core::forge::forwarding::MOST_CONNECTIONS;

    let held: Vec<_> = (0..most)
        .map(|_| {
            let mut gh = UnixStream::connect(&inputs.gh_socket).unwrap();
            gh.write_all(b"GET /user HTTP/1.1\r\n\r\n").unwrap();
            let stream = told.recv_timeout(Duration::from_secs(5)).expect("a stream");
            (gh, stream)
        })
        .collect();
    let mut over = UnixStream::connect(&inputs.gh_socket).unwrap();
    let _ = over.write_all(b"GET /user HTTP/1.1\r\n\r\n");

    assert!(ended_unix(over), "one over the cap is ended");
    assert!(
        told.recv_timeout(Duration::from_millis(300)).is_err(),
        "and carried nowhere"
    );
    drop(held);
    drop(doors);
}
