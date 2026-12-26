// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A program started by a process that is gone, taken over by its terminal and its number. The
//! process that started it is played by the test, which opens the terminal and starts the program
//! with no session around either, and reaps it as the system's first process would.

use std::os::fd::OwnedFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, native_pty_system};

use super::*;
use crate::engine::AlacrittyEngine;

const PATIENCE: Duration = Duration::from_secs(20);
const SIZE: Size = Size {
    columns: 80,
    rows: 24,
};

/// `script` run by `sh` in a terminal nobody reads: its master, and its number.
fn left_running(script: &str) -> (OwnedFd, u32) {
    let pair =
        crate::forklock::while_a_terminal_is_opened(|| native_pty_system().openpty(pty_size(SIZE)))
            .unwrap();
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", script]);
    command.env("TERM", TERM);
    let mut child = pair.slave.spawn_command(command).unwrap();
    let process = child.process_id().unwrap();
    let master = own_handle_of(pair.master.as_raw_fd().unwrap()).unwrap();
    std::thread::spawn(move || child.wait());
    (master, process)
}

fn taken_over(script: &str) -> Session {
    let (master, process) = left_running(script);
    take(master, process)
}

fn take(master: OwnedFd, process: u32) -> Session {
    let program = StillRunning::of(process).unwrap();
    let engine = Box::new(AlacrittyEngine::new(SIZE, 1000));
    Session::take_over(master, program, engine, b"", true).unwrap()
}

fn text_of(session: &Session) -> String {
    session.screen().lines.join("\n")
}

fn shows(session: &Session, text: &str) {
    let until = Instant::now() + PATIENCE;
    while !text_of(session).contains(text) {
        assert!(
            Instant::now() < until,
            "never showed {text:?}: {}",
            text_of(session)
        );
        std::thread::sleep(POLL);
    }
}

fn gone(process: u32) -> bool {
    let until = Instant::now() + PATIENCE;
    while std::path::Path::new(&format!("/proc/{process}")).exists() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(POLL);
    }
    true
}

#[test]
fn what_it_wrote_while_nobody_read_is_on_the_screen_and_it_is_typed_into() {
    let session = taken_over("echo while-down; read line; echo heard-$line; sleep 60");
    shows(&session, "while-down");
    session.write(b"you\n").unwrap();
    shows(&session, "heard-you");
}

/// What it showed, and the modes it set, are what the process before wrote down.
#[test]
fn it_shows_what_was_drawn_before_and_keeps_its_modes() {
    let mut spec = Spec::new("/bin/sh", SIZE).args([
        "-c",
        "printf '\\033[?2004hbefore-it\\n'; read line; echo after-it; sleep 65",
    ]);
    spec.ends_what_left_its_group = false;
    let first = Session::spawn(spec, Box::new(AlacrittyEngine::new(SIZE, 10))).unwrap();
    shows(&first, "before-it");
    let drawn = first.drawn(None);

    let (master, process) = left_running("read line; echo after-it; sleep 65");
    let program = StillRunning::of(process).unwrap();
    let engine = Box::new(AlacrittyEngine::new(SIZE, 1000));
    let session = Session::take_over(master, program, engine, &drawn, true).unwrap();
    session.write(b"\n").unwrap();

    shows(&session, "after-it");
    shows(&session, "before-it");
    let again = String::from_utf8(session.drawn(Some(0))).unwrap();
    assert!(again.contains("\x1b[?2004h"), "{again:?}");
}

/// As a harness does that looks at its size as it is told of a change, and draws nothing where it
/// finds the one it knew.
#[test]
fn a_program_that_draws_only_at_a_new_size_draws_again() {
    let session = taken_over(
        "was=$(stty size); \
         trap 'now=$(stty size); [ \"$now\" = \"$was\" ] || echo drew-$now; was=$now' WINCH; \
         echo up; while :; do sleep 0.05; done",
    );
    shows(&session, "up");
    session.draw_again();
    shows(&session, "drew-25 80");
    shows(&session, "drew-24 80");
}

