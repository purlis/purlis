// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The compiled filters, read: each run on a call the way the kernel runs a classic BPF program
//! on `seccomp_data`, and the strongest action of them all taken, as the kernel takes it.

use super::*;

/// The `seccomp_data` of a call `nr` with `args`, on this architecture.
fn data(nr: u32, args: [u64; 6]) -> Vec<u8> {
    let arch: u32 = if cfg!(target_arch = "x86_64") {
        0xc000_003e
    } else {
        0xc000_00b7
    };
    let mut out = Vec::new();
    out.extend(nr.to_ne_bytes());
    out.extend(arch.to_ne_bytes());
    out.extend(0u64.to_ne_bytes());
    for arg in args {
        out.extend(arg.to_ne_bytes());
    }
    out
}

/// What one program returns for `data`.
fn run(program: &[seccompiler::sock_filter], data: &[u8]) -> u32 {
    let word = |at: u32| {
        let at = at as usize;
        u32::from_ne_bytes(data[at..at + 4].try_into().expect("a word"))
    };
    let (mut acc, mut pc) = (0u32, 0usize);
    loop {
        let it = &program[pc];
        pc += 1;
        let jump = |taken: bool| usize::from(if taken { it.jt } else { it.jf });
        match it.code {
            0x20 => acc = word(it.k),
            0x54 => acc &= it.k,
            0x05 => pc += it.k as usize,
            0x15 => pc += jump(acc == it.k),
            0x25 => pc += jump(acc > it.k),
            0x35 => pc += jump(acc >= it.k),
            0x45 => pc += jump(acc & it.k != 0),
            0x06 => return it.k,
            other => panic!("an instruction this reading does not know: {other:#x}"),
        }
    }
}

/// What every filter the chat applies returns for a call, the strongest first, as the kernel
/// ranks actions.
fn verdict(nr: i64, args: [u64; 6]) -> u32 {
    verdict_of(nr, args, false)
}

/// The same, where the supervisor judges the chat's signals (`signals`).
fn verdict_of(nr: i64, args: [u64; 6], signals: bool) -> u32 {
    let data = data(u32::try_from(nr).expect("a call number"), args);
    let mut all: Vec<Vec<seccompiler::sock_filter>> = refused().expect("compiled");
    if signals {
        all.push(owners_refused().expect("compiled"));
    }
    all.push(
        supervised(signals)
            .expect("compiled")
            .into_iter()
            .map(|it| seccompiler::sock_filter {
                code: it.code,
                jt: it.jt,
                jf: it.jf,
                k: it.k,
            })
            .collect(),
    );
    all.iter()
        .map(|program| run(program, &data))
        .min_by_key(|action| (*action & libc::SECCOMP_RET_ACTION_FULL) as i32)
        .expect("a filter")
}

fn errno(code: i32) -> u32 {
    libc::SECCOMP_RET_ERRNO | u32::try_from(code).expect("an error")
}

#[test]
fn every_file_call_a_path_decides_goes_to_the_supervisor() {
    for nr in [
        libc::SYS_openat,
        libc::SYS_openat2,
        libc::SYS_mkdirat,
        libc::SYS_renameat2,
        libc::SYS_linkat,
        libc::SYS_symlinkat,
        libc::SYS_unlinkat,
        libc::SYS_fchmodat,
        libc::SYS_utimensat,
        libc::SYS_connect,
        libc::SYS_listen,
        libc::SYS_bind,
    ] {
        assert_eq!(
            verdict(nr, [0; 6]),
            libc::SECCOMP_RET_USER_NOTIF,
            "call {nr}"
        );
    }
    // A path-only open is the kernel's.
    let path_only = u64::try_from(libc::O_PATH).expect("a flag");
    assert_eq!(
        verdict(libc::SYS_openat, [0, 0, path_only, 0, 0, 0]),
        libc::SECCOMP_RET_ALLOW
    );
}

