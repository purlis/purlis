// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Usage data on a computer** (#10706, spec #10702; ADR 0083 as amended 2026-12-27): what the
//! desktop hands [`purlis_usage_data`], the crate that decides what is kept and what leaves.
//!
//! - **Its folder** is [`DIR`], its own in purlis's machine directory, so its files are Machine,
//!   device-bound (ADR 0069), and a chat's sandbox neither reads nor writes anything in it, a file
//!   being written included (`sandbox::denied`). The answer is the machine's, never a project's.
//! - **Every send is in the network log** under a feature of its own, as a third party's:
//!   [`send_due`] is the desktop's one way to send, and lists what its carrier did. What cannot
//!   be listed is not sent. No chat reads the log, which says when this machine sent.
//! - **What had already happened at the yes** ([`passed`]) is read from what purlis keeps of its
//!   own projects, and errs towards "it had": a milestone wrongly passed is not sent. It is read
//!   again only after a time purlis was not recording (#10957).
//! - **A purlis that does not record says so** by ending the watch ([`not_followed`]). One too old to
//!   know that still leaves a mark (`marks`): every build notes when it opened a project, and
//!   nothing but pairing a phone is reached without one.
//! - **A chat that is really answered** is [`answered`]'s to tell, from its own harness's hook.
//! - **A setup step that was blocked** (#10710) is told by the function that refused it
//!   ([`step_was_blocked`]), with a reason of the fixed list and never the refusal's words. Only
//!   the window's process hears of one ([`telling_of_blocked_steps`]).
//! - **What is used** (#10711) is told by the app where it happens, by [`used`] and [`agent`], and
//!   counted by [`purlis_usage_data`] on the day it happened.
//!
//! **Only a build in a release's profile that was given a key as it was made has a recipient**
//! ([`this_build`], #10712), and the release workflow alone holds one. In any other no yes can be
//! given, and nothing is kept or sent. Who receives it is built in: no setting, file, argument or
//! variable read at run time names another.
//!
//! **A device of the purlis team's own** is marked by a file a maintainer makes ([`INTERNAL_FILE`]).
//!
//! **The window's alone.** The app calls this from two commands on `ui::WINDOW_ONLY` and from its
//! own hook listener. The `purlis` binary, which is also a chat's tools, names it nowhere
//! (`tests/it/usage_data_is_answered_in_the_window_alone.rs`).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use jiff::Timestamp;
#[cfg(feature = "test-support")]
pub use purlis_usage_data::recording;
pub use purlis_usage_data::{
    About, Agent, AgentReason, Agreed, Answer, Blocked, Build, Carried, Carrier, Channel,
    CreateProjectReason, Deleted, Device, Event, Fact, Feature, GetProjectReason, GitReason,
    Happened, LOOK_EVERY, LocalProjectReason, Milestone, NotKept, Os, Outcome, Recipient, Request,
    SENT_FILE, Screen, Sends, Sent, SignInReason, Standing, StartChatReason, Stuck, Terms, Thing,
    UsageData, Used,
};

use purlis_usage_data::Marks;
use purlis_usage_data::posthog::PostHog;

use crate::harness::Harness;
use crate::hookwire::Report;
use crate::machine::openings;
use crate::netlog;
use crate::state;

/// The folder Usage data is kept in, in purlis's machine directory, `0700` and holding nothing
/// else. No chat reads or writes anything in it.
pub const DIR: &str = "usage-data";

/// **Marks this device as one of the purlis team's own**, by being a file of this name in [`DIR`]:
/// its events say so, and can be left out of what is counted. Made by hand (`docs/updating.md`); it
/// has no control in the window, and is no answer.
pub const INTERNAL_FILE: &str = "internal-device";

/// A device purlis has been on for longer than this may have had a chat in a project it has since
/// forgotten.
const NEW_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// A build that can send: its recipient, and what carries a request there.
pub struct Sending {
    pub build: Build,
    pub carrier: Box<dyn Carrier + Send>,
}

