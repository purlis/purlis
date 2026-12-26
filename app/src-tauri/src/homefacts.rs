// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this window knows of its chats, for whoever answers their questions** (#10617, ADR
//! 0134). The answers are written once, in the core ([`purlis_core::decider`]), over a record of
//! the project's chats.
//!
//! **The project's home answers its own chats.** This window tells it what only a window knows
//! of them ([`HomeTold`]): every open chat as it takes the project, then each that changed. The
//! home answers with a window there or none, and never asks this one.
//!
//! **This window answers the rest** ([`answer`]) from the same facts, read as they are asked: a
//! runner's chats, whose own host is not their home, and every chat where no session host runs.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};
use std::time::Duration;

use purlis_core::decider::{self, ChatFacts, HomeHolds, ProjectFacts, Record, Stands, Telling};
use purlis_core::dispatchrecord::{ChatRef, Record as Dispatched};
use purlis_core::hookwire::{Answer, Ask};

use crate::planes::{Held, PlaneId};

/// **Every open chat of `held`, as its questions are answered from**, by number.
pub(crate) fn every(held: &Held) -> Vec<ChatFacts> {
    let mut chats = held.chats().facts();
    for one in &mut chats {
        (one.stuck, one.left_work) = held.noticed().told_of(one.chat);
        one.asks_open = held.asks_open_for(one.chat);
        one.notice_in_turn = held.chats().blocks().asks_from_turn(one.chat);
        one.hibernated =
            held.hibernated().of(one.chat).is_some() || held.hibernated().in_flight(one.chat);
        (one.heard, one.restart) = held.tasks().ledger().heard_of(one.chat);
    }
    chats
}

/// What this window holds of the project besides its open chats.
fn project(held: &Held) -> ProjectFacts {
    let (_, starting) = held.chats().numbers_held();
    let mut starting: Vec<u32> = starting.into_iter().collect();
    starting.sort_unstable();
    ProjectFacts {
        starting,
        not_back: held
            .chats()
            .not_back()
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
        unstarted: crate::unstarted::waiting(held)
            .into_iter()
            .map(|task| decider::Unstarted {
                asker: task.asker,
                chat: task.number,
                name: task.name,
            })
            .collect(),
        deferred: held.prerequisites().deferred(),
    }
}

/// **This window's answer to `ask`**, where it is one the core answers. `still_waits` says
/// whether whoever asked is still there to read it.
pub(crate) fn answer(
    held: &Held,
    plane: &PlaneId,
    ask: &Ask,
    still_waits: &dyn Fn() -> bool,
) -> Option<Answer> {
    decider::answer(&InTheWindow::of(held, plane), ask, still_waits)
}

/// **The `purlis.chats` data of workspace `workspace`** in the project `held`, `plane`.
pub(crate) fn listed(
    held: &Held,
    plane: &PlaneId,
    workspace: &str,
    asked: purlis_core::catalogue::chats::Asked,
) -> serde_json::Value {
    decider::listed(&InTheWindow::of(held, plane), workspace, asked)
}

/// The open project, read for one question.
struct InTheWindow<'a> {
    held: &'a Held,
    plane: &'a PlaneId,
    /// How often the project had closed as the question began ([`crate::chatlisting::Begun`]).
    begun: crate::chatlisting::Begun,
}

impl<'a> InTheWindow<'a> {
    fn of(held: &'a Held, plane: &'a PlaneId) -> Self {
        Self {
            held,
            plane,
            begun: crate::chatlisting::Begun::of(plane),
        }
    }
}

