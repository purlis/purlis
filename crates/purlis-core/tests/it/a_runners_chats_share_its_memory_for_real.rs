// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One chat's build cannot push another's into being ended** (#10429): real processes that
//! take real memory, read from the real `/proc` and ended for real, on a runner a test makes
//! small. Only the runner's own limit and total are files the test writes, the total being what
//! the chats' processes hold, so that nothing else on the machine is ever short of memory.

#![cfg(target_os = "linux")]

use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use purlis_core::runnermemory::{Ended, Event, Leader, Owner, Process, System, Watch, told};

const MIB: u64 = 1024 * 1024;

/// How many looks a cost is taken over: five seconds of them near the end, twenty-five with room.
const LOOKS: u32 = 50;

/// A chat: a shell that stays, with a build under it that takes `step` MiB `times` times over.
struct Chat {
    owner: Owner,
    shell: Child,
}

impl Chat {
    fn building(chat: u32, step: u32, times: u32) -> Chat {
        let build = format!(
            "perl -e 'my @held; for my $n (1..{times}) {{ \
             push @held, chr(65 + $n % 26) x ({step} * 1048576); \
             select(undef, undef, undef, 0.05) }} sleep 120' & wait; sleep 120"
        );
        let mut shell = Command::new("sh");
        shell
            .args(["-c", &build])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let shell = purlis_core::forklock::spawn(&mut shell).unwrap();
        Chat {
            owner: Owner { house: 1, chat },
            shell,
        }
    }

    fn runs(&self) -> (Owner, Leader) {
        (self.owner, System::this().leader(self.shell.id()).unwrap())
    }

    /// Its build, while it runs.
    fn build(&self, processes: &[Process]) -> Option<Process> {
        processes
            .iter()
            .find(|one| one.parent == self.shell.id() && one.name == "perl")
            .cloned()
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        use rustix::process::{Pid, Signal, kill_process_group};
        if let Some(group) = Pid::from_raw(self.shell.id().cast_signed()) {
            let _ = kill_process_group(group, Signal::KILL);
        }
        let _ = self.shell.wait();
    }
}

/// A runner of `limit` bytes, whose processes are this machine's.
struct Runner {
    cgroup: tempfile::TempDir,
    system: System,
}

impl Runner {
    fn of(limit: u64) -> Runner {
        let cgroup = tempfile::tempdir().unwrap();
        std::fs::write(cgroup.path().join("memory.max"), limit.to_string()).unwrap();
        std::fs::write(cgroup.path().join("memory.events"), "oom_kill 0\n").unwrap();
        let system = System::at("/proc", cgroup.path());
        let runner = Runner { cgroup, system };
        runner.holds(0);
        runner
    }

    fn holds(&self, bytes: u64) {
        let stat = format!("anon {bytes}\n");
        std::fs::write(self.cgroup.path().join("memory.stat"), stat).unwrap();
    }
}

/// What the chats hold: each one's shell, and what it started.
fn held(processes: &[Process], chats: &[(Owner, Leader)]) -> u64 {
    processes
        .iter()
        .filter(|one| {
            chats
                .iter()
                .any(|(_, shell)| one.pid == shell.pid || one.parent == shell.pid)
        })
        .map(|one| one.bytes)
        .sum()
}

#[test]
fn the_chat_whose_build_takes_the_runners_memory_loses_it_and_the_others_builds_run_on() {
    purlis_core::unsteered!();
    // 1 GiB keeps 256 MiB back, so three chats share 256 MiB each.
    let runner = Runner::of(1024 * MIB);
    let greedy = Chat::building(1, 25, 60);
    let steady = [Chat::building(2, 25, 5), Chat::building(3, 25, 6)];
    let chats = [greedy.runs(), steady[0].runs(), steady[1].runs()];

    let mut watch = Watch::new(runner.system.clone());
    let mut ended: Vec<Ended> = Vec::new();
    let mut most = 0;
    let began = Instant::now();
    let mut until = began + Duration::from_secs(60);
    while Instant::now() < until {
        let now = held(&runner.system.processes(), &chats);
        most = most.max(now);
        runner.holds(now);
        for event in watch.look(&chats, &|| 0, Instant::now(), &mut |one| {
            runner.system.end(one)
        }) {
            match event {
                Event::Ended(one) => {
                    // Looked at a while longer: nobody else is ended after it.
                    until = Instant::now() + Duration::from_secs(3);
                    ended.push(one);
                }
                Event::ByTheKernel { .. } => panic!("the kernel ended nothing here"),
            }
        }
        std::thread::sleep(watch.again_after());
    }

    let [one] = ended.as_slice() else {
        panic!("one process is ended, and once: {ended:?}");
    };
    assert_eq!(one.owner, greedy.owner);
    assert_eq!(one.process.name, "perl");
    assert!(one.chat > one.share, "only a chat past its share: {one:?}");
    assert_eq!((one.share, one.chats), (256 * MIB, 3));
    assert!(most < 1024 * MIB, "it never ran out: {} MiB", most / MIB);
    let left = runner.system.processes();
    assert_eq!(greedy.build(&left), None, "its build has gone");
    for chat in &steady {
        assert!(chat.build(&left).is_some(), "a chat within its share");
    }
    let said = told(one);
    assert!(said.contains("`perl`"), "{said}");
    assert!(said.contains(&format!("pid {}", one.process.pid)), "{said}");
}

