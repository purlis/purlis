// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a window asked its project's home to stop, until that is over** (#2226, ADR 0134's record
//! of 2026-12-29): each press told until it is answered, and what each answer leaves the window to
//! do. The deciding alone: nothing here touches a chat, and it holds ids and no text of any.
//!
//! **Only a home that says so, or that carries out no stop at all, leaves a chat to the window.** One
//! that says nothing is asked again by the same id, and after [`SAID_UNANSWERED_AFTER`] the person is
//! told: their next press ends the chat now. One that never said anything is waited for no longer than
//! that. So the person is told of a stop whose home took it and went, where none has answered for as long
//! since.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use super::presses::{Press, Pressed, Taken, Whose};
use super::{LAST_TURN, Way};
use crate::decider::{StopUnderWay, StopsHere};
use crate::dispatchlimits::Reached;

/// A chat asked of again by its press: its place in that press, the run, how it is stopped, and by whom.
type AskedAgain = (usize, Pressed, Way, Whose);

/// How long a press goes unanswered before the home is told it again.
pub const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(2);

/// How often the home is asked how its stops stand, where it says of none that it moved.
pub const LOOKED_AT_EVERY: Duration = Duration::from_secs(3);

/// How long a press goes unanswered before the person is told so.
pub const SAID_UNANSWERED_AFTER: Duration = Duration::from_secs(10);

/// How long after a chat's program ended the home has to say that its stop is over. The window then
/// says it itself: with no program left, nothing of it can be done twice.
pub const ENDED_AND_NOT_SAID: Duration = Duration::from_secs(2);

/// What a press says it was told to, where no home had said what it goes by.
const NOT_HEARD_FROM: &str = "not-heard-from";

/// What an answer, or none, leaves the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The home carries it out: it is drawn as stopping from now on.
    Taken { chat: u32 },
    /// The window stops these itself, together, deepest first.
    ToTheWindow { chats: Vec<u32>, way: Way },
    /// A home may have typed a line into it. The window types none, and ends it as its turn
    /// ends, or once `left` has passed.
    GoesOn { chat: u32, left: Duration },
    /// The home has ended it, or that run of it is gone.
    Over { chat: u32 },
    /// Nobody stops it by that press. The home may be stopping it by another, and says so
    /// ([`Next::Found`]).
    Refused { chat: u32 },
    /// The home is stopping a chat this window did not ask it to.
    Found(StopUnderWay),
    /// The home has not answered for it.
    Unanswered { chat: u32 },
}

/// How the project's home stands, as its window knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    /// It has answered this window, or none was there yet.
    Answers,
    /// It has not answered this window at all.
    NotHeard,
    /// Its link ended, and no other came.
    Gone,
}

/// A press the home has not answered.
#[derive(Debug)]
struct Sent {
    press: Press,
    asked: Instant,
    told: Option<Instant>,
    /// The person was told that it goes unanswered.
    said: bool,
}

/// A chat the home was asked to stop.
#[derive(Debug)]
struct One {
    named: Pressed,
    /// The last press of it, its place among that one's chats, how and whose.
    press: String,
    place: usize,
    way: Way,
    whose: Whose,
    began: Instant,
    /// The home that took it, by the id that one goes by.
    home: Option<String>,
    /// The person was told that this home went, and that none came after it.
    said: bool,
    /// When its program ended, as this window heard.
    ended: Option<Instant>,
}

impl One {
    fn left(&self, now: Instant) -> Duration {
        LAST_TURN.saturating_sub(now.saturating_duration_since(self.began))
    }
}

/// **The stops a window left to its home.**
#[derive(Debug, Default)]
pub struct Asked {
    presses: Vec<Sent>,
    chats: BTreeMap<u32, One>,
    /// Since when no home there has answered, after one that did.
    gone: Option<Instant>,
}

impl Asked {
    /// The home is to be told `press`.
    pub fn asks(&mut self, press: Press, now: Instant) {
        for (place, named) in press.chats.iter().enumerate() {
            let before = self
                .chats
                .remove(&named.chat)
                .filter(|one| one.named.program == named.program);
            let one = One {
                named: named.clone(),
                press: press.id.clone(),
                place,
                way: press.way,
                whose: press.whose.clone(),
                began: before.as_ref().map_or(now, |one| one.began),
                home: before.as_ref().and_then(|one| one.home.clone()),
                said: before.as_ref().is_some_and(|one| one.said),
                ended: before.and_then(|one| one.ended),
            };
            self.chats.insert(named.chat, one);
        }
        self.presses.push(Sent {
            press,
            asked: now,
            told: None,
            said: false,
        });
    }