impl Record for InTheWindow<'_> {
    fn root(&self) -> &std::path::Path {
        self.held.root()
    }

    /// The window is purlis's app.
    fn checks_the_policy(&self) -> bool {
        true
    }

    /// A chat whose start is not on the list of open ones yet, and one just off it, is known by
    /// its attendance alone: its policy is the project's, with no press.
    fn chat(&self, chat: u32) -> Option<ChatFacts> {
        let open = self.held.chats().facts_of(chat);
        Some(open.unwrap_or_else(|| ChatFacts {
            chat,
            attendance: self.held.chats().attendance_of(chat),
            ..ChatFacts::default()
        }))
    }

    fn chats(&self) -> Vec<ChatFacts> {
        every(self.held)
    }

    fn project(&self) -> ProjectFacts {
        project(self.held)
    }

    fn stands(&self, chats: &[u32]) -> HashMap<u32, Stands> {
        let board = self.held.board();
        chats
            .iter()
            .map(|chat| {
                let glance = board.glance(*chat);
                let stands = Stands {
                    state: glance.state,
                    needs_you: board.now(*chat).needs_you,
                    on_its_prompt: glance.waits_on_its_prompt(),
                    own_work: glance.own_work,
                    turns: glance.turns,
                };
                (*chat, stands)
            })
            .collect()
    }

    fn last_moved(&self, chat: u32) -> Option<i64> {
        crate::chatlisting::last_moved(self.plane, chat)
    }

    fn prerequisites(&self) -> purlis_core::prerequisites::List {
        self.held.prerequisites().current(self.held.root())
    }

    fn told(&self, chat: u32, with: &mut dyn FnMut(&mut purlis_core::awareness::Told)) {
        self.held.chats().with_told(chat, with);
    }

    fn orphaned(&self, asker: &ChatRef, here: &dyn Fn(&ChatRef) -> bool) -> Vec<Dispatched> {
        self.held
            .tasks()
            .orphaned(self.held.root(), asker, here, Dispatched::clone)
    }

    fn drawn(&self, with: &mut dyn FnMut(&[Dispatched])) {
        self.begun.with_records(self.plane, self.held.root(), with);
    }
}

/// Tells the project's home, over the link that holds the project, and answers what it holds.
pub(crate) type Teller = Arc<dyn Fn(Telling) -> Result<HomeHolds, String> + Send + Sync + 'static>;

/// How long after a change the home is told, so what changes together is told once.
const TOLD_AFTER: Duration = Duration::from_millis(50);

/// **What this window has told the project's home**, and what tells it (#10617).
#[derive(Default)]
pub struct HomeTold {
    held: Mutex<Tells>,
}

#[derive(Default)]
struct Tells {
    /// What tells the home of now, and its number among them: a home that holds the project
    /// anew is told every chat.
    teller: Option<(u64, Teller)>,
    /// The next teller's number.
    next: u64,
    /// The person pressed Accept since the home was last told.
    accepted: bool,
    /// Wakes the thread that tells it.
    wake: Option<mpsc::SyncSender<()>>,
}

/// What the home of teller `of` was last told.
#[derive(Default)]
struct Said {
    of: Option<u64>,
    chats: BTreeMap<u32, ChatFacts>,
    project: Option<ProjectFacts>,
}

impl Said {
    /// What of `chats` and `project` the home was not told; none where it was told it all.
    fn unsaid(
        &self,
        of: u64,
        chats: &[ChatFacts],
        project: &ProjectFacts,
        accepted: bool,
    ) -> Option<Telling> {
        let whole = self.of != Some(of);
        let telling = Telling {
            whole,
            chats: chats
                .iter()
                .filter(|one| whole || self.chats.get(&one.chat) != Some(one))
                .cloned()
                .collect(),
            gone: self
                .chats
                .keys()
                .filter(|chat| !whole && !chats.iter().any(|one| one.chat == **chat))
                .copied()
                .collect(),
            project: (whole || self.project.as_ref() != Some(project)).then(|| project.clone()),
            accepted,
        };
        (telling != Telling::default()).then_some(telling)
    }

    fn told(&mut self, of: u64, chats: Vec<ChatFacts>, project: ProjectFacts) {
        *self = Self {
            of: Some(of),
            chats: chats.into_iter().map(|one| (one.chat, one)).collect(),
            project: Some(project),
        };
    }
}

impl HomeTold {
    fn state(&self) -> MutexGuard<'_, Tells> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **The project's home holds it, and `teller` tells it**: every chat from now, and each
    /// change after.
    pub(crate) fn tell_through(&self, teller: Teller) {
        {
            let mut state = self.state();
            state.next += 1;
            state.teller = Some((state.next, teller));
        }
        self.changed();
    }

