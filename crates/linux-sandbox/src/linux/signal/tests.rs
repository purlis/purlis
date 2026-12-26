// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The judging of signals against real processes: a shell stands for the supervisor, what it
//! starts is inside the sandbox, and this test and what else it starts are outside.

use std::io::{BufRead, BufReader};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

/// A stand-in supervisor, in a group of its own with `inside` below it, and one process `outside`.
pub(in crate::linux) struct Sandbox {
    shell: Child,
    pub outside: Child,
    /// Two processes the shell started, in its group.
    pub inside: [i32; 2],
    pub world: World,
}

pub(in crate::linux) fn sandbox() -> Sandbox {
    let mut shell = Command::new("sh")
        .args([
            "-c",
            "sleep 300 >/dev/null & echo $!; sleep 300 >/dev/null & echo $!; wait; wait; exec sleep 300",
        ])
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()
        .expect("a shell");
    let mut said = BufReader::new(shell.stdout.take().expect("its output")).lines();
    let mut next = || -> i32 {
        let line = said.next().expect("a line").expect("read");
        line.parse().expect("a process number")
    };
    let inside = [next(), next()];
    let mut world = World::new().expect("a world");
    world.supervisor = number(&shell);
    let outside = Command::new("sleep").arg("300").spawn().expect("a sleep");
    Sandbox {
        shell,
        outside,
        inside,
        world,
    }
}

pub(in crate::linux) fn number(child: &Child) -> i32 {
    i32::try_from(child.id()).expect("a process number")
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        for pid in self.inside {
            if walk::parent(pid) == Some(number(&self.shell)) {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(pid),
                    nix::sys::signal::Signal::SIGKILL,
                );
            }
        }
        for child in [&mut self.shell, &mut self.outside] {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Sandbox {
    /// The first process inside, as the caller.
    pub fn chat(&self) -> Chat<'_> {
        Chat {
            tid: self.inside[0],
            tgid: self.inside[0],
            world: &self.world,
            resolve: super::super::walk::Resolve::default(),
        }
    }

    /// What the call `nr` with `args`, made by the first process inside, comes to.
    fn judge(&self, nr: i64, args: [i64; 4]) -> Result<Judged, Errno> {
        let [a, b, c, d] = args.map(|arg| arg as u64);
        judge(&self.chat(), nr, &[a, b, c, d, 0, 0])
    }

    fn says(&self, nr: i64, args: [i64; 4]) -> String {
        said(&self.judge(nr, args))
    }
}

/// A judging in words: who is sent it, in order.
fn said(judged: &Result<Judged, Errno>) -> String {
    match judged {
        Err(why) => format!("{why:?}"),
        Ok(Judged::Own) => "own".to_owned(),
        Ok(Judged::There) => "there".to_owned(),
        Ok(Judged::Send(sending)) => {
            let mut to: Vec<i32> = sending.to.iter().map(|held| held.pid).collect();
            to.sort_unstable();
            format!("sent {to:?}")
        }
    }
}

