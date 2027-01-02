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
//! at a send, a [`Carrier`]. Who receives this is the recipient's to say: one file holds the real
//! one, and nothing else here names the service.
//!
//! # The rules it holds
//!
//! - **Without a yes nothing is kept and nothing leaves.** No answer, an answer that cannot be
//!   read, a no, `DO_NOT_TRACK`, a yes to other [`Terms`] and a build with no recipient are all
//!   the same to [`UsageData::record`] and [`UsageData::send_due`]: [`Sends`] says which.
//! - **Once per device means once.** What was recorded, or may have happened before it was, is noted
//!   and never told again: not after a no and another yes, and not under a new ID.
//! - **What may have happened unrecorded is judged at the yes, and again only after a time purlis was
//!   not recording** ([`UsageData::keep_watch`], #10957). Any other milestone is told whenever it
//!   first happens, on any later day. One that is not watched is noted as passed as it happens.
//! - **A blocked setup step is told only while the person sets up**: until this device's first chat
//!   is answered, or is noted as passed. So someone who has used purlis for months does not look
//!   like someone who is stuck in setting it up (#10710).
//! - **A day the person used purlis leaves as one summary**, once it is over ([`counted`]): in
//!   ranges, and never twice, whatever restarts come between (#10711). Only days that a clock made
//!   up, ahead by days and then put right, may come again as themselves.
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
//! - **A no deletes everything of Usage data**: every ID, what waits and the sent list (ruled
//!   2026-12-28, #10806). Only what stops a repeat stays: the no, what was told or passed, the day
//!   of the last send, and the last day counted (#10711). The deleted IDs are handed back once, and kept nowhere.
//! - **A clock that is wrong for a while loses nothing that was sent.** The sent list and the
//!   previous IDs are deleted by age only once they have been too old for a day. A clock that is
//!   behind the day the ID was made records and sends nothing.
//! - **What a newer build wrote is kept**, and is sent by none that would lose some of it.

mod counted;
pub mod fact;
mod kept;
pub mod posthog;
pub mod recipient;
#[cfg(feature = "test-support")]
pub mod recording;

use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ToSpan};
use serde_json::Map;
use uuid::Uuid;

pub use fact::{
    About, Agent, AgentReason, Blocked, Channel, CreateProjectReason, DailySummary, Device, Event,
    Fact, Feature, GetProjectReason, GitReason, Happened, LocalProjectReason, Milestone, Os, Range,
    Screen, SignInReason, StartChatReason, Stuck, Thing, Used, Version,
};
/// The time every call here is told, so that a caller needs no clock crate of its own.
pub use jiff::Timestamp;
pub use kept::{Agreed, Answer, FILE, LOCK_FILE, Outcome, SENT_FILE, Sent, WATCH_FILE};
pub use recipient::{Carried, Carrier, Recipient, Request, Terms};

use counted::Counts;
use kept::{DeviceId, Entry, Kept, Previous, SentList, Watch};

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

/// Where the last look was this long ago or longer, purlis was asleep since: just over
/// [`LOOK_EVERY`], so that hardly any nap in which a look was missed passes for being awake.
const ASLEEP: SignedDuration = SignedDuration::from_mins(12);

/// A send that came due while purlis was closed or asleep leaves up to this long after, at random.
/// A phone's does not wait: see [`UsageData::wait_again_if_back`].
const DELAY_ONCE_BACK: SignedDuration = SignedDuration::from_hours(1);

/// How long something has to have been too old before it is deleted: a clock that is wrong is put
/// right by then, or purlis is told the right time once in between. Two clocks that are wrong, a day
/// or more apart with no right one between them, are not told from time that passed.
const OLD_FOR: SignedDuration = SignedDuration::from_hours(24);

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
    /// When purlis was last known to be awake: by a look for a due send, or by the fact that ended
    /// a sleep. None before either: purlis has just opened.
    awake_at: Mutex<Option<Timestamp>>,
}

