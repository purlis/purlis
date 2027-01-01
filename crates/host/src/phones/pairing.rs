// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Pairing a phone** (#9760, ADR 0136 §4): one live code at a time, kept in memory only, and at
//! most one phone waiting for the person to type its number.
//!
//! **The code is spent by the first handshake that completes with it**, and by nothing else: a
//! dialer that does not hold it fails at its first message, and only adds to [`tried`]. A spent
//! code lets nobody else in, whatever becomes of the pairing it began.
//!
//! **The number is asked of the person, never shown to them**: the window is told that a phone
//! waits and the name it gave, and the one number typed there is compared with the one this
//! home made of the handshake. A wrong one ends the pairing. Only a right one writes a record.
//!
//! [`tried`]: purlis_session_protocol::phones::PairingNow::tried

pub(crate) mod arriving;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_session_protocol::hostlink::phone::{PairingCode, same_number};
use purlis_session_protocol::phones::{PairingEnded, PairingNow};
use tokio::sync::watch;
use tokio::time::Instant;

use super::websocket::NotUpgraded;
use super::{HeldKey, PhoneRecord, Phones};
use crate::recording::NotPaired;

/// How long a code lives unspent, and how long a phone then waits for its number.
pub(crate) const LIVES_FOR: Duration = Duration::from_secs(120);

/// What a phone that waits hears of its pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Heard {
    Nothing,
    /// Its record is written: it is paired, as this device.
    Paired(String),
    NotPaired(&'static str),
}

const CANCELLED: &str = "Pairing was cancelled on the computer";
const WRONG_NUMBER: &str =
    "The number typed on the computer was not this phone's. Start again with a new code";
const TOO_LATE: &str = "Nobody confirmed this phone on the computer in time";

enum Stage {
    /// No code was made since the host started, or the person has seen how the last one ended.
    None,
    /// A code no handshake has completed with.
    Live {
        code: PairingCode,
        until: Instant,
    },
    /// A phone completed the handshake.
    Spent(Box<Waiting>),
    Ended(PairingEnded),
}

/// A phone that introduced itself: the record it would have, and the device id of the phone it
/// proved it was.
pub(crate) struct Introduced {
    pub(crate) record: PhoneRecord,
    pub(crate) replaces: Option<String>,
}

impl From<PhoneRecord> for Introduced {
    fn from(record: PhoneRecord) -> Self {
        Self {
            record,
            replaces: None,
        }
    }
}

/// A phone just paired: its device id, and that of the phone whose place it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Paired {
    pub(crate) device: String,
    pub(crate) replaced: Option<String>,
}

struct Waiting {
    /// Tells this pairing from the one before it.
    number: u64,
    until: Instant,
    /// The phone, once it has introduced itself, and the number it shows.
    phone: Option<(Introduced, String)>,
    tells: watch::Sender<Heard>,
}

struct State {
    stage: Stage,
    /// How many times a dialer failed while this code was live.
    tried: u32,
    pairings: u64,
    /// How pairings ended that paired no phone, until the event log has each.
    unrecorded: Vec<(NotPaired, u32)>,
}

/// This host's one pairing.
pub(crate) struct Pairing {
    state: Mutex<State>,
}

impl Default for Pairing {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                stage: Stage::None,
                tried: 0,
                pairings: 0,
                unrecorded: Vec::new(),
            }),
        }
    }
}

/// A code's handshake that completed: what its phone waits by.
pub(crate) struct Spent {
    pub(crate) number: u64,
    pub(crate) until: Instant,
    pub(crate) heard: watch::Receiver<Heard>,
}

impl State {
    /// Ends what has run out by now.
    fn at(&mut self, now: Instant) -> &mut Self {
        match &self.stage {
            Stage::Live { until, .. } if *until <= now => {
                self.ended(PairingEnded::CodeExpired);
            }
            Stage::Spent(waiting) if waiting.until <= now => {
                self.ends(PairingEnded::NotConfirmed, TOO_LATE);
            }
            _ => {}
        }
        self
    }

