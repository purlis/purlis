// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A project's chats run in the session host, and nowhere else (#1998, #2004, #2005).
//!
//! **There is one way of running a chat**: in the session host the window started
//! ([`HostedSessions`]). The start-time switch that ran them in the window's own process was
//! deleted with that path (#2005, spec #1974). With no host of the window's own, the window runs
//! no chats and says why: there is no fallback to the window's own process (ADR 0068, Ruled 3).
//!
//! **Above the seam nothing changes.** The window composes a chat's start as it always has (its
//! sandbox, its hooks, its `PATH`), and hands the host that start as its [`Launch`];
//! the host composes the chat's environment from it with the same code the window's own path
//! runs (`purlis_core::chatspec`), against the environment the window started it with. The host
//! runs the program in a terminal of its own and the window draws it through a view, types into
//! it, resizes and stops it over the session protocol.
//!
//! **The host owns each project's hook channel** (#2000). It deals each chat's number, which the
//! window asks for before the start so the board knows the chat before its first hook; it binds
//! the project's hook socket, issues each chat its token as it starts it, and admits each line
//! as the window did. Every line it admits comes to the window on the link and is heard with the
//! window's own hearing ([`crate::hooks::Relayed`]), so the board, Needs you and the asks move
//! as before; the reply goes back the same way. The token never reaches the window.
//!
//! **The host keeps each project's board** (#2194). As the window holds a project it takes the
//! host's board whole, and tells the host each move it makes on its own from then on, so the
//! host's board outlives the window and a window that holds the project again reads every chat's
//! state and Needs you as the host kept them.
//!
//! **The host holds each chat's confinement** (#1999, `crate::hostedconfinement`): the window
//! plans a chat's egress proxy from the sandbox it compiled, and the host starts and holds it,
//! so it outlives the window's link.
//!
//! **The kill switch is the host's too** (#2001, ADR 0071): the window's switch reaches it over
//! the same link ([`Connection`] is its [`crate::killswitch::Authority`]), so a stop ends every
//! program the host runs and holds across the host's restart, and only the window re-arms.
//!
//! **The event log is the host's too** (#2003): the window opens none, and hands the host each
//! write it decides ([`record_in_the_host`]); what its hooks' hearing would write of a line goes
//! back with the line's reply. The host keeps what a program's end leaves, window or no window.
//!
//! **A link for each project root.** The window's own link to its host carries the kill switch
//! and the event log's writes; each project root the window opens is held on a link of its own
//! ([`Connection::of_project`]), which carries that root's chats, its browsers and its saving:
//! their views, word that a program ended, its hooks' lines and what each look of its auto-save
//! did. The host knows a project by its stable id, which every clone of it shares, and tells two
//! clones apart by the link that holds each (#2178).
//!
//! **The host saves the project too** (#2002): the window asks it to as the project opens
//! ([`HostedSessions`]'s `keep_saving`), and starts no auto-save of its own, so exactly one
//! saves it. What each look did comes back over the link, and the window reads its standing
//! again as it did when its own worker told it. A quit stops the host's saving before the
//! window's own save at quit runs; a window that is gone without a quit leaves it saving.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::engine::Size;
use purlis_core::pooldisk::RunnersPart;
use purlis_core::runners::{Roster, Whereabouts};
use purlis_core::runnertaint::Marked;
use purlis_session_protocol::link::{Acceptor, Link};
use purlis_session_protocol::session::{
    self, Answer, Client, Command, Events, Exit, GivenMasks, HeldProgram, Launch, ProgramKind,
    Pushed, StartProgram, Told, ViewKind,
};
use purlis_session_protocol::view::{Chunk, Opened, Reader, Viewer};

use purlis_core::hookwire::relay::{Heard, Replied, Reply};

use crate::hooks::Relayed;
use crate::host::{
    Ends, Named, Opening, Readiness, Reconnecting, SessionHost, Sink, Watching, Whole,
};
use crate::reconnecting::Reconnection;
use crate::sessions::{ENDED, STOPPED};

mod pooltrust;

/// The start-time switch of the migration (#1998, #2004), deleted with the window's own path
/// (#2005). It is never read to choose anything: a launch that still has it set logs once that
/// it is ignored (`where_chats_run`), for a person who set it as the way back.
pub const RETIRED_SWITCH: &str = "PURLIS_CHATS_IN_THE_HOST";

/// **What a launch makes of its planes** (#1998 to #2003):
/// every project's chats run in the host `connection` reaches, over a link of each root's own;
/// their hooks are heard through the host, which owns each project's hook channel, so nothing
/// in the window reports anywhere (#2000); and the host writes the event log, the window
/// handing it every write it decides (#2003). The app's launch and the upgrade test (#2004)
/// both build it here, so what the test upgrades to is what a person's purlis runs.
pub fn chats_in_the_host(
    planes: crate::planes::Planes,
    connection: &Arc<Connection>,
) -> crate::planes::Planes {
    let events = crate::hooks::Events::in_the_host({
        let connection = Arc::clone(connection);
        move |entry| record_in_the_host(&connection, &entry)
    });
    let connection = Arc::clone(connection);
    // Where each workspace's chats run, read from this machine's store as each starts (#2046).
    let pools_in = planes.pools_in();
    planes
        .recording_events(Some(events))
        .running_sessions_on(Arc::new(move |_reporting, root: &Path| {
            let here = Box::new(HostedSessions::new(Arc::clone(&connection), root))
                as Box<dyn SessionHost>;
            match &pools_in {
                Some(config) => Box::new(crate::routedsessions::RoutedSessions::of_the_project(
                    here,
                    &connection,
                    config,
                    root,
                )),
                None => here,
            }
        }))
        .hearing_hooks_through_the_host()
}

/// Why a chat whose profile hands it credentials is not started in the session host (#2036).
pub const NOT_HANDED_IN_THE_HOST: &str = "this chat's profile signs it in with credentials from \
     your vault, and purlis does not yet hand those over the link to the session host, so \
     nothing was started. Start it on a profile that signs in through its harness.";

/// Why the window's own launch of a harness is not sent to a runner (#2446): a runner composes
/// its harness chats, with the sandbox it compiles for itself (ADR 0068, amended for #2217).
pub const COMPOSED_ON_THE_RUNNER: &str = "a chat's harness on a runner is started by what the \
     chat is named, and the runner composes it; the window's own launch of it was not sent";

/// Why a person's opt-out of the sandbox is not sent to a runner (#2446): a runner starts its
/// chats in their sandbox, and takes an opt-out from no link but its own window's.
pub const SANDBOXED_ON_A_RUNNER: &str = "a chat on a runner starts in its sandbox, so this one \
     was not started without it; start it sandboxed there, or on this machine to run it without \
     the sandbox";

/// How long a start waits for the host's link to be ready, before it says why there is none.
const LINK_WITHIN: Duration = Duration::from_secs(30);

/// Every repository a runner holds, and what it could not look through (1.69, #4569).
pub(crate) type ReposHeld = (Vec<purlis_session_protocol::session::RepoHeld>, Vec<String>);

/// How long a command waits for the host's answer where no pool's limit is to hand: this
/// machine's own host. The default of a pool's "Longest wait for a runner's answer", never a
/// number of its own (#4470).
pub(crate) const ANSWER_WITHIN: Duration = purlis_core::poollimits::ANSWER_WAIT;

/// How much longer a request for a folder waits than any other answer (#10328): the runner may
/// first wait up to 20 seconds for a look at its disk and 5 for a closed program to end.
const LETS_GO_WITHIN: Duration = Duration::from_secs(30);

/// How long the window waits for its host's word of what a chat's prompt holds, the wait for the link
/// included (#10601). It asks more than once before it types the line for a phone's message, and the
/// host waits 30 seconds for all of that: past them the phone is told that it is not known whether
/// the message went in, and one sent again would go in twice.
const A_PROMPT_IS_SAID_WITHIN: Duration = Duration::from_secs(3);

/// What a command no host answered in time says.
const NOT_IN_TIME: &str = "the session host did not answer in time";

/// The names the host's two deadlines go by in the diagnostic log where they expire
/// ([`purlis_core::applog::expired`], FS-M1a #7893): its link's readiness, and its answer.
const HOST_LINK: &str = "the session host's link";
const HOST_ANSWER: &str = "the session host's answer";

/// **Who is open, as the host answered it** (H1.1): each chat it runs that has not ended, by its
/// own id, holds what it claimed; every chat, ended or not, stands in its folder until its tab
/// closes. The host names a chat only where its start did: one the window composed it names by
/// the window's id where `known` has it by its number (#8926). One neither names may have made
/// any claim whose chat is not open by its id, so each folder such a claim names is kept
/// (#8867).
fn who_is_open_in(
    chats: Vec<session::OpenChat>,
    known: impl Fn(u32) -> Option<String>,
) -> OpenChats {
    let chats: Vec<session::OpenChat> = chats
        .into_iter()
        .map(|chat| session::OpenChat {
            chat: chat.chat.or_else(|| known(chat.number)),
            ..chat
        })
        .collect();
    let running = || chats.iter().filter(|chat| !chat.ended);
    OpenChats {
        live: Some(
            running()
                .filter_map(|chat| {
                    Some(purlis_core::piececlaim::Live {
                        id: chat.chat.clone()?,
                        chat: Some(chat.number),
                        back: true,
                        // The host keeps no chat's title: only the window shows one.
                        title: None,
                    })
                })
                .collect(),
        ),
        stand_at: chats
            .iter()
            .filter_map(|chat| chat.cwd.as_deref().map(PathBuf::from))
            .collect(),
        unnamed: running().any(|chat| chat.chat.is_none()),
        unknown: false,
        unknown_why: None,
    }
}

/// What a call the host did not carry out comes to: the host's own refusal where it gave one,
/// else what went wrong on the link, in this window's words.
fn refusal_of(
    why: &purlis_session_protocol::session::CallError,
) -> purlis_session_protocol::session::Refusal {
    why.refusal()
        .cloned()
        .unwrap_or_else(|| purlis_session_protocol::session::Refusal {
            code: String::new(),
            why: why.to_string(),
            data: None,
        })
}

/// **How long a chat's close waits for the host on the thread that asked it** (#6227): the
/// window's, where `close_session` stays synchronous to keep its order with what was typed to
/// the chat. The host answers a close at once, before its program has ended, so this is only
/// ever reached by a host that is not answering, and a host that took [`ANSWER_WITHIN`] froze
/// the window, and the WebDriver inside it, for those 30 s. Past it the close is still waited
/// for, off that thread, and what it refuses is still said. The same second a turn in a chat's
/// lane waits for at most ([`crate::inputlanes::A_TURN_WAITS_AT_MOST`]).
pub(crate) const A_CLOSE_WAITS_AT_MOST: Duration = Duration::from_secs(1);

/// **A send the runner can resume** (#9355): its name, its bundle's SHA-256, and where in the
/// bundle this try starts.
pub(crate) struct Resumable {
    pub(crate) id: purlis_session_protocol::code::SendId,
    pub(crate) sha256: purlis_session_protocol::code::BundleSha256,
    /// None starts at the bundle's first byte.
    pub(crate) from: Option<u64>,
    /// What this try has moved, what the runner already held counted.
    pub(crate) moved: purlis_session_protocol::code::Moved,
    /// An earlier try moved bytes the runner will not use, so this one starts over.
    pub(crate) restarted: bool,
}

/// **What one try of a send of code is given of its send** (#9347, #9355).
pub(crate) struct ThisTry {
    /// The send's name, where the runner resumes one.
    pub(crate) named: Option<Resumable>,
    /// How much of the time all the send's tries share is left.
    pub(crate) left: Duration,
    /// Where it says how far it has got to the starts that wait on it (#10411), where any may.
    pub(crate) progress: Option<crate::runnercode::Progress>,
}

/// **What one send of code is held to** (spec #4275): the most bytes, the longest time, what the
/// host is told of them, and the limit a send that ran out of time hit. **A send that keeps moving
/// runs to its longest time; one where nothing moves for `stalls_after` ends there** (#3070), and
/// what has moved is counted in `moved` as it goes, for its start's step line.
struct SendHeld {
    most: u64,
    within: Duration,
    given: Option<session::CodeHeld>,
    late: Option<purlis_core::poollimits::LimitHit>,
    /// How long nothing may move before the send is given up as stalled.
    stalls_after: Duration,
    /// How long the host may take to open the code stream, where that is bounded: a start's
    /// send alone (#3070), whose host opens it as it is asked. A move waits its whole time.
    opens_within: Option<Duration>,
    /// The bytes of the bundle written on the code stream so far.
    moved: purlis_session_protocol::code::Moved,
    /// The bundle's bytes in all, as measured here before it goes.
    bytes: u64,
    /// Where in the bundle this send's first byte is: what the runner holds of it (#9355).
    from: u64,
    /// How long a Cancel that comes once every byte of the send has gone waits for the host's
    /// answer (#8527): the host has the whole send, and takes it whatever the window does.
    answered_after_a_cancel: Duration,
}

impl SendHeld {
    /// This send, held to at most `left` of the time all its tries share.
    fn within_at_most(mut self, left: Duration) -> SendHeld {
        if left < self.within {
            self.within = left;
            if let Some(given) = &mut self.given {
                given.within_secs = left.as_secs().max(1);
            }
        }
        self
    }

    /// This send, named so the runner can resume it (#9355), where the host is told of it.
    fn named(mut self, named: Option<Resumable>) -> SendHeld {
        if let (Some(named), Some(given)) = (named, &mut self.given) {
            given.send_id = Some(named.id);
            given.sha256 = Some(named.sha256);
            given.from = named.from;
            self.from = named.from.unwrap_or(0);
            named.moved.add(self.from);
            self.moved = named.moved;
        }
        self
    }

    /// This try, told to the starts that wait on its send (#10411).
    fn tells(&self, progress: Option<&crate::runnercode::Progress>) {
        if let Some(progress) = progress {
            progress.goes(&self.moved, self.bytes, self.within);
        }
    }

    /// A host's own bounds, which no limit moves: a moving chat's conversation.
    fn fixed(most: u64) -> SendHeld {
        SendHeld {
            most,
            within: purlis_host::TRANSFER_WITHIN,
            given: None,
            late: None,
            stalls_after: purlis_session_protocol::code::STALLS_AFTER,
            opens_within: None,
            moved: purlis_session_protocol::code::Moved::default(),
            bytes: 0,
            from: 0,
            answered_after_a_cancel: ANSWER_WITHIN,
        }
    }
}

/// **That every byte of a send has gone to the host** (#8527), set as the last byte goes, and how
/// long a Cancel after it waits for the host's answer.
struct AllGone {
    gone: Arc<AtomicBool>,
    answered_within: Duration,
}

impl AllGone {
    /// Whether every byte has gone.
    fn went(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }
}

/// Where this machine keeps bundles; nowhere in a test, which never writes the person's data.
fn kept_code_here() -> Option<PathBuf> {
    if cfg!(test) {
        None
    } else {
        purlis_core::codelink::kept::root_here()
    }
}

/// **How often a chat's start looks whether the person cancelled it** (#4264). A start has no limit
/// of its own: a busy host is still coming up, so it waits until the host answers, its link ends,
/// which is the host having failed, or the person cancels.
const LOOKS_FOR_A_CANCEL_EVERY: Duration = Duration::from_millis(100);

/// **How often a Probe's wait looks whether the person cancelled it** (#8288, PR 2).
const A_PROBE_LOOKS_EVERY: Duration = Duration::from_millis(250);

/// **The longest a Probe runs before it is stopped** (#8288, PR 2): its two calls take seconds,
/// and one whose forge does not answer must not hold a Try it for good. A Probe stopped for it
/// did not finish, which is never a pass.
const A_PROBE_RUNS_AT_MOST: Duration = Duration::from_secs(120);

/// **Whether a host of `version` reads a Probe's start** (#8288, PR 2): one before
/// [`purlis_session_protocol::probe::PROBES_FORGE`] cannot read its kind, so none is sent to it.
fn takes_a_probe(version: purlis_session_protocol::version::Version) -> bool {
    version >= purlis_session_protocol::probe::PROBES_FORGE
}

/// What a window's link and a start's dial wait: as long as the supervisor takes to say the host
/// is ready or gone, which it always comes to say.
const UNTIL_THE_HOST_SAYS: Duration = Duration::from_secs(24 * 60 * 60);

/// What a start the person cancelled says: never shown, since its dialog has closed.
pub(crate) const START_CANCELLED: &str = "the person cancelled this start";

/// **The person's Cancel ended a transfer of a start** (#8496).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cancelled {
    /// Before the host had all of it: it takes none of it. Said as [`START_CANCELLED`].
    Midway,
    /// Once every byte of a send had gone, and the host did not answer after the Cancel
    /// (#8527): the host has the whole send, so it may have taken it. `waited` is the pool's
    /// answer wait it ran out of, in its words, where it was a pool's.
    AfterItAllWent { waited: Option<String> },
}

impl From<Cancelled> for String {
    fn from(cancelled: Cancelled) -> Self {
        // That all of it went, and the runner may have taken it, is said once, by what it was
        // ([`NotSent::said_of`]), so these words say only why it did not land (#8679). The
        // pool's wait is told as why the runner did not answer, never chained on after another
        // colon: its own colon brings in its remedy.
        match cancelled {
            Cancelled::Midway => START_CANCELLED.to_owned(),
            Cancelled::AfterItAllWent { waited: None } => {
                format!("{START_CANCELLED}, and the runner did not answer in time")
            }
            Cancelled::AfterItAllWent {
                waited: Some(waited),
            } => format!("{START_CANCELLED}, and the runner did not answer, as {waited}"),
        }
    }
}

/// The code of a start that was cancelled, which is the window's own, never a host's.
const CANCELLED: &str = "cancelled";

/// The code of a start nobody could cancel that its runner did not answer within its pool's
/// answer wait (#4988): the window's own, never a host's. As with [`CANCELLED`], what the runner
/// answers after is the late answer's to settle.
const WAITED_OUT: &str = "waited-out";

/// What anything but a start waiting for it says while a start waits for its runner (#4415): it
/// waits on nothing, so the window's commands never wait on a runner coming back.
const THE_RUNNER_COMES_BACK: &str =
    "this project's runner is on its way back, so it is not held yet";

std::thread_local! {
    /// The person's Cancel of the start this thread runs, while one can be cancelled (#4264).
    static CANCEL: std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
    /// Whether this thread runs a dispatch's start, which holds no lock around it (#4415).
    static A_DISPATCHS_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether this thread runs a start whose asker was answered already and is told each stage,
    /// so it waits on a busy runner ([`waits_on_a_busy_runner`], #10245).
    static WAITS_ON_A_BUSY_RUNNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether this thread starts a short task, which purlis gives a fresh runner (#3818).
    static A_SHORT_TASK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **How long a start told as it moves waits for one answer of a runner that keeps its link**
/// (#10245), where its pool's answer wait is shorter: past the 3 minutes a runner gives a program
/// to start, so the runner's own answer comes first. A link that ends ends the wait at once.
pub(crate) const A_BUSY_RUNNER_HAS: Duration = Duration::from_secs(300);

/// Runs `start` as one nobody waits on a command for, whose asker is told each stage: a runner
/// too busy to answer in its pool's answer wait is waited on, for [`A_BUSY_RUNNER_HAS`], and the
/// start says it waits (`runner_busy`), rather than failing (#10245).
pub(crate) fn waits_on_a_busy_runner<T>(start: impl FnOnce() -> T) -> T {
    struct Forgets(bool);
    impl Drop for Forgets {
        fn drop(&mut self) {
            WAITS_ON_A_BUSY_RUNNER.set(self.0);
        }
    }
    let _forgets = Forgets(WAITS_ON_A_BUSY_RUNNER.replace(true));
    start()
}

/// **One answer's wait**, which a start told as it moves makes longer where the runner is busy
/// ([`waits_on_a_busy_runner`]): asked on each look whether it has run out.
struct Patience {
    until: Instant,
    waited: Duration,
    /// How much longer it may be made, once.
    more: Option<Duration>,
    /// How much longer the runner's making room may make it (#10752): what a runner takes at most.
    for_room: Duration,
    /// When it was last asked whether the runner makes room.
    looked: Instant,
    /// The step that says the start waits on a busy runner, while it does.
    busy: Option<purlis_session_protocol::steps::Step>,
}

impl Patience {
    /// For `within`, on this thread's start.
    fn new(within: Duration) -> Patience {
        Patience {
            until: Instant::now() + within,
            waited: within,
            more: WAITS_ON_A_BUSY_RUNNER
                .get()
                .then(|| A_BUSY_RUNNER_HAS.saturating_sub(within))
                .filter(|more| !more.is_zero()),
            for_room: purlis_host::MAKING_ROOM_WITHIN,
            looked: Instant::now(),
            busy: None,
        }
    }

    /// **The time since the last look is not counted where the runner `makes_room`** (#10752): it
    /// says that it works on this, and answers once it is done.
    fn looks(&mut self, makes_room: bool) {
        let since = self.looked.elapsed();
        self.looked += since;
        if makes_room {
            let more = since.min(self.for_room);
            self.for_room -= more;
            self.until += more;
            self.waited += more;
        }
    }

    /// Whether the wait has run out: the first time, a start told as it moves waits on instead.
    fn ran_out(&mut self) -> bool {
        if Instant::now() < self.until {
            return false;
        }
        let Some(more) = self.more.take() else {
            return true;
        };
        self.until += more;
        self.waited += more;
        self.busy = Some(purlis_session_protocol::steps::begin(
            purlis_session_protocol::steps::Name::RunnerBusy,
        ));
        false
    }

    /// The runner answered.
    fn answered(&mut self) {
        if let Some(busy) = self.busy.take() {
            busy.done();
        }
    }

    /// The wait was given up on.
    fn gave_up(&mut self) {
        if let Some(busy) = self.busy.take() {
            busy.gave_up();
        }
    }
}

/// **The step that says a pool's runner makes room on its disk** (#10752), while it says it does:
/// asked on each look of a send's wait or a start's.
#[derive(Default)]
struct MakingRoom(Option<purlis_session_protocol::steps::Step>);

impl MakingRoom {
    fn looks(&mut self, shared: &Shared) {
        use purlis_session_protocol::steps::{Name, begin};
        if !shared.runner_makes_room.load(Ordering::SeqCst) {
            self.ends();
        } else if self.0.is_none() {
            self.0 = Some(begin(Name::MakingRoom));
        }
    }

    fn ends(&mut self) {
        if let Some(step) = self.0.take() {
            step.done();
        }
    }
}

impl Drop for MakingRoom {
    fn drop(&mut self) {
        self.ends();
    }
}

/// Runs `start` as a short dispatched task's: a task, not a handoff, and not a long one (#3818).
pub(crate) fn a_short_task<T>(start: impl FnOnce() -> T) -> T {
    struct Forgets;
    impl Drop for Forgets {
        fn drop(&mut self) {
            A_SHORT_TASK.set(false);
        }
    }
    A_SHORT_TASK.set(true);
    let _forgets = Forgets;
    start()
}

/// Whether this thread starts a short dispatched task.
pub(crate) fn is_a_short_task() -> bool {
    A_SHORT_TASK.get()
}

/// Runs `start` as a dispatch's start: it waits for a runner on its way back as a person's does,
/// with no Cancel, for at most [`a_dispatchs_hold_within`] (#4415).
pub(crate) fn a_dispatchs_start<T>(start: impl FnOnce() -> T) -> T {
    struct Forgets;
    impl Drop for Forgets {
        fn drop(&mut self) {
            A_DISPATCHS_START.set(false);
        }
    }
    A_DISPATCHS_START.set(true);
    let _forgets = Forgets;
    start()
}

/// Whether this thread's start may wait for a runner on its way back: the person's, and a
/// dispatch's. Any other may run under a lock window commands wait on.
fn waits_for_its_runner() -> bool {
    can_be_cancelled() || A_DISPATCHS_START.get()
}

/// Runs `start` with `cancel` able to cancel it: a start from the person's dialog.
pub(crate) fn cancelled_by<T>(
    cancel: Arc<std::sync::atomic::AtomicBool>,
    start: impl FnOnce() -> T,
) -> T {
    struct Forgets;
    impl Drop for Forgets {
        fn drop(&mut self) {
            CANCEL.with_borrow_mut(|held| *held = None);
        }
    }
    CANCEL.with_borrow_mut(|held| *held = Some(cancel));
    let _forgets = Forgets;
    start()
}

/// Whether this thread runs a start its person can cancel: only such a start waits without limit,
/// since nothing else can end its wait.
fn can_be_cancelled() -> bool {
    CANCEL.with_borrow(Option::is_some)
}

/// The starts each project's window has running that its person can cancel, by the project's root.
static CANCELS: std::sync::LazyLock<
    Mutex<HashMap<PathBuf, Vec<std::sync::Weak<std::sync::atomic::AtomicBool>>>>,
> = std::sync::LazyLock::new(Mutex::default);

/// A new start the window's person can cancel, in the project at `root`.
pub(crate) fn a_cancellable_start(root: &Path) -> Arc<std::sync::atomic::AtomicBool> {
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut starts = lock(&CANCELS);
    let of_it = starts.entry(root.to_path_buf()).or_default();
    of_it.retain(|one| one.strong_count() > 0);
    of_it.push(Arc::downgrade(&cancel));
    cancel
}

/// **The person pressed Cancel on a start in the project at `root`** (#4264).
pub(crate) fn cancel_starts(root: &Path) {
    if let Some(starts) = lock(&CANCELS).remove(root) {
        for start in starts.iter().filter_map(std::sync::Weak::upgrade) {
            start.store(true, Ordering::SeqCst);
        }
    }
}

fn was_cancelled() -> bool {
    CANCEL.with_borrow(|held| held.as_ref().is_some_and(|one| one.load(Ordering::SeqCst)))
}

/// How a chat whose program ended with its session host is said to have ended: by the hang-up
/// its terminal's close gives it (#2007).
pub const ENDED_WITH_THE_HOST: &str = "Hangup";

/// The signal a host said a program ended by. It is free text from the host, and
/// [`ITS_RUNNER_WENT`] is the window's word alone, so a host saying it says something else.
fn a_hosts_signal(signal: String) -> String {
    if signal == ITS_RUNNER_WENT || signal == ITS_RUNNER_LEFT_BEHIND {
        format!("{signal} (as its host said)")
    } else {
        signal
    }
}

/// What is told of a chat that already ended with its host when its runner then goes for good
/// (#4421): its program did not end again, and whoever hears this only learns the second part.
pub const ITS_RUNNER_WENT: &str = "RunnerGone";

/// [`ITS_RUNNER_WENT`], for a runner purlis **left behind on another Docker engine** (#8473): its
/// home, with the chat's conversation, is still there, though purlis never links to it again.
pub const ITS_RUNNER_LEFT_BEHIND: &str = "RunnerLeftBehind";

/// What a view is written before the screen of its next epoch: a full reset, so a pane drawn
/// from a fresh snapshot after its view fell behind starts from blank, as the snapshot assumes.
const RESET: &str = "\x1bc";

/// **Writes `entry` in the event log the session host holds** (#2003), once the link is ready:
/// `Ok` once the host has written it durably, or why it did not. What the window's
/// [`crate::hooks::Events`] hands every write it decides to while chats run in the host.
pub fn record_in_the_host(
    connection: &Connection,
    entry: &purlis_core::eventlog::Entry,
) -> Result<(), String> {
    let link = connection.wait(LINK_WITHIN)?;
    for entry in as_the_host_reads(entry, link.version()) {
        let entry = serde_json::to_value(&entry)
            .map_err(|why| format!("the write could not be put in words for the host: {why}"))?;
        match link.call(Command::Record { entry })? {
            Answer::Done => {}
            other => return Err(format!("the session host answered a write with {other:?}")),
        }
    }
    Ok(())
}

/// The session protocol version whose host holds a start's trust event with its held run and
/// is told a held start was taken back (#2252).
const HOLDS_TRUST_WITH_A_RUN: purlis_session_protocol::version::Version =
    purlis_session_protocol::version::Version { major: 1, minor: 9 };

/// What `entry` is sent as, in order, to a host that agreed on `version`. A host before
/// [`HOLDS_TRUST_WITH_A_RUN`] is sent a held start's trust event on its own, before the start's
/// `Begin`, as every start's was, and is not told a start was taken back.
pub(crate) fn as_the_host_reads(
    entry: &purlis_core::eventlog::Entry,
    version: purlis_session_protocol::version::Version,
) -> Vec<purlis_core::eventlog::Entry> {
    use purlis_core::eventlog::Entry;
    if version >= HOLDS_TRUST_WITH_A_RUN {
        return vec![entry.clone()];
    }
    match entry {
        Entry::Begin {
            trust: Some(trust),
            chat,
            run,
            ..
        } => {
            let mut begin = entry.clone();
            if let Entry::Begin { trust, .. } = &mut begin {
                *trust = None;
            }
            vec![
                Entry::Trust {
                    chat: chat.clone(),
                    run: run.clone(),
                    kind: trust.kind().to_owned(),
                    body: trust.body().clone(),
                },
                begin,
            ]
        }
        Entry::TakenBack { .. } => Vec::new(),
        _ => vec![entry.clone()],
    }
}

/// Where the window's link to its session host stands: being made, ready, or not to be had and
/// why; and the link each project root is held on. Shared by every project's
/// [`HostedSessions`].
#[derive(Default)]
pub struct Connection {
    state: Mutex<Linked>,
    changed: Condvar,
    /// Opens another link to the same host, once the window's is ready.
    dial: Mutex<Option<Dial>>,
    /// The link each project root is held on, by the root (#2178).
    projects: Mutex<HashMap<PathBuf, Arc<HostLink>>>,
    /// The Start each program started over a link of this connection was started for, until a
    /// view of it is first drawn (#7864): the connection's, not the link's, and one for every link
    /// it opens, so a project held on a link made again, the one it started over gone or not,
    /// draws its chats' first views as part of the Starts that made them (#7927).
    starts: Starts,
    /// The links each project root was held on until their runner began to drain (#4248): each
    /// still carries what was started over it, until its runner is kept no more.
    left_on_draining: Mutex<HashMap<PathBuf, Vec<Arc<HostLink>>>>,
    /// Each project on this connection, heard from when one of its runners goes (#4421).
    hear_of_gone_runners: Mutex<Vec<HearsOfGoneRunners>>,
    /// Held while a root's link is being opened, by the root: one root never gets two links,
    /// and nothing waits for another root's.
    opening: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    /// **What waits for each root's next link** ([`Connection::once_linked`], #8805), by the
    /// root: each told that link as it opens. Taken under `projects`' lock.
    once_linked: Mutex<HashMap<PathBuf, Vec<WaitsForALink>>>,
    /// The config home whose session host's folder keeps the name the window gives each root's
    /// link (`purlis_core::windownames`, #2623), where the window names its links.
    names_in: Mutex<Option<PathBuf>>,
    /// Opens another link to the same host that its host relays to a pool's runner (`relay_to`,
    /// 1.33), once the window's is ready (#2046).
    relayed: Mutex<Option<RelayedDial>>,
    /// The window's own connection and the pool, for a connection whose every project link its
    /// host relays to that pool's runner (#2046): it waits on, and dials through, that one. Or
    /// `<pool>/<runner>`, for one that reaches a draining runner of the pool (#4271).
    to_a_pool: Option<(Arc<Connection>, String)>,
    /// The window's own link that this connection's project links were opened beside: one to a
    /// host started again after it ended holds every root on a link of its own anew (#2007).
    window_was: Mutex<Option<u64>>,
    /// The window's connection to each pool's runner, made the first time it is asked for
    /// ([`Connection::to_a_pool`]): what a pool's chats and their browsers share (#2050).
    pools: Mutex<HashMap<String, Arc<Connection>>>,
    /// How many times this connection's pool was removed ([`Connection::pool_removed`]): a link
    /// dialled before the last of them is not kept.
    removals: AtomicU64,
    /// The config home this machine keeps its pools' runners in (`runners.json`): where a runner
    /// a chat ran on without the sandbox is kept as one (D-2050-27). Set on the window's own.
    runners_in: Mutex<Option<PathBuf>>,
    /// The pools a chat ran on, or may have run on, without the sandbox since the window
    /// started, kept on the window's own: what holds them untrusted where `runners_in` could not
    /// be written (D-2050-27).
    untrusted: Mutex<HashMap<String, pooltrust::Untrusted>>,
    /// Held while a lost start is kept or settled, on disk and in `untrusted` both (#10845).
    /// `untrusted` is never held over the disk: a browser's start reads it.
    settling: Mutex<()>,
    /// The project roots whose lost starts on this connection's pool are being asked of
    /// (#10845): one check at a time for each.
    checking: Mutex<std::collections::HashSet<PathBuf>>,
    /// Ends the browsers the window started on a pool once it is untrusted (D-2050-28), on the
    /// window's own: told the pool, off no link's thread.
    ending_browsers: Mutex<Option<EndingBrowsers>>,
}

/// **Whether a start's forge route goes unread by a host of `version`** (#8734): one before
/// [`session::CARRIES_FORGE_ROUTE`] ignores it, and the route made for it serves nothing.
fn ignores_its_forge_route(
    version: purlis_session_protocol::version::Version,
    carried: bool,
) -> bool {
    carried && version < session::CARRIES_FORGE_ROUTE
}

/// **Whether a host lists every program it holds for the window on a link** (`ProgramsOf`,
/// #8805): one of `version` 1.39 or later (#2025), to a link not `relayed`, or `named` to it.
/// A host lists no browser to an older link and nothing to an unnamed relayed one.
fn lists_all_it_holds(
    version: purlis_session_protocol::version::Version,
    relayed: bool,
    named: bool,
) -> bool {
    version >= session::KNOWS_BROWSERS_TAKEN_BACK && (!relayed || named)
}

/// **Whether `programs`, as a host lists them, say program `program` ended** (#8805): listed
/// with an exit; or not listed, by a host that [`lists_all_it_holds`], as one it closed,
/// hibernated or forgot as it quit or started again. Where it does not, a program it leaves out
/// is not known to have ended, and may still run.
fn listed_as_ended(
    programs: &[session::HeldProgram],
    program: &str,
    lists_all_it_holds: bool,
) -> bool {
    match programs.iter().find(|one| one.program == program) {
        Some(listed) => listed.exit.is_some(),
        None => lists_all_it_holds,
    }
}

/// **Whether `programs`, as a host lists them, say program `program` still runs** (#10230):
/// what [`listed_as_ended`] reads, but where a host that does not list all it holds leaves the
/// program out, it has not said.
fn listed_as_running(
    programs: &[session::HeldProgram],
    program: &str,
    lists_all_it_holds: bool,
) -> Option<bool> {
    let listed = programs.iter().any(|one| one.program == program);
    (listed || lists_all_it_holds).then(|| !listed_as_ended(programs, program, lists_all_it_holds))
}

/// **`tell` is run on a blocking thread** ([`crate::off_the_window_background`]), as a program's
/// end is told: whoever is told may move the window's board, which no runtime worker waits on.
async fn told_off_the_runtime(tell: impl FnOnce() + Send + 'static) {
    let told =
        crate::off_the_window_background("a_programs_end", "telling a program's end", move || {
            tell();
            Ok(())
        })
        .await;
    if let Err(why) = told {
        tracing::warn!("purlis: a program's end was not told: {why}");
    }
}

/// **Why a link ended, where the window ended it** (#8885): one for each [`HostLink`], shared
/// whole with whatever reads it once the link has ended ([`HostLink::its_end`]), so no copy of
/// it can drift from the link's. It holds no link. Only the link's own ends set it.
#[derive(Default)]
struct LinkEnd {
    /// Whether the window ended it ([`HostLink::end`]): what hears it then runs to its end.
    ended: std::sync::atomic::AtomicBool,
    /// Whether it ended because its runner is gone for good ([`HostLink::end_with_its_runner`]):
    /// its chats' conversations went with that runner's home (#4350).
    runner_gone: std::sync::atomic::AtomicBool,
    /// Whether it ended because its pool was forgotten here
    /// ([`HostLink::end_with_its_pool_forgotten`], #7187).
    pool_forgotten: std::sync::atomic::AtomicBool,
    /// Where it ended because purlis left its runner behind on another Docker engine
    /// ([`HostLink::end_off_its_runner`], #8473): that runner's home volume, and the container
    /// it was left behind in (#8581).
    left_behind: Mutex<Option<LeftBehind>>,
}

/// **A runner purlis left behind on another Docker engine** (#8473, #8581): its home volume,
/// which still holds its chats' conversations, and the container it was left in.
#[derive(Clone)]
struct LeftBehind {
    home: String,
    container: String,
}

impl LinkEnd {
    /// **Whether the link ended for good** (#8805): the window ended it, or its runner or pool
    /// went, or purlis left that runner behind. Otherwise its host let the link go, and a program
    /// may run on where the next link reaches it: a link down for a moment is no end (D-8733-3).
    fn for_good(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
            || self.runner_gone.load(Ordering::SeqCst)
            || self.pool_forgotten.load(Ordering::SeqCst)
            || lock(&self.left_behind).is_some()
    }

    /// What a chat that ended with the link's host was lost with, on the runner `on`.
    fn lost_on(&self, on: Option<RunnerName>) -> LostChat {
        LostChat {
            with_the_runner: self.runner_gone.load(Ordering::SeqCst),
            pool_forgotten: self.pool_forgotten.load(Ordering::SeqCst),
            left_behind: lock(&self.left_behind).clone(),
            on,
        }
    }
}

/// **A runner's name in its pool, as [`HostLink::reached_runner`] answers it** (#8885): never a
/// pool's name, nor `<pool>/<runner>`. Made only from what a link reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunnerName(String);

impl RunnerName {
    /// The runner `link` reached, where its host said.
    pub(crate) fn reached_by(link: &HostLink) -> Option<RunnerName> {
        link.reached_runner()
            .map(|runner| RunnerName(runner.to_owned()))
    }

    /// **The runner's name**, as its pool's list of runners names it.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// A runner named `runner`, as a test's host reaches it.
    #[cfg(test)]
    pub(crate) fn named(runner: &str) -> RunnerName {
        RunnerName(runner.to_owned())
    }
}

/// **A program's end the host is asked of over a link** ([`HostLink::told_if_it_ended`], #8805,
/// #8851): asked as its project is held there, and again as the link comes back from the runner
/// its host relays it to, which may have started again and forgotten it. Kept until it is told.
#[derive(Clone)]
struct AskedOfTheHost {
    project: String,
    program: String,
    /// Whether the link's host lists every program it holds for the window
    /// ([`lists_all_it_holds`]).
    lists_all_it_holds: bool,
    tell: Arc<TellOnce>,
}

/// The projects held on a link, and the ends its host is asked of as each is held (#8805).
#[derive(Default)]
struct HeldOnTheLink {
    projects: std::collections::HashSet<String>,
    /// One for each end followed over the link and not told yet: those told are let go of as
    /// another is followed or the link comes back, and all of them as the link ends. So there
    /// are never more than the followers waiting on this link.
    asked: Vec<AskedOfTheHost>,
}

impl HeldOnTheLink {
    /// The ends of `project`, or of every project held where none is named, not told yet. Those
    /// told are let go of.
    fn asked_again(&mut self, project: Option<&str>) -> Vec<AskedOfTheHost> {
        self.asked.retain(|asked| !asked.tell.told());
        self.asked
            .iter()
            .filter(|asked| match project {
                Some(project) => asked.project == project,
                None => self.projects.contains(&asked.project),
            })
            .cloned()
            .collect()
    }
}

/// Each of `asked` is asked of its host over `client`, on `runtime` ([`whether_it_ended`]).
fn asks_whether_they_ended(
    runtime: &tokio::runtime::Handle,
    client: &Arc<Client>,
    shared: &Arc<Shared>,
    asked: Vec<AskedOfTheHost>,
) {
    for asked in asked {
        runtime.spawn(whether_it_ended(
            Arc::clone(client),
            Arc::clone(shared),
            asked,
        ));
    }
}

/// **Whether `asked` ended, asked of its host over `client`** ([`listed_as_ended`]): told so,
/// off the runtime, where the host lists it as ended. Whoever waits for its end on the link
/// waits no more.
async fn whether_it_ended(client: Arc<Client>, shared: Arc<Shared>, asked: AskedOfTheHost) {
    let AskedOfTheHost {
        project,
        program,
        lists_all_it_holds,
        tell,
    } = asked;
    let listed = client.call(Command::ProgramsOf { project }).await;
    let Ok(Answer::Programs(programs)) = listed else {
        tracing::info!(
            "purlis: the host did not say whether program {program} ended, so only its link's \
             word of it is heard until it is asked again: {listed:?}"
        );
        return;
    };
    if listed_as_ended(&programs, &program, lists_all_it_holds) {
        lock(&shared.ends).remove(&program);
        told_off_the_runtime(move || tell.tell()).await;
    }
}

/// **The browsers a host listed as the window first held the project** (#2025), and the runner
/// the link it listed them over reached ([`HostLink::reached_runner`], #8875), where its host
/// said: the one each of them runs on.
#[derive(Default)]
struct BrowsersListed {
    on: Option<RunnerName>,
    browsers: Vec<HeldProgram>,
}

/// What is told the link of a project open now, or else the next one opened (#8805): none, where
/// no link of it will be opened again, as its pool was removed.
pub(crate) type OnceLinked = Box<dyn FnOnce(Option<Arc<HostLink>>) + Send>;

/// **Something that waits for a root's next link** ([`Connection::once_linked`], #8805), and the
/// runner its program runs on, where that is known: the one the link it had reached, or else the
/// one its listing reached (#8875). Told none as that runner goes, and only then.
struct WaitsForALink {
    runner: Option<RunnerName>,
    then: OnceLinked,
}

/// The pool of what a connection's links name: a pool, or `<pool>/<runner>` (#4271).
pub(crate) fn pool_named(named: &str) -> &str {
    named.split_once('/').map_or(named, |(pool, _)| pool)
}

/// Whether `runner` is a version of the native SSH host `pool` that `config` keeps no more
/// (#10269): never one of another kind of pool.
fn host_let_go(config: &Path, pool: &str, runner: &str) -> bool {
    purlis_core::runners::host_runner_stands(config, pool, runner)
        == Some(purlis_core::runners::Stands::LetGoOf)
}

/// What ends the browsers the window started on the pool it is told (D-2050-28).
pub type EndingBrowsers = Arc<dyn Fn(&str) + Send + Sync>;

/// [`Dial`], for a link the window's host relays to the runner of the pool it names (#2046):
/// the link's first commands are the window's name, then `relay_to`.
pub type RelayedDial = Arc<
    dyn Fn(
            Duration,
            Option<purlis_session_protocol::browsing::Secret>,
            &str,
        ) -> Result<HostLink, String>
        + Send
        + Sync,
>;

/// Opens another `local-ui` link to the window's host, waiting at most the time it is given: one
/// for each project root the window holds there (#2178).
///
/// It is given the name the window keeps for the project root the link is for (#2623), where
/// it names its links: the link's first command says it ([`HostLink::over_relayed`]).
pub type Dial = Arc<
    dyn Fn(Duration, Option<purlis_session_protocol::browsing::Secret>) -> Result<HostLink, String>
        + Send
        + Sync,
>;

/// A chat whose program ended with its host.
struct LostChat {
    /// That host was a runner gone for good, then or since (#4350, #4421).
    with_the_runner: bool,
    /// The pool it ran on was forgotten here (#7187, Pool forgotten): the runner and its home
    /// may be there still, but this machine no longer reaches them.
    pool_forgotten: bool,
    /// That host was a runner purlis left behind on another Docker engine, then or since
    /// (#8473): its home volume still holds the chat's conversation, though purlis never links
    /// to that runner again, and the container it was left in (#8581).
    left_behind: Option<LeftBehind>,
    /// The runner it ended on, where its host said.
    on: Option<RunnerName>,
}

/// The chats of one project whose program ended with their host, by number.
type LostChats = Arc<Mutex<HashMap<u32, LostChat>>>;

/// **Marks each chat of `lost` that `went` says was on a runner gone for good or left behind on
/// another engine, and tells it through `ended`** (#4421, #8473): once, off the caller's thread,
/// in the words for where its runner is. Nothing resumes it now.
///
/// A chat whose host was too old to name its runner (`on` is None) is judged where `recorded`, the
/// config home this machine keeps its runners in and the project's plane, has its record of where
/// it started (`chatsOnPools`) name a runner ([`purlis_core::pools::where_chat_s_runner_is`],
/// #8470). A record that names no runner says nothing, and such a chat is marked only with its pool.
fn tell_lost_on_a_gone_runner(
    lost: &LostChats,
    ended: &Mutex<Option<Ends>>,
    went: &dyn Fn(Option<&RunnerName>) -> Whereabouts,
    recorded: Option<(&Path, &Path)>,
) {
    // Read off the lock: each reads this machine's store and its runners.
    let unnamed: Vec<u32> = lock(lost)
        .iter()
        .filter(|(_, chat)| {
            !chat.with_the_runner && chat.left_behind.is_none() && chat.on.is_none()
        })
        .map(|(id, _)| *id)
        .collect();
    let by_record: HashMap<u32, Whereabouts> =
        recorded.map_or_else(HashMap::new, |(config, plane)| {
            unnamed
                .into_iter()
                .filter_map(|id| {
                    purlis_core::pools::where_chat_s_runner_is(config, plane, id)
                        .map(|now| (id, now))
                })
                .collect()
        });
    let marked: Vec<(u32, &'static str)> = lock(lost)
        .iter_mut()
        .filter(|(_, chat)| !chat.with_the_runner && chat.left_behind.is_none())
        .filter_map(|(id, chat)| {
            let now = match went(chat.on.as_ref()) {
                Whereabouts::Kept if chat.on.is_none() => {
                    by_record.get(id).cloned().unwrap_or(Whereabouts::Kept)
                }
                now => now,
            };
            match now {
                Whereabouts::Kept => None,
                Whereabouts::Gone => {
                    chat.with_the_runner = true;
                    Some((*id, ITS_RUNNER_WENT))
                }
                Whereabouts::LeftBehind { home, container } => {
                    chat.left_behind = Some(LeftBehind { home, container });
                    Some((*id, ITS_RUNNER_LEFT_BEHIND))
                }
            }
        })
        .collect();
    let tell = lock(ended).clone();
    if let Some(tell) = tell.filter(|_| !marked.is_empty()) {
        // Off the caller's thread: each tell writes files and types into the asking chat.
        let told = std::thread::Builder::new()
            .name("purlis-runner-went".into())
            .spawn(move || {
                for (id, said) in marked {
                    tell(id, purlis_core::session::Exit::Signal(said.to_owned()));
                }
            });
        if let Err(why) = told {
            tracing::warn!("purlis: chats on a gone runner were not told: {why}");
        }
    }
}

/// What a connection tells a project's chats through when a runner goes (#4421). Weak: a project
/// let go of hears no more, and its next launch reads its tasks from their records.
struct HearsOfGoneRunners {
    lost: std::sync::Weak<Mutex<HashMap<u32, LostChat>>>,
    ended: std::sync::Weak<Mutex<Option<Ends>>>,
    /// The project's plane, where this machine keeps where each of its chats started (#8470).
    plane: PathBuf,
}

#[derive(Default)]
enum Linked {
    #[default]
    Making,
    Ready(Arc<HostLink>),
    Gone(String),
}

impl Connection {
    /// The link is ready, and `dial` opens another to the same host: the first, or the one to
    /// a host started again after its last ended (#2007), whose projects are each held again
    /// on a link of their own as they are next asked for.
    pub fn ready(&self, link: Arc<HostLink>, dial: Dial) {
        *lock(&self.dial) = Some(dial);
        let mut state = lock(&self.state);
        // Another host: every project root is held on a link of its own to it, opened anew.
        if !matches!(&*state, Linked::Ready(was) if was.id == link.id) {
            lock(&self.projects).clear();
        }
        *state = Linked::Ready(link);
        drop(state);
        self.changed.notify_all();
    }

    /// [`Self::ready`], with `relayed` opening the links the window's host relays to a pool's
    /// runner (#2046).
    pub fn ready_relaying(&self, link: Arc<HostLink>, dial: Dial, relayed: RelayedDial) {
        *lock(&self.relayed) = Some(relayed);
        self.ready(link, dial);
    }

    /// **The window's connection to the runner of `pool`** (#2046): each project root is held
    /// on a link of its own that the window's host relays to that pool's runner, named apart
    /// from its link to this machine's host. It waits on the window's own link, and is dialled
    /// as that one is; the kill switch and the event log stay on the window's own link.
    pub fn relaying_to(self: &Arc<Self>, pool: &str) -> Arc<Connection> {
        Arc::new(Connection {
            to_a_pool: Some((Arc::clone(self), pool.to_owned())),
            ..Connection::default()
        })
    }

    /// **The window's one connection to the runner of `pool`** ([`Self::relaying_to`]), made the
    /// first time it is asked for and the same after (#2050): a runner chat and its browsers are
    /// held on one link per project root, so its browser runs beside it, and one name the window
    /// keeps for a root's link to the pool is never two links'.
    pub fn to_a_pool(self: &Arc<Self>, pool: &str) -> Arc<Connection> {
        Arc::clone(
            lock(&self.pools)
                .entry(pool.to_owned())
                .or_insert_with(|| self.relaying_to(pool)),
        )
    }

    /// **The pool `pool` was removed from this machine**: every link the window holds to its
    /// runner ends, each chat on it told it ended with that runner (#4350), or that it was left
    /// behind where the removal left that runner on another engine (#8473), and whatever comes
    /// next is dialled anew, by the name, to the runner kept under it now. What the window held
    /// against that name goes too: a pool added under it is a new runner.
    ///
    /// `forgotten` is a pool the person only forgot here (#7187): its runner and its home may be
    /// there still, so its chats end as **Pool forgotten**, and not with the runner.
    pub fn pool_removed(&self, pool: &str, forgotten: bool) {
        lock(&self.untrusted).remove(pool);
        purlis_core::sshroute::pool::pool_gone(pool);
        // A runner the removal left behind on another engine is said so, not gone (#8473).
        let roster = self
            .runners_config()
            .map(|config| Roster::after_a_removal(&config))
            .unwrap_or_default();
        let at = |runner: Option<&RunnerName>| {
            runner.map_or(Whereabouts::Gone, |runner| roster.of(runner.as_str()))
        };
        // No link of the pool is opened again: whoever waits for one is told so (#8805).
        for of_it in self.of_the_pool(pool) {
            of_it.no_link_comes_again();
        }
        for link in self.links_of_pool(pool) {
            if forgotten {
                link.end_with_its_pool_forgotten();
            } else {
                link.end_off_its_runner(at(RunnerName::reached_by(&link).as_ref()));
            }
        }
        // Forgetting a pool is not its runner going: none of its chats is said to have ended
        // with it, though a link's end, heard on another thread, was recorded first (#8488).
        if forgotten {
            return;
        }
        let of_it = lock(&self.pools).get(pool).cloned();
        if let Some(of_it) = of_it {
            of_it.runner_went(&at, None);
        }
    }

    /// `lost` and `ended`, the project at `plane`'s, hear when a runner of this connection goes.
    fn hears_of_gone_runners(
        &self,
        lost: &LostChats,
        ended: &Arc<Mutex<Option<Ends>>>,
        plane: &Path,
    ) {
        let mut hearing = lock(&self.hear_of_gone_runners);
        hearing.retain(|one| one.lost.strong_count() > 0);
        hearing.push(HearsOfGoneRunners {
            lost: Arc::downgrade(lost),
            ended: Arc::downgrade(ended),
            plane: plane.to_path_buf(),
        });
    }

    /// **A runner went for good, or was left behind on another engine, and chats that ended
    /// earlier were on it** (#4421, #8473): `went` says which, by the runner each ended on, and,
    /// for one whose host named none, its record of where it started, in the runners kept under
    /// `config` (#8470). Each is marked and told once. Nothing resumes it now.
    fn runner_went(
        &self,
        went: &dyn Fn(Option<&RunnerName>) -> Whereabouts,
        config: Option<&Path>,
    ) {
        let hearing: Vec<_> = lock(&self.hear_of_gone_runners)
            .iter()
            .filter_map(|one| Some((one.lost.upgrade()?, one.ended.upgrade()?, one.plane.clone())))
            .collect();
        for (lost, ended, plane) in hearing {
            let recorded = config.map(|config| (config, plane.as_path()));
            tell_lost_on_a_gone_runner(&lost, &ended, went, recorded);
        }
    }

    /// **Each link to a runner kept no more ends** (#4168): made again in its place, or removed
    /// outside purlis as it drained, its chats do not exist on any runner now, so each is told it
    /// ended with that runner (#4350) rather than staying dimmed as if it would come back. One
    /// left behind on another engine ends too, and each of its chats is told that instead
    /// (#8473): its conversation is still in that runner's home. Only for a Docker pool whose
    /// runners this machine reads; a roster that says nothing ([`Roster::read`]) says nothing.
    pub fn links_to_gone_runners_end(&self, config: &Path) {
        let Some(roster) = Roster::read(config) else {
            return;
        };
        let at = |runner: Option<&RunnerName>| {
            runner.map_or(Whereabouts::Kept, |runner| roster.of(runner.as_str()))
        };
        let gone =
            |link: &Arc<HostLink>| at(RunnerName::reached_by(link).as_ref()) != Whereabouts::Kept;
        let pools: Vec<(String, Arc<Connection>)> = lock(&self.pools)
            .iter()
            .map(|(pool, of_it)| (pool.clone(), Arc::clone(of_it)))
            .collect();
        for (pool, of_it) in pools {
            if purlis_core::runners::runner_for(config, pool_named(&pool)).is_err() {
                continue;
            }
            let mut ended = Vec::new();
            lock(&of_it.projects).retain(|_, link| {
                let keep = !gone(link);
                if !keep {
                    ended.push(Arc::clone(link));
                }
                keep
            });
            for left in lock(&of_it.left_on_draining).values_mut() {
                left.retain(|link| {
                    let keep = !gone(link);
                    if !keep {
                        ended.push(Arc::clone(link));
                    }
                    keep
                });
            }
            // A link to that runner is never opened again here: a connection to a draining
            // runner gone names it, and the pool's own reaches the runner made in its place.
            for link in ended {
                link.end_off_its_runner(at(RunnerName::reached_by(&link).as_ref()));
            }
            // Whoever waits for a link after one to a runner gone, whether or not this window
            // still held that link: a connection to a draining runner reaches that runner alone.
            if of_it.asked_a_runner_kept_no_more() {
                of_it.no_link_comes_again();
            } else {
                of_it.no_link_comes_again_to(|runner| {
                    runner.is_some() && at(runner) != Whereabouts::Kept
                });
            }
            of_it.runner_went(&at, Some(config));
        }
    }

    /// **Each link to a version of a native SSH host let go of ends** (#10269), as its last chat
    /// has. Unlike [`Self::links_to_gone_runners_end`], no chat is told anything went with its
    /// runner: its machine is still the pool's, with its code and its conversation there.
    pub fn links_to_let_go_hosts_end(&self, config: &Path) {
        let connections: Vec<(String, Arc<Connection>)> = lock(&self.pools)
            .iter()
            .map(|(named, of_it)| (named.clone(), Arc::clone(of_it)))
            .collect();
        for (named, of_it) in connections {
            let let_go = |runner: Option<&str>| {
                runner.is_some_and(|runner| host_let_go(config, pool_named(&named), runner))
            };
            let mut ended = Vec::new();
            lock(&of_it.projects).retain(|_, link| {
                let keep = !let_go(link.reached_runner());
                if !keep {
                    ended.push(Arc::clone(link));
                }
                keep
            });
            for left in lock(&of_it.left_on_draining).values_mut() {
                left.retain(|link| {
                    let keep = !let_go(link.reached_runner());
                    if !keep {
                        ended.push(Arc::clone(link));
                    }
                    keep
                });
            }
            for link in ended {
                link.end();
            }
            if let_go(of_it.draining_runner()) {
                of_it.no_link_comes_again();
            } else {
                of_it.no_link_comes_again_to(|runner| let_go(runner.map(RunnerName::as_str)));
            }
        }
    }

    /// Every link the window holds to the runner of `pool` ends, each chat on it told it ended
    /// with its host, and whatever comes next is dialled anew.
    pub fn links_to_pool_end(&self, pool: &str) {
        for link in self.links_of_pool(pool) {
            link.end();
        }
    }

    /// The connections to a runner of `pool`: its own and each of its draining runners' (#4271).
    fn of_the_pool(&self, pool: &str) -> Vec<Arc<Connection>> {
        lock(&self.pools)
            .iter()
            .filter(|(named, _)| pool_named(named) == pool)
            .map(|(_, of_it)| Arc::clone(of_it))
            .collect()
    }

    /// Every link the window holds to a runner of `pool`, its draining ones too (#4271), let go
    /// of for a removal.
    fn links_of_pool(&self, pool: &str) -> Vec<Arc<HostLink>> {
        let mut links = Vec::new();
        for of_it in self.of_the_pool(pool) {
            of_it.removals.fetch_add(1, Ordering::SeqCst);
            links.extend(lock(&of_it.projects).drain().map(|(_, link)| link));
            links.extend(lock(&of_it.left_on_draining).drain().flat_map(|(_, on)| on));
        }
        links
    }

    /// How many times the pool `pool` was removed.
    #[cfg(test)]
    pub(crate) fn removals_of(&self, pool: &str) -> u64 {
        lock(&self.pools)
            .get(pool)
            .map_or(0, |of_it| of_it.removals.load(Ordering::SeqCst))
    }

    /// Keep this machine's pools' runners, as `runners.json` is read, in `config` (D-2050-27).
    pub fn runners_in(&self, config: PathBuf) {
        *lock(&self.runners_in) = Some(config);
    }

    /// Where this machine keeps its pools' runners: the window's own connection's, for one to
    /// a pool. None where the window keeps none, as a test's host does.
    pub(crate) fn runners_config(&self) -> Option<PathBuf> {
        match &self.to_a_pool {
            Some((window, _)) => lock(&window.runners_in).clone(),
            None => lock(&self.runners_in).clone(),
        }
    }

    /// The window's own connection: this one, or the one a connection to a pool waits on.
    fn window(&self) -> &Connection {
        match &self.to_a_pool {
            Some((window, _)) => window,
            None => self,
        }
    }

    /// The pool whose runner this connection's links reach, where they reach one.
    pub(crate) fn pool(&self) -> Option<&str> {
        self.to_a_pool.as_ref().map(|(_, named)| pool_named(named))
    }

    /// **The runner this connection's links reach, by the name the window keeps for it**:
    /// `<pool>`, or `<pool>/<runner>` for a draining runner and a chat's fresh runner.
    pub(crate) fn link_name(&self) -> Option<&str> {
        self.to_a_pool.as_ref().map(|(_, named)| named.as_str())
    }

    /// The draining runner this connection's links name, where they name one (#4271): a chat's
    /// fresh runner is named under its pool too, and never drains.
    fn draining_runner(&self) -> Option<&str> {
        let (_, named) = self.to_a_pool.as_ref()?;
        named
            .split_once('/')
            .map(|(_, runner)| runner)
            .filter(|runner| !runner.starts_with("fresh-"))
    }

    /// Whether this connection reaches a chat's fresh runner, `<pool>/fresh-…` (#4569).
    fn names_a_fresh_runner(&self) -> bool {
        self.to_a_pool.as_ref().is_some_and(|(_, named)| {
            named
                .split_once('/')
                .is_some_and(|(_, runner)| runner.starts_with("fresh-"))
        })
    }

    /// **The runner this connection reaches is kept no more** (#4569): what the window holds of it
    /// goes, each link to it ended.
    fn fresh_runner_went(&self) {
        let Some((window, named)) = &self.to_a_pool else {
            return;
        };
        lock(&window.pools).remove(named);
        let links: Vec<Arc<HostLink>> =
            lock(&self.projects).drain().map(|(_, link)| link).collect();
        for link in links {
            link.end();
        }
        self.no_link_comes_again();
    }

    /// Whether this connection names a draining runner that is kept no more (#4271).
    fn asked_a_runner_kept_no_more(&self) -> bool {
        let (Some(runner), Some(config)) = (self.draining_runner(), self.runners_config()) else {
            return false;
        };
        matches!(purlis_core::runners::named(&config, runner), Ok(None))
    }

    /// Whether a runner of this connection's pool drains now: neither runner's fetch removes what
    /// only the other has (#4248), after a window's restart too (#4271).
    fn pool_drains(&self) -> bool {
        let (Some(pool), Some(config)) = (self.pool(), self.runners_config()) else {
            return false;
        };
        purlis_core::runners::draining(&config)
            .is_ok_and(|draining| draining.iter().any(|kept| kept.pool() == pool))
    }

    /// `end` ends the browsers the window started on a pool once a chat ran there, or may have
    /// run there, without the sandbox (D-2050-28).
    pub fn ending_browsers_with(&self, end: EndingBrowsers) {
        *lock(&self.window().ending_browsers) = Some(end);
    }

    /// Name the window on each project root's link by the name it keeps for that root in
    /// `config`'s session host folder (#2623), so a host that relays the link to a runner names
    /// the window the same way after it restarts, and the window takes back its runner chats.
    pub fn naming_in(&self, config: PathBuf) {
        *lock(&self.names_in) = Some(config);
    }

    /// The host ended unexpectedly and is being started again (#2007): a start waits for the
    /// new one, as the first start waits for the first.
    pub fn restarting(&self) {
        *lock(&self.state) = Linked::Making;
        self.changed.notify_all();
    }

    /// **The link open for the project at `root` now**, where one is: never waited for, dialled
    /// or opened (H1.1). One that has ended is none, and is forgotten as it is found (#8851),
    /// as [`Self::open_link_of`] forgets it for an ask that dials.
    pub(crate) fn held_link_of(&self, root: &Path) -> Option<Arc<HostLink>> {
        self.open_link_of(root)
    }

    /// **The link open for the project at `root`**, forgotten where it has ended (#8805): a link
    /// its host let go of leads nowhere, so the next ask dials anew in its place.
    fn open_link_of(&self, root: &Path) -> Option<Arc<HostLink>> {
        let mut projects = lock(&self.projects);
        let link = projects.get(root)?;
        if link.has_ended() {
            projects.remove(root);
            return None;
        }
        Some(Arc::clone(link))
    }

    /// **No link of this connection will be opened again** (#8805): its pool was removed, or the
    /// runner it reaches went. Whoever waits for one ([`Self::once_linked`]) is told so.
    fn no_link_comes_again(&self) {
        self.no_link_comes_again_to(|_| true);
    }

    /// **No link to a runner `gone` names will be opened again** (#8805): whoever waits for a
    /// link after one to such a runner is told so. One that waits after a runner still kept, or
    /// with none known, waits on.
    fn no_link_comes_again_to(&self, gone: impl Fn(Option<&RunnerName>) -> bool) {
        let mut told = Vec::new();
        lock(&self.once_linked).retain(|_, waiting| {
            let (going, staying) = std::mem::take(waiting)
                .into_iter()
                .partition(|one| gone(one.runner.as_ref()));
            told.extend(going);
            *waiting = staying;
            !waiting.is_empty()
        });
        for one in told {
            (one.then)(None);
        }
    }

    /// **`then` is told the link of the project at `root` open now, or else the next one
    /// opened** (#8805): one is never dialled or held for it. A link that ended is none.
    /// `runner` is the one its program runs on, where known: told none as it goes (#8875), and at
    /// once where it has gone already, since no sweep of the runners gone comes again for it
    /// (#8906's review).
    pub(crate) fn once_linked(&self, root: &Path, runner: Option<RunnerName>, then: OnceLinked) {
        let projects = lock(&self.projects);
        if let Some(link) = projects.get(root).filter(|link| !link.has_ended()) {
            let link = Arc::clone(link);
            drop(projects);
            return then(Some(link));
        }
        // Read under the waiters' lock: a sweep that reads the runner gone after this reads it
        // kept tells this waiter, as it takes that lock to tell them.
        let mut waiting = lock(&self.once_linked);
        if runner
            .as_ref()
            .is_some_and(|runner| self.keeps_no_more(runner))
        {
            drop((waiting, projects));
            return then(None);
        }
        waiting
            .entry(root.to_path_buf())
            .or_default()
            .push(WaitsForALink { runner, then });
    }

    /// **Whether this machine keeps `runner` no more**, as [`Connection::links_to_gone_runners_end`]
    /// reads it: gone for good or left behind, for a Docker pool with a runner to go to. A roster
    /// that says nothing says it is kept.
    fn keeps_no_more(&self, runner: &RunnerName) -> bool {
        let (Some(config), Some(pool)) = (self.runners_config(), self.pool()) else {
            return false;
        };
        host_let_go(&config, pool, runner.as_str())
            || purlis_core::runners::runner_for(&config, pool_named(pool)).is_ok()
                && Roster::read(&config)
                    .is_some_and(|roster| roster.of(runner.as_str()) != Whereabouts::Kept)
    }

    /// **Whether something waits for the next link of the project at `root`**
    /// ([`Self::once_linked`]).
    #[cfg(test)]
    pub(crate) fn waits_for_a_link(&self, root: &Path) -> bool {
        lock(&self.once_linked)
            .get(root)
            .is_some_and(|waiting| !waiting.is_empty())
    }

    /// The link the project at `root` is held on: its own, opened the first time it is asked
    /// for, so two clones of one project are held apart (#2178). Waits at most `within` for the
    /// window's link, and for the new one; with no time to wait, only a link already open is
    /// answered, whatever link is being opened meanwhile.
    pub(crate) fn of_project(
        &self,
        root: &Path,
        within: Duration,
    ) -> Result<Arc<HostLink>, String> {
        let window = self.wait(within)?;
        self.forgets_links_over_an_earlier(&window);
        if let Some(link) = self.open_link_of(root) {
            return Ok(link);
        }
        if within.is_zero() {
            return Err(format!(
                "{} is not held in the session host",
                root.display()
            ));
        }
        let opening = Arc::clone(lock(&self.opening).entry(root.to_path_buf()).or_default());
        let _opening = lock(&opening);
        // Another call may have opened it while this one waited its turn.
        if let Some(link) = self.open_link_of(root) {
            return Ok(link);
        }
        let removals = self.removals.load(Ordering::SeqCst);
        // Named on the link as its first command, before it subscribes (#2623).
        let naming = self.name_for(root);
        let link = Arc::new(match &self.to_a_pool {
            Some((window, pool)) => {
                let relayed = lock(&window.relayed).clone().ok_or_else(|| {
                    no_host("there is no way to reach a pool's runner through it")
                })?;
                relayed(within, naming, pool)
                    .map_err(|why| {
                        format!(
                            "This workspace's chats run on pool {pool}, and its runner was not \
                             reached, so nothing was sent: {why}"
                        )
                    })?
                    .with_pools_in(self.runners_config())
                    .keeping_code(kept_code_here().map(purlis_core::codelink::kept::Store::at))
                    .named(self.link_name())
            }
            None => {
                let dial = lock(&self.dial)
                    .clone()
                    .ok_or_else(|| no_host("there is no way to open another link to it"))?;
                dial(within, naming).map_err(|why| no_host(&why))?
            }
        });
        link.keeps_starts_in(&self.starts);
        if let Some(why) = &link.unnamed {
            tracing::warn!(
                "purlis: the session host did not take the window's name for the link of {}: \
                 {why}",
                root.display()
            );
        }
        let mut projects = lock(&self.projects);
        // A link dialled across its pool's removal is not kept.
        if self.removals.load(Ordering::SeqCst) != removals {
            return Err(format!(
                "pool {} was removed as its runner was being reached, so nothing was sent",
                self.pool().unwrap_or_default()
            ));
        }
        projects.insert(root.to_path_buf(), Arc::clone(&link));
        let waiting = lock(&self.once_linked).remove(root).unwrap_or_default();
        drop(projects);
        for one in waiting {
            (one.then)(Some(Arc::clone(&link)));
        }
        Ok(link)
    }

    /// **`root`'s link reached a runner that drains now, or is kept no more, and its pool has a
    /// runner to go to**
    /// (#4248): the link is answered and kept apart for what was started over it, and the next ask
    /// dials the pool's name, which reaches the pool's runner now. Each link kept apart whose
    /// runner is kept no more ends. A list that cannot be read, or that is empty, says nothing.
    fn leaves_a_draining_runner(&self, root: &Path) -> Option<Arc<HostLink>> {
        let (pool, config) = (self.pool()?, self.runners_config()?);
        if let Ok(Some(_)) = purlis_core::runners::host_runner_for(&config, pool) {
            return self.leaves_an_older_host(root, pool, &config);
        }
        let kept = purlis_core::runners::read(&config)
            .ok()
            .filter(|kept| !kept.is_empty())?;
        let mut ended = Vec::new();
        if let Some(left) = lock(&self.left_on_draining).get_mut(root) {
            left.retain(|link| {
                let keep = link
                    .reached_runner()
                    .is_none_or(|runner| kept.iter().any(|one| one.name() == runner));
                if !keep {
                    ended.push(Arc::clone(link));
                }
                keep
            });
        }
        for link in ended {
            link.end();
        }
        let drains = lock(&self.projects)
            .get(root)
            .and_then(|link| link.reached_runner().map(str::to_owned))
            .is_some_and(|runner| {
                // A runner made again in its place leaves the link naming one kept no more, which
                // the desktop's host refuses a start on as it does a draining one's (#4149).
                !kept.iter().any(|one| one.name() == runner)
                    || kept
                        .iter()
                        .any(|one| one.draining && one.pool() == pool && one.name() == runner)
            });
        if !drains || purlis_core::runners::runner_for(&config, pool).is_err() {
            return None;
        }
        self.leaves_its_link(root, pool)
    }

    /// [`Self::leaves_a_draining_runner`], for the native SSH host `pool` (#10269): its older
    /// version drains, or was let go of.
    fn leaves_an_older_host(
        &self,
        root: &Path,
        pool: &str,
        config: &Path,
    ) -> Option<Arc<HostLink>> {
        let runner = lock(&self.projects)
            .get(root)
            .and_then(|link| link.reached_runner().map(str::to_owned))?;
        let stands = purlis_core::runners::host_runner_stands(config, pool, &runner)?;
        if stands == purlis_core::runners::Stands::TakesChats {
            return None;
        }
        self.leaves_its_link(root, pool)
    }

    /// `root`'s link kept apart for the chats already on it, and answered: the next ask dials
    /// `pool`'s name, which reaches its runner now.
    fn leaves_its_link(&self, root: &Path, pool: &str) -> Option<Arc<HostLink>> {
        let link = lock(&self.projects).remove(root)?;
        tracing::info!(
            "purlis: pool {pool}'s runner {} drains: a project's next chats go to the pool's \
             runner now, and its link stays for the chats already there",
            link.reached_runner().unwrap_or_default()
        );
        lock(&self.left_on_draining)
            .entry(root.to_path_buf())
            .or_default()
            .push(Arc::clone(&link));
        Some(link)
    }

    /// **`root`'s link ends, and the next ask dials anew** (#8507): one held only for a restart's
    /// question, so its runner is left to suspend.
    fn lets_go_of(&self, root: &Path) {
        let link = lock(&self.projects).remove(root);
        if let Some(link) = link {
            link.end();
        }
    }

    /// **Whether the window keeps a name for `root`'s link to the runners of `pool`** (#8507),
    /// read without minting one: a link of the project was opened there from this machine, and
    /// only a link under that name takes back what was started there. No, where the window names
    /// no links, or the names could not be read.
    pub(crate) fn names_a_link_to(&self, root: &Path, pool: &str) -> bool {
        let Some(config) = lock(&self.window().names_in).clone() else {
            return false;
        };
        purlis_core::windownames::kept(&config, &root.join(RELAYED_NAMES).join(pool))
            .unwrap_or_else(|why| {
                tracing::warn!("purlis: the window's names of its links could not be read: {why}");
                false
            })
    }

    /// **A connection to a pool forgets every link opened over an earlier window link** (#2007):
    /// the host that relayed them was started again, and they lead nowhere now.
    fn forgets_links_over_an_earlier(&self, window: &HostLink) {
        if self.to_a_pool.is_some() {
            let mut was = lock(&self.window_was);
            if *was != Some(window.id) {
                lock(&self.projects).clear();
                lock(&self.left_on_draining).clear();
                *was = Some(window.id);
            }
        }
    }

    /// [`Self::links_of`], none opened over an earlier window link (#8506): opens none.
    pub(crate) fn links_open(&self, root: &Path) -> Vec<Arc<HostLink>> {
        match self.wait(Duration::ZERO) {
            Ok(window) => {
                self.forgets_links_over_an_earlier(&window);
                self.links_of(root)
            }
            Err(_) => Vec::new(),
        }
    }

    /// Link `id` left on a draining runner is let go of.
    fn lets_go_of_left(&self, root: &Path, id: u64) {
        if let Some(left) = lock(&self.left_on_draining).get_mut(root) {
            left.retain(|link| link.id != id);
        }
    }

    /// Every link open for `root` now: the one it is held on, and each left on a draining runner.
    pub(crate) fn links_of(&self, root: &Path) -> Vec<Arc<HostLink>> {
        let left = lock(&self.left_on_draining)
            .get(root)
            .cloned()
            .unwrap_or_default();
        lock(&self.projects)
            .get(root)
            .cloned()
            .into_iter()
            .chain(left)
            .collect()
    }

    /// **The name the window keeps for `root`'s link** (`purlis_core::windownames`, #2623),
    /// where the window names its links: never evicted while a link of this window holds a root.
    /// A name that cannot be kept leaves the link unnamed, one the window takes nothing back on
    /// after a restart. The name is never said.
    fn name_for(&self, root: &Path) -> Option<purlis_session_protocol::browsing::Secret> {
        // A link to a pool's runner is named apart from the root's link to this machine's host,
        // and the same each time: one name is never two links' (#2046).
        let (config, keyed) = match &self.to_a_pool {
            // The one name for a pool, its draining runners too: a name takes back only what that
            // runner started for it, and each of them started under this one (#4271).
            Some((window, named)) => (
                lock(&window.names_in).clone()?,
                root.join(RELAYED_NAMES).join(pool_named(named)),
            ),
            None => (lock(&self.names_in).clone()?, root.to_path_buf()),
        };
        let mut open: Vec<PathBuf> = lock(&self.projects).keys().cloned().collect();
        if let Some(pool) = self.pool() {
            open = open
                .into_iter()
                .map(|root| root.join(RELAYED_NAMES).join(pool))
                .collect();
        }
        match purlis_core::windownames::name_for(&config, &keyed, &open) {
            Ok(name) => Some(purlis_session_protocol::browsing::Secret::new(
                name.expose().to_owned(),
            )),
            Err(why) => {
                tracing::warn!(
                    "purlis: the window keeps no name for the link of {}: {why}",
                    root.display()
                );
                None
            }
        }
    }

    /// There is no link, for `why`: every chat start says so from now on.
    pub fn gone(&self, why: impl Into<String>) {
        debug_assert!(self.to_a_pool.is_none(), "only the window's own link goes");
        *lock(&self.state) = Linked::Gone(why.into());
        self.changed.notify_all();
    }

    /// The link, once it is ready, waiting at most `within`; or why there is none.
    pub(crate) fn wait(&self, within: Duration) -> Result<Arc<HostLink>, String> {
        if let Some((window, _)) = &self.to_a_pool {
            return window.wait(within);
        }
        let deadline = Instant::now() + within;
        let mut state = lock(&self.state);
        loop {
            match &*state {
                Linked::Ready(link) => return Ok(Arc::clone(link)),
                Linked::Gone(why) => return Err(no_host(why)),
                Linked::Making => {}
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                purlis_core::applog::expired(HOST_LINK, within);
                return Err(no_host("the session host did not answer in time"));
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// The window's switch reaches the host's over the window's link, as `local-ui`: the one link
/// whose `rearm` the host takes.
impl crate::killswitch::Authority for Connection {
    fn stop(&self) -> Result<Option<String>, String> {
        let switch = self.kill_switch_after(Command::StopAll)?;
        if !switch.stopped {
            return Err(switch
                .why
                .unwrap_or_else(|| "it does not hold every agent stopped".into()));
        }
        Ok(switch.why)
    }

    fn rearm(&self) -> Result<(), String> {
        let switch = self.kill_switch_after(Command::Rearm)?;
        if switch.stopped {
            return Err(switch
                .why
                .unwrap_or_else(|| "it still holds every agent stopped".into()));
        }
        Ok(())
    }

    fn stopped(&self) -> Result<bool, String> {
        Ok(self.kill_switch_after(Command::KillSwitch)?.stopped)
    }

    fn runners(&self) -> Result<Vec<String>, String> {
        Ok(self.kill_switch_after(Command::KillSwitch)?.runners)
    }
}

/// **How long the window waits on its host for the build slots** (#9561): a read the status bar
/// and the quiet look make, never worth holding either up for.
const BUILD_SLOTS_WITHIN: Duration = Duration::from_secs(2);

impl HostLink {
    /// **Who holds the machine's build slots, and who waits** (session protocol 1.112, #9561),
    /// waiting at most [`BUILD_SLOTS_WITHIN`]. None from a host before 1.112, which keeps none.
    pub(crate) fn build_slots(&self) -> Result<Option<session::BuildSlots>, String> {
        match self.call_refused_within(Command::BuildSlots, BUILD_SLOTS_WITHIN) {
            Ok(Answer::BuildSlots(slots)) => Ok(Some(slots)),
            Ok(other) => Err(format!(
                "the session host answered the build slots with {other:?}"
            )),
            Err(refused) if refused.code == session::UNKNOWN_COMMAND => Ok(None),
            Err(refused) => Err(refused.why),
        }
    }
}

/// How long a runner is waited for as it is asked of its disk: it measures in the background and
/// answers with what it knows, so only a link in trouble takes longer.
const DISK_HELD_WITHIN: Duration = Duration::from_secs(5);

impl HostLink {
    /// **What this link's runner says of its disk** (1.142, #10756). With `measure` it measures what
    /// holds it in the background where that is due; without, it answers what is free alone.
    pub(crate) fn disk_held(&self, measure: bool) -> RunnersPart {
        if self.version() < session::KNOWS_DISK_HELD {
            return RunnersPart::OlderVersion;
        }
        match self.call_refused_within(Command::DiskHeld { measure }, DISK_HELD_WITHIN) {
            Ok(Answer::DiskHeld(said)) => RunnersPart::Said(said),
            Err(refused) if refused.code == session::UNKNOWN_COMMAND => RunnersPart::OlderVersion,
            Ok(_) | Err(_) => RunnersPart::NotAnswered,
        }
    }

    /// Whether what is asked on this link reaches its runner now.
    fn reaches_its_runner(&self) -> bool {
        !self.has_ended() && !self.runner_link_is_down()
    }
}

impl Connection {
    /// **What the runner of `pool` says of its disk, over a link the window keeps already**
    /// (#10756): none is opened to ask, since a link wakes a suspended runner (#2051). Its new
    /// chats' runner alone: an older one's folders are not this one's.
    pub(crate) fn pools_disk_held(&self, pool: &str) -> RunnersPart {
        self.link_kept_to(pool, |named| named == pool)
            .map_or(RunnersPart::NotLinked, |link| link.disk_held(true))
    }

    /// Whether [`Self::pools_disk_held`] has a link to ask on.
    pub(crate) fn keeps_a_link_to(&self, pool: &str) -> bool {
        self.link_kept_to(pool, |named| named == pool).is_some()
    }

    /// **What is free on the disk of `pool`, and its size**, over a link the window keeps already,
    /// an older runner's among them, since they share it. Nothing is measured.
    pub(crate) fn pools_disk_free(&self, pool: &str) -> std::io::Result<(u64, u64)> {
        let said = self
            .link_kept_to(pool, |_| true)
            .map_or(RunnersPart::NotLinked, |link| link.disk_held(false));
        match said {
            RunnersPart::Said(session::DiskHeld {
                free: Some(free),
                size: Some(size),
                ..
            }) => Ok((free, size)),
            other => Err(std::io::Error::other(format!(
                "the runner of pool {pool} did not say what is free: {other:?}"
            ))),
        }
    }

    /// A link to a runner of `pool` that reaches it now, of the connections `of` takes by name.
    fn link_kept_to(&self, pool: &str, of: impl Fn(&str) -> bool) -> Option<Arc<HostLink>> {
        self.of_the_pool(pool)
            .into_iter()
            .filter(|of_it| of_it.link_name().is_some_and(&of))
            .find_map(|of_it| {
                lock(&of_it.projects)
                    .values()
                    .find(|link| link.reaches_its_runner())
                    .cloned()
            })
    }
}

impl Connection {
    /// **The machine's build slots, from this window's own host** (#9561): what the status
    /// bar's Builds item lists. None where the host keeps none, or is too old to say.
    pub(crate) fn build_slots(&self) -> Result<Option<session::BuildSlots>, String> {
        self.wait(BUILD_SLOTS_WITHIN)?.build_slots()
    }

    /// Sends one of the kill switch's commands, and answers the switch as the host holds it.
    fn kill_switch_after(&self, command: Command) -> Result<session::KillSwitch, String> {
        match self.wait(LINK_WITHIN)?.call(command)? {
            Answer::KillSwitch(switch) => Ok(switch),
            other => Err(format!(
                "the session host answered the kill switch with {other:?}"
            )),
        }
    }
}

impl Connection {
    /// Sends `command`, which the host answers with nothing to show.
    fn phones_done(&self, command: Command) -> Result<(), String> {
        match self.wait(LINK_WITHIN)?.call(command)? {
            Answer::Done => Ok(()),
            other => Err(format!(
                "the session host answered a phone command with {other:?}"
            )),
        }
    }

    /// **The phones paired with this machine, their route and the pairing** (#9759, #9760).
    pub(crate) fn phones(&self) -> Result<purlis_session_protocol::phones::PhonesNow, String> {
        match self.wait(LINK_WITHIN)?.call(Command::Phones)? {
            Answer::Phones(now) => Ok(*now),
            other => Err(format!(
                "the session host answered the paired phones with {other:?}"
            )),
        }
    }

    /// Takes the phone `device` out of those paired, and ends its connection.
    pub(crate) fn remove_phone(&self, device: String) -> Result<(), String> {
        self.phones_done(Command::RemovePhone { device })
    }

    /// The person's press on the new key `key` the phone `device` made: use it, or drop it.
    pub(crate) fn settle_phone_key(
        &self,
        device: String,
        key: String,
        use_it: bool,
    ) -> Result<(), String> {
        self.phones_done(Command::SettlePhoneKey {
            device,
            key,
            use_it,
        })
    }

    /// Turns the route phones come in on on or off. This process plans chats too, so the port is
    /// kept from them here as the host keeps it there.
    pub(crate) fn set_phone_route(
        &self,
        on: bool,
        network: Option<String>,
        port: Option<u16>,
    ) -> Result<(), String> {
        if let (true, Some(port)) = (on, port)
            && !purlis_core::sandbox::localport::hold_elsewhere(&[port])
        {
            return Err(format!(
                "a running chat may reach port {port}, so phones cannot use it. Choose another port"
            ));
        }
        self.phones_done(Command::SetRoute { on, network, port })
    }

    /// Makes a pairing code, and answers its QR code's text.
    pub(crate) fn pair_phone(&self) -> Result<String, String> {
        match self.wait(LINK_WITHIN)?.call(Command::PairPhone)? {
            Answer::PairingCode(mut code) => Ok(std::mem::take(&mut code.text)),
            other => Err(format!(
                "the session host answered a pairing code with `{}`",
                other.word()
            )),
        }
    }

    /// Pairs the phone that waits, where it shows `number`.
    pub(crate) fn confirm_phone(&self, number: String) -> Result<(), String> {
        self.phones_done(Command::ConfirmPhone { number })
    }

    /// Ends the live code, or the pairing that waits.
    pub(crate) fn cancel_phone_pairing(&self) -> Result<(), String> {
        self.phones_done(Command::CancelPairing)
    }
}

/// What a moving chat's conversation is named by on a link (#2048).
fn carried(chat: &crate::host::Moving, file: &str) -> purlis_host::Carried {
    purlis_host::Carried {
        workspace: chat.workspace.clone(),
        profile: chat.profile.clone(),
        conversation: chat.conversation.clone(),
        file: file.to_owned(),
    }
}

/// A moving chat's conversation as this machine keeps it, in the project at `root`.
fn of_a_chat<'a>(
    root: &'a Path,
    chat: &'a crate::host::Moving,
) -> purlis_core::conversationmove::OfAChat<'a> {
    purlis_core::conversationmove::OfAChat {
        root,
        workspace: &chat.workspace,
        profile: &chat.profile,
        conversation: &chat.conversation,
    }
}

/// A transfer's command, as it goes to the host and is answered.
type Transferred<T> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<T, session::CallError>> + Send + 'static>,
>;

/// What a transfer says when the host answered without opening its code stream.
fn no_code_stream() -> String {
    "the host did not open a stream for the code".to_owned()
}

/// The session protocol version whose host moves code (1.34, #2046).
const MOVES_CODE: purlis_session_protocol::version::Version =
    purlis_session_protocol::version::Version {
        major: 1,
        minor: 34,
    };

/// What a transfer says when the host refused it: in purlis's words where the host, or the
/// runner it relays to, is before [`MOVES_CODE`] and does not know the command.
fn code_refused(why: session::CallError) -> String {
    match why.refusal() {
        Some(refusal) if refusal.code == session::UNKNOWN_COMMAND => moves_no_code(),
        _ => why.to_string(),
    }
}

/// **Why a send of code to the host did not land** (#7866): in this window's words, and whether
/// it was the host's refusal, the runner's or its relay's. Only a refusal is worth a send made
/// again: one that never left this machine, or ran out of time, would fail the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotSent {
    pub(crate) why: String,
    pub(crate) refused: bool,
    /// Why it did not land, where this window knows it, for its step's line: `stalled` where
    /// nothing of it moved for its stall bound (#3070), `ended` where the link it went over
    /// ended under it (#8495).
    pub(crate) cause: Option<purlis_session_protocol::steps::Cause>,
    /// The person cancelled the start it was for (#8496): its step's line says `cancelled`.
    pub(crate) cancelled: bool,
    /// Every byte of it had gone to the host when the person cancelled, and the host did not
    /// answer within the wait for it (#8527), or when its link ended (#8550): the host may have
    /// taken it, so its step's line says `gave_up`, never `cancelled` or `refused`.
    pub(crate) reached: bool,
    /// The refusal's code where the host or its runner said one, else empty.
    pub(crate) code: String,
    /// Every byte of it had gone to the host when it failed.
    pub(crate) went: bool,
    /// The commits its refusal is about: what the runner said it lacks (`missing_base`, 1.109), or
    /// what this window knows it does where it was sent no bundle (#10411).
    pub(crate) lacks: Vec<String>,
    /// What a refusal for want of room says of the runner's disk (#10752), until its words are
    /// said of the pool.
    pub(crate) no_room: Option<Box<session::RefusalData>>,
}

impl NotSent {
    /// **What `what` that did not land says** (#8550, #8679), the one place each send, move and
    /// conversation is worded: one the runner may have taken, every byte of it gone before its
    /// link ended or the person's Cancel, says so, never that it `missed` the runner; any other
    /// says it did. Then why, once.
    pub(crate) fn said_of(&self, what: &str, missed: &str) -> String {
        if self.reached {
            return format!("{what} went to the runner whole, which may have taken it: {self}");
        }
        format!("{what} {missed}: {self}")
    }
}

impl From<String> for NotSent {
    fn from(why: String) -> Self {
        NotSent {
            why,
            refused: false,
            cause: None,
            cancelled: false,
            reached: false,
            code: String::new(),
            went: false,
            lacks: Vec::new(),
            no_room: None,
        }
    }
}

impl From<NotSent> for String {
    fn from(not_sent: NotSent) -> Self {
        not_sent.why
    }
}

impl std::fmt::Display for NotSent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

impl From<Cancelled> for NotSent {
    fn from(cancelled: Cancelled) -> Self {
        NotSent {
            cancelled: true,
            reached: matches!(cancelled, Cancelled::AfterItAllWent { .. }),
            ..NotSent::from(String::from(cancelled))
        }
    }
}

/// [`code_refused`], kept as a refusal where the host refused it: a host before [`MOVES_CODE`]
/// does not know the command, which no send made again mends.
fn code_not_sent(why: session::CallError) -> NotSent {
    let refused = why
        .refusal()
        .is_some_and(|refusal| refusal.code != session::UNKNOWN_COMMAND);
    let code = why
        .refusal()
        .map_or_else(String::new, |refusal| refusal.code.clone());
    let lacks = why
        .refusal()
        .and_then(|refusal| refusal.data.as_ref())
        .map_or_else(Vec::new, |data| data.oids.clone());
    let no_room = why.refusal().and_then(no_room_of);
    // The link ended before the host answered (#8495).
    let ended = matches!(why, session::CallError::Closed(_));
    NotSent {
        why: code_refused(why),
        refused,
        cause: ended.then_some(purlis_session_protocol::steps::Cause::Ended),
        cancelled: false,
        reached: false,
        code,
        went: false,
        lacks,
        no_room,
    }
}

/// What `refusal` says of the runner's disk, where it is for want of room.
fn no_room_of(refusal: &session::Refusal) -> Option<Box<session::RefusalData>> {
    (refusal.code == session::NO_ROOM)
        .then(|| Box::new(refusal.data.as_deref().cloned().unwrap_or_default()))
}

/// A send whose code stream or link ended under it (#8495), said as `why`.
fn ended_said(why: String) -> NotSent {
    NotSent {
        cause: Some(purlis_session_protocol::steps::Cause::Ended),
        ..NotSent::from(why)
    }
}

/// **A send whose link ended once every byte of it had gone** (#8550), kept as one the host may
/// have taken: it has the whole send and its end, so it may take it, and the send is never said
/// as one that did not reach it ([`NotSent::said_of`]). `went` is whether every byte had gone
/// ([`AllGone`]). Any other send that did not land is handed back as it is.
fn ended_after_it_all_went(not_sent: NotSent, went: &AtomicBool) -> NotSent {
    let ended = not_sent.cause == Some(purlis_session_protocol::steps::Cause::Ended);
    if !ended || not_sent.refused || not_sent.reached || !went.load(Ordering::SeqCst) {
        return not_sent;
    }
    NotSent {
        reached: true,
        ..not_sent
    }
}

/// **How a send of `writing` that `asked` names ends** (#3070, #4398): the host's answer, or this
/// send's time (`within`) run out, `Ok(Err(_))`, with what the host said by the end of the grace
/// (`graced`), where it said anything. A link that ended once every byte had gone (`went`) is
/// kept as a send the host may have taken (#8550), whichever of the answer and the write ends
/// first.
async fn a_send_ends<T, S>(
    asked: impl std::future::Future<Output = Result<T, session::CallError>>,
    writing: impl std::future::Future<Output = Result<S, NotSent>>,
    within: Duration,
    graced: tokio::time::Instant,
    went: &AtomicBool,
) -> Result<Result<T, Option<String>>, NotSent> {
    // The host's answer comes as soon as it refuses, stream or none: a refusal is said at once,
    // never after the bound on a transfer.
    tokio::pin!(asked, writing);
    // This machine's own clock, started before the host's: `Ok(Err(_))` is this send's wait
    // ending it, and nothing a runner says is. An answer before its time says itself (#4398). A
    // send the host finishes within the same grace as any answer still counts.
    let time_up = tokio::time::sleep(within);
    tokio::pin!(time_up);
    // In a block of its own, so a `?` in it ends the block, not the send: every way the send
    // ends, the answer first or the write, is read for a link that ended after its last byte.
    let sent: Result<Result<T, Option<String>>, NotSent> = async {
        tokio::select! {
        biased;
        answered = &mut asked => {
            let answer = answered.map_err(code_not_sent)?;
            writing.await?;
            Ok(Ok(answer))
        }
        written = &mut writing => {
            let _held = written?;
            match tokio::time::timeout_at(graced, &mut asked).await {
                Ok(answered) => answered.map(Ok).map_err(code_not_sent),
                Err(_) => Ok(Err(None)),
            }
        }
        () = &mut time_up => {
            // Its time is up, and only that is decided here. The stream stays open and keeps
            // writing until the grace ends: dropped now, the host could read the reset as the
            // end of what was sent. The host's own bound ends it first. A refusal by then may be
            // that bound, so it is said beside the limit.
            let last = async {
                tokio::select! {
                    biased;
                    answered = &mut asked => answered,
                    _ = &mut writing => (&mut asked).await,
                }
            };
            match tokio::time::timeout_at(graced, last).await {
                Ok(Ok(answer)) => Ok(Ok(answer)),
                Ok(Err(why)) => Ok(Err(Some(code_refused(why)))),
                Err(_) => Ok(Err(None)),
            }
        }
        }
    }
    .await;
    sent.map_err(|not_sent| ended_after_it_all_went(not_sent, went))
}

/// What a moving chat's conversation that did not land on the runner says, `why`: one not found
/// here as well, which never went, so says it did not move.
fn conversation_not_moved(why: &NotSent) -> String {
    why.said_of("its conversation", "did not move to the runner")
}

/// A send given up because nothing of it moved (#3070), said as `why`.
fn stalled_said(why: String) -> NotSent {
    NotSent {
        cause: Some(purlis_session_protocol::steps::Cause::Stalled),
        ..NotSent::from(why)
    }
}

/// **The bundle at `file`, where there is one, written on `stream`, and the stream shut** (#3070):
/// given up as stalled once nothing of it has moved for `stalls_after`, but never once every byte
/// of it has gone: the shut is bounded by the send's time alone (#8501). `all_gone` is set as the
/// last byte goes, before the shut (#8527).
async fn write_the_bundle<S: tokio::io::AsyncWrite + Unpin>(
    stream: &mut S,
    file: Option<PathBuf>,
    from: u64,
    most: u64,
    stalls_after: Duration,
    moved: &purlis_session_protocol::code::Moved,
    all_gone: &AtomicBool,
) -> Result<(), NotSent> {
    if let Some(file) = file {
        let mut file = tokio::fs::File::open(&file)
            .await
            .map_err(|why| format!("the bundle could not be read: {why}"))?;
        if from > 0 {
            tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::Start(from))
                .await
                .map_err(|why| format!("the bundle could not be read: {why}"))?;
        }
        // Runs as long as it keeps moving, up to its time; ends once nothing has
        // moved for its stall bound (#3070).
        purlis_session_protocol::code::copy_moving(&mut file, stream, most, stalls_after, moved)
            .await
            .map_err(|why| {
                use purlis_session_protocol::code::Unread;
                use purlis_session_protocol::steps::Cause;
                NotSent {
                    cause: match why {
                        Unread::Stalled { .. } => Some(Cause::Stalled),
                        // The stream broke under it: its link ended (#8495).
                        Unread::Io(_) => Some(Cause::Ended),
                        Unread::TooLarge { .. } => None,
                    },
                    ..NotSent::from(why.to_string())
                }
            })?;
    }
    // From here the host may take the send whatever the window does (#8527): the shut, or a
    // stream let go of, which Yamux reads as its end, ends it at the length it was told.
    all_gone.store(true, Ordering::SeqCst);
    // The host reads a send to its end, so the shut is what has it take the send: never given up
    // on while the send's time runs (#8501). Every byte has gone, so a slow shut is no stall, and
    // the send's own bound, its time and the grace after it, holds it.
    tokio::io::AsyncWriteExt::shutdown(stream)
        .await
        .map_err(|why| ended_said(format!("the code stream broke: {why}")))
}

/// What a transfer says to a host before [`MOVES_CODE`].
fn moves_no_code() -> String {
    format!(
        "the host this project's chats run on is from a purlis before session protocol {}.{}, \
         which moves no code, so nothing was moved. Update it to this purlis's version.",
        MOVES_CODE.major, MOVES_CODE.minor
    )
}

/// What a link to a pool's runner is named by in the window's names (#2046), beside its root:
/// never a folder on the disk, only a key no root's own link has.
const RELAYED_NAMES: &str = ".purlis-pool";

/// What a chat start says when there is no host to run it (ADR 0068, Ruled 3).
fn no_host(why: &str) -> String {
    format!(
        "Chats run in purlis's session host on this machine, and it is not running: {why}. \
         Restart purlis to start it again."
    )
}

/// Where a browser view's frames go, each a JPEG image, whole (#2012), with what it shows where
/// the frame says so (#2014: the page and document, as `p1:5`). An empty one says the view has
/// ended for good.
pub type FrameSink = Box<dyn FnMut(Option<String>, bytes::Bytes) + Send>;

/// Where a browser view's word of its page's origin goes (1.35, #2300): the origin, or `None`
/// for no page, said where it changes and before the first image of each snapshot.
pub type OriginSink = Box<dyn FnMut(Option<String>) + Send>;

/// Where a browser view's word of what its page is goes (1.90, #6938): as
/// [`purlis_session_protocol::browsing::PageShown::held`] keeps it.
pub type PageSink = Box<dyn FnMut(purlis_session_protocol::browsing::PageShown) + Send>;

/// What a browser view is drawn into: its frames, its page's origin, and what its page is; and,
/// for a view of a browser on another host, the window's own hold on its frames
/// ([`HeldFrames`]).
pub struct FrameSinks {
    pub frames: FrameSink,
    pub origins: OriginSink,
    pub pages: Option<PageSink>,
    pub held: Option<HeldFrames>,
    /// Where a view of a browser's DevTools is told why they closed, its last frame (#2028).
    pub closed: Option<ClosedSink>,
}

/// Where a view of a browser's DevTools is told why they closed (1.45, #2028): one of
/// `view::frames::CLOSED_WHY`.
pub type ClosedSink = Box<dyn FnMut(&'static str) + Send>;

/// **The window's own hold on a runner browser's frames** (#2050): the runner's host is held to
/// the link's frames, and the window holds it to them too, whatever it sends. A frame larger than
/// [`MOST_HELD_FRAME_BYTES`], one whose header says it is wider than the link's widest or
/// higher than [`MOST_HELD_FRAME_HEIGHT`] (read before anything decodes it), or one that comes
/// sooner than [`HeldFrames::at_least`] after the last drawn, is acknowledged and not drawn. The
/// link's frames are its pool's own where its runner was given them (#3297), else the defaults.
#[derive(Debug, Default)]
pub struct HeldFrames {
    last: Option<Instant>,
    link: purlis_session_protocol::browsing::LinkFrames,
}

/// The largest frame of a runner's browser the window draws.
pub const MOST_HELD_FRAME_BYTES: usize = 4 << 20;

/// The highest frame of a runner's browser the window draws, in pixels.
pub const MOST_HELD_FRAME_HEIGHT: u16 = 8192;

impl FrameSinks {
    /// Whether `image` is drawn: every frame, but for a view the window holds (#2050).
    fn held_draw(&mut self, image: &[u8]) -> bool {
        match &mut self.held {
            Some(held) => held.draws(image, Instant::now()),
            None => true,
        }
    }
}

impl HeldFrames {
    /// The window's hold on a browser whose views over the link are held to `link` (#3297).
    pub fn to(link: purlis_session_protocol::browsing::LinkFrames) -> HeldFrames {
        HeldFrames { last: None, link }
    }

    /// The least time between two frames drawn: three quarters of the link's own, so a frame
    /// the link bunched is not lost (50 ms at 15 a second).
    pub fn at_least(&self) -> Duration {
        Duration::from_millis(750) / self.link.frames.max(1)
    }

    /// Whether `image`, coming `now`, is drawn.
    pub fn draws(&mut self, image: &[u8], now: Instant) -> bool {
        if image.len() > MOST_HELD_FRAME_BYTES {
            return false;
        }
        let Some((width, height)) = purlis_session_protocol::view::frames::jpeg_size(image) else {
            return false;
        };
        if width > self.link.width || height > MOST_HELD_FRAME_HEIGHT {
            return false;
        }
        let at_least = self.at_least();
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < at_least)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// What a view's stream is drawn into: a pane's terminal, as text, or a browser view's canvas,
/// a whole frame at a time.
#[derive(Clone)]
enum Draws {
    Text(Arc<Mutex<TextSink>>),
    Frames(Arc<Mutex<FrameSinks>>),
}

/// A pane's sink, and, for a pane that reports what it drew (#4733), what paces its view.
struct TextSink {
    sink: Sink,
    paced: Option<Paced>,
    /// Told once the first stream's snapshot has all been handed to `sink` (SC-4b, #7631).
    whole: Option<Whole>,
}

/// **A view paced by what its pane has drawn** (#4733): each piece handed to the pane is
/// acknowledged to the host only once the pane says it drew it, so a pane that falls behind is
/// behind where the host's watermarks see it, and the host drops it and opens it again from a
/// fresh snapshot rather than the window holding a backlog.
#[derive(Default)]
struct Paced {
    /// Each piece handed and not yet drawn, in order: the epoch of the stream it came from, and
    /// how many of that stream's bytes it carries.
    handed: std::collections::VecDeque<(u32, usize)>,
    /// The stream being drawn now: its epoch, and where what the pane drew of it is sent.
    stream: Option<(u32, tokio::sync::mpsc::UnboundedSender<usize>)>,
}

impl TextSink {
    /// Hand `piece` to the pane: `bytes` of the stream of `epoch`, counted once it is drawn.
    fn hand(&mut self, epoch: u32, bytes: usize, piece: Vec<u8>) {
        if let Some(paced) = self.paced.as_mut() {
            paced.handed.push_back((epoch, bytes));
        }
        (self.sink)(piece);
    }

    /// The pane drew `pieces` more of what it was handed: the bytes of the current stream they
    /// carry go to the host. Pieces of a stream that has since ended count for nothing.
    fn drawn(&mut self, pieces: u32) {
        let Some(paced) = self.paced.as_mut() else {
            return;
        };
        let current = paced.stream.as_ref().map(|(epoch, _)| *epoch);
        let mut bytes = 0;
        for _ in 0..pieces {
            match paced.handed.pop_front() {
                Some((epoch, n)) if Some(epoch) == current => bytes += n,
                Some(_) => {}
                None => break,
            }
        }
        if bytes > 0
            && let Some((_, acks)) = &paced.stream
        {
            let _ = acks.send(bytes);
        }
    }
}

/// What draws one view: the pane's sink, and where its stream stands.
struct Drawing {
    sink: Draws,
    /// The host said the view ended for good.
    ended: bool,
    /// The view's current stream has ended.
    drained: bool,
    /// [`ENDED`] has been written.
    finished: bool,
    /// Its `view_first_frame` step (#7864), until its first chunk or frame is drawn: let go of
    /// as cancelled where the person closes the view first, and refused where the host ends it
    /// first.
    first: Option<purlis_session_protocol::steps::Step>,
}

/// The view `view`'s first chunk or frame is drawn: its `view_first_frame` step is done.
fn first_drawn(shared: &Shared, view: u32) {
    let step = lock(&shared.views)
        .drawing
        .get_mut(&view)
        .and_then(|drawing| drawing.first.take());
    if let Some(step) = step {
        step.done();
    }
}

/// The window's link to its session host: the client its commands go through, the views the
/// host opens on it, and word of each program's end. One for every project.
///
/// **A link that ends takes its programs with it** (#2007): the window never ends it but to
/// quit, so a link that ends is a host that went, and every program the link was to be told the
/// end of has ended with its terminal. Each is told so ([`Ending::WithTheHost`]), and every pane
/// drawn from it is told its view ended.
pub struct HostLink {
    /// Which link this is, never another's: a project held on one is held again on the next.
    id: u64,
    client: Arc<Client>,
    runtime: tokio::runtime::Handle,
    shared: Arc<Shared>,
    /// What hears the host on it, which keeps it open: the link closes once this ends.
    hearing: tokio::task::AbortHandle,
    /// Why it ended, where the window ended it (#8885).
    how_it_ended: Arc<LinkEnd>,
    /// Why the host did not take the window's name on it, where it was named and did not
    /// (#2623): said by whoever opened it, never with the name.
    unnamed: Option<String>,
    /// **Whether its host lists every program it holds for this window** (`ProgramsOf`, #8805):
    /// to a link of 1.39 or later (#2025), that is not relayed or that the window named, so a
    /// program it no longer lists is one it closed, hibernated or forgot. A host lists no
    /// browser to an older link and nothing to an unnamed relayed one, where a program it leaves
    /// out may still run.
    lists_all_it_holds: bool,
    /// The most bytes one bundle a host writes back may carry (1.34, #2046): fixed, whatever a
    /// pool's limits on sends say, so raising them widens nothing a runner can make this machine
    /// take.
    most_bundle_bytes: u64,
    /// The pool whose runner this link reaches, whose limits it follows (spec #4275).
    pool: Option<String>,
    /// Where this machine keeps that pool ([`Connection::runners_config`]): none reads purlis's
    /// defaults, as a test's host does.
    pools_in: Option<PathBuf>,
    /// The runner this link reached, as `<pool>/<runner>`, as its host said it (1.48, #3417).
    reached: Option<String>,
    /// **How that runner stands, as its pool's connector reads it** (D2c of #9337): what a send
    /// whose link ended under it asks first. None asks nothing, as a link of no pool's does.
    stands: Option<RunnerStands>,
    /// Where bundles of sends to its runner are kept (#9356).
    keeps_code: Option<purlis_core::codelink::kept::Store>,
    /// The name the window keeps for the runner it reaches, `<pool>` or `<pool>/<runner>`
    /// ([`Connection::link_name`]), whose kinds each transfer's line names (#9338).
    named: Option<String>,
}

/// **How a pool's runner stands, as its connector reads it** (`docker inspect`'s `State`,
/// [`purlis_core::dockerpool::stopped`]): `None` where it runs, or the connector cannot say.
pub(crate) type RunnerStands =
    Arc<dyn Fn() -> Option<purlis_core::dockerpool::Stopped> + Send + Sync>;

/// A link nobody holds any more is closed: one that opened after nobody waited for it, among
/// them.
impl Drop for HostLink {
    fn drop(&mut self) {
        if !self.how_it_ended.ended.load(Ordering::SeqCst) {
            self.hearing.abort();
        }
    }
}

/// How a program the host ran ended, as the window is told it.
pub(crate) enum Ending {
    /// The host said it ended, and how.
    Exited(Exit),
    /// The link to its host ended first: the host went, and the program with it (#2007).
    WithTheHost,
}

#[derive(Default)]
struct Shared {
    /// The views, under one lock, so a stream and its pane always meet.
    views: Mutex<Views>,
    /// Who is told as each program ends, by its id.
    ends: Mutex<HashMap<String, TellEnd>>,
    /// How each program ended that nobody was waiting to be told of yet, by its id: one a
    /// window that comes back reattaches a moment after the host said so (#2006).
    unclaimed_ends: Mutex<UnclaimedEnds>,
    /// **The projects held on this link, and what waits for each to be** (#8805).
    held: Mutex<HeldOnTheLink>,
    /// **Whether the link ended** (#8805): set under `ends`' lock as everything on it is told it
    /// ended with its host, so a follower who asks after that is told so too, never nothing.
    gone: std::sync::atomic::AtomicBool,
    /// What hears each held project's hook lines, by the project's stable id (#2000).
    hearing: Mutex<HashMap<String, Arc<Relayed>>>,
    /// Who is told what each confinement's proxy did, by its id (#1999).
    sandboxes: Mutex<HashMap<String, Arc<crate::hostedconfinement::Hears>>>,
    /// Who is told what each look of a project's auto-save did, by the project's id (#2002).
    savings: Mutex<HashMap<String, crate::autosave::Told>>,
    /// Who says which chats are mid-turn in a workspace of a project the host saves, by the
    /// project's id: its plane's board (#2002).
    turns: Mutex<HashMap<String, Turns>>,
    /// Who carries out the answers the host took to a project's asks, by the project's id
    /// (#9756): the window that gave the host the asks, and gives the next host them once this
    /// link ends.
    asks_here: Mutex<HashMap<String, std::sync::Weak<crate::hostedasks::AsksInTheHost>>>,
    /// Whether the host says the link to the runner is down (#9347).
    runner_down: std::sync::atomic::AtomicBool,
    /// Whether it last said it resumes a send (1.114).
    runner_resumes: std::sync::atomic::AtomicBool,
    /// Whether it last said it records a send's cut, so a first send may be the tips (1.118).
    runner_cuts: std::sync::atomic::AtomicBool,
    /// Whether it says it will not link to it again.
    runner_gave_up: std::sync::atomic::AtomicBool,
    /// Whether the runner says it makes room on its disk for a send or a start of this link
    /// (1.140, #10752). Two at once share the one word.
    runner_makes_room: std::sync::atomic::AtomicBool,
    /// Who is told what this link hears of the runner its host relays it to (#2496).
    reconnects: Mutex<Vec<Reconnects>>,
    /// Who holds each project again once the host says the runner it relays this link to no
    /// longer holds it, by the project's id (#2645).
    not_held: Mutex<HashMap<String, NotHeld>>,
    /// Who takes each code stream the host opens, by the transfer number the window named in its
    /// `take_code` or `give_code` (1.34, #2046).
    transfers:
        Mutex<HashMap<u64, tokio::sync::oneshot::Sender<purlis_session_protocol::link::Stream>>>,
    /// What this link holds of the event log of the runner its host relays it to (#3393).
    runner_log: Mutex<crate::runnerlog::RunnerLog>,
    /// How many starts are waiting, off the hold's lock, for the runner to come back (#4415).
    holds_waiting: AtomicUsize,
    /// Who logs each skill run that runner's log says started or ended, and tells what its looks
    /// found (#10542), by the project's id: each project held on it in the runner's own checkout
    /// (SK-20b, #3084).
    skill_runs: Mutex<HashMap<String, crate::host::RunnerLinesHeard>>,
    /// This machine's config home, where how far each project logged its runner's skill runs is
    /// kept (#4219, [`purlis_core::runnercursors`]): none, and the link reads on from the log's
    /// end and keeps nothing, as before. The pairing of the runner a forge stream comes from is
    /// read there too (#8288): none, and every forge stream on the link is refused.
    cursors: Mutex<Option<PathBuf>>,
    /// The skill lines this link read, and how far each project was told them (#4219).
    skill_lines: Mutex<SkillLines>,
    /// Logs each skill line, and keeps how far, one at a time in the order they were read.
    skill_logger: Mutex<Option<std::sync::mpsc::Sender<SkillLogged>>>,
    /// The projects a line was told to and not kept by, by id: how far each was told stays before
    /// that line, and its next hold is told from there again (#10542).
    behind: Arc<Mutex<std::collections::HashSet<String>>>,
    /// **The Start each program was started for** (#7864), by its id, until a view of it is
    /// first drawn: a pane attaches after the start that made it has returned, so its
    /// `view_first_frame` is told its Start here, and only the first view drawn of it is.
    /// Its [`Connection`]'s once the connection has opened it (#7927), so a pane that attaches
    /// over a link made again since its start still names it, and the link the chat started over
    /// ending lets none of them go.
    starts: Mutex<Starts>,
}

/// **The Start each program was started for, by its id, until a view of it is first drawn**
/// ([`Shared::starts`], [`Connection::starts`]), held by every link that shares it.
///
/// Locks, in this order and never the other: a link's [`Shared::starts`], then the Starts it
/// holds, then that link's `ends` or `unclaimed_ends`. A program's end is kept under the Starts'
/// hold, so a start answered meanwhile sees it and keeps no Start for it.
#[derive(Clone, Default)]
struct Starts(Arc<Mutex<StartsKept>>);

impl Starts {
    fn is(&self, other: &Starts) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What [`Starts`] holds: the Start each program was started for, within [`MOST_STARTS_KEPT`].
type StartsKept = OldestGoFirst<purlis_session_protocol::steps::StartId, MOST_STARTS_KEPT>;

/// The most Starts kept for programs no view has drawn yet: a backstop, as
/// [`MOST_UNCLAIMED_ENDS`] is. Each is let go of as its program is first drawn or its end is told;
/// one whose end nobody tells, as a program that went with its host, stays, so past this many the
/// oldest kept is let go of (#8805), and a chat started that long before and not drawn yet loses
/// only the `start` of its `view_first_frame` line.
const MOST_STARTS_KEPT: usize = 1024;

impl Shared {
    /// `then`, with the Starts of the programs on this link ([`Shared::starts`]): under the hold
    /// that a link moving them to its connection's takes too, so none is put where it is no more.
    fn with_starts<T>(&self, then: impl FnOnce(&mut StartsKept) -> T) -> T {
        let starts = lock(&self.starts);
        let mut kept = lock(&starts.0);
        then(&mut kept)
    }
}

/// **The skill lines a link to a pool's runner read** (#4219), and those of what its looks found in
/// a chat's folders (#10542), told and counted as a skill line is: the newest
/// [`MOST_SKILL_LINES_HELD`] of the one and [`MOST_FINDINGS_HELD`] of the other, so a project held
/// on the link after they came is told those past where it last logged, and the `seq` up to which
/// each project held on it was told.
#[derive(Default)]
struct SkillLines {
    heard: std::collections::VecDeque<(u64, purlis_core::runnerlines::RunnerLine)>,
    /// What looks found, and the gaps one may have been in, apart from the skill runs: no number
    /// of those lets go of one.
    found: std::collections::VecDeque<(u64, purlis_core::runnerlines::RunnerLine)>,
    told_up_to: HashMap<String, u64>,
    /// The newest `seq` let go of to keep [`MOST_SKILL_LINES_HELD`]: a project whose cursor is
    /// below it missed lines, which is said ([`crate::runnerlog::RunnerLog::let_go`]).
    let_go_up_to: u64,
    /// The same of the findings, to keep [`MOST_FINDINGS_HELD`]: told as a gap in the log is.
    findings_let_go_up_to: u64,
}

/// The most skill lines a link holds for a project held on it after they came.
const MOST_SKILL_LINES_HELD: usize = 1024;

/// The most findings a link holds so. Fewer, as one may carry many paths.
const MOST_FINDINGS_HELD: usize = 256;

/// One line for the link's logger: told to a project's logger, then how far it was told kept,
/// where it kept what it was told.
#[derive(Default)]
struct SkillLogged {
    /// A project told from its kept cursor again from here on ([`Shared::behind`]).
    again: Option<String>,
    tell: Option<(
        crate::host::RunnerLinesHeard,
        purlis_core::runnerlines::RunnerLine,
    )>,
    keep: Option<KeptCursor>,
}

/// **How far a project was told its runner's skill lines**, kept in this machine's config home
/// ([`purlis_core::runnercursors`], #4219).
struct KeptCursor {
    config: PathBuf,
    device: String,
    project: String,
    seq: u64,
}

impl KeptCursor {
    /// Where the link keeps cursors at all and its runner said its device: else none.
    fn of(config: Option<&Path>, device: Option<&str>, project: &str, seq: u64) -> Option<Self> {
        Some(KeptCursor {
            config: config?.to_path_buf(),
            device: device?.to_owned(),
            project: project.to_owned(),
            seq,
        })
    }
}

impl Shared {
    /// Hands `logged` to this link's logger, started the first time: one thread, which logs each
    /// in turn and ends with the link.
    fn log(&self, logged: Vec<SkillLogged>) {
        if logged.is_empty() {
            return;
        }
        let mut logger = lock(&self.skill_logger);
        let sender = logger.get_or_insert_with(|| {
            let (sender, lines) = std::sync::mpsc::channel::<SkillLogged>();
            let behind = Arc::clone(&self.behind);
            std::thread::spawn(move || {
                for line in lines {
                    if let Some(project) = &line.again {
                        lock(&behind).remove(project);
                    }
                    if let Some((tell, run)) = &line.tell
                        && let Err(why) = tell(None, run)
                    {
                        tracing::warn!(
                            "purlis: a line of a runner's log was not kept ({why}); it is told \
                             again at the project's next hold"
                        );
                        if let Some(kept) = &line.keep {
                            lock(&behind).insert(kept.project.clone());
                        }
                    }
                    let keep = line
                        .keep
                        .as_ref()
                        .filter(|kept| !lock(&behind).contains(&kept.project));
                    if let Some(kept) = keep
                        && let Err(why) = purlis_core::runnercursors::keep(
                            &kept.config,
                            &kept.device,
                            &kept.project,
                            kept.seq,
                        )
                    {
                        tracing::warn!(
                            "purlis: how far a runner's skill runs were logged was not kept ({why})"
                        );
                    }
                }
            });
            sender
        });
        for line in logged {
            let _ = sender.send(line);
        }
    }

    /// **`project` is held on the link, its runs told to `tell`** ([`HostLink::hear_runner_lines`]):
    /// the lines held past its kept cursor first, and each read after. One held already is told
    /// those again only where it did not keep one ([`Shared::behind`]).
    fn hand_off(&self, project: &str, tell: crate::host::RunnerLinesHeard) {
        let shared = self;
        let (device, began_at) = {
            let log = lock(&shared.runner_log);
            (log.now().device, log.began_at())
        };
        let config = lock(&shared.cursors).clone();
        let kept = config
            .as_deref()
            .zip(device.as_deref())
            .and_then(|(config, device)| {
                purlis_core::runnercursors::logged_up_to(config, device, project)
            });
        let from = kept.unwrap_or(began_at);
        // Held before the project is, as a line read takes it first (see `Shared::skill_line`).
        let mut lines = lock(&shared.skill_lines);
        let already = lock(&shared.skill_runs)
            .insert(project.to_owned(), Arc::clone(&tell))
            .is_some();
        let again = lock(&shared.behind).contains(project);
        if already && !again {
            return;
        }
        let keep = |seq: u64| KeptCursor::of(config.as_deref(), device.as_deref(), project, seq);
        let gap = (
            lines.findings_let_go_up_to,
            purlis_core::runnerlines::RunnerLine::Missed,
        );
        let mut past: Vec<&(u64, purlis_core::runnerlines::RunnerLine)> = lines
            .heard
            .iter()
            .chain(&lines.found)
            .chain([&gap])
            .filter(|(seq, _)| *seq > from)
            .collect();
        past.sort_by_key(|(seq, _)| *seq);
        // A project with no cursor kept starts one where the link came up, before its first line
        // is told, so one it does not keep is read again by a later link; one with a cursor keeps
        // it again, so its runner counts as kept now and its cursors go after those of a runner
        // nothing holds (#5657).
        let mut logged = vec![SkillLogged {
            again: again.then(|| project.to_owned()),
            tell: None,
            keep: keep(from),
        }];
        logged.extend(past.into_iter().map(|(seq, run)| SkillLogged {
            again: None,
            tell: Some((Arc::clone(&tell), run.clone())),
            keep: keep(*seq),
        }));
        // Lines past its cursor this link let go of before it was held: said, never skipped in
        // silence.
        let missed = lines.let_go_up_to > from;
        let up_to = [lines.heard.back(), lines.found.back()]
            .into_iter()
            .flatten()
            .fold(from, |up_to, (seq, _)| up_to.max(*seq));
        lines.told_up_to.insert(project.to_owned(), up_to);
        // Handed to the logger before a line read after this can be: its keep never comes after
        // a later one's.
        shared.log(logged);
        drop(lines);
        if missed {
            lock(&shared.runner_log).let_go();
        }
    }

    /// **A skill line of the runner's log came, read at `seq`** (#4219): held for a project held
    /// on the link later, and told to each held on it now that was not told it.
    fn skill_line(&self, seq: u64, run: purlis_core::runnerlines::RunnerLine) {
        let device = lock(&self.runner_log).now().device;
        let config = lock(&self.cursors).clone();
        // Taken before the projects, as a project's hand-off takes it before it is held: a line
        // is either held for its hand-off or told it here, never neither.
        let mut lines = lock(&self.skill_lines);
        let tells: Vec<(String, crate::host::RunnerLinesHeard)> = lock(&self.skill_runs)
            .iter()
            .map(|(project, tell)| (project.clone(), Arc::clone(tell)))
            .collect();
        let mut logged = Vec::new();
        for (project, tell) in tells {
            // A project whose hand-off has not begun is told it there.
            let Some(up_to) = lines.told_up_to.get_mut(&project) else {
                continue;
            };
            if seq <= *up_to {
                continue;
            }
            *up_to = seq;
            logged.push(SkillLogged {
                again: None,
                tell: Some((tell, run.clone())),
                keep: KeptCursor::of(config.as_deref(), device.as_deref(), &project, seq),
            });
        }
        if matches!(run, purlis_core::runnerlines::RunnerLine::SkillRun(_)) {
            lines.heard.push_back((seq, run));
        } else {
            lines.found.push_back((seq, run));
        }
        while lines.heard.len() > MOST_SKILL_LINES_HELD {
            if let Some((gone, _)) = lines.heard.pop_front() {
                lines.let_go_up_to = gone;
            }
        }
        while lines.found.len() > MOST_FINDINGS_HELD {
            if let Some((gone, _)) = lines.found.pop_front() {
                lines.findings_let_go_up_to = gone;
            }
        }
        drop(lines);
        self.log(logged);
    }
}

/// **Where a link reads runner `device`'s log on from** (#4219): the lowest cursor this machine
/// kept of it, of any project, so each project held on the link is told what it has not logged.
/// None, where none was kept or the link keeps none.
fn read_on_from(shared: &Shared, device: &str) -> Option<u64> {
    let config = lock(&shared.cursors).clone()?;
    purlis_core::runnercursors::lowest_for(&config, device)
}

/// What a link hears of the runner its host relays it to (#2496).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reconnect {
    /// The host says the link to the runner is down, and why: what ended it, or what the last
    /// try to link again found, said again each time that changes (#7134).
    Started(Arc<str>),
    /// The host says it is back; or the window cannot tell any more, because it fell behind and
    /// subscribed again from now, or its link to the host ended.
    Over,
    /// The view the host numbers so drew a snapshot: a first one or a new one, which the host
    /// opens only while the link to the runner is up.
    ///
    /// Raised when the snapshot comes, not when its first frame is handed over (#7979 item 4,
    /// decided in #8011): a frame that is held, over 4 MB, unreadable or not a JPEG still leaves
    /// a view that is linked, and waiting for one would keep it reading Reconnecting, a link
    /// fault it does not have and that never clears for a page that does not change (ADR 0076's
    /// named causes). A frame that is not handed over is a fault of its own, if it is ever told.
    Drawn(u32),
    /// The host says the runner answered with another key than the one pinned for it
    /// (`key_changed`, #2752): it does not link to it again until it is removed and added anew.
    KeyChanged,
    /// The host says the runner was removed outside purlis (`gone`, #4149): it does not link to
    /// it again until it is made again.
    Gone,
    /// The host says the runner's machine answers and refuses (`refused`, #7187): its sign-in,
    /// Docker or forwarding fails, and it does not link to it again on its own.
    Refused,
    /// The host says the runner's machine presents another host key, CA or engine than the
    /// pinned one (`host_key_changed`, #7187): never linked again on its own; the person says it
    /// is all right in the pool's settings.
    HostKeyChanged,
    /// The pool was forgotten on this machine (#7187): every link to its runner ends, and each
    /// chat on it with them.
    PoolForgotten,
}

/// Told what a link hears of the runner its host relays it to.
pub(crate) type Reconnects = Arc<dyn Fn(Reconnect) + Send + Sync>;

/// Told, in the runner's words, that the runner a link's host relays it to no longer holds a
/// project (#2645). Called off the runtime: it holds the project again over the link.
type NotHeld = Arc<dyn Fn(String) + Send + Sync>;

/// The most a reply to a hook line may be on the link, its frame's envelope aside: a larger
/// answer is refused with a sentence rather than sent.
const A_REPLY_IS_AT_MOST: usize = purlis_session_protocol::link::MOST_CONTROL_FRAME_BYTES - 4096;

/// Which chats are mid-turn in a workspace, or `None` where the window cannot say.
type Turns = Arc<dyn Fn(&str) -> Option<Vec<String>> + Send + Sync>;

/// Told once, as a program ends.
pub(crate) type TellEnd = Box<dyn FnOnce(Ending) + Send>;

/// The most ends of programs nobody waits for yet a window keeps (#2006).
const MOST_UNCLAIMED_ENDS: usize = 1024;

/// **How each program ended that nobody waits to be told of yet** (#2006), by its id: at most
/// [`MOST_UNCLAIMED_ENDS`], past which the oldest is let go (#8733), so an end heard a moment
/// before its follower asks is never lost with the rest.
type UnclaimedEnds = OldestGoFirst<Exit, MOST_UNCLAIMED_ENDS>;

/// **What a link keeps by program, at most `MOST`, past which the oldest kept is let go of**
/// (#8733, #8805): a backstop, so what was kept a moment ago is never lost with the rest.
struct OldestGoFirst<V, const MOST: usize> {
    /// Each one kept, and when.
    kept: HashMap<String, (u64, V)>,
    /// Each program kept, by when, oldest first.
    oldest_first: BTreeMap<u64, String>,
    /// When the next is kept.
    next: u64,
}

impl<V, const MOST: usize> Default for OldestGoFirst<V, MOST> {
    fn default() -> Self {
        OldestGoFirst {
            kept: HashMap::new(),
            oldest_first: BTreeMap::new(),
            next: 0,
        }
    }
}

impl<V, const MOST: usize> OldestGoFirst<V, MOST> {
    /// `value` kept for program `program`, newest, in place of any kept for it before.
    fn keep(&mut self, program: String, value: V) {
        self.take(&program);
        if self.kept.len() >= MOST
            && let Some((_, oldest)) = self.oldest_first.pop_first()
        {
            self.kept.remove(&oldest);
        }
        let at = self.next;
        self.next += 1;
        self.oldest_first.insert(at, program.clone());
        self.kept.insert(program, (at, value));
    }

    /// What was kept for program `program`, kept no more.
    fn take(&mut self, program: &str) -> Option<V> {
        let (at, value) = self.kept.remove(program)?;
        self.oldest_first.remove(&at);
        Some(value)
    }

    /// Whether anything is kept for program `program`.
    fn holds(&self, program: &str) -> bool {
        self.kept.contains_key(program)
    }

    /// Everything `other` kept, kept here too, newer than what this kept, oldest of them first.
    fn take_in(&mut self, mut other: Self) {
        while let Some((_, program)) = other.oldest_first.pop_first() {
            if let Some((_, value)) = other.kept.remove(&program) {
                self.keep(program, value);
            }
        }
    }
}

/// The most ends of views with no pane yet a link keeps (#8535). An end heard before its
/// attach's answer is taken as the view is drawn, so what stays is the end of a view never
/// drawn: one closed just before its answer came, or one whose watch failed after it. One more
/// lets the oldest go.
const MOST_EARLY_VIEW_ENDS: usize = 1024;

#[derive(Default)]
struct Views {
    /// Each view being drawn, by the number the host gave it.
    drawing: HashMap<u32, Drawing>,
    /// A view's stream that came before its pane was registered.
    waiting: HashMap<u32, Reader>,
    /// Each view the host said ended for good before its pane was registered (#8535): the host
    /// may say so before it answers the attach, and the end is applied as the view is drawn. A
    /// host never numbers two views of one link alike, so no later view takes it, and a lower
    /// number is an older view.
    ended_early: BTreeSet<u32>,
}

impl Views {
    /// Keeps the end of `view`, heard before its attach's answer (#8535). At
    /// [`MOST_EARLY_VIEW_ENDS`] the oldest is let go, so an end whose answer is still on its way
    /// is not lost with it.
    fn keep_early_end(&mut self, view: u32) {
        if self.ended_early.len() >= MOST_EARLY_VIEW_ENDS {
            self.ended_early.pop_first();
        }
        self.ended_early.insert(view);
    }
}

/// The folder name of each clone a host holds in a workspace, and the `origin` URL it names
/// for each it can, by folder name (1.54, #3985).
pub(crate) type ClonesHeld = (Vec<String>, BTreeMap<String, String>);

impl HostLink {
    /// What this link holds of its runner's event log, and whether the link to it is down
    /// (#3393).
    pub(crate) fn runner_log(&self) -> crate::runnerlog::RunnerLogNow {
        lock(&self.shared.runner_log).now()
    }

    /// The session protocol version the host agreed on.
    pub fn version(&self) -> purlis_session_protocol::version::Version {
        self.client.version()
    }

    /// The build the host says it is (#10478): none from one older than saying it.
    pub(crate) fn build(&self) -> Option<&purlis_session_protocol::version::Build> {
        self.client.build()
    }

    /// **Asks the host to make way for one of this window's build** (`stand_down`, 1.128, #10478):
    /// whether it does, or why not. A link that ended before the answer came is a host that went.
    pub(crate) async fn stand_down(&self) -> Result<(), String> {
        match self.client.stand_down().await {
            Ok(()) | Err(session::CallError::Closed(_)) => Ok(()),
            Err(why) => Err(why.to_string()),
        }
    }

    /// The runner this link reached, by its name in its pool (1.48, #3417): none on a link to this
    /// machine's host, or from a host that names none.
    pub(crate) fn reached_runner(&self) -> Option<&str> {
        let (_, runner) = self.reached.as_deref()?.split_once('/')?;
        Some(runner.split_once('@').map_or(runner, |(runner, _)| runner))
    }

    /// Speak the session protocol on `link`, which the host admitted as `local-ui`: subscribe
    /// to word of programs ending, and take every view the host opens. Run on `runtime`;
    /// `ended` is called once the link ends. The tests' link, named nowhere: the window's own
    /// opens each with [`Self::over_named`].
    #[cfg(test)]
    pub(crate) async fn over(
        link: Link,
        runtime: tokio::runtime::Handle,
        ended: impl FnOnce() + Send + 'static,
    ) -> Result<HostLink, String> {
        Self::over_named(link, runtime, ended, None).await
    }

    /// [`Self::over`], the window naming itself first by `naming`, the name it keeps for the
    /// project root this link is for (`name_window`, #2623): before it subscribes, so a host
    /// that relays the link names the window by it to the runner. Only to a host that knows the
    /// word. A refusal leaves the link unnamed, and is said without the name.
    #[cfg(test)]
    pub async fn over_named(
        link: Link,
        runtime: tokio::runtime::Handle,
        ended: impl FnOnce() + Send + 'static,
        naming: Option<purlis_session_protocol::browsing::Secret>,
    ) -> Result<HostLink, String> {
        Self::over_relayed(link, runtime, ended, naming, None).await
    }

    /// [`Self::over_named`], the link then relayed by the host to the runner it keeps as
    /// `relaying`, where one is named (`relay_to`, 1.33), before it subscribes.
    ///
    /// **A window that restarted before its host let go of its old link is relayed on a second
    /// try** (#2744): the old link still holds the window's name, so the host refuses the
    /// `relay_to` `not_allowed`, and keeps the name for this link. The window sends the same
    /// `relay_to` once more, [`NAMED_AGAIN_AFTER`] later, once the old link has ended. A second
    /// refusal is the link's: it is not opened.
    #[cfg(test)]
    pub async fn over_relayed(
        link: Link,
        runtime: tokio::runtime::Handle,
        ended: impl FnOnce() + Send + 'static,
        naming: Option<purlis_session_protocol::browsing::Secret>,
        relaying: Option<&str>,
    ) -> Result<HostLink, String> {
        Self::over_relayed_keeping(link, runtime, ended, naming, relaying, None).await
    }

    /// [`Self::over_relayed`], keeping in the config home `cursors` how far each project held on
    /// the link logged its runner's skill runs, and reading the runner's log on from there
    /// (#4219, [`purlis_core::runnercursors`]).
    pub async fn over_relayed_keeping(
        link: Link,
        runtime: tokio::runtime::Handle,
        ended: impl FnOnce() + Send + 'static,
        naming: Option<purlis_session_protocol::browsing::Secret>,
        relaying: Option<&str>,
        cursors: Option<&Path>,
    ) -> Result<HostLink, String> {
        let (client, views, events) = Client::new(link);
        let client = Arc::new(client);
        let named = naming.is_some() && client.version() >= NAMES_ITSELF;
        let unnamed = match naming.filter(|_| client.version() >= NAMES_ITSELF) {
            Some(name) => client
                .call(Command::NameWindow { name })
                .await
                .err()
                .map(|why| why.to_string()),
            None => None,
        };
        // The runner the link reached, as its host says (1.48, #3417): a draining one too.
        let mut reached = None;
        if let Some(runner) = relaying {
            let mut relayed = client.relay_to(runner).await;
            let name_held = |sent: &Result<Option<String>, session::CallError>| {
                sent.as_ref()
                    .err()
                    .and_then(session::CallError::refusal)
                    .is_some_and(|refusal| refusal.code == session::NOT_ALLOWED)
            };
            if named && unnamed.is_none() && name_held(&relayed) {
                tokio::time::sleep(NAMED_AGAIN_AFTER).await;
                relayed = client.relay_to(runner).await;
            }
            reached = relayed.map_err(|why| {
                format!("the session host did not relay the link to runner {runner}: {why}")
            })?;
        }
        let shared = Arc::new(Shared::default());
        *lock(&shared.cursors) = cursors
            .filter(|_| relaying.is_some())
            .map(Path::to_path_buf);
        // A runner's own event log is read from where it ends now, with a cursor for its device
        // (#3393): a runner before 1.41 says no end, and none of its log is read. Or from where
        // this window last logged a project's skill runs of it, the lowest (#4219).
        if relaying.is_some()
            && let Ok((device, seq)) = client.log_end().await
        {
            let from = read_on_from(&shared, &device);
            lock(&shared.runner_log).starts_at(device, seq, from);
        }
        let since = lock(&shared.runner_log).since();
        client
            .subscribe(since)
            .await
            .map_err(|why| format!("the session host refused to tell of its programs: {why}"))?;
        static LINKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = LINKS.fetch_add(1, Ordering::Relaxed);
        runtime.spawn(take_views(views, Arc::clone(&shared), reached.clone()));
        let hearing = hear(
            events,
            Arc::clone(&client),
            Arc::clone(&shared),
            HookLines {
                link: id,
                client: Arc::clone(&client),
                runtime: runtime.clone(),
                reached: reached.clone(),
            },
        );
        let lost = Arc::clone(&shared);
        // Phones are this machine's own host's alone.
        let forgets = relaying
            .is_none()
            .then(|| has_phones_forget(Arc::clone(&client)));
        let hearing = runtime
            .spawn(async move {
                match forgets {
                    Some(forgets) => tokio::select! {
                        () = hearing => {}
                        () = forgets => {}
                    },
                    None => hearing.await,
                }
                reconnect(&lost, Reconnect::Over);
                // Off the runtime: each end told reads and moves the window's board.
                let _ =
                    tokio::task::spawn_blocking(move || everything_ended_with_the_host(&lost, id))
                        .await;
                ended();
            })
            .abort_handle();
        let lists_all_it_holds = lists_all_it_holds(
            client.version(),
            relaying.is_some(),
            named && unnamed.is_none(),
        );
        Ok(HostLink {
            id,
            lists_all_it_holds,
            client,
            runtime,
            shared,
            hearing,
            how_it_ended: Arc::default(),
            unnamed,
            most_bundle_bytes: purlis_session_protocol::code::MOST_BUNDLE_BYTES,
            pool: relaying.map(str::to_owned),
            pools_in: None,
            reached,
            stands: None,
            keeps_code: None,
            named: None,
        })
    }

    /// **This link keeps the Start of each program started over it in `starts`** (#7927), with
    /// those it kept so far: what every link of one [`Connection`] shares, so a view first drawn
    /// over another link of it than the one its program was started over names its Start.
    fn keeps_starts_in(&self, starts: &Starts) {
        let mut own = lock(&self.shared.starts);
        if own.is(starts) {
            return;
        }
        let kept = std::mem::take(&mut *lock(&own.0));
        lock(&starts.0).take_in(kept);
        *own = starts.clone();
    }

    /// This link, moving no bundle past `most` bytes: what a test makes a large one with.
    #[cfg(test)]
    pub(crate) fn holding_bundles_to(mut self, most: u64) -> HostLink {
        self.most_bundle_bytes = most;
        self
    }

    /// **This link, asking `stands` how its runner stands where a send ends under it** (D2c of
    /// #9337): the test world's connector now, the pool's once D2c asks it.
    #[cfg(test)]
    pub(crate) fn asking_the_connector(mut self, stands: RunnerStands) -> HostLink {
        self.stands = Some(stands);
        self
    }

    /// **The most tries of one send of code** over this link (`codeTries`, #9346): the default
    /// on a link to no pool.
    pub(crate) fn code_tries(&self) -> u32 {
        use purlis_core::poolcode::{CODE_TRIES, read};
        self.pool
            .as_deref()
            .zip(self.pools_in.as_deref())
            .and_then(|(pool, config)| read(config).in_force(pool, CODE_TRIES.name))
            .map_or_else(CODE_TRIES.default, |in_force| in_force.value)
            .as_u64()
            .and_then(|tries| u32::try_from(tries).ok())
            .unwrap_or(1)
    }

    /// **The longest all the tries of one send take together** (Longest code send).
    pub(crate) fn code_send_time(&self) -> Duration {
        use purlis_core::poollimits::LimitId::CodeSendTime;
        Duration::from_secs(self.limits().in_force(CodeSendTime).saturating_mul(60))
    }

    /// Whether no send goes on: this thread's start was cancelled, or this link is over, or
    /// its host will not link to the runner again.
    pub(crate) fn no_send_goes_on(&self) -> bool {
        was_cancelled() || self.has_ended() || self.shared.runner_gave_up.load(Ordering::SeqCst)
    }

    /// **Why a start stops waiting on another chat's send over this link's runner** (#10411): the
    /// person's Cancel of this thread's start, or this link's own end, as [`Self::no_send_goes_on`]
    /// has it. `None` while it may wait on.
    pub(crate) fn stops_a_wait(&self) -> Option<NotSent> {
        if was_cancelled() {
            return Some(NotSent::from(Cancelled::Midway));
        }
        self.no_send_goes_on().then(|| {
            ended_said("the link to the runner ended while another chat was sending it".to_owned())
        })
    }

    /// Whether the host says the link to the runner is down.
    pub(crate) fn runner_link_is_down(&self) -> bool {
        self.shared.runner_down.load(Ordering::SeqCst)
    }

    /// **Whether the runner's connector says it stopped** (D2c of #9337): asked after a try of
    /// a send that did not land, before anything else is done about it. Today the answer is
    /// logged and ends the send's tries; D2c says why in the window.
    pub(crate) fn runner_has_stopped(&self) -> bool {
        let Some(stopped) = self.stands.as_ref().and_then(|stands| stands()) else {
            return false;
        };
        tracing::info!(
            "purlis: the runner {} stopped under a send: exit {:?}, out of memory: {}",
            self.reached.as_deref().unwrap_or("of this link"),
            stopped.exit_code,
            stopped.oom_killed
        );
        true
    }

    /// **Whether this link ended**, or the window ended it ([`Self::end`]): no program's end is
    /// told over it any more but as one with its host (#8805).
    fn has_ended(&self) -> bool {
        self.how_it_ended.ended.load(Ordering::SeqCst) || self.shared.gone.load(Ordering::SeqCst)
    }

    /// `project` is held on this link now: where it was not before, its host is asked of each
    /// end followed in it ([`Self::told_if_it_ended`]).
    fn now_holds(&self, project: &str) {
        let to_ask = {
            let mut held = lock(&self.shared.held);
            if !held.projects.insert(project.to_owned()) {
                return;
            }
            held.asked_again(Some(project))
        };
        asks_whether_they_ended(&self.runtime, &self.client, &self.shared, to_ask);
    }

    /// **Why this link ended, read once it has** ([`LinkEnd`], #8805, #8885): shared whole, and
    /// holding no link.
    fn its_end(&self) -> Arc<LinkEnd> {
        Arc::clone(&self.how_it_ended)
    }

    /// **Ends this link from the window's side, whoever still holds it**: the host sees it close,
    /// each program on it is told it ended with its host and each pane is told, as when the link
    /// goes, and every later call on it is refused.
    pub(crate) fn end(&self) {
        self.how_it_ended.ended.store(true, Ordering::SeqCst);
        self.client.end_link();
    }

    /// [`Self::end`], **its runner being gone for good**: each chat on it says it ended with that
    /// runner, not that nothing was lost (#4350).
    pub(crate) fn end_with_its_runner(&self) {
        self.how_it_ended.runner_gone.store(true, Ordering::SeqCst);
        self.end();
    }

    /// [`Self::end`], its runner kept no more, **as the roster says where that runner is** (#8473):
    /// gone for good ([`Self::end_with_its_runner`]), or left behind on another Docker engine,
    /// when each chat on it says its conversation is still in that runner's home.
    pub(crate) fn end_off_its_runner(&self, now: Whereabouts) {
        match now {
            Whereabouts::Gone => self.end_with_its_runner(),
            Whereabouts::LeftBehind { home, container } => {
                *lock(&self.how_it_ended.left_behind) = Some(LeftBehind { home, container });
                self.end();
            }
            Whereabouts::Kept => self.end(),
        }
    }

    /// [`Self::end`], **its pool being forgotten on this machine** (#7187): each chat on it says
    /// the pool was forgotten, and the link's chats are told so before it ends. The runner may
    /// be there still: its home is not lost, only no longer reached from here.
    pub(crate) fn end_with_its_pool_forgotten(&self) {
        self.how_it_ended
            .pool_forgotten
            .store(true, Ordering::SeqCst);
        reconnect(&self.shared, Reconnect::PoolForgotten);
        self.end();
    }

    /// This link, keeping the bundles of its sends in `store`.
    pub(crate) fn keeping_code(
        mut self,
        store: Option<purlis_core::codelink::kept::Store>,
    ) -> HostLink {
        self.keeps_code = store;
        self
    }

    /// Where this link keeps the bundles of sends to its runner (#9356): none on a link to no
    /// pool.
    pub(crate) fn kept_code(&self) -> Option<purlis_core::codelink::kept::Store> {
        self.keeps_code.clone()
    }

    /// The runner a kept bundle is kept for.
    pub(crate) fn kept_for(&self) -> &str {
        self.sent_to()
    }

    /// **What a send over this link needs to choose where history comes from** (#9364): `None`
    /// on a link to no pool, or one that keeps no pools.
    pub(crate) fn forge_asks(&self) -> Option<crate::runnercode::ForgeAsks> {
        use purlis_core::poollimits::LimitId::CodeSize;
        Some(crate::runnercode::ForgeAsks {
            pool: self.pool.clone()?,
            config: self.pools_in.clone()?,
            runner: self.reached_runner().map(str::to_owned),
            leaves_this_machine: purlis_core::runners::leaves_this_machine(self.bound().pool),
            most_bytes: self.limits().in_force(CodeSize).saturating_mul(1024 * 1024),
            within: self.code_send_time(),
        })
    }

    /// **Has the runner's host fetch from a forge** (1.113, #9362), `fetch` a
    /// [`Command::FetchForge`]: the wants the clone holds after it, waited for at most `within`
    /// and the pool's wait for an answer.
    pub(crate) fn fetch_forge(
        &self,
        fetch: Command,
        within: Duration,
    ) -> Result<Vec<session::ForgeWant>, session::Refusal> {
        let unsaid = |why: &str| session::Refusal {
            code: String::new(),
            why: why.to_owned(),
            data: None,
        };
        match self.call_timed(fetch, within.saturating_add(self.answer_within())) {
            Some(Ok(Answer::ForgeFetched { held })) => Ok(held),
            Some(Ok(_)) => Err(unsaid("the runner did not say what it fetched")),
            Some(Err(refused)) => Err(refused),
            None => Err(unsaid("the runner did not answer in time")),
        }
    }

    /// Has the host let go of what it holds of the send `id`: whether it needs no telling
    /// again.
    pub(crate) fn code_drop(&self, id: purlis_session_protocol::code::SendId) -> bool {
        let asked = Command::CodeDrop { send_id: id };
        match self.call_timed(asked, self.answer_within()) {
            Some(Ok(_)) => true,
            Some(Err(refused)) => refused.code == session::UNKNOWN_COMMAND,
            None => false,
        }
    }

    fn with_pools_in(mut self, config: Option<PathBuf>) -> HostLink {
        self.pools_in = config;
        self
    }

    /// This link, kept by the window under `named` ([`Connection::link_name`]).
    fn named(mut self, named: Option<&str>) -> HostLink {
        self.named = named.map(str::to_owned);
        self
    }

    /// This link, to a runner of `pool`.
    #[cfg(test)]
    pub(crate) fn reaching(mut self, pool: Option<&str>) -> HostLink {
        self.pool = pool.map(str::to_owned);
        self
    }

    /// The pool this link reaches a runner of, where it reaches one.
    pub(crate) fn pool_reached(&self) -> Option<&str> {
        self.pool.as_deref()
    }

    /// What this link's transfers are told apart by ([`crate::runnercode::transferred_with`]).
    fn sent_to(&self) -> &str {
        crate::runnercode::transferred_with(
            self.reached.as_deref(),
            self.named.as_deref(),
            self.pool.as_deref(),
        )
    }

    /// **Where this link's transfers go, by kind** (#9338): its pool's and its runner's.
    fn bound(&self) -> crate::runnercode::Bound {
        crate::runnercode::bound_of(
            self.pools_in.as_deref(),
            self.named.as_deref().or(self.pool.as_deref()),
            self.reached_runner(),
        )
    }

    /// **This link's pool's limits, as they stand now** (spec #4275): read at each attempt, so a
    /// changed value applies with nothing restarted. Purlis's defaults on a link to no pool, or
    /// where they can't be read.
    fn limits(&self) -> purlis_core::poollimits::Chosen {
        self.pool
            .as_deref()
            .zip(self.pools_in.as_deref())
            .and_then(|(pool, config)| purlis_core::runners::chosen_limits_of(config, pool).ok())
            .unwrap_or_default()
    }

    /// `hit` in words, kept for the attempt it refused where this link is a pool's.
    fn limit_said(&self, hit: purlis_core::poollimits::LimitHit) -> String {
        match &self.pool {
            Some(pool) => purlis_core::poollimits::hit_on(pool, hit),
            None => hit.said(),
        }
    }

    /// **Who is open in `project`, asked and not waited for** (1.104, H1.1, R-630): `said` is told
    /// on the link's runtime what the host answered, whenever it does. A host older than the call
    /// refuses it as a command it does not know: [`HostUnknown::HostTooOld`]. Any other failure
    /// is the link's or the hold's, the project not held on it any more included, as after the
    /// host's restart, or the host's refusal of a chat standing in a folder it cannot name:
    /// [`HostUnknown::LinkLost`]. The asker bounds the wait. A chat the host leaves unnamed is
    /// named by the window's id for the program it runs under that number in `running`, as it
    /// is once the answer comes ([`SessionHost::known_as`], #8926).
    fn ask_who_is_open(
        &self,
        project: &str,
        running: Arc<Mutex<HashMap<u32, Program>>>,
        said: purlis_core::sweep::sweeper::Said,
    ) {
        let client = Arc::clone(&self.client);
        let project = project.to_owned();
        self.runtime.spawn(async move {
            said(match client.open_chats_of(&project).await {
                Ok(chats) => Ok(who_is_open_in(chats, |number| {
                    lock(&running).get(&number)?.chat.clone()
                })),
                Err(why) => Err(match why.refusal() {
                    Some(refused) if refused.code == session::UNKNOWN_COMMAND => {
                        HostUnknown::HostTooOld
                    }
                    _ => HostUnknown::LinkLost,
                }),
            });
        });
    }

    /// Send `command` and wait for the host's answer, from any thread: on a link to a pool's
    /// runner, for as long as the pool's limit says (spec #4275). Only the wait changes.
    pub(crate) fn call(&self, command: Command) -> Result<Answer, String> {
        use purlis_core::poollimits::LimitId::AnswerWait;
        if self.pool.is_none() {
            return self.call_within(command, ANSWER_WITHIN);
        }
        let secs = self.limits().in_force(AnswerWait);
        // Only this machine's own clock says the wait ran out: no words of a runner can.
        match self.call_timed(command, Duration::from_secs(secs)) {
            Some(answered) => answered.map_err(|refused| refused.why),
            None => {
                let hit = self.limits().waited(AnswerWait, secs, None);
                Err(format!(
                    "the runner did not answer in time: {}",
                    self.limit_said(hit)
                ))
            }
        }
    }

    /// **`command`, whose answer changes nothing here, waited for at most `within` by the
    /// thread that sends it** (#6227), and past that on the link's runtime, as long as
    /// [`Self::call`] would wait (a pool's answer wait on a runner's link): what the host
    /// refuses, or its not answering at all, is handed to `unanswered` there, whenever it is
    /// known.
    fn call_heard_late(
        &self,
        command: Command,
        within: Duration,
        unanswered: impl FnOnce(String) + Send + 'static,
    ) {
        use purlis_core::poollimits::LimitId::AnswerWait;
        let at_most = if self.pool.is_none() {
            ANSWER_WITHIN
        } else {
            Duration::from_secs(self.limits().in_force(AnswerWait))
        };
        let (answered, answer) = std::sync::mpsc::channel::<()>();
        let client = Arc::clone(&self.client);
        self.runtime.spawn(async move {
            let why = match tokio::time::timeout(at_most, client.call(command)).await {
                Ok(Ok(_)) => None,
                Ok(Err(why)) => Some(refusal_of(&why).why),
                Err(_) => {
                    purlis_core::applog::expired(HOST_ANSWER, at_most);
                    Some(NOT_IN_TIME.to_owned())
                }
            };
            if let Some(why) = why {
                unanswered(why);
            }
            let _ = answered.send(());
        });
        let _ = answer.recv_timeout(within);
    }

    /// [`Self::call`], waiting at most `within`.
    fn call_within(&self, command: Command, within: Duration) -> Result<Answer, String> {
        self.call_refused_within(command, within)
            .map_err(|refused| refused.why)
    }

    /// [`Self::call_within`], refused with the host's code where it gave one: what a browser's
    /// act, which may wait on its page, is asked with (#2013).
    pub(crate) fn call_refused_within(
        &self,
        command: Command,
        within: Duration,
    ) -> Result<Answer, purlis_session_protocol::session::Refusal> {
        self.call_timed(command, within).unwrap_or_else(|| {
            Err(purlis_session_protocol::session::Refusal {
                code: String::new(),
                why: NOT_IN_TIME.to_owned(),
                data: None,
            })
        })
    }

    /// The host's answer to `command`, or `None` where `within` ran out first.
    fn call_timed(
        &self,
        command: Command,
        within: Duration,
    ) -> Option<Result<Answer, purlis_session_protocol::session::Refusal>> {
        let (answered, answer) = std::sync::mpsc::channel();
        let client = Arc::clone(&self.client);
        self.runtime.spawn(async move {
            let _ = answered.send(client.call(command).await);
        });
        match answer.recv_timeout(within) {
            Ok(answered) => Some(answered.map_err(|why| refusal_of(&why))),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                purlis_core::applog::expired(HOST_ANSWER, within);
                None
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Some(Err(purlis_session_protocol::session::Refusal {
                    code: String::new(),
                    why: "the session host's link ended".to_owned(),
                    data: None,
                }))
            }
        }
    }

    /// [`Self::call`], for a command of a chat's start (#4264): waits until the host answers, its
    /// link ends or the person cancels.
    ///
    /// A hold or a deal nobody can cancel, a dispatch's, may run under the lock the window's own
    /// commands wait on, so it keeps a quick command's limit.
    fn call_of_a_start(&self, command: Command) -> Result<Answer, String> {
        if !can_be_cancelled() {
            // It may run under a lock window commands wait on: never a pool's raised wait.
            return self.call_within(command, ANSWER_WITHIN);
        }
        self.call_until_answered(command)
    }

    /// **A start's hold, answered or not** (#4536): the host's own refusal apart from what this
    /// window found itself (no answer in `within`, the link ended, the person cancelled), so a
    /// runner's words are never taken for this machine's finding. `within` is none where only
    /// the host's answer, its link's end or a cancel ends the wait.
    fn call_held_for_a_start(
        &self,
        command: Command,
        within: Option<Duration>,
    ) -> Result<Answer, Unanswered> {
        let (answered, answer) = std::sync::mpsc::channel();
        let client = Arc::clone(&self.client);
        self.runtime.spawn(async move {
            let _ = answered.send(client.call(command).await);
        });
        let mut patience = within.map(Patience::new);
        loop {
            match answer.recv_timeout(LOOKS_FOR_A_CANCEL_EVERY) {
                Ok(said) => {
                    if let Some(patience) = &mut patience {
                        patience.answered();
                    }
                    return said.map_err(|why| match why.refusal() {
                        Some(refused) => Unanswered::Host(refused.clone()),
                        None => Unanswered::Here(why.to_string()),
                    });
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(Unanswered::Here("the session host's link ended".to_owned()));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    if can_be_cancelled() && was_cancelled() =>
                {
                    return Err(Unanswered::Here(START_CANCELLED.to_owned()));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    if patience.as_mut().is_some_and(Patience::ran_out) =>
                {
                    let waited = patience.as_mut().map_or(Duration::ZERO, |patience| {
                        patience.gave_up();
                        patience.waited
                    });
                    purlis_core::applog::expired(HOST_ANSWER, waited);
                    return Err(Unanswered::Here(NOT_IN_TIME.to_owned()));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Waits until the host answers, its link ends or the person cancels, where one can.
    fn call_until_answered(&self, command: Command) -> Result<Answer, String> {
        let (answered, answer) = std::sync::mpsc::channel();
        let client = Arc::clone(&self.client);
        self.runtime.spawn(async move {
            let _ = answered.send(client.call(command).await);
        });
        loop {
            match answer.recv_timeout(LOOKS_FOR_A_CANCEL_EVERY) {
                Ok(said) => return said.map_err(|why| why.to_string()),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("the session host's link ended".to_owned());
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if was_cancelled() => {
                    return Err(START_CANCELLED.to_owned());
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// [`Self::call_of_a_start`] for a command whose answer must be heard, or what it made is left
    /// behind or misread: a Cancel does not end this wait, and the start stops right after it.
    fn call_heard_in_a_start(&self, command: Command) -> Result<Answer, String> {
        if can_be_cancelled() {
            self.call_within(command, UNTIL_THE_HOST_SAYS)
        } else {
            self.call(command)
        }
    }

    /// **Starts a program, waiting as a start does** (#4264). Where the person cancels, what the
    /// host answers after goes to `late`: the window's giving up and the answer's arrival are
    /// decided under one lock, so a chat that comes up after is never left running unseen.
    ///
    /// **A start nobody can cancel, on a pool's runner, waits at most the pool's answer wait**
    /// (#4988): a launch's put-back and a dispatch have no Cancel, and a runner that keeps its link
    /// and never answers held one for 4 minutes, until the pool's follow-up removed it. Past the
    /// wait it gives up as a Cancel does, and what the runner answers after goes to `late` too.
    fn call_start(
        &self,
        start: StartProgram,
        late: impl FnOnce(Result<Answer, session::CallError>, Arc<Client>) + Send + 'static,
    ) -> Result<Answer, session::Refusal> {
        use purlis_core::poollimits::LimitId::AnswerWait;
        // The window's wait for a program to start, over the link and the relay if any (#7182).
        let step = purlis_session_protocol::steps::begin(
            purlis_session_protocol::steps::Name::StartProgramCall,
        );
        let start = with_this_threads_start(start);
        // A shell is started on a full runner too, so one says nothing of its room.
        let asks_for_room = start.kind == ProgramKind::Harness;
        let named = start
            .start
            .as_deref()
            .and_then(purlis_session_protocol::steps::StartId::parse);
        let mut waits = (self.pool.is_some() && !can_be_cancelled())
            .then(|| Patience::new(Duration::from_secs(self.limits().in_force(AnswerWait))));
        let (answered, answer) = std::sync::mpsc::channel();
        let waited_for = Arc::new(Mutex::new(Some(answered)));
        let client = Arc::clone(&self.client);
        self.runtime.spawn({
            let waited_for = Arc::clone(&waited_for);
            async move {
                let said = client.call(Command::StartProgram(Box::new(start))).await;
                let waiting = lock(&waited_for).take();
                match waiting {
                    Some(answered) => {
                        let _ = answered.send(said);
                    }
                    None => {
                        let _ = tokio::task::spawn_blocking(move || late(said, client)).await;
                    }
                }
            }
        });
        let mut making_room = MakingRoom::default();
        let said = loop {
            step.inside(|| making_room.looks(&self.shared));
            if let Some(waits) = &mut waits {
                waits.looks(self.shared.runner_makes_room.load(Ordering::SeqCst));
            }
            match answer.recv_timeout(LOOKS_FOR_A_CANCEL_EVERY) {
                Ok(said) => {
                    if let Some(waits) = &mut waits {
                        waits.answered();
                    }
                    break said;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(session::Refusal {
                        code: String::new(),
                        why: "the session host's link ended".to_owned(),
                        data: None,
                    });
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if was_cancelled() => {
                    // Taken before this gave up: its answer is on its way.
                    if lock(&waited_for).take().is_some() {
                        // The person's Cancel, not a refusal of the start.
                        step.cancelled();
                        return Err(session::Refusal {
                            code: CANCELLED.to_owned(),
                            why: START_CANCELLED.to_owned(),
                            data: None,
                        });
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    if step.inside(|| waits.as_mut().is_some_and(Patience::ran_out)) =>
                {
                    // Only this machine's own clock says the wait ran out: no words of a runner can.
                    if lock(&waited_for).take().is_some() {
                        let secs = waits.as_mut().map_or(0, |waits| {
                            waits.gave_up();
                            waits.waited.as_secs()
                        });
                        let hit = self.limits().waited(AnswerWait, secs, None);
                        // The runner may still start the program after this (its answer goes to
                        // `late`): the window gave up, the start was not refused.
                        step.gave_up();
                        return Err(session::Refusal {
                            code: WAITED_OUT.to_owned(),
                            why: format!(
                                "the runner did not answer in time: {}",
                                self.limit_said(hit)
                            ),
                            data: None,
                        });
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        drop(making_room);
        let answer = said.map_err(|why| {
            why.refusal().cloned().unwrap_or_else(|| session::Refusal {
                code: String::new(),
                why: why.to_string(),
                data: None,
            })
        });
        // Said once for the pool, in the words its Notice has (#10752).
        let answer = match (answer, self.pool_reached()) {
            (Err(refusal), Some(pool)) => Err(match no_room_of(&refusal) {
                Some(data) => session::Refusal {
                    why: purlis_core::poolroom::refused(pool, &data),
                    ..refusal
                },
                None => refusal,
            }),
            (Ok(answer), Some(pool)) if asks_for_room => {
                purlis_core::poolroom::had_room(pool);
                Ok(answer)
            }
            (answer, _) => answer,
        };
        // A Cancel the host answers with its own refusal is a cancel, not a refused start.
        if matches!(&answer, Err(refusal) if refusal.code == CANCELLED) {
            step.cancelled();
            return answer;
        }
        if let (Ok(Answer::ProgramStarted { program, .. }), Some(named)) = (&answer, named) {
            // One that ended before its answer came is drawn by nothing: kept, it would stay.
            self.shared.with_starts(|starts| {
                if !lock(&self.shared.unclaimed_ends).holds(program) {
                    starts.keep(program.clone(), named);
                }
            });
        }
        start_step_ends(step, answer)
    }

    /// The Start `program` was started for, taken (#7864): the first view drawn of it names it,
    /// and none after does.
    fn start_of(&self, program: &str) -> Option<purlis_session_protocol::steps::StartId> {
        self.shared.with_starts(|starts| starts.take(program))
    }

    /// Send `command` and do not wait for its answer: what it refuses is logged.
    pub(crate) fn send(&self, command: Command) {
        let client = Arc::clone(&self.client);
        self.runtime.spawn(async move {
            let word = command.word();
            if let Err(why) = client.call(command).await {
                tracing::warn!("purlis: the session host refused `{word}`: {why}");
            }
        });
    }

    /// **Has the host take `refs` into `repo` of `project`, from the bundle at `bundle`** (1.34,
    /// #2046): an empty code stream where there is none, so the refs are moved from what the
    /// repository holds. `checkout` is checked out where the repository has nothing checked out
    /// yet. Answers every branch and snapshot the repository holds after it, from any thread but
    /// the link's runtime.
    #[cfg(test)]
    pub(crate) fn send_code(
        &self,
        project: &str,
        repo: &str,
        refs: Vec<session::CodeRef>,
        checkout: Option<String>,
        bundle: Option<&Path>,
    ) -> Result<Vec<session::CodeRef>, NotSent> {
        let whole = ThisTry {
            named: None,
            left: Duration::MAX,
            progress: None,
        };
        self.send_code_within(project, repo, refs, checkout, bundle, Vec::new(), whole)
    }

    /// One try of a send of a repository's code, which has `left` of its time (#9347). `shallow`
    /// names the commits the bundle carries without their parents, for the runner to record first
    /// (1.118, #9929): none but where it said it does ([`Self::cut`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_code_within(
        &self,
        project: &str,
        repo: &str,
        refs: Vec<session::CodeRef>,
        checkout: Option<String>,
        bundle: Option<&Path>,
        shallow: Vec<String>,
        this: ThisTry,
    ) -> Result<Vec<session::CodeRef>, NotSent> {
        let ThisTry {
            named,
            left,
            progress,
        } = this;
        if self.version() < MOVES_CODE {
            return Err(moves_no_code().into());
        }
        // Timed as the start's `code_send` (#7864): the bundle's stream and the host's take.
        use purlis_session_protocol::steps::{Name, begin};
        let restarted = named.as_ref().is_some_and(|named| named.restarted);
        let step = begin(if restarted {
            Name::CodeResend
        } else {
            Name::CodeSend
        });
        let (project, repo) = (project.to_owned(), repo.to_owned());
        let held = self
            .held_for_a_start(bundle)?
            .named(named)
            .within_at_most(left);
        let given = held.given;
        // What the start's progress says of its time left (#9928): this try's share of the
        // pool's Code send time.
        step.gives_up_within(held.within);
        held.tells(progress.as_ref());
        let sent = self.send_in_its_step(step, bundle, held, move |client, transfer| {
            Box::pin(async move {
                client
                    .take_code_cut(&project, &repo, transfer, refs, checkout, given, shallow)
                    .await
            })
        });
        if let (Ok(_), Some(pool)) = (&sent, self.pool_reached()) {
            purlis_core::poolroom::had_room(pool);
        }
        sent
    }

    /// **One send, timed as `step`** (#3070): how much of it has gone on the start's step line as
    /// it goes, and its line's cause where this window knows it: `stalled` where nothing of it
    /// moved for its stall bound, `ended` where its link ended under it (#8495).
    fn send_in_its_step<T: Send + 'static>(
        &self,
        mut step: purlis_session_protocol::steps::Step,
        file: Option<&Path>,
        held: SendHeld,
        ask: impl FnOnce(Arc<Client>, u64) -> Transferred<T>,
    ) -> Result<T, NotSent> {
        step.moving(&held.moved, held.bytes);
        let sent = self.write_on_a_stream(file, held, ask);
        // The person's Cancel once the send had all gone, which the host may have taken (#8527),
        // or its link ending then (#8550): a wait given up on, never a Cancel of a send that did
        // not happen, nor a refusal of one. A link that ended keeps its cause.
        if let Err(not_sent @ NotSent { reached: true, .. }) = &sent {
            if let Some(cause) = not_sent.cause {
                step.found(cause);
            }
            step.gave_up();
            return sent;
        }
        // The person's Cancel, not a refusal of the send (#8496).
        if sent.as_ref().is_err_and(|not_sent| not_sent.cancelled) {
            step.cancelled();
            return sent;
        }
        if let Err(NotSent {
            cause: Some(cause), ..
        }) = &sent
        {
            step.found(*cause);
        }
        step.ended(sent)
    }

    /// **Has the host take a moving chat's work tree over** (1.44, #2048): `refs`, the branch
    /// `checkout` and its snapshot, from the bundle at `bundle`. Refused in purlis's words by a
    /// host before 1.44, which would not read it as a move.
    pub(crate) fn send_work(
        &self,
        project: &str,
        repo: &str,
        refs: Vec<session::CodeRef>,
        checkout: String,
        bundle: Option<&Path>,
        this: ThisTry,
    ) -> Result<Vec<session::CodeRef>, NotSent> {
        self.moves_chats()?;
        let (project, repo) = (project.to_owned(), repo.to_owned());
        let held = self
            .held_for_a_send(bundle)?
            .named(this.named)
            .within_at_most(this.left);
        held.tells(this.progress.as_ref());
        let given = held.given;
        self.write_on_a_stream(bundle, held, move |client, transfer| {
            Box::pin(async move {
                client
                    .take_work_held(&project, &repo, transfer, refs, checkout, given)
                    .await
            })
        })
    }

    /// **Has the host keep a moving chat's conversation** (1.44, #2048), from `file`.
    pub(crate) fn send_conversation(
        &self,
        project: &str,
        carried: &purlis_host::Carried,
        file: &Path,
    ) -> Result<(), NotSent> {
        self.moves_chats()?;
        let (project, carried) = (project.to_owned(), carried.clone());
        let held = SendHeld::fixed(self.most_bundle_bytes);
        self.write_on_a_stream(Some(file), held, move |client, transfer| {
            Box::pin(async move {
                client
                    .take_conversation(
                        &project,
                        transfer,
                        &carried.workspace,
                        &carried.profile,
                        &carried.conversation,
                        &carried.file,
                    )
                    .await
            })
        })
    }

    /// **Has the host write a bundle of `repo`'s branches in `project` into `into`** (1.34,
    /// #2046), leaving out what `have` reaches. Answers its branches, and whether a bundle came:
    /// none where the window lacks nothing.
    pub(crate) fn fetch_code(
        &self,
        project: &str,
        repo: &str,
        have: Vec<String>,
        into: &Path,
    ) -> Result<(Vec<session::CodeRef>, bool), NotSent> {
        if self.version() < MOVES_CODE {
            return Err(moves_no_code().into());
        }
        let (project, repo) = (project.to_owned(), repo.to_owned());
        self.read_from_a_stream(
            into,
            purlis_session_protocol::code::STALLS_AFTER,
            move |client, transfer| {
                Box::pin(async move { client.give_code(&project, &repo, transfer, have).await })
            },
        )
        .map(|(heads, read)| (heads, read > 0))
    }

    /// **Whether the host records its chats' turns** (1.78, #5427): it gives them with its code
    /// and undoes one. A host before records none, and the window says why such a chat has no
    /// turn.
    pub(crate) fn knows_turns(&self) -> bool {
        self.version() >= session::KNOWS_TURNS
    }

    /// Whether this host starts a chat in a branch folder of its own clone (1.111, #9608).
    pub(crate) fn knows_branch_folders(&self) -> bool {
        self.version() >= session::KNOWS_BRANCH_FOLDERS
    }

    /// [`Self::fetch_code`], with the repository's turns among the refs answered (1.78, #5427):
    /// only of a host that [`Self::knows_turns`].
    pub(crate) fn fetch_code_with_turns(
        &self,
        project: &str,
        repo: &str,
        have: Vec<String>,
        into: &Path,
    ) -> Result<(Vec<session::CodeRef>, bool), NotSent> {
        if !self.knows_turns() {
            return Err("the runner is too old to record its chats' turns"
                .to_owned()
                .into());
        }
        let (project, repo) = (project.to_owned(), repo.to_owned());
        self.read_from_a_stream(
            into,
            purlis_session_protocol::code::STALLS_AFTER,
            move |client, transfer| {
                Box::pin(async move {
                    client
                        .give_code_with_turns(&project, &repo, transfer, have)
                        .await
                })
            },
        )
        .map(|(heads, read)| (heads, read > 0))
    }

    /// **Has the host undo `turn` of a chat it runs** in `workspace`'s clone `repo` of `project`,
    /// its branch folder `piece` where one is named (1.78, #5427): answered
    /// [`Answer::TurnUndone`] or [`Answer::UndoWaits`], or refused in the host's words.
    pub(crate) fn undo_turn(
        &self,
        project: &str,
        place: &purlis_core::files::turns::Place,
        turn: &purlis_core::files::TurnKey,
    ) -> Result<Answer, String> {
        if !self.knows_turns() {
            return Err("the runner is too old to undo a turn of its chats".to_owned());
        }
        self.call(Command::UndoTurn {
            project: project.to_owned(),
            workspace: place.ws.clone(),
            repo: place.repo.clone(),
            piece: place.piece.clone(),
            chat: turn.chat.clone(),
            number: turn.number,
        })
    }

    /// [`Self::fetch_code`], with the work tree's uncommitted work as its branch's snapshot, as
    /// a chat moves off the host (1.44, #2048).
    pub(crate) fn fetch_work(
        &self,
        project: &str,
        repo: &str,
        have: Vec<String>,
        into: &Path,
    ) -> Result<(Vec<session::CodeRef>, bool), String> {
        self.moves_chats()?;
        let (project, repo) = (project.to_owned(), repo.to_owned());
        self.read_from_a_stream(
            into,
            purlis_session_protocol::code::STALLS_AFTER,
            move |client, transfer| {
                Box::pin(async move { client.give_work(&project, &repo, transfer, have).await })
            },
        )
        .map(|(heads, read)| (heads, read > 0))
        .map_err(String::from)
    }

    /// **Has the host write a moving chat's conversation into `into`** (1.44, #2048). Answers
    /// where its harness keeps it there.
    pub(crate) fn fetch_conversation(
        &self,
        project: &str,
        carried: &purlis_host::Carried,
        into: &Path,
    ) -> Result<String, String> {
        self.moves_chats()?;
        let (project, carried) = (project.to_owned(), carried.clone());
        self.read_from_a_stream(
            into,
            purlis_session_protocol::code::STALLS_AFTER,
            move |client, transfer| {
                Box::pin(async move {
                    client
                        .give_conversation(
                            &project,
                            transfer,
                            &carried.workspace,
                            &carried.profile,
                            &carried.conversation,
                        )
                        .await
                })
            },
        )
        .map(|(file, _)| file)
        .map_err(String::from)
    }

    /// **The clones the host holds in `workspace`** of `project` (1.51, #3811), by their folder
    /// names, with the `origin` URL it names for each it can (1.54, #3985), its word alone:
    /// `None` from a host before 1.51, which cannot say, so a clone it made stays there.
    pub(crate) fn clones_of(
        &self,
        project: &str,
        workspace: &str,
    ) -> Result<Option<ClonesHeld>, String> {
        if !self.names_its_clones() {
            return Ok(None);
        }
        match self.call(Command::ClonesOf {
            project: project.to_owned(),
            workspace: workspace.to_owned(),
        })? {
            Answer::Clones { repos, origins } => Ok(Some((repos, origins))),
            _ => Err("the runner did not say which clones it holds".to_owned()),
        }
    }

    /// Whether the runner knows the request for a folder whose work is fetched (1.141, #10328).
    pub(crate) fn lets_folders_go(&self) -> bool {
        self.version() >= session::LETS_FOLDERS_GO
    }

    /// **What became of the branch folder `asked` names in `project`**, whose work this machine
    /// has fetched (1.141, #10328): the runner decides it. `None` from a host before 1.141, which
    /// keeps its folders. It waits longer than for any answer, as the runner may first wait for a
    /// closed program to end, or for a look at its disk.
    pub(crate) fn let_folder_go(
        &self,
        project: &str,
        asked: session::FetchedFolder,
    ) -> Result<Option<session::FolderCameTo>, String> {
        if !self.lets_folders_go() {
            return Ok(None);
        }
        let command = Command::LetFolderGo {
            project: project.to_owned(),
            fetched: asked,
        };
        match self.call_within(command, self.answer_within() + LETS_GO_WITHIN)? {
            Answer::FolderLetGo { came_to } => Ok(Some(came_to)),
            _ => Err("the runner did not say what became of a folder".to_owned()),
        }
    }

    /// **The commits the host holds of `repo` in `project`** (1.100, #7866), by the branches and
    /// snapshots a take there answers: none where it holds no such repository yet, and `None`
    /// from a host before 1.100, which cannot say. With what it can do with code (1.109, #9345):
    /// none from a host or relay before 1.109.
    pub(crate) fn heads_held(
        &self,
        project: &str,
        repo: &str,
    ) -> Result<Option<session::HeadsHeld>, String> {
        if self.version() < session::KNOWS_HEADS_HELD {
            return Ok(None);
        }
        match self.call(Command::HeadsHeld {
            project: project.to_owned(),
            repo: repo.to_owned(),
            waits: false,
        })? {
            Answer::Code { heads, abilities } => {
                let resumes = abilities.contains(&session::Ability::Resumes);
                self.shared.runner_resumes.store(resumes, Ordering::SeqCst);
                let cuts = abilities.contains(&session::Ability::CutsShallow);
                self.shared.runner_cuts.store(cuts, Ordering::SeqCst);
                Ok(Some(session::HeadsHeld { heads, abilities }))
            }
            _ => Err("the runner did not say which commits it holds".to_owned()),
        }
    }

    /// Whether the runner last said it resumes a send (#9355).
    pub(crate) fn runner_resumes(&self) -> bool {
        self.shared.runner_resumes.load(Ordering::SeqCst)
    }

    /// **How a send that stands on nothing the runner holds is cut** (#9929): the tips alone where
    /// the runner last said it records a cut, else the whole history.
    pub(crate) fn cut(&self) -> purlis_core::codelink::Cut {
        if self.shared.runner_cuts.load(Ordering::SeqCst) {
            purlis_core::codelink::Cut::Tips
        } else {
            purlis_core::codelink::Cut::Whole
        }
    }

    /// **How much the runner holds of the send `id`** (1.114), and those bytes' SHA-256. One
    /// that did not say is a try of that send that did not land, under its own code.
    pub(crate) fn code_resume(
        &self,
        id: purlis_session_protocol::code::SendId,
    ) -> Result<(u64, purlis_session_protocol::code::BundleSha256), NotSent> {
        let asked = Command::CodeResume { send_id: id };
        let refused = |code: &str, why: String| NotSent {
            refused: true,
            code: code.to_owned(),
            ..NotSent::from(why)
        };
        match self.call_timed(asked, self.answer_within()) {
            Some(Ok(Answer::Resume { bytes_held, sha256 })) => Ok((bytes_held, sha256)),
            Some(Ok(_)) => Err(NotSent::from(
                "the runner did not say how much of the send it holds".to_owned(),
            )),
            Some(Err(refusal)) => Err(refused(&refusal.code, refusal.why)),
            None => Err(refused(
                session::NOT_ANSWERED,
                "the runner did not say how much of the send it holds".to_owned(),
            )),
        }
    }

    /// **The pool's answer wait, run out of after `waited`**, in its words and kept for the
    /// attempt it ended, as every wait for a runner's answer that runs out is (#8527). `None` on
    /// a link to no pool, which has no such limit.
    fn answer_waited_out(&self, waited: Duration) -> Option<String> {
        use purlis_core::poollimits::LimitId::AnswerWait;
        self.pool.as_ref()?;
        let hit = self.limits().waited(AnswerWait, waited.as_secs(), None);
        Some(self.limit_said(hit))
    }

    /// How long this link waits for any answer.
    pub(crate) fn answer_within(&self) -> Duration {
        if self.pool.is_some() {
            use purlis_core::poollimits::LimitId::AnswerWait;
            Duration::from_secs(self.limits().in_force(AnswerWait))
        } else {
            ANSWER_WITHIN
        }
    }

    /// How long a fresh runner's proof waits for its list (#5312): the host's limit for looking
    /// through every file of its image the task could have changed, on top of the wait for any
    /// answer. Never for a call that may run under a lock the window's commands wait on.
    pub(crate) fn proof_within(&self) -> Duration {
        purlis_core::codelink::held::LOOK_WITHIN + self.answer_within()
    }

    /// **Every repository the host holds in the projects it keeps** (1.69, #4569), with what it
    /// could not look through, waiting at most `within`, and said why where that ran out: `None`
    /// from a host before 1.69, which cannot say.
    pub(crate) fn repos_held_within(&self, within: Duration) -> Result<Option<ReposHeld>, String> {
        self.repos_held_unless_late(within).unwrap_or_else(|| {
            let waited = if within.as_secs() < 60 {
                format!("{} seconds", within.as_secs())
            } else {
                purlis_core::poollimits::Unit::Minutes.said(within.as_secs().div_ceil(60))
            };
            Err(format!(
                "it did not answer within {waited}, so purlis can't tell all its work is here. {}",
                purlis_core::codelink::held::WHAT_HELPS_A_CHECK
            ))
        })
    }

    /// [`Self::repos_held_within`], or `None` where `within` ran out, which only this machine's own
    /// clock says.
    fn repos_held_unless_late(
        &self,
        within: Duration,
    ) -> Option<Result<Option<ReposHeld>, String>> {
        if self.version() < session::KNOWS_REPOS_HELD {
            return Some(Ok(None));
        }
        Some(match self.call_timed(Command::ReposHeld, within)? {
            Ok(Answer::ReposHeld { repos, unread }) => Ok(Some((repos, unread))),
            Ok(_) => Err("the runner did not say which repositories it holds".to_owned()),
            Err(refused) => Err(refused.why),
        })
    }

    /// Whether the host names where each clone it holds came from (1.54, #3985), so a clone it
    /// made comes back with its remote.
    pub(crate) fn names_clone_origins(&self) -> bool {
        self.version() >= session::KNOWS_CLONE_ORIGINS
    }

    /// Whether the host names the clones it holds in a workspace (1.51, #3811), so a chat moving
    /// off it brings back a clone it made.
    pub(crate) fn names_its_clones(&self) -> bool {
        self.version() >= session::KNOWS_CLONES_OF
    }

    /// Refused in purlis's words where the host is before 1.44 and moves no chat.
    pub(crate) fn moves_chats(&self) -> Result<(), String> {
        if self.version() < session::MOVES_CHATS {
            return Err(format!(
                "the host this chat would move to or from is from a purlis before session \
                 protocol {}.{}, which moves no chat. Update it to this purlis's version.",
                session::MOVES_CHATS.major,
                session::MOVES_CHATS.minor
            ));
        }
        Ok(())
    }

    /// **What a send of the bundle at `bundle` is held to**, by the pool's limits as they stand
    /// (spec #4275), or the limit it is already over: measured here, never a number a runner
    /// said, so nothing has gone yet. A runner before 1.65 holds a send to its own bounds
    /// whatever it is told, so they are the highest it can be there.
    fn held_for_a_send(&self, bundle: Option<&Path>) -> Result<SendHeld, String> {
        use purlis_core::poollimits::LimitId::{CodeSendTime, CodeSize};
        use purlis_session_protocol::code::MOST_BUNDLE_BYTES;
        const MIB: u64 = 1 << 20;
        let limits = self.limits();
        let older = self.version() < session::KNOWS_CODE_HELD;
        let size_highest = older.then_some(MOST_BUNDLE_BYTES / MIB);
        let time_highest = older.then_some(purlis_host::TRANSFER_WITHIN.as_secs() / 60);
        let held_to =
            |value: u64, highest: Option<u64>| highest.map_or(value, |top| top.min(value));
        let mib = held_to(limits.in_force(CodeSize), size_highest);
        let minutes = held_to(limits.in_force(CodeSendTime), time_highest);
        let most = mib.saturating_mul(MIB);
        let size = bundle
            .and_then(|bundle| std::fs::metadata(bundle).ok())
            .map_or(0, |file| file.len());
        if size > most {
            let hit = limits.hit(CodeSize, mib, size.div_ceil(MIB), size_highest);
            return Err(self.limit_said(hit));
        }
        let within = Duration::from_secs(minutes.saturating_mul(60));
        Ok(SendHeld {
            most,
            within,
            given: (!older).then_some(session::CodeHeld {
                most_bytes: most,
                within_secs: within.as_secs(),
                // So a send given up on is never taken short (1.103, #3070).
                bytes: bundle.is_some().then_some(size),
                send_id: None,
                sha256: None,
                from: None,
            }),
            late: Some(limits.waited(CodeSendTime, minutes, time_highest)),
            stalls_after: purlis_session_protocol::code::STALLS_AFTER,
            opens_within: None,
            moved: purlis_session_protocol::code::Moved::default(),
            bytes: size,
            from: 0,
            // The pool's answer wait, as any answer from its runner (#8527).
            answered_after_a_cancel: self.answer_within(),
        })
    }

    /// [`Self::held_for_a_send`], for a start's own send (#3070): its host opens the code stream
    /// as it is asked, so a stream not open within the stall bound is a stall. A move waits its
    /// whole time for it.
    fn held_for_a_start(&self, bundle: Option<&Path>) -> Result<SendHeld, String> {
        Ok(SendHeld {
            opens_within: Some(purlis_session_protocol::code::STALLS_AFTER),
            ..self.held_for_a_send(bundle)?
        })
    }

    /// One transfer the client writes: `ask` names it, and `file`'s bytes, where there is one,
    /// go on the code stream the host opens for it, at most what `held` says. Run out of its
    /// time, by this machine's own clock, it says the limit it hit, whatever a runner said.
    fn write_on_a_stream<T: Send + 'static>(
        &self,
        file: Option<&Path>,
        held: SendHeld,
        ask: impl FnOnce(Arc<Client>, u64) -> Transferred<T>,
    ) -> Result<T, NotSent> {
        let transfer = self.next_transfer();
        crate::runnercode::said_starting(transfer, self.bound(), self.sent_to());
        let stream = self.stream_for(transfer);
        let SendHeld {
            most,
            within,
            late,
            stalls_after,
            opens_within,
            moved,
            answered_after_a_cancel,
            from,
            ..
        } = held;
        let asked = ask(Arc::clone(&self.client), transfer);
        let file = file.map(Path::to_path_buf);
        let graced = tokio::time::Instant::now() + within + ANSWER_WITHIN;
        let all_gone = AllGone {
            gone: Arc::new(AtomicBool::new(false)),
            answered_within: answered_after_a_cancel,
        };
        let gone = Arc::clone(&all_gone.gone);
        let went = Arc::clone(&all_gone.gone);
        // Past `graced`, so this send's own clock says it ran out, not this bound, by one answer
        // wait: a Cancel after the last byte waits that long for the host's answer (#8527).
        let until = Instant::now() + within + ANSWER_WITHIN + answered_after_a_cancel;
        let sent = self.transfer_until::<_, NotSent>(transfer, until, Some(all_gone), async move {
            // Set by the write as its last byte goes, and read by how the send ends (#8550).
            let gone: &AtomicBool = &gone;
            let writing = async move {
                // Nothing moves while the runner has yet to open the stream either (#3070).
                let opens_within = opens_within.unwrap_or(within + ANSWER_WITHIN);
                let mut stream = tokio::time::timeout(opens_within, stream)
                    .await
                    .map_err(|_| {
                        stalled_said(format!(
                            "the code send stalled: the runner did not open its code stream \
                         within {} seconds, so it was given up",
                            opens_within.as_secs()
                        ))
                    })?
                    .map_err(|_| ended_said(no_code_stream()))?;
                write_the_bundle(&mut stream, file, from, most, stalls_after, &moved, gone).await?;
                // Held until the host answers: let go of, the host could read its end early.
                Ok::<_, NotSent>(stream)
            };
            a_send_ends(asked, writing, within, graced, gone).await
        });
        let sent = sent.map_err(|not_sent| NotSent {
            went: went.load(Ordering::SeqCst),
            ..not_sent
        });
        // Said once for the pool, in the words its Notice has (#10752).
        let sent = sent.map_err(|mut not_sent| {
            if let Some((data, pool)) = not_sent.no_room.take().zip(self.pool_reached()) {
                not_sent.why = purlis_core::poolroom::refused(pool, &data);
            }
            not_sent
        });
        // **The runner gave the send up at the time it was held to** (#9928): that is this pool's
        // Longest code send, said as the limit it is, with what to raise it to, and kept for the
        // attempt as one, never the runner's bare `out_of_time`.
        let sent = sent.map_err(|not_sent| match late {
            Some(hit) if not_sent.code == session::OUT_OF_TIME => NotSent {
                why: format!(
                    "{}. The runner said: {}",
                    self.limit_said(hit),
                    not_sent.why
                ),
                ..not_sent
            },
            _ => not_sent,
        });
        let also = match sent? {
            Ok(answer) => return Ok(answer),
            Err(also) => also,
        };
        let said = late.map_or_else(
            || "the host did not finish moving the code in time".to_owned(),
            |hit| self.limit_said(hit),
        );
        // Its time ran out, whatever was refused within it: a send made again would too.
        Err(NotSent::from(match also {
            Some(also) => format!("{said}. The host also said: {also}"),
            None => said,
        }))
    }

    /// One transfer the host writes: `ask` names it, and the bytes the host writes on the code
    /// stream it opens for it go into `into`, at most the link's bound. Answers the host's
    /// answer and how many bytes came. Given up as stalled where its stream is not open within
    /// `stalls_after`, or nothing comes for as long after its first byte (#8497). One larger
    /// than either end's bound is refused under [`session::TOO_LARGE`] (#9793).
    fn read_from_a_stream<T: Send + 'static>(
        &self,
        into: &Path,
        stalls_after: Duration,
        ask: impl FnOnce(Arc<Client>, u64) -> Transferred<T>,
    ) -> Result<(T, u64), NotSent> {
        let transfer = self.next_transfer();
        crate::runnercode::said_starting(transfer, self.bound(), self.sent_to());
        let stream = self.stream_for(transfer);
        let most = self.most_bundle_bytes;
        let asked = ask(Arc::clone(&self.client), transfer);
        let into = into.to_path_buf();
        self.transfer(transfer, purlis_host::TRANSFER_WITHIN, async move {
            let reading = async move {
                // Every host opens a fetch's stream before it bundles (#8497), so one not open
                // within the stall bound is a link gone quiet, never a large repository.
                let mut stream = tokio::time::timeout(stalls_after, stream)
                    .await
                    .map_err(|_| {
                        format!(
                            "the fetch from the runner stalled: the runner did not open its \
                             stream within {} seconds, so it was given up",
                            stalls_after.as_secs()
                        )
                    })?
                    .map_err(|_| no_code_stream())?;
                let mut file = tokio::fs::File::create(&into)
                    .await
                    .map_err(|why| format!("the bundle could not be kept: {why}"))?;
                // Its stall clock starts at the first byte (#8497): the host bundles before it,
                // so a large repository's first byte may come long after the stream opened.
                let read = purlis_session_protocol::code::copy_fetched(
                    &mut stream,
                    &mut file,
                    most,
                    stalls_after,
                )
                .await
                .map_err(|why| NotSent {
                    code: match why {
                        purlis_session_protocol::code::Unread::TooLarge { .. } => {
                            session::TOO_LARGE.to_owned()
                        }
                        _ => String::new(),
                    },
                    ..NotSent::from(why.to_string())
                })?;
                tokio::io::AsyncWriteExt::flush(&mut file)
                    .await
                    .map_err(|why| format!("the bundle could not be kept: {why}"))?;
                Ok::<u64, NotSent>(read)
            };
            tokio::pin!(asked, reading);
            tokio::select! {
                answered = &mut asked => {
                    let answer = answered.map_err(code_not_sent)?;
                    Ok((answer, reading.await?))
                }
                read = &mut reading => {
                    let read = read?;
                    let answer = asked.await.map_err(code_not_sent)?;
                    Ok((answer, read))
                }
            }
        })
    }

    /// A transfer number this link has not named before.
    fn next_transfer(&self) -> u64 {
        static TRANSFERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        TRANSFERS.fetch_add(1, Ordering::Relaxed)
    }

    /// The code stream the host will open for `transfer`, once it does: asked for before the
    /// command goes, so a stream that comes first is never missed.
    fn stream_for(
        &self,
        transfer: u64,
    ) -> tokio::sync::oneshot::Receiver<purlis_session_protocol::link::Stream> {
        let (taker, stream) = tokio::sync::oneshot::channel();
        lock(&self.shared.transfers).insert(transfer, taker);
        stream
    }

    /// Run one transfer on the link's runtime and wait for it, at most `within`, the host's
    /// bound on it, and the time to hear its answer; the stream it waited for is let go of
    /// whatever the outcome.
    ///
    /// **The person's Cancel of the start it is for ends it at once** (#8496): the transfer is
    /// stopped and its stream let go of, which the host reads as the stream's end, so a send cut
    /// short of the length it named is never taken (1.103's `CodeHeld.bytes`). One whose outcome
    /// lands as the Cancel is seen keeps it (#8512). A fetch obeys it too.
    fn transfer<T: Send + 'static, E: From<String> + From<Cancelled> + Send + 'static>(
        &self,
        transfer: u64,
        within: Duration,
        moving: impl std::future::Future<Output = Result<T, E>> + Send + 'static,
    ) -> Result<T, E> {
        self.transfer_until(
            transfer,
            Instant::now() + within + ANSWER_WITHIN,
            None,
            moving,
        )
    }

    /// [`Self::transfer`], waited for until `until`.
    ///
    /// **A send whose every byte has gone is not stopped by a Cancel** (#8527): the host has the
    /// whole of it and takes it whatever the window does, so the Cancel waits for its answer, at
    /// most `all_gone`'s wait, and keeps it. With no answer by then, it is said as a Cancel after
    /// the code had all gone ([`Cancelled::AfterItAllWent`]), never as a send that did not happen.
    fn transfer_until<T: Send + 'static, E: From<String> + From<Cancelled> + Send + 'static>(
        &self,
        transfer: u64,
        until: Instant,
        all_gone: Option<AllGone>,
        moving: impl std::future::Future<Output = Result<T, E>> + Send + 'static,
    ) -> Result<T, E> {
        let (moved, outcome) = std::sync::mpsc::channel();
        let moving = self.runtime.spawn(async move {
            let _ = moved.send(moving.await);
        });
        let out_of_time = || E::from("the host did not finish moving the code in time".to_owned());
        let mut making_room = MakingRoom::default();
        let outcome = loop {
            making_room.looks(&self.shared);
            let left = until.saturating_duration_since(Instant::now());
            match outcome.recv_timeout(left.min(LOOKS_FOR_A_CANCEL_EVERY)) {
                Ok(outcome) => break outcome,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Err(out_of_time()),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if was_cancelled() => {
                    if let Some(all_gone) = all_gone.as_ref().filter(|all_gone| all_gone.went()) {
                        break outcome
                            .recv_timeout(all_gone.answered_within)
                            .unwrap_or_else(|_| {
                                let waited = self.answer_waited_out(all_gone.answered_within);
                                Err(E::from(Cancelled::AfterItAllWent { waited }))
                            });
                    }
                    moving.abort();
                    // An outcome that lands as Cancel comes is kept (#8512): the runner may have
                    // taken the send whole. The abort drops the transfer, and its sender with it,
                    // at its next wait, so this waits for no more than the step it is in, and
                    // never longer than any answer is waited for.
                    break outcome.recv_timeout(ANSWER_WITHIN).unwrap_or_else(|_| {
                        // Its last byte may have gone as it was stopped: the host may take
                        // that send, so it is never said as one that did not happen (#8527).
                        let went = all_gone.as_ref().is_some_and(AllGone::went);
                        Err(E::from(if went {
                            Cancelled::AfterItAllWent { waited: None }
                        } else {
                            Cancelled::Midway
                        }))
                    });
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if left.is_zero() => {
                    break Err(out_of_time());
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        drop(making_room);
        // However it ended, nothing of it is left running: one out of its time would otherwise
        // wait on, holding its stream (a fetch at its first read, say).
        moving.abort();
        lock(&self.shared.transfers).remove(&transfer);
        outcome
    }

    /// Draw view `view` with `sink`: its stream may already be here.
    /// `paced`: acknowledged only as the pane reports it drew it (#4733), not as it is handed.
    /// `whole` is told once a snapshot has all been handed to `sink` (SC-4b, #7631).
    /// `program` is what it is a view of, so its first frame names the Start that made it.
    fn draw(&self, view: u32, program: &str, sink: Sink, paced: bool, whole: Option<Whole>) {
        let sink = TextSink {
            sink,
            paced: paced.then(Paced::default),
            whole,
        };
        self.draw_into(view, Draws::Text(Arc::new(Mutex::new(sink))), Some(program));
    }

    /// The pane drawing view `view` drew `pieces` more of what it was handed (#4733).
    pub(crate) fn drawn(&self, view: u32, pieces: u32) {
        if let Some(sink) = text_sink(&self.shared, view) {
            lock(&sink).drawn(pieces);
        }
    }

    /// Which link this is, never another's.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Draw browser view `view` of `program`'s frames into `sink`, each whole (#2012), its page's
    /// origin into `origins` (#2300) and what its page is into `pages` (#6938): its stream may
    /// already be here.
    /// The window holds the view to the link's frames itself where `held` names them (#2050,
    /// #3297): a view of a browser on a runner.
    pub(crate) fn draw_frames(
        &self,
        view: u32,
        program: &str,
        sink: FrameSink,
        origins: OriginSink,
        pages: Option<PageSink>,
        held: Option<purlis_session_protocol::browsing::LinkFrames>,
    ) {
        let sinks = FrameSinks {
            frames: sink,
            origins,
            pages,
            held: held.map(HeldFrames::to),
            closed: None,
        };
        self.draw_into(
            view,
            Draws::Frames(Arc::new(Mutex::new(sinks))),
            Some(program),
        );
    }

    /// Draw view `view` of a browser's DevTools (#2028): its frames to `sink`, and why they
    /// closed, its last frame, to `closed`.
    pub(crate) fn draw_devtools_frames(&self, view: u32, sink: FrameSink, closed: ClosedSink) {
        let sinks = FrameSinks {
            frames: sink,
            origins: Box::new(|_| {}),
            pages: None,
            held: None,
            closed: Some(closed),
        };
        // DevTools are opened by the person, never by a Start.
        self.draw_into(view, Draws::Frames(Arc::new(Mutex::new(sinks))), None);
    }

    /// `program`: what it is a view of, whose Start its first frame names (taken only where a
    /// first frame's step begins here, so a view drawn again keeps it for the next).
    fn draw_into(&self, view: u32, sink: Draws, program: Option<&str>) {
        // A view the host ended before its first frame: its step is let go of as refused,
        // outside the lock (#7864), as an end heard later lets it go.
        let mut never_drawn = None;
        let waiting = {
            let mut views = lock(&self.shared.views);
            let ended = views.ended_early.remove(&view);
            // A view drawn again before its first frame keeps the step it began with (#7864).
            let first = views
                .drawing
                .get_mut(&view)
                .and_then(|drawing| drawing.first.take())
                .unwrap_or_else(|| {
                    purlis_session_protocol::steps::begin(
                        purlis_session_protocol::steps::Name::ViewFirstFrame,
                    )
                    .of_start(program.and_then(|program| self.start_of(program)).as_ref())
                });
            let first = if ended {
                never_drawn = Some(first);
                None
            } else {
                Some(first)
            };
            views.drawing.insert(
                view,
                Drawing {
                    sink,
                    ended,
                    drained: false,
                    finished: false,
                    first,
                },
            );
            views.waiting.remove(&view)
        };
        drop(never_drawn);
        if let Some(reader) = waiting {
            self.runtime
                .spawn(draw_from(reader, Arc::clone(&self.shared)));
        }
    }

    /// Stop drawing view `view`.
    pub(crate) fn undraw(&self, view: u32) {
        let mut views = lock(&self.shared.views);
        // Closed before its first frame: the person's doing, not a refusal.
        if let Some(step) = views
            .drawing
            .remove(&view)
            .and_then(|mut drawing| drawing.first.take())
        {
            step.cancelled();
        }
        views.waiting.remove(&view);
        views.ended_early.remove(&view);
    }

    /// Tell `hears` what confinement `id`'s proxy does (#1999).
    fn hear(&self, id: &str, hears: crate::hostedconfinement::Hears) {
        lock(&self.shared.sandboxes).insert(id.to_owned(), Arc::new(hears));
    }

    /// Tell nobody what confinement `id`'s proxy does any more.
    pub(crate) fn unhear(&self, id: &str) {
        lock(&self.shared.sandboxes).remove(id);
    }

    /// Tell `tell` once program `program` ends.
    pub(crate) fn when_it_ends(&self, program: &str, tell: TellEnd) {
        let ended = lock(&self.shared.unclaimed_ends).take(program);
        match ended {
            Some(exit) => self.told_ended(tell, exit),
            None => {
                lock(&self.shared.ends).insert(program.to_owned(), tell);
            }
        }
    }

    /// [`Self::when_it_ends`], **told it ended with the host at once where the link has ended
    /// already** (#8805): a follow that reaches a link just as it ends is not left waiting on a
    /// link that will tell nothing more. Only a [`FollowedEnd`] asks so: the link it follows over
    /// may end between its being found open and this.
    fn when_it_ends_or_has(&self, program: &str, tell: TellEnd) {
        let ended = lock(&self.shared.unclaimed_ends).take(program);
        match ended {
            Some(exit) => self.told_ended(tell, exit),
            None => {
                let mut ends = lock(&self.shared.ends);
                if self.shared.gone.load(Ordering::SeqCst) {
                    drop(ends);
                    self.told(tell, Ending::WithTheHost);
                } else {
                    ends.insert(program.to_owned(), tell);
                }
            }
        }
    }

    /// **`ended` is told, off the runtime, where the host lists program `program` of `project` as
    /// ended** (#8805): an end this link let go of past [`MOST_UNCLAIMED_ENDS`] before anyone
    /// followed it, or one it never heard, as of a program that ended while no link was open, is
    /// not waited for for ever. Whoever waits for its end on this link waits no more. Asked as
    /// `project` is held on the link, as a host answers nothing of a project it does not hold,
    /// and again as the link comes back from the runner its host relays it to (#8851): that
    /// runner may have started again, forgetting the program, while the relay kept this link up.
    /// Whether it lists it so is [`listed_as_ended`].
    fn told_if_it_ended(&self, project: String, program: String, ended: Arc<TellOnce>) {
        let asked = AskedOfTheHost {
            project,
            program,
            lists_all_it_holds: self.lists_all_it_holds,
            tell: ended,
        };
        let held = {
            let mut held = lock(&self.shared.held);
            held.asked.retain(|asked| !asked.tell.told());
            held.asked.push(asked.clone());
            held.projects.contains(&asked.project)
        };
        if held {
            asks_whether_they_ended(&self.runtime, &self.client, &self.shared, vec![asked]);
        }
    }

    /// Program `program` ended, `exit`, before this window was there to be told (#2006): whoever
    /// waits for its end is told, off the caller's thread.
    fn ended_before(&self, program: &str, exit: Exit) {
        let tell = lock(&self.shared.ends).remove(program);
        match tell {
            Some(tell) => self.told_ended(tell, exit),
            None => {
                lock(&self.shared.unclaimed_ends).keep(program.to_owned(), exit);
            }
        }
    }

    /// Tells `tell` how a program ended, on the link's runtime, as the host's word would be.
    fn told_ended(&self, tell: TellEnd, exit: Exit) {
        self.told(tell, Ending::Exited(exit));
    }

    /// Tells `tell` that a program ended so, off the caller's thread and the runtime's workers,
    /// as everything a link's end tells is (#8805): whoever is told may move the window's board.
    fn told(&self, tell: TellEnd, ending: Ending) {
        self.runtime
            .spawn(told_off_the_runtime(move || tell(ending)));
    }

    /// The window quits (#2006): the host ends every chat as a quit and stops, and answers
    /// first, within `within`.
    pub(crate) fn quit_within(&self, within: Duration) -> Result<(), String> {
        self.call_within(Command::Quit, within).map(|_| ())
    }

    /// What tells the host each move the window makes on `project`'s board (#2194): sent at
    /// once, behind the one before, under the board's hold, so the host makes them in the order
    /// the window did. What the host refuses is logged.
    fn board_keeper(&self, project: &str) -> purlis_core::state::Keeper {
        let client = Arc::clone(&self.client);
        let runtime = self.runtime.clone();
        let project = project.to_owned();
        Arc::new(move |chat, moved| {
            let moved = match serde_json::to_value(moved) {
                Ok(moved) => moved,
                Err(why) => {
                    tracing::warn!("purlis: a move of chat {chat} could not be said: {why}");
                    return;
                }
            };
            let sent = client.call_now(Command::BoardMoved {
                project: project.clone(),
                chat,
                moved,
            });
            runtime.spawn(async move {
                if let Err(why) = sent.await {
                    tracing::warn!("purlis: the session host refused a move of its board: {why}");
                }
            });
        })
    }

    /// Tell `tell` each skill run the log of the runner this link is relayed to says started or
    /// ended, for `project`, held there in the runner's own checkout (SK-20b, #3084), and what its
    /// looks found in a chat's folders (#10542), from now on.
    ///
    /// **From where this window last logged them** (#4219): the lines the link read past the
    /// project's kept cursor, those its runner wrote while no window read its log among them, are
    /// told it first; a project with none kept is told those since the link came up.
    ///
    /// **Only at a hold** (#5657): a project none of whose chats is started or put back is not
    /// held, so its runner's lines wait, in the runner's log, for its next hold, which reads on
    /// from its cursor. They go, unsaid, only where no hold comes before the runner is made
    /// again (its log goes with its home) or ever. Reading them sooner would mean a link, and a
    /// hold that wakes an idle runner (#4403), for each project at every window start.
    pub(crate) fn hear_runner_lines(&self, project: &str, tell: crate::host::RunnerLinesHeard) {
        self.shared.hand_off(project, tell);
    }

    /// Hear the lines `project`'s hooks write with `relayed`, from now on.
    fn hear_project(&self, project: &str, relayed: Arc<Relayed>) {
        relayed.linked(self.id);
        lock(&self.shared.hearing).insert(project.to_owned(), relayed);
    }

    /// Tell `tell` what this link hears of the runner its host relays it to, from now on: a
    /// project's chats (#2496) and the window's browser views (#2542) each follow their link.
    pub(crate) fn when_reconnecting(&self, tell: Reconnects) {
        let mut reconnects = lock(&self.shared.reconnects);
        // A project held again on the same link is told once (#2645).
        if !reconnects.iter().any(|told| Arc::ptr_eq(told, &tell)) {
            reconnects.push(tell);
        }
    }

    /// Hold `project` again with `hold` once the host says the runner it relays this link to no
    /// longer holds it (#2645), from now on.
    fn when_not_held(&self, project: &str, hold: NotHeld) {
        lock(&self.shared.not_held).insert(project.to_owned(), hold);
    }
}

/// Whoever asked is told what the link heard of the runner its host relays it to (#2496).
fn reconnect(shared: &Shared, heard: Reconnect) {
    let tell: Vec<Reconnects> = lock(&shared.reconnects).clone();
    for tell in tell {
        tell(heard.clone());
    }
}

/// **The link ended, and every program on it with its host** (#2007): each program still to be
/// told its end is told it ended with the host, and every view drawn from the link ends, its
/// pane told so.
fn everything_ended_with_the_host(shared: &Shared, link: u64) {
    // What each project's hook lines kept on this link is kept no longer (#2271).
    let projects: Vec<Arc<Relayed>> = lock(&shared.hearing).values().cloned().collect();
    for relayed in projects {
        relayed.unlinked(link);
    }
    // Their Starts stay: a link made again to a host that still runs them draws them (#7927).
    let ends: Vec<TellEnd> = {
        let mut ends = lock(&shared.ends);
        shared.gone.store(true, Ordering::SeqCst);
        ends.drain().map(|(_, tell)| tell).collect()
    };
    // Nothing is held on a link that has gone, and nothing waits for a hold there (#8805): a
    // follow is told its end above and goes on over the next link.
    *lock(&shared.held) = HeldOnTheLink::default();
    for tell in ends {
        tell(Ending::WithTheHost);
    }
    // The asks it held went with it: the host that comes after it is given them (#9756).
    let asks: Vec<_> = lock(&shared.asks_here)
        .drain()
        .filter_map(|(_, asks)| asks.upgrade())
        .collect();
    for asks in asks {
        asks.given_again();
    }
    // Nothing more comes from a host that has gone: each pane is told now, once, and drawn
    // into no more.
    let views: Vec<u32> = {
        let mut views = lock(&shared.views);
        views.waiting.clear();
        views.ended_early.clear();
        views.drawing.keys().copied().collect()
    };
    for view in views {
        finish_view(shared, view);
        lock(&shared.views).drawing.remove(&view);
    }
}

/// Where the hook lines the host pushes are heard: each by what hears its project's lines
/// ([`Relayed::take_reached`]), each reply going back on the link in the order it was made.
struct HookLines {
    /// The link they come over.
    link: u64,
    /// The runner the link reached, as its host said (1.48, #3417): `None` for this machine's
    /// host's link, and for a host before 1.48.
    reached: Option<String>,
    client: Arc<Client>,
    runtime: tokio::runtime::Handle,
}

impl HookLines {
    /// Hear line `id` that `project`'s hooks wrote, with what hears that project's lines.
    /// `pathless`: the host records it under the project as it holds it, and is sent no path
    /// (1.40, #3400).
    fn hear(
        &self,
        shared: &Shared,
        project: String,
        id: u64,
        line: serde_json::Value,
        pathless: bool,
    ) {
        let Some(relayed) = lock(&shared.hearing).get(&project).cloned() else {
            tracing::warn!("purlis: the session host told a hook line of a project not open here");
            return;
        };
        let heard: Heard = match serde_json::from_value(line) {
            Ok(heard) => heard,
            Err(why) => {
                tracing::warn!(
                    "purlis: a hook line the session host told could not be read: {why}"
                );
                return;
            }
        };
        let reply = self.reply(project, id, pathless);
        relayed.take_reached(self.link, self.reached.clone(), id, heard, reply);
    }

    /// What replies to line `id` of `project`: each reply sent at once, behind the one before,
    /// naming no project path where the host said it uses none (`pathless`, #3400).
    fn reply(&self, project: String, id: u64, pathless: bool) -> Reply {
        let client = Arc::clone(&self.client);
        let runtime = self.runtime.clone();
        Arc::new(move |replied: Replied| {
            let replied = if pathless {
                replied.without_path()
            } else {
                replied
            };
            let reply = within_a_frame(replied);
            let sent = client.call_now(Command::ReplyHeard {
                project: project.clone(),
                heard: id,
                reply,
            });
            runtime.spawn(async move {
                if let Err(why) = sent.await {
                    tracing::warn!("purlis: the session host refused a hook line's reply: {why}");
                }
            });
        })
    }
}

/// **Whether `replied` is no larger than the link carries** ([`within_a_frame`]): what a run's
/// values are measured by before they are handed on (#3406). What is measured may carry them
/// (`Replied::Handed`, #2047), so it is wiped once it is (#3420).
pub(crate) fn fits_a_reply(replied: &Replied) -> bool {
    serde_json::to_vec(replied)
        .is_ok_and(|said| purlis_core::secrets::Zeroizing::new(said).len() <= A_REPLY_IS_AT_MOST)
}

/// `replied`, as JSON no larger than the link carries: an answer too large is refused in a
/// sentence instead.
fn within_a_frame(replied: Replied) -> serde_json::Value {
    let replied = if !fits_a_reply(&replied) {
        let why = format!(
            "the answer was larger than the session host's link carries ({A_REPLY_IS_AT_MOST} \
             bytes)"
        );
        match replied {
            Replied::Answer(_) => Replied::Answer(purlis_core::hookwire::Answer::No { why }),
            _ => Replied::NotTaken { why },
        }
    } else {
        replied
    };
    serde_json::to_value(replied).unwrap_or(serde_json::Value::Null)
}

/// Take each view's stream the host opens, and hand it to its pane, or keep it until the pane
/// is registered: the host opens the stream before it answers the attach.
///
/// A forge stream (1.106, #8734) is a runner chat's forge call: it is served through the route
/// this window made for its run, for the runner `reached` names (the runner the link was relayed
/// to), or refused.
async fn take_views(mut views: Acceptor, shared: Arc<Shared>, reached: Option<String>) {
    let mut viewer = Viewer::default();
    // The runner this link reached, looked up at its first forge stream and kept for the link,
    // in the config home the link was opened with, the one its pool's runner is kept in (#8288).
    #[cfg(feature = "forge-wiring")]
    let link = Arc::new(crate::forgeroute::forwarded::LinkPeer::new({
        let config = lock(&shared.cursors).clone();
        move || crate::forgeroute::pairings::peer_reached(config.as_deref()?, reached.as_deref()?)
    }));
    #[cfg(not(feature = "forge-wiring"))]
    let link = reached;
    while let Ok(stream) = views.accept().await {
        let reader = match viewer.accept_any(stream).await {
            Ok(Opened::View(reader)) => reader,
            // A code stream goes to the transfer that asked for it (1.34, #2046); one nobody
            // asked for is dropped, which ends it for the host.
            Ok(Opened::Code(header, stream)) => {
                if let Some(taker) = lock(&shared.transfers).remove(&header.transfer) {
                    let _ = taker.send(stream);
                }
                continue;
            }
            Ok(Opened::Forge(header, stream)) => {
                serve_forge_stream(&link, header, stream);
                continue;
            }
            Err(_) => continue,
        };
        let view = reader.view().0;
        let mut views = lock(&shared.views);
        match views.drawing.get_mut(&view) {
            Some(drawing) => {
                drawing.drained = false;
                drop(views);
                tokio::spawn(draw_from(reader, Arc::clone(&shared)));
            }
            None => {
                views.waiting.insert(view, reader);
            }
        }
    }
}

/// **A runner chat's forge call** (#8734): served on a task of its own through this window's
/// routes, as sent by the runner `link` reached, or answered refused.
#[cfg(feature = "forge-wiring")]
fn serve_forge_stream(
    link: &Arc<crate::forgeroute::forwarded::LinkPeer>,
    header: purlis_session_protocol::forge::Header,
    stream: purlis_session_protocol::link::Stream,
) {
    let link = Arc::clone(link);
    tokio::spawn(crate::forgeroute::forwarded::serve(
        crate::forgeroute::routes(),
        move || link.peer(),
        header,
        stream,
    ));
}

/// Without the forge route in this build, the stream is dropped, which ends it for the runner.
#[cfg(not(feature = "forge-wiring"))]
fn serve_forge_stream(
    _: &Option<String>,
    _: purlis_session_protocol::forge::Header,
    _: purlis_session_protocol::link::Stream,
) {
}

/// Draw one stream of a view into its pane, each chunk handed over as the bytes it is (#4745),
/// acknowledging what was handed over, or, for a paced pane, what it drew. A stream after the
/// first (the view fell behind, and came back at its next epoch) starts its pane over.
async fn draw_from(mut reader: Reader, shared: Arc<Shared>) {
    let view = reader.view().0;
    let frames = lock(&shared.views)
        .drawing
        .get(&view)
        .and_then(|drawing| match &drawing.sink {
            Draws::Frames(sink) => Some(Arc::clone(sink)),
            Draws::Text(_) => None,
        });
    if let Some(sink) = frames {
        return draw_frames_from(reader, &shared, &sink).await;
    }
    let epoch = reader.epoch().0;
    let mut drawn = paced_stream(&shared, view, epoch);
    if epoch > 1 {
        give(&shared, view, epoch, 0, RESET.as_bytes().to_vec());
    }
    // An empty snapshot is whole before anything is read.
    if reader.snapshot_complete() {
        told_whole(&shared, view);
    }
    let mut first = true;
    // Its `view_first_frame` step ends at the first chunk with bytes: one look at the views, not
    // one for every chunk drawn after it.
    let mut drew_nothing_yet = true;
    loop {
        let chunk = tokio::select! {
            chunk = reader.next() => chunk,
            // What the pane drew of this stream (#4733), acknowledged as it is reported.
            Some(bytes) = async {
                match drawn.as_mut() {
                    Some(drawn) => drawn.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                if reader.ack(bytes).await.is_err() {
                    break;
                }
                continue;
            }
        };
        let Some(Ok(chunk)) = chunk else {
            break;
        };
        let bytes = match chunk {
            Chunk::Snapshot(bytes) | Chunk::Live(bytes) => bytes,
        };
        // Each chunk is one piece, and carries exactly its own bytes: a character cut between
        // two chunks is the pane's terminal's to put together, so nothing is held back here.
        give(&shared, view, epoch, bytes.len(), bytes.to_vec());
        if !bytes.is_empty() && std::mem::take(&mut drew_nothing_yet) {
            first_drawn(&shared, view);
        }
        if reader.snapshot_complete() {
            told_whole(&shared, view);
        }
        // It draws a snapshot, which comes only over a link that is up: whatever was said of its
        // runner's link, it is reconnected (#2496).
        if std::mem::take(&mut first) {
            reconnect(&shared, Reconnect::Drawn(view));
        }
        // A view nobody paces is acknowledged as it is handed over.
        if drawn.is_none() && reader.ack(bytes.len()).await.is_err() {
            break;
        }
    }
    let finish = lock(&shared.views)
        .drawing
        .get_mut(&view)
        .is_some_and(|drawing| {
            drawing.drained = true;
            drawing.ended
        });
    if finish {
        finish_view(&shared, view);
    }
}

/// Draw one stream of a browser view (#2012): each whole frame handed over as it completes,
/// and acknowledged once handed. A stream after the first starts on a whole frame too: the
/// host's snapshot is the latest frame.
async fn draw_frames_from(mut reader: Reader, shared: &Arc<Shared>, sink: &Arc<Mutex<FrameSinks>>) {
    let view = reader.view().0;
    let mut frames = purlis_session_protocol::view::frames::Frames::default();
    let mut first = true;
    while let Some(Ok(chunk)) = reader.next().await {
        let bytes = match chunk {
            Chunk::Snapshot(bytes) | Chunk::Live(bytes) => bytes,
        };
        let Ok(whole) = frames.push(&bytes) else {
            break;
        };
        // Its stream's first frame is the host's snapshot, which comes only over a link that is
        // up: whatever was said of its runner's link, the view is reconnected (#2542).
        if !whole.is_empty() && std::mem::take(&mut first) {
            reconnect(shared, Reconnect::Drawn(view));
            first_drawn(shared, view);
        }
        for frame in whole {
            use purlis_session_protocol::view::frames::{AIMED_JPEG, CLOSED, JPEG, ORIGIN, PAGE};
            match frame.format {
                JPEG if !frame.image.is_empty() => {
                    let mut sinks = lock(sink);
                    if sinks.held_draw(&frame.image) {
                        (sinks.frames)(None, frame.image);
                    }
                }
                // What it shows, as the window echoes it back with the person's input (#2014).
                AIMED_JPEG => {
                    if let Some((aim, image)) = frame.aimed()
                        && !image.is_empty()
                    {
                        let mut sinks = lock(sink);
                        if sinks.held_draw(&image) {
                            (sinks.frames)(Some(crate::browsers::aim_said(&aim)), image);
                        }
                    }
                }
                // Where its page is, its origin alone (#2300), as this window reads one.
                ORIGIN => {
                    if let Some(origin) = frame.origin() {
                        (lock(sink).origins)(an_origin(origin));
                    }
                }
                // What its page is (#6938), held to what a view may draw as it is read.
                PAGE => {
                    if let Some(page) = frame.page()
                        && let Some(pages) = lock(sink).pages.as_mut()
                    {
                        pages(page);
                    }
                }
                // Why a browser's DevTools closed, the last frame of their view (#2028).
                CLOSED => {
                    if let Some(why) = frame.closed()
                        && let Some(closed) = lock(sink).closed.as_mut()
                    {
                        closed(why);
                    }
                }
                _ => {}
            }
        }
        if reader.ack(bytes.len()).await.is_err() {
            break;
        }
    }
    let finish = lock(&shared.views)
        .drawing
        .get_mut(&view)
        .is_some_and(|drawing| {
            drawing.drained = true;
            drawing.ended
        });
    if finish {
        finish_view(shared, view);
    }
}

/// **What a host said of a page's origin, as the window takes it** (#2300): an origin, exactly
/// as [`purlis_session_protocol::browsing::origin_of`] writes one, or none. A view may be drawn
/// from a runner's host (#2542), and the chip is purlis's own words outside the page: anything
/// else a host sends (text, a path, a long string, a character that turns the line around) is
/// read as no origin.
pub(crate) fn an_origin(said: Option<String>) -> Option<String> {
    said.filter(|origin| {
        purlis_session_protocol::browsing::origin_of(origin).as_deref() == Some(origin.as_str())
    })
}

/// View `view`'s pane's text sink, if it still has one.
fn text_sink(shared: &Shared, view: u32) -> Option<Arc<Mutex<TextSink>>> {
    lock(&shared.views)
        .drawing
        .get(&view)
        .and_then(|drawing| match &drawing.sink {
            Draws::Text(sink) => Some(Arc::clone(sink)),
            Draws::Frames(_) => None,
        })
}

/// Where what view `view`'s pane draws of the stream of `epoch` is sent, for a pane that paces
/// its view (#4733): the stream before it, if any, is acknowledged no more.
fn paced_stream(
    shared: &Shared,
    view: u32,
    epoch: u32,
) -> Option<tokio::sync::mpsc::UnboundedReceiver<usize>> {
    let sink = text_sink(shared, view)?;
    let mut sink = lock(&sink);
    let paced = sink.paced.as_mut()?;
    let (acks, drawn) = tokio::sync::mpsc::unbounded_channel();
    paced.stream = Some((epoch, acks));
    Some(drawn)
}

/// Hand `piece`, which carries `bytes` of the stream of `epoch`, to view `view`'s pane, if it
/// still has one. Nothing is handed for an empty piece.
fn give(shared: &Shared, view: u32, epoch: u32, bytes: usize, piece: Vec<u8>) {
    if piece.is_empty() {
        return;
    }
    if let Some(sink) = text_sink(shared, view) {
        lock(&sink).hand(epoch, bytes, piece);
    }
}

/// The snapshot of view `view` has all been handed to its sink: whoever waits on it whole is
/// told, once (SC-4b, #7631). After a reset, the stream's own snapshot: what came before it is
/// drawn over.
fn told_whole(shared: &Shared, view: u32) {
    let whole = text_sink(shared, view).and_then(|sink| lock(&sink).whole.take());
    if let Some(whole) = whole {
        whole();
    }
}

/// The view ended for good, and its last bytes are drawn: its pane is told, once.
fn finish_view(shared: &Shared, view: u32) {
    let sink = {
        let mut views = lock(&shared.views);
        match views.drawing.get_mut(&view) {
            Some(one) if !one.finished => {
                one.finished = true;
                Some(one.sink.clone())
            }
            _ => None,
        }
    };
    match sink {
        Some(Draws::Text(sink)) => lock(&sink).hand(0, 0, ENDED.as_bytes().to_vec()),
        Some(Draws::Frames(sink)) => (lock(&sink).frames)(None, bytes::Bytes::new()),
        None => {}
    }
}

/// Shows the phone that watches `watch` the screen `screen`, and says what the host made of it. A
/// host that does not answer for ten seconds did not take it.
async fn a_phones_screen(
    client: &Client,
    watch: u64,
    screen: purlis_session_protocol::phones::PhoneScreen,
) -> crate::phonescreens::Took {
    use crate::phonescreens::Took;
    let told = client.phone_screen(watch, screen);
    match tokio::time::timeout(Duration::from_secs(10), told).await {
        Ok(Ok(())) => Took::Watched,
        Ok(Err(why))
            if why.refusal().is_some_and(|refusal| {
                refusal.code == purlis_session_protocol::session::NOT_WATCHED
            }) =>
        {
            Took::NotWatched
        }
        Ok(Err(_)) | Err(_) => Took::Failed,
    }
}

/// Sends the phone that follows `follow` the batch `shown`, and says what the host made of it once
/// the phone's link took it. That is waited for: the link ends the wait if it ends.
async fn a_phones_conversation(
    client: &Client,
    follow: u64,
    shown: purlis_session_protocol::phones::PhoneConversation,
) -> crate::phonescreens::Took {
    use crate::phonescreens::Took;
    match client.phone_conversation(follow, shown).await {
        Ok(()) => Took::Watched,
        Err(why)
            if why.refusal().is_some_and(|refusal| {
                refusal.code == purlis_session_protocol::session::NOT_WATCHED
            }) =>
        {
            Took::NotWatched
        }
        Err(_) => Took::Failed,
    }
}

/// How what this process remembers stood as phones were last told to let go of the conversations
/// they keep.
static FORGOTTEN_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// **Has phones let go of the conversations they keep each time this process learns a value to
/// mask** (#10351), and once as the link begins where it learned one while there was none: over the
/// link of `client`, to this machine's own host, for as long as this is polled. Values learned while one word
/// is on its way are told by one more.
async fn has_phones_forget(client: Arc<Client>) {
    use purlis_core::secrets::seen;
    use purlis_session_protocol::session::FOLLOWS_CONVERSATIONS;
    if client.version() < FOLLOWS_CONVERSATIONS {
        return std::future::pending().await;
    }
    let learned = Arc::new(tokio::sync::Notify::new());
    let told: seen::Remembered = {
        let learned = Arc::clone(&learned);
        Arc::new(move || learned.notify_one())
    };
    seen::when_remembered(&told);
    loop {
        let knew = seen::generation();
        if knew != FORGOTTEN_AT.load(Ordering::Relaxed) {
            if client.forget_phone_conversations().await.is_err() {
                // The link is over, and the next one tells it.
                return std::future::pending().await;
            }
            FORGOTTEN_AT.store(knew, Ordering::Relaxed);
        }
        learned.notified().await;
    }
}

/// What the host pushes: a program's end, a view's, and its projects' hook lines.
async fn hear(mut events: Events, client: Arc<Client>, shared: Arc<Shared>, lines: HookLines) {
    // Whether this link said a phone has the person, which its loss takes back (#9757).
    let mut said_at_a_phone = false;
    // The screens phones watch through this link, which end with it (#9918).
    let mut screens = crate::phonescreens::AtWork::<crate::phonescreens::Following>::default();
    // The conversations they follow, too (#10351).
    let mut follows = crate::phonescreens::AtWork::<crate::phonefollows::Following>::default();
    while let Some(told) = events.recv().await {
        match told {
            Told::Pushed(Pushed::Heard {
                project,
                heard,
                line,
                pathless,
            }) => lines.hear(&shared, project, heard, line, pathless),
            Told::Pushed(Pushed::Ended { program, exit, .. }) => {
                // Never viewed, its Start is drawn by nothing now. Under the Starts' hold
                // ([`Starts`]), so a start answered as it ends keeps no Start for it.
                let told = shared.with_starts(|starts| {
                    starts.take(&program);
                    let tell = lock(&shared.ends).remove(&program);
                    match tell {
                        Some(tell) => Some((tell, exit)),
                        // Nobody waits for it yet: a program a window that comes back is about
                        // to reattach is told it once it does (#2006). Kept within bounds.
                        None => {
                            lock(&shared.unclaimed_ends).keep(program, exit);
                            None
                        }
                    }
                });
                if let Some((tell, exit)) = told {
                    tell(Ending::Exited(exit));
                }
            }
            Told::Pushed(Pushed::Saving {
                project,
                saved,
                moved_tree,
            }) => {
                let told = lock(&shared.savings).get(&project).cloned();
                if let Some(told) = told {
                    // What it tells reads the plane's model and the window: off the runtime.
                    tokio::task::spawn_blocking(move || {
                        told(crate::autosave::Looked { saved, moved_tree });
                    });
                }
            }
            Told::Pushed(Pushed::WhoIsMidTurn {
                question,
                project,
                workspace,
            }) => {
                let turns = lock(&shared.turns).get(&project).cloned();
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    // The board is read off the runtime; a project the window does not save
                    // in the host is one it cannot say anything of.
                    let chats = match turns {
                        Some(turns) => tokio::task::spawn_blocking(move || turns(&workspace))
                            .await
                            .ok()
                            .flatten(),
                        None => None,
                    };
                    let _ = client.call(Command::MidTurn { question, chats }).await;
                });
            }
            // A grade a terminal asked for (SK-61, #3241): the window runs it as it runs a press
            // of Grade, off the runtime, since it reads the skill's copy.
            Told::Pushed(Pushed::GradeAsked {
                question,
                project,
                project_path,
                ask,
            }) => {
                let client = Arc::clone(&client);
                let runtime = tokio::runtime::Handle::current();
                tokio::spawn(async move {
                    let steps = {
                        let client = Arc::clone(&client);
                        move |step: purlis_session_protocol::session::GradeStepTold| {
                            let client = Arc::clone(&client);
                            let grade = step.grade.clone();
                            // Told in the order the grade's thread goes through them. Nobody to
                            // tell, or a host that does not answer, stops the grade.
                            let told = runtime.block_on(async move {
                                tokio::time::timeout(
                                    Duration::from_secs(10),
                                    client.call(Command::GradeStep { question, step }),
                                )
                                .await
                            });
                            if !matches!(told, Ok(Ok(_))) {
                                crate::skillgrade::stop_for_a_terminal(&grade);
                            }
                        }
                    };
                    let answer = tokio::task::spawn_blocking(move || {
                        crate::skillgrade::asked_at_a_terminal(
                            &project,
                            &project_path,
                            ask,
                            Box::new(steps),
                        )
                    })
                    .await
                    .unwrap_or_else(|why| {
                        purlis_session_protocol::session::GradeAnswer::Refused {
                            why: format!("The purlis window could not answer ({why})."),
                        }
                    });
                    let _ = client.call(Command::AnswerGrade { question, answer }).await;
                });
            }
            // An answer the host took to an ask this window gave it (#9756): carried out off the
            // runtime, since it reads the plane.
            Told::Pushed(Pushed::CarryAnswer(answer)) => {
                let here = lock(&shared.asks_here)
                    .get(&answer.project)
                    .and_then(std::sync::Weak::upgrade);
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    use purlis_session_protocol::asks::AskOutcome;
                    let question = answer.question;
                    let outcome = match here {
                        Some(here) => crate::off_the_window_background(
                            "an_answer_carried",
                            "carrying out an answer the session host took",
                            move || Ok(here.carry(&answer)),
                        )
                        .await
                        .unwrap_or(AskOutcome::NotKnown {}),
                        None => AskOutcome::Gone {},
                    };
                    let _ = client
                        .call(Command::AnswerCarried { question, outcome })
                        .await;
                });
            }
            // A message the person sent a chat from their phone (#9764): kept for the chat's next
            // turn off the runtime, since it may type purlis's line into the chat.
            Told::Pushed(Pushed::DeliverMessage(message)) => {
                let here = lock(&shared.asks_here)
                    .get(&message.project)
                    .and_then(std::sync::Weak::upgrade);
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    use purlis_session_protocol::asks::AskOutcome;
                    let question = message.question;
                    let outcome = match here {
                        Some(here) => crate::off_the_window_background(
                            "a_message_from_a_phone",
                            "keeping a message the person sent from their phone",
                            move || Ok(here.deliver(&message)),
                        )
                        .await
                        .unwrap_or(AskOutcome::NotKnown {}),
                        None => AskOutcome::Gone {},
                    };
                    let _ = client
                        .call(Command::MessageDelivered { question, outcome })
                        .await;
                });
            }
            // A phone's read of a chat (#9913): read and masked off the runtime, since a
            // branch's changes are read from its clone.
            Told::Pushed(Pushed::ReadForAPhone(read)) => {
                let here = lock(&shared.asks_here)
                    .get(&read.project)
                    .and_then(std::sync::Weak::upgrade);
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    use purlis_session_protocol::phones::PhoneRead;
                    let question = read.question;
                    let answer = match here {
                        Some(here) => crate::off_the_window_background(
                            "a_read_for_a_phone",
                            "reading what a paired phone asked to see",
                            move || Ok(here.read_for_a_phone(&read)),
                        )
                        .await
                        .unwrap_or(PhoneRead::OpenOnYourComputer {
                            from_before: false,
                            waits: false,
                        }),
                        None => PhoneRead::Gone {},
                    };
                    let _ = client
                        .call(Command::PhoneRead {
                            question,
                            read: answer,
                        })
                        .await;
                });
            }
            // A phone watches a chat's screen (#9918): shown on a thread of its own for as long as
            // it does, since it waits on the terminal.
            Told::Pushed(Pushed::WatchForAPhone(watch)) => {
                let here = lock(&shared.asks_here)
                    .get(&watch.project)
                    .and_then(std::sync::Weak::upgrade);
                let following = screens.begins(&watch);
                let number = watch.watch;
                let (client, told) = (Arc::clone(&client), Arc::clone(&client));
                let on = tokio::runtime::Handle::current();
                let spawned = std::thread::Builder::new()
                    .name("a phone's screen".to_owned())
                    .spawn(move || {
                        let mut send =
                            |screen| on.block_on(a_phones_screen(&client, number, screen));
                        crate::phonescreens::shows(&mut send, |send| match here {
                            Some(here) => here.show_a_phone(&watch, &following, send),
                            None => {
                                send(purlis_session_protocol::phones::PhoneScreen::Gone {});
                            }
                        });
                    });
                if let Err(why) = spawned {
                    tracing::warn!("purlis: a phone could not be shown a chat's screen ({why})");
                    tokio::spawn(async move {
                        use purlis_session_protocol::phones::PhoneScreen;
                        a_phones_screen(
                            &told,
                            number,
                            PhoneScreen::OpenOnYourComputer {
                                from_before: false,
                                waits: false,
                            },
                        )
                        .await
                    });
                }
            }
            Told::Pushed(Pushed::UnwatchForAPhone { watch }) => screens.ends(watch),
            // A phone follows a chat's conversation (#10351): sent from a thread of its own for as
            // long as it does, since it masks, and waits on what moves.
            Told::Pushed(Pushed::FollowForAPhone(follow)) => {
                let here = lock(&shared.asks_here)
                    .get(&follow.project)
                    .and_then(std::sync::Weak::upgrade);
                let following = follows.begins(&follow);
                let number = follow.follow;
                let on = tokio::runtime::Handle::current();
                let sends = {
                    let client = Arc::clone(&client);
                    move |shown, came_to: Box<dyn FnOnce(crate::phonescreens::Took) + Send>| {
                        let client = Arc::clone(&client);
                        on.spawn(async move {
                            came_to(a_phones_conversation(&client, number, shown).await);
                        });
                    }
                };
                let spawned = std::thread::Builder::new()
                    .name("a phone's chat".to_owned())
                    .spawn(move || match here {
                        Some(here) => here.send_a_phone(&follow, &following, &sends),
                        None => sends(
                            purlis_session_protocol::phones::PhoneConversation::Gone {},
                            Box::new(|_| {}),
                        ),
                    });
                if let Err(why) = spawned {
                    tracing::warn!("purlis: a phone could not be sent a chat ({why})");
                    let client = Arc::clone(&client);
                    tokio::spawn(async move {
                        let shown = purlis_session_protocol::phones::PhoneConversation::Refused {
                            why: "purlis's window on your computer could not send this chat"
                                .to_owned(),
                        };
                        a_phones_conversation(&client, number, shown).await
                    });
                }
            }
            Told::Pushed(Pushed::UnfollowForAPhone { follow }) => follows.ends(follow),
            // A phone's mark of an ask (#9757): kept in the project's records off the runtime,
            // since it writes a file.
            Told::Pushed(Pushed::MarkForAPhone(mark)) => {
                let here = lock(&shared.asks_here)
                    .get(&mark.project)
                    .and_then(std::sync::Weak::upgrade);
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    use purlis_session_protocol::asks::AskOutcome;
                    let question = mark.question;
                    let outcome = match here {
                        Some(here) => crate::off_the_window_background(
                            "a_mark_from_a_phone",
                            "keeping what the person marked on their phone",
                            move || Ok(here.mark_for_a_phone(&mark)),
                        )
                        .await
                        .unwrap_or(AskOutcome::NotKnown {}),
                        None => AskOutcome::Gone {},
                    };
                    let _ = client
                        .call(Command::PhoneMarked { question, outcome })
                        .await;
                });
            }
            // A chat a phone asks for (#9914): started off the runtime, since it reads the
            // project and starts a program.
            Told::Pushed(Pushed::StartForAPhone(asked)) => {
                let here = lock(&shared.asks_here)
                    .get(&asked.project)
                    .and_then(std::sync::Weak::upgrade);
                let client = Arc::clone(&client);
                tokio::spawn(async move {
                    use purlis_session_protocol::asks::AskOutcome;
                    let (question, action) = (asked.question, asked.action.clone());
                    let (outcome, chat) = match here.clone() {
                        Some(here) => crate::off_the_window_background(
                            "a_start_from_a_phone",
                            "starting a chat the person asked for on their phone",
                            move || Ok(here.start_for_a_phone(&asked)),
                        )
                        .await
                        .unwrap_or((AskOutcome::NotKnown {}, None)),
                        None => (AskOutcome::Gone {}, None),
                    };
                    let said = Command::PhoneStarted {
                        question,
                        action,
                        outcome,
                        chat,
                    };
                    // This link may have ended while the chat was starting: said on the next.
                    let unsaid = client
                        .call(said.clone())
                        .await
                        .is_err_and(|why| why.refusal().is_none());
                    if let (true, Some(here)) = (unsaid, here) {
                        here.says_later(said);
                    }
                });
            }
            // A client's that follows them, which this window is not: it draws its own.
            Told::Pushed(Pushed::Asks(_) | Pushed::AskChanged(_)) => {}
            // The paired phones: every window hears it, and asks for them where it shows them
            // (#9758).
            Told::Pushed(Pushed::PhonesChanged {}) => crate::phones::changed(),
            // Whether a paired phone has the person, for the notifier's away (1.120, #9757).
            Told::Pushed(Pushed::AtAPhone { at }) => {
                said_at_a_phone = at;
                crate::asknotify::at_a_phone(at);
            }
            Told::Pushed(Pushed::StopGrade { grade }) => {
                crate::skillgrade::stop_for_a_terminal(&grade);
            }
            // The asking link's, never a window's.
            Told::Pushed(Pushed::GradeStep { .. }) => {}
            // How far a forge fetch on a runner has come (#9362): the window shows it once the
            // forge source is on (G4), and nothing draws it until then.
            Told::Pushed(Pushed::CodeFetchProgress { .. }) => {}
            // What a project's home holds moved (#2226): this window asks what, by telling it.
            Told::Pushed(Pushed::HomeMoved { project }) => {
                let hears = lock(&shared.hearing).get(&project).cloned();
                if let Some(hears) = hears {
                    hears.home().moved();
                }
            }
            Told::Pushed(Pushed::MakingRoom { going }) => {
                shared.runner_makes_room.store(going, Ordering::SeqCst);
            }
            Told::Pushed(Pushed::Sandbox { confinement, told }) => {
                let hears = lock(&shared.sandboxes).get(&confinement).cloned();
                if let Some(hears) = hears {
                    hears.told(told);
                }
            }
            // A line of the runner's own event log, or a gap in it (#3393).
            Told::Pushed(Pushed::Event(event)) => {
                let taken = lock(&shared.runner_log).heard(&event);
                // A runner chat's skill run, logged in this machine's plane (SK-20b, #3084):
                // once, as its line is first taken, by the link's logger, in turn, off the
                // runtime, as it writes a file, and how far kept (#4219). What a look there found in
                // a chat's folders is told the same way (#10542).
                if taken && let Some(line) = purlis_core::runnerlines::RunnerLine::of(&event) {
                    shared.skill_line(event.seq, line);
                }
            }
            Told::Pushed(Pushed::Missed {
                device, resumes_at, ..
            }) => {
                let last = lock(&shared.runner_log).missed(&device, resumes_at);
                // What a look found may have been among them: told as a finding is (#10542).
                if let Some(last) = last {
                    shared.skill_line(last, purlis_core::runnerlines::RunnerLine::Missed);
                }
            }
            Told::Pushed(Pushed::LinkDown {
                why,
                key_changed,
                gone,
                refused,
                host_key_changed,
            }) => {
                // The runner let go of every line it handed on over the link that went: each
                // command of its that waits here has gone, its Ask with it (#3408).
                let projects: Vec<Arc<Relayed>> = lock(&shared.hearing).values().cloned().collect();
                for relayed in projects {
                    relayed.lost_its_host(lines.link);
                }
                lock(&shared.runner_log).link(true);
                shared.runner_down.store(true, Ordering::SeqCst);
                // The runner that comes back is asked what it can do before it is told.
                shared.runner_resumes.store(false, Ordering::SeqCst);
                shared.runner_cuts.store(false, Ordering::SeqCst);
                shared.runner_makes_room.store(false, Ordering::SeqCst);
                if key_changed || gone || refused || host_key_changed {
                    shared.runner_gave_up.store(true, Ordering::SeqCst);
                }
                reconnect(&shared, Reconnect::Started(why.into()));
                if key_changed {
                    reconnect(&shared, Reconnect::KeyChanged);
                }
                if gone {
                    reconnect(&shared, Reconnect::Gone);
                }
                if refused {
                    reconnect(&shared, Reconnect::Refused);
                }
                if host_key_changed {
                    reconnect(&shared, Reconnect::HostKeyChanged);
                }
            }
            Told::Pushed(Pushed::LinkBack {}) => {
                lock(&shared.runner_log).link(false);
                shared.runner_down.store(false, Ordering::SeqCst);
                shared.runner_gave_up.store(false, Ordering::SeqCst);
                reconnect(&shared, Reconnect::Over);
                // The runner may have started again while the relay kept this link up, and
                // forgotten what it ran: its host is asked again of every end followed here
                // (#8851). The relay held each project there again before it said so; one the new
                // host would not hold is told NotHeld, which may come first or after, and is
                // asked again as it is held anew.
                let to_ask = lock(&shared.held).asked_again(None);
                asks_whether_they_ended(
                    &tokio::runtime::Handle::current(),
                    &client,
                    &shared,
                    to_ask,
                );
                // A runner that said no end of its log as the link came up is asked again now,
                // and read from there (#3393).
                if !lock(&shared.runner_log).started() {
                    let (client, shared) = (Arc::clone(&client), Arc::clone(&shared));
                    tokio::spawn(async move {
                        if let Ok((device, seq)) = client.log_end().await {
                            let from = read_on_from(&shared, &device);
                            lock(&shared.runner_log).starts_at(device, seq, from);
                            let since = lock(&shared.runner_log).since();
                            let _ = client.subscribe(since).await;
                        }
                    });
                }
            }
            // A browser engine's first download, as it goes (1.37, #2207).
            Told::Pushed(Pushed::EngineDownload {
                program,
                done,
                total,
            }) => crate::enginedownload::here().heard(&program, done, total),
            // The hold goes over the link and waits for its answer: off the runtime.
            Told::Pushed(Pushed::NotHeld { project, why }) => {
                // Held no more until it is held again (#8805).
                lock(&shared.held).projects.remove(&project);
                let hold = lock(&shared.not_held).get(&project).cloned();
                if let Some(hold) = hold {
                    tokio::task::spawn_blocking(move || hold(why));
                }
            }
            Told::Pushed(Pushed::ViewEnded { view, .. }) => {
                // A view the host ended before its first frame: its `view_first_frame` step is
                // let go of as refused, outside the lock (#7864).
                let mut never_drawn = None;
                let drained = {
                    let mut views = lock(&shared.views);
                    match views.drawing.get_mut(&view) {
                        Some(drawing) => {
                            drawing.ended = true;
                            never_drawn = drawing.first.take();
                            drawing.drained
                        }
                        // Ended before its attach was answered (#8535): kept until it is drawn.
                        None => {
                            views.keep_early_end(view);
                            false
                        }
                    }
                };
                drop(never_drawn);
                if drained {
                    finish_view(&shared, view);
                }
            }
            // A reader that fell behind subscribes again: from now for what the host says, and
            // from its cursor for the runner's own log (#3393).
            Told::FellBehind { .. } => {
                // Whether the runner's link came back meanwhile is not known: nothing is left
                // dimmed on a word that may have been missed (#2496).
                lock(&shared.runner_log).link(false);
                reconnect(&shared, Reconnect::Over);
                let since = lock(&shared.runner_log).since();
                let _ = client.subscribe(since).await;
            }
        }
    }
    if said_at_a_phone {
        crate::asknotify::at_a_phone(false);
    }
}

/// One chat the host runs for this project.
struct Program {
    /// Its id in the host.
    id: String,
    /// Its process, until it has ended.
    process: Option<u32>,
    /// The views the window has open on it, by the number the host gave each.
    views: Vec<u32>,
    /// The window's own id for its chat, as told by [`SessionHost::known_as`] (#8926): what the
    /// host's answer of who is open names it by where its start named none. Never carried to
    /// another program under the same number: each start lists one of its own.
    chat: Option<String>,
}

/// A project's chats, run in the session host (#1998): [`SessionHost`] over the window's link.
pub struct HostedSessions {
    connection: Arc<Connection>,
    root: PathBuf,
    /// The one link these chats stay on, once their runner drains and the project's next chats
    /// are started by another of these, on the pool's runner now (#4248).
    stays_on: Arc<Mutex<Option<Arc<HostLink>>>>,
    /// The project's stable id, once the host holds it, and the link it is held on: a host
    /// started again holds it again (#2007).
    held: Arc<Mutex<Option<Held>>>,
    /// What hears the lines the host hands on from the project's hook channel (#2000).
    relayed: Arc<Mutex<Option<Arc<Relayed>>>>,
    running: Arc<Mutex<HashMap<u32, Program>>>,
    /// The chats the host let go of as hibernated (#7630): not running, and still the window's
    /// until they are woken or ended, which closes nothing in the host.
    hibernated: Arc<Mutex<std::collections::HashSet<u32>>>,
    /// The highest number the window knows went out: the host deals them (#2000), and this is
    /// what the window's record keeps and what it tells the host went out before it held the
    /// project. It only rises.
    opened: Arc<AtomicU32>,
    ended: Arc<Mutex<Option<Ends>>>,
    kill_switch: Arc<crate::killswitch::KillSwitch>,
    /// The chats whose program ended with their host, until each is started again or closed
    /// (#2007), each with whether that host was a runner gone for good (#4350).
    lost: LostChats,
    /// Each program the host still had for this project as the window held it, from before
    /// this window, that nothing has reattached yet, by its number (#2006).
    left: Arc<Mutex<HashMap<u32, HeldProgram>>>,
    /// The prompt key the host answered each chat this window launched with (#3369), until the
    /// start asks for it ([`SessionHost::prompt_key_started`]): none from a host before 1.60,
    /// which set none in the chat's environment.
    keys_started: Mutex<HashMap<u32, Option<purlis_core::skillspan::PromptSalt>>>,
    /// Each browser the host still had for this project as the window first held it, from
    /// before this window, until the put back takes them (#2025): `None` until that first hold.
    browsers_left: Arc<Mutex<Option<BrowsersListed>>>,
    /// Why the board the host kept could not be taken as the window held the project, where it
    /// could not (#2006).
    untaken: Arc<Mutex<Option<String>>>,
    /// Which chats are reconnecting, while the link to the runner they run on is down, and who
    /// is told (#2496).
    reconnecting: Arc<Mutex<Dimmed>>,
    /// What tells whoever asked which of the chats are reconnecting: one for the project, so a
    /// link that holds it again tells it once ([`reconnects_of`]).
    reconnects: Reconnects,
    /// Whether the host runs this project's chats on a runner, through the link its host relays
    /// the window's link over (#2446): it composes each harness chat, and its proxies listen on
    /// the runner's ports.
    on_a_runner: bool,
    /// Whether a chat was asked after while a start waited for the runner, so that what the host
    /// has left running was not known then, and none of it is closed as not reattached (#4415).
    left_unread: std::sync::atomic::AtomicBool,
    /// Whether the runner holds the project where it keeps its projects, sent the project's code
    /// by the window (#2046): a pool's runner. A runner a test runs on this machine's disk holds
    /// it at the window's own path, and is sent nothing.
    kept_on_the_runner: bool,
    /// What the runner held of each repository after the window last sent it (#2046).
    sent: Arc<crate::runnercode::Sent>,
    /// What the runner was asked to let go of (#10328).
    folders_asked: crate::runnercode::fetchedfolders::Asked,
    /// Who logs the skill runs of the project's chats a runner keeps in its own checkout
    /// (SK-20b, #3084), told to each link the project is held on there.
    skill_runs: Arc<Mutex<Option<crate::host::RunnerLinesHeard>>>,
    /// The project's permission asks, as this machine's host holds them (#9756).
    asks: Arc<crate::hostedasks::AsksInTheHost>,
}

/// The chats the window was told are reconnecting, until each is reconnected, and who is told
/// (#2496).
#[derive(Default)]
struct Dimmed {
    chats: std::collections::BTreeSet<u32>,
    tell: Option<Reconnecting>,
    /// Why the link to the runner is down, while it is, and since when (#7134): none once it
    /// is back, or once a changed key or a runner gone says it in a Notice of its own.
    down: Option<crate::reconnecting::LinkDown>,
}

/// A project held on a link: its stable id, and which link.
#[derive(Clone)]
struct Held {
    project: String,
    on: u64,
    /// The runners of the pool it may be held on, by name, where this machine keeps any: the
    /// pool's, and each one draining, which a link already on it stays on.
    runners: Vec<String>,
    /// Whether the project's own code went on this hold ([`HostedSessions::sends_the_code`]).
    code_sent: bool,
    /// Which hold this is (#9612): dealt anew at each, so a send that ends after the project was
    /// held again on the same link, which the runner behind it may not be, marks nothing
    /// ([`HostedSessions::sends_the_code`]).
    hold: u64,
}

/// The next number a [`Held`] is dealt.
static HOLDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl HostedSessions {
    /// The chats of the project at `root`, run in the host `connection` reaches.
    pub fn new(connection: Arc<Connection>, root: &Path) -> Self {
        let (running, reconnecting) = (Arc::default(), Arc::default());
        let (lost, ended) = (LostChats::default(), Arc::default());
        connection.hears_of_gone_runners(&lost, &ended, root);
        HostedSessions {
            connection,
            root: root.to_path_buf(),
            stays_on: Arc::default(),
            held: Arc::default(),
            relayed: Arc::default(),
            reconnects: reconnects_of(&running, &reconnecting),
            running,
            hibernated: Arc::default(),
            opened: Arc::default(),
            ended,
            kill_switch: crate::killswitch::KillSwitch::unthrown(),
            lost,
            left: Arc::default(),
            keys_started: Mutex::default(),
            browsers_left: Arc::default(),
            untaken: Arc::default(),
            reconnecting,
            on_a_runner: false,
            left_unread: std::sync::atomic::AtomicBool::new(false),
            kept_on_the_runner: false,
            sent: Arc::default(),
            folders_asked: Default::default(),
            skill_runs: Arc::default(),
            asks: Arc::default(),
        }
    }

    /// [`Self::new`], for a host that runs the project's chats on a runner (#2446): each harness
    /// chat is started there by its names, and each confinement is held as the runner's.
    pub fn on_a_runner(connection: Arc<Connection>, root: &Path) -> Self {
        HostedSessions {
            on_a_runner: true,
            ..Self::new(connection, root)
        }
    }

    /// [`Self::on_a_runner`], for a pool's runner (#2046): the runner holds the project where it
    /// keeps its projects, `<data>/projects/<project id>`, and the window sends it the project's
    /// code as a chat starts or moves there and each workspace's clones before a chat starts in
    /// it.
    pub fn on_a_pools_runner(connection: Arc<Connection>, root: &Path) -> Self {
        HostedSessions {
            kept_on_the_runner: true,
            ..Self::on_a_runner(connection, root)
        }
    }

    /// The confinement the host placed at `placed`, held through `held`: on the window's machine,
    /// or on the runner's, whose ports are not this machine's (#2446).
    fn held(
        &self,
        placed: purlis_core::sandbox::Placed,
        held: crate::hostedconfinement::HeldInTheHost,
    ) -> std::io::Result<purlis_core::sandbox::Confinement> {
        if self.on_a_runner {
            Ok(purlis_core::sandbox::Confinement::held_on_another_machine(
                placed,
                Box::new(held),
            ))
        } else {
            purlis_core::sandbox::Confinement::held_elsewhere(placed, Box::new(held))
        }
    }

    fn relayed(&self) -> Option<Arc<Relayed>> {
        lock(&self.relayed).clone()
    }

    /// This project's own link to the host, waiting at most `within`.
    fn own_link(&self, within: Duration) -> Result<Arc<HostLink>, String> {
        if let Some(link) = lock(&self.stays_on).clone() {
            return Ok(link);
        }
        self.connection.of_project(&self.root, within)
    }

    /// **The project's own link open now**, where one is: never waited for, held or dialled
    /// (#8733), as [`Connection::held_link_of`]. A link stayed on that has ended is none
    /// (#8851): no other link reaches that runner.
    fn link_open_now(&self) -> Option<Arc<HostLink>> {
        match lock(&self.stays_on).clone() {
            Some(stays) => (!stays.has_ended()).then_some(stays),
            None => self.connection.held_link_of(&self.root),
        }
    }

    /// The link, with this project held on it.
    fn link(&self) -> Result<(Arc<HostLink>, String), String> {
        held_on(&self.holding(), false)
    }

    /// A Probe's run, under its Cancel ([`SessionHost::run_probe`]).
    fn a_probe_run(
        &self,
        probe: &crate::host::ProbeRun,
        cancel: &Arc<std::sync::atomic::AtomicBool>,
        runs_at_most: Duration,
    ) -> Result<crate::host::ProbeOutcome, String> {
        use crate::host::ProbeOutcome;
        use purlis_session_protocol::probe::{self, Reading};
        let cancelled = || cancel.load(Ordering::SeqCst);
        if self.kill_switch.is_stopped() {
            return Err(STOPPED.to_owned());
        }
        if cancelled() {
            return Ok(ProbeOutcome::Cancelled);
        }
        let (link, project) = self.link_of_a_start()?;
        if !takes_a_probe(link.version()) {
            return Ok(ProbeOutcome::HostBefore);
        }
        self.sends_the_workspace(&link, &project, false, Some(&probe.workspace))?;
        // By its names alone: the runner composes the script, its sandbox and its doors, and the
        // window is handed nothing of them. It is no chat, so it has no number of the window's.
        let start = StartProgram {
            program: Some(probe.chat.clone()),
            run: Some(probe.run.clone()),
            profile: Some(probe.profile.clone()),
            workspace: Some(probe.workspace.clone()),
            forge: Some(probe.forge.clone()),
            probe_clone: Some(probe.clone.clone()),
            ..StartProgram::of(project, ProgramKind::Probe)
        };
        // One that comes up after the person cancelled is stopped: it is no chat to close.
        let late = |said: Result<Answer, session::CallError>, client: Arc<Client>| {
            if let Ok(Answer::ProgramStarted { program, .. }) = said {
                let handle = tokio::runtime::Handle::current();
                let program = program.clone();
                if let Err(why) = handle.block_on(client.call(Command::Stop {
                    chat: program.clone(),
                })) {
                    tracing::warn!("purlis: a forge check was not stopped: {why}");
                }
                // No chat of the window's holds it, so nothing else takes it off the runner.
                if let Err(why) = handle.block_on(client.call(Command::Close { program })) {
                    tracing::warn!("purlis: a forge check was not closed: {why}");
                }
            }
        };
        let program = match link.call_start(start, late) {
            Ok(Answer::ProgramStarted { program, .. }) => program,
            Ok(other) => {
                return Err(format!(
                    "the session host answered a forge check's start with {other:?}"
                ));
            }
            Err(refused) if refused.code == CANCELLED => return Ok(ProbeOutcome::Cancelled),
            Err(refused) => return Err(refused.why),
        };
        let (tell, told) = std::sync::mpsc::channel();
        link.when_it_ends(
            &program,
            Box::new(move |ending| {
                let _ = tell.send(ending);
            }),
        );
        let began = Instant::now();
        loop {
            match told.recv_timeout(A_PROBE_LOOKS_EVERY) {
                Ok(Ending::Exited(exit)) => {
                    // Closed once it ended: it is no chat, so it keeps no record on the runner.
                    link.send(Command::Close { program });
                    return Ok(ProbeOutcome::Ended(probe::read(&exit)));
                }
                // Its host ended with it: it did not finish.
                Ok(Ending::WithTheHost) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Ok(ProbeOutcome::Ended(Reading::DidNotFinish));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let ran_out = began.elapsed() >= runs_at_most;
                    if cancelled() || ran_out {
                        // Closing stops it: one command, so the two never arrive out of order.
                        link.send(Command::Close { program });
                        return Ok(if ran_out {
                            ProbeOutcome::Ended(Reading::DidNotFinish)
                        } else {
                            ProbeOutcome::Cancelled
                        });
                    }
                }
            }
        }
    }

    /// [`Self::link`] for a chat's start, the one thing that wakes an idle runner: a project held
    /// on a link that is down is held again, and that hold waits for the runner (#4403, #4415).
    /// Its code goes with it.
    ///
    /// A pool's runner that isn't reached, or doesn't come back, refuses the start as a pool not
    /// reached ([`held_on`], #4536): the window offers this machine for it, and starts nothing
    /// here unasked.
    fn link_of_a_start(&self) -> Result<(Arc<HostLink>, String), String> {
        let (link, project) = held_on(&self.holding(), true)?;
        self.sends_the_code(&link, &project)?;
        Ok((link, project))
    }

    /// **The project's own code goes to a pool's runner only for a chat that starts or moves
    /// there** (#2046, #4590): a hold alone asks what the runner has and sends nothing, so a pool
    /// a workspace has left is asked for its chat and given none of what happened since.
    fn sends_the_code(&self, link: &Arc<HostLink>, project: &str) -> Result<(), String> {
        if !self.kept_on_the_runner {
            return Ok(());
        }
        let sent_on_it = || {
            lock(&self.held)
                .as_ref()
                .is_some_and(|on| on.on == link.id && on.code_sent)
        };
        if sent_on_it() {
            return Ok(());
        }
        // **Never `held` across the send** (#9612): it is the lock every request for the link
        // waits on, and a large send keeps it for minutes. Sends of it go one at a time, and a
        // start that waited says how far the other's has got (#10411) and finds the code
        // sent.
        let sends = crate::runnercode::Sends::WithCheckout;
        crate::runnercode::in_its_slot(
            link,
            project,
            "",
            sends,
            crate::runnercode::not_sent,
            |slot| {
                if sent_on_it() {
                    return Ok(());
                }
                self.sends_the_code_on(slot, link, project)
            },
        )
    }

    /// [`Self::sends_the_code`], in the slot of the project's own repository.
    fn sends_the_code_on(
        &self,
        slot: &crate::runnercode::HeldSlot,
        link: &Arc<HostLink>,
        project: &str,
    ) -> Result<(), String> {
        // The hold the send is for. A hold made again on this link while it goes on
        // ([`held_on`]: a runner gone, or a start with the link down) forgets what was sent, and
        // the relay may hold the project on a runner that has none of it.
        let hold_of = || {
            lock(&self.held)
                .as_ref()
                .filter(|on| on.on == link.id)
                .map(|on| on.hold)
        };
        // Once more at most: a hold made again during the second send too is the runner not
        // settling, and the start is refused as one is while a runner comes back.
        for _ in 0..2 {
            let began_on = hold_of();
            // **Nor ever to a chat's fresh runner that holds it already** (#4569): what it holds
            // may be the only copy of its task's work, which this machine's branches would move.
            if !(self.connection.names_a_fresh_runner() && holds_its_own_code(link, project)?) {
                crate::runnercode::send_on(slot, link, project, &self.root, "", &self.sent)?;
            }
            match lock(&self.held).as_mut().filter(|on| on.on == link.id) {
                Some(on) if Some(on.hold) == began_on => {
                    on.code_sent = true;
                    return Ok(());
                }
                // Held again meanwhile: what the send recorded is of the runner before. Forgotten,
                // so the next send asks the runner it is on what it holds.
                Some(_) => crate::runnercode::forget(&self.sent),
                // Held on no link, or another: what this send was for is gone.
                None => return Ok(()),
            }
        }
        Err(THE_RUNNER_COMES_BACK.to_owned())
    }

    /// [`Self::link`], with the project's code sent, for what puts a chat there.
    fn link_with_the_code(&self) -> Result<(Arc<HostLink>, String), String> {
        let (link, project) = self.link()?;
        self.sends_the_code(&link, &project)?;
        Ok((link, project))
    }

    /// **A runner this hold names is gone from where this machine keeps its runners**, so the
    /// next request for the link holds the project again on the same link ([`held_on`], #9612).
    #[cfg(test)]
    pub(crate) fn a_runner_of_the_hold_goes_in_a_test(&self, config: &Path) {
        self.connection.runners_in(config.to_path_buf());
        if let Some(on) = lock(&self.held).as_mut() {
            on.runners.push("gone".to_owned());
        }
    }

    /// [`Self::link`], for the tests that ask the runner over it (#9344).
    #[cfg(test)]
    pub(crate) fn link_in_a_test(&self) -> Result<(Arc<HostLink>, String), String> {
        self.link()
    }

    /// [`Self::link_of_a_start`], for the tests of what a start sends (#4569).
    #[cfg(test)]
    pub(crate) fn link_of_a_start_in_a_test(&self) -> Result<(Arc<HostLink>, String), String> {
        self.link_of_a_start()
    }

    /// **What a start in `workspace` sends before its chat is composed** (#7866), for the tests of
    /// it: the link a start holds the project on, with its own code sent, and the workspace's
    /// clones, as [`Self::open_named`] sends them, by what this window knows the runner holds.
    #[cfg(test)]
    pub(crate) fn sends_of_a_start_in_a_test(&self, workspace: &str) -> Result<(), String> {
        let (link, project) = self.link_of_a_start()?;
        self.sends_the_workspace(&link, &project, false, Some(workspace))
    }

    /// **The workspace's clones as they are here, uncommitted work and all, before the chat starts
    /// on them there** (#2046): sent where the runner keeps the project and the chat's code is
    /// not there already.
    fn sends_the_workspace(
        &self,
        link: &Arc<HostLink>,
        project: &str,
        its_code_is_there: bool,
        workspace: Option<&str>,
    ) -> Result<(), String> {
        self.sends_the_workspace_leaving(link, project, its_code_is_there, workspace, None)
    }

    /// [`Self::sends_the_workspace`], but for the clone `leaving` (by its name), whose branch
    /// folder the chat stands in: that branch goes alone ([`Self::sends_the_branch_folder`]),
    /// and the clone's own checkout does not go at all (#10018).
    fn sends_the_workspace_leaving(
        &self,
        link: &Arc<HostLink>,
        project: &str,
        its_code_is_there: bool,
        workspace: Option<&str>,
        leaving: Option<&str>,
    ) -> Result<(), String> {
        match (self.kept_on_the_runner, its_code_is_there, workspace) {
            (true, false, Some(workspace)) => crate::runnercode::send_workspace(
                link, project, &self.root, workspace, leaving, &self.sent,
            ),
            _ => Ok(()),
        }
    }

    /// **The branch folder a chat stands in**, by its workspace, where its start is on a runner
    /// that keeps the project: None for a chat in no branch folder.
    fn branch_folder_of(
        &self,
        named: &crate::host::Named,
    ) -> Option<(String, session::BranchFolder)> {
        self.kept_on_the_runner
            .then_some(named.folder.as_deref())
            .flatten()
            .and_then(|cwd| purlis_core::codelink::branch_folder_of(&self.root, cwd))
    }

    /// **The branch folder a chat stands in, sent to its pool's runner** (#9608): its branch
    /// goes beside the workspace's clones, where the runner does not hold the chat's code
    /// already, and its start names the folder. None for a chat in no branch folder, and on a
    /// host that shares this machine's folders.
    fn sends_the_branch_folder(
        &self,
        link: &Arc<HostLink>,
        project: &str,
        named: &crate::host::Named,
        stands: Option<(String, session::BranchFolder)>,
    ) -> Result<Option<session::BranchFolder>, String> {
        let Some((workspace, folder)) = stands else {
            return Ok(None);
        };
        if !link.knows_branch_folders() {
            return Err(OLDER_THAN_BRANCH_FOLDERS.to_owned());
        }
        if !named.its_code_is_there {
            // Before the branch is sent: one checked out there is not moved by a send (#10328).
            if let Some(pool) = link.pool_reached().map(pool_named) {
                let there = crate::runnercode::fetchedfolders::There {
                    link,
                    project,
                    root: &self.root,
                    pool,
                    sent: &self.sent,
                };
                crate::runnercode::fetchedfolders::makes_way(&there, &workspace, &folder)?;
            }
            crate::runnercode::send_branch(
                link,
                project,
                &self.root,
                &workspace,
                &folder.repo,
                &folder.branch,
                &self.sent,
            )?;
        }
        Ok(Some(with_the_forges_email(folder)))
    }

    /// **A chat started in a branch folder on a pool's runner**: its branch is noted as running
    /// there, so its commits come back onto it, whether or not its code had to be sent (a chat
    /// moved there already has it). Only once it has started: a start that failed leaves none.
    fn notes_the_run(&self, cwd: &Path, repo: &str, branch: &str) {
        let (Some(pool), Some(config), Some(at)) = (
            self.connection.pool(),
            self.connection.runners_config(),
            purlis_core::worktree::locate(&self.root, cwd),
        ) else {
            return;
        };
        let noted = purlis_core::repofolder::folder(&self.root, &at.workspace, repo)
            .map_err(|why| why.to_string())
            .and_then(|clone| {
                let engine = purlis_core::dockerpool::Docker::engine_on_this_machine();
                crate::runnercode::notes_the_run(engine, &config, &clone, pool, branch)
            });
        if let Err(why) = noted {
            tracing::warn!("purlis: {branch}'s commits will not come back by themselves: {why}");
        }
    }

    /// [`Self::moving_link`], for the tests of what moves over it.
    #[cfg(test)]
    pub(crate) fn moving_link_in_a_test(&self) -> Result<(Arc<HostLink>, String), String> {
        self.moving_link()
    }

    /// The link a chat moves over (#2048): this project held on a pool's runner that keeps it,
    /// of a purlis that moves chats. A chat that moves off it sends it nothing.
    fn moving_link(&self) -> Result<(Arc<HostLink>, String), String> {
        if !self.kept_on_the_runner {
            return Err(crate::host::MOVES_NO_CHAT.to_owned());
        }
        let (link, project) = self.link()?;
        link.moves_chats()?;
        Ok((link, project))
    }

    /// [`Self::moving_link`] for a chat that moves there, with the project's code sent.
    fn link_moving_in(&self) -> Result<(Arc<HostLink>, String), String> {
        let (link, project) = self.moving_link()?;
        self.sends_the_code(&link, &project)?;
        Ok((link, project))
    }

    /// What holds this project on its own link to the host.
    fn holding(&self) -> Holding {
        Holding {
            connection: Arc::clone(&self.connection),
            stays_on: Arc::clone(&self.stays_on),
            held: Arc::clone(&self.held),
            relayed: Arc::clone(&self.relayed),
            opened: Arc::clone(&self.opened),
            left: Arc::clone(&self.left),
            browsers_left: Arc::clone(&self.browsers_left),
            untaken: Arc::clone(&self.untaken),
            root: self.root.clone(),
            reconnects: Arc::clone(&self.reconnects),
            kept_on_the_runner: self.kept_on_the_runner,
            sent: Arc::clone(&self.sent),
            skill_runs: Arc::clone(&self.skill_runs),
        }
    }

    /// Holds the project in the session host now, and takes the board the host keeps for it
    /// (#2194): what a window that comes back does first, so every chat's state and Needs you
    /// are as the host kept them. Only the tests hold one so until a window comes back to a
    /// running host (#2006).
    #[cfg(test)]
    pub(crate) fn hold(&self) -> Result<(), String> {
        self.link().map(|_| ())
    }

    /// [`Self::hold`], with the project's code sent, as a start does.
    #[cfg(test)]
    pub(crate) fn hold_with_the_code(&self) -> Result<(), String> {
        self.link_with_the_code().map(|_| ())
    }

    /// The next number the host deals in this project.
    fn dealt_by_the_host(&self) -> Result<u32, String> {
        self.hears_what_its_home_dealt();
        let (link, project) = self.link()?;
        let deal = || {
            link.call_of_a_start(Command::Deal {
                project: project.clone(),
            })
        };
        match deal()? {
            Answer::Dealt { number } => {
                // A number went out here that the host had not heard of, as `deal` deals while a
                // hold waits: it is told, and deals past it.
                let went_out = self.opened.load(Ordering::Relaxed);
                if number <= went_out {
                    link.call_of_a_start(Command::DealtAlready {
                        project: project.clone(),
                        dealt: went_out,
                    })?;
                    return match deal()? {
                        Answer::Dealt { number } => {
                            self.opened.fetch_max(number, Ordering::Relaxed);
                            Ok(number)
                        }
                        other => Err(format!("the session host answered a deal with {other:?}")),
                    };
                }
                self.opened.fetch_max(number, Ordering::Relaxed);
                Ok(number)
            }
            other => Err(format!("the session host answered a deal with {other:?}")),
        }
    }

    /// Never deals a number the project's home dealt since the window opened it (#10618): the
    /// host asked here may not be that home.
    fn hears_what_its_home_dealt(&self) {
        self.opened.fetch_max(
            purlis_core::homenumbers::at_home(&self.root),
            Ordering::Relaxed,
        );
    }

    /// The link, and the host's id of chat `id`.
    fn program(&self, id: u32) -> Result<(Arc<HostLink>, String), String> {
        let program = lock(&self.running)
            .get(&id)
            .map(|program| program.id.clone())
            .ok_or_else(|| gone(id))?;
        Ok((self.own_link(LINK_WITHIN)?, program))
    }

    /// The link, project and program chat `id`'s prompt is asked of with (#10601): none on a runner,
    /// or where the host is older than being asked ([`session::KNOWS_PROMPTS`]). Refused where no link
    /// came within [`A_PROMPT_IS_SAID_WITHIN`].
    fn asks_of_prompts(&self, id: u32) -> Result<Option<(Arc<HostLink>, String, String)>, String> {
        if self.on_a_runner {
            return Ok(None);
        }
        let program = lock(&self.running)
            .get(&id)
            .map(|program| program.id.clone());
        let Some(program) = program else {
            return Ok(None);
        };
        let link = self.own_link(A_PROMPT_IS_SAID_WITHIN)?;
        let project = lock(&self.held).as_ref().map(|held| held.project.clone());
        let knows = link.version() >= session::KNOWS_PROMPTS;
        Ok(project
            .filter(|_| knows)
            .map(|project| (link, project, program)))
    }

    /// The number a chat opens under: `wanted` where it can still be had, else the next the
    /// host deals.
    fn number_for(&self, wanted: Option<u32>) -> Result<u32, String> {
        let free = wanted.filter(|wanted| *wanted > 0 && !lock(&self.running).contains_key(wanted));
        match free {
            Some(wanted) => {
                self.opened.fetch_max(wanted, Ordering::Relaxed);
                Ok(wanted)
            }
            None => self.dealt_by_the_host(),
        }
    }

    /// Every chat's id in the host, and the link.
    fn every_program(&self) -> Option<(Arc<HostLink>, Vec<String>)> {
        let programs: Vec<String> = lock(&self.running)
            .values()
            .map(|program| program.id.clone())
            .collect();
        let link = self.own_link(Duration::ZERO).ok()?;
        Some((link, programs))
    }

    /// Sends `command` for each program at once, and waits for every answer.
    fn to_every_program(&self, command: impl Fn(String) -> Command) -> usize {
        let Some((link, programs)) = self.every_program() else {
            return 0;
        };
        let asked = programs.len();
        let answers: Vec<_> = programs
            .into_iter()
            .map(|program| {
                let (answered, answer) = std::sync::mpsc::channel();
                let client = Arc::clone(&link.client);
                let command = command(program);
                link.runtime.spawn(async move {
                    let _ = answered.send(client.call(command).await);
                });
                answer
            })
            .collect();
        for answer in answers {
            let _ = answer.recv_timeout(ANSWER_WITHIN);
        }
        asked
    }
}

/// What tells whoever asked which of this project's chats are reconnecting (#2496). While
/// the link the host relays the project's link over is down every chat is, because they
/// all run where that link goes; each chat dimmed is reconnected once the link is back or
/// the window cannot tell, or alone once a view of it draws a snapshot.
fn reconnects_of(
    running: &Arc<Mutex<HashMap<u32, Program>>>,
    dimmed: &Arc<Mutex<Dimmed>>,
) -> Reconnects {
    let (running, dimmed) = (Arc::clone(running), Arc::clone(dimmed));
    Arc::new(move |heard| {
        let (chats, reconnection) = match heard {
            Reconnect::Started(why) => {
                let chats: Vec<u32> = lock(&running).keys().copied().collect();
                let mut dimmed = lock(&dimmed);
                dimmed.chats.extend(chats.iter().copied());
                let since = dimmed
                    .down
                    .as_ref()
                    .map_or_else(crate::reconnecting::now_secs, |was| was.since);
                // Unreachable until the host says it refused (#7187): it says so next.
                dimmed.down = Some(crate::reconnecting::LinkDown {
                    why: why.to_string(),
                    since,
                    state: crate::reconnecting::LinkState::Unreachable,
                });
                (chats, Reconnection::Reconnecting)
            }
            Reconnect::Over => {
                lock(&dimmed).down = None;
                let chats = std::mem::take(&mut lock(&dimmed).chats);
                (chats.into_iter().collect(), Reconnection::Reconnected)
            }
            // A changed key is said whatever chats there are: the window says it once for the
            // project, and its chats stay dimmed.
            Reconnect::KeyChanged => {
                lock(&dimmed).down = None;
                let chats: Vec<u32> = lock(&dimmed).chats.iter().copied().collect();
                if let Some(tell) = lock(&dimmed).tell.clone() {
                    tell(chats, Reconnection::KeyChanged);
                }
                return;
            }
            // **A runner gone ends its chats** (#7187, CONTEXT.md: Start again on this pool),
            // as a forgotten pool does: nothing is left to reconnect, so they are not dimmed.
            Reconnect::Gone => {
                lock(&dimmed).down = None;
                let chats = std::mem::take(&mut lock(&dimmed).chats);
                (chats.into_iter().collect(), Reconnection::RunnerGone)
            }
            // The chats stay dimmed, and the reason stays in the link's down: the window shows
            // it as refused, with Check pool (#7187).
            Reconnect::Refused => {
                let chats: Vec<u32> = lock(&dimmed).chats.iter().copied().collect();
                if let Some(down) = lock(&dimmed).down.as_mut() {
                    down.state = crate::reconnecting::LinkState::Refused;
                }
                (chats, Reconnection::Refused)
            }
            Reconnect::HostKeyChanged => {
                let chats: Vec<u32> = lock(&dimmed).chats.iter().copied().collect();
                if let Some(down) = lock(&dimmed).down.as_mut() {
                    down.state = crate::reconnecting::LinkState::HostKeyChanged;
                }
                (chats, Reconnection::HostKeyChanged)
            }
            Reconnect::PoolForgotten => {
                lock(&dimmed).down = None;
                let chats = std::mem::take(&mut lock(&dimmed).chats);
                (chats.into_iter().collect(), Reconnection::PoolForgotten)
            }
            Reconnect::Drawn(view) => {
                let chat = lock(&running)
                    .iter()
                    .find_map(|(id, program)| program.views.contains(&view).then_some(*id));
                let Some(chat) = chat.filter(|chat| lock(&dimmed).chats.remove(chat)) else {
                    return;
                };
                (vec![chat], Reconnection::Reconnected)
            }
        };
        let mut chats = chats;
        chats.sort_unstable();
        let tell = lock(&dimmed).tell.clone();
        if let (false, Some(tell)) = (chats.is_empty(), tell) {
            tell(chats, reconnection);
        }
    })
}

/// **Whether the runner `link` reaches holds the project `project`'s own repository with a
/// commit** (#4569), which no hold sends code over. A runner that can't say holds no fresh
/// runner's task: one that cannot list what it holds can never be proved to hold nothing more. A
/// list that is not whole is taken as holding it, so nothing is sent over what it missed.
fn holds_its_own_code(link: &HostLink, project: &str) -> Result<bool, String> {
    // The ordinary wait: this may run under a lock the window's commands wait on.
    holds_its_own_code_within(link, project, link.answer_within())
}

/// [`holds_its_own_code`], waiting at most `within`, and saying what helps where that ran out.
pub(crate) fn holds_its_own_code_within(
    link: &HostLink,
    project: &str,
    within: Duration,
) -> Result<bool, String> {
    let Some(held) = link.repos_held_unless_late(within) else {
        return Err(format!(
            "This task's runner did not say within {} seconds what it holds, so nothing was \
             started. Its check can take longer on a very large image. Start the task again in a \
             moment, as a second look is often quicker.",
            within.as_secs()
        ));
    };
    let Some((repos, unread)) = held? else {
        return Err(
            "This pool's runner image is too old to give a task a runner of its own, since it \
             can't list what it holds. Update the pool's runner image to this purlis's version."
                .to_owned(),
        );
    };
    Ok(!unread.is_empty()
        || repos
            .iter()
            .any(|repo| repo.project == project && repo.path.is_empty() && !repo.refs.is_empty()))
}

/// The project at `root`'s own link to the host `connection` reaches, with the project held on
/// it (#2178): `held` keeps its id
/// once it is. Before the hold the host's lines for the project are heard through `relayed`,
/// and after it the host is told the numbers `opened` has dealt (#2000); the window takes the
/// board the host kept, or keeps why it could not in `untaken` (#2194, #2006), and what the
/// host still runs of the project from before this window in `left` (#2006).
///
/// `for_a_start` is whether a chat is starting. Only then is a project on a link that is down held
/// again. A person's or dispatch's start waits for a runner on its way back before it takes the
/// hold's lock, so the window's commands, which take that lock, do not wait on the runner (#4415).
fn held_on(holding: &Holding, for_a_start: bool) -> Result<(Arc<HostLink>, String), String> {
    let Holding {
        connection,
        stays_on,
        held,
        relayed,
        opened,
        left,
        browsers_left,
        untaken,
        root,
        reconnects,
        kept_on_the_runner,
        sent,
        skill_runs,
    } = holding;
    let stays = lock(stays_on).clone();
    // **A pool's runner this machine could not reach for a start is a pool not reached**
    // (#4536): only this machine's own findings are marked so, here the link not coming up
    // ([`waits_off_the_lock`] marks the runner not coming back); nothing a runner answers is.
    let not_reached = |why: String| match connection.pool().filter(|_| for_a_start) {
        Some(pool) if *kept_on_the_runner && why != START_CANCELLED => {
            crate::poolprofiles::not_reached(pool, &why)
        }
        _ => why,
    };
    let link = match stays {
        Some(link) => link,
        None if can_be_cancelled() => connection
            .of_project(root, UNTIL_THE_HOST_SAYS)
            .map_err(not_reached)?,
        None => connection
            .of_project(root, LINK_WITHIN)
            .map_err(not_reached)?,
    };
    // A runner this was held on is kept no more (Make the runner again, a drain's end): the
    // relay holds the project on the one after it, which answers yes and holds none of its
    // code, so no word comes back that it does not hold it. While its link is down a start holds
    // it again too: a hold is the step that wakes an idle runner and waits for it, and what
    // comes next on the link would only be refused (#4403).
    let stays_held = |on: &Held| {
        on.on == link.id
            && !(*kept_on_the_runner
                && ((for_a_start && lock(&link.shared.runner_log).link_is_down())
                    || a_runner_is_gone(connection, &on.runners)))
    };
    let waits = for_a_start && *kept_on_the_runner && waits_for_its_runner();
    // Decided once: a link that came back during the wait still needs what a hold does after it,
    // its programs read and its board taken above all.
    let waited = waits && !lock(held).as_ref().is_some_and(stays_held);
    // **One `hold_project` row for a start's hold** (#7864): begun before its wait for the
    // runner and ended by the hold after it, so a sum counts the wait once. The redials the kept
    // link makes meanwhile are for no Start, and in none of its sums.
    let waited_hold = if waited {
        Some(waits_off_the_lock(holding, &link)?)
    } else {
        None
    };
    let mut held = lock(held);
    if !waited
        && let Some(on) = &*held
        && stays_held(on)
    {
        return Ok((link, on.project.clone()));
    }
    // Another start waits for the runner: this would hold the lock until a quick command's limit.
    if !waits && link.shared.holds_waiting.load(Ordering::SeqCst) > 0 {
        return Err(THE_RUNNER_COMES_BACK.to_owned());
    }
    if held.as_ref().is_some_and(|on| on.on == link.id) {
        crate::runnercode::forget(sent);
    }
    // Read before the hold and the send, so a runner removed during them is seen as gone next.
    let runners = if *kept_on_the_runner {
        runners_of_the_link(connection, &link)
    } else {
        Vec::new()
    };
    let project = purlis_core::scaffold::planefile::id_to_hold_by(root)
        .map_err(|why| format!("this project has no id the session host can name it by: {why}"))?;
    // Before the hold, so the host's first line for the project is heard.
    if let Some(relayed) = lock(relayed).clone() {
        if !*kept_on_the_runner {
            relayed.home().is_awaited();
        }
        link.hear_project(&project, relayed);
    }
    // A runner that keeps the project in its own checkout logs its chats' skill runs there: the
    // window logs them here from its log (#3084). One on this machine's disk logs them here.
    if *kept_on_the_runner && let Some(tell) = lock(skill_runs).clone() {
        link.hear_runner_lines(&project, tell);
    }
    link.when_reconnecting(Arc::clone(reconnects));
    // A runner holds it where it keeps its projects, `<data>/projects/<project id>`, and is sent
    // the project's own code to check out there as a chat starts or moves there (#2046, #4590).
    // Timed as the start's `hold_project` (#7864), and only a start's: a hold again after a
    // re-link, or the auto-save's, is no step of a start and writes no row of one.
    let step = waited_hold.or_else(|| {
        for_a_start.then(|| {
            purlis_session_protocol::steps::begin(purlis_session_protocol::steps::Name::HoldProject)
        })
    });
    let hold = link.call_of_a_start(Command::HoldProject {
        project: project.clone(),
        project_path: if *kept_on_the_runner {
            String::new()
        } else {
            root.display().to_string()
        },
    });
    if let Some(step) = step {
        match &hold {
            Err(why) if why == START_CANCELLED => step.cancelled(),
            _ => drop(step.ended(hold.as_ref().map(|_| ()))),
        }
    }
    hold.map_err(|why| format!("{NOT_HELD} {why}"))?;
    link.when_not_held(&project, holds_again(holding, link.id, &project));
    link.now_holds(&project);
    // The numbers that went out before the host held the project are never dealt again.
    let dealt = opened.load(Ordering::Relaxed);
    if dealt > 0 {
        link.call_of_a_start(Command::DealtAlready {
            project: project.clone(),
            dealt,
        })?;
    }
    // The board the host keeps, taken whole, and each move the window makes from now on told
    // to it (#2194). A board the host does not answer is none: the window's own goes on, and is
    // told from now on. A pool's runner keeps none: this machine's host keeps the board of every
    // chat of the project, those on runners included (#2046).
    if let (false, Some(relayed)) = (*kept_on_the_runner, lock(relayed).clone()) {
        let kept = match link.call(Command::Board {
            project: project.clone(),
        }) {
            Ok(Answer::Board(board)) if !board.is_null() => serde_json::from_value(board)
                .inspect_err(|why| {
                    tracing::warn!(
                        "purlis: the board the session host keeps could not be read: {why}"
                    );
                    *lock(untaken) = Some(format!(
                        "the board the session host kept could not be read ({why})"
                    ));
                })
                .ok(),
            Ok(_) => None,
            Err(why) => {
                tracing::warn!("purlis: the session host did not answer its board: {why}");
                // Said on each chat reattached: its state is not the host's (#2006).
                *lock(untaken) = Some(why);
                None
            }
        };
        relayed.keep_with(link.board_keeper(&project), kept);
        // The host is the project's home, and answers its chats' quick questions from what this
        // window tells it (#10617, ADR 0134). An older one hands each to the window as before.
        if link.version() >= purlis_session_protocol::session::DECIDES {
            relayed
                .home()
                .tell_through(home_teller(&link, &project), home_asker(&link, &project));
        } else {
            relayed.home().is_none();
        }
    }
    // What the host still runs, or ran, in the project from before this window: each chat a
    // put back finds here is reattached rather than started again (#2006). A host started
    // again after its last ended has none.
    if link.version() >= REATTACHES {
        let within = if can_be_cancelled() {
            UNTIL_THE_HOST_SAYS
        } else {
            ANSWER_WITHIN
        };
        match link.call_refused_within(
            Command::ProgramsOf {
                project: project.clone(),
            },
            within,
        ) {
            Ok(Answer::Programs(programs)) => {
                // Its browsers, from a host of 1.39 or later (#2025), taken back with their
                // chats once the put back has settled: those of the first hold alone, so a
                // re-link never hands back a browser this window started since.
                let (mut browsers, mut chats): (Vec<HeldProgram>, Vec<HeldProgram>) = programs
                    .into_iter()
                    .partition(|program| program.kind == ProgramKind::Browser);
                // A chat taken back that runs without the sandbox on a pool's runner leaves it
                // untrusted (D-2050-27), and the browsers there end, not taken back
                // (D-2050-28): the host clears a browser's data folder as it ends.
                let taints = |chat: &HeldProgram| {
                    purlis_core::runnertaint::taints(chat.kind, chat.sandbox.as_ref())
                };
                let marked = chats.iter().find(|chat| taints(chat)).map(|chat| {
                    let cause = purlis_core::runnertaint::Cause::of(chat.sandbox.as_ref());
                    Marked::now(cause, Some(chat.number)).in_project(root)
                });
                if connection.pool().is_some()
                    && let Some(marked) = marked
                    && untrust_taking_back(connection, &link, &mut browsers, &marked).is_err()
                {
                    // Where that cannot be kept, such a chat does not run on, as a start whose
                    // mark cannot be kept does not (#3702).
                    for chat in chats.extract_if(.., |chat| taints(chat)) {
                        link.send(Command::Close {
                            program: chat.program,
                        });
                    }
                }
                // On a pool's runner, what the first hold found alone: a hold again while a put
                // back goes on must not ask to close a chat it already took back (#4271).
                let first_hold = lock(browsers_left).is_none();
                if first_hold || connection.pool().is_none() {
                    *lock(left) = chats
                        .into_iter()
                        .map(|program| (program.number, program))
                        .collect();
                }
                lock(browsers_left).get_or_insert(BrowsersListed {
                    on: RunnerName::reached_by(&link),
                    browsers,
                });
            }
            // Whether a chat runs there without the sandbox is not known: on a pool's runner it
            // counts as one that does (D-2050-27).
            Ok(other) => {
                tracing::warn!("purlis: the session host answered its programs with {other:?}");
                let _ = untrust_taking_back(connection, &link, &mut Vec::new(), &not_said());
            }
            Err(refused) => {
                if refused.code == purlis_session_protocol::session::PROGRAMS_NOT_KNOWN {
                    tracing::info!("purlis: {}", refused.why);
                } else {
                    tracing::warn!(
                        "purlis: the session host did not say its programs: {}",
                        refused.why
                    );
                }
                // A draining runner removed while it was asked took what it ran with it. A runner
                // its relay did not ask, one before 1.67, is marked no more than it was when it was
                // answered for with none; what it runs is not known, so nothing kept there is
                // settled as gone (#4684).
                let not_asked =
                    refused.code == purlis_session_protocol::session::PROGRAMS_NOT_KNOWN;
                if !not_asked && !connection.asked_a_runner_kept_no_more() {
                    let _ = untrust_taking_back(connection, &link, &mut Vec::new(), &not_said());
                }
            }
        }
    }
    *held = Some(Held {
        project: project.clone(),
        on: link.id,
        runners,
        code_sent: false,
        hold: HOLDS.fetch_add(1, Ordering::SeqCst),
    });
    // What became of the starts lost before (#10845).
    connection.checks_lost_starts(root);
    // Held: a mark that a runner would not hold it goes (#2846).
    crate::notheld::held(root);
    Ok((link, project))
}

/// The names of the runners `connection`'s pool has now: its own and each one draining. None
/// where this machine keeps none, or they cannot be read.
fn runners_of_the_pool(connection: &Connection) -> Vec<String> {
    let (Some(config), Some(pool)) = (connection.runners_config(), connection.pool()) else {
        return Vec::new();
    };
    let draining = purlis_core::runners::draining(&config).unwrap_or_default();
    purlis_core::runners::runner_for(&config, pool)
        .into_iter()
        .chain(draining.into_iter().filter(|kept| kept.pool() == pool))
        .map(|kept| kept.name().to_owned())
        .collect()
}

/// **The runners a project held on `link` depends on**: the one the link reached, as its host said
/// it, while this machine keeps it, read or not; else, for a runner made again in its place or a
/// host that names none, the pool's.
fn runners_of_the_link(connection: &Connection, link: &HostLink) -> Vec<String> {
    let reached = link.reached_runner().filter(|runner| {
        connection
            .runners_config()
            .is_some_and(|config| !matches!(purlis_core::runners::named(&config, runner), Ok(None)))
    });
    match reached {
        Some(runner) => vec![runner.to_owned()],
        None => runners_of_the_pool(connection),
    }
}

/// Whether this machine no longer keeps one of `runners`. A list that cannot be read says nothing
/// is gone: a resend of the whole project waits for an answer.
fn a_runner_is_gone(connection: &Connection, runners: &[String]) -> bool {
    let Some(config) = connection.runners_config() else {
        return false;
    };
    runners
        .iter()
        .any(|name| matches!(purlis_core::runners::named(&config, name), Ok(None)))
}

/// **A chat the window takes back on a pool's runner ran, or may have run, without the sandbox**
/// (D-2050-27, D-2050-28): the pool is untrusted, and each browser left there, `browsers`, is
/// ended over `link` rather than taken back; `marked` says what marks it. Nothing for a connection
/// to this machine's host. Answers why the pool's runners could not be kept so.
fn untrust_taking_back(
    connection: &Connection,
    link: &HostLink,
    browsers: &mut Vec<HeldProgram>,
    marked: &Marked,
) -> Result<(), String> {
    if connection.pool().is_none() {
        return Ok(());
    }
    let kept = connection.ran_unsandboxed(marked).inspect_err(|why| {
        tracing::warn!("purlis: {why}");
    });
    for browser in browsers.drain(..) {
        link.send(Command::Close {
            program: browser.program,
        });
    }
    kept
}

/// The mark of a runner that did not say how its chats run.
fn not_said() -> Marked {
    Marked::now(purlis_core::runnertaint::Cause::NotSaid, None)
}

/// What the window says of a project its host could not hold, before the host's words (#2645).
pub(crate) const NOT_HELD: &str = "The host this project's chats run on does not hold it, so \
     nothing was sent. purlis asks it again the next time you start or use a chat here. The host \
     said:";

/// **What holds the project again once the runner no longer holds it** (#2645): the host that
/// relays the project's link `on` to a runner says, in the runner's words, that the runner's link
/// could not hold it after a re-link. The window stops counting it as held there, and holds it
/// again over the link, so its chats and their hooks carry on. Where the runner refuses
/// again, the project stays not held, and every command that needs the hold tries again and is
/// refused in the runner's words ([`NOT_HELD`]). A project held again since on another link is
/// left as it is.
fn holds_again(holding: &Holding, on: u64, project: &str) -> NotHeld {
    let holding = holding.clone();
    // The connection holds the link that holds this: it is not kept alive by it.
    let connection = Arc::downgrade(&holding.connection);
    let Holding {
        stays_on,
        held,
        relayed,
        opened,
        left,
        browsers_left,
        untaken,
        root,
        reconnects,
        kept_on_the_runner,
        sent,
        skill_runs,
        ..
    } = holding;
    let project = project.to_owned();
    Arc::new(move |why: String| {
        {
            let mut held = lock(&held);
            if !held
                .as_ref()
                .is_some_and(|held| held.on == on && held.project == project)
            {
                return;
            }
            *held = None;
        }
        // A runner that holds it again may hold none of what was sent before.
        crate::runnercode::forget(&sent);
        tracing::warn!(
            "purlis: the runner no longer holds project {project} after a re-link ({why}); \
             holding it again"
        );
        let Some(connection) = connection.upgrade() else {
            return;
        };
        let holding = Holding {
            connection,
            stays_on: Arc::clone(&stays_on),
            held: Arc::clone(&held),
            relayed: Arc::clone(&relayed),
            opened: Arc::clone(&opened),
            left: Arc::clone(&left),
            browsers_left: Arc::clone(&browsers_left),
            untaken: Arc::clone(&untaken),
            root: root.clone(),
            reconnects: Arc::clone(&reconnects),
            kept_on_the_runner,
            sent: Arc::clone(&sent),
            skill_runs: Arc::clone(&skill_runs),
        };
        if let Err(again) = held_on(&holding, false) {
            tracing::warn!("purlis: project {project} is not held where its chats run: {again}");
            // Marked in the Pools group until a hold is taken (#2846), in the runner's words:
            // only a refusal of the hold, never what purlis itself could not do.
            if let Some(words) = again.strip_prefix(NOT_HELD) {
                crate::notheld::not_held(&holding.root, words.trim_start());
            }
        }
    })
}

/// **How long a dispatch's first hold is waited for** (#4415): a cluster pool's `vouchWait`, which
/// is what the host waits, and a quick command's limit after it. A dispatch has no Cancel, and
/// nothing else would end this wait where a runner keeps its link and never answers.
fn a_dispatchs_hold_within(connection: &Connection) -> Duration {
    let vouching = connection.runners_config().and_then(|config| {
        let pool = connection.pool()?;
        purlis_core::runners::cluster_pools(&config)
            .ok()?
            .into_iter()
            .find(|one| one.name() == pool)
            .map(|one| one.vouch_wait())
    });
    vouching.unwrap_or_default() + ANSWER_WITHIN
}

/// **A start's first hold, off the hold's lock** (#4415): the host's answer waits while the runner
/// comes back, and nothing else waits on it. The person's Cancel ends a person's wait, and
/// [`a_dispatchs_hold_within`] a dispatch's. Holding again is harmless, so [`held_on`] goes on as
/// it does for any hold, and is answered at once. Answers the start's `hold_project` step, still
/// running, for that hold to end (#7864); a wait that fails ends it here.
fn waits_off_the_lock(
    holding: &Holding,
    link: &HostLink,
) -> Result<purlis_session_protocol::steps::Step, String> {
    struct Waited<'a>(&'a AtomicUsize);
    impl Drop for Waited<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&holding.root)
        .map_err(|why| format!("this project has no id the session host can name it by: {why}"))?;
    // Before the hold, as in `held_on`, so the host's first line for the project is heard.
    if let Some(relayed) = lock(&holding.relayed).clone() {
        link.hear_project(&project, relayed);
    }
    link.when_reconnecting(Arc::clone(&holding.reconnects));
    link.shared.holds_waiting.fetch_add(1, Ordering::SeqCst);
    let _waited = Waited(&link.shared.holds_waiting);
    let hold = Command::HoldProject {
        project,
        project_path: String::new(),
    };
    // Read before the hold goes out: this machine's host says a link is down, and a runner can't,
    // so a refusal while it already was is the host's, not the runner's (#4536).
    let was_down = lock(&link.shared.runner_log).link_is_down();
    let within = (!can_be_cancelled()).then(|| a_dispatchs_hold_within(&holding.connection));
    // The start's `hold_project` on the runner (#7864), until the hold after the wait ends it.
    let step =
        purlis_session_protocol::steps::begin(purlis_session_protocol::steps::Name::HoldProject);
    let waited = step.inside(|| link.call_held_for_a_start(hold, within));
    if let Err(Unanswered::Here(why)) = &waited
        && why == START_CANCELLED
    {
        step.cancelled();
        return Err(format!("{NOT_HELD} {START_CANCELLED}"));
    }
    // Refused by any other way out.
    waited.map(|_| step).map_err(|unanswered| {
        // **The runner not coming back is this machine's own finding** (#4536): no answer in
        // time, the link ended, or a refusal while the link was already down. What a runner
        // says over a link that is up is never marked, whatever its code.
        let (here, said) = match unanswered {
            Unanswered::Here(why) => (why != START_CANCELLED, why),
            Unanswered::Host(refused) => (was_down, refused.why),
        };
        match holding.connection.pool() {
            Some(pool) if here => crate::poolprofiles::not_reached(pool, &said),
            _ => format!("{NOT_HELD} {said}"),
        }
    })
}

/// `start`, stamped with the Start this thread works for (1.98, #7864), where it names none: so
/// the host's `harness_spawn` line names it too, and a runner's log joins this one. A host before
/// 1.98 ignores it.
fn with_this_threads_start(mut start: StartProgram) -> StartProgram {
    if start.start.is_none() {
        start.start = purlis_session_protocol::steps::start_id().map(|id| id.to_string());
    }
    start
}

/// **A start's hold that was not answered with yes** (#4536): what this window found itself, or
/// the host's refusal as it came.
enum Unanswered {
    Here(String),
    Host(purlis_session_protocol::session::Refusal),
}

/// How long a window waits to send its `relay_to` once more, where the host refused it because
/// another link holds the window's name (#2744): long enough for the host to see the end of the
/// window's link from before a restart, short enough that a person does not notice it.
const NAMED_AGAIN_AFTER: Duration = Duration::from_millis(500);

/// The session protocol version whose host takes the window's name for a link (#2623).
const NAMES_ITSELF: purlis_session_protocol::version::Version =
    purlis_session_protocol::version::Version {
        major: 1,
        minor: 31,
    };

/// The session protocol version whose host says what a window that comes back reattaches
/// (#2006).
const REATTACHES: purlis_session_protocol::version::Version =
    purlis_session_protocol::version::Version {
        major: 1,
        minor: 13,
    };

/// What holds a project on its own link to the host, for a thread of its own: [`held_on`]'s.
#[derive(Clone)]
struct Holding {
    connection: Arc<Connection>,
    stays_on: Arc<Mutex<Option<Arc<HostLink>>>>,
    held: Arc<Mutex<Option<Held>>>,
    relayed: Arc<Mutex<Option<Arc<Relayed>>>>,
    opened: Arc<AtomicU32>,
    left: Arc<Mutex<HashMap<u32, HeldProgram>>>,
    browsers_left: Arc<Mutex<Option<BrowsersListed>>>,
    /// Why the board the host kept could not be taken, where it could not (#2006).
    untaken: Arc<Mutex<Option<String>>>,
    root: PathBuf,
    /// Told what the project's link hears of the runner its host relays it to (#2496).
    reconnects: Reconnects,
    /// Whether the project is held on a runner where it keeps it, with its code sent (#2046).
    kept_on_the_runner: bool,
    /// What the runner held of each repository after the window last sent it.
    sent: Arc<crate::runnercode::Sent>,
    /// Who logs the skill runs of the project's chats there (#3084).
    skill_runs: Arc<Mutex<Option<crate::host::RunnerLinesHeard>>>,
}

/// A project the session host saves for the window (#2002): asked for once the link is ready,
/// off the thread that opened the project, and stopped when this is dropped.
struct SavedInTheHost {
    asked: Arc<Mutex<Asked>>,
    poke: std::sync::mpsc::Sender<crate::autosave::Poke>,
    /// Who says which chats are mid-turn: the plane, once it is built.
    mid_turn: Arc<Mutex<Option<crate::autosave::MidTurn>>>,
    /// A quit already stopped it, answered or not: its drop asks nothing more of the host.
    stopped_by_a_quit: bool,
}

#[derive(Default)]
struct Asked {
    /// Dropped: nothing more is asked of the host.
    stopped: bool,
    /// The host saves the project, on this link.
    saving: Option<(Arc<HostLink>, String)>,
    /// The window's link to the host that was last asked, whatever it answered: a host started
    /// again is asked once, on its own (#2007).
    asked_on: Option<u64>,
}

impl SavedInTheHost {
    fn start(holding: Holding, told: crate::autosave::Told) -> SavedInTheHost {
        let asked: Arc<Mutex<Asked>> = Arc::default();
        let (poke, poked) = std::sync::mpsc::channel();
        let asking = Arc::clone(&asked);
        let mid_turn: Arc<Mutex<Option<crate::autosave::MidTurn>>> = Arc::default();
        let board = Arc::clone(&mid_turn);
        let started = std::thread::Builder::new()
            .name("saved in the session host".into())
            .spawn(move || {
                if !ask_to_save(&holding, &asking, &told, &board) {
                    return;
                }
                // What the window pokes: a fetch is the host's to make. A chat's end the host
                // hears for itself, as its program ends. And a host started again after its
                // last ended is asked again, on its own link, as soon as it is there (#2007).
                loop {
                    let poke = match poked.recv_timeout(LOOK_FOR_A_NEW_HOST_EVERY) {
                        Ok(poke) => Some(poke),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    };
                    let asked = lock(&asking);
                    if asked.stopped {
                        return;
                    }
                    let on = asked.asked_on;
                    let now = holding
                        .connection
                        .wait(Duration::ZERO)
                        .ok()
                        .map(|link| link.id);
                    if now.is_some() && now != on {
                        drop(asked);
                        if !ask_to_save(&holding, &asking, &told, &board) {
                            return;
                        }
                        continue;
                    }
                    if let (Some(crate::autosave::Poke::Fetch), Some((link, project))) =
                        (poke, &asked.saving)
                    {
                        link.send(Command::FetchProject {
                            project: project.clone(),
                        });
                    }
                }
            });
        if let Err(why) = started {
            tracing::warn!("purlis: the project's saving was not asked of the session host: {why}");
        }
        SavedInTheHost {
            asked,
            poke,
            mid_turn,
            stopped_by_a_quit: false,
        }
    }

    /// Stops the host's saving, waiting at most `within` for its answer: whether it answered.
    /// Nothing asked of the host, or nothing more to stop, is stopped.
    fn stop_within(&self, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        // A start still being asked holds this until the host answers it: waited for only
        // until the deadline.
        let mut asked = loop {
            match self.asked.try_lock() {
                Ok(asked) => break asked,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(std::sync::TryLockError::WouldBlock) => {
                    tracing::warn!("purlis: the session host did not answer the project's saving");
                    return false;
                }
            }
        };
        asked.stopped = true;
        let answered = match asked.saving.take() {
            Some((link, project)) => {
                forget(&link, &project);
                let left = deadline.saturating_duration_since(Instant::now());
                match link.call_within(Command::StopSaving { project }, left) {
                    Ok(_) => true,
                    Err(why) => {
                        tracing::warn!("purlis: the session host did not stop saving: {why}");
                        false
                    }
                }
            }
            None => true,
        };
        drop(asked);
        // Wakes the poke thread, which sees it is stopped.
        let _ = self.poke.send(crate::autosave::Poke::Fetch);
        answered
    }
}

/// How often a project the host saves looks for a host started again after its last ended.
const LOOK_FOR_A_NEW_HOST_EVERY: Duration = Duration::from_millis(250);

/// **Asks the host the link reaches now to save the project `holding` holds** (#2002), holding
/// it there first: told what each look did, and asking the window's board who is mid-turn.
/// Answers whether to go on, which is not once the saving was stopped.
fn ask_to_save(
    holding: &Holding,
    asking: &Mutex<Asked>,
    told: &crate::autosave::Told,
    board: &Arc<Mutex<Option<crate::autosave::MidTurn>>>,
) -> bool {
    let root = &holding.root;
    let (link, project) = match held_on(holding, false) {
        Ok(held) => held,
        Err(why) => {
            tracing::warn!(
                "purlis: {} is not saved by itself on this launch: {why}",
                root.display()
            );
            return true;
        }
    };
    // The window reads the standing again as the host says it moved, as it did when its own
    // worker said so.
    lock(&link.shared.savings).insert(project.clone(), {
        let (root, told) = (root.clone(), Arc::clone(told));
        Arc::new(move |looked| {
            purlis_core::planegit::touch(&root);
            told(looked);
        })
    });
    // And the host asks the window's board who is mid-turn.
    let board = Arc::clone(board);
    lock(&link.shared.turns).insert(
        project.clone(),
        Arc::new(move |workspace: &str| {
            let ask = lock(&board).clone();
            ask.map(|ask| ask(workspace))
        }),
    );
    let mut asked = lock(asking);
    if asked.stopped {
        forget(&link, &project);
        return false;
    }
    // By the window's own link: a host started again is a new one of those.
    asked.asked_on = holding
        .connection
        .wait(Duration::ZERO)
        .ok()
        .map(|window| window.id);
    match link.call(Command::StartSaving {
        project: project.clone(),
    }) {
        Ok(_) => asked.saving = Some((link, project)),
        Err(why) => {
            forget(&link, &project);
            tracing::warn!(
                "purlis: the session host does not save {}: {why}",
                root.display()
            );
        }
    }
    true
}

/// This machine's host, as a project's asks are given to it and answered through it (#9756): the
/// project's link, with the project held on it.
struct AsksHost {
    link: Arc<HostLink>,
    project: String,
}

impl AsksHost {
    /// The host `holding`'s project is held on, which hands the answers it takes to `asks`' own
    /// window from now on, and has it give them again as the link to it ends.
    fn reached(
        holding: &Holding,
        asks: &Arc<crate::hostedasks::AsksInTheHost>,
    ) -> Option<AsksHost> {
        let (link, project) = held_on(holding, false)
            .inspect_err(|why| {
                tracing::debug!(
                    "purlis: the session host holds none of this project's asks: {why}"
                );
            })
            .ok()?;
        lock(&link.shared.asks_here).insert(project.clone(), Arc::downgrade(asks));
        Some(AsksHost { link, project })
    }

    /// [`Self::reached`], over a link open now alone: a host that is not there holds no ask, so
    /// an answer to one never waits for it.
    fn there_now(
        holding: &Holding,
        asks: &Arc<crate::hostedasks::AsksInTheHost>,
    ) -> Option<AsksHost> {
        holding.connection.held_link_of(&holding.root)?;
        Self::reached(holding, asks)
    }
}

impl crate::hostedasks::Host for AsksHost {
    fn project(&self) -> &str {
        &self.project
    }

    fn holds_asks(&self) -> bool {
        self.link.version() >= purlis_session_protocol::session::HOLDS_ASKS
    }

    fn call(
        &self,
        command: Command,
        within: Duration,
    ) -> Result<Answer, purlis_session_protocol::session::Refusal> {
        self.link.call_refused_within(command, within)
    }

    fn reads_for_phones(&self) -> bool {
        self.link.version() >= purlis_session_protocol::session::READS_FOR_PHONES
    }

    fn some_phone_paired(&self) -> bool {
        matches!(
            self.link
                .call_refused_within(Command::Phones, Duration::from_secs(5)),
            Ok(Answer::Phones(now)) if !now.phones.is_empty()
        )
    }
}

/// What tells the host over `link`, which holds `project`, what the window knows of its chats
/// (#10617). It waits for the answer, so it is called on a thread of its own.
fn home_teller(link: &Arc<HostLink>, project: &str) -> crate::homefacts::Teller {
    let (link, project) = (Arc::downgrade(link), project.to_owned());
    Arc::new(move |telling, part| {
        let link = link.upgrade().ok_or("its link ended")?;
        let facts = serde_json::to_value(telling).map_err(|why| why.to_string())?;
        let takes_masks = may_be_given_masks(link.version(), link.pool.is_some());
        if part.is_some() && !takes_masks {
            return Err("this host is given nothing of what this window masks".to_owned());
        }
        let masks = part
            .map(|part| serde_json::to_string(part).map(GivenMasks::new))
            .transpose()
            .map_err(|_| "what this window masks could not be sent".to_owned())?;
        let told = Command::TellHome {
            project: project.clone(),
            facts,
            masks,
        };
        match link.call_within(told, ANSWER_WITHIN)? {
            // It decides nothing, so it holds nothing this window should.
            Answer::HomeHolds(serde_json::Value::Null) => {
                Ok(purlis_core::decider::HomeHolds::default())
            }
            Answer::HomeHolds(holds) => {
                let mut holds: purlis_core::decider::HomeHolds =
                    serde_json::from_value(holds).map_err(|why| why.to_string())?;
                if !takes_masks {
                    // So it is given none, and told of no chat that its masks know all of it.
                    (holds.lines_ended, holds.since) = (None, None);
                    // Nor is anything it says it masks alone taken.
                    holds.to_come.clear();
                    holds.to_mark.clear();
                    (holds.offer, holds.one_is_gone) = (None, false);
                }
                Ok(holds)
            }
            _ => Err("it answered something else".to_owned()),
        }
    })
}

/// What asks the host over `link`, which holds `project`, for a part of what it alone masks (#10619):
/// this machine's own alone, as [`may_be_given_masks`].
fn home_asker(link: &Arc<HostLink>, project: &str) -> crate::homefacts::AsksFor {
    let (link, project) = (Arc::downgrade(link), project.to_owned());
    Arc::new(move |list, at| {
        let link = link.upgrade().ok_or("its link ended")?;
        let gives = may_be_given_masks(link.version(), link.pool.is_some())
            && link.version() >= session::GIVES_MASKS;
        if !gives {
            return Err("nothing this host says it masks is taken".to_owned());
        }
        let asked = Command::HomeMasks {
            project: project.clone(),
            list: list.to_owned(),
            at,
        };
        match link.call_within(asked, ANSWER_WITHIN)? {
            // A fixed message: serde's own text can quote what came.
            Answer::HomeMasks(part) => serde_json::from_str(part.as_str())
                .map_err(|_| "what this host masks could not be read".to_owned()),
            _ => Err("it answered something else".to_owned()),
        }
    })
}

/// **Whether a host that speaks `version` may be given what this window masks** (#10619): this
/// machine's own alone, and never a runner's (`on_a_pool`), whatever it says it takes.
fn may_be_given_masks(version: purlis_session_protocol::version::Version, on_a_pool: bool) -> bool {
    !on_a_pool && version >= session::KNOWS_MASKS
}

/// Nobody on this window is told of `project`'s saving, or asked of its turns, any more.
fn forget(link: &HostLink, project: &str) {
    lock(&link.shared.savings).remove(project);
    lock(&link.shared.turns).remove(project);
}

impl crate::autosave::Saver for SavedInTheHost {
    fn poker(&self) -> std::sync::mpsc::Sender<crate::autosave::Poke> {
        self.poke.clone()
    }

    /// What the host asks of this window's board ([`Pushed::WhoIsMidTurn`]).
    fn asks_mid_turn_of(&self, ask: crate::autosave::MidTurn) {
        *lock(&self.mid_turn) = Some(ask);
    }

    fn stop_by(mut self: Box<Self>, deadline: Instant) -> bool {
        self.stopped_by_a_quit = true;
        self.stop_within(deadline.saturating_duration_since(Instant::now()))
    }
}

/// Stops the host's saving and answers once the host has: a close's or a quit's own save comes
/// after, so the project is never saved by both. A quit stops it sooner ([`Self::stop_within`]).
impl Drop for SavedInTheHost {
    fn drop(&mut self) {
        if !self.stopped_by_a_quit {
            self.stop_within(ANSWER_WITHIN);
        }
    }
}

/// What kind of program the host is asked to start: a shell is the operator's, or the person's
/// own login shell with no harness in it; anything else, a profile's own command among them, is
/// a harness. The host lets the window's shell through the kill switch (ADR 0071, ruled 3), and
/// the window refuses, before it asks, every shell that is not the operator's.
fn kind_of(opening: &Opening) -> ProgramKind {
    let the_persons_shell = opening.harness.is_none() && opening.program.is_none();
    if opening.operator_shell || the_persons_shell {
        ProgramKind::Shell
    } else {
        ProgramKind::Harness
    }
}

/// The window's own start, as the host is handed it. Where the chat's hooks report is the
/// host's to say (#2000), so the launch says nothing of it.
fn launch_of(opening: &Opening, program: String) -> Launch {
    let confinement = opening.confinement.clone();
    Launch {
        program,
        args: opening.args.clone(),
        cwd: opening.cwd.clone(),
        set: opening.env.clone(),
        strip: opening.env_strip.clone(),
        pass: opening.env_pass.clone(),
        declared: opening.declared_env.clone(),
        harness: opening.harness.map(|harness| harness.name().to_owned()),
        git_hooks: opening
            .git_hooks
            .as_ref()
            .map(|hooks| hooks.dir().display().to_string()),
        reporting: None,
        confinement,
        prompt_key: opening
            .prompt_key
            .as_ref()
            .and_then(purlis_core::skillspan::PromptSalt::key),
        pools_held: opening
            .pools_held
            .as_ref()
            .map(|held| held.iter().map(|path| path.display().to_string()).collect()),
    }
}

impl HostedSessions {
    /// Starts `start` in the host as chat `id`, over `link`, and keeps it: what [`SessionHost::open`]
    /// and [`SessionHost::open_named`] share once each has said what the start is.
    fn started(
        &self,
        link: &Arc<HostLink>,
        id: u32,
        start: StartProgram,
        operator_shell: bool,
        announce: &dyn Fn(u32),
        asked_to_run: &crate::host::AskedToRun,
    ) -> Result<Begun, NotBegun> {
        let kind = start.kind;
        // A start whose answer is lost may have started it: on a pool's runner, a chat of a kind
        // that runs without the sandbox counts as one that did (D-2050-27), until the runner
        // says what the start did (#10845). A host that refused it with a code that says so
        // ([`NOTHING_STARTED`]) started nothing.
        //
        // `lost` is that start, where it is of a kind that taints a pool's runner. No host is asked
        // for its name before one that nothing can be asked of later: one that names no run, or is
        // sent without the sandbox.
        let without_sandbox = pooltrust::goes_without_the_sandbox(&start);
        let lost =
            if self.connection.pool().is_some() && purlis_core::runnertaint::taints(kind, None) {
                let instance = if without_sandbox || start.run.is_none() {
                    None
                } else {
                    // Not answered, the start is never sent, and marks nothing.
                    link.its_instance()?
                };
                Some(purlis_core::runnertaint::LostStart::now(
                    start.run.clone().unwrap_or_else(purlis_core::reopen::mint),
                    start.project.clone(),
                    &self.root,
                    id,
                    self.connection.runner_of(link),
                    instance,
                ))
            } else {
                None
            };
        // Before the program exists, so its very first hook lands somewhere, and with nothing
        // asked of the host between it and the start.
        announce(id);
        // What a chat its host says runs `sandboxed` marks the pool with.
        let marked = {
            let root = self.root.clone();
            move |sandboxed: Option<&session::RunSandbox>| {
                Marked::now(purlis_core::runnertaint::Cause::of(sandboxed), Some(id))
                    .in_project(&root)
            }
        };
        let may_have_run = {
            let (connection, root) = (Arc::clone(&self.connection), self.root.clone());
            let lost = lost.clone();
            // Once for a start: a late error says nothing new of one the check may have cleared.
            let counted = Arc::new(std::sync::atomic::AtomicBool::new(false));
            move || {
                let Some(lost) = &lost else {
                    return;
                };
                if counted.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                if let Err(kept) = connection.lost_a_start(lost.clone()) {
                    tracing::warn!("purlis: {kept}");
                }
                connection.checks_lost_starts(&root);
            }
        };
        let unclear = |why: String| {
            may_have_run();
            why
        };
        if was_cancelled() {
            return Err(START_CANCELLED.to_owned().into());
        }
        // What a chat that comes up after the person cancelled comes to: closed, and on a pool's
        // runner counted as it ran. One whose start is lost counts as one that may have run.
        let late = {
            let connection = Arc::clone(&self.connection);
            let (may_have_run, lost) = (may_have_run.clone(), lost.clone());
            move |said: Result<Answer, session::CallError>, client: Arc<Client>| {
                let closes = match said {
                    Ok(Answer::ProgramStarted {
                        program, sandbox, ..
                    }) => {
                        if let Some(lost) = &lost
                            && purlis_core::runnertaint::taints(kind, sandbox.as_ref())
                            && let Err(kept) = connection.ran_after_all(
                                lost,
                                purlis_core::runnertaint::Cause::of(sandbox.as_ref()),
                            )
                        {
                            tracing::warn!("purlis: {kept}");
                        }
                        Some(program)
                    }
                    Err(why)
                        if why
                            .refusal()
                            .is_some_and(|said| says_nothing_started(&said.code)) =>
                    {
                        None
                    }
                    _ => {
                        may_have_run();
                        None
                    }
                };
                if let Some(program) = closes {
                    tracing::info!("purlis: a chat came up after its start was cancelled: closed");
                    let handle = tokio::runtime::Handle::current();
                    if let Err(why) = handle.block_on(client.call(Command::Close { program })) {
                        tracing::warn!("purlis: it was not closed: {why}");
                    }
                }
            }
        };
        // From here its program may run there, whatever the window hears (#4781).
        asked_to_run.mark();
        let started = match link.call_start(start, late) {
            // The host runs it under the number the window announced, or the window would key
            // it under one its hooks do not carry: it is closed, and the start fails.
            Ok(Answer::ProgramStarted {
                program,
                number,
                sandbox,
                ..
            }) if number != Some(id) => {
                link.send(Command::Close { program });
                // It ran, however briefly.
                if purlis_core::runnertaint::taints(kind, sandbox.as_ref())
                    && let Err(kept) = self.connection.ran_unsandboxed(&marked(sandbox.as_ref()))
                {
                    tracing::warn!("purlis: {kept}");
                }
                return Err(NotBegun::from(format!(
                    "the session host started this chat as number {}, not {id}, so it was \
                     closed; start it again",
                    number.map_or_else(|| "none".to_owned(), |number| number.to_string())
                )));
            }
            Ok(Answer::ProgramStarted {
                program,
                process,
                confined,
                sandbox,
                prompt_key,
                armed_skills,
                skills_not_there,
                ..
            }) => (
                program,
                process,
                confined.map(|confined| *confined),
                sandbox,
                prompt_key,
                armed_skills.map(|armed| session::ArmedSkill::bounded(*armed)),
                skills_not_there.and_then(|not| not.bounded()),
            ),
            Ok(other) => {
                return Err(NotBegun::from(unclear(format!(
                    "the session host answered a start with {other:?}"
                ))));
            }
            // A runner that no longer holds the profile as it was kept started nothing (#7863).
            Err(refused) if refused.code == session::PROFILE_CHANGED => {
                asked_to_run.unmark();
                return Err(NotBegun {
                    why: refused.why,
                    profile_changed: true,
                });
            }
            // Only a refusal whose code says nothing started is taken at its word (#3702).
            Err(refused)
                if refused.code == CANCELLED
                    || refused.code == WAITED_OUT
                    || says_nothing_started(&refused.code) =>
            {
                // A cancel, or the pool's answer wait run out, is this window giving up on the
                // answer, not a refusal: the host may start it yet (#8446).
                if refused.code != CANCELLED && refused.code != WAITED_OUT {
                    asked_to_run.unmark();
                }
                // The runner was too busy to say in time: it is asked of from now on, whatever
                // comes to `late` (#10845), and one sent without the sandbox marks it at once. One
                // that cannot be asked of is left to `late` alone, as a cancelled one is: its
                // answer is still awaited.
                let asked_of = lost.as_ref().is_some_and(|lost| lost.instance.is_some());
                if refused.code == WAITED_OUT && (asked_of || without_sandbox) {
                    may_have_run();
                }
                return Err(refused.why.into());
            }
            Err(refused) => return Err(unclear(refused.why).into()),
        };
        let (program, pid, confined, ran, prompt_key, armed_skills, skills_not_there) = started;
        // A chat that runs on a pool's runner with nothing holding its files leaves that runner
        // trusted with no browser and no login until it is made again (D-2050-27): kept here,
        // where no runner reaches, before it is kept as running. Where that cannot be kept, it
        // does not run.
        if let Some(pool) = self.connection.pool()
            && purlis_core::runnertaint::taints(kind, ran.as_ref())
            && let Err(why) = self.connection.ran_unsandboxed(&marked(ran.as_ref()))
        {
            link.send(Command::Close { program });
            return Err(NotBegun::from(format!(
                "this chat runs without the sandbox on pool {pool}'s runner, and {why}, so it \
                 was closed"
            )));
        }
        self.runs(link, id, &program, pid);
        lock(&self.lost).remove(&id);
        // A stop that landed while this program was being started is carried out now.
        if !operator_shell && self.kill_switch.is_stopped() {
            link.send(Command::Stop { chat: program });
        }
        Ok(Begun {
            id,
            confined,
            ran,
            prompt_key: prompt_key
                .as_ref()
                .and_then(purlis_core::skillspan::PromptSalt::answered),
            armed_skills,
            skills_not_there,
            runner: self.runner_named(link),
        })
    }

    /// **Whether this project's chats' files are read over a link of `version` to the runner
    /// its connection's links reach** (#6387, #6949): [`crate::runnerfiles::reads_files_over`]
    /// of that runner, false where the window reads none there.
    fn reads_its_runners_files_over(
        &self,
        version: purlis_session_protocol::version::Version,
    ) -> bool {
        let (Some(named), Some(config)) = (
            self.connection.link_name(),
            self.connection.runners_config(),
        ) else {
            return false;
        };
        crate::runnerfiles::reads_files_over(&config, named, version)
    }

    /// **The runner `link` reached, as a chat's tab names it** (#2977): [`runner_shown`], none
    /// on a link to this machine's host.
    fn runner_named(&self, link: &HostLink) -> Option<String> {
        Some(runner_shown(self.connection.pool()?, link.reached_runner()))
    }
}

/// **A pool's runner, as a chat's tab names it** (#2977, #6078): `<pool>/<runner>` where its host
/// named the runner (1.48), as Devices names a Docker pool's runner; the pool alone where it did
/// not, and for a cluster pool's runner, which the window names nowhere but by its pool: its
/// shared runner, which the cluster names after its pool, and a chat's own runner, whose name is
/// an id made from the chat's (`fresh-…`, #3818).
pub(crate) fn runner_shown(pool: &str, reached: Option<&str>) -> String {
    match reached {
        Some(runner) if runner != pool && !runner.starts_with("fresh-") => {
            format!("{pool}/{runner}")
        }
        _ => pool.to_owned(),
    }
}

/// **How a start's wait ends, as its step says it** (#7236, #3833): `done` where it started,
/// `refused` where its host refused it, and `gave_up` where its host's relay had no answer
/// ([`session::NOT_ANSWERED`]): the runner may have started it, and a start that worked is never
/// logged as refused.
fn start_step_ends(
    step: purlis_session_protocol::steps::Step,
    answer: Result<Answer, session::Refusal>,
) -> Result<Answer, session::Refusal> {
    if matches!(&answer, Err(refusal) if refusal.code == session::NOT_ANSWERED) {
        step.gave_up();
        return answer;
    }
    step.ended(answer)
}

/// **The refusals of a start that say nothing started** (#3702): any other, or none, may have
/// started it (a relay's [`session::NOT_ANSWERED`] is one, #3833), and on a pool's runner a chat
/// that may have run without the sandbox counts as one that did (D-2050-27).
const NOTHING_STARTED: &[&str] = &[
    session::UNKNOWN_COMMAND,
    session::MALFORMED,
    session::NO_SUCH_PROJECT,
    session::NOT_ALLOWED,
    session::NOT_STARTED,
    session::STOPPED,
    session::KEY_CHANGED,
    session::PROFILE_CHANGED,
    // A relay's link to the runner that is down or stopped (1.109, #9345): nothing was sent on.
    session::NOT_LINKED,
    session::LINK_STOPPED,
    // Refused before anything of it was made (1.140, #10752).
    session::NO_ROOM,
];

/// **Whether a start refused with `code` started nothing** ([`NOTHING_STARTED`]).
fn says_nothing_started(code: &str) -> bool {
    NOTHING_STARTED.contains(&code)
}

/// **Why a start did not begin** ([`HostedSessions::started`]), in words, and whether its runner
/// refused it as no longer holding its profile as it was kept (1.99, #7863), which a keep made
/// again answers.
#[derive(Debug)]
struct NotBegun {
    why: String,
    profile_changed: bool,
}

impl From<String> for NotBegun {
    fn from(why: String) -> Self {
        NotBegun {
            why,
            profile_changed: false,
        }
    }
}

impl From<NotBegun> for String {
    fn from(not: NotBegun) -> Self {
        not.why
    }
}

/// **A start that names what its runner must still hold of its profile, begun** (#7863, ADR 0078
/// as amended 2026-11-27): where the runner refuses it as not holding that, the profile is kept
/// again, its settings put back, and the chat started once more, naming nothing then. A keep that
/// fails is why the chat did not start. No start ever goes on over settings the runner was not
/// shown to hold, or was not just made to.
fn begun_as_kept<T>(
    start: StartProgram,
    held: Option<&crate::host::ProfileHeld>,
    mut begin: impl FnMut(StartProgram, bool) -> Result<T, NotBegun>,
) -> Result<T, NotBegun> {
    let start = StartProgram {
        profile_held: held.map(|held| held.digest.clone()),
        ..start
    };
    match begin(start.clone(), true) {
        Err(not) if not.profile_changed => {
            let Some(held) = held else {
                return Err(not);
            };
            tracing::info!("purlis: a runner no longer held a profile as kept: kept again");
            held.keep_again()?;
            begin(
                StartProgram {
                    profile_held: None,
                    ..start
                },
                false,
            )
        }
        begun => begun,
    }
}

/// What [`HostedSessions::started`] heard of a start: its number, the confinement the host named
/// to this link where it named one, and how the host applied the sandbox to its run (1.29).
struct Begun {
    id: u32,
    confined: Option<session::Confined>,
    ran: Option<session::RunSandbox>,
    /// The chat's prompt key, as the host said it (1.60, #3369).
    prompt_key: Option<purlis_core::skillspan::PromptSalt>,
    /// The skills the host armed it with, where it composed it and says (1.77, #4218).
    armed_skills: Option<Vec<session::ArmedSkill>>,
    /// The skills its persona names that it started without there, where the host says some
    /// (1.81, #2977).
    skills_not_there: Option<session::SkillsNotThere>,
    /// The runner it started on, as its tab names it ([`HostedSessions::runner_named`]).
    runner: Option<String>,
}

/// What a start of a chat in a branch folder is refused with on a runner before 1.111 (#9608).
const OLDER_THAN_BRANCH_FOLDERS: &str = "the pool's runner is older than this app, so it can't \
    start this chat on its branch. Nothing was started. Update the pool's runner, then start the \
    chat again.";

/// Each call is documented once, on [`SessionHost`].
impl HostedSessions {
    /// Opens a terminal view of session `id` into `sink`, with at most `history` lines of
    /// history (#4742), `paced` by what the pane reports it drew (#4733) or acknowledged as it
    /// is handed over; `whole` told once its snapshot has all been handed to `sink`.
    fn watch_paced(
        &self,
        id: u32,
        sink: Sink,
        history: u32,
        paced: bool,
        whole: Option<Whole>,
    ) -> Result<Watching, String> {
        let (link, program) = self.program(id)?;
        attach_terminal(&link, program, history, sink, paced, whole, |view| {
            // Listed before it draws, so its first snapshot finds whose view it is (#2496).
            if let Some(program) = lock(&self.running).get_mut(&id) {
                program.views.push(view);
            }
        })
    }
}

/// **Opens a terminal view of `program` on `link`**, with at most `history` lines of history,
/// drawn into `sink` (`paced` by what the pane reports it drew), `whole` told once its snapshot
/// has all been handed to it: `listed` is told the view before anything is drawn.
fn attach_terminal(
    link: &HostLink,
    program: String,
    history: u32,
    sink: Sink,
    paced: bool,
    whole: Option<Whole>,
    listed: impl FnOnce(u32),
) -> Result<Watching, String> {
    let attached = match link.call(Command::AttachView {
        program: program.clone(),
        kind: ViewKind::Terminal,
        role: None,
        rate: None,
        history: Some(history),
    })? {
        Answer::Attached(attached) => attached,
        other => return Err(format!("the session host answered a view with {other:?}")),
    };
    listed(attached.view);
    link.draw(attached.view, &program, sink, paced, whole);
    Ok(Watching {
        view: attached.view,
        size: Size {
            columns: attached.cols,
            rows: attached.rows,
        },
        older: attached.older.unwrap_or(0),
    })
}

/// Closes view `view` on `link`: nothing more is drawn from it, and the host is told, where
/// `program` still names what it is a view of.
fn detach_terminal(link: &HostLink, program: Option<String>, view: u32) {
    link.undraw(view);
    if let Some(program) = program {
        link.send(Command::DetachView { program, view });
    }
}

impl SessionHost for HostedSessions {
    /// Its chats run in the host: who is open is the host's to say (H1.1).
    fn answers_who_is_open(&self) -> bool {
        true
    }

    /// Asked over the link the project is held on now, and never waiting on a hold, as
    /// [`Self::build_slot_place`] is. A host too old to say keeps no slots.
    fn building_in_a_slot(&self) -> Result<Vec<u32>, String> {
        if self.kept_on_the_runner {
            return Ok(Vec::new());
        }
        let (on, project) = {
            let held = match self.held.try_lock() {
                Ok(held) => held,
                Err(std::sync::TryLockError::Poisoned(held)) => held.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    return Err("the project is being held on its session host".to_owned());
                }
            };
            held.as_ref()
                .map(|on| (on.on, on.project.clone()))
                .ok_or("the project is not held on a session host yet")?
        };
        let link = self
            .link_open_now()
            .filter(|link| link.id == on)
            .ok_or("the link to the session host is lost")?;
        Ok(link
            .build_slots()?
            .map(|slots| purlis_core::buildslots::building(&slots, &project))
            .unwrap_or_default())
    }

    /// Asked over the link the project is held on now, and never waiting on a hold, as
    /// [`SessionHost::ask_who_is_open`] is. A runner that keeps the project in its own checkout
    /// builds there, in no slot of this machine's.
    fn build_slot_place(&self, number: u32) -> Option<(u32, u32)> {
        if self.kept_on_the_runner {
            return None;
        }
        let (on, project) = {
            let held = match self.held.try_lock() {
                Ok(held) => held,
                Err(std::sync::TryLockError::Poisoned(held)) => held.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return None,
            };
            held.as_ref().map(|on| (on.on, on.project.clone()))?
        };
        let link = self.link_open_now().filter(|link| link.id == on)?;
        let slots = link.build_slots().ok()??;
        purlis_core::buildslots::place_of(&slots, &project, number)
    }

    /// Asked over the link the project is held on now, and only that one: nothing is held or
    /// dialled for it. A project not held there yet has not been answered for
    /// ([`HostUnknown::NotAnswered`]); one whose link has gone since, as at the host's restart, is
    /// [`HostUnknown::LinkLost`] until the window holds it again.
    ///
    /// A pool's runner that keeps the project in its own checkout runs its chats there, where
    /// none stands in or claims a folder of this machine's: it answers no chat, unasked.
    ///
    /// **Never waits on a hold** (review of #8545): [`held_on`] keeps `held` across its call to
    /// the host, so a hold under way, which a hung host keeps for as long as the hold waits, has
    /// not been answered ([`HostUnknown::NotAnswered`]) rather than waited for past
    /// `Limits.host_answer_within`.
    fn ask_who_is_open(&self, said: purlis_core::sweep::sweeper::Said) {
        if self.kept_on_the_runner {
            return said(Ok(OpenChats::nobody()));
        }
        let held = match self.held.try_lock() {
            Ok(held) => held,
            Err(std::sync::TryLockError::Poisoned(held)) => held.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return said(Err(HostUnknown::NotAnswered));
            }
        };
        let Some((on, project)) = held.as_ref().map(|on| (on.on, on.project.clone())) else {
            drop(held);
            return said(Err(HostUnknown::NotAnswered));
        };
        drop(held);
        match self.link_open_now() {
            Some(link) if link.id == on => {
                link.ask_who_is_open(&project, Arc::clone(&self.running), said);
            }
            _ => said(Err(HostUnknown::LinkLost)),
        }
    }

    /// The host's id of a chat on this machine's host. None from a runner's host: a phone
    /// reaches only this machine's (#9764).
    fn program_of(&self, id: u32) -> Option<String> {
        if self.kept_on_the_runner {
            return None;
        }
        lock(&self.running)
            .get(&id)
            .map(|program| program.id.clone())
    }

    fn ends_program(&self, program: &str) {
        match self.link() {
            Ok((link, _)) => link.send(Command::Close {
                program: program.to_owned(),
            }),
            Err(why) => tracing::warn!("purlis: a chat's program was not ended ({why})"),
        }
    }

    /// Every chat of a pool's runner's host is that runner's: it records their turns where the
    /// link to it speaks 1.78 (#5427).
    fn records_turns_of(&self, _id: u32) -> bool {
        self.kept_on_the_runner && self.link().is_ok_and(|(link, _)| link.knows_turns())
    }

    fn undo_turn_on(
        &self,
        _pool: &str,
        place: &purlis_core::files::turns::Place,
        turn: &purlis_core::files::TurnKey,
    ) -> Result<purlis_session_protocol::session::Answer, String> {
        let (link, project) = self.link()?;
        link.undo_turn(&project, place, turn)
    }

    fn open(
        &self,
        wanted: Option<u32>,
        opening: &Opening,
        announce: &dyn Fn(u32),
    ) -> Result<u32, String> {
        if !opening.operator_shell && self.kill_switch.is_stopped() {
            return Err(STOPPED.to_owned());
        }
        // A profile's credentials are handed to a program the window starts, and never over the
        // link (#2036): a chat that is handed some is not started here.
        if !opening.handed.is_empty() {
            return Err(NOT_HANDED_IN_THE_HOST.to_owned());
        }
        if self.on_a_runner && opening.harness.is_some() {
            return Err(COMPOSED_ON_THE_RUNNER.to_owned());
        }
        let (link, project) = self.link_of_a_start()?;
        let program = opening
            .program
            .clone()
            .unwrap_or_else(crate::sessions::shell);
        let id = self.number_for(wanted)?;
        // The run this start begins, as the window minted it (ADR 0066).
        let start = StartProgram {
            number: Some(id),
            run: opening.run.clone(),
            cols: Some(opening.size.columns),
            rows: Some(opening.size.rows),
            launch: Some(launch_of(opening, program)),
            // A host before 1.42 ignores it, and this window ends the chat as it comes back.
            ends_with_its_window: opening.ends_with_its_window,
            ..StartProgram::of(project, kind_of(opening))
        };
        self.started(
            &link,
            id,
            start,
            opening.operator_shell,
            announce,
            &crate::host::AskedToRun::default(),
        )
        .map(|begun| {
            lock(&self.keys_started).insert(begun.id, begun.prompt_key);
            begun.id
        })
        .map_err(String::from)
    }

    fn open_named(
        &self,
        wanted: Option<u32>,
        named: &Named,
        hearing: purlis_core::sandbox::plan::Hearing,
        announce: &dyn Fn(u32),
    ) -> Result<crate::host::Composed, String> {
        use crate::hostedconfinement::{Hears, HeldInTheHost, placed};
        if self.kill_switch.is_stopped() {
            return Err(STOPPED.to_owned());
        }
        if self.on_a_runner && named.without_sandbox {
            return Err(SANDBOXED_ON_A_RUNNER.to_owned());
        }
        let (link, project) = self.link_of_a_start()?;
        // The clone whose branch folder the chat stands in goes as that branch alone: its own
        // checkout, often a `main` left far behind, is no part of the chat (#10018).
        let stands_in = self.branch_folder_of(named);
        let leaving = stands_in
            .as_ref()
            .filter(|(workspace, _)| named.workspace.as_deref() == Some(workspace.as_str()))
            .map(|(_, folder)| folder.repo.as_str());
        self.sends_the_workspace_leaving(
            &link,
            &project,
            named.its_code_is_there,
            named.workspace.as_deref(),
            leaving,
        )?;
        // Until the runner has the chat, no fetch asks for the folder it will stand in (#10328).
        let _starting = stands_in
            .as_ref()
            .map(|(workspace, folder)| self.folders_asked.starts(workspace, folder));
        let branch_folder = self.sends_the_branch_folder(&link, &project, named, stands_in)?;
        let stands = branch_folder
            .as_ref()
            .map(|folder| (folder.repo.clone(), folder.branch.clone()));
        let id = self.number_for(wanted)?;
        // The confinement the host composes for it, named to this window where its proxy is to
        // ask here (#2407), and heard before the start, so nothing its proxy does is missed.
        let confinement = hearing.asks.is_some().then(purlis_core::reopen::mint);
        if let Some(confinement) = &confinement {
            link.hear(confinement, Hears::of(hearing));
        }
        // Its own chat and the run this start begins (ADR 0066), which its trust event is
        // written under in the host.
        let start = StartProgram {
            number: Some(id),
            cols: Some(named.size.columns),
            rows: Some(named.size.rows),
            program: Some(named.chat.clone().unwrap_or_else(purlis_core::reopen::mint)),
            run: Some(named.run.clone().unwrap_or_else(purlis_core::reopen::mint)),
            persona: named.persona.clone(),
            profile: named.profile.clone(),
            workspace: named.workspace.clone(),
            resume: named.resume.clone(),
            first_message: named.first_message.clone(),
            without_sandbox: named.without_sandbox,
            tools_allowed: named.tools_allowed.clone(),
            tools_allowed_lines: named.tools_allowed_lines.clone(),
            plane_skills: Some(named.plane_skills),
            // Asked about where the host leaves it out, so said only where it asks this window.
            alone: if confinement.is_some() {
                named.alone.clone()
            } else {
                Vec::new()
            },
            confinement: confinement.clone(),
            // Its forge route on this desktop, which its runner opens its doors from (#8734).
            forge: named.forge.clone(),
            branch_folder,
            ..StartProgram::of(project, ProgramKind::Harness)
        };
        let unheard = |confinement: &Option<String>| {
            if let Some(confinement) = confinement {
                link.unhear(confinement);
            }
        };
        let forge_ignored = ignores_its_forge_route(link.version(), named.forge.is_some());
        // How the host applied the sandbox to the run it composed, by its own record (#2692).
        let Begun {
            id,
            confined,
            ran,
            prompt_key,
            armed_skills,
            skills_not_there,
            runner,
        } = begun_as_kept(start, named.profile_held.as_ref(), |start, first| {
            // Announced once, before the first: a start made again is the same chat.
            let announce: &dyn Fn(u32) = if first { announce } else { &|_| {} };
            self.started(&link, id, start, false, announce, &named.asked_to_run)
        })
        .inspect_err(|_| unheard(&confinement))?;
        if let (Some((repo, branch)), Some(cwd)) = (&stands, named.folder.as_deref()) {
            self.notes_the_run(cwd, repo, branch);
        }
        // Held from here, where the host named it to this window: dropping it, on any path, lets
        // the host end it. A host that named none tells this window nothing of it.
        let named_here =
            confined.filter(|confined| confinement.as_ref() == Some(&confined.confinement));
        let (Some(confinement), Some(confined)) = (confinement.clone(), named_here) else {
            unheard(&confinement);
            return Ok(crate::host::Composed {
                number: id,
                confinement: None,
                ran,
                prompt_key,
                armed_skills,
                skills_not_there,
                runner,
                forge_ignored,
            });
        };
        let held = HeldInTheHost::new(confinement, Arc::clone(&link), true);
        // One the window cannot hold is let go of, and the chat that runs in it is closed with
        // it: a chat is never left running behind a start that says it did not start.
        let confinement = match self.held(placed(&confined), held) {
            Ok(confinement) => confinement,
            Err(why) => {
                let _ = self.close(id);
                return Err(format!(
                    "purlis could not hold the network the session host started for this \
                         chat ({why}), so it closed the chat: start it again"
                ));
            }
        };
        Ok(crate::host::Composed {
            number: id,
            confinement: Some(confinement),
            ran,
            prompt_key,
            armed_skills,
            skills_not_there,
            runner,
            forge_ignored,
        })
    }

    fn run_probe(
        &self,
        probe: &crate::host::ProbeRun,
        cancel: &Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<crate::host::ProbeOutcome, String> {
        // Under the person's Cancel as a chat's start is, so it ends the wait for a runner that
        // does not answer, and not only a Probe that runs (#8288).
        cancelled_by(Arc::clone(cancel), || {
            self.a_probe_run(probe, cancel, A_PROBE_RUNS_AT_MOST)
        })
    }

    fn input(&self, id: u32, bytes: &[u8]) -> Result<(), String> {
        let (link, program) = self.program(id)?;
        link.call(Command::Write {
            chat: program,
            bytes: bytes.to_vec(),
            whose: None,
        })
        .map(|_| ())
    }

    fn input_of(
        &self,
        id: u32,
        whose: purlis_session_protocol::session::Whose,
        bytes: &[u8],
    ) -> Result<(), String> {
        let (link, program) = self.program(id)?;
        link.call(Command::Write {
            chat: program,
            bytes: bytes.to_vec(),
            whose: Some(whose),
        })
        .map(|_| ())
    }

    fn prompt_is_empty(&self, id: u32) -> bool {
        let asked = std::time::Instant::now();
        let Ok(Some((link, project, chat))) = self.asks_of_prompts(id) else {
            return false;
        };
        let within = A_PROMPT_IS_SAID_WITHIN.saturating_sub(asked.elapsed());
        matches!(
            link.call_within(Command::PromptOf { project, chat }, within),
            Ok(Answer::Prompt {
                holds: session::PromptHolds::Nothing
            })
        )
    }

    fn input_if_empty(
        &self,
        id: u32,
        bytes: &[u8],
        known_empty: bool,
    ) -> Result<crate::host::IfEmpty, String> {
        use crate::host::IfEmpty;
        let (link, project, chat) = match self.asks_of_prompts(id) {
            Ok(Some(asks)) => asks,
            Ok(None) => return Ok(IfEmpty::CannotAsk),
            // No link came, so nothing was sent over one.
            Err(_) => return Ok(IfEmpty::NotTyped),
        };
        match link.call(Command::TypeIfEmpty {
            project,
            chat,
            bytes: bytes.to_vec(),
            known_empty,
        })? {
            Answer::TypedIfEmpty { typed: true } => Ok(IfEmpty::Typed),
            Answer::TypedIfEmpty { typed: false } => Ok(IfEmpty::NotTyped),
            other => Err(format!("the session host answered a line with {other:?}")),
        }
    }

    fn resize(&self, id: u32, size: Size) -> Result<(), String> {
        let (link, program) = self.program(id)?;
        link.call(Command::Resize {
            chat: program,
            cols: size.columns,
            rows: size.rows,
        })
        .map(|_| ())
    }

    /// All of its history: no host keeps more lines than this.
    fn watch(&self, id: u32, sink: Sink) -> Result<Watching, String> {
        self.watch_within(id, sink, u32::MAX)
    }

    /// A host before 1.71 draws all of its history, and says nothing is older (#4742).
    fn watch_within(&self, id: u32, sink: Sink, history: u32) -> Result<Watching, String> {
        self.watch_paced(id, sink, history, false, None)
    }

    fn watch_whole(
        &self,
        id: u32,
        sink: Sink,
        history: u32,
        whole: Whole,
    ) -> Result<Watching, String> {
        self.watch_paced(id, sink, history, false, Some(whole))
    }

    fn watch_drawn(&self, id: u32, sink: Sink, history: u32) -> Result<Watching, String> {
        self.watch_paced(id, sink, history, true, None)
    }

    fn drawn(&self, id: u32, view: u32, pieces: u32) -> Result<(), String> {
        let watched = lock(&self.running)
            .get(&id)
            .is_some_and(|program| program.views.contains(&view));
        if !watched {
            return Err(format!("session {id} has no view {view}"));
        }
        // Never waits for a link: a report while it is down is of a stream that has ended.
        if let Ok(link) = self.own_link(Duration::ZERO) {
            link.drawn(view, pieces);
        }
        Ok(())
    }

    fn unwatch(&self, id: u32, view: u32) -> Result<(), String> {
        let (link, program) = self.program(id)?;
        let had = lock(&self.running).get_mut(&id).is_some_and(|program| {
            let had = program.views.contains(&view);
            program.views.retain(|one| *one != view);
            had
        });
        if !had {
            return Err(format!("session {id} has no view {view}"));
        }
        detach_terminal(&link, Some(program), view);
        Ok(())
    }

    fn close(&self, id: u32) -> Result<(), String> {
        if let Some(relayed) = self.relayed() {
            relayed.ended(id, None);
        }
        let Some(program) = lock(&self.running).remove(&id) else {
            // **A hibernated chat is closed here alone** (#7630): the host let go of it as it
            // hibernated, so its wake or End has nothing to ask the host to close.
            if lock(&self.hibernated).remove(&id) {
                return Ok(());
            }
            return Err(gone(id));
        };
        lock(&self.hibernated).remove(&id);
        lock(&self.lost).remove(&id);
        // A chat put back under its number starts reconnected (#2496).
        let dimmed = {
            let mut dimmed = lock(&self.reconnecting);
            dimmed
                .chats
                .remove(&id)
                .then(|| dimmed.tell.clone())
                .flatten()
        };
        if let Some(tell) = dimmed {
            tell(vec![id], Reconnection::Reconnected);
        }
        if let Ok(link) = self.own_link(Duration::ZERO) {
            for view in &program.views {
                link.undraw(*view);
            }
            // Answered once the host has let go of it, before its program has ended: its
            // number is free for a chat put back under it. Never waited for long here, on the
            // window's thread (#6227): past [`A_CLOSE_WAITS_AT_MOST`] it is heard off it, and a
            // start under its number before the host lets go is numbered otherwise and refused
            // (ADR 0108, amended 2026-11-12).
            link.call_heard_late(
                Command::Close {
                    program: program.id,
                },
                A_CLOSE_WAITS_AT_MOST,
                move |why| {
                    tracing::warn!("purlis: the session host did not close chat {id}: {why}")
                },
            );
        }
        Ok(())
    }

    /// Every program is stopped, which answers once it is gone, then closed.
    fn end_all(&self) {
        self.to_every_program(|chat| Command::Stop { chat });
        self.to_every_program(|program| Command::Close { program });
        lock(&self.running).clear();
    }

    fn stop_every_program(&self) -> usize {
        self.to_every_program(|chat| Command::Stop { chat })
    }

    fn stopped_by(&mut self, switch: Arc<crate::killswitch::KillSwitch>) {
        self.kill_switch = switch;
    }

    fn process_id(&self, id: u32) -> Option<u32> {
        lock(&self.running).get(&id)?.process
    }

    /// Kept on the program the window runs under `id` now, and only while it does.
    fn known_as(&self, id: u32, chat: &str) {
        if let Some(program) = lock(&self.running).get_mut(&id) {
            program.chat = Some(chat.to_owned());
        }
    }

    /// Asked of a host of 1.80 or later only: one before refuses `note_strays`, and its chats'
    /// strays end only with an end it makes, as before.
    fn note_strays(&self, id: u32) {
        let Ok((link, program)) = self.program(id) else {
            return;
        };
        if link.version() >= session::KNOWS_NOTE_STRAYS {
            link.send(Command::NoteStrays { program });
        }
    }

    /// Asked of a host of 1.85 or later only: one before refuses `hold`, and its chat is asked
    /// about with its program left running.
    fn hold(&self, id: u32, still: bool) {
        let Ok((link, program)) = self.program(id) else {
            return;
        };
        if link.version() >= session::KNOWS_HOLD {
            link.send(Command::Hold { program, still });
        }
    }

    /// Only of a link already open, as a tab is drawn: a host before 1.96 refuses `hibernate`,
    /// and so does a runner, from the `remote-link` link a chat on it is reached by, which lacks
    /// `Power::Reattach` (#7877).
    fn can_hibernate(&self, id: u32) -> bool {
        !self.on_a_runner
            && lock(&self.running).contains_key(&id)
            && self
                .own_link(Duration::ZERO)
                .is_ok_and(|link| link.version() >= session::KNOWS_HIBERNATE)
    }

    /// Asked of a host of 1.96 or later only: one before refuses `hibernate`, and the chat is
    /// not hibernated, with that said.
    fn hibernate(&self, id: u32) -> Result<(), String> {
        let (link, program) = self.program(id)?;
        if link.version() < session::KNOWS_HIBERNATE {
            return Err(format!(
                "purlis did not hibernate chat {id}: its session host is older than this window \
                 and cannot hibernate a chat. Restart purlis to update it."
            ));
        }
        link.call(Command::Hibernate { program })?;
        // The host let go of it: its views ended with its engine. It is kept as hibernated, so
        // its wake or its End closes it here and asks nothing of the host.
        if let Some(program) = lock(&self.running).remove(&id) {
            lock(&self.hibernated).insert(id);
            for view in &program.views {
                link.undraw(*view);
            }
        }
        Ok(())
    }

    fn asleep(&self, id: u32) {
        lock(&self.hibernated).insert(id);
    }

    fn when_one_ends(&self, tell: Ends) {
        *lock(&self.ended) = Some(tell);
    }

    fn when_reconnecting(&self, tell: Reconnecting) {
        lock(&self.reconnecting).tell = Some(tell);
    }

    fn reconnecting(&self) -> Vec<u32> {
        lock(&self.reconnecting).chats.iter().copied().collect()
    }

    fn link_down(&self) -> Option<crate::reconnecting::LinkDown> {
        lock(&self.reconnecting).down.clone()
    }

    /// Asked on the project's own link, which its host relays: a host before 1.92 is asked
    /// nothing, and tries again after its pause as ever.
    fn link_now(&self) {
        let Ok(link) = self.own_link(Duration::ZERO) else {
            return;
        };
        if link.version() >= session::KNOWS_LINK_NOW {
            link.send(Command::LinkNow);
        }
    }

    /// What the link the project is held on holds of its runner's log (#3393): none where the
    /// project's chats run here, or no link to the runner is open.
    fn runner_log(&self) -> Option<crate::runnerlog::RunnerLogNow> {
        if !self.on_a_runner {
            return None;
        }
        self.own_link(Duration::ZERO)
            .ok()
            .map(|link| link.runner_log())
    }

    fn lost_with_its_host(&self, id: u32) -> bool {
        lock(&self.lost).contains_key(&id)
    }

    fn lost_with_its_runner(&self, id: u32) -> bool {
        lock(&self.lost)
            .get(&id)
            .is_some_and(|lost| lost.with_the_runner)
    }

    fn lost_with_its_pool_forgotten(&self, id: u32) -> bool {
        lock(&self.lost)
            .get(&id)
            .is_some_and(|lost| lost.pool_forgotten)
    }

    fn lost_left_behind(&self, id: u32) -> Option<String> {
        lock(&self.lost)
            .get(&id)
            .and_then(|lost| Some(lost.left_behind.as_ref()?.home.clone()))
    }

    fn lost_left_behind_container(&self, id: u32) -> Option<String> {
        lock(&self.lost)
            .get(&id)
            .and_then(|lost| Some(lost.left_behind.as_ref()?.container.clone()))
    }

    fn started_elsewhere(&self, id: u32) {
        lock(&self.lost).remove(&id);
    }

    fn running(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = lock(&self.running).keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Asked of the host as the project's programs are now (`ProgramsOf`), over the link the
    /// chat runs on, a pool's runner's too: a program it lists as ended, or no longer lists,
    /// does not run. One left out by a host that does not list all it holds, as a runner does
    /// not to a link that named no window, is not known to have ended ([`listed_as_running`]).
    fn still_runs(&self, id: u32) -> Option<bool> {
        let program = lock(&self.running).get(&id)?.id.clone();
        let (link, project) = self.link().ok()?;
        match link.call(Command::ProgramsOf { project }).ok()? {
            Answer::Programs(programs) => {
                listed_as_running(&programs, &program, link.lists_all_it_holds)
            }
            _ => None,
        }
    }

    fn readiness(&self, id: u32) -> Result<Readiness, String> {
        let (link, program) = self.program(id)?;
        match link.call(Command::Readiness { program })? {
            Answer::Readiness(readiness) => Ok(Readiness {
                edits_lines: readiness.edits_lines,
                quiet_for: Duration::from_millis(readiness.quiet_for_ms),
            }),
            other => Err(format!(
                "the session host answered readiness with {other:?}"
            )),
        }
    }

    /// The host deals it (#2000). With no host there is no chat to start under it, so a
    /// number past every one the window knows is taken, and the start says why it cannot run.
    fn deal(&self) -> u32 {
        // A hold another start waits on may take as long as its host does, and a deal runs under
        // the lock the window's own commands wait on: this number is dealt here then.
        if matches!(
            self.held.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ) {
            self.hears_what_its_home_dealt();
            return self
                .opened
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .map_or(u32::MAX, |was| was + 1);
        }
        self.dealt_by_the_host().unwrap_or_else(|why| {
            tracing::warn!("purlis: the session host dealt no number ({why})");
            // Never wrapped round to a chat's that runs: past the last number, the last.
            self.opened
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .map_or(u32::MAX, |was| was + 1)
        })
    }

    fn dealt(&self) -> u32 {
        self.opened.load(Ordering::Relaxed)
    }

    /// Kept, and told to the host as it holds the project: a project the host holds already
    /// is told now.
    fn already_dealt(&self, dealt: u32) {
        self.opened.fetch_max(dealt, Ordering::Relaxed);
        let held = lock(&self.held).clone();
        if let (Some(Held { project, on, .. }), Ok(link)) = (held, self.own_link(Duration::ZERO))
            && on == link.id
        {
            link.send(Command::DealtAlready { project, dealt });
        }
    }

    fn reports_to(&self) -> Option<PathBuf> {
        self.relayed().map(|relayed| relayed.socket().to_path_buf())
    }

    fn hear_through(&self, relayed: Arc<Relayed>) {
        *lock(&self.relayed) = Some(relayed);
    }

    fn keeps_asks_of(&self, here: Arc<dyn crate::hostedasks::AsksHere>) {
        self.asks.kept_by(here);
        // From now on what a phone's screens show of the project is given too (#9913).
        self.asks_moved();
    }

    fn asks_moved(&self) {
        let (holding, now) = (self.holding(), self.holding());
        self.asks.moved(
            move |asks| AsksHost::reached(&holding, asks),
            move |asks| AsksHost::there_now(&now, asks),
        );
    }

    fn answer_an_ask(&self, session: u32, ask: &str, option: &str) -> Option<Result<(), String>> {
        let holding = self.holding();
        self.asks.answer(
            || AsksHost::there_now(&holding, &self.asks),
            session,
            ask,
            option,
        )
    }

    /// Told to each link the project is held on in a runner's own checkout from its next hold
    /// ([`held_on`]): a pool's runner is told this as it is made, before its first chat.
    fn when_runner_lines_heard(&self, tell: crate::host::RunnerLinesHeard) {
        *lock(&self.skill_runs) = Some(Arc::clone(&tell));
        // And to the link it is held on now, where it is held already: no hold comes for it.
        if !self.kept_on_the_runner {
            return;
        }
        let held = lock(&self.held).clone();
        if let Some(Held { project, on, .. }) = held
            && let Ok(link) = self.connection.of_project(&self.root, Duration::ZERO)
            && link.id == on
        {
            link.hear_runner_lines(&project, tell);
        }
    }

    fn hold_here(&self) {
        if let Err(why) = self.link() {
            tracing::warn!("purlis: the session host does not hold the project yet: {why}");
        }
    }

    /// Fetched over this project's own link to the runner, into each clone of `workspace`
    /// (#2046). Nothing where the runner shares this machine's disk, or the project is not
    /// held on a pool's runner.
    /// Whether the runner these chats stayed on is kept no more: its link ends with it.
    fn runner_is_gone(&self) -> bool {
        let link = lock(&self.stays_on).clone();
        let runner = match &link {
            Some(link) => link.reached_runner().unwrap_or_default().to_owned(),
            // Taken back after a restart (#4271): its links end as it goes
            // ([`Connection::links_to_gone_runners_end`]).
            None => match self.connection.draining_runner() {
                Some(runner) => runner.to_owned(),
                None => return false,
            },
        };
        let config = self.connection.runners_config();
        // A version of a native SSH host (#10269): let go of once its last chat ended, and nothing
        // of its chats went with it, so none is told so.
        if let (Some(config), Some(pool)) = (config.as_deref(), self.connection.pool())
            && let Some(stands) = purlis_core::runners::host_runner_stands(config, pool, &runner)
        {
            let gone = stands == purlis_core::runners::Stands::LetGoOf;
            if let (true, Some(link)) = (gone, link) {
                self.connection.lets_go_of_left(&self.root, link.id());
                link.end();
            }
            return gone;
        }
        // Gone for good, or left behind on another engine (#8473): either way purlis links to it
        // no more, so this host is let go of; only what its chats are told differs.
        let now = config
            .as_deref()
            .filter(|_| !runner.is_empty())
            .and_then(Roster::read)
            .map_or(Whereabouts::Kept, |roster| roster.of(&runner));
        let gone = now != Whereabouts::Kept;
        // **Whoever asked lets go of this host now** (a branch fetch, #4528), before the window
        // ends the links to gone runners: what was lost on that runner is told here, or never.
        if gone {
            tell_lost_on_a_gone_runner(
                &self.lost,
                &self.ended,
                &|on| {
                    if on.map(RunnerName::as_str) == Some(runner.as_str()) {
                        now.clone()
                    } else {
                        Whereabouts::Kept
                    }
                },
                config
                    .as_deref()
                    .map(|config| (config, self.root.as_path())),
            );
        }
        if let (true, Some(link)) = (gone, link) {
            self.connection.lets_go_of_left(&self.root, link.id());
            link.end_off_its_runner(now);
        }
        gone
    }

    /// Asked as a chat starts: these chats stay where they run, and the project's link goes on to
    /// the pool's runner now.
    fn stays_on_a_draining_runner(&self) -> bool {
        if lock(&self.stays_on).is_some() {
            return true;
        }
        match self.connection.leaves_a_draining_runner(&self.root) {
            Some(link) => {
                *lock(&self.stays_on) = Some(link);
                true
            }
            None => false,
        }
    }

    fn stayed_on(&self) -> Option<String> {
        let link = lock(&self.stays_on).clone()?;
        Some(format!(
            "{}/{}",
            self.connection.pool()?,
            link.reached_runner()?
        ))
    }

    /// Only the project's own link, never one it stays on: those hold its chats.
    fn let_go_of_its_link(&self) {
        if lock(&self.stays_on).is_none() {
            self.connection.lets_go_of(&self.root);
        }
    }

    /// While a runner of the pool drains, neither's fetch removes what only the other has
    /// (#4248).
    fn fetch_back(&self, workspace: &str, pool: &str) -> Vec<String> {
        self.fetches_back(workspace, pool, false)
    }

    fn fetch_back_left(&self, workspace: &str, pool: &str) -> Vec<String> {
        self.fetches_back(workspace, pool, true)
    }

    fn let_fetched_folders_go(&self, workspace: &str, pool: &str) {
        if !self.kept_on_the_runner {
            return;
        }
        if let Ok((link, project)) = self.link() {
            let there = crate::runnercode::fetchedfolders::There {
                link: &link,
                project: &project,
                root: &self.root,
                pool,
                sent: &self.sent,
            };
            crate::runnercode::fetchedfolders::let_go(&there, workspace, &self.folders_asked);
        }
    }

    fn chat_ended_on(&self, _pool: &str) {
        self.folders_asked.forget();
    }

    /// Over this project's own link to the chat's fresh runner.
    fn fetch_back_whole(&self, workspace: &str, runner: &str) -> Vec<String> {
        match self.link() {
            Ok((link, project)) => {
                crate::runnercode::fetch_whole(&link, &project, &self.root, workspace, runner)
            }
            Err(why) => vec![why],
        }
    }

    /// Over the same link, and under no lock (#5393).
    fn not_home_of_runner(&self, runner: &str) -> Vec<String> {
        match self.link() {
            Ok((link, project)) => crate::runnercode::proof_of(&link, &project, &self.root, runner),
            Err(why) => vec![why],
        }
    }

    /// Asked over this project's own link, with no wait for them to end.
    fn programs_have_ended(&self) -> Result<(), String> {
        if !self.kept_on_the_runner {
            return Ok(());
        }
        let (link, project) = self.link()?;
        crate::runnercode::programs_ended(&link, &project, Duration::ZERO)
    }

    /// Only of a link already open: this opens none.
    fn reaches_runner(&self, runner: &str) -> bool {
        self.own_link(Duration::ZERO)
            .is_ok_and(|link| link.reached_runner() == Some(runner))
    }

    /// Its links end, and the window keeps no connection under its name: no fresh runner's name
    /// is ever used again.
    fn let_go_of_runner(&self) {
        self.connection.fresh_runner_went();
    }

    /// Only of a link already open, and only for a chat this host runs: this opens none.
    fn runner_reached_by(&self, id: u32) -> Option<String> {
        if !self.kept_on_the_runner || !lock(&self.running).contains_key(&id) {
            return None;
        }
        self.own_link(Duration::ZERO).ok()?.reached.clone()
    }

    /// Only of a link already open, to a runner of a kind the window reads files on, of a
    /// version that reads them there ([`session::KNOWS_KEPT_FILES`], 1.97, on every kind;
    /// #6387, #6949, #7064): a hover never opens one to the runner.
    fn runner_files_of(&self, id: u32) -> Option<crate::runnerfiles::ReadsOnRunner> {
        if !self.kept_on_the_runner {
            return None;
        }
        let link = self.own_link(Duration::ZERO).ok()?;
        if !self.reads_its_runners_files_over(link.version()) {
            return None;
        }
        let program = lock(&self.running).get(&id)?.id.clone();
        let runner = self.runner_named(&link)?;
        Some(crate::runnerfiles::ReadsOnRunner::new(
            runner,
            Box::new(crate::runnerfiles::OnLink { link, program }),
        ))
    }

    /// Only of a link already open: a tab drawn never opens one to the runner.
    fn clones_come_back(&self, _id: u32) -> bool {
        self.kept_on_the_runner
            && self
                .own_link(Duration::ZERO)
                .is_ok_and(|link| link.names_its_clones())
    }

    /// The project held on the pool's runner, and each clone of `workspace` sent ahead
    /// (#2048). Only where the runner keeps the project and moves chats.
    fn move_ahead(&self, _pool: &str, workspace: &str) -> Result<(), String> {
        let (link, project) = self.link_moving_in()?;
        crate::runnercode::send_ahead(&link, &project, &self.root, workspace, &self.sent)
    }

    fn move_in(&self, _pool: &str, chats: &[crate::host::Moving]) -> Result<(), String> {
        let Some(workspace) = chats.first().map(|chat| chat.workspace.as_str()) else {
            return Ok(());
        };
        let (link, project) = self.link_moving_in()?;
        // Each conversation is found first: where one is not, nothing has moved.
        let mut found = Vec::new();
        for chat in chats {
            let here = of_a_chat(&self.root, chat)
                .find()
                .map_err(|why| conversation_not_moved(&NotSent::from(why.to_string())))?;
            found.push((chat, here));
        }
        crate::runnercode::move_workspace_to(&link, &project, &self.root, workspace, &self.sent)?;
        for (chat, here) in found {
            crate::runnercode::send_conversation(
                &link,
                &project,
                &carried(chat, &here.shape),
                &here.path,
            )
            .map_err(|why| conversation_not_moved(&why))?;
        }
        Ok(())
    }

    fn move_out(
        &self,
        pool: &str,
        chats: &[crate::host::Moving],
    ) -> Result<crate::host::CameBack, String> {
        let Some(workspace) = chats.first().map(|chat| chat.workspace.as_str()) else {
            return Ok(crate::host::CameBack::default());
        };
        let (link, project) = self.moving_link()?;
        let scratch = tempfile::Builder::new()
            .prefix("purlis-conversation-")
            .tempdir()
            .map_err(|why| {
                format!("there is no room on this machine for its conversation: {why}")
            })?;
        // Every conversation first: where one does not come, nothing of this machine's clones
        // has changed, and the chats stay on the runner as they were.
        let mut came = Vec::new();
        for (at, chat) in chats.iter().enumerate() {
            let file = scratch.path().join(format!("conversation-{at}"));
            let shape = link
                .fetch_conversation(&project, &carried(chat, ""), &file)
                .map_err(|why| format!("its conversation did not come back: {why}"))?;
            came.push((chat, shape, file));
        }
        let came_back =
            crate::runnercode::move_workspace_back(&link, &project, &self.root, workspace, pool)?;
        for (chat, shape, file) in came {
            of_a_chat(&self.root, chat)
                .keep(&shape, &file)
                .map_err(|why| format!("its conversation could not be kept here: {why}"))?;
        }
        Ok(came_back)
    }

    fn conversation_there(
        &self,
        chat: &crate::host::Moving,
        into: &Path,
    ) -> Result<Option<String>, String> {
        let (link, project) = self.moving_link()?;
        match link.fetch_conversation(&project, &carried(chat, ""), into) {
            Ok(file) => Ok(Some(file)),
            Err(why) if why.contains(purlis_core::conversationmove::NOTHING_TO_CARRY) => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// The workspace's code goes first, as a start's does: the runner keeps the conversation for
    /// a folder it has.
    fn keeps_conversation(
        &self,
        chat: &crate::host::Moving,
        file: &str,
        from: &Path,
    ) -> Result<(), String> {
        let (link, project) = self.link_moving_in()?;
        self.sends_the_workspace(&link, &project, false, Some(&chat.workspace))?;
        crate::runnercode::send_conversation(&link, &project, &carried(chat, file), from)
            .map_err(|why| conversation_not_moved(&why))
    }

    fn uncommitted_there(
        &self,
        chat: &crate::runnerresume::Resuming,
    ) -> Result<crate::runnerresume::Uncommitted, String> {
        use crate::runnerresume::Uncommitted;
        let (link, project) = self.moving_link()?;
        Ok(match link.repos_held_within(link.proof_within()) {
            Ok(Some((repos, unread))) => crate::runnerresume::uncommitted(
                &self.root,
                &crate::runnercode::held_of(repos),
                &unread,
                &project,
                chat,
            ),
            Ok(None) => Uncommitted::NotSaid("it is too old to list what it holds".to_owned()),
            Err(why) => return Err(why),
        })
    }

    /// Saved in the session host, where this project's chats run: the window starts no worker
    /// of its own (#2002).
    fn keep_saving(
        &self,
        root: &Path,
        told: crate::autosave::Told,
    ) -> Box<dyn crate::autosave::Saver> {
        Box::new(SavedInTheHost::start(
            Holding {
                root: root.to_path_buf(),
                ..self.holding()
            },
            told,
        ))
    }

    /// Started in the session host from the same plan, and held there for as long as the chat
    /// runs: what its proxy does is told to `hearing` as the host pushes it (#1999).
    fn confine(
        &self,
        plan: &purlis_core::sandbox::plan::Plan,
        hearing: purlis_core::sandbox::plan::Hearing,
    ) -> Result<purlis_core::sandbox::Confinement, String> {
        use crate::hostedconfinement::{Hears, HeldInTheHost, placed, wire};
        let (link, project) = self.link_with_the_code()?;
        let id = purlis_core::reopen::mint();
        let asks = hearing.asks.is_some();
        let lifted = Hears::lifted(&hearing);
        // Heard before it is asked for, so nothing its proxy does is missed.
        link.hear(&id, Hears::of(hearing));
        let answered = link.call_heard_in_a_start(Command::Confine(Box::new(session::Confine {
            confinement: id.clone(),
            project,
            plan: wire(plan),
            asks,
            lifted,
        })));
        let confined = match answered {
            Ok(Answer::Confined(confined)) => confined,
            other => {
                link.unhear(&id);
                return Err(match other {
                    Ok(other) => format!("the session host answered a confinement with {other:?}"),
                    Err(why) => why,
                });
            }
        };
        // Held from here: dropping it, on any path, lets the host end it.
        let held = HeldInTheHost::new(id, Arc::clone(&link), asks);
        self.held(placed(&confined), held)
            .map_err(|why| why.to_string())
    }

    fn composes_its_harness_chats(&self) -> bool {
        self.on_a_runner
    }

    fn state_not_reattached(&self) -> Option<String> {
        lock(&self.untaken).clone()
    }

    /// [`Self::left_running`], `None` where the host never said.
    fn left_known(&self, number: u32) -> Option<bool> {
        // Asked first, so a host whose runner is on its way back is marked as not read.
        self.left_running(number);
        // It answers once, in the hold: a link that holds nothing, or a host that never said, says
        // nothing of what it runs.
        let said = self.link().is_ok()
            && lock(&self.browsers_left).is_some()
            && !self.left_unread.load(Ordering::SeqCst);
        said.then(|| lock(&self.left).contains_key(&number))
    }

    /// Held in the host from before this window, which holds the project now to say.
    fn left_running(&self, number: u32) -> bool {
        match self.link() {
            Ok(_) => lock(&self.left).contains_key(&number),
            Err(why) => {
                // Not known yet, rather than not running: nothing is closed for it (#4415).
                if why == THE_RUNNER_COMES_BACK {
                    self.left_unread.store(true, Ordering::SeqCst);
                }
                false
            }
        }
    }

    fn reattach(&self, number: u32, announce: &dyn Fn(u32)) -> Result<u32, String> {
        let (link, _) = self.link()?;
        let program = lock(&self.left)
            .remove(&number)
            .ok_or_else(|| format!("chat {number} is not in the session host to be reattached"))?;
        self.opened.fetch_max(number, Ordering::Relaxed);
        lock(&self.lost).remove(&number);
        // Before anything is told of it, as for a start.
        announce(number);
        let pid = program.exit.is_none().then_some(program.process).flatten();
        self.runs(&link, number, &program.program, pid);
        // It ended while no window was there: told so now, as the host told it then.
        if let Some(exit) = program.exit {
            link.ended_before(&program.program, exit);
        }
        Ok(number)
    }

    /// Its proxy heard by this window from now on, and held by it: closing the chat lets the
    /// host end it, as for one this window started.
    fn confined_again(
        &self,
        number: u32,
        hearing: purlis_core::sandbox::plan::Hearing,
    ) -> Option<Result<purlis_core::sandbox::Confinement, String>> {
        use crate::hostedconfinement::{Hears, HeldInTheHost, placed};
        let (link, _) = self.link().ok()?;
        let confined = lock(&self.left).get(&number)?.confined.clone()?;
        let id = confined.confinement.clone();
        let asks = hearing.asks.is_some();
        link.hear(&id, Hears::of(hearing));
        let held = HeldInTheHost::new(id, Arc::clone(&link), asks);
        Some(
            self.held(placed(&confined), held)
                .map_err(|why| why.to_string()),
        )
    }

    /// The plan the window that confined it sent: one the host's record cannot be read back
    /// into is none, which the window takes as a sandbox that changed.
    fn ran_with(&self, number: u32) -> Option<purlis_core::sandbox::plan::Plan> {
        self.link().ok()?;
        let plan = lock(&self.left).get(&number)?.plan.clone()?;
        crate::hostedconfinement::plan_of(&plan)
            .inspect_err(|why| {
                tracing::warn!("purlis: the plan chat {number} ran in could not be read: {why}");
            })
            .ok()
    }

    /// What the window that started it said its sandbox held of the pools: none from a host
    /// before 1.89, or for a chat started with no sandbox.
    fn start_policy_left(&self, number: u32) -> Option<String> {
        self.link().ok()?;
        lock(&self.left).get(&number)?.start_policy.clone()
    }

    fn pools_held_left(&self, number: u32) -> Option<Vec<PathBuf>> {
        self.link().ok()?;
        let held = lock(&self.left).get(&number)?.pools_held.clone()?;
        Some(held.into_iter().map(PathBuf::from).collect())
    }

    fn prompt_key_left(&self, number: u32) -> Option<purlis_core::skillspan::PromptSalt> {
        self.link().ok()?;
        lock(&self.left)
            .get(&number)?
            .prompt_key
            .as_ref()
            .and_then(purlis_core::skillspan::PromptSalt::answered)
    }

    fn armed_skills_left(&self, number: u32) -> Option<Vec<session::ArmedSkill>> {
        self.link().ok()?;
        lock(&self.left)
            .get(&number)?
            .armed_skills
            .clone()
            .map(session::ArmedSkill::bounded)
    }

    fn skills_not_there_left(&self, number: u32) -> Option<crate::host::RunnersLack> {
        let (link, _) = self.link().ok()?;
        let skills_not_there = lock(&self.left)
            .get(&number)?
            .skills_not_there
            .clone()?
            .bounded()?;
        Some(crate::host::RunnersLack {
            skills_not_there,
            runner: self.runner_named(&link),
        })
    }

    fn prompt_key_started(
        &self,
        number: u32,
        minted: Option<purlis_core::skillspan::PromptSalt>,
    ) -> Option<purlis_core::skillspan::PromptSalt> {
        lock(&self.keys_started).remove(&number).unwrap_or(minted)
    }

    /// How the host says it applied the sandbox to chat `number`'s run: none from a host before
    /// 1.28 (#2636).
    fn ran_in(&self, number: u32) -> Option<purlis_session_protocol::session::RunSandbox> {
        self.link().ok()?;
        lock(&self.left).get(&number)?.sandbox.clone()
    }

    fn browsers_left(&self) -> Vec<crate::host::LeftBrowser> {
        if self.link().is_err() {
            return Vec::new();
        }
        let pool = self.connection.pool().map(str::to_owned);
        let BrowsersListed { on, browsers } = lock(&self.browsers_left)
            .replace(BrowsersListed::default())
            .unwrap_or_default();
        browsers
            .into_iter()
            .map(|browser| crate::host::LeftBrowser {
                pool: pool.clone(),
                runner: None,
                listed_on: on.clone(),
                browser,
            })
            .collect()
    }

    /// On the project's own link open now, which the host tells a program's end over (#8680),
    /// never held or dialled again for it (#8733): a hold may reach a runner the routing meant to
    /// leave. With none open, on the next one opened for the project (#8805), and again on the
    /// next where its host lets the link go, since a link down for a moment is no end
    /// (D-8733-3, [`FollowedEnd`]). Until it has followed over a link, it waits after the runner
    /// `listed_on` names, and is told as that runner goes (#8875).
    fn when_a_program_ends(
        &self,
        program: &str,
        listed_on: Option<&RunnerName>,
        tell: Box<dyn FnOnce() + Send>,
    ) {
        let project = purlis_core::scaffold::planefile::id_to_hold_by(&self.root)
            .inspect_err(|why| {
                tracing::warn!(
                    "purlis: the host will not be asked whether program {program} ended, so \
                     only its link's word of it is heard: {why}"
                );
            })
            .ok();
        FollowedEnd {
            connection: Arc::downgrade(&self.connection),
            root: self.root.clone(),
            stays_on: Arc::downgrade(&self.stays_on),
            project,
            program: program.to_owned(),
            // A follower that has followed over no link yet waits after the runner the host
            // that listed the program reached: its going is the program's end (#8875).
            runner: listed_on.cloned(),
            tell: TellOnce::new(tell),
        }
        .over_the_link_open_now();
    }

    fn runs_left(&self) -> Vec<(u32, String)> {
        if self.link().is_err() {
            return Vec::new();
        }
        lock(&self.left)
            .values()
            .filter_map(|left| Some((left.number, left.run.clone()?)))
            .collect()
    }

    fn close_what_was_not_reattached(&self) {
        if self.link().is_err() || self.left_unread.load(Ordering::SeqCst) {
            return;
        }
        // What the project's home on this machine started is never the window's to end (#10618). Read
        // after the host said what it holds: each is kept there before its program runs.
        let may_end = if self.on_a_runner {
            None
        } else {
            match purlis_core::homechats::may_end(&self.root) {
                Ok(may_end) => Some(may_end),
                Err(why) => {
                    tracing::warn!("purlis: {why}, so no chat left in the session host is ended");
                    return;
                }
            }
        };
        let left: Vec<HeldProgram> = lock(&self.left)
            .extract_if(|_, left| may_end.as_ref().is_none_or(|may| may(&left.program)))
            .map(|(_, left)| left)
            .collect();
        self.closes_left(left);
    }

    fn close_left(&self, numbers: &[u32]) {
        if self.link().is_err() {
            return;
        }
        let left: Vec<HeldProgram> = {
            let mut left = lock(&self.left);
            numbers
                .iter()
                .filter_map(|number| left.remove(number))
                .collect()
        };
        self.closes_left(left);
    }

    /// By the program the host said it left (#6504): never drawn into a pane, so nothing paces
    /// it, and no running chat lists it.
    fn watch_left(&self, number: u32, sink: Sink, whole: Whole) -> Result<Watching, String> {
        let (link, _) = self.link()?;
        let program = lock(&self.left)
            .get(&number)
            .map(|left| left.program.clone())
            .ok_or_else(|| format!("chat {number} was not left in the session host"))?;
        // All of its history, as [`SessionHost::watch`] asks.
        attach_terminal(&link, program, u32::MAX, sink, false, Some(whole), |_| {})
    }

    fn unwatch_left(&self, number: u32, view: u32) {
        let Ok((link, _)) = self.link() else {
            return;
        };
        // Read out of the hold first, never held across a send. A chat the sweep closed
        // meanwhile took its views with it, and the host is told nothing.
        let program = lock(&self.left)
            .get(&number)
            .map(|left| left.program.clone());
        detach_terminal(&link, program, view);
    }
}

impl HostedSessions {
    /// [`SessionHost::fetch_back`], `left` where the workspace no longer runs on the pool.
    fn fetches_back(&self, workspace: &str, pool: &str, left: bool) -> Vec<String> {
        if !self.kept_on_the_runner {
            return Vec::new();
        }
        match self.link() {
            Ok((link, project)) => {
                let beside = self.connection.links_of(&self.root).len() > 1
                    || lock(&self.stays_on).is_some()
                    || self.connection.pool_drains();
                let tips_in = self.connection.runners_config();
                crate::runnercode::fetch_workspace(
                    &link,
                    &project,
                    &self.root,
                    workspace,
                    pool,
                    beside,
                    left,
                    tips_in.as_deref(),
                )
            }
            Err(why) => vec![why],
        }
    }

    /// Each of `left`, which nothing reattached, ends.
    fn closes_left(&self, left: Vec<HeldProgram>) {
        let Ok(link) = self.own_link(Duration::ZERO) else {
            return;
        };
        for left in left {
            tracing::info!(
                "purlis: chat {} was left running in the session host and nothing reattached \
                 it, so it is closed",
                left.number
            );
            link.send(Command::Close {
                program: left.program,
            });
        }
    }

    /// Chat `id` runs as `program` in the host, `pid` its process while it runs: what hears its
    /// lines reads them from it, and its end is told as the host says it (#1998), whether it
    /// was started here or reattached (#2006).
    fn runs(&self, link: &HostLink, id: u32, program: &str, pid: Option<u32>) {
        // Its program, which the host reads every line for the chat from: what a caller that
        // waited compares (qw381).
        let relayed = self.relayed();
        if let (Some(relayed), Some(pid)) = (&relayed, pid) {
            relayed.started(id, pid);
        }
        // Listed first, so its end, told at once for one that ended before, finds it.
        lock(&self.running).insert(
            id,
            Program {
                id: program.to_owned(),
                process: pid,
                views: Vec::new(),
                chat: None,
            },
        );
        // No hook reports a program dying: the host says so, as the operating system told it.
        let tell = lock(&self.ended).clone();
        let running = Arc::clone(&self.running);
        let lost = Arc::clone(&self.lost);
        let its_end = link.its_end();
        let on = RunnerName::reached_by(link);
        let ended = program.to_owned();
        link.when_it_ends(
            program,
            Box::new(move |ending| {
                // Only the program that ended: a chat closed and put back under its number is
                // another program, which runs on.
                // Nor is it named any more: a host started again may deal its number to a
                // program of another chat, which it must not answer by this one's id (#8926).
                match lock(&running).get_mut(&id) {
                    Some(chat) if chat.id == ended => {
                        chat.process = None;
                        chat.chat = None;
                    }
                    _ => return,
                }
                if let Some(relayed) = &relayed {
                    relayed.ended(id, pid);
                }
                let exit = match ending {
                    Ending::Exited(Exit::Code(code)) => purlis_core::session::Exit::Code(code),
                    Ending::Exited(Exit::Signal(signal)) => {
                        purlis_core::session::Exit::Signal(a_hosts_signal(signal))
                    }
                    // Its terminal closed with its host, which hangs its program up.
                    Ending::WithTheHost => {
                        lock(&lost).insert(id, its_end.lost_on(on.clone()));
                        purlis_core::session::Exit::Signal(ENDED_WITH_THE_HOST.to_owned())
                    }
                };
                if let Some(tell) = &tell {
                    tell(id, exit);
                }
            }),
        );
    }
}

/// **A program's end, followed over the project's links** ([`SessionHost::when_a_program_ends`],
/// #8680, #8733, #8805): over the link open now, or else the next one opened, never dialled or
/// held for it.
struct FollowedEnd {
    connection: std::sync::Weak<Connection>,
    root: PathBuf,
    /// The link the host stays on, on a draining runner: held weakly, as this waits on that link.
    stays_on: std::sync::Weak<Mutex<Option<Arc<HostLink>>>>,
    /// The project's id, which the host is asked whether it lists the program as ended by.
    project: Option<String>,
    program: String,
    /// The runner the link it was last followed over reached, or else the one its listing
    /// reached, where one did: once no link is open, its going is the program's end.
    runner: Option<RunnerName>,
    /// Its follower, told once, by the link's word or by the host's list, whichever comes first.
    tell: Arc<TellOnce>,
}

/// **Who is told a followed program ended, told once** ([`FollowedEnd`], #8805): by the link's
/// word, the host's list or the pool's removal, whichever comes first.
struct TellOnce(Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl TellOnce {
    fn new(tell: Box<dyn FnOnce() + Send>) -> Arc<Self> {
        Arc::new(TellOnce(Mutex::new(Some(tell))))
    }

    /// Whether it was told.
    fn told(&self) -> bool {
        lock(&self.0).is_none()
    }

    /// Told, unless it was already.
    fn tell(&self) {
        let tell = lock(&self.0).take();
        if let Some(tell) = tell {
            tell();
        }
    }
}

impl FollowedEnd {
    /// Over the link the host stays on, on a draining runner, else the project's own link open
    /// now, else the next opened. A link stayed on that ended is the end there: no other link of
    /// the host reaches that runner, and the project's next link reaches the pool's runner now.
    fn over_the_link_open_now(self) {
        let stays = self.stays_on.upgrade().and_then(|on| lock(&on).clone());
        if let Some(link) = stays {
            if link.has_ended() {
                return self.tell.tell();
            }
            return self.over(&link);
        }
        // No link of a connection that has gone is opened again (#8851).
        let Some(connection) = self.connection.upgrade() else {
            return self.tell.tell();
        };
        let (root, runner) = (self.root.clone(), self.runner.clone());
        connection.once_linked(
            &root,
            runner,
            Box::new(move |link| match link {
                Some(link) => self.over(&link),
                None => self.tell.tell(),
            }),
        );
    }

    /// Over `link`: its follower is told as the program ends, or as the link ends for good
    /// ([`LinkEnd::for_good`]), or as the host lists it ended. Where its host only let the
    /// link go, it is followed over the next.
    fn over(mut self, link: &HostLink) {
        self.runner = RunnerName::reached_by(link);
        let its_end = link.its_end();
        let (program, project, tell) = (
            self.program.clone(),
            self.project.clone(),
            Arc::clone(&self.tell),
        );
        link.when_it_ends_or_has(
            &program,
            Box::new(move |ending| match ending {
                Ending::WithTheHost if !its_end.for_good() => self.over_the_link_open_now(),
                _ => self.tell.tell(),
            }),
        );
        if let Some(project) = project {
            link.told_if_it_ended(project, program, tell);
        }
    }
}

fn gone(id: u32) -> String {
    format!("session {id} is not running")
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A link to the window's host, opened by `opening` on `runtime` and waited for at most
/// `within`, from any thread but the runtime's own: what a [`Dial`] answers.
pub(crate) fn open_within(
    runtime: &tokio::runtime::Handle,
    within: Duration,
    opening: impl std::future::Future<Output = Result<HostLink, String>> + Send + 'static,
) -> Result<HostLink, String> {
    let (opened, link) = std::sync::mpsc::channel();
    runtime.spawn(async move {
        // A link that opens once nobody waits for it any more is dropped here.
        let _ = opened.send(opening.await);
    });
    link.recv_timeout(within)
        .map_err(|_| "it did not open another link in time".to_owned())?
}

/// `folder`, committing as the email chosen for chat commits on its `origin`'s forge (#5788)
/// where one was, as a commit on this machine is made. A test reads no setting of this machine.
fn with_the_forges_email(folder: session::BranchFolder) -> session::BranchFolder {
    #[cfg(not(test))]
    if let (Some(origin), Some(config)) = (&folder.origin, purlis_core::machine::config_root()) {
        let host = purlis_core::forge::server_of(origin);
        if let Some((_, email)) = purlis_core::signingsetup::commit_emails_by_host(&config)
            .into_iter()
            .find(|(on, _)| on.eq_ignore_ascii_case(&host))
        {
            return session::BranchFolder {
                email: Some(email),
                ..folder
            };
        }
    }
    folder
}

#[cfg(test)]
pub(crate) mod tests;
