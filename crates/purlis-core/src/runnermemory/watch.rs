// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The looks at a runner's memory, one after another: what each ends, and what it finds the
//! kernel ended.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::{Memory, Owner, Process, System, Trees, over, reserve};

/// How long between two looks while there is room.
pub const LOOKS_EVERY: Duration = Duration::from_millis(500);

/// How long between two looks once less than twice the reserve is left.
pub const LOOKS_EVERY_WHILE_NEAR: Duration = Duration::from_millis(100);

/// How often the processes are listed while there is room: what names one the kernel ends.
pub const LISTS_EVERY: Duration = Duration::from_secs(5);

/// How often they are listed near the end. Listing is most of what a look costs, and only a short
/// runner needs it at every one.
pub const LISTS_EVERY_WHILE_NEAR: Duration = Duration::from_millis(500);

/// How long an ended process may take to go before another is ended.
pub const GOES_WITHIN: Duration = Duration::from_secs(2);

/// Who ended a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// purlis, as the runner ran short.
    Purlis,
    /// The kernel, as the runner had none left.
    Kernel,
}

/// A process of a chat's, ended for want of memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub owner: Owner,
    pub by: End,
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
    /// The kernel ended a process here, and which was not seen.
    Unseen {
        limit: u64,
    },
}

/// **The looks**, one after another.
#[derive(Debug)]
pub struct Watch {
    system: System,
    /// How many the kernel had ended here at the last look.
    killed: Option<u64>,
    /// The processes, as they were last listed.
    seen: Option<Seen>,
    /// The last process ended here, until it has gone.
    going: Option<(Process, Instant)>,
    near: bool,
}

/// A chat's process as it was listed, in what it was one of.
#[derive(Debug, Clone)]
struct Listed {
    owner: Owner,
    process: Process,
    chat: u64,
}

#[derive(Debug)]
struct Seen {
    at: Instant,
    /// Every chat's processes, the largest first.
    listed: Vec<Listed>,
}

impl Watch {
    pub fn new(system: System) -> Watch {
        Watch {
            system,
            killed: None,
            seen: None,
            going: None,
            near: false,
        }
    }

    /// **One look**, with `chats` running, each with its program's process. `end` ends a process,
    /// and says whether it did.
    pub fn look(
        &mut self,
        chats: &[(Owner, u32)],
        now: Instant,
        end: &mut dyn FnMut(&Process) -> bool,
    ) -> Vec<Event> {
        let Some(memory) = self.system.memory() else {
            return Vec::new();
        };
        let mut events = self.the_kernel_ended(memory, chats.len());
        self.near = memory.limit.saturating_sub(memory.used) < 2 * reserve(memory.limit);
        if chats.is_empty() {
            self.seen = None;
            return events;
        }
        let every = if self.near {
            LISTS_EVERY_WHILE_NEAR
        } else {
            LISTS_EVERY
        };
        let stale = self
            .seen
            .as_ref()
            .is_none_or(|seen| now.duration_since(seen.at) >= every);
        if !memory.is_short() && !stale {
            return events;
        }
        let processes = self.system.processes();
        self.seen = Some(Seen::of(&processes, chats, now));
        if let Some((process, since)) = &self.going {
            if self.system.runs(process) && now.duration_since(*since) < GOES_WITHIN {
                return events;
            }
            self.going = None;
        }
        // As the statuses say it first, which counts what two processes share in both: only a
        // chat past its share even so is measured, and it is judged by the measure.
        if over(memory, chats, &processes).is_none() {
            return events;
        }
        let processes = self.measured(processes, chats);
        if let Some(over) = over(memory, chats, &processes)
            && end(&over.process)
        {
            self.going = Some((over.process.clone(), now));
            events.push(Event::Ended(Ended {
                owner: over.owner,
                by: End::Purlis,
                process: over.process,
                chat: over.chat,
                share: over.share,
                limit: memory.limit,
                chats: chats.len(),
            }));
        }
        events
    }

