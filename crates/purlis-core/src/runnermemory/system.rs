// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What Linux says of the runner's memory and of its processes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Leader, Memory, Process};

/// **Where Linux says it**: `/proc`, and the control group the runner is, whose files a
/// container reads at `/sys/fs/cgroup`. Where a file is missing, as on every other system,
/// nothing is known and nothing is watched.
#[derive(Debug, Clone)]
pub struct System {
    proc: PathBuf,
    cgroup: PathBuf,
}

impl System {
    /// This machine.
    pub fn this() -> System {
        System::at("/proc", "/sys/fs/cgroup")
    }

    /// One whose files are in these folders.
    pub fn at(proc: impl Into<PathBuf>, cgroup: impl Into<PathBuf>) -> System {
        System {
            proc: proc.into(),
            cgroup: cgroup.into(),
        }
    }

    /// The most the runner may use: the container's limit where it is less than the machine has.
    pub fn limit(&self) -> Option<u64> {
        self.container()
            .or_else(|| self.meminfo().map(|has| has.total))
    }

    /// The container's limit, where it has one that is less than the machine's memory.
    fn container(&self) -> Option<u64> {
        let limit = number(&self.said(&self.cgroup, "memory.max")?)?;
        self.meminfo()
            .is_none_or(|has| limit < has.total)
            .then_some(limit)
    }

    fn meminfo(&self) -> Option<Has> {
        let said = self.said(&self.proc, "meminfo")?;
        Some(Has {
            total: kib(&said, "MemTotal")?,
            available: kib(&said, "MemAvailable").unwrap_or(0),
            swap: kib(&said, "SwapFree").unwrap_or(0),
        })
    }

    fn said(&self, folder: &Path, file: &str) -> Option<String> {
        std::fs::read_to_string(folder.join(file)).ok()
    }

    /// The runner's memory now.
    ///
    /// In a container with a limit, what its processes hold of their own, shared memory (a
    /// `tmpfs` is in it), and what of the kernel's cannot be given back. On a machine with none,
    /// what the kernel says is not available, less the swap that is free.
    pub fn memory(&self) -> Option<Memory> {
        let has = self.meminfo();
        let Some(limit) = self.container() else {
            let has = has?;
            return Some(Memory {
                limit: has.total,
                used: has.total.saturating_sub(has.available + has.swap),
            });
        };
        let stat = self.said(&self.cgroup, "memory.stat")?;
        let of = |key: &str| field(&stat, key).unwrap_or(0);
        let kernel = of("kernel").saturating_sub(of("slab_reclaimable"));
        // What the container may still swap, and the machine has room for.
        let swap = self
            .said(&self.cgroup, "memory.swap.max")
            .map_or(0, |most| {
                let used = self
                    .said(&self.cgroup, "memory.swap.current")
                    .and_then(|used| number(&used))
                    .unwrap_or(0);
                let left = number(&most).map_or(u64::MAX, |most| most.saturating_sub(used));
                left.min(has.map_or(0, |has| has.swap))
            });
        Some(Memory {
            limit,
            used: (of("anon") + of("shmem") + kernel).saturating_sub(swap),
        })
    }

    /// How many processes the kernel has ended here for want of memory.
    pub fn killed(&self) -> Option<u64> {
        let said = if self.container().is_some() {
            self.said(&self.cgroup, "memory.events")
        } else {
            self.said(&self.proc, "vmstat")
        };
        field(&said?, "oom_kill")
    }

    /// Every process, each with the memory it holds of its own: [`Process::bytes`] as its
    /// status says it, which counts memory two processes share in both ([`Process::shares`]).
    pub fn processes(&self) -> Vec<Process> {
        let Ok(listed) = std::fs::read_dir(&self.proc) else {
            return Vec::new();
        };
        let mut all: Vec<(Process, u64)> = listed
            .flatten()
            .filter_map(|one| self.process(one.file_name().to_str()?.parse().ok()?))
            .collect();
        // A process shares what it holds of its own with those it was forked from or forked, until
        // it runs a program: that gives it a stack elsewhere. So two with one stack may share.
        let mut stacks: HashMap<u64, usize> = HashMap::new();
        for (_, stack) in &all {
            *stacks.entry(*stack).or_default() += 1;
        }
        for (process, stack) in &mut all {
            // Not said (0): it may.
            process.shares |= *stack == 0 || stacks[stack] > 1;
        }
        all.into_iter().map(|(process, _)| process).collect()
    }

