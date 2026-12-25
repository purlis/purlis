// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The looks at a runner's memory, one after another: what each ends, and whether the kernel
//! ended anything.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::{Leader, Over, Owner, Process, System, Trees, over, reserve};

/// How long between two looks while there is room.
pub const LOOKS_EVERY: Duration = Duration::from_millis(500);

/// How long between two looks once less than twice the reserve is left.
pub const LOOKS_EVERY_WHILE_NEAR: Duration = Duration::from_millis(100);

/// How long an ended process may take to go before another is ended.
pub const GOES_WITHIN: Duration = Duration::from_secs(2);

/// A process of a chat's, ended by purlis for want of memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub owner: Owner,
    /// The process, and what it held.
    pub process: Process,
    /// What the chat's processes held together.
    pub chat: u64,
    /// The chat's share.
    pub share: u64,
    /// The runner's own total.
    pub limit: u64,
    /// How many chats were running.
    pub chats: usize,
}

/// What a look found or did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Ended(Ended),
    /// The kernel ended a process here. **It says how many it ended and never which**, and a
    /// process that has gone may only have finished, so none is named.
    ByTheKernel {
        limit: u64,
    },
}

/// **The looks**, one after another.
#[derive(Debug)]
pub struct Watch {
    system: System,
    /// How many the kernel had ended here at the last look.
    killed: Option<u64>,
    /// The last process ended here, until it has gone.
    going: Option<(Process, Instant)>,
    near: bool,
}

impl Watch {
    pub fn new(system: System) -> Watch {
        Watch {
            system,
            killed: None,
            going: None,
            near: false,
        }
    }

    /// **One look**, with `chats` running, each with its program, and `others` counting the chats
    /// other hosts of this machine run. `end` ends a process, and says whether it did.
    ///
    /// The processes are listed only on a short runner: that is most of what a look can cost.
    pub fn look(
        &mut self,
        chats: &[(Owner, Leader)],
        others: &dyn Fn() -> usize,
        now: Instant,
        end: &mut dyn FnMut(&Process) -> bool,
    ) -> Vec<Event> {
        let Some(memory) = self.system.memory() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        if let Some(killed) = self.system.killed()
            && self
                .killed
                .replace(killed)
                .is_some_and(|before| killed > before)
        {
            events.push(Event::ByTheKernel {
                limit: memory.limit,
            });
        }
        self.near = memory.limit.saturating_sub(memory.used) < 2 * reserve(memory.limit);
        if !memory.is_short() || chats.is_empty() {
            return events;
        }
        if let Some((process, since)) = &self.going {
            if self.system.runs(process) && now.duration_since(*since) < GOES_WITHIN {
                return events;
            }
            self.going = None;
        }
        let processes = self.system.processes();
        let others = others();
        // As the statuses say it first, which counts what two processes share in both: only a
        // chat past its share even so is measured, and it is judged by the measure.
        let Some(Over { share, .. }) = over(memory, chats, others, &processes) else {
            return events;
        };
        let processes = self.measured(processes, chats, share);
        if let Some(over) = over(memory, chats, others, &processes)
            && end(&over.process)
        {
            self.going = Some((over.process.clone(), now));
            events.push(Event::Ended(Ended {
                owner: over.owner,
                process: over.process,
                chat: over.chat,
                share: over.share,
                limit: memory.limit,
                chats: over.chats,
            }));
        }
        events
    }

    /// `processes`, each that shares what it holds measured exactly, of the chats that seem past
    /// `share`. The rest are as they were said, which is exact: a compiler shares nothing, and
    /// measuring a large one would take longer than the runner has.
    fn measured(
        &self,
        processes: Vec<Process>,
        chats: &[(Owner, Leader)],
        share: u64,
    ) -> Vec<Process> {
        let theirs: HashSet<u32> = {
            let trees = Trees::of(&processes);
            chats
                .iter()
                .filter_map(|(_, leader)| trees.under(*leader))
                .filter(|tree| tree.bytes() > share)
                .flat_map(|tree| {
                    let sharing = tree.all().iter().filter(|one| one.shares);
                    sharing.map(|one| one.pid).collect::<Vec<_>>()
                })
                .collect()
        };
        processes
            .into_iter()
            .map(|one| {
                if theirs.contains(&one.pid) {
                    self.system.exactly(one)
                } else {
                    one
                }
            })
            .collect()
    }

