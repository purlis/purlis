// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a runner's host holds to share its memory among its chats: which run, and what of
//! theirs was ended and not yet told.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::{End, Ended, Event, Owner, Process, System, Watch};
use crate::browserfiles::bytes_said;
use crate::hookwire::MemoryEnded;

/// The most messages kept for a chat that runs no command to be told by: the newest.
pub const MOST_UNTOLD: usize = 8;

/// What tells a project's window.
pub type Tell = Arc<dyn Fn(MemoryEnded) + Send + Sync + 'static>;

/// **How a host's chats share its memory**, one for every project it holds.
#[derive(Clone, Default)]
pub struct Sharing(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    /// Each chat running, with its program's process.
    chats: HashMap<Owner, u32>,
    windows: HashMap<u64, Tell>,
    untold: HashMap<Owner, VecDeque<String>>,
}

impl Sharing {
    /// This machine's, watched from now for as long as anything holds it.
    pub fn of_this_machine() -> Sharing {
        let sharing = Sharing::default();
        sharing.watched(System::this());
        sharing
    }

    /// Starts the watcher over `system`, where it says what memory it has.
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
                    for event in watch.look(&sharing.chats(), Instant::now(), &mut end) {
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
    }

    /// Chat `owner` runs, its program the process `pid`.
    pub fn runs(&self, owner: Owner, pid: u32) {
        System::this().killed_first(pid);
        self.held().chats.insert(owner, pid);
    }

    /// Chat `owner` ended.
    pub fn went(&self, owner: Owner) {
        let mut held = self.held();
        held.chats.remove(&owner);
        held.untold.remove(&owner);
    }

    /// The chats running.
    pub fn chats(&self) -> Vec<(Owner, u32)> {
        self.held()
            .chats
            .iter()
            .map(|(o, pid)| (*o, *pid))
            .collect()
    }

    /// What `owner` was not told yet, oldest first, told now.
    pub fn untold(&self, owner: Owner) -> Vec<String> {
        self.held()
            .untold
            .remove(&owner)
            .map_or_else(Vec::new, Vec::from)
    }