/// The key this build was given as it was compiled: `release.yml` gives one to the app it releases,
/// and nothing else does. `purlis-usage-data`'s build script refuses one while the privacy notice is
/// unfinished.
const KEY: Option<&str> = option_env!("PURLIS_USAGE_DATA_KEY");

/// Whether this build is a test's, which sends nothing whatever it was given. No shipped build has
/// either feature (`no_release_build_turns_on_the_test_fence`).
const IS_A_TESTS: bool = cfg!(any(test, feature = "fenced", feature = "test-support"));

/// **What this build sends to and by**: nothing, unless it was made in a release's profile, stable or
/// dev, and given a key.
pub fn this_build() -> Option<Sending> {
    made_with(KEY, about(), IS_A_TESTS)
}

/// What a build given `key` sends to and by, where `about` is what it says of itself.
fn made_with(key: Option<&str>, about: Option<About>, is_a_tests: bool) -> Option<Sending> {
    if is_a_tests {
        return None;
    }
    Some(Sending {
        build: Build {
            recipient: Arc::new(PostHog::with_key(key?)?),
            about: about?,
        },
        carrier: Box::new(Https::default()),
    })
}

/// purlis's own HTTPS client, as the Report intake's is. [`send_due`] lists what it did.
#[derive(Default)]
struct Https {
    client: crate::httpspost::Client,
}

impl Carrier for Https {
    fn carry(&self, request: &Request) -> Carried {
        let Request { url, headers, body } = request;
        match self.client.post(url, headers, body.as_bytes()) {
            Ok(status) => Carried::Answered(status),
            Err(why) => {
                tracing::info!("purlis: a send of Usage data had no answer: {why}");
                Carried::NoAnswer
            }
        }
    }
}

/// What each event says of this purlis, or none for a build in neither of a release's profiles, which
/// never sends.
pub fn about() -> Option<About> {
    let channel = match crate::adopt::build_profile() {
        "release" => Channel::Stable,
        "dev-release" => Channel::Dev,
        _ => return None,
    };
    Some(About {
        version: crate::adopt::release_version().parse().ok()?,
        channel,
        os: match std::env::consts::OS {
            "macos" => Os::Macos,
            "linux" => Os::Linux,
            "windows" => Os::Windows,
            _ => return None,
        },
        os_version: os_main_version(),
        device: Device::Computer,
        // The device's to say, as it is opened.
        internal: false,
    })
}

/// macOS's main version, or the Linux kernel's.
fn os_main_version() -> Option<u16> {
    if cfg!(target_os = "macos") {
        let said =
            std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?;
        let (_, after) = said.split_once("<key>ProductVersion</key>")?;
        main_number(after.split_once("<string>")?.1)
    } else if cfg!(target_os = "linux") {
        main_number(&std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?)
    } else {
        None
    }
}

/// The number `version` starts with.
fn main_number(version: &str) -> Option<u16> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// Usage data as this machine keeps it under `config_root`, for `build`, where `do_not_track` is
/// whether `DO_NOT_TRACK` is set ([`crate::updates::opted_out_here`]).
pub fn open(config_root: &Path, build: Option<Build>, do_not_track: bool) -> io::Result<UsageData> {
    crate::machine::supported()?;
    let dir = crate::machine::private_dir(config_root)?.join(DIR);
    crate::machine::tightened(&dir)?;
    let internal = dir
        .join(INTERNAL_FILE)
        .symlink_metadata()
        .is_ok_and(|found| found.is_file());
    let build = build.map(|mut build| {
        build.about.internal = internal;
        build
    });
    Ok(UsageData::at(
        dir,
        purlis_usage_data::Host {
            build,
            do_not_track,
            random: Box::new(random),
        },
    ))
}

/// What `build` would send after `day_before`, a day that is over, and `today`: made by the code
/// that makes a real send ([`purlis_usage_data::sample`]).
pub fn sample(
    build: &Build,
    day_before: &[Fact],
    today: &[Fact],
    now: Timestamp,
) -> io::Result<String> {
    purlis_usage_data::sample(build, Box::new(random), day_before, today, now)
}