/// **What any purlis leaves on this device as it is used**, a build that knows nothing of Usage data
/// too: the caller finds them, and they are numbers here. One that was neither seen while recording
/// nor made by this process is another purlis's, which did not record (#10957).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    /// Every one that is there, or was when this process looked before.
    pub there: BTreeSet<u64>,
    /// Those this process made.
    pub ours: BTreeSet<u64>,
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

/// What a no deleted ([`UsageData::say_no`]).
#[derive(Debug, Default)]
pub struct Deleted {
    /// Every ID, oldest first. They are kept nowhere, so it is the one time they are told.
    pub ids: Vec<Uuid>,
    /// Why the list of what was sent is still on the disk, where it would not go. It is shown no
    /// more. The next look for a due send deletes it, in a build that looks, or the next answer.
    pub sent_list_left: Option<io::Error>,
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

/// **The bytes `build` would send**, made as a real send's are: a device of its own, in a folder
/// that goes again at once, says yes, has `day_before` as a day that is over, and then records
/// `today`. Its IDs are drawn for this and for nothing else, and nothing carries it.
pub fn sample(
    build: &Build,
    random: Random,
    day_before: &[Fact],
    today: &[Fact],
    now: Timestamp,
) -> io::Result<String> {
    let folder = tempfile::tempdir()?;
    let host = Host {
        build: Some(build.clone()),
        do_not_track: false,
        random,
    };
    let device = UsageData::at(folder.path(), host);
    let yesterday = now - SignedDuration::from_hours(24);
    device.say_yes(&[], yesterday).map_err(io::Error::other)?;
    for fact in day_before {
        device.record(*fact, yesterday)?;
    }
    device.record(Fact::PersonActed, now)?;
    for fact in today {
        device.record(*fact, now)?;
    }
    device
        .standing(now)?
        .waiting
        .ok_or_else(|| io::Error::other("nothing was recorded"))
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
        self.say_yes_after(passed, &BTreeSet::new(), now)
    }

    /// [`UsageData::say_yes`] on a device that keeps [`Marks`]: `there` are the ones found before
    /// `passed` was judged, so that a later one is known to be later.
    pub fn say_yes_after(
        &self,
        passed: &[Milestone],
        there: &BTreeSet<u64>,
        now: Timestamp,
    ) -> Result<(), NotKept> {
        let Some(build) = &self.host.build else {
            return Err(NotKept::NoRecipient);
        };
        let asked = |kept: &mut Kept| {
            if kept
                .answer
                .as_ref()
                .is_some_and(|said| said.yes && said.agreed_to(build.recipient.terms()))
            {
                return Ok(false);
            }
            // One from before this yes is not to outlive a crash between the two writes.
            kept::delete_watch(&self.dir)?;
            if matches!(kept.answer, Some(Answer { yes: false, .. })) {
                // What the no could not delete is not to come back with this yes.
                kept::delete_sent(&self.dir)?;
            }
            retire(kept);
            kept.answer = Some(Answer {
                yes: true,
                day: day(now),
                terms: Some(Agreed::to(build.recipient.terms())),
                other: Map::new(),
            });
            note(kept, passed);
            self.tidy(kept, now)?;
            Ok(true)
        };
        self.change_then(asked, |kept, new| {
            if *new && self.sends(kept) == Sends::Yes {
                // Nothing is watched where it fails: the one before was deleted above.
                let _ = self.watch(&Milestone::ALL, there.clone());
            }
        })?;
        Ok(())
    }