    /// Whether the home was asked to stop chat `chat`, and that is not over.
    pub fn holds(&self, chat: u32) -> bool {
        self.chats.contains_key(&chat)
    }

    /// The run of chat `chat` that the home was asked to stop.
    pub fn named(&self, chat: u32) -> Option<&Pressed> {
        self.chats.get(&chat).map(|one| &one.named)
    }

    /// Whether press `id` has still to be answered, for a chat of it at least.
    pub fn waits_for(&self, id: &str) -> bool {
        self.presses.iter().any(|sent| sent.press.id == id)
    }

    /// Whether the person was told that a press of chat `chat` goes unanswered, or that the home which took
    /// it has gone, and that is still so.
    pub fn said_unanswered(&self, chat: u32) -> bool {
        if self.chats.get(&chat).is_some_and(|one| one.said) {
            return true;
        }
        let said = self.presses.iter().filter(|sent| sent.said);
        said.flat_map(|sent| &sent.press.chats)
            .any(|one| one.chat == chat)
    }

    /// Whether nothing is asked of the home.
    pub fn is_empty(&self) -> bool {
        self.chats.is_empty()
    }

    /// **The presses to tell the home now**, which goes by `home` as far as the window knows: those
    /// it was not told, and those it left unanswered. From then on each names the home it was told.
    pub fn tells(&mut self, home: Option<&str>, now: Instant) -> Vec<Press> {
        let due = |sent: &&mut Sent| {
            sent.told
                .is_none_or(|told| now.saturating_duration_since(told) >= ASKED_AGAIN_AFTER)
        };
        let mut tells = Vec::new();
        for sent in self.presses.iter_mut().filter(due) {
            tells.push(sent.press.clone());
            sent.told = Some(now);
            // A home not heard from yet is one all the same: another is told that it was told.
            let home = || home.unwrap_or(NOT_HEARD_FROM).to_owned();
            sent.press.home.get_or_insert_with(home);
        }
        tells
    }

    /// When the home is to be asked next, with nothing else moving; none where nothing is asked of it.
    pub fn asks_in(&self, now: Instant) -> Option<Duration> {
        if self.is_empty() {
            return None;
        }
        let of = |sent: &Sent| {
            sent.told.map_or(Duration::ZERO, |told| {
                ASKED_AGAIN_AFTER.saturating_sub(now.saturating_duration_since(told))
            })
        };
        let soonest = self.presses.iter().map(of).min();
        Some(soonest.unwrap_or(LOOKED_AT_EVERY).min(LOOKED_AT_EVERY))
    }

    /// **What the home's answer to `told` leaves the window to do.** `said` is none from a home that
    /// carries out no stop.
    pub fn answered(
        &mut self,
        told: &[Press],
        said: Option<&StopsHere>,
        now: Instant,
    ) -> Vec<Next> {
        self.gone = None;
        let Some(said) = said else {
            return self.no_home_stops_them(told, now);
        };
        let mut next = Vec::new();
        // The last press of a chat is what holds for it.
        let mut decided = BTreeSet::new();
        for press in told.iter().rev() {
            let Some((_, answers)) = said.answers.iter().find(|(id, _)| *id == press.id) else {
                continue;
            };
            self.presses.retain(|sent| sent.press.id != press.id);
            let mut to_the_window = Vec::new();
            for (chat, taken) in answers {
                let Some(one) = self.chats.get_mut(chat) else {
                    continue;
                };
                if !decided.insert(*chat) {
                    continue;
                }
                // Pressed again since: what becomes of that press is what holds, and it is this
                // window's to wait for or known already.
                if one.press != press.id && !matches!(taken, Taken::Here | Taken::Gone) {
                    continue;
                }
                match taken {
                    Taken::Here => {
                        if one.home.is_none() || one.said {
                            next.push(Next::Taken { chat: *chat });
                        }
                        one.home = Some(said.home.clone());
                        one.said = false;
                        continue;
                    }
                    Taken::NotHere => to_the_window.push(*chat),
                    // An end now types nothing, so it is safe whatever another home did.
                    Taken::NotKnown if one.way == Way::Now => to_the_window.push(*chat),
                    Taken::Refused => next.push(Next::Refused { chat: *chat }),
                    Taken::Gone => next.push(Next::Over { chat: *chat }),
                    Taken::NotKnown => next.push(Next::GoesOn {
                        chat: *chat,
                        left: one.left(now),
                    }),
                }
                self.leaves(*chat);
            }
            if !to_the_window.is_empty() {
                next.push(Next::ToTheWindow {
                    chats: to_the_window,
                    way: press.way,
                });
            }
        }
        next.extend(self.stand(said, now));
        next
    }