fn ended(pid: i32) -> bool {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        if walk::parent(pid).is_none() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// The number no process has: above the most the kernel gives.
pub(in crate::linux) const NOBODY: i64 = 0x3fff_ffff;

#[test]
fn a_signal_reaches_a_process_inside_the_sandbox_and_none_outside() {
    let mut it = sandbox();
    let [own, other] = it.inside.map(i64::from);
    let supervisor = i64::from(it.world.supervisor);
    let outside = i64::from(number(&it.outside));
    let me = i64::from(std::process::id());

    let kill = |pid| it.says(libc::SYS_kill, [pid, 15, 0, 0]);
    assert_eq!(kill(own), "own");
    assert_eq!(kill(other), format!("sent [{other}]"));
    assert_eq!(kill(supervisor), "EPERM", "the supervisor itself");
    assert_eq!(kill(outside), "EPERM");
    assert_eq!(kill(me), "EPERM", "what started the supervisor");
    assert_eq!(kill(1), "EPERM");
    assert_eq!(kill(NOBODY), "ESRCH");

    // Asking whether one is there sends nothing, and answers the same way.
    assert_eq!(it.says(libc::SYS_kill, [other, 0, 0, 0]), "there");
    assert_eq!(it.says(libc::SYS_kill, [outside, 0, 0, 0]), "EPERM");
    assert_eq!(it.says(libc::SYS_kill, [other, 65, 0, 0]), "EINVAL");
    assert_eq!(it.says(libc::SYS_kill, [other, -1, 0, 0]), "EINVAL");

    let Ok(Judged::Send(sending)) = it.judge(libc::SYS_kill, [other, 9, 0, 0]) else {
        panic!("a signal to a process inside is sent");
    };
    sending.send(&it.world);
    assert!(ended(it.inside[1]), "it was signalled");
    assert!(it.outside.try_wait().expect("asked").is_none());
}

#[test]
fn a_signal_to_a_group_or_to_every_process_comes_to_those_inside_alone() {
    let mut it = sandbox();
    let [own, other] = it.inside;
    let group = i64::from(it.world.supervisor);
    let outside = number(&it.outside);

    // The shell leads the group and is not inside it all the same.
    let both = format!("sent {:?}", {
        let mut both = [own, other];
        both.sort_unstable();
        both
    });
    assert_eq!(it.says(libc::SYS_kill, [0, 15, 0, 0]), both);
    assert_eq!(it.says(libc::SYS_kill, [-group, 15, 0, 0]), both);
    assert_eq!(it.says(libc::SYS_kill, [-group, 0, 0, 0]), "there");
    // Every process is every other one than the caller's.
    assert_eq!(
        it.says(libc::SYS_kill, [-1, 15, 0, 0]),
        format!("sent [{other}]")
    );
    let theirs = group_of(outside).expect("its group");
    assert_eq!(
        it.says(libc::SYS_kill, [-i64::from(theirs), 15, 0, 0]),
        "EPERM"
    );
    assert_eq!(it.says(libc::SYS_kill, [-NOBODY, 15, 0, 0]), "ESRCH");
    assert_eq!(
        it.says(libc::SYS_kill, [i64::from(i32::MIN), 15, 0, 0]),
        "ESRCH"
    );

    let Ok(Judged::Send(sending)) = it.judge(libc::SYS_kill, [-group, 9, 0, 0]) else {
        panic!("a signal to a group is sent");
    };
    sending.send(&it.world);
    assert!(ended(own) && ended(other), "both were signalled");
    assert!(it.shell.try_wait().expect("asked").is_none());
    assert!(it.outside.try_wait().expect("asked").is_none());
}

#[test]
fn a_signal_no_safe_call_sends_goes_to_the_callers_own_process_alone() {
    let it = sandbox();
    let [own, other] = it.inside.map(i64::from);
    let outside = i64::from(number(&it.outside));

    for nr in [
        libc::SYS_tgkill,
        libc::SYS_rt_tgsigqueueinfo,
        libc::SYS_rt_sigqueueinfo,
        libc::SYS_tkill,
    ] {
        assert_eq!(it.says(nr, [own, own, 10, 0]), "own", "call {nr}");
        assert_eq!(it.says(nr, [other, other, 10, 0]), "EPERM", "call {nr}");
        assert_eq!(it.says(nr, [outside, outside, 10, 0]), "EPERM", "call {nr}");
        assert_eq!(it.says(nr, [NOBODY, NOBODY, 10, 0]), "ESRCH", "call {nr}");
        assert_eq!(it.says(nr, [-1, -1, 10, 0]), "EINVAL", "call {nr}");
        assert_eq!(it.says(nr, [0, 0, 10, 0]), "EINVAL", "call {nr}");
    }
    // A real-time signal: held back from another process, the kernel's for the caller's own.
    assert_eq!(it.says(libc::SYS_kill, [other, 40, 0, 0]), "EPERM");
    assert_eq!(it.says(libc::SYS_kill, [own, 40, 0, 0]), "own");

    // Who a descriptor's signals go to.
    let owner = |pid| it.says(libc::SYS_fcntl, [3, i64::from(libc::F_SETOWN), pid, 0]);
    assert_eq!(owner(own), "own");
    assert_eq!(owner(0), "own");
    for pid in [other, outside, -own, -1, 1] {
        assert_eq!(owner(pid), "EPERM", "{pid}");
    }
}

/// `pidfd_send_signal` names its process by a descriptor of the caller's: here the caller is this
/// test, which holds them.
#[test]
fn a_signal_through_a_descriptor_is_judged_by_the_process_it_holds() {
    let mut it = sandbox();
    let me = nix::unistd::getpid().as_raw();
    let says = |fd: i32, raw: u64, info: u64, flags: u64| {
        let chat = Chat {
            tid: me,
            tgid: me,
            world: &it.world,
            resolve: super::super::walk::Resolve::default(),
        };
        let args = [fd as u64, raw, info, flags, 0, 0];
        said(&judge(&chat, libc::SYS_pidfd_send_signal, &args))
    };
    let other = it.inside[1];
    let inside_it = Held::open(other).expect("held");
    let outside = Held::open(number(&it.outside)).expect("held");
    let supervisor = Held::open(it.world.supervisor).expect("held");
    let file = std::fs::File::open("/dev/null").expect("a file");

    assert_eq!(
        says(inside_it.fd.as_raw_fd(), 15, 0, 0),
        format!("sent [{other}]")
    );
    assert_eq!(says(inside_it.fd.as_raw_fd(), 0, 0, 0), "there");
    assert_eq!(says(inside_it.fd.as_raw_fd(), 15, 0, 1), "EINVAL", "a flag");
    assert_eq!(says(inside_it.fd.as_raw_fd(), 15, 8, 0), "EPERM", "a value");
    assert_eq!(says(outside.fd.as_raw_fd(), 15, 0, 0), "EPERM");
    assert_eq!(says(supervisor.fd.as_raw_fd(), 15, 0, 0), "EPERM");
    assert_eq!(says(file.as_raw_fd(), 15, 0, 0), "EBADF", "no pidfd");
    assert_eq!(says(-1, 15, 0, 0), "EBADF");

    // One whose process has ended and been reaped names nobody, whoever has its number now.
    it.outside.kill().expect("killed");
    let status = it.outside.wait().expect("reaped");
    assert_eq!(status.signal(), Some(9));
    let chat = Chat {
        tid: me,
        tgid: me,
        world: &it.world,
        resolve: super::super::walk::Resolve::default(),
    };
    let args = [outside.fd.as_raw_fd() as u64, 15, 0, 0, 0, 0];
    assert_eq!(
        said(&judge(&chat, libc::SYS_pidfd_send_signal, &args)),
        "ESRCH"
    );
    assert!(!outside.still());
}

/// The judging is made here only for a Landlock with no scope for signals.
#[test]
fn a_kernel_that_scopes_signals_judges_them_itself() {
    assert!((1..=5).all(judged_here));
    assert!(!judged_here(6));
}

/// The kernel cuts a program's name at 15 bytes, wherever that falls in a letter: such a program
/// is a process as any other.
#[test]
fn a_program_whose_name_is_no_text_is_found_as_any_other() {
    let status =
        b"Name:\tname\xd0\nUmask:\t0002\nState:\tS (sleeping)\nTgid:\t41\nPid:\t42\nPPid:\t7\n";
    assert_eq!(walk::number_in(status, "Tgid:"), Some(41));
    assert_eq!(walk::number_in(status, "PPid:"), Some(7));
    // A name may hold a bracket and what looks like the numbers after it.
    let stat = b"42 (na) S 1 2\xd0) S 7 41 41 0 -1 4194304 0 0";
    assert_eq!(group_in(stat), Some(41));
}
