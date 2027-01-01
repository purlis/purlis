// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::process::Command;
use std::time::{Duration, Instant};

use super::*;

fn sh(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_run_given_a_time_that_does_not_answer_in_it_is_ended_and_said_not_to_have_finished() {
    let started = Instant::now();
    let ran = run_within(
        &mut sh("sleep 30"),
        None,
        1024,
        1024,
        Some(Duration::from_millis(300)),
    );
    assert!(
        matches!(&ran, Err(Unanswered::NotFinished(why)) if why.kind() == std::io::ErrorKind::TimedOut),
        "it is ended for its time"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "it is ended when its time is up"
    );
}

/// **What a run given a time started ends with it**: a helper it waits on is not left running
/// once its time is up.
#[cfg(unix)]
#[test]
fn what_a_run_given_a_time_started_is_ended_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; wait", pid.display());
    let ran = run_within(
        &mut sh(&script),
        None,
        1024,
        1024,
        Some(Duration::from_millis(500)),
    );
    assert!(matches!(ran, Err(Unanswered::NotFinished(_))));
    let helper: i32 = std::fs::read_to_string(&pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let alive = || {
        rustix::process::test_kill_process(rustix::process::Pid::from_raw(helper).unwrap()).is_ok()
    };
    while alive() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let left = alive();
    if left {
        // Not left behind by a failing test either.
        let _ = rustix::process::kill_process(
            rustix::process::Pid::from_raw(helper).unwrap(),
            rustix::process::Signal::KILL,
        );
    }
    assert!(!left, "the helper it started is ended with it");
}

#[test]
fn a_run_given_a_time_that_answers_in_it_is_read_as_any_run_is() {
    let ran = run_within(
        &mut sh("printf answered; printf said >&2"),
        None,
        1024,
        1024,
        Some(Duration::from_secs(20)),
    )
    .expect("it answers");
    assert!(ran.status.success());
    assert_eq!(ran.printed, b"answered");
    assert_eq!(ran.said, b"said");
}

#[test]
fn a_run_given_a_time_that_prints_past_its_limit_is_ended_for_that() {
    let ran = run_within(&mut sh("yes"), None, 64, 64, Some(Duration::from_secs(20)));
    assert!(matches!(ran, Err(Unanswered::PrintedTooMuch)));
}

#[test]
fn a_run_given_a_time_that_never_reads_its_input_is_still_ended_when_its_time_is_up() {
    // More than a pipe holds, to a command that never reads it.
    let input = "x".repeat(1024 * 1024);
    let started = Instant::now();
    let ran = run_within(
        &mut sh("sleep 30"),
        Some(&input),
        1024,
        1024,
        Some(Duration::from_millis(300)),
    );
    assert!(
        matches!(&ran, Err(Unanswered::NotFinished(why)) if why.kind() == std::io::ErrorKind::TimedOut),
        "it is ended for its time"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "writing its input holds up nothing"
    );
}

#[test]
fn a_run_given_a_time_is_answered_when_its_command_ends_though_what_it_left_keeps_its_errors_open()
{
    let dir = tempfile::tempdir().unwrap();
    let left = dir.path().join("left");
    let started = Instant::now();
    // What the command leaves running holds its standard error open, and nothing else.
    let ran = run_within(
        &mut sh(&format!(
            "(sleep 30 >/dev/null </dev/null & echo $! > '{}'); printf answered",
            left.display()
        )),
        None,
        1024,
        1024,
        Some(Duration::from_millis(500)),
    );
    let elapsed = started.elapsed();
    if let Ok(pid) = std::fs::read_to_string(&left) {
        let _ = crate::forklock::status(Command::new("kill").arg(pid.trim()));
    }
    let ran = ran.expect("the command itself answered");
    assert_eq!(ran.printed, b"answered");
    assert!(
        elapsed < Duration::from_secs(10),
        "its errors are waited on no longer than its time"
    );
}

/// **What a run given a time left behind ends with it**, though the run ended by itself.
#[cfg(unix)]
#[test]
fn a_helper_a_run_left_running_ends_with_it() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 60 >/dev/null 2>&1 </dev/null & echo $!"]);
    let ran = run_within(
        &mut command,
        None,
        1024,
        1024,
        Some(std::time::Duration::from_secs(20)),
    )
    .expect("it answered in time");
    let helper: i32 = String::from_utf8(ran.printed)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let pid = rustix::process::Pid::from_raw(helper).unwrap();
    let by = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while rustix::process::test_kill_process(pid).is_ok() {
        assert!(std::time::Instant::now() < by, "the helper still runs");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// **A Stop ends a run that has no time of its own**, with what it started, and says it was
/// stopped and not that its time was up.
#[cfg(unix)]
#[test]
fn a_run_is_ended_with_what_it_started_once_it_is_asked_to_stop() {
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; wait", pid.display());
    let stop = Stop::default();
    let asking = stop.clone();
    let written = pid.clone();
    let person = std::thread::spawn(move || {
        // Asked once the helper is there, so that what is ended is known.
        let until = Instant::now() + Duration::from_secs(5);
        while !std::fs::read_to_string(&written).is_ok_and(|pid| pid.ends_with('\n'))
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        asking.ask();
    });
    let started = Instant::now();
    let ran = run_stoppable(&mut sh(&script), None, 1024, 1024, None, &stop);
    person.join().unwrap();
    assert!(
        matches!(&ran, Err(Unanswered::NotFinished(why)) if why.kind() == std::io::ErrorKind::Interrupted
            && why.to_string().contains("may be done")),
        "it is ended for the Stop, and says that what it was doing may be done"
    );
    assert!(started.elapsed() < Duration::from_secs(15));
    let helper = rustix::process::Pid::from_raw(
        std::fs::read_to_string(&pid)
            .unwrap()
            .trim()
            .parse()
            .unwrap(),
    )
    .unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while rustix::process::test_kill_process(helper).is_ok() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let left = rustix::process::test_kill_process(helper).is_ok();
    if left {
        let _ = rustix::process::kill_process(helper, rustix::process::Signal::KILL);
    }
    assert!(!left, "the helper it started is ended with it");
}

#[test]
fn a_run_asked_to_stop_before_it_starts_is_not_started() {
    let dir = tempfile::tempdir().unwrap();
    let started = dir.path().join("started");
    let stop = Stop::default();
    stop.ask();
    let ran = run_stoppable(
        &mut sh(&format!("touch '{}'", started.display())),
        None,
        1024,
        1024,
        None,
        &stop,
    );
    assert!(
        matches!(&ran, Err(Unanswered::NotFinished(why)) if why.kind() == std::io::ErrorKind::Interrupted
            && why.to_string().ends_with("before it started"))
    );
    assert!(!started.exists(), "nothing ran");
}

#[test]
fn a_run_that_may_be_stopped_and_is_not_is_read_as_any_run_is() {
    let ran = run_stoppable(
        &mut sh("cat; printf said >&2"),
        Some("asked"),
        1024,
        1024,
        None,
        &Stop::default(),
    )
    .expect("it answers");
    assert!(ran.status.success());
    assert_eq!(ran.printed, b"asked");
    assert_eq!(ran.said, b"said");
}
