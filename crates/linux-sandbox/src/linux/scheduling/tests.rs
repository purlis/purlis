// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The judging of scheduling calls against real processes, laid out as for signals: a shell stands
//! for the supervisor, what it starts is inside the sandbox, and the rest is outside.

use nix::sched::sched_getaffinity;
use rustix::process::getpriority_process;

use super::super::signal::tests::{NOBODY, Sandbox, number, sandbox};
use super::*;

/// The call `nr` with `args` and `mask`, made by the first process inside.
fn says(it: &Sandbox, nr: i64, args: [i64; 3], mask: &[u8]) -> Result<Judged, Errno> {
    let [a, b, c] = args.map(|arg| arg as u64);
    judge(&it.chat(), nr, &[a, b, c, 0, 0, 0], mask)
}

fn nice(pid: i64) -> i32 {
    getpriority_process(Pid::from_raw(i32::try_from(pid).expect("a number"))).expect("read")
}

fn affinity(pid: i64) -> Vec<usize> {
    let pid = nix::unistd::Pid::from_raw(i32::try_from(pid).expect("a number"));
    let set = sched_getaffinity(pid).expect("read");
    (0..CpuSet::count())
        .filter(|cpu| set.is_set(*cpu).expect("a CPU"))
        .collect()
}

/// A mask of the one CPU `cpu`.
fn only(cpu: usize) -> Vec<u8> {
    let mut mask = vec![0; MASK];
    mask[cpu / 8] = 1 << (cpu % 8);
    mask
}

/// Each call that changes one process by its number, on `who`.
fn calls(who: i64) -> [(i64, [i64; 3]); 6] {
    [
        (libc::SYS_setpriority, [0, who, 19]),
        (libc::SYS_ioprio_set, [1, who, 3 << 13]),
        (libc::SYS_sched_setscheduler, [who, 5, 0x1000]),
        (libc::SYS_sched_setparam, [who, 0x1000, 0]),
        (libc::SYS_sched_setattr, [who, 0x1000, 0]),
        (libc::SYS_sched_setaffinity, [who, 128, 0x1000]),
    ]
}

#[test]
fn nothing_outside_the_sandbox_is_scheduled_otherwise() {
    let it = sandbox();
    let outside = i64::from(number(&it.outside));
    let (was_nice, was_on) = (nice(outside), affinity(outside));
    let mask = only(was_on[0]);
    let me = i64::from(std::process::id());
    let supervisor = i64::from(it.world.supervisor);
    for who in [outside, supervisor, me, 1] {
        for (nr, args) in calls(who) {
            assert_eq!(says(&it, nr, args, &mask), Err(REFUSED), "{nr} of {who}");
        }
    }
    assert_eq!((nice(outside), affinity(outside)), (was_nice, was_on));
    for (nr, args) in calls(NOBODY) {
        assert_eq!(says(&it, nr, args, &mask), Err(Errno::ESRCH), "call {nr}");
    }
    for (nr, args) in calls(-1) {
        let why = match nr {
            libc::SYS_setpriority | libc::SYS_ioprio_set | libc::SYS_sched_setaffinity => {
                Errno::ESRCH
            }
            _ => Errno::EINVAL,
        };
        assert_eq!(says(&it, nr, args, &mask), Err(why), "call {nr}");
    }
}

#[test]
fn a_program_names_itself_by_its_number_and_the_kernel_goes_on() {
    let it = sandbox();
    for (nr, args) in calls(i64::from(it.inside[0])) {
        assert_eq!(says(&it, nr, args, &[]), Ok(Judged::Own), "call {nr}");
    }
}

#[test]
fn another_inside_is_given_its_priority_and_its_cpus_by_the_supervisor() {
    let it = sandbox();
    let other = i64::from(it.inside[1]);
    let cpu = affinity(other)[0];
    for (nr, args) in calls(other) {
        let made = says(&it, nr, args, &only(cpu));
        let wanted = match nr {
            libc::SYS_setpriority | libc::SYS_sched_setaffinity => Ok(Judged::Made),
            _ => Err(REFUSED),
        };
        assert_eq!(made, wanted, "call {nr}");
    }
    assert_eq!(nice(other), 19);
    assert_eq!(affinity(other), [cpu]);
    // The kernel's own answer, for a mask that names no CPU.
    let none = says(&it, libc::SYS_sched_setaffinity, [other, 0, 0x1000], &[]);
    assert_eq!(none, Err(Errno::EINVAL));
}

/// A thread's number is its own, and no process's: it is found by the process it is in.
#[test]
fn a_thread_is_judged_by_its_process() {
    let (tell, told) = std::sync::mpsc::channel();
    let (end, ended) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        tell.send(nix::unistd::gettid().as_raw()).expect("told");
        let _ = ended.recv();
    });
    let tid = i64::from(told.recv().expect("its number"));
    let cpu = affinity(tid)[0];
    // The caller is another process, which the thread is none of.
    let mut it = sandbox();
    let mut ask = |supervisor: i32| {
        it.world.supervisor = supervisor;
        let args = [tid, 128, 0x1000];
        says(&it, libc::SYS_sched_setaffinity, args, &only(cpu))
    };
    let own = nix::unistd::getpid().as_raw();
    assert_eq!(ask(own), Err(REFUSED), "a thread of the supervisor's");
    assert_eq!(ask(nix::unistd::getppid().as_raw()), Ok(Judged::Made));
    assert_eq!(affinity(tid), [cpu]);
    drop(end);
    thread.join().expect("the thread ended");
}

#[test]
fn no_more_of_a_mask_is_read_than_there_are_cpus_to_name() {
    let asked = |len: u64| mask_len(&[7, len, 0x1000, 0, 0, 0]);
    assert_eq!(asked(0), 0);
    assert_eq!(asked(8), 8);
    assert_eq!(asked(1 << 20), MASK);
    // The kernel reads the length's low half.
    assert_eq!(asked(1 << 32 | 16), 16);
    let named = |cpu| cpus(&only(cpu)).and_then(|set| set.is_set(cpu));
    assert!((0..CpuSet::count()).all(|cpu| named(cpu) == Ok(true)));
}

/// In a process namespace of its own a program knows itself by its last number, and the supervisor
/// knows no other by the numbers it uses.
#[test]
fn a_caller_is_known_by_its_own_numbers() {
    let read = |status: &[u8]| {
        let it = caller_in(status)?;
        Some((it.tid, it.tgid, it.same_numbers))
    };
    let one = b"Name:\tna\xd0\nTgid:\t41\nNStgid:\t41\nNSpid:\t42\n";
    assert_eq!(read(one), Some((42, 41, true)));
    let two = b"Name:\tchrome\nNStgid:\t41\t1\nNSpid:\t42\t7\n";
    assert_eq!(read(two), Some((7, 1, false)));
    assert_eq!(read(b"Name:\tx\n"), None);
}