/// 128 bits from the operating system.
fn random() -> io::Result<u128> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|why| io::Error::other(why.to_string()))?;
    Ok(u128::from_be_bytes(bytes))
}

/// **The person's answer, kept.** A yes notes what has already happened on this machine. A no
/// answers what it deleted ([`UsageData::say_no`]); a yes deletes nothing.
pub fn answer(
    data: &UsageData,
    config_root: &Path,
    yes: bool,
    now: Timestamp,
) -> Result<Deleted, NotKept> {
    let _one_at_a_time = lock_answering();
    // Odd while it is being given: what is told meanwhile may be neither passed nor under this yes.
    count_an_answer(config_root);
    let answered = if yes {
        // Found first: what is made while `passed` looks is then known to be later.
        let there = marks(config_root).unwrap_or_default().there;
        data.say_yes_after(&passed(config_root, now), &there, now)
            .map(|()| Deleted::default())
    } else {
        data.say_no(now).map_err(NotKept::from)
    };
    count_an_answer(config_root);
    answered
}

/// Held while an answer is being given.
static ANSWERING: Mutex<()> = Mutex::new(());

fn lock_answering() -> MutexGuard<'static, ()> {
    ANSWERING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Twice for each answer the person gave, by the folder it is kept under: a fact told before the last
/// one is not that one's. Odd while one is being given.
static ANSWERS: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

fn lock_answers() -> MutexGuard<'static, BTreeMap<PathBuf, u64>> {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn count_an_answer(config_root: &Path) {
    *lock_answers().entry(config_root.to_path_buf()).or_default() += 1;
}

fn answers_under(config_root: &Path) -> u64 {
    lock_answers().get(config_root).copied().unwrap_or_default()
}

/// **The marks of use on this machine** (#10957): when each project it remembers was last opened,
/// which every build notes, and whether one was taken off the list. None where they cannot be read.
fn marks(config_root: &Path) -> Option<Marks> {
    openings::openings(config_root).map(|openings| Marks {
        there: openings.there,
        ours: openings.ours,
    })
}

/// **The milestones that have already happened here**, as far as the projects this machine
/// remembers can say.
///
/// A chat counts as answered once any was ever started, and a store or a project that cannot be
/// read counts as one with chats. So does a project the person took off the list, and a device more
/// than a day old. Someone who has used purlis for months never looks new, and the cost is a
/// milestone not told: of a person who said yes days after they installed purlis, or between starting
/// a chat and its answer, or who used purlis for a while without recording ([`follow`]).
///
/// The other milestones are taken the same way (#10710): a project this machine remembers was
/// opened, a chat that may have been answered was started, and a task's record says it was
/// dispatched. **A phone needs no such guess**: the file its record is in is made with the first
/// pairing and never taken away.
pub fn passed(config_root: &Path, now: Timestamp) -> Vec<Milestone> {
    let machine = crate::machine::read(config_root);
    let cannot_tell = machine.unreadable.is_some()
        || machine.store.forgot_a_project
        || openings::hides_a_project(&machine)
        // The next write replaces such a store, and keeps what it was beside the new one.
        || crate::machine::dir(config_root)
            .join(crate::machine::UNREAD)
            .symlink_metadata()
            .is_ok()
        || machine.store.device.as_ref().is_some_and(|device| {
            let age = i128::from(now.as_second()) - i128::from(device.created);
            age > i128::from(NEW_FOR.as_secs())
        });
    let in_any = |may_have: fn(&Path) -> bool| {
        cannot_tell
            || machine
                .store
                .recents
                .iter()
                .any(|recent| may_have(&recent.plane))
    };
    let had_a_chat = in_any(may_have_had_a_chat);
    [
        (Milestone::FirstProjectOpened, in_any(|_| true)),
        (Milestone::FirstChatStarted, had_a_chat),
        (Milestone::FirstChatAnswered, had_a_chat),
        (
            Milestone::FirstTaskDispatched,
            in_any(may_have_dispatched_a_task),
        ),
        (Milestone::PhonePaired, had_a_phone(config_root)),
    ]
    .into_iter()
    .filter_map(|(milestone, had)| had.then_some(milestone))
    .collect()
}