    /// How the stops the home had taken stand, by what it says is under way.
    fn stand(&mut self, said: &StopsHere, now: Instant) -> Vec<Next> {
        let under_way: BTreeSet<&str> = said
            .under_way
            .iter()
            .map(|one| one.program.as_str())
            .collect();
        let mut over = Vec::new();
        let mut drawn_again = Vec::new();
        let mut asked_again: BTreeMap<(String, String), Vec<AskedAgain>> = BTreeMap::new();
        for (chat, one) in &mut self.chats {
            let Some(home) = one.home.clone() else {
                continue;
            };
            if under_way.contains(one.named.program.as_str()) {
                one.home = Some(said.home.clone());
                if std::mem::take(&mut one.said) {
                    drawn_again.push(Next::Taken { chat: *chat });
                }
            } else if home == said.home {
                over.push(*chat);
            } else {
                // Another home, which says nothing of it: the one that took it may have ended it, or
                // not. It is asked, by the same press.
                one.home = None;
                asked_again
                    .entry((one.press.clone(), home))
                    .or_default()
                    .push((one.place, one.named.clone(), one.way, one.whose.clone()));
            }
        }
        for ((id, home), mut chats) in asked_again {
            // One that is to be told already is told, by the home that took it.
            if let Some(sent) = self.presses.iter_mut().find(|sent| sent.press.id == id) {
                sent.press.home.get_or_insert(home);
                continue;
            }
            chats.sort_by_key(|(place, ..)| *place);
            let Some((_, _, way, whose)) = chats.first().cloned() else {
                continue;
            };
            self.presses.push(Sent {
                press: Press {
                    id,
                    chats: chats.into_iter().map(|(_, named, ..)| named).collect(),
                    way,
                    whose,
                    home: Some(home),
                },
                asked: now,
                told: None,
                said: false,
            });
        }
        let mut next = drawn_again;
        for chat in over {
            self.leaves(chat);
            next.push(Next::Over { chat });
        }
        let known: BTreeSet<&str> = self
            .chats
            .values()
            .map(|one| one.named.program.as_str())
            .collect();
        let found = |one: &&StopUnderWay| !known.contains(one.program.as_str());
        next.extend(
            said.under_way
                .iter()
                .filter(found)
                .cloned()
                .map(Next::Found),
        );
        next
    }

    /// The home there now carries out no stop: each is the window's, which types nothing into one
    /// that another home may have typed into.
    fn no_home_stops_them(&mut self, told: &[Press], now: Instant) -> Vec<Next> {
        let mut next = Vec::new();
        for press in told.iter().rev() {
            let mut to_the_window = Vec::new();
            for named in &press.chats {
                let last = |one: &&One| one.press == press.id;
                let Some(one) = self.chats.get(&named.chat).filter(last) else {
                    continue;
                };
                // An end now types nothing, so it is safe whatever another home did.
                let safe = press.way == Way::Now || (press.home.is_none() && one.home.is_none());
                if safe {
                    to_the_window.push(named.chat);
                    self.leaves(named.chat);
                }
            }
            if !to_the_window.is_empty() {
                next.push(Next::ToTheWindow {
                    chats: to_the_window,
                    way: press.way,
                });
            }
        }
        // One not told yet is told next: no home may have typed into it.
        let untold: BTreeSet<u32> = self
            .presses
            .iter()
            .filter(|sent| sent.told.is_none())
            .flat_map(|sent| sent.press.chats.iter().map(|one| one.chat))
            .collect();
        let told = |(chat, _): &(&u32, &One)| !untold.contains(chat);
        let (ends_now, goes_on): (Vec<_>, Vec<_>) = self
            .chats
            .iter()
            .filter(told)
            .map(|(chat, one)| (one.way, one.place, *chat, one.left(now)))
            .partition(|(way, ..)| *way == Way::Now);
        for (_, _, chat, left) in goes_on {
            self.leaves(chat);
            next.push(Next::GoesOn { chat, left });
        }
        let mut ends_now: Vec<(usize, u32)> = ends_now
            .into_iter()
            .map(|(_, place, chat, _)| (place, chat))
            .collect();
        ends_now.sort_unstable();
        self.is_the_window_s(
            ends_now.into_iter().map(|(_, chat)| chat).collect(),
            Way::Now,
            &mut next,
        );
        next
    }

    /// The window stops `chats` itself, together, deepest first. Nothing for none.
    fn is_the_window_s(&mut self, chats: Vec<u32>, way: Way, next: &mut Vec<Next>) {
        if chats.is_empty() {
            return;
        }
        chats.iter().for_each(|chat| self.leaves(*chat));
        next.push(Next::ToTheWindow { chats, way });
    }

