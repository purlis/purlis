// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's server dials in (#3316): a `serve` line is admitted as every line is, its connection
//! handed on whole, and a session host hands it on to the window. First runs on CI: this sandbox
//! binds no socket.

use super::super::{Answer, ChatToken, Hearing, Listener, Reading, line_with};
use super::*;
use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The slots an app parked, each with what asked for it.
type Kept = Arc<Mutex<Vec<(ServeAsk, Slot)>>>;

fn hearing(serve: crate::hookwire::Serves) -> Hearing {
    Hearing {
        secret_exec: Box::new(|_, _, writer| crate::secrets::brokered::not_answered(writer)),
        blocked: Box::new(|_| {}),
        doing: Box::new(|_| {}),
        output: Box::new(|_| {}),
        touching: Box::new(|_| {}),
        each: Box::new(|_| Ok(())),
        answer: Box::new(|_, _| Answer::No { why: String::new() }),
        noticed: Box::new(|_| {}),
        saved: Box::new(|_| {}),
        refused: Box::new(|_| Ok(())),
        tool: Box::new(|_| Ok(())),
        permission: Box::new(|_| None),
        serve,
        build_slot: crate::buildslots::unpooled(),
        reason: Box::new(|_| {}),
    }
}

/// An app on `path` whose every slot is parked in `kept`, and chat 3's token.
fn an_app_parking(dir: &std::path::Path, path: &std::path::Path) -> (Reading, ChatToken, Kept) {
    let listener = Listener::bind(dir, path).expect("a socket");
    let token = listener.tokens().issue_to_this_process(3).expect("a token");
    let kept: Kept = Arc::default();
    let keeping = Arc::clone(&kept);
    let reading = listener.hear(hearing(Box::new(move |ask, mut slot| {
        // Kept before it is told, under one lock, as `Slots::park` does: a dialler that reads
        // `{taken:true}` finds its slot already kept.
        let mut kept = keeping.lock().unwrap();
        parked(&mut slot).expect("told");
        kept.push((ask, slot));
    })));
    (reading, token, kept)
}

fn dial(path: &std::path::Path, token: Option<&ChatToken>, port: u16) -> (UnixStream, String) {
    let mut socket = UnixStream::connect(path).expect("connected");
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a deadline");
    socket
        .write_all(
            &line_with(
                token,
                &ServeAsk {
                    chat: 3,
                    serve: port,
                },
            )
            .expect("a line"),
        )
        .expect("sent");
    let mut said = String::new();
    let _ = std::io::BufReader::new(&socket).read_line(&mut said);
    (socket, said)
}

#[test]
fn a_serve_line_with_its_chats_token_hands_its_connection_on_whole() {
    let dir = tempfile::tempdir().expect("a directory");
    let path = dir.path().join("hooks.sock");
    let (_reading, token, kept) = an_app_parking(dir.path(), &path);
    let (mut server, said) = dial(&path, Some(&token), 5173);
    assert_eq!(said, "{\"taken\":true}\n");
    let (ask, mut slot) = kept.lock().unwrap().pop().expect("handed on");
    assert_eq!(
        ask,
        ServeAsk {
            chat: 3,
            serve: 5173
        }
    );
    // The connection itself: what one end writes, the other reads, both ways.
    slot.write_all(b"go").expect("written");
    let mut two = [0u8; 2];
    server.read_exact(&mut two).expect("read");
    assert_eq!(&two, b"go");
    server.write_all(b"ok").expect("written back");
    slot.read_exact(&mut two).expect("read back");
    assert_eq!(&two, b"ok");
}

#[test]
fn a_serve_line_without_its_chats_token_is_refused_and_closed_unparked() {
    let dir = tempfile::tempdir().expect("a directory");
    let path = dir.path().join("hooks.sock");
    let (_reading, _token, kept) = an_app_parking(dir.path(), &path);
    for token in [None, Some(ChatToken::from("nope"))] {
        let (mut server, said) = dial(&path, token.as_ref(), 5173);
        assert!(said.contains("token"), "{said}");
        let mut rest = Vec::new();
        assert_eq!(server.read_to_end(&mut rest).unwrap_or(0), 0, "closed");
    }
    assert!(kept.lock().unwrap().is_empty(), "nothing was parked");
}