/// Whether a phone was ever paired: the file stays once the last one is removed.
fn had_a_phone(config_root: &Path) -> bool {
    crate::machine::dir(config_root)
        .join(crate::machine::PHONES_FILE)
        .symlink_metadata()
        .is_ok()
}

/// Whether the project at `plane` ever dealt a chat its number, or cannot be asked.
fn may_have_had_a_chat(plane: &Path) -> bool {
    match crate::reopen::read_strictly(plane) {
        Ok(Some(record)) => record.dealt > 0 || !record.chats.is_empty(),
        Ok(None) => !plane.is_dir(),
        Err(_) => true,
    }
}

/// Whether a chat of the project at `plane` ever gave another a task, or it cannot be asked.
fn may_have_dispatched_a_task(plane: &Path) -> bool {
    !plane.is_dir() || crate::dispatchrecord::may_hold_a_task(plane)
}

/// **What `report` says happened, if a chat was answered**: its own harness ended a turn, under
/// the conversation the app holds for the chat now (`conversation`).
///
/// A turn an error ended is no answer, and neither is a helper's end, nor what a harness nested in
/// the chat says of itself.
pub fn answered(report: &Report, conversation: Option<&str>) -> Option<Fact> {
    (report.event == state::Event::Stop && report.is_the_chats_own(conversation))
        .then_some(Fact::milestone(Milestone::FirstChatAnswered))
}

/// **A main feature was used on what `id` names** (#10711). Only a digest of the id is kept, on this
/// device and until its day is over: it tells one thing from another and says nothing of either.
pub fn used(feature: Feature, id: &str) -> Fact {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(id.as_bytes());
    let first = digest.first_chunk().expect("a digest has 32 bytes");
    Fact::Used(Used::Feature(feature, Thing(u64::from_be_bytes(*first))))
}

/// The agent `harness` is, as far as it is told: none is one purlis does not ship.
pub fn agent(harness: Option<Harness>) -> Agent {
    match harness {
        Some(Harness::ClaudeCode) => Agent::ClaudeCode,
        Some(Harness::Codex) => Agent::Codex,
        Some(Harness::Opencode) => Agent::Opencode,
        None => Agent::Other,
    }
}

/// **Sends what is due**, if anything is, and lists it in the network log. What could not be
/// listed is not sent, and waits for another day. Its line is written once an answer came or
/// did not, as every call's is.
pub fn send_due(
    data: &UsageData,
    carrier: &dyn Carrier,
    now: Timestamp,
) -> io::Result<Option<Outcome>> {
    data.send_due(&Listed(carrier), now)
}

/// A carrier whose every request is a line of the network log.
struct Listed<'a>(&'a dyn Carrier);

impl Carrier for Listed<'_> {
    fn carry(&self, request: &Request) -> Carried {
        let uri = request.url.parse::<http::Uri>().ok();
        let host = uri.as_ref().and_then(netlog::host_of);
        let (Some(uri), Some(host), true) = (uri, host, netlog::can_list()) else {
            tracing::warn!(
                "purlis: Usage data was not sent: it could not be listed in the network log"
            );
            return Carried::NotSent;
        };
        let started = Instant::now();
        let carried = self.0.carry(request);
        let status = match carried {
            Carried::Answered(status) => Some(status),
            Carried::NoAnswer => None,
            Carried::NotSent => return carried,
        };
        netlog::record(netlog::Call {
            feature: netlog::Feature::UsageData,
            via: netlog::Via::Https,
            host: &host,
            method: "POST",
            path: uri.path(),
            status,
            answered: status.is_some(),
            took: started.elapsed(),
        });
        carried
    }
}