    /// Something the home is told may have changed. Returns at once, whatever lock is held.
    pub(crate) fn changed(&self) {
        if let Some(wake) = &self.state().wake {
            // One that waits already reads what this one changed.
            let _ = wake.try_send(());
        }
    }

    /// The person pressed Accept in this window: the key an acceptance is sealed with may be new.
    pub(crate) fn accepted(&self) {
        self.state().accepted = true;
        self.changed();
    }

    /// **Tells the home of `held` what changes, from now on**, on a thread of its own that ends
    /// with the project.
    pub(crate) fn follows(self: &Arc<Self>, held: Weak<Held>) {
        let (wake, woken) = mpsc::sync_channel(1);
        self.state().wake = Some(wake);
        let told = Arc::downgrade(self);
        let spawned = std::thread::Builder::new()
            .name("purlis-home-told".into())
            .spawn(move || {
                let mut said = Said::default();
                while woken.recv().is_ok() {
                    std::thread::sleep(TOLD_AFTER);
                    let (Some(told), Some(held)) = (told.upgrade(), held.upgrade()) else {
                        return;
                    };
                    told.tell(&held, &mut said);
                }
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: this project's home is told nothing of its chats ({why})");
        }
        // The home may have taken the project before this.
        self.changed();
    }

    /// Tells the home what it was not told, and lowers what it knows better.
    fn tell(&self, held: &Held, said: &mut Said) {
        let (teller, accepted) = {
            let mut state = self.state();
            let Some(teller) = state.teller.clone() else {
                return;
            };
            (teller, std::mem::take(&mut state.accepted))
        };
        let (of, tell) = teller;
        let (chats, project) = (every(held), project(held));
        let Some(telling) = said.unsaid(of, &chats, &project, accepted) else {
            return;
        };
        match tell(telling) {
            Ok(holds) => {
                said.told(of, chats, project);
                for (chat, id) in holds.unattended {
                    held.chats().unattended_at_home(chat, id.as_deref());
                }
            }
            Err(why) => {
                // Told whole again at the next change, or to the home that comes after this one.
                *said = Said::default();
                self.state().accepted |= accepted;
                tracing::warn!("purlis: this project's home was not told of its chats: {why}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(chat: u32) -> ChatFacts {
        ChatFacts {
            chat,
            name: format!("chat {chat}"),
            ..ChatFacts::default()
        }
    }

    #[test]
    fn a_home_that_takes_the_project_is_told_every_chat_and_then_only_what_changed() {
        let mut said = Said::default();
        let project = ProjectFacts::default();
        let first = said
            .unsaid(1, &[chat(1), chat(2)], &project, false)
            .expect("everything");
        assert!(first.whole);
        assert_eq!(first.chats, [chat(1), chat(2)]);
        assert_eq!(first.project, Some(ProjectFacts::default()));
        said.told(1, vec![chat(1), chat(2)], project.clone());
        assert_eq!(said.unsaid(1, &[chat(1), chat(2)], &project, false), None);

        let stuck = ChatFacts {
            stuck: true,
            ..chat(2)
        };
        let next = said
            .unsaid(1, &[stuck.clone()], &project, false)
            .expect("a change");
        let expected = Telling {
            chats: vec![stuck],
            gone: vec![1],
            ..Telling::default()
        };
        assert_eq!(next, expected);
        // A home that holds the project anew knows nothing of it.
        assert!(
            said.unsaid(2, &[chat(1)], &project, false)
                .expect("all")
                .whole
        );
    }

    #[test]
    fn a_press_of_accept_is_told_even_where_no_chat_changed() {
        let mut said = Said::default();
        let project = ProjectFacts::default();
        said.told(1, Vec::new(), project.clone());
        assert_eq!(
            said.unsaid(1, &[], &project, true),
            Some(Telling {
                accepted: true,
                ..Telling::default()
            })
        );
    }
}
