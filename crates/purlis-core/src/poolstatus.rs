// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a pool's link stands** (#7865, decided in #7189 T9 Q8): what `purlis pool status`
//! prints and Pool setup's status bar shows: the pool's state, the cause, the attempt, the next
//! try, the last link's step times and the measured round trip.
//!
//! **Read from the links, never from a log** ([`purlis_session_protocol::hostlink::Status`]): the
//! window answers from the links it keeps and from those its chats run over (#10915), to a chat over the hook socket and to
//! the person's terminal over the window line. A chat may ask: it is a read, and it carries
//! nothing a chat should not see.
//!
//! **No host, user, path or key.** Every field is a word of a fixed set (a state, a cause, a
//! step's name, an outcome), a number, or the pool's own name, which has a pool name's shape. A
//! [`Standing`] read off the wire is shown only through [`Standing::checked`], which drops any
//! word outside those sets, so a peer that sent one gets none of it printed.

use std::time::Duration;

use purlis_session_protocol::hostlink::Status;
use purlis_session_protocol::steps::{Cause, Name, OUTCOMES};
use serde::{Deserialize, Serialize};

/// **A pool's state**, as the status bar names it: the five ruled on #7191, and those a kept
/// link adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// A link is up.
    Linked,
    /// The first try is under way.
    Connecting,
    /// purlis can't reach it and keeps trying.
    Unreachable,
    /// The machine answers and refuses; purlis stopped trying.
    Refused,
    /// The machine presents another host key, CA or engine; purlis stopped and waits for an OK.
    HostKeyChanged,
    /// The runner answered with another key than the one paired.
    KeyChanged,
    /// The runner is gone: removed outside purlis.
    RunnerGone,
    /// No link to it is open now, the window's or its chats': no chat or check runs there.
    NotLinked,
}

impl State {
    /// What the state says, in plain words, after the pool's name.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            State::Linked => "linked",
            State::Connecting => "connecting",
            State::Unreachable => "unreachable, and purlis keeps trying",
            State::Refused => "refused, and purlis stopped trying",
            State::HostKeyChanged => {
                "its machine shows a different host key, and purlis stopped until you check it"
            }
            State::KeyChanged => "its runner answered with another key than the one paired",
            State::RunnerGone => "its runner is gone",
            State::NotLinked => "not linked now: no chat or check holds a link to it",
        }
    }
}

/// One step of the last link, and how long it took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepTime {
    /// The step's name, as its log line says it.
    pub step: String,
    /// `done`, `refused`, `cancelled` or `gave_up` ([`OUTCOMES`]).
    pub outcome: String,
    /// How long it took, in milliseconds.
    pub ms: u64,
}

/// **Where pool `pool`'s link stands**: what `purlis pool status --json` prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// The pool's own name: never its host.
    pub pool: String,
    /// Where its link stands.
    pub state: State,
    /// Why the last try failed, as its step line's `cause` says it.
    pub cause: Option<String>,
    /// The tries since the link was last up that failed.
    pub attempt: u32,
    /// How long until the next try, where one is due.
    pub next_try_in_ms: Option<u64>,
    /// The last link's steps, each inside step before the one it is in, `link_dial` last.
    pub last_link: Vec<StepTime>,
    /// The round trip the link's last answered ping measured.
    pub rtt_ms: Option<u64>,
    /// What the window's last check of the pool's machine found: a finding's cause word
    /// ([`crate::poolsetup::connecting::CAUSES`]) or `passed`, where one ran since the window
    /// started. A window before it says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_found: Option<String>,
}

/// **The refusal of a status ask of a name no pool could have**, the same from the window and the
/// command.
pub const NOT_A_POOL_NAME: &str = "that is not a pool's name";