    /// `processes`, each of a chat's measured exactly.
    fn measured(&self, processes: Vec<Process>, chats: &[(Owner, u32)]) -> Vec<Process> {
        let theirs: HashSet<u32> = {
            let trees = Trees::of(&processes);
            chats
                .iter()
                .filter_map(|(_, leader)| trees.under(*leader))
                .flat_map(|tree| tree.all().iter().map(|one| one.pid).collect::<Vec<_>>())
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

    /// What the kernel ended since the last look. **It takes the largest first**, so a listed
    /// process is said to be the one only where it has gone and no larger one still runs: one
    /// that merely finished is not blamed on it.
    fn the_kernel_ended(&mut self, memory: Memory, chats: usize) -> Vec<Event> {
        let Some(killed) = self.system.killed() else {
            return Vec::new();
        };
        let before = self.killed.replace(killed);
        let mut unnamed = killed.saturating_sub(before.unwrap_or(killed));
        let mut events = Vec::new();
        if unnamed == 0 {
            return events;
        }
        let listed = self.seen.take().map_or_else(Vec::new, |seen| seen.listed);
        let ours = self.going.as_ref().map(|(process, _)| process.pid);
        for one in listed
            .into_iter()
            .filter(|one| Some(one.process.pid) != ours)
        {
            if unnamed == 0 || self.system.runs(&one.process) {
                break;
            }
            unnamed -= 1;
            events.push(Event::Ended(Ended {
                owner: one.owner,
                by: End::Kernel,
                process: one.process,
                chat: one.chat,
                share: memory.share(chats),
                limit: memory.limit,
                chats,
            }));
        }
        if unnamed > 0 {
            events.push(Event::Unseen {
                limit: memory.limit,
            });
        }
        events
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

impl Seen {
    fn of(processes: &[Process], chats: &[(Owner, u32)], at: Instant) -> Seen {
        let trees = Trees::of(processes);
        let mut listed: Vec<Listed> = chats
            .iter()
            .filter_map(|(owner, leader)| Some((*owner, trees.under(*leader)?)))
            .flat_map(|(owner, tree)| {
                let chat = tree.bytes();
                tree.all()
                    .iter()
                    .map(|one| Listed {
                        owner,
                        process: (*one).clone(),
                        chat,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        listed.sort_by_key(|one| std::cmp::Reverse(one.process.bytes));
        Seen { at, listed }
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
    }

    const CHATS: [(Owner, u32); 2] = [
        (Owner { house: 1, chat: 1 }, 100),
        (Owner { house: 1, chat: 2 }, 200),
    ];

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
            self.write(
                &format!("proc/{pid}/status"),
                &format!("Name:\t{name}\nPPid:\t{parent}\nRssAnon:\t{kib} kB\n"),
            );
            self.write(
                &format!("proc/{pid}/stat"),
                &format!("{pid} ({name}) R {parent} 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {pid}7 0\n"),
            );
        }

        fn gone(&self, pid: u32) {
            std::fs::remove_dir_all(self.files.path().join(format!("proc/{pid}"))).unwrap();
        }

        fn look_after(&mut self, wait: Duration) -> Vec<Event> {
            self.clock += wait;
            let ended = &mut self.ended;
            self.watch.look(&CHATS, self.clock, &mut |process| {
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
        assert_eq!((ended.owner, ended.by), (CHATS[0].0, End::Purlis));
        assert_eq!(
            (ended.process.pid, ended.process.bytes),
            (110, 25 * GB * 1024)
        );
        assert_eq!(ended.chat, 30 * GB * 1024);
        assert_eq!(ended.share, 20 * GB * 1024);
        assert_eq!((ended.limit, ended.chats), (44 * GB * 1024, 2));
        assert_eq!(runner.ended, vec![110]);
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
            runner.process(pid, 101, "node", 12 * GB);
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
    fn a_process_the_kernel_ended_is_told_to_its_chat() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 12 * GB);
        runner.process(210, 201, "rustc", 2 * GB);
        runner.uses(20 * GB);
        runner.look();
        runner.gone(110);
        runner.kernel_killed(1);
        let events = runner.look();
        let [Event::Ended(ended)] = events.as_slice() else {
            panic!("one was ended: {events:?}");
        };
        assert_eq!((ended.owner, ended.by), (CHATS[0].0, End::Kernel));
        assert_eq!(ended.process.name, "rustc");
        assert_eq!(ended.chat, 12 * GB * 1024);
        assert_eq!(runner.look(), vec![], "said once");
        assert_eq!(runner.ended, Vec::<u32>::new());
    }

    #[test]
    fn a_runner_only_near_its_end_is_not_listed_at_every_look() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 12 * GB);
        runner.uses(37 * GB);
        runner.look();
        // Not listed again so soon, so the one the kernel is said to have ended is the one that was.
        runner.gone(110);
        runner.process(111, 101, "ld", 13 * GB);
        runner.look_after(LOOKS_EVERY_WHILE_NEAR);
        runner.gone(111);
        runner.kernel_killed(1);
        let events = runner.look_after(LOOKS_EVERY_WHILE_NEAR);
        let [Event::Ended(ended)] = events.as_slice() else {
            panic!("one was ended: {events:?}");
        };
        assert_eq!(ended.process.pid, 110);
    }

    #[test]
    fn a_runner_that_runs_short_is_listed_at_once() {
        let mut runner = Runner::new();
        runner.uses(37 * GB);
        runner.look();
        runner.process(110, 101, "rustc", 25 * GB);
        runner.uses(42 * GB);
        runner.look_after(LOOKS_EVERY_WHILE_NEAR);
        assert_eq!(runner.ended, vec![110]);
    }

    #[test]
    fn a_process_that_only_finished_is_never_said_to_be_the_one_the_kernel_ended() {
        let mut runner = Runner::new();
        runner.process(110, 101, "rustc", 12 * GB);
        runner.process(210, 201, "rustc", 2 * GB);
        runner.look();
        // The largest still runs: the kernel ended one that was never listed.
        runner.gone(210);
        runner.kernel_killed(1);
        assert_eq!(
            runner.look(),
            vec![Event::Unseen {
                limit: 44 * GB * 1024
            }]
        );
    }

    #[test]
    fn what_the_kernel_ended_before_the_first_look_is_not_told() {
        let mut runner = Runner::new();
        runner.kernel_killed(5);
        assert_eq!(runner.look(), vec![]);
        assert_eq!(runner.look(), vec![]);
    }
}
