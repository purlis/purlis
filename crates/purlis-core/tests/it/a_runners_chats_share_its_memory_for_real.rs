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

use purlis_core::runnermemory::{End, Ended, Event, Owner, Process, System, Watch, told};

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

    fn runs(&self) -> (Owner, u32) {
        (self.owner, self.shell.id())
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
fn held(processes: &[Process], chats: &[(Owner, u32)]) -> u64 {
    processes
        .iter()
        .filter(|one| {
            chats
                .iter()
                .any(|(_, shell)| one.pid == *shell || one.parent == *shell)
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
        for event in watch.look(&chats, Instant::now(), &mut |one| runner.system.end(one)) {
            match event {
                Event::Ended(one) => {
                    // Looked at a while longer: nobody else is ended after it.
                    until = Instant::now() + Duration::from_secs(3);
                    ended.push(one);
                }
                Event::Unseen { .. } => panic!("the kernel ended nothing here"),
            }
        }
        std::thread::sleep(watch.again_after());
    }

    let [one] = ended.as_slice() else {
        panic!("one process is ended, and once: {ended:?}");
    };
    assert_eq!((one.owner, one.by), (greedy.owner, End::Purlis));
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
/// than reading it, and the host pays none of that: the room left here is for a chat that runs this.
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
    let listed = runner.system.processes().len();
    // With room; near the end; and short, which lasts only until one is ended: every chat's
    // process is measured exactly then, and here one is chosen each time and never ended.
    for (case, holds, every, most) in [
        ("with room", 0, Duration::from_millis(500), 0.05),
        ("near its end", 600 * MIB, Duration::from_millis(100), 0.25),
        ("short", 1000 * MIB, Duration::from_millis(100), 1.0),
    ] {
        runner.holds(holds);
        let mut watch = Watch::new(runner.system.clone());
        let (wall, spent) = (Instant::now(), cpu());
        for look in 0..LOOKS {
            watch.look(&runs, wall + every * look, &mut |_| false);
        }
        let (wall, spent) = (wall.elapsed() / LOOKS, (cpu() - spent) / LOOKS);
        let part = spent.as_secs_f64() / every.as_secs_f64();
        writeln!(
            std::io::stderr(),
            "{case}, {listed} processes: a look takes {wall:?}, {spent:?} of a CPU: {:.3}% of one",
            part * 100.0
        )
        .unwrap();
        assert!(part < most, "{case}: {spent:?} of a CPU every {every:?}");
    }
}