/// Takes a fact, at once: nothing that tells one waits on a file or the network.
pub type Teller = Arc<dyn Fn(Fact) + Send + Sync>;

/// The teller of a purlis with nowhere to keep anything.
pub fn to_no_one() -> Teller {
    Arc::new(|_| {})
}

/// **The teller of a build that sends nothing**: it keeps nothing, and ends what a build that records
/// watches (#10957), as it starts and at each milestone it is told, since both may run at once. On a
/// thread of its own, which waits for facts and does nothing else.
pub fn not_followed(config_root: &Path) -> Teller {
    let (tell, hear) = mpsc::channel::<()>();
    let host = purlis_usage_data::Host {
        build: None,
        do_not_track: false,
        random: Box::new(random),
    };
    // No folder is made for it: where there is none, nothing is watched.
    let data = UsageData::at(crate::machine::dir(config_root).join(DIR), host);
    let started = std::thread::Builder::new()
        .name("usage-data".into())
        .spawn(move || {
            said(data.stop_watching());
            for () in hear {
                said(data.stop_watching());
            }
        });
    if let Err(why) = started {
        tracing::warn!("purlis: what Usage data watches was not ended: {why}");
        return to_no_one();
    }
    Arc::new(move |fact| {
        if matches!(fact, Fact::Milestone { .. }) {
            let _ = tell.send(());
        }
    })
}

/// Who hears of each setup step that was blocked.
static TOLD_OF_BLOCKED: OnceLock<Teller> = OnceLock::new();

/// **Tells `told` each setup step that is blocked in this process** (#10710). The window's to
/// call, once: the `purlis` binary, a session host and a runner never do, so what is refused there
/// is told to no one.
pub fn telling_of_blocked_steps(told: Teller) {
    let _ = TOLD_OF_BLOCKED.set(told);
}