    /// The process `pid`, and where its stack starts; `None` where it has gone, or only waits to
    /// be collected.
    fn process(&self, pid: u32) -> Option<(Process, u64)> {
        let (started, stack) = self.stat(pid)?;
        let at = self.proc.join(pid.to_string());
        let mut status = self.said(&at, "status")?;
        if !status.contains("\nRssAnon:")
            && let Some(thread) = self.a_thread_beside_the_first(pid)
        {
            // Its first thread ended and others run: they say what it holds.
            status = self.said(&thread, "status")?;
        }
        let text = |key: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
                .map(str::trim)
        };
        let of = |key: &str| kib(&status, key).unwrap_or(0);
        let process = Process {
            pid,
            parent: text("PPid")?.parse().ok()?,
            started,
            name: text("Name")?.to_owned(),
            bytes: of("RssAnon") + of("RssShmem") + of("VmSwap"),
            shares: of("RssShmem") > 0,
        };
        Some((process, stack))
    }

    /// When the process `pid` started; `None` where it does not run.
    fn started(&self, pid: u32) -> Option<u64> {
        self.stat(pid).map(|(started, _)| started)
    }

    /// When the process `pid` started, and where its stack starts, 0 where that is not said;
    /// `None` where it does not run.
    fn stat(&self, pid: u32) -> Option<(u64, u64)> {
        let stat = self.said(&self.proc.join(pid.to_string()), "stat")?;
        // The program's name is in brackets, and may hold anything: read from the last one.
        let mut after = stat.rsplit_once(')')?.1.split_whitespace();
        let gone = match after.next()? {
            "X" => true,
            "Z" => self.a_thread_beside_the_first(pid).is_none(),
            _ => false,
        };
        // The 22nd field, of which the state is the 3rd, and the 28th.
        let started = after.nth(18)?.parse().ok()?;
        let stack = after.nth(5).and_then(|at| at.parse().ok()).unwrap_or(0);
        (!gone).then_some((started, stack))
    }

    /// A thread of the process `pid` that is not its first, where one runs. A process whose first
    /// thread ended looks collected, and is not.
    fn a_thread_beside_the_first(&self, pid: u32) -> Option<PathBuf> {
        let threads = std::fs::read_dir(self.proc.join(pid.to_string()).join("task")).ok()?;
        threads
            .flatten()
            .find(|one| one.file_name() != *pid.to_string())
            .map(|one| one.path())
    }

    /// The process `pid` as a chat's program; `None` where it does not run.
    pub fn leader(&self, pid: u32) -> Option<Leader> {
        let started = self.started(pid)?;
        Some(Leader { pid, started })
    }

    /// Whether `leader` still runs.
    pub fn leads(&self, leader: Leader) -> bool {
        self.leader(leader.pid) == Some(leader)
    }

    /// `process` with its part of what it shares counted once among those that share it. As it was
    /// where that is not readable. **The kernel goes through every page it holds for this**, about
    /// 0.1 s of a CPU for each GB, so it is asked only of one that shares and is judged by it.
    pub fn exactly(&self, process: Process) -> Process {
        let at = self.proc.join(process.pid.to_string());
        let bytes = self.said(&at, "smaps_rollup").and_then(|said| {
            Some(kib(&said, "Pss_Anon")? + kib(&said, "Pss_Shmem")? + kib(&said, "SwapPss")?)
        });
        Process {
            bytes: bytes.unwrap_or(process.bytes),
            ..process
        }
    }

    /// Whether `process` still runs: the same one, and not only waiting to be collected.
    pub fn runs(&self, process: &Process) -> bool {
        self.started(process.pid) == Some(process.started)
    }
}

impl System {
    /// Ends `process`, and says whether it did: that one alone, never another that has its
    /// number since.
    #[cfg(target_os = "linux")]
    pub fn end(&self, process: &Process) -> bool {
        use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
        let Some(pid) = i32::try_from(process.pid).ok().and_then(Pid::from_raw) else {
            return false;
        };
        // Held first, then checked: the number can be nobody else's from here.
        pidfd_open(pid, PidfdFlags::empty())
            .is_ok_and(|held| self.runs(process) && pidfd_send_signal(&held, Signal::KILL).is_ok())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn end(&self, _process: &Process) -> bool {
        false
    }

    /// Has the kernel end the process `pid`, and all it starts from now on, before this one
    /// ([`super::KILLED_FIRST`]). Best effort: where it may not, the kernel chooses as before.
    pub fn killed_first(&self, pid: u32) {
        if cfg!(target_os = "linux") {
            let score = self.proc.join(pid.to_string()).join("oom_score_adj");
            let _ = std::fs::write(score, super::KILLED_FIRST.to_string());
        }
    }
}

/// What a machine has, in bytes.
struct Has {
    total: u64,
    available: u64,
    swap: u64,
}

/// A file that is one number; `None` for `max`, which is no limit.
fn number(said: &str) -> Option<u64> {
    said.trim().parse().ok()
}

/// The number on the line `key` starts, as `memory.stat` writes one.
fn field(said: &str, key: &str) -> Option<u64> {
    said.lines()
        .find_map(|line| number(line.strip_prefix(key)?.strip_prefix(' ')?))
}

/// The bytes on the line `key:` starts, in kB, as `/proc` writes one.
fn kib(said: &str, key: &str) -> Option<u64> {
    let line = said
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?;
    let kib: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kib.saturating_mul(1024))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIB: u64 = 1024;