#[test]
fn a_resize_reaches_it() {
    let session = taken_over("read line; stty size; sleep 60");
    session
        .resize(Size {
            columns: 101,
            rows: 33,
        })
        .unwrap();
    session.write(b"\n").unwrap();
    shows(&session, "33 101");
    assert_eq!(session.edits_lines(), Some(true));
}

#[test]
fn its_end_is_told_and_no_exit_code_is_made_up() {
    let session = taken_over("read line; exit 0");
    let (tell, told) = mpsc::channel();
    session.when_it_ends(Box::new(move |exit| tell.send(exit).unwrap()));
    assert!(session.process_id().is_some());
    session.write(b"\n").unwrap();
    let exit = told.recv_timeout(PATIENCE).unwrap();
    assert!(exit.not_known(), "{exit:?}");
    assert_eq!(session.process_id(), None);
}

#[test]
fn stopping_it_ends_what_it_started_too() {
    let session = taken_over("trap '' HUP INT; sleep 61 & echo inner-$!-; wait; wait; sleep 61");
    shows(&session, "inner-");
    until_shown_whole(&session);
    let text = text_of(&session);
    let inner: u32 = text
        .split("inner-")
        .nth(1)
        .and_then(|rest| rest.split('-').next())
        .unwrap()
        .parse()
        .unwrap();
    let process = session.process_id().unwrap();
    session.stopper().stop();
    assert!(gone(process), "the program is ended");
    assert!(gone(inner), "and what it started");
}

fn until_shown_whole(session: &Session) {
    let until = Instant::now() + PATIENCE;
    while text_of(session).matches('-').count() < 2 {
        assert!(Instant::now() < until);
        std::thread::sleep(POLL);
    }
}

#[test]
fn dropping_it_ends_the_program() {
    let session = taken_over("echo up; sleep 62");
    shows(&session, "up");
    let process = session.process_id().unwrap();
    drop(session);
    assert!(gone(process));
}

#[test]
fn a_program_that_has_ended_is_not_taken_over() {
    let (_master, process) = left_running("exit 0");
    assert!(gone(process));
    assert!(StillRunning::of(process).is_err());
}

/// The descriptor a host gives its service manager to keep: the same terminal, whichever way the
/// session came to have it.
#[test]
fn a_sessions_terminal_is_handed_out_to_be_kept() {
    let mut spec = Spec::new("/bin/sh", SIZE).args(["-c", "sleep 63"]);
    spec.ends_what_left_its_group = false;
    let started = Session::spawn(spec, Box::new(AlacrittyEngine::new(SIZE, 10))).unwrap();
    let taken = taken_over("sleep 63");
    for session in [started, taken] {
        let kept = session.terminal_to_keep().unwrap();
        session
            .resize(Size {
                columns: 77,
                rows: 22,
            })
            .unwrap();
        let size = rustix::termios::tcgetwinsize(&kept).unwrap();
        assert_eq!((size.ws_col, size.ws_row), (77, 22));
        let flags = rustix::io::fcntl_getfd(&kept).unwrap();
        assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
    }
}

/// Its own parent reaps it, so what it left is found by its group's number, which no other
/// program is given while the group has someone in it.
#[test]
fn one_that_ends_by_itself_leaves_nothing_running_in_its_group() {
    let session = taken_over("trap '' HUP; sleep 64 & echo inner-$!-; read line; exit 0");
    until_shown_whole(&session);
    let text = text_of(&session);
    let inner: u32 = text.split('-').nth(1).unwrap().parse().unwrap();
    let process = session.process_id().unwrap();
    session.write(b"\n").unwrap();
    assert!(gone(process));
    assert!(session.wait(PATIENCE).unwrap().unwrap().not_known());
    assert!(gone(inner), "what it left is ended");
}