    /// **The person said no**, or turned it off: everything of Usage data is deleted but what stops
    /// a repeat. Answers every ID that was deleted, for the person to have what was sent under them
    /// deleted too, and whether the sent list would not go. An error is a no that was not kept:
    /// nothing was deleted, and the IDs are where they were.
    pub fn say_no(&self, now: Timestamp) -> io::Result<Deleted> {
        let _held = kept::lock(&self.dir)?;
        let was = kept::read(&self.dir)?;
        // The no first: whatever fails after it, nothing more is kept or sent.
        kept::write(
            &self.dir,
            &Kept {
                answer: Some(Answer {
                    yes: false,
                    day: day(now),
                    terms: self
                        .host
                        .build
                        .as_ref()
                        .map(|build| Agreed::to(build.recipient.terms())),
                    other: Map::new(),
                }),
                once: was.once,
                last_send: was.last_send,
                counted: was.counted,
                ..Kept::default()
            },
        )?;
        // One that will not go stops the next yes, which deletes it first.
        let _ = kept::delete_watch(&self.dir);
        let sent_list_left = kept::delete_sent(&self.dir).err();
        let previous = was.previous.into_iter().map(|held| held.id);
        Ok(Deleted {
            ids: previous.chain(was.id.map(|held| held.id)).collect(),
            sent_list_left,
        })
    }

    /// **Notes `passed` as already happened**, where facts are kept, gap or none: for what leaves
    /// evidence that stays. What already waits is still sent.
    pub fn note_passed(&self, passed: &[Milestone], now: Timestamp) -> io::Result<()> {
        let noting = |kept: &mut Kept, _: &Build| {
            note(kept, passed);
            Ok(())
        };
        self.change_if_it_sends(noting, now).map(|_| ())
    }

    /// **Judges what may have happened unrecorded, and only that** (#10957). To be called as purlis
    /// starts and at every look, before facts are recorded.
    ///
    /// Where every milestone is watched, and each of `marks` was seen or is this process's own, there
    /// was no gap: nothing is judged. Else `passed` is asked which may have happened. Those not
    /// watched are noted by it, and are watched from now on where they had not. What already waits is
    /// still sent.
    ///
    /// `marks` are none where they could not be read, which is a gap. Where facts are not kept, there
    /// is one from now on.
    pub fn keep_watch(
        &self,
        marks: Option<&Marks>,
        passed: impl FnOnce() -> Vec<Milestone>,
        now: Timestamp,
    ) -> io::Result<()> {
        let kept = kept::read(&self.dir);
        if !kept
            .as_ref()
            .is_ok_and(|kept| self.sends(kept) == Sends::Yes)
        {
            if kept::may_watch(&self.dir) {
                let _held = kept::lock(&self.dir);
                // Asked again: a yes given meanwhile watches from its own moment on.
                if !kept::read(&self.dir).is_ok_and(|kept| self.sends(&kept) == Sends::Yes) {
                    kept::delete_watch(&self.dir)?;
                }
            }
            return kept.map(|_| ());
        }
        let unwatched = |watch: &Watch| -> Vec<Milestone> {
            let no_gap = marks.is_some_and(|marks| {
                marks
                    .there
                    .iter()
                    .all(|mark| watch.seen.contains(mark) || marks.ours.contains(mark))
            });
            let mut all = Milestone::ALL.to_vec();
            all.retain(|one| !(no_gap && watch.milestones.contains(one.word())));
            all
        };
        let there = marks.map(|marks| marks.there.clone()).unwrap_or_default();
        let mut judged = Vec::new();
        self.under_a_yes(|| {
            judged = unwatched(&kept::read_watch(&self.dir).unwrap_or_default());
            let mut watched = Milestone::ALL.to_vec();
            watched.retain(|one| !judged.contains(one));
            // Written though it may watch nothing yet: it is gone below if anything ends it meanwhile.
            self.watch(&watched, there)
        })?;
        if judged.is_empty() {
            return Ok(());
        }
        // With nothing held: a project that is slow to answer holds up no one.
        let mut passed = passed();
        passed.retain(|one| judged.contains(one));
        self.note_passed(&passed, now)?;
        self.under_a_yes(|| {
            // One that is gone was ended after this was judged: the next look judges again.
            let Some(mut watch) = kept::read_watch(&self.dir) else {
                return Ok(());
            };
            let judged = judged.iter().map(|one| one.word().to_owned());
            watch.milestones.extend(judged);
            self.write_watch(&watch)
        })
    }