    /// Ends the code or the pairing as `ended`, telling the phone that waits `why`.
    fn ends(&mut self, ended: PairingEnded, why: &'static str) {
        if let Stage::Spent(waiting) = &self.stage {
            waiting.tells.send_replace(Heard::NotPaired(why));
        }
        self.ended(ended);
    }

    fn ended(&mut self, ended: PairingEnded) {
        let why = match &ended {
            PairingEnded::CodeExpired => Some(NotPaired::CodeExpired),
            PairingEnded::NotConfirmed => Some(NotPaired::NotConfirmed),
            PairingEnded::WrongNumber => Some(NotPaired::WrongNumber),
            PairingEnded::PhoneLeft => Some(NotPaired::PhoneLeft),
            PairingEnded::Refused => Some(NotPaired::Refused),
            PairingEnded::Paired { .. } | PairingEnded::Cancelled | PairingEnded::Other => None,
        };
        self.unrecorded.extend(why.map(|why| (why, self.tried)));
        self.stage = Stage::Ended(ended);
    }
}

impl Pairing {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **A new code**, which ends the one before it and the pairing that waits.
    pub(crate) fn begins(&self) -> Result<PairingCode, String> {
        let code = PairingCode::generate()?;
        let mut state = self.state();
        // One that ran out by now ended as that.
        if matches!(
            state.at(Instant::now()).stage,
            Stage::Live { .. } | Stage::Spent(_)
        ) {
            state.ends(PairingEnded::Cancelled, CANCELLED);
        }
        state.stage = Stage::Live {
            code: code.clone(),
            until: Instant::now() + LIVES_FOR,
        };
        state.tried = 0;
        Ok(code)
    }

    /// The code a pairing connection is answered with, or why it is refused at its upgrade.
    pub(crate) fn may_dial(&self) -> Result<PairingCode, NotUpgraded> {
        match &self.state().at(Instant::now()).stage {
            Stage::Live { code, .. } => Ok(code.clone()),
            Stage::None => Err(NotUpgraded::NoCode),
            Stage::Ended(PairingEnded::CodeExpired) => Err(NotUpgraded::CodeExpired),
            Stage::Spent(_)
            | Stage::Ended(
                PairingEnded::Paired { .. }
                | PairingEnded::NotConfirmed
                | PairingEnded::WrongNumber
                | PairingEnded::PhoneLeft
                | PairingEnded::Refused,
            ) => Err(NotUpgraded::CodeUsed),
            Stage::Ended(PairingEnded::Cancelled | PairingEnded::Other) => {
                Err(NotUpgraded::CodeExpired)
            }
        }
    }

    /// Whether a phone could come in to pair, or waits to be: what the route listens for.
    pub(crate) fn is_on(&self) -> bool {
        matches!(
            self.state().at(Instant::now()).stage,
            Stage::Live { .. } | Stage::Spent(_)
        )
    }

    /// A pairing handshake failed, as its dialer did not know the code. One that went away, or
    /// was too slow, is none of these.
    pub(crate) fn failed(&self) {
        let mut state = self.state();
        if state.tried == 0 {
            state.unrecorded.push((NotPaired::CodeNotKnown, 1));
        }
        state.tried = state.tried.saturating_add(1);
    }

    /// How pairings ended that paired no phone and the event log has not been told of, with how
    /// many connections did not know the code: each once.
    pub(crate) fn unrecorded(&self) -> Vec<(NotPaired, u32)> {
        std::mem::take(&mut self.state().at(Instant::now()).unrecorded)
    }