    /// How long until the next.
    pub fn again_after(&self) -> Duration {
        if self.near {
            LOOKS_EVERY_WHILE_NEAR
        } else {
            LOOKS_EVERY
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024; // in KiB, as the files say it

    /// A runner of 44 GB whose files a test writes, with two chats, wrapped at 100 and 200.
    struct Runner {
        files: tempfile::TempDir,
        watch: Watch,
        clock: Instant,
        ended: Vec<u32>,
        others: usize,
    }

    /// The chat whose wrap is `pid`, which started when [`Runner::process`] says.
    const fn chat(chat: u32, pid: u32) -> (Owner, Leader) {
        let started = pid as u64 * 10 + 7;
        (Owner { house: 1, chat }, Leader { pid, started })
    }

    const CHATS: [(Owner, Leader); 2] = [chat(1, 100), chat(2, 200)];

    impl Runner {
        fn new() -> Runner {
            let files = tempfile::tempdir().unwrap();
            let watch = Watch::new(System::at(
                files.path().join("proc"),
                files.path().join("cgroup"),
            ));
            let runner = Runner {
                files,
                watch,
                clock: Instant::now(),
                ended: Vec::new(),
                others: 0,
            };
            runner.write("proc/meminfo", &format!("MemTotal: {} kB\n", 64 * GB));
            runner.write("cgroup/memory.max", &(44 * GB * 1024).to_string());
            runner.uses(10 * GB);
            runner.kernel_killed(0);
            for leader in [100, 200] {
                runner.process(leader, 1, "purlis", 0);
                runner.process(leader + 1, leader, "claude", 0);
            }
            runner
        }

        fn write(&self, name: &str, text: &str) {
            let at = self.files.path().join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }

        fn uses(&self, kib: u64) {
            self.write("cgroup/memory.stat", &format!("anon {}\n", kib * 1024));
        }

        fn kernel_killed(&self, times: u64) {
            self.write("cgroup/memory.events", &format!("oom_kill {times}\n"));
        }

        fn process(&self, pid: u32, parent: u32, name: &str, kib: u64) {
            self.fork(pid, parent, name, kib, pid);
        }

        /// One whose stack starts where that of every other fork with the same `stack` does.
        fn fork(&self, pid: u32, parent: u32, name: &str, kib: u64, stack: u32) {
            self.write(
                &format!("proc/{pid}/status"),
                &format!("Name:\t{name}\nPPid:\t{parent}\nRssAnon:\t{kib} kB\n"),
            );
            self.write(
                &format!("proc/{pid}/stat"),
                &format!(
                    "{pid} ({name}) R {parent} 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {pid}7 \
                     0 0 0 0 0 {stack} 0\n"
                ),
            );
        }

        fn gone(&self, pid: u32) {
            std::fs::remove_dir_all(self.files.path().join(format!("proc/{pid}"))).unwrap();
        }

        fn look_after(&mut self, wait: Duration) -> Vec<Event> {
            self.clock += wait;
            let ended = &mut self.ended;
            let others = self.others;
            self.watch
                .look(&CHATS, &|| others, self.clock, &mut |process| {
                    ended.push(process.pid);
                    true
                })
        }

        fn look(&mut self) -> Vec<Event> {
            self.look_after(LOOKS_EVERY)
        }
    }

    #[test]
    fn a_runner_with_room_is_looked_at_and_nothing_is_ended() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 30 * GB);
        runner.uses(30 * GB);
        assert_eq!(runner.look(), vec![]);
        assert_eq!(runner.watch.again_after(), LOOKS_EVERY);
        assert_eq!(runner.ended, Vec::<u32>::new());
    }

    #[test]
    fn a_runner_near_its_end_is_looked_at_more_often() {
        let mut runner = Runner::new();
        runner.uses(37 * GB);
        runner.look();
        assert_eq!(runner.watch.again_after(), LOOKS_EVERY_WHILE_NEAR);
    }

