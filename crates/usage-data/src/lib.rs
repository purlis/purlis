// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Usage data: the one crate that decides what is kept and what leaves** (#10706, spec #10702;
//! ADR 0083 as amended 2026-12-27).
//!
//! It holds the person's answer, this device's random ID, the closed list of facts ([`fact`]),
//! what waits, when a send is due, and the exact bytes. Both apps use it: a computer through
//! `purlis_core::usagedata`, and the iPhone through its bridge, each for itself.
//!
//! **It reaches nothing.** It has no network client and starts no thread. It is handed a folder
//! for its files, the time of each call, a source of randomness, the build's [`Recipient`], and,
//! at a send, a [`Carrier`]. It names no service: who receives this is the recipient's to say.
//!
//! # The rules it holds
//!
//! - **Without a yes nothing is kept and nothing leaves.** No answer, an answer that cannot be
//!   read, a no, `DO_NOT_TRACK`, a yes to other [`Terms`] and a build with no recipient are all
//!   the same to [`UsageData::record`] and [`UsageData::send_due`]: [`Sends`] says which.
//! - **Once per device means once.** What was recorded, or had happened at the yes, is noted and
//!   never told again: not after a no and another yes, and not under a new ID.
//! - **The ID is random, made on the yes, and replaced after 13 months.** The one replaced is kept
//!   for as long as what was sent under it can exist, so the person can ask for that to be
//!   deleted; it is never sent. **No send holds two IDs, and no event is sent under one and then
//!   another**: what waits when an ID is replaced is dropped, or the two could be joined up.
//! - **One send a UTC day at most, after a random delay**, holding the day and never the time. A
//!   send that came due while purlis was closed or asleep waits a random time again, so that it
//!   does not say when purlis was opened.
//! - **A send is noted and listed before it leaves**, as one that had no answer, so that a crash in
//!   the middle of it leaves no send unlisted and makes no second one that day.
//! - **What has waited 7 days is dropped.** An answer that refuses is the end of what was sent; no
//!   answer is tried again on another day, with the same event IDs.
//! - **A no deletes every ID and everything waiting.** The sent list stays: it is the person's own
//!   record of what left.

pub mod fact;
mod kept;
pub mod recipient;
#[cfg(feature = "test-support")]
pub mod recording;

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use uuid::Uuid;

pub use fact::{About, Channel, Device, Event, Fact, Milestone, Os, Version};
pub use kept::{Agreed, Answer, FILE, LOCK_FILE, Outcome, SENT_FILE, Sent};
pub use recipient::{Carried, Carrier, Recipient, Request, Terms};

use kept::{DeviceId, Kept, Previous};

/// How long an ID is used.
const ID_MONTHS: i32 = 13;

/// How long what was sent can still exist at the service: how long a replaced ID, and each entry
/// of the sent list, is kept.
const SENT_EXISTS_MONTHS: i32 = 14;

/// How many days an event waits. One this old is dropped unsent.
const DAYS_WAITING: i32 = 7;

/// A send leaves up to this long after it could, at random.
const DELAY_AT_MOST: SignedDuration = SignedDuration::from_hours(24);

/// How often [`UsageData::send_due`] is to be called.
pub const LOOK_EVERY: Duration = Duration::from_secs(10 * 60);

/// Where the last call was longer ago than this, purlis was asleep since.
const ASLEEP: SignedDuration = SignedDuration::from_mins(20);

/// A send that came due while purlis was closed or asleep leaves up to this long after, at random.
const DELAY_ONCE_BACK: SignedDuration = SignedDuration::from_hours(1);

/// 128 random bits from the device's own source.
pub type Random = Box<dyn Fn() -> io::Result<u128> + Send + Sync>;

/// What makes a build able to send: who receives it, and what its events say of the build.
#[derive(Clone)]
pub struct Build {
    pub recipient: Arc<dyn Recipient>,
    pub about: About,
}

/// What this crate is handed of the app it runs in.
pub struct Host {
    /// None in a build with no recipient, which can take no yes and sends nothing.
    pub build: Option<Build>,
    /// Whether `DO_NOT_TRACK` is set. It wins over a yes.
    pub do_not_track: bool,
    pub random: Random,
}

/// **Usage data on this device.** Cheap to make; every call reads the files again, so several may
/// be used at once, in one process or more.
pub struct UsageData {
    dir: PathBuf,
    host: Host,
    /// When this one last recorded a fact or looked for a due send. None before it did: purlis has
    /// just opened.
    awake_at: Mutex<Option<Timestamp>>,
}