    /// **purlis runs and does not record**: what happens from now on is judged before any milestone
    /// is told ([`UsageData::keep_watch`]).
    pub fn stop_watching(&self) -> io::Result<()> {
        if !kept::may_watch(&self.dir) {
            return Ok(());
        }
        // Held so that a purlis that is judging now does not watch again by what it found before. It
        // goes also where the lock cannot be had.
        let _held = kept::lock(&self.dir);
        kept::delete_watch(&self.dir)
    }

    /// Watches `milestones`. Where that cannot be kept nothing is watched, which is only cautious. It
    /// fails where what was watched before can be neither replaced nor ended.
    fn watch(&self, milestones: &[Milestone], seen: BTreeSet<u64>) -> io::Result<()> {
        self.write_watch(&Watch {
            milestones: milestones.iter().map(|one| one.word().into()).collect(),
            seen,
        })
    }

    fn write_watch(&self, watch: &Watch) -> io::Result<()> {
        if kept::read_watch(&self.dir).as_ref() == Some(watch) {
            return Ok(());
        }
        kept::write_watch(&self.dir, watch).or_else(|_| kept::delete_watch(&self.dir))
    }

    /// Runs `act` with the lock held, where a yes still stands.
    fn under_a_yes(&self, act: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let _held = kept::lock(&self.dir)?;
        if self.sends(&kept::read(&self.dir)?) == Sends::Yes {
            act()?;
        }
        Ok(())
    }

    /// **`fact` happened.** Answers whether it was kept to be sent: it is not without a yes that
    /// stands, nor a second time where it is told once, nor where it is of setting up and that is
    /// over, nor where it may not be the first ([`UsageData::keep_watch`]).
    pub fn record(&self, fact: Fact, now: Timestamp) -> io::Result<bool> {
        let recorded = self.record_if_it_sends(fact, now);
        if matches!(fact, Fact::Milestone { .. }) && !matches!(recorded, Ok(Some(_))) {
            // It happened, and nothing says so.
            self.stop_watching()?;
        }
        recorded.map(|kept| kept.unwrap_or(false))
    }

    /// [`UsageData::record`], and none where facts are not kept.
    fn record_if_it_sends(&self, fact: Fact, now: Timestamp) -> io::Result<Option<bool>> {
        let happened = match fact {
            Fact::PersonActed => return self.count(Counts::Active, now),
            Fact::Used(used) => return self.count(Counts::Used(used), now),
            Fact::Stuck(screen, stuck) if screen.can_be(stuck) => {
                return self.count(Counts::Stuck(screen, stuck), now);
            }
            Fact::Stuck(..) => return Ok(None),
            Fact::Milestone { milestone } => Happened::Milestone { milestone },
            Fact::SetupBlocked(blocked) => Happened::SetupBlocked(blocked),
        };
        let was_awake = self.was_awake(now);
        let kept = self.change_if_it_sends(
            |kept, build| {
                // What a newer build has waiting keeps the time it drew, unless this fact is kept.
                let none_of_ours = can_send(kept).is_empty();
                if !none_of_ours {
                    // Whatever comes of the fact: the next look finds purlis awake.
                    self.wait_again_if_back(kept, build.about.device, was_awake, now)?;
                }
                if is_behind(kept, day(now)) {
                    // Its day would be wrong, and dropped for it: it is not taken as told.
                    return Ok(false);
                }
                let Some(DeviceId { id, .. }) = kept.id else {
                    return Ok(false);
                };
                if fact.is_of_setting_up() && kept.once.contains(fact::FIRST_CHAT_ANSWERED) {
                    return Ok(false);
                }
                let watch = kept::read_watch(&self.dir).unwrap_or_default();
                let watched = |word: &str| watch.milestones.contains(word);
                if fact.is_of_setting_up() && !watched(fact::FIRST_CHAT_ANSWERED) {
                    return Ok(false);
                }
                if let Some(once) = fact.once()
                    && !kept.once.insert(once.to_owned())
                {
                    return Ok(false);
                }
                if let Fact::Milestone { milestone } = fact
                    && !watched(milestone.word())
                {
                    // Noted, by the line above, as passed: it may have happened before.
                    return Ok(false);
                }
                self.wait(kept, build, id, happened, day(now), now)?;
                Ok(true)
            },
            now,
        )?;
        // Only what ended a sleep: another fact would hide from the next look that purlis slept
        // for less than that since the last one.
        if !was_awake {
            self.note_awake(now);
        }
        Ok(kept)
    }

