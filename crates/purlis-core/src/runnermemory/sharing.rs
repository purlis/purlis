// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a runner's host holds to share its memory among its chats: which run, and what of
//! theirs was ended and not yet told.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::beside::Beside;
use super::{Ended, Event, Leader, Owner, Process, System, Watch};
use crate::browserfiles::bytes_said;
use crate::counts::counted;
use crate::hookwire::{MemoryEnded, ProcessEnded};

/// The most messages kept for a chat that runs no command to be told by: the newest.
pub const MOST_UNTOLD: usize = 8;

/// What tells a project's window.
pub type Tell = Arc<dyn Fn(MemoryEnded) + Send + Sync + 'static>;

/// **How a host's chats share its memory**, one for every project it holds.
#[derive(Clone, Default)]
pub struct Sharing(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    /// Each chat running, with its program.
    chats: HashMap<Owner, Leader>,
    /// Where the other hosts of this machine say theirs.
    beside: Option<Beside>,
    windows: HashMap<u64, Tell>,
    /// What each chat was not told yet, numbered as it was said.
    untold: HashMap<Owner, VecDeque<(u64, String)>>,
    /// The number of the last said.
    said: u64,
}

impl Sharing {
    /// This machine's, watched from now for as long as anything holds it, and shared with the
    /// chats of every other host this user runs here.
    #[cfg(unix)]
    pub fn of_this_machine() -> Sharing {
        let sharing = Sharing::default();
        let system = System::this();
        if let Some(host) = system.leader(std::process::id()) {
            let folder = crate::hostsocket::here().with_file_name(super::beside::FOLDER);
            match Beside::at(folder, system.clone(), host) {
                Ok(beside) => sharing.held().beside = Some(beside),
                Err(why) => tracing::warn!(
                    "purlis: the chats of another host here are not counted in this one's shares \
                     ({why})"
                ),
            }
        }
        sharing.watched(system);
        sharing
    }