#[test]
fn a_refused_slot_is_told_why_and_closed() {
    let (slot, mut server) = UnixStream::pair().expect("a pair");
    refused(slot, "no door");
    let mut said = String::new();
    server.read_to_string(&mut said).expect("read to its end");
    assert_eq!(said, "{\"taken\":false,\"refused\":\"no door\"}\n");
}

#[test]
fn a_host_hands_a_slot_on_to_the_window_beside_its_hook_socket() {
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let kept: Kept = Arc::default();
    let keeping = Arc::clone(&kept);
    // This process stands in for the session host.
    let receiving = Receiving::bind_admitting(
        &hook,
        Box::new(move |ask, slot| keeping.lock().unwrap().push((ask, slot))),
        |_| true,
    )
    .expect("the window's socket");
    assert!(beside(&hook).exists());
    let (slot, mut server) = UnixStream::pair().expect("a pair");
    let ask = ServeAsk {
        chat: 3,
        serve: 5173,
    };
    // The window listening there is this process, which the host links.
    hand_on(&beside(&hook), &ask, &slot, |pid| pid == std::process::id()).expect("handed on");
    drop(slot);
    let (got, mut taken) = kept.lock().unwrap().pop().expect("taken");
    assert_eq!(got, ask);
    taken.write_all(b"go").expect("written");
    let mut two = [0u8; 2];
    server.read_exact(&mut two).expect("the same connection");
    assert_eq!(&two, b"go");
    drop(receiving);
    assert!(!beside(&hook).exists(), "its socket is let go");
}

#[test]
fn a_host_with_no_window_to_take_a_slot_is_told_so() {
    let dir = tempfile::tempdir().expect("a directory");
    let (slot, _server) = UnixStream::pair().expect("a pair");
    assert!(
        hand_on(
            &beside(&dir.path().join("hooks.sock")),
            &ServeAsk {
                chat: 3,
                serve: 5173
            },
            &slot,
            |_| true
        )
        .is_err()
    );
}