    #[test]
    fn a_short_runner_ends_one_process_and_says_every_number() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 25 * GB);
        runner.process(111, 101, "rustc", 5 * GB);
        runner.process(210, 201, "rustc", 11 * GB);
        runner.uses(41 * GB);
        let events = runner.look();
        let [Event::Ended(ended)] = events.as_slice() else {
            panic!("one is ended: {events:?}");
        };
        assert_eq!(ended.owner, CHATS[0].0);
        assert_eq!(
            (ended.process.pid, ended.process.bytes),
            (110, 25 * GB * 1024)
        );
        assert_eq!(ended.chat, 30 * GB * 1024);
        assert_eq!(ended.share, 20 * GB * 1024);
        assert_eq!((ended.limit, ended.chats), (44 * GB * 1024, 2));
        assert_eq!(runner.ended, vec![110]);
    }

    /// The review's case on #10446: 40 GB among two chats is 20 GB each, and a third whose
    /// program has gone takes nothing from it.
    #[test]
    fn a_chat_whose_program_has_gone_makes_no_other_chats_share_smaller() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 15 * GB);
        runner.process(210, 201, "rustc", 19 * GB);
        runner.uses(42 * GB);
        let mut chats = CHATS.to_vec();
        chats.push(chat(3, 300));
        let mut ended = Vec::new();
        runner
            .watch
            .look(&chats, &|| 0, runner.clock, &mut |process| {
                ended.push(process.pid);
                true
            });
        assert_eq!(ended, Vec::<u32>::new());
    }

    #[test]
    fn the_chats_other_hosts_run_here_have_their_shares_too() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 15 * GB);
        runner.uses(42 * GB);
        assert_eq!(runner.look(), vec![], "20 GB each among two");
        runner.others = 2;
        let events = runner.look();
        let [Event::Ended(ended)] = events.as_slice() else {
            panic!("one is ended: {events:?}");
        };
        assert_eq!((ended.share, ended.chats), (10 * GB * 1024, 4));
    }

    #[test]
    fn a_second_is_not_ended_while_the_first_is_still_going() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 25 * GB);
        runner.process(111, 101, "rustc", 24 * GB);
        runner.uses(42 * GB);
        runner.look();
        runner.look();
        assert_eq!(runner.ended, vec![110], "it has not gone yet");
        runner.gone(110);
        runner.look();
        assert_eq!(runner.ended, vec![110, 111], "gone, and still short");
    }

    #[test]
    fn one_that_does_not_go_holds_up_the_next_only_so_long() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 25 * GB);
        runner.uses(42 * GB);
        runner.look();
        runner.look_after(GOES_WITHIN + LOOKS_EVERY);
        assert_eq!(runner.ended, vec![110, 110]);
    }

    #[test]
    fn a_chat_over_its_share_only_by_what_its_processes_share_is_not_touched() {
        let mut runner = Runner::new();
        // Two forks of one program, each shown the same 12 GB: over 20 GB only if counted twice.
        for pid in [110, 111] {
            runner.fork(pid, 101, "node", 12 * GB, 110);
            runner.write(
                &format!("proc/{pid}/smaps_rollup"),
                &format!("Pss_Anon: {} kB\nPss_Shmem: 0 kB\nSwapPss: 0 kB\n", 6 * GB),
            );
        }
        runner.uses(42 * GB);
        assert_eq!(runner.look(), vec![]);
        assert_eq!(runner.ended, Vec::<u32>::new());
    }

    #[test]
    fn a_process_that_shares_nothing_is_judged_without_the_slow_measure() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 24 * GB);
        // What a measure would say, were it asked: that the chat is within its share.
        runner.write(
            "proc/110/smaps_rollup",
            "Pss_Anon: 1 kB\nPss_Shmem: 0 kB\nSwapPss: 0 kB\n",
        );
        runner.uses(42 * GB);
        assert_eq!(runner.look().len(), 1);
        assert_eq!(runner.ended, vec![110]);
    }

    #[test]
    fn what_the_kernel_ended_is_said_once_and_never_whose_it_was() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 12 * GB);
        runner.uses(37 * GB);
        assert_eq!(runner.look(), vec![]);
        // The largest has gone as the kernel ended one: it may only have finished.
        runner.gone(110);
        runner.kernel_killed(1);
        let limit = 44 * GB * 1024;
        assert_eq!(runner.look(), vec![Event::ByTheKernel { limit }]);
        assert_eq!(runner.look(), vec![], "said once");
    }

    #[test]
    fn what_the_kernel_ended_before_the_first_look_is_not_told() {
        let mut runner = Runner::new();
        runner.kernel_killed(5);
        assert_eq!(runner.look(), vec![]);
        assert_eq!(runner.look(), vec![]);
    }
}