/// Whether facts are kept and sent, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sends {
    /// They are.
    Yes,
    /// This build has no recipient.
    NoRecipient,
    /// The person has not answered, or the answer cannot be read.
    NotAnswered,
    /// The person said no.
    SaidNo,
    /// The person said yes, and `DO_NOT_TRACK` is set.
    DoNotTrack,
    /// The person said yes to another company, recipient or notice, and has to be asked again.
    OtherTerms,
}

/// Everything a person can be shown of Usage data on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub sends: Sends,
    pub answer: Option<Answer>,
    /// This device's ID now.
    pub id: Option<Uuid>,
    /// The IDs it had before, for as long as what was sent under them can exist.
    pub previous_ids: Vec<Uuid>,
    /// Exactly what the next send would hold, if something waits.
    pub waiting: Option<String>,
    /// Every send, oldest first.
    pub sent: Vec<Sent>,
}

/// Why a yes was not kept.
#[derive(Debug)]
pub enum NotKept {
    /// This build has no recipient, so there is nothing to say yes to.
    NoRecipient,
    Disk(io::Error),
}

impl fmt::Display for NotKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotKept::NoRecipient => f.write_str("this build of purlis cannot send Usage data"),
            NotKept::Disk(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for NotKept {}

impl From<io::Error> for NotKept {
    fn from(why: io::Error) -> NotKept {
        NotKept::Disk(why)
    }
}

impl UsageData {
    /// Usage data as `dir`, a folder that is there and is the person's alone, holds it.
    pub fn at(dir: impl Into<PathBuf>, host: Host) -> UsageData {
        UsageData {
            dir: dir.into(),
            host,
            awake_at: Mutex::new(None),
        }
    }

    /// **The person said yes** to this build's terms. `passed` is every milestone that has already
    /// happened here: noted, and never sent.
    ///
    /// A yes that stands is left as it is. Any other yes is a new one, with an ID of its own.
    pub fn say_yes(&self, passed: &[Milestone], now: Timestamp) -> Result<(), NotKept> {
        let Some(build) = &self.host.build else {
            return Err(NotKept::NoRecipient);
        };
        let terms = Agreed::to(build.recipient.terms());
        self.change(|kept| {
            if kept
                .answer
                .as_ref()
                .is_some_and(|said| said.yes && said.terms.as_ref() == Some(&terms))
            {
                return Ok(());
            }
            retire(kept);
            kept.answer = Some(Answer {
                yes: true,
                day: day(now),
                terms: Some(terms),
            });
            kept.once.extend(
                passed
                    .iter()
                    .filter_map(|&milestone| Fact::milestone(milestone).once())
                    .map(str::to_owned),
            );
            self.tidy(kept, now)
        })?;
        Ok(())
    }

    /// **The person said no**, or turned it off: every ID and everything waiting is deleted.
    pub fn say_no(&self, now: Timestamp) -> io::Result<()> {
        self.change(|kept| {
            *kept = Kept {
                answer: Some(Answer {
                    yes: false,
                    day: day(now),
                    terms: self
                        .host
                        .build
                        .as_ref()
                        .map(|build| Agreed::to(build.recipient.terms())),
                }),
                once: std::mem::take(&mut kept.once),
                last_send: kept.last_send,
                ..Kept::default()
            };
            Ok(())
        })
    }

    /// **`fact` happened.** Answers whether it was kept to be sent: it is not without a yes that
    /// stands, nor a second time where it is told once.
    pub fn record(&self, fact: Fact, now: Timestamp) -> io::Result<bool> {
        self.was_awake(now);
        self.change_if_it_sends(
            |kept, build| {
                let Some(DeviceId { id, .. }) = kept.id else {
                    return Ok(false);
                };
                if let Some(once) = fact.once()
                    && !kept.once.insert(once.to_owned())
                {
                    return Ok(false);
                }
                kept.waiting.push(Event {
                    event_id: self.random_id()?,
                    fact,
                    day: day(now),
                    id,
                    format: fact::FORMAT,
                    about: build.about,
                });
                self.schedule(kept, now)?;
                Ok(true)
            },
            now,
        )
        .map(|said| said.unwrap_or(false))
    }

    /// **Sends what waits, if a send is due**, by `carrier`, and answers what came of it. To be
    /// called every [`LOOK_EVERY`], off any thread that something waits on: it blocks for as long
    /// as the carrier does, holding nothing. So a no given meanwhile is kept at once, and does not
    /// call back what is already leaving.
    pub fn send_due(&self, carrier: &dyn Carrier, now: Timestamp) -> io::Result<Option<Outcome>> {
        let was_awake = self.was_awake(now);
        self.forget_old(now)?;
        let due = self.change_if_it_sends(
            |kept, build| {
                if !self.is_due(kept, was_awake, now)? {
                    return Ok(None);
                }
                let request = build.recipient.request(&kept.waiting);
                let mut sent = self.sent(now);
                sent.push(Sent {
                    at: now,
                    to: build.recipient.terms().recipient.to_owned(),
                    bytes: request.body.clone(),
                    outcome: Outcome::NoAnswer,
                });
                kept::write_sent(&self.dir, sent)?;
                Ok(Some((request, kept.waiting.clone())))
            },
            now,
        )?;
        let Some((request, events)) = due.flatten() else {
            return Ok(None);
        };
        let outcome = match carrier.carry(&request) {
            Carried::Answered(200..=299) => Outcome::Taken,
            Carried::Answered(_) => Outcome::Refused,
            Carried::NoAnswer => Outcome::NoAnswer,
        };
        if outcome != Outcome::NoAnswer {
            // First what waits, so that a list that cannot be written makes no second send.
            self.change(|kept| {
                kept.waiting
                    .retain(|one| events.iter().all(|sent| sent.event_id != one.event_id));
                Ok(())
            })?;
            self.change(|_| {
                let mut sent = self.sent(now);
                if let Some(this) = sent
                    .iter_mut()
                    .rfind(|one| one.at == now && one.bytes == request.body)
                {
                    this.outcome = outcome;
                }
                kept::write_sent(&self.dir, sent)
            })?;
        }
        Ok(Some(outcome))
    }

    /// What there is to show the person now. Changes nothing.
    pub fn standing(&self, now: Timestamp) -> io::Result<Standing> {
        let mut kept = kept::read(&self.dir);
        let sends = self.sends(&kept);
        drop_old(&mut kept, day(now));
        Ok(Standing {
            sends,
            waiting: self
                .host
                .build
                .as_ref()
                .filter(|_| !kept.waiting.is_empty())
                .map(|build| build.recipient.request(&kept.waiting).body),
            answer: kept.answer,
            id: kept.id.map(|held| held.id),
            previous_ids: kept.previous.into_iter().map(|held| held.id).collect(),
            sent: self.sent(now),
        })
    }

    fn sends(&self, kept: &Kept) -> Sends {
        let Some(build) = &self.host.build else {
            return Sends::NoRecipient;
        };
        match &kept.answer {
            None => Sends::NotAnswered,
            Some(said) if !said.yes => Sends::SaidNo,
            Some(_) if self.host.do_not_track => Sends::DoNotTrack,
            Some(said) if said.terms != Some(Agreed::to(build.recipient.terms())) => {
                Sends::OtherTerms
            }
            Some(_) => Sends::Yes,
        }
    }

    /// Notes that purlis is awake `now`, and answers whether it has been since the last call.
    fn was_awake(&self, now: Timestamp) -> bool {
        self.awake_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(now)
            .is_some_and(|before| now.duration_since(before).abs() < ASLEEP)
    }

    /// Whether a send leaves now. If so it is noted before it does, so that a crash in the middle
    /// of one never makes a second that day.
    fn is_due(&self, kept: &mut Kept, was_awake: bool, now: Timestamp) -> io::Result<bool> {
        self.schedule(kept, now)?;
        let Some(due) = kept.send_at else {
            return Ok(false);
        };
        if now < due {
            return Ok(false);
        }
        if !was_awake {
            kept.send_at = Some(now + self.random_wait(DELAY_ONCE_BACK)?);
            return Ok(false);
        }
        let today = day(now);
        kept.last_send = Some(today);
        kept.send_at = None;
        if let Some(held) = &mut kept.id {
            held.sent = Some(today);
        }
        Ok(true)
    }

    /// Draws when the next send is due, if something waits and none is drawn: at random within a
    /// day of now, or of tomorrow's start where today has had its send.
    fn schedule(&self, kept: &mut Kept, now: Timestamp) -> io::Result<()> {
        if kept.waiting.is_empty() {
            kept.send_at = None;
            return Ok(());
        }
        let today = day(now);
        // Further off than any draw: made by a clock that was wrong. Or on a day that has had
        // its send since.
        let keep = kept.send_at.is_some_and(|due| {
            due.duration_since(now) < DELAY_AT_MOST * 2 && kept.last_send != Some(day(due))
        });
        if keep {
            return Ok(());
        }
        let from = if kept.last_send == Some(today) {
            start_of(today.tomorrow().map_err(io::Error::other)?)?
        } else {
            now
        };
        kept.send_at = Some(from + self.random_wait(DELAY_AT_MOST)?);
        Ok(())
    }

    /// The sent list, without each entry older than anything the service holds.
    fn sent(&self, now: Timestamp) -> Vec<Sent> {
        let mut all = kept::read_sent(&self.dir);
        all.retain(|one| day(now) < day(one.at).saturating_add(SENT_EXISTS_MONTHS.months()));
        all
    }

    /// Deletes from the files what is too old to be in them, whatever the answer is: a yes that
    /// is paused keeps nothing longer than one that stands. Touches no file where nothing is.
    fn forget_old(&self, now: Timestamp) -> io::Result<()> {
        let today = day(now);
        let was = kept::read(&self.dir);
        let mut left = was.clone();
        drop_old(&mut left, today);
        if left != was {
            self.change(|kept| {
                drop_old(kept, today);
                Ok(())
            })?;
        }
        if self.sent(now).len() < kept::read_sent(&self.dir).len() {
            self.change(|_| kept::write_sent(&self.dir, self.sent(now)))?;
        }
        Ok(())
    }

    /// Drops what has waited too long, and replaces an ID that is missing or 13 months old, where
    /// facts are kept.
    fn tidy(&self, kept: &mut Kept, now: Timestamp) -> io::Result<()> {
        let today = day(now);
        drop_old(kept, today);
        if self.sends(kept) != Sends::Yes {
            return Ok(());
        }
        if let Some(held) = &mut kept.id {
            // Made by a clock that was ahead: its months run from today.
            held.made = held.made.min(today);
            if today >= held.made.saturating_add(ID_MONTHS.months()) {
                retire(kept);
            }
        }
        if kept.id.is_none() {
            kept.id = Some(DeviceId {
                id: self.random_id()?,
                made: today,
                sent: None,
            });
        }
        Ok(())
    }

    /// [`UsageData::change`] where facts are kept and sent, after [`UsageData::tidy`]; none, with
    /// no file touched, where they are not.
    fn change_if_it_sends<R>(
        &self,
        change: impl FnOnce(&mut Kept, &Build) -> io::Result<R>,
        now: Timestamp,
    ) -> io::Result<Option<R>> {
        let Some(build) = &self.host.build else {
            return Ok(None);
        };
        // Asked first with nothing held: a device without a yes gets no file, not even the lock.
        if self.sends(&kept::read(&self.dir)) != Sends::Yes {
            return Ok(None);
        }
        self.change(|kept| {
            // And again under the lock: a no may have been given since.
            if self.sends(kept) != Sends::Yes {
                return Ok(None);
            }
            self.tidy(kept, now)?;
            change(kept, build).map(Some)
        })
    }

    /// One read-modify-write of what is kept. Nothing is written where `change` fails or changes
    /// nothing.
    fn change<R>(&self, change: impl FnOnce(&mut Kept) -> io::Result<R>) -> io::Result<R> {
        let _held = kept::lock(&self.dir)?;
        let was = kept::read(&self.dir);
        let mut kept = was.clone();
        let said = change(&mut kept)?;
        if kept != was {
            kept::write(&self.dir, &kept)?;
        }
        Ok(said)
    }

    fn random_id(&self) -> io::Result<Uuid> {
        let bits = (self.host.random)()?;
        Ok(uuid::Builder::from_random_bytes(bits.to_be_bytes()).into_uuid())
    }

    /// A random time shorter than `most`, to the second.
    fn random_wait(&self, most: SignedDuration) -> io::Result<SignedDuration> {
        let bits = (self.host.random)()?;
        let secs = bits % u128::from(most.as_secs().unsigned_abs());
        Ok(SignedDuration::from_secs(
            i64::try_from(secs).map_err(io::Error::other)?,
        ))
    }
}

/// Lets go of the ID in use, and of what waits under it. It is kept as a previous one where
/// something was sent under it, for as long as that can exist.
fn retire(kept: &mut Kept) {
    if let Some(DeviceId {
        id,
        sent: Some(sent),
        ..
    }) = kept.id.take()
    {
        kept.previous.push(Previous {
            id,
            until: sent.saturating_add(SENT_EXISTS_MONTHS.months()),
        });
    }
    kept.waiting.clear();
    kept.send_at = None;
}

/// Drops each event that has waited its days, or that a wrong clock put on a day to come, and each
/// previous ID nothing can be left of.
fn drop_old(kept: &mut Kept, today: Date) {
    let oldest = today.saturating_sub(DAYS_WAITING.days());
    kept.waiting
        .retain(|one| oldest < one.day && one.day <= today);
    kept.previous.retain(|held| today < held.until);
}

/// The UTC day of `now`.
fn day(now: Timestamp) -> Date {
    now.to_zoned(TimeZone::UTC).date()
}

fn start_of(day: Date) -> io::Result<Timestamp> {
    day.to_zoned(TimeZone::UTC)
        .map(|start| start.timestamp())
        .map_err(io::Error::other)
}