    /// The home there has never answered this window: a press it has left unanswered for
    /// [`SAID_UNANSWERED_AFTER`] is the window's, unless a home that was heard was told it. The home may
    /// have taken it all the same, so where it was told it the window types nothing.
    fn no_home_was_heard(&mut self, now: Instant) -> Vec<Next> {
        let due = |sent: &&Sent| {
            let home = sent.press.home.as_deref();
            home.is_none_or(|home| home == NOT_HEARD_FROM)
                && now.saturating_duration_since(sent.asked) >= SAID_UNANSWERED_AFTER
        };
        let given_back: Vec<(Vec<u32>, Way, bool)> = self
            .presses
            .iter()
            .filter(due)
            .map(|sent| {
                // The last press of a chat is what holds for it.
                let of = |chat: &u32| {
                    let one = self.chats.get(chat);
                    one.is_some_and(|one| one.press == sent.press.id && one.home.is_none())
                };
                let chats = sent.press.chats.iter().map(|one| one.chat);
                let typed = sent.told.is_some() && sent.press.way == Way::Report;
                (chats.filter(of).collect(), sent.press.way, typed)
            })
            .collect();
        let mut next = Vec::new();
        for (chats, way, typed) in given_back {
            if !typed {
                self.is_the_window_s(chats, way, &mut next);
                continue;
            }
            for chat in chats {
                let left = self.chats.get(&chat).map(|one| one.left(now));
                self.leaves(chat);
                next.extend(left.map(|left| Next::GoesOn { chat, left }));
            }
        }
        next
    }

    /// The window goes on with `found`, the run of chat `named`, which `home` is stopping
    /// ([`Next::Found`]).
    pub fn found(&mut self, named: Pressed, limit: Option<Reached>, home: String, now: Instant) {
        let one = One {
            press: crate::dispatchrecord::mint(),
            place: 0,
            way: Way::Report,
            whose: limit.map_or(Whose::Person, |reached| Whose::Limit { reached }),
            began: now,
            home: Some(home),
            said: false,
            ended: None,
            named,
        };
        self.chats.insert(one.named.chat, one);
    }

    /// The program of chat `chat` ended.
    pub fn ended(&mut self, chat: u32, now: Instant) {
        if let Some(one) = self.chats.get_mut(&chat) {
            one.ended.get_or_insert(now);
        }
    }

    /// Chat `chat` is stopped by the home no more, or is closed.
    pub fn leaves(&mut self, chat: u32) {
        self.chats.remove(&chat);
        for sent in &mut self.presses {
            sent.press.chats.retain(|one| one.chat != chat);
        }
        self.presses.retain(|sent| !sent.press.chats.is_empty());
    }

    /// Each stop a home took is said to go unanswered once that one has gone and none has answered for
    /// [`SAID_UNANSWERED_AFTER`]. It may have typed its line, so the stop is no window's yet.
    fn its_home_went(&mut self, now: Instant, home: Home) -> Vec<Next> {
        if home == Home::Answers {
            self.gone = None;
            return Vec::new();
        }
        let gone = *self.gone.get_or_insert(now);
        if now.saturating_duration_since(gone) < SAID_UNANSWERED_AFTER {
            return Vec::new();
        }
        let taken = |(_, one): &(&u32, &mut One)| one.home.is_some() && !one.said;
        let untold = self.chats.iter_mut().filter(taken);
        untold
            .map(|(chat, one)| {
                one.said = true;
                Next::Unanswered { chat: *chat }
            })
            .collect()
    }

    /// **What has gone on for longer than it may**, to be asked every second or so. `home` says
    /// how the project's home stands.
    pub fn looks(&mut self, now: Instant, home: Home) -> Vec<Next> {
        let mut next = if home == Home::NotHeard {
            self.no_home_was_heard(now)
        } else {
            Vec::new()
        };
        next.extend(self.its_home_went(now, home));
        for sent in &mut self.presses {
            let waited = now.saturating_duration_since(sent.asked);
            if !sent.said && waited >= SAID_UNANSWERED_AFTER {
                sent.said = true;
                let chats = sent.press.chats.iter();
                next.extend(chats.map(|one| Next::Unanswered { chat: one.chat }));
            }
        }
        let mut ended: Vec<(usize, u32)> = self
            .chats
            .iter()
            .filter(|(_, one)| {
                one.ended
                    .is_some_and(|at| now.saturating_duration_since(at) >= ENDED_AND_NOT_SAID)
            })
            .map(|(chat, one)| (one.place, *chat))
            .collect();
        ended.sort_unstable();
        let chats = ended.into_iter().map(|(_, chat)| chat).collect();
        self.is_the_window_s(chats, Way::Now, &mut next);
        next
    }
}

#[cfg(test)]
mod tests;