fn ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl Standing {
    /// **Pool `pool`'s standing, as its kept link's `status` says it now**, or not linked
    /// where nothing in the window keeps one. `None` for a name no pool could have.
    #[must_use]
    pub fn of(pool: &str, status: Option<&Status>) -> Option<Standing> {
        crate::runners::usable_pool_name(pool).ok()?;
        let Some(status) = status else {
            return Some(Standing {
                pool: pool.to_owned(),
                state: State::NotLinked,
                cause: None,
                attempt: 0,
                next_try_in_ms: None,
                last_link: Vec::new(),
                rtt_ms: None,
                last_found: None,
            });
        };
        let state = if status.up {
            State::Linked
        } else {
            match status.cause {
                None => State::Connecting,
                Some(Cause::Refused) => State::Refused,
                Some(Cause::HostKeyChanged) => State::HostKeyChanged,
                Some(Cause::KeyChanged) => State::KeyChanged,
                Some(Cause::Gone) => State::RunnerGone,
                Some(
                    Cause::Unreachable
                    | Cause::Handshake
                    | Cause::TimedOut
                    | Cause::Ended
                    | Cause::Stalled,
                ) => State::Unreachable,
            }
        };
        Some(Standing {
            pool: pool.to_owned(),
            state,
            cause: status.cause.map(|cause| cause.as_str().to_owned()),
            attempt: status.attempt,
            next_try_in_ms: status.next_try_in().map(ms),
            last_link: status
                .last_dial
                .iter()
                .map(|took| StepTime {
                    step: took.step.to_owned(),
                    outcome: took.outcome.to_owned(),
                    ms: took.ms,
                })
                .collect(),
            rtt_ms: status.rtt.map(ms),
            last_found: None,
        })
    }

    /// **This standing with every word outside its fixed sets dropped**: a cause that is no
    /// cause, a step that is no step of the contract or an outcome that is none. `None` where
    /// its pool's name is not one a pool could have. What a peer sent is shown only through this.
    #[must_use]
    pub fn checked(self) -> Option<Standing> {
        crate::runners::usable_pool_name(&self.pool).ok()?;
        let cause = self
            .cause
            .filter(|cause| Cause::ALL.iter().any(|known| known.as_str() == cause));
        let last_link = self
            .last_link
            .into_iter()
            .filter(|took| {
                Name::ALL.iter().any(|name| name.as_str() == took.step)
                    && OUTCOMES.contains(&took.outcome.as_str())
            })
            .collect();
        let last_found = self
            .last_found
            .filter(|word| crate::poolsetup::doctoring::found_word(word).is_some());
        Some(Standing {
            cause,
            last_link,
            last_found,
            ..self
        })
    }

    /// **What `purlis pool status` prints**, a line each.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("Pool {}: {}.", self.pool, self.state.said())];
        if let Some(cause) = &self.cause {
            lines.push(format!("Cause: {cause}"));
        }
        if self.attempt > 0 {
            let next = match self.next_try_in_ms {
                Some(ms) => format!(", the next in {}", seconds(ms)),
                None => ", and no next try on its own".to_owned(),
            };
            lines.push(format!("Attempt: {}{next}", self.attempt));
        } else if let Some(ms) = self.next_try_in_ms {
            lines.push(format!("Next try in {}", seconds(ms)));
        }
        if !self.last_link.is_empty() {
            let steps: Vec<String> = self
                .last_link
                .iter()
                .map(|took| match took.outcome.as_str() {
                    "done" => format!("{} {} ms", took.step, took.ms),
                    outcome => format!("{} {outcome} after {} ms", took.step, took.ms),
                })
                .collect();
            lines.push(format!("Last link: {}", steps.join(", ")));
        }
        if let Some(rtt) = self.rtt_ms {
            lines.push(format!("Round trip: {rtt} ms"));
        }
        match self.last_found.as_deref() {
            Some(crate::poolsetup::doctoring::PASSED) => {
                lines.push("Last check: passed".to_owned())
            }
            Some(found) => lines.push(format!("Last check found: {found}")),
            None => {}
        }
        lines
    }
}

/// `ms` as a person reads a wait: whole seconds, or under a second.
fn seconds(ms: u64) -> String {
    match ms {
        0..1000 => "under a second".to_owned(),
        _ => format!("{} s", ms.div_ceil(1000)),
    }
}

#[cfg(test)]
mod tests;