    /// A machine's files, written in a folder.
    struct Files(tempfile::TempDir);

    impl Files {
        fn new() -> Files {
            Files(tempfile::tempdir().unwrap())
        }

        fn has(self, name: &str, text: &str) -> Files {
            let at = self.0.path().join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
            self
        }

        fn system(&self) -> System {
            System::at(self.0.path().join("proc"), self.0.path().join("cgroup"))
        }
    }

    const MEMINFO: &str = "MemTotal:       49326080 kB\nMemFree:         8871936 kB\n\
        MemAvailable:   29282304 kB\nSwapTotal:             0 kB\nSwapFree:              0 kB\n";

    fn container() -> Files {
        Files::new()
            .has("proc/meminfo", MEMINFO)
            .has("cgroup/memory.max", "46137344000\n")
            .has(
                "cgroup/memory.stat",
                "anon 15889956864\nfile 19540443136\nkernel 1208578048\nshmem 973737984\n\
                 slab_reclaimable 1100000000\nslab_unreclaimable 46784056\n",
            )
            .has(
                "cgroup/memory.events",
                "low 0\nhigh 0\nmax 91\noom 1\noom_kill 3\noom_group_kill 0\n",
            )
    }

    #[test]
    fn a_containers_limit_and_use_leave_out_what_the_kernel_can_give_back() {
        let here = container();
        let memory = here.system().memory().unwrap();
        assert_eq!(memory.limit, 46_137_344_000);
        // anon + shmem + (kernel - slab_reclaimable): never the 19.5 GB of files.
        assert_eq!(memory.used, 16_972_272_896);
        assert_eq!(here.system().limit(), Some(46_137_344_000));
        assert_eq!(here.system().killed(), Some(3));
    }

    #[test]
    fn a_machine_with_no_containers_limit_is_read_whole_and_its_free_swap_counts() {
        let here = Files::new()
            .has(
                "proc/meminfo",
                "MemTotal: 16000 kB\nMemAvailable: 5000 kB\nSwapFree: 3000 kB\n",
            )
            .has("proc/vmstat", "pgfault 12\noom_kill 2\n")
            .has("cgroup/memory.max", "max\n");
        assert_eq!(
            here.system().memory(),
            Some(Memory {
                limit: 16000 * KIB,
                used: 8000 * KIB
            })
        );
        assert_eq!(here.system().killed(), Some(2));
    }

    #[test]
    fn a_limit_larger_than_the_machine_is_no_limit() {
        let here = Files::new()
            .has(
                "proc/meminfo",
                "MemTotal: 16000 kB\nMemAvailable: 5000 kB\n",
            )
            .has("cgroup/memory.max", "99999999999\n");
        assert_eq!(here.system().limit(), Some(16000 * KIB));
        assert_eq!(here.system().memory().unwrap().used, 11000 * KIB);
    }

    #[test]
    fn a_containers_free_swap_counts_as_much_as_the_machine_has() {
        let mut here = container()
            .has("cgroup/memory.swap.max", "2000000000\n")
            .has("cgroup/memory.swap.current", "500000000\n");
        // The machine has none.
        assert_eq!(here.system().memory().unwrap().used, 16_972_272_896);
        here = here.has(
            "proc/meminfo",
            "MemTotal: 49326080 kB\nMemAvailable: 29282304 kB\nSwapFree: 9000000 kB\n",
        );
        assert_eq!(here.system().memory().unwrap().used, 15_472_272_896);
    }

    #[test]
    fn a_system_that_says_nothing_is_not_known() {
        let here = Files::new();
        assert_eq!(here.system().memory(), None);
        assert_eq!(here.system().limit(), None);
        assert_eq!(here.system().killed(), None);
        assert_eq!(here.system().processes(), vec![]);
    }

    /// A `stat` line whose program's name holds what splits a careless reader's fields.
    const STAT: &str = "219425 (cc (x) S 1) R 202081 202068 202068 0 -1 4194304 1 0 0 0 1 2 0 0 \
        20 0 5 0 777123 1234 99 18446744073709551615 1 1 140722919041680\n";

