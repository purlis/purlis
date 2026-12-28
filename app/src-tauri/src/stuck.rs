// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Stuck? and work left behind** (ADR 0121 decisions 17 and 19, #6014): the app's half of two
//! facts a chat's mark reads. The rules are the core's (`purlis_core::stuck`,
//! `purlis_core::leftwork`); this feeds them what the app already hears, and tells the window
//! what they answer ([`ChatNoticed`], as a `chat-events` telling).
//!
//! - **A state change** ([`Noticed::moved`]): every `Moved` the board tells, a program's exit
//!   included. Into working, the chat's thresholds are read once and **a timer for that turn**
//!   sleeps until the next rule of time can come true (`Watch::due`), so nothing is polled for
//!   a chat at rest. Out of working, its folder is asked once whether it holds uncommitted
//!   work, off every lock, and the answer is kept until the next change.
//! - **Activity** ([`heard`], [`ran`]): a tool beginning or coming back, a turn's output, a
//!   command that ran and whether it failed, as its hooks said. Never its terminal's bytes.
//! - **"It's fine"** ([`stuck_fine`]): clears Stuck? until the chat changes state.
//! - **A mode purlis didn't set** ([`attendance_heard`], T1-44): what the one attendance fact
//!   the app holds for a Claude Code chat heard from its armed hook, a standing fault its pane
//!   says (R-243).
//!
//! **No notification is sent from here** (#6005 decides that). In memory only.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use purlis_core::stuck::{Limits, Watch};

use crate::hooks::Moved;
use crate::planes::{Held, PlaneId, Planes};

/// What the window is told of one chat, each time either fact changes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatNoticed {
    pub plane: PlaneId,
    pub session: u32,
    /// Why it reads Stuck?, in purlis's words, or none.
    pub stuck: Option<String>,
    /// Whether its folder held uncommitted work when it last stopped working; none where that
    /// is not known.
    pub left_work: Option<bool>,
    /// The mode purlis didn't set that it reported, once one made it unattended (R-243,
    /// T1-44): a standing fault its pane says in a Notice, never an ask. None on every harness
    /// whose adapter reports no mode purlis can check.
    pub mode: Option<ModeDiffers>,
    /// The forge sign-ins its route found missing or ended (ADR 0128, #7290), one per host and
    /// in host order: each a standing fault its pane says in a Notice with a way into Settings ›
    /// You › Accounts. Empty until one is found.
    pub sign_in: Vec<SignInNeeded>,
    /// The repos its route was given whose lock has a gap the person has not accepted (G12b,
    /// #7208), in key order: its pane head says so while the chat is open, and the day's first
    /// warning of a repo is a Notice. Empty until one is found.
    pub unlocked: Vec<crate::lockwarning::RepoUnlocked>,
    /// The repos its route was given whose lock was not read (#9507), in key order, each with
    /// why: its pane head says 'Lock not read', so silence never reads as locked. Empty until
    /// one is found.
    pub lock_unread: Vec<crate::lockwarning::RepoLockUnread>,
    /// **The newest run its runner refused of a program its persona declares no tool for**
    /// (#9736), with the line that would declare it: a standing fault its pane says in a Notice
    /// until it is dismissed, the chat closes or the program is armed on this machine: declared
    /// in the project's file for its persona (#10010) and allowed here (#10050). One per chat, so
    /// a runner can't fill the window.
    pub undeclared: Option<UndeclaredProgram>,
    /// **The last process of this chat's its runner ended for want of memory** (#10429): its pane
    /// says which in a Notice, until it is dismissed or the chat closes. One per chat.
    pub memory_ended: Option<MemoryEndedShown>,
    /// **The disk this task works on is almost full** (#9010, `crate::taskdisk`): said on its row
    /// and in a Notice on its pane, until the disk has room again. Only a task is told of it.
    pub disk_full: Option<DiskFullShown>,
}

/// **A task's disk that is almost full** (#9010), as its row and its Notice show it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DiskFullShown {
    /// The line, in purlis's words ([`purlis_core::taskdisk::in_window`]).
    pub said: String,
    /// When purlis found it so: another fall is another Notice.
    pub at: String,
}

/// **A process ended for want of memory on a chat's runner** (#10429), as the chat's Notice shows
/// it, each size as a person reads one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct MemoryEndedShown {
    /// What the runner has.
    pub total: String,
    /// The chat's process purlis ended; none where the system ended one, and whose is not known.
    pub process: Option<ProcessEndedShown>,
    /// How many have been told of this chat so far: another is another report.
    pub times: u32,
}