/// **The looks cost little** (#10429): said on stderr, for one who runs it alone, and held to
/// more than they take. In a sandboxed chat every file opened is checked first, which costs far more
/// than reading it, and the host pays none of that: what opening each process's two files costs
/// here is measured, and allowed besides.
#[test]
fn the_looks_cost_a_small_part_of_one_cpu() {
    purlis_core::unsteered!();
    let cpu = || {
        use rustix::time::{ClockId, clock_gettime};
        let spent = clock_gettime(ClockId::ThreadCPUTime);
        Duration::new(
            spent.tv_sec.try_into().unwrap(),
            spent.tv_nsec.try_into().unwrap(),
        )
    };
    let chats = [
        Chat::building(1, 25, 8),
        Chat::building(2, 25, 1),
        Chat::building(3, 25, 1),
    ];
    let runs: Vec<_> = chats.iter().map(Chat::runs).collect();
    std::thread::sleep(Duration::from_secs(2));
    let runner = Runner::of(1024 * MIB);
    let listed = std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter(|one| {
            one.file_name()
                .to_str()
                .is_some_and(|name| name.parse::<u32>().is_ok())
        })
        .count();
    let before = cpu();
    for _ in 0..200 {
        std::fs::read_to_string("/proc/self/stat").unwrap();
    }
    let opens = (cpu() - before) / 200 * 2 * u32::try_from(listed).unwrap();
    // With room; near the end; and short, which lasts only until one is ended: every process is
    // listed then, and here one is chosen each time and never ended. What the chats hold is not in
    // it: these share nothing, so none is measured page by page.
    for (case, holds, every, most) in [
        ("with room", 0, Duration::from_millis(500), 0.05),
        ("near its end", 600 * MIB, Duration::from_millis(100), 0.25),
        ("short", 1000 * MIB, Duration::from_millis(100), 0.5),
    ] {
        runner.holds(holds);
        let mut watch = Watch::new(runner.system.clone());
        let (wall, spent) = (Instant::now(), cpu());
        for look in 0..LOOKS {
            watch.look(&runs, &|| 0, wall + every * look, &mut |_| false);
        }
        let (wall, spent) = (wall.elapsed() / LOOKS, (cpu() - spent) / LOOKS);
        let part = spent.as_secs_f64() / every.as_secs_f64();
        writeln!(
            std::io::stderr(),
            "{case}, {listed} processes: a look takes {wall:?}, {spent:?} of a CPU: {:.3}% of one",
            part * 100.0
        )
        .unwrap();
        assert!(
            spent < every.mul_f64(most) + opens,
            "{case}: {spent:?} of a CPU every {every:?}, where opening the files takes {opens:?}"
        );
    }
}

/// **Only what processes share is measured page by page** (#10429), which for a large one takes
/// longer than a short runner has: a fork that runs its parent's program shares, one that runs a
/// program of its own does not.
#[test]
fn a_fork_shares_its_parents_memory_until_it_runs_a_program() {
    purlis_core::unsteered!();
    let mut chat = Command::new("perl");
    chat.args([
        "-e",
        "my $held = chr(65) x (40 * 1048576); \
         if (!fork) { sleep 120; exit } \
         if (!fork) { exec \"sleep\", \"120\" } \
         sleep 120",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .process_group(0);
    let chat = Chat {
        owner: Owner { house: 1, chat: 1 },
        shell: purlis_core::forklock::spawn(&mut chat).unwrap(),
    };
    let system = System::this();
    let until = Instant::now() + Duration::from_secs(30);
    let (parent, fork, program) = loop {
        let all = system.processes();
        let of = |parent: bool, name: &str| {
            let one = all.iter().find(|one| {
                let pid = if parent { one.pid } else { one.parent };
                pid == chat.shell.id() && one.name == name
            });
            one.cloned()
        };
        if let (Some(parent), Some(fork), Some(program)) =
            (of(true, "perl"), of(false, "perl"), of(false, "sleep"))
        {
            break (parent, fork, program);
        }
        assert!(Instant::now() < until, "its forks started");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(parent.shares && fork.shares && !program.shares);
    // Each says all it holds; measured, what they share is in the two together once.
    let said = parent.bytes + fork.bytes;
    let measured = system.exactly(parent).bytes + system.exactly(fork).bytes;
    assert!(said >= 80 * MIB, "{said}");
    assert!(measured < said - 30 * MIB, "{measured} of {said}");
}