    fn a_rustc() -> Files {
        Files::new()
            .has(
                "proc/219425/status",
                "Name:\tcc (x) S 1\nState:\tR (running)\nPPid:\t202081\nVmRSS:\t  151032 kB\n\
                 RssAnon:\t  120000 kB\nRssFile:\t   31000 kB\nRssShmem:\t      32 kB\n\
                 VmSwap:\t    1000 kB\n",
            )
            .has("proc/219425/stat", STAT)
            .has("proc/meminfo", MEMINFO)
    }

    #[test]
    fn a_process_is_listed_with_its_own_memory_and_when_it_started() {
        let here = a_rustc();
        assert_eq!(
            here.system().processes(),
            vec![Process {
                pid: 219_425,
                parent: 202_081,
                started: 777_123,
                name: "cc (x) S 1".to_owned(),
                bytes: 121_032 * KIB,
                // Some of it is shared memory.
                shares: true,
            }]
        );
    }

    #[test]
    fn what_processes_share_is_counted_once_among_them() {
        let here = a_rustc().has(
            "proc/219425/smaps_rollup",
            "5581-7ffd ---p 00000000 00:00 0 [rollup]\nRss: 151032 kB\nPss: 70000 kB\n\
             Pss_Anon:          60000 kB\nPss_File: 9990 kB\nPss_Shmem:            10 kB\n\
             Swap: 1000 kB\nSwapPss:           500 kB\n",
        );
        let listed = here.system().processes().remove(0);
        assert_eq!(here.system().exactly(listed).bytes, 60_510 * KIB);

        // Not readable: as its status said it.
        let here = a_rustc();
        let listed = here.system().processes().remove(0);
        assert_eq!(here.system().exactly(listed.clone()), listed);
    }

    #[test]
    fn only_forks_of_one_program_and_holders_of_shared_memory_may_share() {
        let one = |here: Files, pid: u32, stack: u64, shmem: u64| {
            here.has(
                &format!("proc/{pid}/status"),
                &format!("Name:\tx\nPPid:\t1\nRssAnon:\t9 kB\nRssShmem:\t{shmem} kB\n"),
            )
            .has(
                &format!("proc/{pid}/stat"),
                &format!("{pid} (x) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 7 0 0 0 0 0 {stack} 0\n"),
            )
        };
        let mut here = Files::new();
        // Two with one stack; one with its own; one that holds shared memory; one that says none.
        for (pid, stack, shmem) in [
            (1, 500, 0),
            (2, 500, 0),
            (3, 600, 0),
            (4, 700, 4),
            (5, 0, 0),
        ] {
            here = one(here, pid, stack, shmem);
        }
        let mut shares: Vec<_> = here
            .system()
            .processes()
            .iter()
            .map(|one| (one.pid, one.shares))
            .collect();
        shares.sort_unstable();
        assert_eq!(
            shares,
            [(1, true), (2, true), (3, false), (4, true), (5, true)]
        );
    }

    #[test]
    fn a_process_runs_until_it_is_gone_is_another_or_only_waits_to_be_collected() {
        let here = a_rustc();
        let listed = here.system().processes().remove(0);
        assert!(here.system().runs(&listed));
        let another = Process {
            started: 777_124,
            ..listed.clone()
        };
        assert!(!here.system().runs(&another));
        let here = a_rustc().has("proc/219425/stat", &STAT.replacen(") R ", ") Z ", 1));
        assert!(!here.system().runs(&listed));
        assert!(!Files::new().system().runs(&listed));
    }

    #[test]
    fn a_process_whose_first_thread_ended_runs_while_another_does() {
        let zombie = STAT.replacen(") R ", ") Z ", 1);
        let status = "Name:\trustc\nPPid:\t7\n";
        let here = Files::new()
            .has("proc/219425/stat", &zombie)
            .has("proc/219425/status", status)
            .has("proc/219425/task/219425/status", status)
            .has(
                "proc/219425/task/219426/status",
                "Name:\trustc\nPPid:\t7\nRssAnon:\t2048 kB\n",
            );
        let listed = here.system().processes();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].parent, listed[0].bytes), (7, 2048 * KIB));
        assert!(here.system().runs(&listed[0]));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_machine_is_read() {
        let here = System::this();
        let memory = here.memory().unwrap();
        // Nothing is used where the free swap would hold all that is.
        assert!(memory.used < memory.limit);
        let me = here
            .processes()
            .into_iter()
            .find(|process| process.pid == std::process::id())
            .unwrap();
        assert!(here.runs(&me));
        assert!(here.exactly(me).bytes > 0);
    }
}