/// **The process of a chat's that purlis ended** ([`MemoryEndedShown`]), and the runner's numbers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ProcessEndedShown {
    /// The program's name; none where the runner named it by anything but a plain name.
    pub program: Option<String>,
    /// What it used.
    pub used: String,
    /// What the chat's processes used in all.
    pub chat_used: String,
    /// The chat's share.
    pub share: String,
    /// How many chats shared the runner.
    pub chats: u32,
}

/// The longest program name shown: the kernel keeps 15 bytes of one.
const PROGRAM_AT_MOST: usize = 15;

impl MemoryEndedShown {
    fn of(ended: &purlis_core::hookwire::MemoryEnded, times: u32) -> Self {
        use purlis_core::browserfiles::bytes_said;
        let plain = |name: &str| {
            !name.is_empty()
                && name.len() <= PROGRAM_AT_MOST
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        };
        Self {
            total: bytes_said(ended.total),
            process: ended.process.as_ref().map(|process| ProcessEndedShown {
                program: Some(process.program.clone()).filter(|name| plain(name)),
                used: bytes_said(process.used),
                chat_used: bytes_said(process.chat_used),
                share: bytes_said(process.share),
                chats: process.chats,
            }),
            times,
        }
    }
}

/// **A run of a program its persona declares no tool for, refused on the chat's runner**
/// (#9736), as its Notice shows it. Built by the app ([`purlis_core::settings::declaring`]) from
/// the runner's report checked field by field, under the persona of the app's own record: nothing
/// in it is the runner's text unchecked, and it never holds a value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UndeclaredProgram {
    /// The persona whose tools the line goes under, by the app's record of the chat.
    pub persona: String,
    /// The program, where it is a name a tool may take.
    pub program: Option<String>,
    /// The line that declares it, where every field it needs passed.
    pub line: Option<String>,
    /// Where the line goes: the table's header, `[sandbox.personas.<persona>.tools]`.
    pub table: String,
    /// The project's settings file the table is in, by its name at the project's root.
    pub file: String,
    /// What was left out of the runner's report, and why, each in a fixed sentence.
    pub dropped: Vec<String>,
    /// **The line is in place and only this machine's Allow is left** (#10050): the project's
    /// file declares the program for the persona, and the Allow of its hosts and tools here does
    /// not hold the list as it is now. Read by the app from its own copy of the file and its own
    /// Allow, never from the runner.
    pub waits_for_the_allow: bool,
    /// **The line is in place and the person refused it on this machine** (#10177): it waits for
    /// nothing. Read by the app as `waits_for_the_allow` is, and never true with it.
    pub refused_here: bool,
}

impl UndeclaredProgram {
    /// It as its program stands now ([`purlis_core::settings::declaring::standing`]), or `None`
    /// where the program is armed and there is nothing left to say.
    fn standing(self, now: purlis_core::settings::declaring::Standing) -> Option<Self> {
        use purlis_core::settings::declaring::Standing;
        let (waits_for_the_allow, refused_here) = match now {
            // The line went, or no Allow would arm it: the plain Notice, with its line.
            Standing::Undeclared | Standing::Held => (false, false),
            Standing::WaitsForTheAllow => (true, false),
            Standing::Refused => (false, true),
            Standing::Armed => return None,
        };
        Some(Self {
            waits_for_the_allow,
            refused_here,
            ..self
        })
    }
}

/// **A chat's forge route had no usable sign-in**: the host, and whether there never was one
/// (`missing`) or it ended (`ended`). Never told for a forge that merely could not be reached.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SignInNeeded {
    pub host: String,
    pub ended: bool,
}

/// **A chat reported a mode purlis didn't set** (R-243): each mode as its own harness names it,
/// or `unknown` for a string nobody measured ([`purlis_core::attendance::ModeDiffers`]), and
/// which harness reported it, so the Notice names that harness and its own mode, never one
/// harness's words for another's (R-005, Q280).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ModeDiffers {
    /// The mode purlis started it in.
    pub set: String,
    /// The mode its armed hook reported.
    pub reported: String,
    /// The harness that reported it, as the core names it (`claude`), which the window says by
    /// its adapter's display name; none where the app holds no harness for the chat.
    pub harness: Option<String>,
}