/// #3316 review: only the process holding the hook socket's listener, the session host, may
/// hand the window a slot. Another process of this user, here this test's own, which holds no
/// listener at the hook socket's path, is never read, and nothing is parked.
#[test]
fn a_process_that_is_not_the_session_host_cannot_hand_the_window_a_slot() {
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let kept: Kept = Arc::default();
    let keeping = Arc::clone(&kept);
    let _receiving = Receiving::bind(
        &hook,
        Box::new(move |ask, slot| keeping.lock().unwrap().push((ask, slot))),
    )
    .expect("the window's socket");
    let (slot, _server) = UnixStream::pair().expect("a pair");
    let _ = hand_on(
        &beside(&hook),
        &ServeAsk {
            chat: 3,
            serve: 5173,
        },
        &slot,
        |_| true,
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(kept.lock().unwrap().is_empty(), "nothing was parked");
}

/// Whatever listens beside the hook socket is handed a slot only where it is a window the host
/// links: one bound there by another process while the window is down is sent nothing, and the
/// slot stays the host's to refuse.
#[test]
fn a_slot_is_never_handed_to_a_listener_that_is_not_a_window_the_host_links() {
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let kept: Kept = Arc::default();
    let keeping = Arc::clone(&kept);
    // This process stands in for what bound the window's socket, and takes whatever it is sent.
    let _bound = Receiving::bind_admitting(
        &hook,
        Box::new(move |ask, slot| keeping.lock().unwrap().push((ask, slot))),
        |_| true,
    )
    .expect("a socket in the window's place");
    let (slot, _server) = UnixStream::pair().expect("a pair");
    let asked = std::cell::Cell::new(None);
    let handed = hand_on(
        &beside(&hook),
        &ServeAsk {
            chat: 3,
            serve: 5173,
        },
        &slot,
        |pid| {
            asked.set(Some(pid));
            false
        },
    );
    assert!(handed.is_err(), "the host is told it was not handed on");
    assert_eq!(
        asked.get(),
        Some(std::process::id()),
        "asked of the listener's own pid"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(kept.lock().unwrap().is_empty(), "nothing was sent to it");
}

/// #3316 review: a window's slots socket let go removes its own file alone, never one bound in
/// its place since.
#[test]
fn a_slots_socket_let_go_never_removes_its_successor() {
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let first = Receiving::bind_admitting(&hook, refusing(), |_| true).expect("bound");
    let second = Receiving::bind_admitting(&hook, refusing(), |_| true).expect("bound again");
    drop(first);
    assert!(beside(&hook).exists(), "the second one's socket stays");
    drop(second);
    assert!(!beside(&hook).exists());
}

/// A slot is received and made close-on-exec with no program started in between: while a
/// program is being started, one handed on waits, and is taken once the start is done.
#[test]
fn a_slot_handed_on_is_not_taken_while_a_program_is_being_started() {
    let _alone = crate::forklock::tests::alone();
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let (taken, was_taken) = std::sync::mpsc::channel();
    let _receiving = Receiving::bind_admitting(
        &hook,
        Box::new(move |ask, slot| {
            let _ = taken.send((ask, slot));
        }),
        |_| true,
    )
    .expect("the window's socket");
    let spawning = crate::forklock::tests::as_a_fork_does();
    let (slot, _server) = UnixStream::pair().expect("a pair");
    let handing = std::thread::spawn(move || {
        hand_on(
            &beside(&hook),
            &ServeAsk {
                chat: 3,
                serve: 5173,
            },
            &slot,
            |_| true,
        )
    });

    assert!(
        matches!(
            was_taken.recv_timeout(Duration::from_millis(300)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ),
        "a slot was taken while a program was being started"
    );
    drop(spawning);
    let (ask, _slot) = was_taken
        .recv_timeout(Duration::from_secs(10))
        .expect("taken once nothing was starting");
    assert_eq!(ask.serve, 5173);
    handing
        .join()
        .expect("the host's thread")
        .expect("handed on");
}

/// An ask sent with more than its one descriptor is refused whole, and none of what came is
/// kept open: each connection sent has its other end told it ended.
#[test]
fn an_ask_sent_with_more_than_one_descriptor_is_refused_and_every_one_closed() {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use std::os::fd::AsFd as _;
    let dir = tempfile::tempdir().expect("a directory");
    let hook = dir.path().join("app").join("hooks.sock");
    let kept: Kept = Arc::default();
    let keeping = Arc::clone(&kept);
    let _receiving = Receiving::bind_admitting(
        &hook,
        Box::new(move |ask, slot| keeping.lock().unwrap().push((ask, slot))),
        |_| true,
    )
    .expect("the window's socket");
    for many in [2, 3] {
        let (sent, others): (Vec<UnixStream>, Vec<UnixStream>) = (0..many)
            .map(|_| UnixStream::pair().expect("a pair"))
            .unzip();
        let window = UnixStream::connect(beside(&hook)).expect("connected");
        // Each deadline set while its other end is still open: macOS refuses to set one on a
        // socket whose peer has closed (`EINVAL`).
        window
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("a deadline");
        for other in &others {
            other
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("a deadline");
        }
        let mut line = serde_json::to_vec(&ServeAsk {
            chat: 3,
            serve: 5173,
        })
        .expect("a line");
        line.push(b'\n');
        {
            let fds: Vec<_> = sent.iter().map(|one| one.as_fd()).collect();
            let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
            sendmsg(
                &window,
                &[std::io::IoSlice::new(&line)],
                &mut control,
                SendFlags::empty(),
            )
            .expect("sent");
        }
        // Only the window's copies are left open now.
        drop(sent);
        // The window closes its end once it has dealt with the ask.
        let mut end = [0u8; 1];
        assert_eq!((&window).read(&mut end).expect("its end"), 0);
        for mut other in others {
            assert_eq!(
                other.read(&mut end).expect("ended, not waited on"),
                0,
                "{many} sent: nothing kept one open"
            );
        }
    }
    assert!(kept.lock().unwrap().is_empty(), "nothing was parked");
}

/// One descriptor and the kernel's word that more came than there was room for: the ask is
/// refused, whatever fits in the buffer, on every system (the buffer holds two on Linux).
#[test]
fn a_slot_is_taken_only_as_the_one_descriptor_that_came_with_nothing_cut_off() {
    let one = || {
        vec![std::os::fd::OwnedFd::from(
            std::fs::File::open("/dev/null").unwrap(),
        )]
    };
    assert!(the_one(one(), true, false).is_some(), "one, marked, whole");
    assert!(the_one(one(), true, true).is_none(), "more came than fit");
    assert!(
        the_one(one(), false, false).is_none(),
        "not marked close-on-exec"
    );
    let mut two = one();
    two.extend(one());
    assert!(the_one(two, true, false).is_none(), "two came");
    assert!(the_one(Vec::new(), true, false).is_none(), "none came");
}