/// **A step of setting up was blocked**, told by what refused it. Whether it is kept, once and
/// only while the person sets up, is [`purlis_usage_data`]'s to say.
pub(crate) fn step_was_blocked(blocked: Blocked) {
    #[cfg(any(test, feature = "test-support"))]
    BLOCKED_HERE.with(|here| here.borrow_mut().push(blocked));
    if let Some(told) = TOLD_OF_BLOCKED.get() {
        told(Fact::SetupBlocked(blocked));
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static BLOCKED_HERE: std::cell::RefCell<Vec<Blocked>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The steps blocked on this thread since this was last asked, for a test.
#[cfg(any(test, feature = "test-support"))]
pub fn blocked_on_this_thread() -> Vec<Blocked> {
    BLOCKED_HERE.with(std::cell::RefCell::take)
}

/// A refusal on its way to the person: what it says, and the reason Usage data may give for it.
/// One made of its words alone is a reason purlis does not recognise.
#[derive(Debug)]
pub(crate) struct Refusal<R> {
    pub(crate) reason: R,
    pub(crate) said: String,
}

impl From<String> for Refusal<Option<StartChatReason>> {
    fn from(said: String) -> Self {
        let reason = Some(StartChatReason::Other);
        Self { reason, said }
    }
}

impl From<String> for Refusal<Option<SignInReason>> {
    fn from(said: String) -> Self {
        let reason = Some(SignInReason::Other);
        Self { reason, said }
    }
}

impl From<String> for Refusal<CreateProjectReason> {
    fn from(said: String) -> Self {
        let reason = CreateProjectReason::Other;
        Self { reason, said }
    }
}

/// **Keeps and sends on a thread of its own**, looking for a due send every `every`, for as long
/// as a teller is held. Quitting waits for none of it: what was not kept is lost, and what was not
/// sent waits for the next launch. A failure is a line in the diagnostic log and nothing more.
///
/// **After a time purlis was not recording, what may have happened in it is noted first**
/// ([`passed`]), where a yes stands: a first answer under `DO_NOT_TRACK` is not told later as the
/// first. Until that is known no fact is kept. Without such a time nothing is judged, and a milestone
/// is told whenever it first happens (#10957). Each look asks again, for another purlis that ran
/// beside this one, and so does each project opened (`machine::openings`), so that the next purlis
/// knows it was recorded. A phone is paired without opening one, and leaves a file that stays: that
/// one is asked for at every look.
///
/// **A fact is only kept: a send leaves at a look**, and those keep their own times. Else a send that
/// is due would leave as a chat is answered, and say when that was.
///
/// **A fact waits here while a send is on its way**, and one told before the person's last answer is
/// dropped: a no and a new yes meanwhile do not make it theirs. It keeps the time it was told at, so
/// one that waited over midnight is not counted on the day after.
pub fn follow(
    data: UsageData,
    config_root: &Path,
    carrier: Box<dyn Carrier + Send>,
    every: Duration,
) -> Teller {
    let (tell, hear) = mpsc::channel::<Heard>();
    let tell = Arc::new(tell);
    let config_root = config_root.to_path_buf();
    let told_under = config_root.clone();
    let started = std::thread::Builder::new()
        .name("usage-data".into())
        .spawn(move || {
            // Whether what may have happened is known. No fact is kept until it is.
            let mut noted = false;
            let judge = || {
                let done = keep_watch(&data, &config_root, Timestamp::now());
                let known = done.is_ok();
                said(done);
                known
            };
            let mut had_paired = had_a_phone(&config_root);
            let mut look_at = Instant::now();
            loop {
                if look_at <= Instant::now() {
                    // There at the look before too: a pairing of this purlis's own was told by now.
                    if had_paired {
                        said(data.note_passed(&[Milestone::PhonePaired], Timestamp::now()));
                    }
                    had_paired = had_a_phone(&config_root);
                    noted = judge();
                    said(send_due(&data, &*carrier, Timestamp::now()));
                    look_at = Instant::now() + every;
                }
                match hear.recv_timeout(look_at.saturating_duration_since(Instant::now())) {
                    Ok(Heard::Opened) => noted = judge(),
                    Ok(Heard::Told(fact, answers, at))
                        if noted && answers % 2 == 0 && answers == answers_under(&config_root) =>
                    {
                        said(data.record(fact, at));
                    }
                    // It happened, and is not kept: whether the next is the first is judged, once
                    // an answer that is being given is.
                    Ok(Heard::Told(Fact::Milestone { .. }, ..)) => {
                        let _answered = lock_answering();
                        said(data.stop_watching());
                        noted = judge();
                    }
                    Ok(Heard::Told(..)) => {}
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
    if let Err(why) = started {
        tracing::warn!("purlis: Usage data is not kept or sent: {why}");
        return not_followed(&told_under);
    }
    // Not held by it: the thread ends with the teller.
    let opened = Arc::downgrade(&tell);
    openings::listen(&told_under, move || {
        opened
            .upgrade()
            .is_some_and(|tell| tell.send(Heard::Opened).is_ok())
    });
    Arc::new(move |fact| {
        let _ = tell.send(Heard::Told(
            fact,
            answers_under(&told_under),
            Timestamp::now(),
        ));
    })
}

/// What the thread of [`follow`] waits for.
enum Heard {
    /// This process wrote that it opened a project, or took one off the list.
    Opened,
    /// A fact, how often the person had answered as it was told, and when that was.
    Told(Fact, u64, Timestamp),
}

/// Notes what has [`passed`] where there was a gap: nothing is read of any project where there was
/// none, or where no yes stands.
fn keep_watch(data: &UsageData, config_root: &Path, now: Timestamp) -> io::Result<()> {
    let marks = marks(config_root);
    data.keep_watch(marks.as_ref(), || passed(config_root, now), now)
}

fn said<T>(done: io::Result<T>) {
    if let Err(why) = done {
        tracing::warn!("purlis: Usage data was not kept or sent: {why}");
    }
}

#[cfg(test)]
mod tests;