    /// **Spends `code`**, as a handshake with it completed: once, and only while it is live.
    pub(crate) fn spends(&self, code: &PairingCode) -> Option<Spent> {
        let mut state = self.state();
        match &state.at(Instant::now()).stage {
            Stage::Live { code: live, .. } if live == code => {}
            _ => return None,
        }
        state.pairings += 1;
        let (tells, heard) = watch::channel(Heard::Nothing);
        let (number, until) = (state.pairings, Instant::now() + LIVES_FOR);
        state.stage = Stage::Spent(Box::new(Waiting {
            number,
            until,
            phone: None,
            tells,
        }));
        Some(Spent {
            number,
            until,
            heard,
        })
    }

    /// The phone of the pairing `number` introduced itself as `phone`, and shows `shown`.
    /// Whether that pairing still waits.
    pub(crate) fn introduced(
        &self,
        number: u64,
        phone: impl Into<Introduced>,
        shown: String,
    ) -> bool {
        match &mut self.state().at(Instant::now()).stage {
            Stage::Spent(waiting) if waiting.number == number => {
                waiting.phone = Some((phone.into(), shown));
                true
            }
            _ => false,
        }
    }

    /// The phone of the pairing `number` went away, or was refused, before it was paired.
    pub(crate) fn left(&self, number: u64, ended: PairingEnded) {
        let mut state = self.state();
        if matches!(&state.stage, Stage::Spent(waiting) if waiting.number == number) {
            state.ended(ended);
        }
    }

    /// The person cancelled.
    pub(crate) fn cancelled(&self) {
        let mut state = self.state();
        if matches!(state.stage, Stage::Live { .. } | Stage::Spent(_)) {
            state.ends(PairingEnded::Cancelled, CANCELLED);
        }
    }

    /// **The person typed `typed`**: where it is the number of the phone that waits, its record is
    /// written, and then it is told that it is paired. What it comes to is the phone's device id,
    /// or why it is not paired. Any wrong number ends the pairing.
    pub(crate) fn confirmed(&self, typed: &str, phones: &Arc<Phones>) -> Result<Paired, String> {
        let mut state = self.state();
        let Stage::Spent(waiting) = &state.at(Instant::now()).stage else {
            return Err("no phone is waiting to be paired".into());
        };
        let Some((Introduced { record, replaces }, shown)) = &waiting.phone else {
            return Err("the phone has not asked to be paired yet".into());
        };
        if !same_number(typed, shown) {
            state.ends(PairingEnded::WrongNumber, WRONG_NUMBER);
            return Err(
                "that is not the number on the phone, so it was not paired. Make a new code and \
                 try again"
                    .into(),
            );
        }
        let device = record.device.clone();
        let replaced = match phones.pairs(record.clone(), replaces.as_deref()) {
            Ok(replaced) => replaced,
            Err(why) => {
                state.ends(
                    PairingEnded::Refused,
                    "The computer could not keep this phone. Look there for why",
                );
                return Err(why);
            }
        };
        waiting.tells.send_replace(Heard::Paired(device.clone()));
        state.stage = Stage::Ended(PairingEnded::Paired {
            device: device.clone(),
        });
        Ok(Paired { device, replaced })
    }

    /// The pairing as the window is shown it: never its code, nor the number.
    pub(crate) fn now(&self) -> Option<PairingNow> {
        let mut state = self.state();
        let now = Instant::now();
        let mut reads_only = false;
        let (left, waiting, ended) = match &state.at(now).stage {
            Stage::None => return None,
            Stage::Live { until, .. } => (Some(*until - now), None, None),
            Stage::Spent(waiting) => (
                Some(waiting.until - now),
                waiting.phone.as_ref().map(|(phone, _)| {
                    reads_only = phone.record.approves == HeldKey::Nothing {};
                    phone.record.name.clone()
                }),
                None,
            ),
            Stage::Ended(ended) => (None, None, Some(ended.clone())),
        };
        let used = matches!(state.stage, Stage::Spent(_));
        Some(PairingNow {
            seconds_left: left.map(|left| left.as_secs()),
            reads_only,
            used,
            waiting,
            tried: state.tried,
            ended,
        })
    }
}

#[cfg(test)]
mod tests;