    /// Starts the watcher over `system`, where it says what memory it has.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn watched(&self, system: System) {
        if system.memory().is_none() {
            return;
        }
        let held = Arc::downgrade(&self.0);
        let watching = std::thread::Builder::new()
            .name("purlisd-memory".into())
            .spawn(move || {
                let mut watch = Watch::new(system.clone());
                while let Some(sharing) = held.upgrade().map(Sharing) {
                    let mut end = |process: &Process| system.end(process);
                    let others = || sharing.others();
                    for event in watch.look(&sharing.chats(), &others, Instant::now(), &mut end) {
                        tracing::warn!("purlis: for want of memory on this runner: {event:?}");
                        sharing.heard(&event);
                    }
                    drop(sharing);
                    std::thread::sleep(watch.again_after());
                }
            });
        if let Err(why) = watching {
            tracing::warn!("purlis: this runner's memory is not shared among its chats ({why})");
        }
    }

    /// The project numbered `house`, whose window `tell` tells.
    pub fn house(&self, house: u64, tell: Tell) {
        self.held().windows.insert(house, tell);
    }

    /// That project is let go of, and every chat of it.
    pub fn house_went(&self, house: u64) {
        let mut held = self.held();
        held.windows.remove(&house);
        held.chats.retain(|owner, _| owner.house != house);
        held.untold.retain(|owner, _| owner.house != house);
        held.says_its_chats();
    }

    /// Chat `owner` runs, its program the process `pid`.
    pub fn runs(&self, owner: Owner, pid: u32) {
        let system = System::this();
        system.killed_first(pid);
        // One that has already gone has no share.
        if let Some(leader) = system.leader(pid) {
            self.leads(owner, leader);
        }
    }

    fn leads(&self, owner: Owner, leader: Leader) {
        let mut held = self.held();
        held.chats.insert(owner, leader);
        held.says_its_chats();
    }

    /// Chat `owner` ended.
    pub fn went(&self, owner: Owner) {
        let mut held = self.held();
        held.chats.remove(&owner);
        held.untold.remove(&owner);
        held.says_its_chats();
    }

    /// The chats running.
    pub fn chats(&self) -> Vec<(Owner, Leader)> {
        let held = self.held();
        held.chats.iter().map(|(o, one)| (*o, *one)).collect()
    }

    /// How many chats the other hosts here run.
    pub(crate) fn others(&self) -> usize {
        let beside = self.held().beside.clone();
        beside.map_or(0, |beside| beside.others())
    }

    /// What `owner` was not told yet, oldest first, and the number of the last. It is kept until
    /// [`Sharing::told_through`] that number: what never reached the chat is said again.
    pub fn untold(&self, owner: Owner) -> (Vec<String>, u64) {
        let held = self.held();
        let untold = held.untold.get(&owner).into_iter().flatten();
        let mut through = 0;
        let said = untold.map(|(number, said)| {
            through = *number;
            said.clone()
        });
        (said.collect(), through)
    }

    /// `owner` was told everything up to the one numbered `through`.
    pub fn told_through(&self, owner: Owner, through: u64) {
        if let Some(untold) = self.held().untold.get_mut(&owner) {
            untold.retain(|(number, _)| *number > through);
        }
    }

    /// `event` goes to the chat it is about, told at its next command, and to its window. What the
    /// kernel ended goes to every chat, since it may be any one's.
    pub fn heard(&self, event: &Event) {
        let windows: Vec<(Tell, MemoryEnded)> = {
            let mut held = self.held();
            let (owners, said) = match event {
                Event::Ended(ended) => (vec![ended.owner], told(ended)),
                Event::ByTheKernel { limit } => (
                    held.chats.keys().copied().collect(),
                    told_by_the_kernel(*limit),
                ),
            };
            owners
                .into_iter()
                .filter_map(|owner| {
                    // One that ended as its process was: nobody is left to tell.
                    held.chats.get(&owner)?;
                    held.tell(owner, said.clone());
                    let tell = held.windows.get(&owner.house)?;
                    Some((Arc::clone(tell), for_its_window(owner, event)))
                })
                .collect()
        };
        // With nothing held: a window is told over its link.
        for (tell, ended) in windows {
            tell(ended);
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Held {
    fn tell(&mut self, owner: Owner, said: String) {
        self.said += 1;
        let untold = self.untold.entry(owner).or_default();
        if untold.len() == MOST_UNTOLD {
            untold.pop_front();
        }
        untold.push_back((self.said, said));
    }

    fn says_its_chats(&self) {
        if let Some(beside) = &self.beside {
            beside.runs(self.chats.values().copied());
        }
    }
}

fn for_its_window(owner: Owner, event: &Event) -> MemoryEnded {
    let (total, process) = match event {
        Event::ByTheKernel { limit } => (*limit, None),
        Event::Ended(ended) => (
            ended.limit,
            Some(ProcessEnded {
                program: program(ended),
                used: ended.process.bytes,
                chat_used: ended.chat,
                share: ended.share,
                chats: u32::try_from(ended.chats).unwrap_or(u32::MAX),
            }),
        ),
    };
    MemoryEnded {
        chat: owner.chat,
        total,
        process,
    }
}

/// The program's name as it is said: a chat chooses it, so nothing in it ends the words it is in.
fn program(ended: &Ended) -> String {
    let name: String = ended
        .process
        .name
        .chars()
        .filter(|c| c.is_ascii_graphic() && *c != '`')
        .collect();
    if name.is_empty() {
        "a program".to_owned()
    } else {
        name
    }
}

/// How a chat builds again with less: purlis's build slot takes the smaller of its own width and
/// this ([`crate::buildslots::shim`]).
const FEWER_JOBS: &str = "`CARGO_BUILD_JOBS=2 cargo build`";

/// What the chat is told of a process of its own.
pub fn told(ended: &Ended) -> String {
    format!(
        "purlis ended this chat's `{}` (pid {}), because the runner was running out of memory. It \
         used {}. This chat used {} in all, and its share is {}: the runner has {} for {}. If a \
         build failed with signal 9 (SIGKILL), this is why. Run it again with fewer jobs, such as \
         {FEWER_JOBS}.",
        program(ended),
        ended.process.pid,
        bytes_said(ended.process.bytes),
        bytes_said(ended.chat),
        bytes_said(ended.share),
        bytes_said(ended.limit),
        counted(ended.chats, "chat", "chats"),
    )
}

/// What each chat is told where the kernel ended a process, which it does not say whose it was.
pub fn told_by_the_kernel(limit: u64) -> String {
    format!(
        "The system ended a process on this runner, because it was out of memory ({}). It does not \
         say whose. If a command of this chat's failed with signal 9 (SIGKILL), this may be why: \
         run it again with fewer jobs, such as {FEWER_JOBS}.",
        bytes_said(limit)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    const ONE: Owner = Owner { house: 1, chat: 4 };
    const OTHER: Owner = Owner { house: 1, chat: 5 };
    const ELSEWHERE: Owner = Owner { house: 2, chat: 4 };

    /// The program of a chat, which this machine need not run.
    fn led(pid: u32) -> Leader {
        Leader { pid, started: 7 }
    }

    /// What `owner` was not told yet, told now.
    fn told_now(sharing: &Sharing, owner: Owner) -> Vec<String> {
        let (said, through) = sharing.untold(owner);
        sharing.told_through(owner, through);
        said
    }

    fn ended(owner: Owner) -> Ended {
        Ended {
            owner,
            process: Process {
                pid: 219_425,
                parent: 1,
                started: 7,
                name: "rustc".to_owned(),
                bytes: 12 * GIB,
                shares: false,
            },
            chat: 24 * GIB,
            share: 13 * GIB,
            limit: 44 * GIB,
            chats: 3,
        }
    }

    #[test]
    fn a_chat_is_told_which_process_and_every_number() {
        assert_eq!(
            told(&ended(ONE)),
            "purlis ended this chat's `rustc` (pid 219425), because the runner was running out of \
             memory. It used 12.0 GB. This chat used 24.0 GB in all, and its share is 13.0 GB: \
             the runner has 44.0 GB for 3 chats. If a build failed with signal 9 (SIGKILL), this \
             is why. Run it again with fewer jobs, such as `CARGO_BUILD_JOBS=2 cargo build`."
        );
    }

    #[test]
    fn a_program_name_a_chat_chose_adds_no_line_of_its_own() {
        let mut named = ended(ONE);
        named.process.name = "a`\nb".to_owned();
        assert!(!told(&named).contains('\n'));
        assert!(!told(&named).contains("a`"));
    }

    #[test]
    fn only_the_chat_whose_process_it_was_is_told_and_once() {
        let sharing = Sharing::default();
        for (at, owner) in [ONE, OTHER, ELSEWHERE].into_iter().enumerate() {
            sharing.leads(owner, led(100 + u32::try_from(at).unwrap()));
        }
        let event = Event::Ended(ended(ONE));
        sharing.heard(&event);
        assert_eq!(told_now(&sharing, OTHER), Vec::<String>::new());
        assert_eq!(told_now(&sharing, ELSEWHERE), Vec::<String>::new());
        assert_eq!(told_now(&sharing, ONE), vec![told(&ended(ONE))]);
        assert_eq!(told_now(&sharing, ONE), Vec::<String>::new());
    }

    #[test]
    fn its_window_is_told_the_same_numbers() {
        let sharing = Sharing::default();
        let heard: Arc<Mutex<Vec<(u64, MemoryEnded)>>> = Arc::default();
        for house in [1, 2] {
            let heard = Arc::clone(&heard);
            sharing.house(
                house,
                Arc::new(move |ended| heard.lock().unwrap().push((house, ended))),
            );
        }
        sharing.leads(ONE, led(100));
        sharing.heard(&Event::Ended(ended(ONE)));
        assert_eq!(
            *heard.lock().unwrap(),
            vec![(
                1,
                MemoryEnded {
                    chat: 4,
                    total: 44 * GIB,
                    process: Some(ProcessEnded {
                        program: "rustc".to_owned(),
                        used: 12 * GIB,
                        chat_used: 24 * GIB,
                        share: 13 * GIB,
                        chats: 3,
                    }),
                }
            )]
        );
    }

    #[test]
    fn what_the_kernel_ended_is_told_to_every_chat_and_its_window_as_only_that() {
        let sharing = Sharing::default();
        let heard: Arc<Mutex<Vec<MemoryEnded>>> = Arc::default();
        let hears = Arc::clone(&heard);
        sharing.house(1, Arc::new(move |ended| hears.lock().unwrap().push(ended)));
        sharing.leads(ONE, led(100));
        sharing.leads(ELSEWHERE, led(200));
        sharing.heard(&Event::ByTheKernel { limit: 44 * GIB });
        let said = "The system ended a process on this runner, because it was out of memory \
                    (44.0 GB). It does not say whose. If a command of this chat's failed with \
                    signal 9 (SIGKILL), this may be why: run it again with fewer jobs, such as \
                    `CARGO_BUILD_JOBS=2 cargo build`.";
        assert_eq!(told_now(&sharing, ONE), vec![said]);
        assert_eq!(told_now(&sharing, ELSEWHERE), vec![said]);
        assert_eq!(
            *heard.lock().unwrap(),
            vec![MemoryEnded {
                chat: 4,
                total: 44 * GIB,
                process: None,
            }]
        );
    }

    #[test]
    fn what_did_not_reach_the_chat_is_told_again() {
        let sharing = Sharing::default();
        sharing.leads(ONE, led(100));
        sharing.heard(&Event::Ended(ended(ONE)));
        let (first, through) = sharing.untold(ONE);
        assert_eq!(
            sharing.untold(ONE),
            (first.clone(), through),
            "not told yet"
        );
        // Another is ended before the first is known to be told.
        let mut next = ended(ONE);
        next.process.pid = 8;
        sharing.heard(&Event::Ended(next.clone()));
        sharing.told_through(ONE, through);
        assert_eq!(told_now(&sharing, ONE), vec![told(&next)]);
        assert_eq!(told_now(&sharing, ONE), Vec::<String>::new());
    }

    #[test]
    fn a_chat_that_ended_leaves_nothing_to_the_next_of_its_number() {
        let sharing = Sharing::default();
        sharing.leads(ONE, led(100));
        sharing.heard(&Event::Ended(ended(ONE)));
        sharing.went(ONE);
        assert_eq!(sharing.chats(), vec![]);
        sharing.leads(ONE, led(300));
        assert_eq!(told_now(&sharing, ONE), Vec::<String>::new());
        // One that ended as its process was: nobody is left to tell.
        sharing.went(ONE);
        sharing.heard(&Event::Ended(ended(ONE)));
        sharing.leads(ONE, led(400));
        assert_eq!(told_now(&sharing, ONE), Vec::<String>::new());
    }

    #[test]
    fn a_chat_that_never_asks_keeps_only_the_newest() {
        let sharing = Sharing::default();
        sharing.leads(ONE, led(100));
        for pid in 0..20 {
            let mut one = ended(ONE);
            one.process.pid = pid;
            sharing.heard(&Event::Ended(one));
        }
        let untold = told_now(&sharing, ONE);
        assert_eq!(untold.len(), MOST_UNTOLD);
        assert!(untold[MOST_UNTOLD - 1].contains("(pid 19)"));
    }
}