    /// Counts one use on its day. A fact that is only counted leaves what [`UsageData::record`] keeps
    /// of sleep as it is: the next look finds it out for itself.
    fn count(&self, counts: Counts, now: Timestamp) -> io::Result<Option<bool>> {
        self.change_if_it_sends(
            |kept, build| {
                if is_behind(kept, day(now)) {
                    return Ok(false);
                }
                self.end_the_day(kept, build, now)?;
                Ok(counted::count(kept, counts, day(now)))
            },
            now,
        )
    }

    /// Has the summary of the day being counted wait to be sent, where that day is over and was
    /// active. Its counts are gone from the device either way.
    fn end_the_day(&self, kept: &mut Kept, build: &Build, now: Timestamp) -> io::Result<()> {
        let Some(DeviceId { id, .. }) = kept.id else {
            return Ok(());
        };
        if let Some((day, summary)) = counted::take_ended_day(kept, build.about.device, day(now)) {
            self.wait(kept, build, id, Happened::DailySummary(summary), day, now)?;
        }
        Ok(())
    }

    /// Has what `happened` on `day` wait for the next send.
    fn wait(
        &self,
        kept: &mut Kept,
        build: &Build,
        id: Uuid,
        happened: Happened,
        day: Date,
        now: Timestamp,
    ) -> io::Result<()> {
        if can_send(kept).is_empty() && kept.send_at.is_some_and(|due| due <= now) {
            // Came due with nothing to send, so it is not this one's time.
            kept.send_at = None;
        }
        kept.waiting.push(Entry::Whole(Event {
            event_id: self.random_id()?,
            happened,
            day,
            id,
            format: fact::FORMAT,
            about: build.about,
        }));
        self.schedule(kept, now)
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
                if !is_behind(kept, day(now)) {
                    self.end_the_day(kept, build, now)?;
                }
                if !self.is_due(kept, build.about.device, was_awake, now)? {
                    return Ok(None);
                }
                let events = can_send(kept);
                let request = build.recipient.request(&events);
                let sent = Sent {
                    at: now,
                    to: build.recipient.terms().recipient.to_owned(),
                    bytes: request.body.clone(),
                    outcome: Outcome::NoAnswer,
                };
                Ok(Some((request, events, sent)))
            },
            now,
        )?;
        self.note_awake(now);
        let Some((request, events, sent)) = due.flatten() else {
            return Ok(None);
        };
        // The day has had its send by now, so whatever stops this one makes no second.
        if !self.list(&sent, &events)? {
            return Ok(None);
        }
        let outcome = match carrier.carry(&request) {
            Carried::Answered(200..=299) => Outcome::Taken,
            Carried::Answered(_) => Outcome::Refused,
            Carried::NoAnswer => return Ok(Some(Outcome::NoAnswer)),
            Carried::NotSent => {
                self.change_listed(&sent, |list, at| {
                    list.sent.remove(at);
                })?;
                return Ok(None);
            }
        };
        // First what waits, so that a list that cannot be written makes no second send.
        self.change(|kept| {
            kept.waiting.retain(|one| {
                one.whole()
                    .is_none_or(|one| events.iter().all(|sent| sent.event_id != one.event_id))
            });
            Ok(())
        })?;
        self.change_listed(&sent, |list, at| {
            list.sent[at] = Entry::Whole(Sent {
                outcome,
                ..sent.clone()
            });
        })?;
        Ok(Some(outcome))
    }

    /// Lists `sent`, which holds `events` and has not left yet. Answers false, and lists nothing,
    /// where a no was given since it was made.
    fn list(&self, sent: &Sent, events: &[Event]) -> io::Result<bool> {
        self.change(|kept| {
            let wait = can_send(kept);
            if self.sends(kept) != Sends::Yes || !events.iter().all(|one| wait.contains(one)) {
                return Ok(false);
            }
            let mut list = kept::read_sent(&self.dir)?;
            list.sent.push(Entry::Whole(sent.clone()));
            kept::write_sent(&self.dir, &list)?;
            Ok(true)
        })
    }

    /// Changes the entry of the sent list that is `sent`, if it is there: a no given meanwhile
    /// deleted it, and makes no list again.
    fn change_listed(
        &self,
        sent: &Sent,
        change: impl FnOnce(&mut SentList, usize),
    ) -> io::Result<()> {
        self.change(|_| {
            let mut list = kept::read_sent(&self.dir)?;
            let listed = list
                .sent
                .iter()
                .rposition(|one| matches!(one, Entry::Whole(one) if one == sent));
            if let Some(at) = listed {
                change(&mut list, at);
                kept::write_sent(&self.dir, &list)?;
            }
            Ok(())
        })
    }

    /// What there is to show the person now. Changes nothing.
    pub fn standing(&self, now: Timestamp) -> io::Result<Standing> {
        let mut kept = kept::read(&self.dir)?;
        let sends = self.sends(&kept);
        let today = day(now);
        drop_waited(&mut kept, today);
        let waiting = can_send(&kept);
        let sent = match kept.answer {
            // Deleted with the no, or about to be.
            Some(Answer { yes: false, .. }) => Vec::new(),
            _ => kept::read_sent(&self.dir)?.sent,
        };
        Ok(Standing {
            sends,
            waiting: self
                .host
                .build
                .as_ref()
                .filter(|_| !waiting.is_empty())
                .map(|build| build.recipient.request(&waiting).body),
            answer: kept.answer,
            id: kept.id.map(|held| held.id),
            previous_ids: kept
                .previous
                .into_iter()
                .filter(|held| !id_is_old(held, today))
                .map(|held| held.id)
                .collect(),
            sent: sent
                .into_iter()
                .filter(|one| !send_is_old(one, today))
                .filter_map(Entry::shown)
                .collect(),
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
            Some(said) if !said.agreed_to(build.recipient.terms()) => Sends::OtherTerms,
            Some(_) => Sends::Yes,
        }
    }

    /// Whether purlis has been awake since it was last known to be.
    fn was_awake(&self, now: Timestamp) -> bool {
        self.awake_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|before| now.duration_since(before).abs() < ASLEEP)
    }

    /// Notes that purlis is awake `now`: once what came due in a sleep waits again, and is kept so.
    fn note_awake(&self, now: Timestamp) {
        *self.awake_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    }

    /// Draws a random wait again for a send that came due while purlis was closed or asleep, so
    /// that it does not say when purlis was opened. Answers whether it did.
    ///
    /// **Never on a phone** (ADR 0083, amended 2027-01-01), where purlis is open for minutes: the
    /// wait would start again at each opening, and next to nothing would ever leave. So there a send
    /// does say that purlis was open as it left.
    fn wait_again_if_back(
        &self,
        kept: &mut Kept,
        device: Device,
        was_awake: bool,
        now: Timestamp,
    ) -> io::Result<bool> {
        let again =
            device == Device::Computer && !was_awake && kept.send_at.is_some_and(|due| due <= now);
        if again {
            kept.send_at = Some(now + self.random_wait(DELAY_ONCE_BACK)?);
        }
        Ok(again)
    }

    /// Whether a send leaves now. If so it is noted before it does, so that a crash in the middle
    /// of one never makes a second that day.
    fn is_due(
        &self,
        kept: &mut Kept,
        device: Device,
        was_awake: bool,
        now: Timestamp,
    ) -> io::Result<bool> {
        let today = day(now);
        // By a clock known to be wrong, what is sent would be listed on a day it did not leave. And
        // what a newer build has waiting is that build's to send.
        if is_behind(kept, today) || can_send(kept).is_empty() {
            return Ok(false);
        }
        self.schedule(kept, now)?;
        if self.wait_again_if_back(kept, device, was_awake, now)?
            || kept.send_at.is_none_or(|due| now < due)
        {
            return Ok(false);
        }
        kept.last_send = Some(today);
        kept.send_at = None;
        if let Some(held) = &mut kept.id {
            held.sent = held.sent.max(Some(today));
        }
        Ok(true)
    }

    /// Draws when the next send is due, if none is drawn: at random within a day of now, or of the
    /// start of the first day that can have one.
    fn schedule(&self, kept: &mut Kept, now: Timestamp) -> io::Result<()> {
        let today = day(now);
        let tomorrow = today.tomorrow().map_err(io::Error::other)?;
        // Tomorrow has had its send where the clock was set back over midnight since. A day further
        // off is a clock that was wrong, and holds nothing up.
        let next_day = match kept.last_send {
            Some(sent) if sent == today || sent == tomorrow => {
                Some(start_of(sent.tomorrow().map_err(io::Error::other)?)?)
            }
            _ => None,
        };
        let from = next_day.unwrap_or(now);
        // One further off than any draw was made by a clock that was wrong.
        let keep = kept.send_at.is_some_and(|due| {
            due < from + DELAY_AT_MOST && next_day.is_none_or(|next_day| next_day <= due)
        });
        if !keep {
            kept.send_at = Some(from + self.random_wait(DELAY_AT_MOST)?);
        }
        Ok(())
    }

    /// Deletes from the files what is not to be in them, whatever the answer is: a yes that is
    /// paused keeps nothing longer than one that stands. Touches no file where nothing is.
    fn forget_old(&self, now: Timestamp) -> io::Result<()> {
        let mut left = kept::read(&self.dir)?;
        let was = left.clone();
        let list = self.forget(&mut left, now)?;
        if left != was || list.is_some() || !kept::unfinished(&self.dir).is_empty() {
            self.change(|kept| match self.forget(kept, now)? {
                Some(list) if list.sent.is_empty() => kept::delete_sent(&self.dir),
                Some(list) => kept::write_sent(&self.dir, &list),
                None => Ok(()),
            })?;
        }
        Ok(())
    }

    /// Takes out of `kept` what is too old to be in it, and answers the sent list as it is to be
    /// written, where it changes.
    ///
    /// What waits goes at once: it must not leave. What was sent and the IDs it was sent under go
    /// only once they have been too old for [`OLD_FOR`], because a clock that is years ahead for
    /// one look would otherwise take all of them. And only what was too old when that began: such a
    /// look may be the one that ends it.
    fn forget(&self, kept: &mut Kept, now: Timestamp) -> io::Result<Option<SentList>> {
        let today = day(now);
        drop_waited(kept, today);
        if matches!(kept.answer, Some(Answer { yes: false, .. })) {
            // A no that was interrupted before it deleted the list.
            return Ok(kept::has_sent(&self.dir).then(SentList::default));
        }
        let mut list = kept::read_sent(&self.dir)?;
        let any_old = |kept: &Kept, list: &SentList| {
            list.sent.iter().any(|one| send_is_old(one, today))
                || kept.previous.iter().any(|held| id_is_old(held, today))
        };
        if !any_old(kept, &list) {
            kept.old_since = None;
            return Ok(None);
        }
        // Found by a clock that was further ahead than this one: found now.
        let since = kept.old_since.filter(|since| *since <= now).unwrap_or(now);
        if now.duration_since(since) < OLD_FOR {
            kept.old_since = Some(since);
            return Ok(None);
        }
        let then = day(since);
        let listed = list.sent.len();
        kept.previous.retain(|held| !id_is_old(held, then));
        list.sent.retain(|one| !send_is_old(one, then));
        kept.old_since = any_old(kept, &list).then_some(now);
        Ok((list.sent.len() < listed).then_some(list))
    }

    /// Drops what has waited too long, and replaces an ID that is missing or 13 months old, where
    /// facts are kept.
    fn tidy(&self, kept: &mut Kept, now: Timestamp) -> io::Result<()> {
        let today = day(now);
        drop_waited(kept, today);
        if self.sends(kept) != Sends::Yes {
            return Ok(());
        }
        if let Some(held) = &mut kept.id {
            if held.made <= today {
                held.ahead_since = None;
            } else {
                let since = held
                    .ahead_since
                    .filter(|since| *since <= now)
                    .unwrap_or(now);
                held.ahead_since = Some(since);
                if OLD_FOR <= now.duration_since(since) {
                    // It was made by a clock that was ahead: its months run from when that was seen.
                    held.made = day(since);
                    held.ahead_since = None;
                }
            }
            counted::believe_the_clock(kept, today, now);
            // Again, now that it is known which days are to come.
            drop_waited(kept, today);
            if kept
                .id
                .as_ref()
                .is_some_and(|held| held.made.saturating_add(ID_MONTHS.months()) <= today)
            {
                retire(kept);
            }
        }
        if kept.id.is_none() {
            kept.id = Some(DeviceId {
                id: self.random_id()?,
                made: today,
                sent: None,
                ahead_since: None,
                other: Map::new(),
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
        if self.sends(&kept::read(&self.dir)?) != Sends::Yes {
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
        self.change_then(change, |_, _| ())
    }

    /// [`UsageData::change`], and then `after` it is on the disk, with the lock still held.
    fn change_then<R>(
        &self,
        change: impl FnOnce(&mut Kept) -> io::Result<R>,
        after: impl FnOnce(&Kept, &R),
    ) -> io::Result<R> {
        let _held = kept::lock(&self.dir)?;
        let was = kept::read(&self.dir)?;
        let mut kept = was.clone();
        let said = change(&mut kept)?;
        if kept != was {
            kept::write(&self.dir, &kept)?;
        }
        after(&kept, &said);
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
        made,
        sent: Some(sent),
        ..
    }) = kept.id.take()
    {
        kept.previous.push(Previous {
            id,
            // Nothing was sent under it before it was made, whatever a clock said.
            until: sent.max(made).saturating_add(SENT_EXISTS_MONTHS.months()),
            other: Map::new(),
        });
    }
    kept.waiting.clear();
    kept.counting = None;
    kept.send_at = None;
}

/// Notes that each of `passed` is told already.
fn note(kept: &mut Kept, passed: &[Milestone]) {
    kept.once.extend(
        passed
            .iter()
            .filter_map(|&milestone| Fact::milestone(milestone).once())
            .map(str::to_owned),
    );
}

/// What waits that this build can send.
fn can_send(kept: &Kept) -> Vec<Event> {
    kept.waiting
        .iter()
        .filter_map(Entry::whole)
        .cloned()
        .collect()
}

/// Whether the clock says a day before the ID was made: it is behind, or it was ahead then.
fn is_behind(kept: &Kept, today: Date) -> bool {
    kept.id.as_ref().is_some_and(|held| today < held.made)
}

/// Drops each event that has waited its days, or that a wrong clock put on a day to come, unless it
/// is this clock that is wrong. One that says no day has none it could be kept until. The counts of
/// a day go as its summary would.
fn drop_waited(kept: &mut Kept, today: Date) {
    let behind = is_behind(kept, today);
    let oldest = today.saturating_sub(DAYS_WAITING.days());
    kept.waiting.retain(|one| {
        one.day()
            .is_some_and(|happened| oldest < happened && (behind || happened <= today))
    });
    kept.counting
        .take_if(|counting| counting.day().is_none_or(|day| day <= oldest));
}

/// Whether nothing sent under it can be left at the service.
fn id_is_old(held: &Previous, today: Date) -> bool {
    held.until <= today
}

/// Whether nothing of it can be left at the service. One that says no time cannot be kept until any.
fn send_is_old(one: &Entry<Sent>, today: Date) -> bool {
    one.at()
        .is_none_or(|at| day(at).saturating_add(SENT_EXISTS_MONTHS.months()) <= today)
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