    /// `event` goes to the chat it is about, told at its next command, and to its window.
    pub fn heard(&self, event: &Event) {
        let window = {
            let mut held = self.held();
            match event {
                Event::Ended(ended) => {
                    if !held.chats.contains_key(&ended.owner) {
                        return;
                    }
                    held.tell(ended.owner, told(ended));
                    held.windows
                        .get(&ended.owner.house)
                        .cloned()
                        .map(|tell| (tell, for_its_window(ended)))
                }
                Event::Unseen { limit } => {
                    for owner in held.chats.keys().copied().collect::<Vec<_>>() {
                        held.tell(owner, told_unseen(*limit));
                    }
                    None
                }
            }
        };
        // With nothing held: a window is told over its link.
        if let Some((tell, ended)) = window {
            tell(ended);
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Held {
    fn tell(&mut self, owner: Owner, said: String) {
        let untold = self.untold.entry(owner).or_default();
        if untold.len() == MOST_UNTOLD {
            untold.pop_front();
        }
        untold.push_back(said);
    }
}

fn for_its_window(ended: &Ended) -> MemoryEnded {
    MemoryEnded {
        chat: ended.owner.chat,
        program: program(ended),
        by_the_kernel: ended.by == End::Kernel,
        used: ended.process.bytes,
        chat_used: ended.chat,
        share: ended.share,
        total: ended.limit,
        chats: u32::try_from(ended.chats).unwrap_or(u32::MAX),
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

/// What the chat is told of a process of its own.
pub fn told(ended: &Ended) -> String {
    let (by, why) = match ended.by {
        End::Purlis => ("purlis", "was running out of memory"),
        End::Kernel => ("The kernel", "was out of memory"),
    };
    format!(
        "{by} ended this chat's `{}` (pid {}), because the runner {why}. It used {}. This chat \
         used {} in all, and its share is {}: the runner has {} for {} {}. If a build failed with \
         signal 9 (SIGKILL), this is why. Run it again with fewer jobs, such as \
         `CARGO_BUILD_JOBS=2`.",
        program(ended),
        ended.process.pid,
        bytes_said(ended.process.bytes),
        bytes_said(ended.chat),
        bytes_said(ended.share),
        bytes_said(ended.limit),
        ended.chats,
        if ended.chats == 1 { "chat" } else { "chats" },
    )
}

/// What each chat is told where the kernel ended a process and none knows whose.
pub fn told_unseen(limit: u64) -> String {
    format!(
        "The kernel ended a process on this runner, because it was out of memory ({}). purlis did \
         not see whose it was. If a command of this chat's failed with signal 9 (SIGKILL), this \
         may be why.",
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

    fn ended(owner: Owner, by: End) -> Ended {
        Ended {
            owner,
            by,
            process: Process {
                pid: 219_425,
                parent: 1,
                started: 7,
                name: "rustc".to_owned(),
                bytes: 12 * GIB,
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
            told(&ended(ONE, End::Purlis)),
            "purlis ended this chat's `rustc` (pid 219425), because the runner was running out of \
             memory. It used 12.0 GB. This chat used 24.0 GB in all, and its share is 13.0 GB: \
             the runner has 44.0 GB for 3 chats. If a build failed with signal 9 (SIGKILL), this \
             is why. Run it again with fewer jobs, such as `CARGO_BUILD_JOBS=2`."
        );
        assert_eq!(
            told(&ended(ONE, End::Kernel)),
            "The kernel ended this chat's `rustc` (pid 219425), because the runner was out of \
             memory. It used 12.0 GB. This chat used 24.0 GB in all, and its share is 13.0 GB: \
             the runner has 44.0 GB for 3 chats. If a build failed with signal 9 (SIGKILL), this \
             is why. Run it again with fewer jobs, such as `CARGO_BUILD_JOBS=2`."
        );
    }

    #[test]
    fn a_program_name_a_chat_chose_adds_no_line_of_its_own() {
        let mut named = ended(ONE, End::Purlis);
        named.process.name = "a`\nb".to_owned();
        assert!(!told(&named).contains('\n'));
        assert!(!told(&named).contains("a`"));
    }

    #[test]
    fn only_the_chat_whose_process_it_was_is_told_and_once() {
        let sharing = Sharing::default();
        for (at, owner) in [ONE, OTHER, ELSEWHERE].into_iter().enumerate() {
            sharing.runs(owner, 100 + u32::try_from(at).unwrap());
        }
        let event = Event::Ended(ended(ONE, End::Purlis));
        sharing.heard(&event);
        assert_eq!(sharing.untold(OTHER), Vec::<String>::new());
        assert_eq!(sharing.untold(ELSEWHERE), Vec::<String>::new());
        assert_eq!(sharing.untold(ONE), vec![told(&ended(ONE, End::Purlis))]);
        assert_eq!(sharing.untold(ONE), Vec::<String>::new());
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
        sharing.runs(ONE, 100);
        sharing.heard(&Event::Ended(ended(ONE, End::Kernel)));
        assert_eq!(
            *heard.lock().unwrap(),
            vec![(
                1,
                MemoryEnded {
                    chat: 4,
                    program: "rustc".to_owned(),
                    by_the_kernel: true,
                    used: 12 * GIB,
                    chat_used: 24 * GIB,
                    share: 13 * GIB,
                    total: 44 * GIB,
                    chats: 3,
                }
            )]
        );
    }

    #[test]
    fn one_the_kernel_ended_unseen_is_told_to_every_chat_as_only_that() {
        let sharing = Sharing::default();
        sharing.runs(ONE, 100);
        sharing.runs(ELSEWHERE, 200);
        sharing.heard(&Event::Unseen { limit: 44 * GIB });
        let said = "The kernel ended a process on this runner, because it was out of memory \
                    (44.0 GB). purlis did not see whose it was. If a command of this chat's \
                    failed with signal 9 (SIGKILL), this may be why.";
        assert_eq!(sharing.untold(ONE), vec![said]);
        assert_eq!(sharing.untold(ELSEWHERE), vec![said]);
    }

    #[test]
    fn a_chat_that_ended_leaves_nothing_to_the_next_of_its_number() {
        let sharing = Sharing::default();
        sharing.runs(ONE, 100);
        sharing.heard(&Event::Ended(ended(ONE, End::Purlis)));
        sharing.went(ONE);
        assert_eq!(sharing.chats(), vec![]);
        sharing.runs(ONE, 300);
        assert_eq!(sharing.untold(ONE), Vec::<String>::new());
        // One that ended as its process was: nobody is left to tell.
        sharing.went(ONE);
        sharing.heard(&Event::Ended(ended(ONE, End::Purlis)));
        sharing.runs(ONE, 400);
        assert_eq!(sharing.untold(ONE), Vec::<String>::new());
    }

    #[test]
    fn a_chat_that_never_asks_keeps_only_the_newest() {
        let sharing = Sharing::default();
        sharing.runs(ONE, 100);
        for pid in 0..20 {
            let mut one = ended(ONE, End::Purlis);
            one.process.pid = pid;
            sharing.heard(&Event::Ended(one));
        }
        let untold = sharing.untold(ONE);
        assert_eq!(untold.len(), MOST_UNTOLD);
        assert!(untold[MOST_UNTOLD - 1].contains("(pid 19)"));
    }
}