#[test]
fn a_file_s_owner_and_extended_attributes_are_never_changed() {
    for nr in [
        libc::SYS_setxattr,
        libc::SYS_lsetxattr,
        libc::SYS_fsetxattr,
        libc::SYS_removexattr,
        libc::SYS_lremovexattr,
        libc::SYS_fremovexattr,
        SYS_SETXATTRAT,
        SYS_REMOVEXATTRAT,
    ] {
        assert_eq!(verdict(nr, [0; 6]), errno(libc::EOPNOTSUPP), "call {nr}");
    }
    for nr in [libc::SYS_fchown, libc::SYS_fchownat] {
        assert_eq!(verdict(nr, [0; 6]), errno(libc::EPERM), "call {nr}");
    }
    #[cfg(target_arch = "x86_64")]
    for nr in [libc::SYS_chown, libc::SYS_lchown] {
        assert_eq!(verdict(nr, [0; 6]), errno(libc::EPERM), "call {nr}");
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn every_call_of_the_x32_abi_is_refused() {
    for nr in [
        libc::SYS_openat,
        libc::SYS_open,
        libc::SYS_connect,
        libc::SYS_rename,
        libc::SYS_read,
    ] {
        let x32 = i64::from(X32_BIT) | nr;
        assert_eq!(verdict(x32, [0; 6]), errno(libc::ENOSYS), "x32 call {nr}");
    }
    for nr in [libc::SYS_utime, libc::SYS_utimes, libc::SYS_futimesat] {
        assert_eq!(verdict(nr, [0; 6]), errno(libc::ENOSYS), "call {nr}");
    }
    assert_eq!(verdict(libc::SYS_read, [0; 6]), libc::SECCOMP_RET_ALLOW);
}

/// What the filters that leave a program no namespace return for a call (#3298, D-2050-25).
fn without_namespaces(nr: i64, args: [u64; 6]) -> u32 {
    let data = data(u32::try_from(nr).expect("a call number"), args);
    namespaces_refused()
        .expect("compiled")
        .iter()
        .map(|program| run(program, &data))
        .min_by_key(|action| (*action & libc::SECCOMP_RET_ACTION_FULL) as i32)
        .expect("a filter")
}

/// What a runner's host starts in a terminal makes no namespace of any kind, by `clone` or
/// `unshare`, and `clone3`, whose flags a filter cannot read, is answered as a kernel without
/// it: programs fall back to `clone` (#3298, D-2050-25). A thread, a process and a descriptor
/// table of its own are made as before.
#[test]
fn a_program_without_namespaces_makes_none_and_still_makes_threads_and_processes() {
    for flag in NAMESPACES {
        let flag = u64::try_from(flag).expect("a flag");
        for nr in [libc::SYS_clone, libc::SYS_unshare] {
            assert_eq!(
                without_namespaces(nr, [flag, 0, 0, 0, 0, 0]),
                errno(libc::EPERM),
                "call {nr} with {flag:#x}"
            );
        }
    }
    let user_and_net = u64::try_from(libc::CLONE_NEWUSER | libc::CLONE_NEWNET).expect("flags");
    assert_eq!(
        without_namespaces(libc::SYS_unshare, [user_and_net, 0, 0, 0, 0, 0]),
        errno(libc::EPERM)
    );
    assert_eq!(
        without_namespaces(libc::SYS_clone3, [0; 6]),
        errno(libc::ENOSYS)
    );

    let thread = u64::try_from(
        libc::CLONE_VM
            | libc::CLONE_FS
            | libc::CLONE_FILES
            | libc::CLONE_SIGHAND
            | libc::CLONE_THREAD
            | libc::CLONE_SYSVSEM
            | libc::CLONE_SETTLS
            | libc::CLONE_PARENT_SETTID
            | libc::CLONE_CHILD_CLEARTID,
    )
    .expect("flags");
    let fork = u64::try_from(libc::SIGCHLD | libc::CLONE_CHILD_SETTID | libc::CLONE_CHILD_CLEARTID)
        .expect("flags");
    for flags in [thread, fork] {
        assert_eq!(
            without_namespaces(libc::SYS_clone, [flags, 0, 0, 0, 0, 0]),
            libc::SECCOMP_RET_ALLOW,
            "{flags:#x}"
        );
    }
    let files = u64::try_from(libc::CLONE_FILES).expect("a flag");
    assert_eq!(
        without_namespaces(libc::SYS_unshare, [files, 0, 0, 0, 0, 0]),
        libc::SECCOMP_RET_ALLOW
    );
    assert_eq!(
        without_namespaces(libc::SYS_read, [0; 6]),
        libc::SECCOMP_RET_ALLOW
    );
}

/// The wrap's own filters leave namespaces as the machine leaves them (D-2050-16, as scoped back
/// to runners): on a desktop a wrapped chat runs what it ran before.
#[test]
fn the_wraps_own_filters_leave_namespaces_to_the_machine() {
    let user = u64::try_from(libc::CLONE_NEWUSER).expect("a flag");
    assert_eq!(
        verdict(libc::SYS_unshare, [user, 0, 0, 0, 0, 0]),
        libc::SECCOMP_RET_ALLOW
    );
    assert_eq!(
        verdict(libc::SYS_clone, [user | 17, 0, 0, 0, 0, 0]),
        libc::SECCOMP_RET_ALLOW
    );
}

/// `clone3` starts a process in any control group of the user's (`CLONE_INTO_CGROUP`), its flags
/// in memory no filter reads. It is answered as by a kernel without it, for every chat (#10268).
#[test]
fn no_chat_starts_a_process_in_another_control_group() {
    assert_eq!(verdict(libc::SYS_clone3, [0; 6]), errno(libc::ENOSYS));
}

#[test]
fn a_program_held_to_named_folders_makes_no_file_in_memory() {
    let args = [0; 6];
    let call = data(
        u32::try_from(libc::SYS_memfd_create).expect("a call number"),
        args,
    );
    let held = memory_files_refused().expect("compiled");
    assert_eq!(run(&held, &call), errno(libc::ENOSYS));
    // The wrap's filters for every chat leave it to the program.
    assert_eq!(
        verdict(libc::SYS_memfd_create, args),
        libc::SECCOMP_RET_ALLOW
    );
    // And it is the one call this filter names.
    let other = data(u32::try_from(libc::SYS_read).expect("a call number"), args);
    assert_eq!(run(&held, &other), libc::SECCOMP_RET_ALLOW);
}

/// Ruling 10 on #7180 (#10268): where Landlock has no scope for signals, every call that sends one
/// is the supervisor's, and so is each way to say who a descriptor's signals go to: with `O_ASYNC`
/// and `F_SETSIG` the kernel sends that process any signal at all.
#[test]
fn a_signal_is_the_supervisors_only_where_landlock_does_not_hold_it() {
    let own = |command: i32| [3, u64::try_from(command).expect("a command"), 1, 0, 0, 0];
    let calls = [
        (libc::SYS_kill, [1, 9, 0, 0, 0, 0]),
        (libc::SYS_tkill, [1, 9, 0, 0, 0, 0]),
        (libc::SYS_tgkill, [1, 1, 9, 0, 0, 0]),
        (libc::SYS_rt_sigqueueinfo, [1, 9, 0, 0, 0, 0]),
        (libc::SYS_rt_tgsigqueueinfo, [1, 1, 9, 0, 0, 0]),
        (libc::SYS_pidfd_send_signal, [3, 9, 0, 0, 0, 0]),
        (libc::SYS_fcntl, own(libc::F_SETOWN)),
    ];
    for (nr, args) in calls {
        assert_eq!(
            verdict_of(nr, args, true),
            libc::SECCOMP_RET_USER_NOTIF,
            "call {nr}"
        );
        assert_eq!(verdict(nr, args), libc::SECCOMP_RET_ALLOW, "call {nr}");
    }
    let by_structure = [
        (
            libc::SYS_fcntl,
            [
                0,
                libc::F_SETFL as u64,
                (libc::O_ASYNC | libc::O_NONBLOCK) as u64,
                0,
                0,
                0,
            ],
        ),
        (libc::SYS_ioctl, own(0x5452)),
        (libc::SYS_fcntl, own(15)),
        (libc::SYS_ioctl, own(0x8901)),
        (libc::SYS_ioctl, own(0x8902)),
    ];
    for (nr, args) in by_structure {
        assert_eq!(verdict_of(nr, args, true), errno(libc::EPERM), "{args:?}");
        // What the upper half of the command holds does not steer it past.
        let mut high = args;
        high[1] |= 1 << 32;
        assert_eq!(verdict_of(nr, high, true), errno(libc::EPERM), "{high:?}");
        assert_eq!(verdict(nr, args), libc::SECCOMP_RET_ALLOW, "{args:?}");
    }
    for command in [libc::F_GETFL, libc::F_SETFL, libc::F_SETFD, libc::F_GETOWN] {
        assert_eq!(
            verdict_of(libc::SYS_fcntl, own(command), true),
            libc::SECCOMP_RET_ALLOW,
            "fcntl {command}"
        );
    }
    // Every file call is still the supervisor's.
    assert_eq!(
        verdict_of(libc::SYS_openat, [0; 6], true),
        libc::SECCOMP_RET_USER_NOTIF
    );
}

/// #10268: a CPU limit set on another process ends it, as a signal would, at every Landlock.
#[test]
fn a_chat_sets_its_own_limits_and_no_other_process_s() {
    let set = |pid: u64, new: u64| verdict(libc::SYS_prlimit64, [pid, 0, new, 0, 0, 0]);
    assert_eq!(set(0, 0x7fff_0000), libc::SECCOMP_RET_ALLOW, "its own");
    assert_eq!(set(77, 0), libc::SECCOMP_RET_ALLOW, "asked, not set");
    assert_eq!(set(77, 0x7fff_0000), errno(libc::EPERM));
    // An address whose low half is zero is one all the same.
    assert_eq!(set(77, 1 << 32), errno(libc::EPERM));
    assert_eq!(
        set(1 << 32, 1 << 32),
        libc::SECCOMP_RET_ALLOW,
        "0, to the kernel"
    );
}

/// #10423: a call that changes how a process is scheduled is the caller's own where it names 0, the
/// supervisor's to judge where it names a number, and refused where it names a group or a user.
#[test]
fn a_chat_schedules_itself_and_any_other_by_the_supervisor() {
    let process = 0;
    let io_process = 1;
    let calls = |who: u64| {
        [
            (libc::SYS_setpriority, [process, who, 19, 0, 0, 0]),
            (libc::SYS_ioprio_set, [io_process, who, 3 << 13, 0, 0, 0]),
            (libc::SYS_sched_setscheduler, [who, 5, 0x1000, 0, 0, 0]),
            (libc::SYS_sched_setparam, [who, 0x1000, 0, 0, 0, 0]),
            (libc::SYS_sched_setattr, [who, 0x1000, 0, 0, 0, 0]),
            (libc::SYS_sched_setaffinity, [who, 128, 0x1000, 0, 0, 0]),
        ]
    };
    for (nr, args) in calls(0) {
        assert_eq!(verdict(nr, args), libc::SECCOMP_RET_ALLOW, "call {nr}");
    }
    // Zero to the kernel, which reads the low half alone.
    for (nr, args) in calls(1 << 32) {
        assert_eq!(verdict(nr, args), libc::SECCOMP_RET_ALLOW, "call {nr}");
    }
    for who in [1, 77, u64::from(u32::MAX), (1 << 32) | 77] {
        for (nr, args) in calls(who) {
            assert_eq!(
                verdict(nr, args),
                libc::SECCOMP_RET_USER_NOTIF,
                "call {nr} of {who}"
            );
        }
    }
    // Every process of a group (its own, 0, holds the supervisor), or of this user.
    for who in [0, 77] {
        for which in [1u64, 2, 3] {
            let args = [which, who, 19, 0, 0, 0];
            assert_eq!(verdict(libc::SYS_setpriority, args), errno(libc::EPERM));
            let steered = [which | 1 << 32, who, 19, 0, 0, 0];
            assert_eq!(verdict(libc::SYS_setpriority, steered), errno(libc::EPERM));
        }
        for which in [0, 2, 3] {
            let args = [which, who, 3 << 13, 0, 0, 0];
            assert_eq!(verdict(libc::SYS_ioprio_set, args), errno(libc::EPERM));
        }
    }
    // Asking is no change.
    for nr in [
        libc::SYS_getpriority,
        libc::SYS_ioprio_get,
        libc::SYS_sched_getaffinity,
        libc::SYS_sched_getattr,
    ] {
        assert_eq!(verdict(nr, [77; 6]), libc::SECCOMP_RET_ALLOW, "call {nr}");
    }
}