impl ModeDiffers {
    /// `differs`, as the chat's own `harness` reported it.
    pub fn of(
        differs: purlis_core::attendance::ModeDiffers,
        harness: Option<purlis_core::harness::Harness>,
    ) -> Self {
        Self {
            set: differs.set.as_str().to_owned(),
            reported: differs.reported.as_str().to_owned(),
            harness: harness.map(|harness| harness.name().to_owned()),
        }
    }
}

/// Told each [`ChatNoticed`]. The telling carries its project.
pub type Teller = Arc<dyn Fn(ChatNoticed) + Send + Sync + 'static>;

/// The two facts as last told, per chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Said {
    stuck: Option<String>,
    left_work: Option<bool>,
    mode: Option<ModeDiffers>,
    /// Each host's sign-in that is missing or ended, so one host's fix takes down only its own.
    sign_in: BTreeMap<String, SignInNeeded>,
    /// Each repo of its route whose lock is open, by [`crate::lockwarning::key_of`].
    unlocked: BTreeMap<String, crate::lockwarning::RepoUnlocked>,
    /// Each repo of its route whose lock was not read, by [`crate::lockwarning::key_of`].
    lock_unread: BTreeMap<String, crate::lockwarning::RepoLockUnread>,
    /// The newest undeclared run its runner refused (#9736).
    undeclared: Option<UndeclaredProgram>,
    /// The last process of its ended for want of memory (#10429).
    memory_ended: Option<MemoryEndedShown>,
    /// Its disk, where that is almost full (#9010).
    disk_full: Option<DiskFullShown>,
}

/// How long a turn's timer sleeps at most before it looks at the clock again: the machine's
/// own clock, so a rule that came true while it slept is told as it wakes.
const LOOKS_AT_THE_CLOCK_EVERY: Duration = Duration::from_secs(30);

/// What one project holds.
pub struct Noticed {
    plane: PlaneId,
    /// The project, once it is held: what a state change reads the chat's place from.
    held: OnceLock<Weak<Held>>,
    tell: OnceLock<Teller>,
    watch: Mutex<Watch>,
    /// Each working chat's thresholds, read once as its turn began.
    limits: Mutex<HashMap<u32, Limits>>,
    said: Mutex<HashMap<u32, Said>>,
    /// When each chat's last report of an undeclared run was taken ([`Self::undeclared_due`]).
    undeclared_at: Mutex<HashMap<u32, std::time::Instant>>,
    /// The reading of the project's file for the undeclared Notices ([`Self::project_moved`]).
    reading: Mutex<Reading>,
}

/// **Whether the project's file is being read for the undeclared Notices** (#10010), and whether
/// a change came while it was: one thread a project, never one an event.
#[derive(Debug, Default)]
struct Reading {
    runs: bool,
    owed: bool,
}

/// **The least time between two reports of an undeclared run taken for one chat** (#9736): one
/// that comes sooner is dropped before anything is read for it, so a runner that sends report
/// after report costs the window one Notice change at most this often. Protects the window from
/// a runner, so it is never raised; the chat's next try after it is taken.
const UNDECLARED_AT_MOST_EVERY: Duration = Duration::from_secs(2);

