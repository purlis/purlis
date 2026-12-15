// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::ffi::OsString;
use std::io::{self, BufRead, Cursor};
use std::process::Command;
use std::sync::Mutex;

use super::*;

/// A start that records each command line it is asked to start, and answers each from `answers`
/// in turn: `Ok(code)` after handing the reader `out`, or the error.
struct Spy {
    started: Mutex<Vec<Vec<String>>>,
    answers: Mutex<Vec<io::Result<i32>>>,
    out: &'static str,
}

impl Spy {
    fn answering(answers: Vec<io::Result<i32>>) -> Spy {
        Spy {
            started: Mutex::new(Vec::new()),
            answers: Mutex::new(answers),
            out: "4\t/f\n",
        }
    }

    fn started(&self) -> Vec<Vec<String>> {
        self.started.lock().unwrap().clone()
    }
}

impl Spawn for Spy {
    fn run(
        &self,
        command: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Option<i32>> {
        let line = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|part| part.to_string_lossy().into_owned())
            .collect();
        self.started.lock().unwrap().push(line);
        let answer = self.answers.lock().unwrap().remove(0)?;
        read(&mut Cursor::new(self.out.as_bytes()));
        Ok(Some(answer))
    }
}

fn args() -> Vec<OsString> {
    ["-kxP", "-d", "1", "--", "/f"].map(OsString::from).to_vec()
}

fn line(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn run_on(platform: Platform, spy: &Spy) -> (Ran, String) {
    let mut read = String::new();
    let ran = Background::new(platform, spy)
        .run("du".as_ref(), &args(), &mut |out| {
            out.read_to_string(&mut read).unwrap();
        })
        .unwrap();
    (ran, read)
}

#[test]
fn the_background_class_wraps_the_spawned_command_per_os() {
    let du = ["du", "-kxP", "-d", "1", "--", "/f"];
    for (platform, wrapped) in [
        (
            Platform::MacOs,
            line(&[&["/usr/sbin/taskpolicy", "-b"][..], &du].concat()),
        ),
        (
            Platform::Linux,
            line(&[&["ionice", "-t", "-c3", "nice", "-n", "19"][..], &du].concat()),
        ),
        // The idle priority class is the process's creation flags, not a wrapper.
        (Platform::Windows, line(&du)),
    ] {
        let spy = Spy::answering(vec![Ok(0)]);
        let (ran, read) = run_on(platform, &spy);
        assert_eq!(spy.started(), [wrapped], "{platform:?}");
        assert_eq!(
            ran,
            Ran {
                code: Some(0),
                lowered: true
            },
            "{platform:?}"
        );
        assert_eq!(read, "4\t/f\n");
    }

    // The wrapper could not lower it (`taskpolicy` exits 70): run plain, and say so.
    let spy = Spy::answering(vec![Ok(70), Ok(1)]);
    let (ran, _) = run_on(Platform::MacOs, &spy);
    assert_eq!(spy.started()[1], line(&du), "then plain");
    assert_eq!(
        ran,
        Ran {
            code: Some(1),
            lowered: false
        }
    );

    // The wrapper is not there: plain too.
    let spy = Spy::answering(vec![Err(io::ErrorKind::NotFound.into()), Ok(0)]);
    let (ran, _) = run_on(Platform::Linux, &spy);
    assert_eq!(spy.started().len(), 2);
    assert_eq!(spy.started()[1], line(&du));
    assert_eq!(
        ran,
        Ran {
            code: Some(0),
            lowered: false
        }
    );

    // Only the wrapper's own failure runs it again: `du`'s exit 1 is `du`'s answer.
    let spy = Spy::answering(vec![Ok(1)]);
    let (ran, _) = run_on(Platform::Linux, &spy);
    assert_eq!(spy.started().len(), 1);
    assert_eq!(
        ran,
        Ran {
            code: Some(1),
            lowered: true
        }
    );
}

#[cfg(unix)]
#[test]
fn a_real_start_reads_the_program_s_output_in_the_background_class() {
    let mut read = String::new();
    let ran = Background::here()
        .run("echo".as_ref(), &[OsString::from("low")], &mut |out| {
            out.read_to_string(&mut read).unwrap();
        })
        .unwrap();
    println!("ran {ran:?} on {:?}", Platform::this());
    assert_eq!(read, "low\n");
    assert_eq!(ran.code, Some(0));
    if cfg!(target_os = "macos") && !ran.lowered {
        // Ran plain: only because taskpolicy could not lower it here (a sandbox that denies
        // `setpriority` makes it exit 70), never because it is missing.
        let refused =
            crate::forklock::status(Command::new("/usr/sbin/taskpolicy").args(["-b", "true"]))
                .unwrap();
        assert_eq!(refused.code(), Some(70), "taskpolicy is on every Mac");
    }
}

/// **A chat's build runs below the window on macOS** (#8558): under the utility QoS clamp, the
/// program and its arguments after it, as `taskpolicy` execs them in its own place.
#[test]
fn the_class_below_the_window_is_the_utility_clamp_on_macos_and_plain_elsewhere() {
    let program = OsString::from("/usr/bin/cargo");
    let args = ["test", "-p", "x"].map(OsString::from).to_vec();
    let clamped = below_the_window(Platform::MacOs, &program, &args).expect("macOS lowers it");
    let started: Vec<String> = std::iter::once(clamped.get_program())
        .chain(clamped.get_args())
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        started,
        line(&[
            TASKPOLICY,
            "-c",
            "utility",
            "--",
            "/usr/bin/cargo",
            "test",
            "-p",
            "x"
        ])
    );
    assert!(below_the_window(Platform::Linux, &program, &args).is_none());
    assert!(below_the_window(Platform::Windows, &program, &args).is_none());
    assert!(could_not_lower(Some(70)));
    assert!(!could_not_lower(Some(101)) && !could_not_lower(None));
}
