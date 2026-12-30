// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What carries a stop out, step by step** (#2226): one piece of code for the home and for a
//! window, each through what it can do to a chat ([`Carries`]). The machine is locked to decide
//! and never while a chat is touched: a line may wait on the program, and an end waits for it to go.

use std::collections::VecDeque;
use std::sync::MutexGuard;
use std::time::Duration;

use super::{Act, Facts, LAST_TURN, Stops};
use crate::dispatched;

/// Which clock of a stop runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Its last turn has as long as a last turn is given.
    LastTurn,
    /// Its interrupted turn has its moment to stop.
    Settled,
    /// Its line has as long as a line is given to start a turn purlis hears.
    Unheard,
}

/// **One side that carries stops out**: the home, or a window.
pub trait Carries {
    /// Its stop machine, locked. Let go of before anything below is called.
    fn stops(&self) -> MutexGuard<'_, Stops>;
    /// What it knows of chat `session` now. It never takes [`Self::stops`]: it is asked under it.
    fn facts(&self, session: u32) -> Facts;
    /// Chat `session`'s own stop has begun.
    fn begun(&self, session: u32);
    /// What chat `session` is typed for its last turn, asked just before it is typed.
    fn line(&self, session: u32) -> String;
    /// Whether chat `session` is a task, as its start is recorded.
    fn is_a_task(&self, session: u32) -> bool;
    /// Types `bytes`, purlis's own, into chat `session`.
    fn types(&self, session: u32, bytes: &[u8]) -> Result<(), String>;
    /// The line of [`Self::line`] was typed into task `session`: it works again from now.
    fn typed_its_line(&self, session: u32);
    /// Calls [`ran_out`] with `session`, `number` and `clock` in `after`, and returns at once.
    fn later(&self, session: u32, number: u64, after: Duration, clock: Clock);
    /// Ends chat `session`, says so to the chat that asked where `tell`, and lets go of its stop.
    fn ends(&self, session: u32, wrote: bool, tell: bool);
}

/// Carries `acts` out in order, and whatever each one leads to.
pub fn carry_out(on: &impl Carries, acts: Vec<Act>) {
    let mut acts = VecDeque::from(acts);
    while let Some(act) = acts.pop_front() {
        match act {
            Act::Begun {
                session,
                number,
                send,
            } => {
                on.begun(session);
                on.later(session, number, LAST_TURN, Clock::LastTurn);
                if send {
                    acts.push_front(Act::Send { session });
                }
            }
            Act::Send { session } => {
                if on.types(session, on.line(session).as_bytes()).is_err() {
                    // Nothing to write to: it is ended as it stands.
                    let more = on.stops().give_up(session, |chat| on.facts(chat));
                    for act in more.into_iter().rev() {
                        acts.push_front(act);
                    }
                } else if on.is_a_task(session) {
                    // The line starts a turn. One that starts none purlis hears ends the stop, by
                    // the bound a cancel's line has.
                    on.typed_its_line(session);
                    let number = on.stops().number(session);
                    if let Some(number) = number {
                        let within = dispatched::A_PROMPT_IS_HEARD_WITHIN;
                        on.later(session, number, within, Clock::Unheard);
                    }
                }
            }
            Act::Interrupt { session, number } => {
                if let Err(why) = on.types(session, dispatched::INTERRUPT) {
                    tracing::warn!("purlis: chat {session}'s turn could not be ended ({why})");
                }
                let within = dispatched::A_TURN_STOPS_WITHIN;
                on.later(session, number, within, Clock::Settled);
            }
            Act::End {
                session,
                wrote,
                tell,
            } => on.ends(session, wrote, tell),
            Act::Clock { session, number } => {
                on.later(session, number, LAST_TURN, Clock::LastTurn);
            }
        }
    }
}

/// Clock `clock` of stop `number` of chat `session` ran out. Nothing for a stop that is over.
pub fn ran_out(on: &impl Carries, session: u32, number: u64, clock: Clock) {
    let acts = {
        let mut stops = on.stops();
        let facts = |chat| on.facts(chat);
        match clock {
            Clock::LastTurn => stops.timed_out(session, number, facts),
            Clock::Settled => stops.settled(session, number, facts),
            Clock::Unheard => stops.unheard(session, number, facts),
        }
    };
    carry_out(on, acts);
}

#[cfg(test)]
mod tests;