fn held_lock<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thresholds where none was read: each limit's default.
fn unset() -> Limits {
    use purlis_core::dispatchlimits::Limit;
    let of = |limit: Limit| limit.when_unset().unwrap_or(1);
    Limits {
        silent_minutes: of(Limit::StuckSilentMinutes),
        failing_times: of(Limit::StuckFailingTimes),
        long_minutes: of(Limit::StuckLongMinutes),
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

impl Noticed {
    pub fn new(plane: PlaneId) -> Self {
        Self {
            plane,
            held: OnceLock::new(),
            tell: OnceLock::new(),
            watch: Mutex::new(Watch::default()),
            limits: Mutex::new(HashMap::new()),
            said: Mutex::new(HashMap::new()),
            undeclared_at: Mutex::new(HashMap::new()),
            reading: Mutex::new(Reading::default()),
        }
    }

    /// The project is held, and its tellings go to `tell`.
    pub fn held_as(&self, held: Weak<Held>, tell: Teller) {
        let _ = self.held.set(held);
        let _ = self.tell.set(tell);
    }

    /// **The board told `moved`**: a change into or out of working starts that chat afresh,
    /// and what it owes is done off this thread, which may be the board's.
    pub fn moved(self: &Arc<Self>, moved: &Moved) {
        let working = moved.state == "running" && !moved.needs_you && moved.asking != Some(true);
        let chat = moved.session;
        let since = {
            let mut watch = held_lock(&self.watch);
            if !watch.state(chat, working, now()) {
                return;
            }
            watch.working_since(chat)
        };
        let noticed = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("purlis-stuck".to_owned())
            .spawn(move || match since {
                Some(since) => noticed.watch_turn(chat, since),
                None => noticed.stopped_working(chat),
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: chat {chat}'s Stuck? watch had no thread ({why})");
        }
    }

    /// Chat `chat` began the turn that began at `since`: its thresholds are read, and it is
    /// looked at each time a rule of time can come true, until that turn ends.
    fn watch_turn(&self, chat: u32, since: i64) {
        let limits = self
            .held
            .get()
            .and_then(Weak::upgrade)
            .map_or_else(unset, |held| limits_of(&held, chat));
        held_lock(&self.limits).insert(chat, limits);
        loop {
            let now = now();
            let due = {
                let watch = held_lock(&self.watch);
                if watch.working_since(chat) != Some(since) {
                    return;
                }
                watch.due(chat, now, &limits)
            };
            self.look(chat);
            let Some(due) = due else {
                // Nothing of time can come true again this turn: only activity or "It's
                // fine" changes it, and each looks for itself.
                return;
            };
            let left = Duration::from_secs(u64::try_from(due - now).unwrap_or(0));
            std::thread::sleep(left.min(LOOKS_AT_THE_CLOCK_EVERY));
        }
    }

    /// Chat `chat` stopped working: it is not stuck, and its folder is asked whether it left
    /// work behind.
    fn stopped_working(&self, chat: u32) {
        held_lock(&self.limits).remove(&chat);
        let Some(held) = self.held.get().and_then(Weak::upgrade) else {
            return;
        };
        let Some(open) = held
            .chats()
            .open_now()
            .into_iter()
            .find(|open| open.session == chat)
        else {
            // Closed: nothing is kept of it.
            self.forget(chat);
            return;
        };
        let left_work = open.cwd.as_deref().and_then(purlis_core::leftwork::left_in);
        self.tell_if_changed(chat, |said| said.left_work = left_work);
        self.look(chat);
    }

    /// **What the window was last told of chat `chat`** (#6235): whether it reads Stuck?, and
    /// whether its folder holds work left behind, where that is known. A read.
    pub fn told_of(&self, chat: u32) -> (bool, Option<bool>) {
        held_lock(&self.said)
            .get(&chat)
            .map_or((false, None), |said| (said.stuck.is_some(), said.left_work))
    }

    /// Chat `chat` began or got back a command, or its turn put something out.
    pub fn heard(&self, chat: u32) {
        held_lock(&self.watch).heard(chat, now());
        self.look(chat);
    }

    /// Chat `chat` ran `command`, which `failed` or not.
    pub fn ran(&self, chat: u32, command: &str, failed: bool) {
        held_lock(&self.watch).ran(chat, command, failed, now());
        self.look(chat);
    }

    /// Chat `chat`'s attendance fact names `differs`, the mode purlis didn't set that it
    /// reported (R-243): the window is told where that changed.
    pub fn mode_differs(&self, chat: u32, differs: ModeDiffers) {
        self.tell_if_changed(chat, |said| said.mode = Some(differs));
    }

    /// Chat `chat`'s forge route found no usable sign-in (ADR 0128): the window is told where
    /// that changed, and it stands until the chat closes.
    pub fn sign_in_needed(&self, chat: u32, needed: SignInNeeded) {
        self.tell_if_changed(chat, |said| {
            said.sign_in.insert(needed.host.clone(), needed);
        });
    }

    /// **Chat `chat`'s runner refused a run of a program its persona declares no tool for**
    /// (#9736): the window is told where that changed. Only the newest is kept, so the same
    /// report again tells nothing and a runner can't stack Notices on the chat.
    pub fn undeclared(&self, chat: u32, shown: UndeclaredProgram) {
        self.tell_if_changed(chat, |said| said.undeclared = Some(shown));
    }

    /// **A process of chat `ended.chat`'s was ended for want of memory on its runner** (#10429):
    /// the window is told of the last one, so a runner can't stack Notices on the chat. The line
    /// came from the chat's own host: [`crate::hooks::Relayed`] refused it otherwise.
    pub fn memory_ended(&self, ended: &purlis_core::hookwire::MemoryEnded) {
        self.tell_if_changed(ended.chat, |said| {
            let times = said.memory_ended.as_ref().map_or(0, |last| last.times);
            said.memory_ended = Some(MemoryEndedShown::of(ended, times.saturating_add(1)));
        });
    }

    /// **Task `chat`'s disk is almost full** (#9010), or none where it has room again: the window
    /// is told where that changed.
    pub fn disk_full(&self, chat: u32, full: Option<DiskFullShown>) {
        self.tell_if_changed(chat, |said| said.disk_full = full);
    }

    /// Task `old` is now `new`: what the window says of its disk goes with it.
    pub fn disk_followed(&self, old: u32, new: u32) {
        let full = held_lock(&self.said)
            .get(&old)
            .and_then(|said| said.disk_full.clone());
        if full.is_some() {
            self.disk_full(old, None);
            self.disk_full(new, full);
        }
    }

    /// **The watcher said the project moved on disk** (#10010), or the person allowed a persona's
    /// hosts and tools here (`what` none, #10050): where the change may be the project's file
    /// ([`crate::dispatchgrants::concerns_grants`]) and a chat shows an undeclared Notice, the
    /// file and this machine's Allow are read again off the caller's thread
    /// ([`purlis_core::settings::declaring::standing`]). A Notice whose program is declared and
    /// waits for the Allow says so, and one armed goes ([`Self::stood_since`]).
    ///
    /// It reads this machine's copy of the file, which a runner's own clone may not have pulled
    /// yet: then the runner refuses again and the Notice comes back, which only shows advice
    /// again.
    pub fn project_moved(self: &Arc<Self>, what: Option<&[purlis_core::planechange::Change]>) {
        if !crate::dispatchgrants::concerns_grants(what) || !self.shows_an_undeclared() {
            return;
        }
        let Some(root) = self
            .held
            .get()
            .and_then(Weak::upgrade)
            .map(|held| held.root().to_path_buf())
        else {
            return;
        };
        // One reading at a time for the project: a change while one runs is read once after it.
        if !self.reading_starts() {
            return;
        }
        let noticed = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("purlis-undeclared".to_owned())
            .spawn(move || {
                loop {
                    noticed.stood_since(&|persona, program| {
                        purlis_core::settings::declaring::standing(&root, persona, program)
                    });
                    if !noticed.reading_again() {
                        break;
                    }
                }
            });
        if let Err(why) = spawned {
            *held_lock(&self.reading) = Reading::default();
            // Not read now: the Notice stays until it is dismissed, or the file's next change.
            tracing::warn!("purlis: the undeclared Notices were not checked again ({why})");
        }
    }

    /// **Whether a reading of the project's file for the undeclared Notices starts now**
    /// ([`Self::project_moved`]): not while one runs, which then reads once more as it ends.
    fn reading_starts(&self) -> bool {
        let mut reading = held_lock(&self.reading);
        if reading.runs {
            reading.owed = true;
            return false;
        }
        reading.runs = true;
        true
    }

    /// **Whether the reading that just ended reads again**: where a change came while it ran.
    /// Otherwise it ends, and the next change starts one.
    fn reading_again(&self) -> bool {
        let mut reading = held_lock(&self.reading);
        if std::mem::take(&mut reading.owed) {
            return true;
        }
        reading.runs = false;
        false
    }

    /// Whether any chat shows an undeclared Notice now.
    fn shows_an_undeclared(&self) -> bool {
        held_lock(&self.said)
            .values()
            .any(|said| said.undeclared.is_some())
    }

    /// **Each chat's undeclared Notice as its program stands now** (#10010, #10050), asked of
    /// `standing` with the persona it was shown under and its program: declared and waiting for
    /// this machine's Allow, it says only the Allow is left; refused here, it says so (#10177);
    /// armed, it goes; undeclared again, or
    /// held where no Allow would arm it, it is the plain Notice with its line. Changed only where
    /// it is still the one shown when the answer comes. One that names no program stays, since
    /// it showed no line to add.
    pub fn stood_since(
        &self,
        standing: &dyn Fn(&str, &str) -> purlis_core::settings::declaring::Standing,
    ) {
        let shown: Vec<(u32, UndeclaredProgram)> = held_lock(&self.said)
            .iter()
            .filter_map(|(chat, said)| Some((*chat, said.undeclared.clone()?)))
            .collect();
        for (chat, one) in shown {
            let Some(program) = one.program.as_deref() else {
                continue;
            };
            let now = one.clone().standing(standing(&one.persona, program));
            self.tell_if_changed(chat, |said| {
                if said.undeclared.as_ref() == Some(&one) {
                    said.undeclared = now;
                }
            });
        }
    }

    /// **Whether a report of an undeclared run for chat `chat` is taken now** (#9736): not where
    /// one was taken less than [`UNDECLARED_AT_MOST_EVERY`] ago. Taking it starts the wait again.
    pub fn undeclared_due(&self, chat: u32) -> bool {
        let now = std::time::Instant::now();
        let mut at = held_lock(&self.undeclared_at);
        if at
            .get(&chat)
            .is_some_and(|was| now.duration_since(*was) < UNDECLARED_AT_MOST_EVERY)
        {
            return false;
        }
        at.insert(chat, now);
        true
    }

    /// Chat `chat`'s forge route gave a credential for `host`: a missing or ended sign-in told
    /// for that host no longer stands. A Notice about another host stays.
    pub fn sign_in_ok(&self, chat: u32, host: &str) {
        self.tell_if_changed(chat, |said| {
            said.sign_in.remove(host);
        });
    }

    /// **Chat `chat`'s route was given `found`**, its repos whose lock is open (G12b): what it was
    /// told of an earlier run's is replaced, but **a Notice it was given stays** (#9506): a
    /// restart of its run on the same session is given the route again after the day's warning
    /// was seen, and its pane keeps the Notice until the chat closes or the repo reads locked.
    pub fn lock_open(&self, chat: u32, found: Vec<crate::lockwarning::RepoUnlocked>) {
        self.tell_if_changed(chat, |said| {
            said.unlocked = found
                .into_iter()
                .map(|mut one| {
                    let key = one.key();
                    one.warn |= said.unlocked.get(&key).is_some_and(|was| was.warn);
                    (key, one)
                })
                .collect();
        });
    }

    /// **Chat `chat`'s route was given repos whose lock was not read** (#9507): what it was told
    /// of an earlier run's is replaced.
    pub fn lock_unread(&self, chat: u32, unread: Vec<crate::lockwarning::RepoLockUnread>) {
        self.tell_if_changed(chat, |said| {
            said.lock_unread = unread.into_iter().map(|one| (one.key(), one)).collect();
        });
    }

    /// **A repo's lock reads `row` now** (after an accept or a withdrawal): every chat told of
    /// it sees its open gaps as they are, and one whose repo is no longer open has it taken
    /// down. A chat told its lock was not read (#9507) is told what it reads now: not read still,
    /// with why, or open (on its pane head, never as a Notice), or nothing where it is locked. A
    /// chat that was never told of it is told nothing: the warning comes with a route.
    pub fn lock_now(&self, row: &crate::lockshown::LockRow) {
        use crate::lockshown::LockShownState;
        let key = crate::lockwarning::key_of(row.forge, &row.host, &row.repo);
        let told: Vec<u32> = held_lock(&self.said)
            .iter()
            .filter(|(_, said)| {
                said.unlocked.contains_key(&key) || said.lock_unread.contains_key(&key)
            })
            .map(|(chat, _)| *chat)
            .collect();
        for chat in told {
            self.tell_if_changed(chat, |said| {
                let was_open = said.unlocked.remove(&key);
                said.lock_unread.remove(&key);
                match row.state {
                    LockShownState::CannotRead | LockShownState::NotRead => {
                        said.lock_unread
                            .insert(key.clone(), crate::lockwarning::RepoLockUnread::of(row));
                    }
                    LockShownState::NotLocked => {
                        said.unlocked.insert(
                            key.clone(),
                            crate::lockwarning::RepoUnlocked {
                                forge: row.forge,
                                host: row.host.clone(),
                                repo: row.repo.clone(),
                                open: row
                                    .gaps
                                    .iter()
                                    .filter(|gap| !gap.accepted)
                                    .cloned()
                                    .collect(),
                                can_accept: row.can_accept,
                                // A Notice comes only with a route: one the chat holds stays.
                                warn: was_open.is_some_and(|was| was.warn),
                            },
                        );
                    }
                    LockShownState::Locked | LockShownState::LockedExcept => {}
                }
            });
        }
    }

    /// **"It's fine"**: chat `chat` is not stuck until it changes state.
    pub fn fine(&self, chat: u32) {
        held_lock(&self.watch).fine(chat);
        self.look(chat);
    }

    /// Chat `chat` has closed: nothing is kept of it.
    pub fn forget(&self, chat: u32) {
        held_lock(&self.watch).forget(chat);
        held_lock(&self.limits).remove(&chat);
        held_lock(&self.said).remove(&chat);
        held_lock(&self.undeclared_at).remove(&chat);
    }

    /// The thresholds chat `chat` is held to now: those read as its turn began, or each
    /// limit's default where it is not working.
    pub fn limits_now(&self, chat: u32) -> Limits {
        held_lock(&self.limits)
            .get(&chat)
            .copied()
            .unwrap_or_else(unset)
    }

    /// What every chat of the project last told, for a window that opens.
    pub fn all(&self) -> Vec<ChatNoticed> {
        held_lock(&self.said)
            .iter()
            .map(|(session, said)| self.noticed(*session, said))
            .collect()
    }

    fn noticed(&self, session: u32, said: &Said) -> ChatNoticed {
        ChatNoticed {
            plane: self.plane.clone(),
            session,
            stuck: said.stuck.clone(),
            left_work: said.left_work,
            mode: said.mode.clone(),
            sign_in: said.sign_in.values().cloned().collect(),
            unlocked: said.unlocked.values().cloned().collect(),
            lock_unread: said.lock_unread.values().cloned().collect(),
            undeclared: said.undeclared.clone(),
            memory_ended: said.memory_ended.clone(),
            disk_full: said.disk_full.clone(),
        }
    }

    /// Asks the watch whether chat `chat` reads Stuck? now, and tells the window if that
    /// changed.
    fn look(&self, chat: u32) {
        let limits = self.limits_now(chat);
        // A chat paused into an ask is held still, and asked about already (#6015).
        let paused = self
            .held
            .get()
            .and_then(Weak::upgrade)
            .is_some_and(|held| held.pauses().holds(chat));
        let stuck = held_lock(&self.watch)
            .stuck(chat, now(), &limits)
            .filter(|_| !paused)
            .map(|why| why.said());
        self.tell_if_changed(chat, |said| said.stuck = stuck);
    }

    fn tell_if_changed(&self, chat: u32, change: impl FnOnce(&mut Said)) {
        let told = {
            let mut all = held_lock(&self.said);
            // A chat that has told nothing yet is changed from nothing; its entry is made only
            // when something changes, so a closed chat's is not made again by a look or a fix.
            let was = all.get(&chat).cloned().unwrap_or_default();
            let mut said = was.clone();
            change(&mut said);
            (said != was).then(|| {
                let told = self.noticed(chat, &said);
                // An entry back to nothing is dropped, so a closed chat leaves none behind.
                if said == Said::default() {
                    all.remove(&chat);
                } else {
                    all.insert(chat, said);
                }
                told
            })
        };
        if let (Some(told), Some(tell)) = (told, self.tell.get()) {
            tell(told);
        }
    }
}

/// The thresholds in force for chat `chat`: the project's, its workspace's or its persona's
/// (`purlis_core::dispatchlimits`).
pub(crate) fn limits_of(held: &Held, chat: u32) -> Limits {
    let open = held.chats().open_now();
    let open = open.iter().find(|open| open.session == chat);
    Limits::of(&purlis_core::dispatchlimits::of(
        held.root(),
        open.and_then(|open| open.workspace.as_deref()),
        open.and_then(|open| open.persona.as_deref()),
        None,
    ))
}

/// Chat `chat` began or got back a command, or its turn put something out.
pub fn heard(held: &Held, chat: u32) {
    held.noticed().heard(chat);
}

/// **A hook report of chat `report.chat`, after the board took it, heard by its attendance
/// fact** (T1-18, T1-44): the one fact `chats` holds for the chat, which A4 reads
/// ([`crate::chats::Chats::heard_attendance`]), and `noticed` told the mode purlis didn't set
/// that it reported, read from that same fact (R-243), with the chat's harness. Only a harness
/// whose adapter reports a mode purlis can check is read for one, so every other chat is told
/// none.
pub fn attendance_heard(
    chats: &crate::chats::Chats,
    noticed: &Noticed,
    report: &purlis_core::hookwire::Report,
) {
    chats.heard_attendance(report);
    if let Some(differs) = chats
        .attendance_of(report.chat)
        .and_then(purlis_core::attendance::Fact::mode_differs)
    {
        noticed.mode_differs(
            report.chat,
            ModeDiffers::of(differs, chats.harness(report.chat)),
        );
    }
}

/// **What chat `asked.chat`'s Notice shows of its runner's report `asked`** (#9736), under the
/// persona whose tools the chat runs with by the app's own record of it, `record`
/// ([`crate::chats::ChatPersona::grants`]), never the one it was started as: a chat narrowed to
/// another persona's grants is refused by that persona's tools, and a line under the persona it
/// was started as would give a tool to every chat of that one. `None` where the app has no such
/// chat open, the chat runs with no persona's grants, or the report names any other persona: then
/// no Notice is drawn. `file` is the project's settings file; `usable` says whether the persona
/// may use a vault here ([`purlis_core::settings::declaring::declaring`]).
pub fn undeclared_shown(
    record: Option<crate::chats::ChatPersona>,
    asked: &purlis_core::hookwire::UndeclaredProgram,
    file: &str,
    usable: &dyn Fn(&str, &str) -> bool,
) -> Option<UndeclaredProgram> {
    let persona = record?.grants.filter(|grants| *grants == asked.persona)?;
    let declaring = purlis_core::settings::declaring::declaring(&persona, asked, &|vault| {
        usable(&persona, vault)
    });
    Some(UndeclaredProgram {
        persona,
        program: declaring.program,
        line: declaring.line,
        table: declaring.table,
        file: file.to_owned(),
        dropped: declaring.dropped,
        waits_for_the_allow: false,
        refused_here: false,
    })
}

/// **A runner's report that it refused chat `asked.chat` a run of an undeclared program**
/// (#9736): told to the chat's pane as [`Noticed::undeclared`], where the report names the
/// persona the app's record has the chat run as ([`undeclared_shown`]). The line came from the
/// chat's own host: [`crate::hooks::Relayed`] refused it otherwise.
pub fn undeclared_heard(held: &Held, asked: &purlis_core::hookwire::UndeclaredProgram) {
    if !held.noticed().undeclared_due(asked.chat) {
        return;
    }
    let file = purlis_core::settings::Which::Shared.file_at(held.root());
    // As a run of the persona's would be judged here: the registry and your own grant.
    let usable = |persona: &str, vault: &str| {
        let ctx =
            purlis_core::secrets::Ctx::new(held.root(), purlis_core::secrets::Env::from_process());
        purlis_core::secrets::brokered::authorise(&ctx, Some(persona), vault).is_ok()
    };
    match undeclared_shown(held.chats().persona_of(asked.chat), asked, file, &usable) {
        Some(shown) => {
            // A runner whose clone has not pulled the line yet still says undeclared (#10050).
            // One armed here already was refused there all the same: the plain Notice says it.
            let stands = shown.program.as_deref().map(|program| {
                purlis_core::settings::declaring::standing(held.root(), &shown.persona, program)
            });
            let shown = stands
                .and_then(|stands| shown.clone().standing(stands))
                .unwrap_or(shown);
            held.noticed().undeclared(asked.chat, shown);
        }
        None => tracing::warn!(
            "purlis: chat {}'s runner reported an undeclared run for a persona it does not run \
             as, or for no open chat; nothing is shown",
            asked.chat
        ),
    }
}

/// Chat `chat` ran `command`, which `failed` or not.
pub fn ran(held: &Held, chat: u32, command: &str, failed: bool) {
    held.noticed().ran(chat, command, failed);
    // And toward a loop, which pauses it (#6015).
    crate::pausing::ran(held, chat, command, failed);
}

/// What each chat of a project last told: Stuck? and work left behind.
#[tauri::command]
#[specta::specta]
pub fn chats_noticed(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<ChatNoticed>, String> {
    Ok(planes.held(&plane)?.noticed().all())
}

/// **"It's fine"**: chat `session` is not stuck until it changes state.
#[tauri::command]
#[specta::specta]
pub fn stuck_fine(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.noticed().fine(session);
    Ok(())
}

#[cfg(test)]
mod tests;
