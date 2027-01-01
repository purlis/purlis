// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What hears each held project's hooks in a session host** (#2000, #2447): the host's
//! [`purlis_host::Hear`], one for both binaries' hosts, the window's and `purlis serve`.
//!
//! **The project's hook channel, as the window bound it before.** At the same place
//! ([`socket_for`]), with the same listener and every one of its checks: the token, the process
//! that sent it, each framed ask again, the spool's keys beside it. Only who listens changes,
//! and the host is each chat's ancestor, so a hook admits it. Each line it admits is handed on to
//! the links that hold the project ([`crate::hookwire::relay`]): the window's own, or on a runner
//! the link its desktop relays the window's over.
//!
//! **And recorded here** (#2003): what the window's hearing would have written of a line comes
//! back with its reply and is written in the event log the host keeps ([`EventLog`]), on the
//! thread that heard the line; what a hook spooled is drained into the same log as the project is
//! held, soon after a chat is heard from, and as a chat is closed. So a line and its spooled copy
//! are told apart in one process, and recorded once (#952).
//!
//! **And the permission asks no window took** (#10619, `holds`): held, masked and answered here.
//!
//! **It keeps the project's kept board** (#2194, [`KeptBoard`]), which outlives the window.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::session;

use crate::eventlog::{Entry, Recorder};
use crate::files::Reader;
use crate::hookwire::PromptHeardLate;
use crate::hookwire::relay::{Keeping, Relaying};
use crate::state::kept::ByTheRecord;

mod decides;
mod handed;
mod holds;
mod prompts;
mod record;
pub use record::{how_its_run_ended, its_run_ends, its_run_hibernates};
mod turns;
pub use turns::HostedTurns;

/// One line in the host's log: the window keeps what its own host says, and `purlis serve` says
/// it on its standard error.
pub(crate) fn host_says(line: &str) {
    let _ = writeln!(std::io::stderr(), "purlisd: {line}");
}

/// Where a host listens for a project's hooks, and where containment of that path begins.
///
/// The two travel together because [`crate::hookwire::Listener::bind`] needs both: a link
/// anywhere between them is refused, and the root is named rather than worked out — a walk from
/// the root of the filesystem would refuse every path on macOS, where `/tmp` and `/var` are
/// themselves links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Where {
    /// A directory the caller already trusts. Nothing above it is checked.
    pub within: PathBuf,
    pub socket: PathBuf,
}

/// Where a project's chats' hooks report.
///
/// Beside the record M1.7 already writes (`.charter/app/`) when there is a plane, so everything
/// purlis keeps for a plane is in one place and an operator looking for it finds it.
/// `Listener::bind` makes that directory 0700.
///
/// **There is always somewhere.** The channel belongs to purlis, not to the plane: a chat
/// started outside a plane is still a chat, and it would be a strange rule that a harness can
/// report what it is doing only when there happens to be a `charter.toml` above it.
///
/// The fallback is keyed by the plane (or by nothing) so two hosts do not land on one socket,
/// and by the user so two accounts on one machine do not either. A path is handed to each
/// chat in its environment, so nothing ever has to guess it.
pub fn socket_for(plane: Option<&Path>) -> Where {
    if let Some(plane) = plane {
        let beside_the_record = crate::names::state(plane).join("app").join("hooks.sock");
        // macOS allows 104 bytes for a unix socket path including the terminator
        // (`sys/un.h`), Linux 108; the smaller is the one to hold to, since a plane is
        // portable. A plane nested deeper than that is not a failure, just not somewhere the
        // socket can live.
        if beside_the_record.as_os_str().len() <= LONGEST_SOCKET_PATH {
            // The plane is the root: it is the operator's own tree, and `.charter/app` below
            // it is charter's own directory (charter-app#28 rules the same for the record
            // that already lives there).
            return Where {
                within: plane.to_path_buf(),
                socket: beside_the_record,
            };
        }
    }
    let within = private_dir();
    let socket = within
        .join(format!(
            "charter-{}-{:016x}",
            whoami(),
            crate::renamelocal::busy::fallback_key(plane)
        ))
        .join("hooks.sock");
    Where { within, socket }
}

/// Where a socket goes when it cannot go beside the plane.
///
/// `$XDG_RUNTIME_DIR` first: on Linux it is the standard per-user 0700 directory for exactly
/// this, and the temp directory there is `/tmp`, which everyone can write to. macOS has no
/// such variable and its `TMPDIR` is already a per-user 0700 directory.
///
/// Either way `Listener::bind` creates the socket's own directory with the mode set as it is
/// made and refuses one it does not own, so this chooses a good neighbourhood rather than
/// being the thing that keeps anyone out.
fn private_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// The longest a unix socket path may be, on the stricter of the two platforms charter builds
/// for. One byte is left for the terminator.
const LONGEST_SOCKET_PATH: usize = 103;

/// Something short and stable that differs between users on one machine.
///
/// `TMPDIR` is already per-user on macOS and is not on Linux, so this is what keeps two
/// accounts apart there. It is not a secret and is not relied on to be one — the directory's
/// 0700 is what keeps others out.
fn whoami() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|user| {
            user.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .unwrap_or_else(|| "charter".to_owned())
}

/// **The event log a session host keeps** (#2003), opened the first time it is needed, which is
/// as the host first holds a project: only a window whose chats run in the host holds one, so a
/// host whose window keeps the log itself never opens it, and the device has one writer either
/// way. One that cannot be opened is said once in the host's log, and every write is refused in
/// words from then on. A clone is the same log.
#[derive(Clone)]
pub struct EventLog(Arc<Opening>);

type Open = dyn Fn() -> std::io::Result<Recorder> + Send + Sync;

struct Opening {
    open: Box<Open>,
    opened: std::sync::OnceLock<Option<Arc<Mutex<Recorder>>>>,
}

/// What a write is refused with in a host whose event log could not be opened.
const NO_EVENT_LOG: &str = "the session host has no event log on this machine, so nothing was \
     recorded";

impl EventLog {
    /// The event log of this machine ([`Recorder::open`]).
    pub fn on_this_machine() -> EventLog {
        EventLog::opening(Recorder::open)
    }

    /// The event log `open` opens, the first time it is needed.
    pub fn opening(open: impl Fn() -> std::io::Result<Recorder> + Send + Sync + 'static) -> Self {
        EventLog(Arc::new(Opening {
            open: Box::new(open),
            opened: std::sync::OnceLock::new(),
        }))
    }

    /// The recorder, opened now if it was not yet: `None` where it could not be. Its one writer
    /// drains a hook spool into it, so a line and its spooled copy are told apart in one
    /// process (#952).
    pub fn recorder(&self) -> Option<Arc<Mutex<Recorder>>> {
        self.0
            .opened
            .get_or_init(|| match (self.0.open)() {
                Ok(recorder) => Some(Arc::new(Mutex::new(recorder))),
                Err(why) => {
                    host_says(&format!(
                        "no event log ({why}); what chats do in this host is not recorded"
                    ));
                    None
                }
            })
            .clone()
    }

    /// **Writes `entry` durably**: what the window decided, or what its hearing made of a line.
    /// `Ok` once it is kept, which is when a hook is told its line is taken (FD-30). The `fsync`
    /// is outside the log's lock, so lines recorded at once share one.
    pub fn write(&self, entry: Entry) -> std::io::Result<()> {
        self.write_as(entry, |_, entry| entry)
    }

    /// [`Self::write`], `entry` made what `checked` makes of it against the log's writer, under
    /// the same hold as the write.
    fn write_as(
        &self,
        entry: Entry,
        checked: impl FnOnce(&Recorder, Entry) -> Entry,
    ) -> std::io::Result<()> {
        let Some(log) = self.recorder() else {
            return Err(std::io::Error::other(NO_EVENT_LOG));
        };
        let (written, durable) = {
            let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = checked(&log, entry);
            (log.apply(entry), log.durable())
        };
        match written?.last() {
            Some(last) => durable.through(last.seq),
            None => Ok(()),
        }
    }
}

/// What a drain of the hook spool found, each item into the host's log and made durable before
/// the next: the drain removes a line's file only once this answers `Ok` for it. The log is
/// held for one item at a time, as a live line holds it, so the hooks of every other chat go
/// on being recorded while one chat's spool is drained.
fn into_the_log<'a>(
    log: &'a Mutex<Recorder>,
    root: &'a Path,
    missed: &'a dyn Fn(u32),
    late: &'a dyn Fn(PromptHeardLate),
) -> impl FnMut(crate::hookwire::spool::Drained) -> std::io::Result<()> + 'a {
    use crate::hookwire::spool::{Drained, Spooled};
    move |item| {
        // Before its file goes: until then a look at the spool finds it.
        if item.may_be_missed() {
            missed(item.chat());
        }
        let prompt = match &item {
            Drained::Line {
                line: Spooled::Report(report),
                ..
            } => PromptHeardLate::said_by(report),
            _ => None,
        };
        let (event, durable) = {
            let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
            (log.spooled(root, item), log.durable())
        };
        durable.through(event?.seq)?;
        if let Some(prompt) = prompt {
            late(prompt);
        }
        Ok(())
    }
}

/// **Drains the hook spool beside `socket`, of the project at `root`, into `log`, as the project
/// is held**: by the window, or by the session host as it first holds the project (#2003),
/// whichever writes the event log. With no log, the keys of the chats the reopen record does not
/// bring back are dropped, unless their spools still hold a line.
pub fn drain_at_open(socket: &Path, root: &Path, log: Option<&Mutex<Recorder>>) {
    drain_at_open_beside(socket, root, log, &[], &|_| {});
}

/// A chat that ran on while no host was there (#10269).
#[derive(Debug, Clone)]
struct RanOn {
    number: u32,
    chat: String,
    /// The run it is in.
    run: Option<String>,
    token: Option<crate::hookwire::ChatToken>,
    folder: Option<PathBuf>,
    process: u32,
    sandboxed: bool,
    /// What its prompt was known to hold, and the key that proves it (#10601).
    prompt: Option<(purlis_host::HandedPrompt, Option<session::PromptKey>)>,
}

impl RanOn {
    /// Its lines are heard through `tokens` as they were by the last host.
    #[cfg(unix)]
    fn reports_again(&self, root: &Path, tokens: &crate::hookwire::ChatTokens, board: &KeptBoard) {
        let Some(token) = &self.token else { return };
        tokens.issued_before(self.number, token.clone());
        // What its turns are recorded under (#5427).
        if let Some(folder) = &self.folder {
            crate::hostedchats::record_place(root, self.number, &self.chat, folder);
        }
        if self.sandboxed {
            crate::hostedchats::ran_on(root, self.number);
        }
        its_program_is(tokens, board, self.number, self.process);
    }
}

/// Chat `number`'s program is process `pid`.
fn its_program_is(tokens: &crate::hookwire::ChatTokens, board: &KeptBoard, number: u32, pid: u32) {
    board.runs_here(number);
    match crate::hookwire::Program::of(pid) {
        Some(program) => tokens.bind(number, program),
        None => host_says(&format!(
            "chat {number}'s program (pid {pid}) could not be confirmed as it started, so \
             none of its lines will be read until it is restarted"
        )),
    }
}

/// Chat `number`, whose program is process `pid`, has its share of the runner's memory (#10429),
/// where the chats of its project's channel share it.
fn shares_memory(sharing: Option<&(crate::runnermemory::Sharing, u64)>, number: u32, pid: u32) {
    if let Some((sharing, house)) = sharing {
        let owner = crate::runnermemory::Owner {
            house: *house,
            chat: number,
        };
        sharing.runs(owner, pid);
    }
}

/// [`drain_at_open`], where each of `ran_on` still runs: what they spooled is recorded under the
/// runs they are in, and they keep their keys. `missed` is told the chat of each thing found, before
/// its file goes.
fn drain_at_open_beside(
    socket: &Path,
    root: &Path,
    log: Option<&Mutex<Recorder>>,
    ran_on: &[RanOn],
    missed: &dyn Fn(u32),
) {
    let dir = crate::hookwire::spool::dir_for(socket);
    let record = crate::reopen::path(root)
        .is_file()
        .then(|| crate::reopen::read_or_refusal(root).ok())
        .flatten();
    let chats = record.map(|record| record.chats).unwrap_or_default();
    // The chats the project's home started, which may run on (#10618): where they cannot be read, no
    // key is known to be an ended chat's.
    let homes = match crate::homechats::open_at_home(root) {
        Ok(homes) => homes,
        Err(why) => {
            tracing::warn!(
                "purlis: {why}, so the hook spool was not drained; it is drained at the next start"
            );
            return;
        }
    };
    // The numbers of the chats this open brings back.
    let back: Vec<u32> = chats
        .iter()
        .filter_map(|chat| chat.number)
        .chain(homes.iter().map(|chat| chat.number))
        .chain(ran_on.iter().map(|chat| chat.number))
        .collect();
    let Some(log) = log else {
        if let Err(why) = crate::hookwire::spool::forget_ended_at_open(&dir, &back) {
            tracing::warn!(
                "purlis: the ended chats' hook spool keys were not dropped ({why}); they are \
                 dropped at the next start"
            );
        }
        return;
    };
    let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
    for chat in chats {
        if let (Some(number), Some(id), Some(run)) =
            (chat.number, chat.identity.id, chat.identity.run)
        {
            log.knows(
                root,
                number,
                crate::eventlog::RunOf {
                    chat: &id,
                    run: &run,
                },
            );
        }
    }
    for home in &homes {
        if let Some(run) = &home.run {
            let chat = &home.id;
            log.knows(root, home.number, crate::eventlog::RunOf { chat, run });
        }
    }
    for one in ran_on {
        if let Some(run) = &one.run {
            let chat = &one.chat;
            log.knows(root, one.number, crate::eventlog::RunOf { chat, run });
        }
    }
    let durable = log.durable();
    let drained = crate::hookwire::spool::drain_at_open(&dir, &back, &mut |item| {
        if item.may_be_missed() {
            missed(item.chat());
        }
        let event = log.spooled(root, item)?;
        durable.through(event.seq)
    });
    if let Err(why) = drained {
        tracing::warn!(
            "purlis: the hook spool was not drained ({why}); it is drained at the next start"
        );
    }
}

/// **Chat `chat` of the project at `root` was closed**: what its hooks spooled is drained into
/// `log` and its spool keys dropped, by whichever process writes the event log (#2003). With no
/// log the keys are dropped all the same.
pub fn spool_ended(socket: &Path, root: &Path, log: Option<&Mutex<Recorder>>, chat: u32) {
    use crate::hookwire::spool;
    let dir = spool::dir_for(socket);
    let ended = match log {
        Some(log) => spool::end_chat(&dir, chat, &mut into_the_log(log, root, &|_| {}, &|_| {})),
        None => spool::forget_chat(&dir, chat),
    };
    if let Err(why) = ended {
        tracing::warn!(
            "purlis: chat {chat}'s hook spool was not drained as it ended ({why}); its key is \
             kept until the next open of the project"
        );
    }
}

/// How long after one of a chat's lines is heard a host looks at its spool (#952). A hook spools
/// a line once the host has not taken it in a quarter of a second, and gives the disk a second
/// to keep it, so a line the host heard late is in the spool by then.
pub const A_SPOOL_IS_LOOKED_AT_AFTER: Duration = Duration::from_secs(2);

/// Where the host's hearers tell which chat they heard from, so its spool is drained while the
/// host runs (#952): one thread per project, [`watching_spools`]'s.
#[derive(Clone)]
pub struct SpoolWatch(std::sync::mpsc::Sender<u32>);

impl SpoolWatch {
    /// Chat `chat` was heard from on the hook channel. Never waits: the look is the thread's.
    pub fn heard_from(&self, chat: u32) {
        // A thread that is gone (it could not be started) drains nothing, and the spool waits
        // for the chat's end or the project's next open, as it did before #952.
        let _ = self.0.send(chat);
    }
}

/// **A chat's spool is drained while the host runs** (#952), set off from the hook channel: a
/// line of the chat heard there has the chat's spool looked at `after` later, and drained into
/// the event log if it holds a line. So a line a hook spooled because this host was slow to
/// take it is recorded within seconds, once the chat is heard from again, or at its end or the
/// project's next open, whichever comes first; a line the host took late and the hook spooled
/// as well is recorded once (`hookwire::Deliveries`).
///
/// **One look per chat per wait**: lines heard while a look is pending add none, so a chat that
/// is busy has its spool looked at once every few seconds at most, and a look at a spool that
/// holds no line is one listing of its folder ([`crate::hookwire::spool::holds_lines`]). The
/// drain keeps the chat's keys ([`crate::hookwire::spool::drain_running`]). With no event log
/// nothing is drained: there is nowhere to record a line, and the spool waits for a host that
/// has one. `drain` drains one chat's spool, where there is a log to drain it into.
///
/// The thread ends with the hearers, when the project stops listening; a look still pending
/// then is let go, and the chat's spool is drained at its end or the next open.
pub fn watching_spools(after: Duration, drain: impl Fn(u32) + Send + 'static) -> SpoolWatch {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Instant;
    let (heard, hears) = std::sync::mpsc::channel::<u32>();
    let watching = std::thread::Builder::new()
        .name("purlis-spool-watch".into())
        .spawn(move || {
            let mut due: std::collections::BTreeMap<u32, Instant> = Default::default();
            loop {
                let next = due.values().min().copied();
                let got = match next {
                    None => hears.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(at) => hears.recv_timeout(at.saturating_duration_since(Instant::now())),
                };
                match got {
                    Ok(chat) => {
                        due.entry(chat).or_insert_with(|| Instant::now() + after);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let now = Instant::now();
                let ready: Vec<u32> = due
                    .iter()
                    .filter(|(_, at)| **at <= now)
                    .map(|(chat, _)| *chat)
                    .collect();
                for chat in ready {
                    due.remove(&chat);
                    drain(chat);
                }
            }
        });
    if let Err(why) = watching {
        tracing::warn!(
            "purlis: the hook spool cannot be drained while this project runs ({why}); it is \
             drained as each chat ends and at the next open"
        );
    }
    SpoolWatch(heard)
}

/// Chat `chat`'s spool in `dir`, of the project at `root`, drained into `log` while the host
/// runs, where it holds a line ([`watching_spools`]). `late` is told each prompt of the chat's own
/// among them, once it is recorded (#10601). **It may have been heard too**: a line the window took
/// too slowly was heard here, and its hook kept it all the same. Only a copy of a recorded line is
/// left out, so who is told must count no second turn for it.
pub fn drain_while_running(
    dir: &Path,
    root: &Path,
    log: &Mutex<Recorder>,
    chat: u32,
    late: &dyn Fn(PromptHeardLate),
) {
    drain_telling_of_each(dir, root, log, chat, &|_| {}, late);
}

/// [`drain_while_running`], where `missed` is told the chat of each thing found that may be of a line
/// no host heard ([`crate::hookwire::spool::Drained::may_be_missed`]), before its file goes.
fn drain_telling_of_each(
    dir: &Path,
    root: &Path,
    log: &Mutex<Recorder>,
    chat: u32,
    missed: &dyn Fn(u32),
    late: &dyn Fn(PromptHeardLate),
) {
    use crate::hookwire::spool;
    if !spool::holds_lines(dir, chat) {
        return;
    }
    if let Err(why) = spool::drain_running(dir, chat, &mut into_the_log(log, root, missed, late)) {
        tracing::warn!(
            "purlis: chat {chat}'s hook spool was not drained while it runs ({why}); it is \
             drained at the next look, at its end or at the next open"
        );
    }
}

/// **A held project's kept board, in the session host** (#2194, CONTEXT.md,
/// [`crate::state::kept`]).
///
/// The window makes each move on its own copy and tells this one ([`KeptBoard::moved`]), so
/// the two read the same; a window that holds the project takes this one whole
/// ([`KeptBoard::whole`]). A line no window took moves it here, as the window's own hearing
/// would ([`KeptBoard::handing_on`]), and so does a program that ends with no window there
/// ([`KeptBoard::ended`]): nothing a chat says while the window is away is lost. What a chat
/// waits on is read from the project's reopen record, as the window reads it (#2244), so the
/// end of a turn a task below still works for is held, not raised, and raised as that task
/// ends.
#[derive(Clone, Default)]
pub struct KeptBoard {
    board: Arc<Mutex<crate::state::Board>>,
    /// Where its project is on this machine, whose reopen record says what each chat waits on
    /// with no window there (#2244). None says nothing of it, so every end of turn is the
    /// person's.
    root: Option<Arc<Path>>,
    /// The chats whose programs this host runs now ([`purlis_host::Channel::bind`]): the only
    /// ones whose lines and end reach it, so the only ones a turn may wait on with no window
    /// there (#2244). A chat on a pool, or one its vendor runs, is never among them.
    runs_here: Arc<Mutex<std::collections::BTreeSet<u32>>>,
    /// Whether a window holds the project now ([`Holding`]). While one does, it ends each wait
    /// on a chat's own work on time itself, and this board is moved as it says.
    holding: Arc<Mutex<Holding>>,
    /// The lines handed on to the window that it has not replied to yet ([`handed`]).
    handed: Arc<Mutex<handed::Handed>>,
    /// Each wait on a chat's own work this host ends on time, as the chat and its limit: one
    /// timer for each, however many lines are heard while it waits (#3878).
    timed: Arc<Mutex<std::collections::BTreeSet<(u32, i64)>>>,
    /// Told of each chat this host moved here itself, once it has moved (#2226).
    moved_tells: Arc<std::sync::OnceLock<MovedTells>>,
    /// The conversation last kept of each chat in the home's own file (#10618).
    kept_in: Arc<Mutex<std::collections::BTreeMap<u32, String>>>,
}

/// What is told that a chat moved on the board kept here, by no window. Called with nothing of the
/// board held.
type MovedTells = Box<dyn Fn(u32) + Send + Sync>;

/// **Whether a window holds the project now**: it took this board whole, or took the last line
/// handed on, and has not gone since.
///
/// A line's hand-off says only what was so as it began (#2244): a window that goes while it is
/// handed on is gone, though it took the line. So a window that takes the board or goes counts
/// a change, and a hand-off sets what it found only where none was counted while it ran.
#[derive(Debug, Default)]
struct Holding {
    holds: bool,
    changes: u64,
}

/// How often a wait on a chat's own work that this host ends on time looks at the clock while
/// it holds (#3878), as the window's does: the machine's own clock, so a wait that ran out while
/// the machine slept ends as it wakes.
const A_WAIT_LOOKS_AT_THE_CLOCK_EVERY: Duration = Duration::from_secs(30);

/// A [`KeptBoard`] its timers hold without keeping it ([`KeptBoard::downgrade`]): the board
/// again while anything else holds it, and nothing once it has gone.
struct Downgraded {
    board: std::sync::Weak<Mutex<crate::state::Board>>,
    root: Option<Arc<Path>>,
    runs_here: std::sync::Weak<Mutex<std::collections::BTreeSet<u32>>>,
    holding: std::sync::Weak<Mutex<Holding>>,
    handed: std::sync::Weak<Mutex<handed::Handed>>,
    timed: std::sync::Weak<Mutex<std::collections::BTreeSet<(u32, i64)>>>,
    moved_tells: Arc<std::sync::OnceLock<MovedTells>>,
    kept_in: Arc<Mutex<std::collections::BTreeMap<u32, String>>>,
}

impl Downgraded {
    fn upgrade(&self) -> Option<KeptBoard> {
        Some(KeptBoard {
            board: self.board.upgrade()?,
            root: self.root.clone(),
            runs_here: self.runs_here.upgrade()?,
            holding: self.holding.upgrade()?,
            handed: self.handed.upgrade()?,
            timed: self.timed.upgrade()?,
            moved_tells: Arc::clone(&self.moved_tells),
            kept_in: Arc::clone(&self.kept_in),
        })
    }
}

/// The most a board answered to a window may be, its frame's envelope aside.
const A_BOARD_IS_AT_MOST: usize = purlis_session_protocol::link::MOST_CONTROL_FRAME_BYTES - 4096;

impl KeptBoard {
    /// The board of the project at `root`, which reads what its chats wait on from that
    /// project's reopen record (#2244).
    pub fn of_project_at(root: &Path) -> KeptBoard {
        KeptBoard {
            root: Some(Arc::from(root)),
            ..KeptBoard::default()
        }
    }

    fn board(&self) -> std::sync::MutexGuard<'_, crate::state::Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The project's reopen record as it is on disk, where there is one that reads: what the
    /// window keeps of each chat's task links (#2244). Read outside the board's hold.
    fn record(&self) -> Option<crate::reopen::Record> {
        let root = self.root.as_deref()?;
        crate::reopen::path(root)
            .is_file()
            .then(|| crate::reopen::read_or_refusal(root).ok())
            .flatten()
    }

    /// Chat `number`'s program runs in this host now (#2244).
    pub fn runs_here(&self, number: u32) {
        self.here().insert(number);
    }

    /// Chat `number`'s program no longer runs in this host: it ended, or the chat was closed.
    pub fn runs_here_no_more(&self, number: u32) {
        self.here().remove(&number);
    }

    fn here(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<u32>> {
        self.runs_here
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `heard`, which no window took, moved on this board: what a chat waits on read from the
    /// project's reopen record for a line that can end a turn or nudge it after one, as the
    /// window reads it for no other.
    ///
    /// **A chat that leaves its turn, by whatever line, settles the board** (#2244): a task's
    /// end held on it waited on it being in a turn. A `Stop` read with the record settles it
    /// there ([`crate::state::Board::hear_by`]); any other line that ends the turn (an API
    /// error's `StopFailure`, a `SessionStart` of a clear or a resume in the middle of it, a
    /// `SessionEnd`) settles it here. A wait on the chat's own work it begins is ended on time.
    fn hear_with_no_window(&self, heard: &crate::hookwire::relay::Heard) {
        use crate::hookwire::relay::Heard;
        let now = jiff::Timestamp::now().as_second();
        let Heard::Report(report) = heard else {
            self.board().hear_at(heard, now);
            return;
        };
        let record = crate::state::kept::ends_or_nudges_a_turn(report)
            .then(|| self.record())
            .flatten();
        let here = self.here().clone();
        let runs_here = |number: u32| here.contains(&number);
        let by = record.as_ref().map(|record| ByTheRecord {
            record,
            runs_here: &runs_here,
        });
        let (left_its_turn, own_work) = {
            let mut board = self.board();
            let running = |board: &crate::state::Board| {
                board.state(report.chat) == crate::state::State::Running
            };
            let was = running(&board);
            board.hear_by(heard, now, by.as_ref());
            (
                was && !running(&board),
                board.own_work(report.chat).and_then(|work| work.until),
            )
        };
        if left_its_turn && by.is_none() {
            self.settle();
        }
        if let Some(until) = own_work {
            self.end_on_time(report.chat, until);
        }
        self.keeps_its_conversation(report.chat);
        self.says_it_moved(report.chat);
    }

    /// Keeps the conversation chat `number` is in now in the home's own file, where it changed: what
    /// the home goes on with where it starts the chat again (#10618).
    fn keeps_its_conversation(&self, number: u32) {
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let Some(now) = self.board().conversation(number).map(str::to_owned) else {
            return;
        };
        let mut kept_in = self.kept_in.lock().unwrap_or_else(PoisonError::into_inner);
        if kept_in.get(&number) == Some(&now) {
            return;
        }
        match crate::homechats::is_in(root, number, &now) {
            Ok(()) => {
                kept_in.insert(number, now);
            }
            Err(why) => host_says(&format!(
                "the conversation chat {number} is in could not be kept: {why}"
            )),
        }
    }

    /// Has `tells` told of each chat this host moves here itself, once it has moved.
    fn moved_tells(&self, tells: MovedTells) {
        let _ = self.moved_tells.set(tells);
    }

    fn says_it_moved(&self, chat: u32) {
        if let Some(tells) = self.moved_tells.get() {
            tells(chat);
        }
    }

    /// Whether a window holds the project now.
    fn window_holds(&self) -> bool {
        self.holding().holds
    }

    fn holding(&self) -> std::sync::MutexGuard<'_, Holding> {
        self.holding.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A window took this board, or went: whether one holds the project from now.
    fn held_by_a_window(&self, holds: bool) {
        let mut holding = self.holding();
        holding.holds = holds;
        holding.changes = holding.changes.wrapping_add(1);
    }

    /// A line handed on was taken by a window, or by none (`taken`), from a hand-off begun at
    /// change `began` ([`Holding`]): what it found stands only where no window took this board
    /// or went while it was handed on.
    fn held_as_a_line_found(&self, began: u64, taken: bool) {
        let mut holding = self.holding();
        if holding.changes == began {
            holding.holds = taken;
        }
    }

    fn handed(&self) -> std::sync::MutexGuard<'_, handed::Handed> {
        self.handed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn timed(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<(u32, i64)>> {
        self.timed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **Each wait on a chat's own work due by `now`**, seconds since 1970, **is over**, where no
    /// window holds the project to end it on time itself (#3878,
    /// [`crate::state::Board::own_work_lapsed`]): its turn's end is then what it would have been
    /// with nothing in flight, read with what the chat waits on by the project's reopen record. A
    /// wait not yet due stays.
    pub fn lapse_due(&self, now: i64) {
        if self.window_holds() {
            return;
        }
        let due: Vec<u32> = self
            .board()
            .own_work_limits()
            .into_iter()
            .filter(|(_, until)| *until <= now)
            .map(|(chat, _)| chat)
            .collect();
        if due.is_empty() {
            return;
        }
        let record = self.record();
        let here = self.here().clone();
        let runs_here = |number: u32| here.contains(&number);
        let by = record.as_ref().map(|record| ByTheRecord {
            record,
            runs_here: &runs_here,
        });
        {
            let mut board = self.board();
            for chat in &due {
                let waits = by.as_ref().map_or_else(crate::state::Waits::default, |by| {
                    board.waits_by_the_record(by, *chat)
                });
                board.own_work_lapsed(*chat, now, waits);
            }
        }
        due.into_iter().for_each(|chat| self.says_it_moved(chat));
    }

    /// **Ends chat `chat`'s wait on its own work at `until`**, seconds since 1970, where no window
    /// holds the project then (#3878): a chat that never wakes still comes to need the person, as
    /// the window's own timer has it. One timer for each wait; it lets go once the wait is no
    /// longer the chat's, or a window holds the project, which ends it itself and hands it back
    /// as it goes ([`KeptBoard::window_went`]).
    fn end_on_time(&self, chat: u32, until: i64) {
        if self.window_holds() || !self.timed().insert((chat, until)) {
            return;
        }
        let timer = self.downgrade();
        let spawned = std::thread::Builder::new()
            .name("purlis-own-work-kept".to_owned())
            .spawn(move || {
                loop {
                    let Some(kept) = timer.upgrade() else {
                        return;
                    };
                    let now = jiff::Timestamp::now().as_second();
                    let same = !kept.window_holds()
                        && kept.board().own_work(chat).and_then(|work| work.until) == Some(until);
                    if !same || now >= until {
                        if same {
                            kept.lapse_due(now);
                        }
                        kept.timed().remove(&(chat, until));
                        return;
                    }
                    drop(kept);
                    let left = Duration::from_secs(until.abs_diff(now));
                    std::thread::sleep(left.min(A_WAIT_LOOKS_AT_THE_CLOCK_EVERY));
                }
            });
        if let Err(why) = spawned {
            self.timed().remove(&(chat, until));
            host_says(&format!(
                "chat {chat}'s wait on its own work cannot be ended on time here ({why}): it ends \
                 when a window holds the project again"
            ));
        }
    }

    /// This board, held by nothing but the timers it sets: they let go as it goes.
    fn downgrade(&self) -> Downgraded {
        Downgraded {
            board: Arc::downgrade(&self.board),
            root: self.root.clone(),
            runs_here: Arc::downgrade(&self.runs_here),
            holding: Arc::downgrade(&self.holding),
            handed: Arc::downgrade(&self.handed),
            timed: Arc::downgrade(&self.timed),
            moved_tells: Arc::clone(&self.moved_tells),
            kept_in: Arc::clone(&self.kept_in),
        }
    }

    /// **Each end of turn held on this board that waits on nothing now is the person's**, by
    /// the project's reopen record and the programs this host runs
    /// ([`crate::state::Board::settle_by_the_record`]): what is asked where no window is there to.
    fn settle(&self) {
        let Some(record) = self.record() else {
            return;
        };
        let here = self.here().clone();
        let runs_here = |number: u32| here.contains(&number);
        let by = ByTheRecord {
            record: &record,
            runs_here: &runs_here,
        };
        self.board().settle_by_the_record(&by);
    }

    /// **The window went** (#2244): what it held an end of turn for may be what only it could
    /// move, so each end of turn held here is asked again, as a program's end asks it.
    ///
    /// **Each wait on a chat's own work is ended on time here from now** (#3878): the window
    /// ended it while it held the project.
    pub fn window_went(&self) {
        self.held_by_a_window(false);
        self.settle();
        let limits = self.board().own_work_limits();
        for (chat, until) in limits {
            self.end_on_time(chat, until);
        }
    }

    /// What hands each line on through `hand_on`, the board moved by one no window took. A line
    /// a window took is kept until it replies ([`KeptBoard::replied`]) or its reply is no longer
    /// waited for, so one it moved on before it went is not heard here again as it goes.
    pub fn handing_on(&self, hand_on: purlis_host::HandOn) -> crate::hookwire::relay::HandOn {
        let kept = self.clone();
        Box::new(move |id, heard| {
            kept.handed().handing(id, heard);
            let began = kept.holding().changes;
            let told = serde_json::to_value(heard).is_ok_and(|line| hand_on(id, line));
            kept.held_as_a_line_found(began, told);
            if !told {
                kept.handed().done(id);
                kept.hear_with_no_window(heard);
            }
            told
        })
    }

    /// The window replied to the line handed on as `id`: it moved on it, or chose not to, and
    /// nothing of it is heard here.
    pub fn replied(&self, id: u64) {
        self.handed().done(id);
    }

    /// The window did not reply in time to the line handed on as `id` (#2244): it is kept no
    /// more, so it can neither take a move told for a later line the same in every word nor be
    /// taken for one as the window goes. A window that is only slow moves its own board for it.
    fn unreplied(&self, id: u64) {
        self.handed().done(id);
    }

    /// The window made `moved` of chat `number` on its own board: whether this host read it.
    /// One it cannot read moves nothing, and is said in the log.
    pub fn moved(&self, number: u32, moved: serde_json::Value) -> bool {
        match serde_json::from_value::<crate::state::Move>(moved) {
            Ok(moved) => {
                self.handed().moved(number, &moved);
                self.board().make(number, moved);
                self.keeps_its_conversation(number);
                true
            }
            Err(why) => {
                host_says(&format!(
                    "a move of chat {number} the window made could not be read, so the board \
                     kept here did not make it: {why}"
                ));
                false
            }
        }
    }

    /// The board, whole, for a window that holds the project. One larger than the link carries
    /// is refused in a sentence, which the window shows the person (#2006), and said in the log:
    /// the window then starts from its own.
    ///
    /// **What the chats said goes first** (#4709): a board that fits only without the chats'
    /// last messages is answered without them, said in the log, so a relaunch loses the
    /// strip's text before it loses any chat's state.
    pub fn whole(&self) -> Result<serde_json::Value, String> {
        // A window takes it: it ends each wait on a chat's own work on time from now.
        self.held_by_a_window(true);
        let board = self.board().kept();
        let size_of = |kept: &serde_json::Value| {
            serde_json::to_vec(kept).map_or(usize::MAX, |said| said.len())
        };
        let mut kept = serde_json::to_value(&board).unwrap_or(serde_json::Value::Null);
        let mut size = size_of(&kept);
        if size > A_BOARD_IS_AT_MOST {
            kept = serde_json::to_value(board.without_said()).unwrap_or(serde_json::Value::Null);
            let lean = size_of(&kept);
            if lean <= A_BOARD_IS_AT_MOST {
                host_says(&format!(
                    "the board kept here is {size} bytes with what its chats last said, more \
                     than the link carries ({A_BOARD_IS_AT_MOST}), so it is answered without it"
                ));
            }
            size = lean;
        }
        if size > A_BOARD_IS_AT_MOST {
            host_says(&format!(
                "the board kept here is {size} bytes, more than the link carries \
                 ({A_BOARD_IS_AT_MOST}), so the window starts from its own"
            ));
            return Err(format!(
                "the board the session host kept is {size} bytes, more than one answer carries \
                 ({A_BOARD_IS_AT_MOST})"
            ));
        }
        Ok(kept)
    }

    /// A line handed on whose window went before it replied (#2006): heard here, as one no
    /// window took is, **unless the window moved on it before it went**: its move is on this
    /// board already, and a second would raise a refused commit twice, or take a background
    /// turn for the person's reply ([`handed`]).
    fn unheard(&self, id: u64, heard: &crate::hookwire::relay::Heard) {
        if self.handed().moved_on_before_it_went(id) {
            return;
        }
        self.hear_with_no_window(heard);
    }

    /// Chat `number`'s program ended, `exit`, with no window there to say so. **Each end of turn
    /// held here that waited on it, and on nothing else now, is the person's** (#2244): a task
    /// that ends is the last thing the chats above it may have waited on, and a chat that ends is
    /// what its tasks' turns waited on.
    pub fn ended(&self, number: u32, exit: &session::Exit) {
        let exit = match exit {
            session::Exit::Code(code) => crate::session::Exit::Code(*code),
            session::Exit::Signal(signal) => crate::session::Exit::Signal(signal.clone()),
        };
        self.board().program_ended(number, &exit);
        self.runs_here_no_more(number);
        self.settle();
    }
}

/// **What hears each held project's hooks in a session host**: the host's
/// [`purlis_host::Hear`], for the window's binary and for `purlis serve` alike (module docs).
pub struct HookChannels {
    log: EventLog,
    spools_after: Duration,
    /// Whether each channel carries its chats' queued dispatch messages to the window itself.
    carries_messages: bool,
    /// What each channel records its chats' turns with, where it records them: a runner's host
    /// (#5427). The window records the turns of the chats it runs itself.
    records_turns: Option<Reader>,
    /// Whether what appeared in a sandboxed chat's folders is looked for here as its turn
    /// ends: a runner's host (#10542). The window looks for the chats it runs itself.
    looks_at_folders: bool,
    /// The machine's build slots, one pool for every project this host holds (#9561).
    #[cfg(unix)]
    build_slots: crate::buildslots::Slots,
    /// The chats the last host left running, by their project's path, until its channel is
    /// opened (#10269).
    ran_on: Mutex<std::collections::HashMap<PathBuf, Vec<RanOn>>>,
    /// How the chats of every project this host holds share its memory, where it is a runner's
    /// (#10429).
    sharing: Option<crate::runnermemory::Sharing>,
}

impl HookChannels {
    /// Each held project's hook channel, recording in `log`.
    pub fn keeping(log: EventLog) -> HookChannels {
        HookChannels {
            log,
            spools_after: A_SPOOL_IS_LOOKED_AT_AFTER,
            carries_messages: false,
            records_turns: None,
            looks_at_folders: false,
            #[cfg(unix)]
            build_slots: crate::buildslots::Slots::of_this_machine(),
            ran_on: Mutex::default(),
            sharing: None,
        }
    }

    /// **The chats share this machine's memory** (#10429, [`crate::runnermemory`]): a runner's
    /// host, which no person works beside. A desktop's own host ends nothing for want of memory.
    pub fn sharing_memory(self) -> HookChannels {
        HookChannels {
            sharing: Some(crate::runnermemory::Sharing::of_this_machine()),
            ..self
        }
    }

    /// **Each channel records its chats' turns and undoes one** (#5427, [`HostedTurns`]): a
    /// runner's host, whose chats work in its own folders, where the window records nothing.
    /// `reader` is what an undo reads and writes the folder through.
    /// [`HookChannels::recording_turns`], undone through this binary started again as the
    /// reader: `purlis serve`'s, which answers it ([`crate::files::serve_if_asked`]). Where this
    /// binary cannot be found, none of its chats' turns is recorded, and the host says why.
    pub fn recording_turns_here(self) -> HookChannels {
        match Reader::this_binary() {
            Ok(reader) => self.recording_turns(reader),
            Err(why) => {
                host_says(&format!(
                    "this host records no turns of its chats, as it cannot start itself as their \
                     reader: {why}"
                ));
                self
            }
        }
    }

    pub fn recording_turns(self, reader: Reader) -> HookChannels {
        HookChannels {
            records_turns: Some(reader),
            ..self
        }
    }

    /// **Each channel looks at its sandboxed chats' folders as their turns end** (#10542,
    /// [`crate::sandbox::arrived`]) and writes what it finds in the event log, which the
    /// window reads over the link: a runner's host, whose chats' folders are its own.
    pub fn looking_at_folders(self) -> HookChannels {
        HookChannels {
            looks_at_folders: true,
            ..self
        }
    }

    /// Whether these look at their chats' folders ([`Self::looking_at_folders`]).
    pub fn looks_at_folders(&self) -> bool {
        self.looks_at_folders
    }

    /// **Each channel carries what its chats queued to the window itself** (#4804): a pool's
    /// runner's host, whose queues are on the runner's disk, where the window does not read
    /// ([`Relaying::carrying_queues_beside`]). The window's own host does not: the window
    /// delivers from the queues beside it.
    pub fn carrying_dispatch_messages(self) -> HookChannels {
        HookChannels {
            carries_messages: true,
            ..self
        }
    }

    /// Each chat's spool looked at `after` one of its lines is heard, not
    /// [`A_SPOOL_IS_LOOKED_AT_AFTER`]: for a test that waits on the look, not on the clock.
    pub fn looking_at_spools_after(self, after: Duration) -> HookChannels {
        HookChannels {
            spools_after: after,
            ..self
        }
    }
}

impl purlis_host::Hear for HookChannels {
    fn left_running(&self, path: &Path, left: &[purlis_host::RunsOn<'_>]) {
        let ran_on = left
            .iter()
            .map(|one| RanOn {
                number: one.started.number,
                chat: one.started.program.clone(),
                run: one.run.map(str::to_owned),
                token: one.token.map(Into::into),
                folder: one.folder.map(Path::to_path_buf),
                process: one.process,
                sandboxed: !matches!(one.started.sandbox, None | Some(session::RunSandbox::Off)),
                prompt: one
                    .prompt
                    .map(|handed| (handed.clone(), one.prompt_key.cloned())),
            })
            .collect();
        self.ran_on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_path_buf(), ran_on);
    }

    fn open(
        &self,
        project: &str,
        path: &Path,
        hand_on: purlis_host::HandOn,
    ) -> Result<Option<Arc<dyn purlis_host::Channel>>, String> {
        Ok(Some(Arc::new(self.opened(project, path, hand_on)?)))
    }

    #[cfg(unix)]
    fn build_slots(&self) -> Option<purlis_session_protocol::session::BuildSlots> {
        Some(crate::buildslots::listed(&self.build_slots))
    }
}

impl HookChannels {
    /// The channel [`purlis_host::Hear::open`] answers.
    fn opened(
        &self,
        project: &str,
        path: &Path,
        hand_on: purlis_host::HandOn,
    ) -> Result<HookChannel, String> {
        // What a runner's host that was killed left of its chats' temporary folders (#10429), once,
        // before a chat is started here, and never while a chat of another host here runs.
        if let Some(sharing) = &self.sharing {
            static SWEPT: std::sync::Once = std::sync::Once::new();
            SWEPT.call_once(|| {
                if sharing.others() == 0 {
                    crate::sandbox::chattmp::Place::this().sweep();
                }
            });
        }
        let at = socket_for(Some(path));
        let listener = crate::hookwire::Listener::bind(&at.within, &at.socket)
            .map_err(|why| format!("its hook socket at {} ({why})", at.socket.display()))?;
        let socket = listener.path().to_path_buf();
        // What its chats' hooks spooled while nobody took their lines, before a chat is started
        // here and issued a token (FD-30), as the window drains it as it binds the socket.
        let log = self.log.clone();
        let ran_on = self
            .ran_on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(path)
            .unwrap_or_default();
        // Before the drain: a line of a chat's says it did something while no host heard it, so what
        // the last host said of its prompt may not be so (#10601).
        let spool = crate::hookwire::spool::dir_for(&socket);
        let prompts = Arc::new(prompts::Prompts::beside(spool.clone(), listener.tokens()));
        for one in &ran_on {
            if let Some((handed, key)) = &one.prompt
                && !crate::hookwire::spool::may_hold_lines(&spool, one.number)
            {
                let key = key.as_ref();
                let key = key.and_then(|key| crate::skillspan::PromptSalt::of_key(key.expose()));
                prompts.goes_on(one.number, handed, key);
                // Its hooks run in its sandbox, which denies them the spool, so a line no host took is
                // lost: an empty spool does not show that there was none.
                if one.sandboxed {
                    prompts.a_line_was_missed(one.number);
                }
            }
        }
        // One kept since that look is told of here.
        drain_at_open_beside(&socket, path, log.recorder().as_deref(), &ran_on, &|chat| {
            prompts.a_line_was_missed(chat)
        });
        let tokens = listener.tokens();
        let board = KeptBoard::of_project_at(path);
        // Before anything is read: a line of a chat not known yet is refused, and its hook
        // spools only one that nobody took.
        #[cfg(unix)]
        for one in &ran_on {
            one.reports_again(path, &tokens, &board);
        }
        // Where the window is told of a prompt heard late, once the relay is there (#10601).
        let tells: Arc<std::sync::OnceLock<std::sync::Weak<Relaying>>> = Arc::default();
        // A chat's spool drained while it runs (#952), set off by its lines.
        let spooled = {
            let (prompts, board, tells) = (Arc::clone(&prompts), board.clone(), Arc::clone(&tells));
            let (dir, root, log) = (
                crate::hookwire::spool::dir_for(&socket),
                path.to_path_buf(),
                log.clone(),
            );
            watching_spools(self.spools_after, move |chat| {
                if let Some(recorder) = log.recorder() {
                    let missed = |chat| prompts.a_line_was_missed(chat);
                    drain_telling_of_each(&dir, &root, &recorder, chat, &missed, &|late| {
                        prompts.heard_late(&late, std::time::Instant::now(), &board.board());
                        if let Some(relaying) = tells.get().and_then(std::sync::Weak::upgrade) {
                            relaying.tell_prompt_late(late);
                        }
                    });
                }
            })
        };
        let turns = self
            .records_turns
            .clone()
            .map(|reader| Arc::new(HostedTurns::new(path.to_path_buf(), reader)));
        let begun = Arc::new(TurnsBegun::default());
        let looks = self.looks_at_folders.then(|| {
            Arc::new(Looks {
                root: path.to_path_buf(),
                project: project.to_owned(),
                log: log.clone(),
                ran_on: ran_on
                    .iter()
                    .filter(|one| one.sandboxed)
                    .map(|one| (one.number, one.chat.clone()))
                    .collect(),
            })
        });
        let decider = TheDecider::default();
        // Weakly: the decider reads this board.
        board.moved_tells({
            let decider = Arc::downgrade(&decider);
            Box::new(move |chat| {
                if let Some(decider) = decider.upgrade()
                    && let Some(decider) = decider.get()
                {
                    decider.moved(chat);
                }
            })
        });
        let hands_on = handing_on_what_prompts_hear(&board, Arc::clone(&prompts), hand_on);
        let relaying = Relaying::keeping(
            hands_on,
            Keeping {
                record: hook_lines_recorded(log.clone(), path),
                heard_from: {
                    let turns = turns.clone();
                    let begun = Arc::clone(&begun);
                    let prompts = Arc::clone(&prompts);
                    let looks = looks.clone();
                    let (decider, board) = (Arc::clone(&decider), board.clone());
                    Box::new(move |chat, heard| {
                        if let Some(decider) = decider.get() {
                            decides::heard(&**decider, chat, heard);
                        }
                        spooled.heard_from(chat);
                        begun.heard(chat, heard);
                        // Its files are read before the board is held.
                        let look = prompts.looks(chat);
                        let now = std::time::Instant::now();
                        prompts.heard_after(look.as_ref(), chat, heard, now, &board.board());
                        // Only now: until what the line says is taken in, a copy of it still tells of
                        // something the prompt was not followed by, and must count as missed.
                        crate::hookwire::this_line_is_heard();
                        if let Some(turns) = &turns {
                            turns.heard(chat, heard);
                        }
                        if let Some(looks) = &looks
                            && ends_its_turn(heard)
                        {
                            looks.turn_ended(chat);
                        }
                    })
                },
                unheard: {
                    let board = board.clone();
                    Box::new(move |id, heard| board.unheard(id, heard))
                },
                unreplied: {
                    let board = board.clone();
                    Box::new(move |id| board.unreplied(id))
                },
            },
        );
        tells.set(Arc::downgrade(&relaying)).ok();
        relaying.deciding_with(decides::asked_of(Arc::clone(&decider), board.clone()));
        // A permission ask no window takes waits here (#10619).
        let holds = holds::HomeAsks::new(path, log.clone(), board.clone(), Arc::clone(&decider));
        relaying.holding_with(crate::hookwire::relay::Holds {
            hold: {
                let (holds, prompts) = (Arc::clone(&holds), Arc::clone(&prompts));
                Box::new(move |asked| {
                    prompts.asks(asked.chat);
                    prompts.was_heard(asked.chat);
                    holds.hold(asked)
                })
            },
            a_window_took: {
                let (holds, prompts) = (Arc::clone(&holds), Arc::clone(&prompts));
                Box::new(move |asked| {
                    prompts.asks(asked.chat);
                    prompts.was_heard(asked.chat);
                    holds.a_window_took(asked);
                })
            },
        });
        // What an ask shows is read again as a line that may hand a value goes (#10619).
        relaying.telling_as_a_value_goes({
            let holds = Arc::clone(&holds);
            Box::new(move |only_waits| holds.a_value_may_go(only_waits))
        });
        relaying.telling_of_values_untaken({
            let holds = Arc::clone(&holds);
            Box::new(move |chat, value| {
                holds.telling(|decider| decider.no_window_took_the_value(chat, value));
            })
        });
        // A `secret exec` of a chat composed here runs here on the values its desktop sends
        // (#2047).
        relaying.of_project_at(path);
        if self.carries_messages {
            relaying.carrying_queues_beside(&socket);
        }
        // A Claude Code chat's server dials in on macOS alone (#3316): each slot is handed on to
        // the window beside this socket, which holds the doors.
        if cfg!(target_os = "macos") {
            relaying.handing_slots_to(&crate::hookwire::serve::beside(&socket));
        }
        // Its chats' builds take slots in the host's one pool (#9561), listed for the window
        // under this project's name.
        #[cfg(unix)]
        {
            let house = relaying.slotting_builds_in(self.build_slots.clone());
            self.build_slots.house_is(house, project);
        }
        #[cfg(not(unix))]
        let _ = project;
        let sharing = self
            .sharing
            .clone()
            .map(|sharing| (sharing.clone(), relaying.sharing_memory_in(sharing)));
        // One that ran on is not started again, and still counts.
        for one in &ran_on {
            shares_memory(sharing.as_ref(), one.number, one.process);
        }
        // A turn of theirs may have ended while no host heard it.
        if let Some(looks) = &looks {
            for one in ran_on.iter().filter(|one| one.sandboxed) {
                // Under no number where its run is not known: the log would begin one for it.
                looks.look(&one.chat, one.run.is_some().then_some(one.number), true);
            }
        }
        let reading = listener.hear(relaying.hearing(Arc::clone(&tokens)));
        Ok(HookChannel {
            socket,
            root: path.to_path_buf(),
            log,
            tokens,
            relaying,
            board,
            turns,
            begun,
            prompts,
            decider,
            holds,
            sharing,
            reading: Mutex::new(Some(reading)),
        })
    }
}

/// What hands each line of a chat's on through `hand_on`, as [`KeptBoard::handing_on`] does. **Every
/// line passes here, whatever its kind, before its hook is answered**, and `prompts` is told of it.
fn handing_on_what_prompts_hear(
    board: &KeptBoard,
    prompts: Arc<prompts::Prompts>,
    hand_on: purlis_host::HandOn,
) -> crate::hookwire::relay::HandOn {
    let hands_on = board.handing_on(hand_on);
    let board = board.clone();
    Box::new(move |id, heard| {
        // What a chat's tool does is heard here alone (#11120), before the line moves a board.
        if let crate::hookwire::relay::Heard::Doing(said) = heard {
            let look = prompts.looks(said.chat);
            let now = std::time::Instant::now();
            prompts.heard_after(look.as_ref(), said.chat, heard, now, &board.board());
        }
        let told = hands_on(id, heard);
        if let Some(chat) = heard.chat() {
            prompts.was_heard(chat);
        }
        told
    })
}

/// What records, in `log`, what the window sends back of each hook line this channel heard: under
/// the project this host holds the channel for, at `root` (#3304). The project's path the window
/// names is not used: a pool's runner holds the project at `<data>/projects/<id>`, not where the
/// window holds it, and the relay records only the record of the line this channel heard
/// ([`crate::hookwire::relay`]), so the line is this project's whatever path the window names.
/// Anything but a hook line is refused.
fn hook_lines_recorded(
    log: EventLog,
    root: &Path,
) -> Box<dyn Fn(Entry) -> std::io::Result<()> + Send + Sync + 'static> {
    let root = root.to_path_buf();
    Box::new(move |entry| {
        let plane = root.clone();
        let entry = match entry {
            Entry::Report {
                report,
                followed,
                begun,
                ..
            } => Entry::Report {
                plane,
                report,
                followed,
                begun,
            },
            Entry::Tool { call, .. } => Entry::Tool { plane, call },
            Entry::Refused { chat, .. } => Entry::Refused { plane, chat },
            _ => {
                return Err(std::io::Error::other(
                    "what the window sent back to record is not a hook line",
                ));
            }
        };
        // What the window's board made of a state hook's line is checked against what the log
        // holds of the chat's run, and decided here where it is not taken (#3394).
        log.write_as(entry, |recorder, entry| match entry {
            Entry::Report {
                plane,
                report,
                followed,
                begun,
            } => Entry::Report {
                followed: recorder.followed_as_heard(&plane, &report, followed),
                plane,
                report,
                begun,
            },
            other => other,
        })
    })
}

/// Whether `heard` is the end of a chat's own turn. A helper's end is no end of it.
fn ends_its_turn(heard: &crate::hookwire::relay::Heard) -> bool {
    matches!(
        heard,
        crate::hookwire::relay::Heard::Report(report)
            if report.event == crate::state::Event::Stop && report.agent.is_none()
    )
}

/// **What looks at the folders of one project's chats, in the host that runs them** (#10542).
struct Looks {
    /// Where the project is held here.
    root: PathBuf,
    /// The id a window holds it by.
    project: String,
    log: EventLog,
    /// The sandboxed chats that ran on from the last host, by number, each with its id: one whose
    /// folder that host did not say is recorded in no place here.
    ran_on: std::collections::HashMap<u32, String>,
}

impl Looks {
    /// A turn of chat `number` ended.
    fn turn_ended(&self, number: u32) {
        let ran_on = self.ran_on.get(&number);
        let sandboxed = crate::hostedchats::is_sandboxed(&self.root, number);
        let placed = crate::hostedchats::place(&self.root, number).map(|(id, _)| id);
        match placed.as_ref().or(ran_on) {
            Some(id) => self.look(id, Some(number), sandboxed || ran_on == Some(id)),
            None if sandboxed => host_says(&format!(
                "what appeared in chat {number}'s folders was not looked for: this host does not \
                 know its id"
            )),
            None => {}
        }
    }

    /// **What appeared in chat `id`'s folders is looked for, off this thread, and written in the
    /// log**, under the chat where `number` is said. One that can't be looked at or written says
    /// so in the host's log, and the next turn's end looks again.
    fn look(&self, id: &str, number: Option<u32>, sandboxed: bool) {
        use crate::sandbox::arrived;
        let (root, project, log, chat) = (
            self.root.clone(),
            self.project.clone(),
            self.log.clone(),
            id.to_owned(),
        );
        arrived::looks::turn_ended(id, move || {
            let looked =
                arrived::relayed::look_and_tell(&root, &project, &chat, sandboxed, &mut |body| {
                    log.write(Entry::Audited {
                        plane: root.clone(),
                        number,
                        kind: arrived::AUDITED.to_owned(),
                        body,
                    })
                });
            if let Err(why) = looked {
                host_says(&format!(
                    "what appeared in chat {chat}'s folders was not told in full ({why}); they \
                     are looked at again as its next turn ends"
                ));
            }
        });
    }
}

/// The channel's decider, once the host has given it ([`purlis_host::Channel::decides_with`]).
type TheDecider = Arc<std::sync::OnceLock<Arc<dyn purlis_host::Decider>>>;

/// One held project's hook channel in the host.
struct HookChannel {
    socket: PathBuf,
    /// Where its project is on this machine: what its chats are recorded under.
    root: PathBuf,
    log: EventLog,
    tokens: Arc<crate::hookwire::ChatTokens>,
    relaying: Arc<Relaying>,
    /// The project's board, kept here (#2194).
    board: KeptBoard,
    /// Its chats' turns, where this host records them (#5427).
    turns: Option<Arc<HostedTurns>>,
    /// How many turns each chat has begun, as its hooks said (#9764).
    begun: Arc<TurnsBegun>,
    /// What each chat's prompt is known to hold (#10601).
    prompts: Arc<prompts::Prompts>,
    /// What answers its chats' quick questions here (#10617), once the host gives it.
    decider: TheDecider,
    /// The permission asks that wait here (#10619).
    holds: Arc<holds::HomeAsks>,
    /// How its chats share the runner's memory, and its number there (#10429).
    sharing: Option<(crate::runnermemory::Sharing, u64)>,
    reading: Mutex<Option<crate::hookwire::Reading>>,
}

/// **How many turns each chat of a channel has begun**, by its own `UserPromptSubmit` hook
/// (#9764): what a message from a phone names as the last turn it saw, so a message written to
/// one turn is never handed to the next. In memory alone, from the channel's opening: a host
/// started again counts from none, and says so by a view of its own.
///
/// A chat is counted only once its harness has been heard from, so a harness with no hooks is
/// counted not at all. A sub-agent's turn is left out, and so is one a harness nested in the
/// chat reports: the chat is its first harness, by its pid where it names one, else by its
/// conversation.
#[derive(Default)]
struct TurnsBegun(Mutex<std::collections::HashMap<u32, Begun>>);

/// One chat's count, and the harness it is the count of.
struct Begun {
    pid: Option<u32>,
    conversation: crate::hookwire::Conversation,
    turns: u64,
}

impl TurnsBegun {
    fn heard(&self, chat: u32, heard: &crate::hookwire::relay::Heard) {
        let crate::hookwire::relay::Heard::Report(report) = heard else {
            return;
        };
        if report.agent.is_some() {
            return;
        }
        let mut chats = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let begun = chats.entry(chat).or_insert_with(|| Begun {
            pid: report.pid,
            conversation: report.conversation.clone(),
            turns: 0,
        });
        let its_own = match (begun.pid, report.pid) {
            // The same harness, which may have cleared its conversation since.
            (Some(was), Some(is)) => was == is,
            (None, Some(is)) if begun.conversation == report.conversation => {
                begun.pid = Some(is);
                true
            }
            _ => begun.conversation == report.conversation,
        };
        if !its_own {
            return;
        }
        begun.conversation = report.conversation.clone();
        if report.event == crate::state::Event::UserPromptSubmit {
            begun.turns += 1;
        }
    }

    /// Chat `chat`'s count, where its harness has been heard from.
    fn of(&self, chat: u32) -> Option<u64> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&chat)
            .map(|begun| begun.turns)
    }

    fn forget(&self, chat: u32) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&chat);
    }
}

impl HookChannel {
    /// Chat `number` runs here no more: a line for it is not read from now on, and what it
    /// spooled is recorded.
    fn hears_no_more_of(&self, number: u32) {
        self.board.runs_here_no_more(number);
        self.relaying.commits_nowhere(number);
        self.tokens.forget(number);
        self.begun.forget(number);
        self.prompts.forget(number);
        if let Some(decider) = self.decider.get() {
            decider.closed(number);
        }
        self.holds.chat_ended(number);
        crate::hostedchats::forget(&self.root, number);
        // And where its window closed it before it ended.
        crate::forge::apptoken::chat_ended(&self.root, number);
        self.relaying.chat_went(number);
        // What it spooled is recorded and its keys dropped, off the host's runtime: a drain
        // makes each line durable (V99i, #2003).
        let (socket, root, log) = (self.socket.clone(), self.root.clone(), self.log.clone());
        let drained = std::thread::Builder::new()
            .name("purlisd-spool-ended".into())
            .spawn(move || {
                spool_ended(&socket, &root, log.recorder().as_deref(), number);
            });
        if let Err(why) = drained {
            host_says(&format!(
                "chat {number}'s hook spool was not drained as it was closed ({why}); it is \
                 drained at the next hold of its project"
            ));
        }
    }
}

impl purlis_host::Channel for HookChannel {
    fn report_to(&self, number: u32) -> Result<session::Reporting, String> {
        let token = self.tokens.issue(number).map_err(|why| why.to_string())?;
        Ok(session::Reporting {
            socket: self.socket.display().to_string(),
            token: token.expose().to_owned(),
        })
    }

    fn run_of(&self, number: u32) -> Option<String> {
        self.log
            .recorder()?
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .run_of(&self.root, number)
    }

    fn bind(&self, number: u32, pid: u32) {
        self.holds.telling(|decider| decider.starts(number));
        shares_memory(self.sharing.as_ref(), number, pid);
        its_program_is(&self.tokens, &self.board, number, pid);
        self.prompts.starts_empty(number);
    }

    fn starts_with(&self, number: u32, env: &[(std::ffi::OsString, std::ffi::OsString)]) {
        // A chat on purlis's own wrap carries its environment for its program.
        let carried = purlis_linux_sandbox::carried::read(env.iter().cloned()).ok();
        let env = carried.as_deref().unwrap_or(env);
        // The last setting of a name wins, as it does for the program started with them.
        self.prompts.starts_with(number, &|want| {
            env.iter()
                .rev()
                .find(|(name, _)| name == want)
                .and_then(|(_, value)| value.to_str().map(str::to_owned))
        });
    }

    fn typed(&self, number: u32, whose: Option<session::Whose>, bytes: &[u8]) {
        let board_says = prompts::chat_is(&self.board.board(), number);
        self.prompts
            .typed(number, whose, bytes, std::time::Instant::now(), board_says);
        if let Some(decider) = self.decider.get() {
            decider.typed(number, whose);
        }
    }

    fn not_typed(&self, number: u32) {
        self.prompts.not_typed(number);
    }

    fn prompt_holds(&self, number: u32) -> session::PromptHolds {
        let board_says = prompts::chat_is(&self.board.board(), number);
        self.prompts.holds(number, board_says)
    }

    fn prompt_to_keep(
        &self,
        number: u32,
        heard: purlis_host::WhenHeard,
    ) -> Option<purlis_host::HandedPrompt> {
        // First, so nothing is heard between the look and this.
        self.prompts.tells_when_heard(number, heard);
        let board_says = prompts::chat_is(&self.board.board(), number);
        self.prompts
            .to_keep(number, std::time::Instant::now(), board_says)
    }

    fn ended(&self, number: u32, pid: u32) {
        // A token the operator minted for it goes as it ends, window or no window (#4207, #3808):
        // not where the chat has started again under this number since.
        if self.tokens.program_ended(number, pid) {
            if let Some(decider) = self.decider.get() {
                decider.ended(number);
            }
            self.holds.chat_ended(number);
            self.board.runs_here_no_more(number);
            self.prompts.forget(number);
            if let Some(turns) = &self.turns {
                turns.program_ended(number);
            }
            crate::forge::apptoken::chat_ended(&self.root, number);
            self.relaying.chat_went(number);
        }
    }

    fn commits_in(&self, starts: &purlis_host::InABranchFolder<'_>) {
        self.relaying
            .commits_in(starts.number, starts.folder, starts.persona, starts.chat);
        self.relaying.started_as(
            starts.number,
            crate::hookwire::relay::HowItStarted {
                route: route_in(starts.env),
                name: starts.name.map(str::to_owned),
                email: starts.email.map(str::to_owned),
                confined: starts.sandboxed,
            },
        );
    }

    fn forget(&self, number: u32) {
        // Its turns' refs go with it (#5427).
        if let Some(turns) = &self.turns {
            turns.removed(number);
        }
        self.hears_no_more_of(number);
    }

    fn did_not_run_on(&self, number: u32) {
        if let Some(turns) = &self.turns {
            turns.did_not_run_on(number);
        }
        self.hears_no_more_of(number);
    }

    fn closed_after_its_host(&self, _number: u32, chat: &str, folder: &Path) {
        if let Some(turns) = &self.turns {
            turns.removed_after_its_host(chat, folder);
        }
    }

    /// What it spooled is read first, as it is before its run's end is written: its last words
    /// may be there.
    fn session_is_over(&self, number: u32) -> bool {
        let Some(log) = self.log.recorder() else {
            return false;
        };
        let missed = |chat| self.prompts.a_line_was_missed(chat);
        record::what_it_spooled_is_recorded(&log, &self.root, number, &missed);
        log.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .session_is_over(&self.root, number)
    }

    fn to_keep(&self, number: u32) -> Option<serde_json::Value> {
        crate::hostedchats::to_keep(&self.root, number)
    }

    fn takes_back(
        &self,
        number: u32,
        kept: &serde_json::Value,
        live: Option<purlis_host::ReachOf>,
    ) {
        if let Err(why) = crate::hostedchats::took_back(&self.root, number, kept, live) {
            host_says(&format!(
                "chat {number} ran on, and what its sandbox was given could not be read back \
                 whole, so no tool is run for it until it is restarted: {why}"
            ));
        }
    }

    fn stop_to_keep(&self, number: u32) -> Option<serde_json::Value> {
        self.decider.get()?.stop_to_keep(number)
    }

    fn takes_a_stop_over(&self, number: u32, kept: &serde_json::Value) {
        if let Some(decider) = self.decider.get() {
            decider.takes_a_stop_over(number, kept);
        }
    }

    fn turns_begun(&self, number: u32) -> Option<u64> {
        self.begun.of(number)
    }

    fn replied(&self, id: u64, reply: serde_json::Value) {
        self.board.replied(id);
        match serde_json::from_value(reply) {
            Ok(replied) => self.relaying.replied(id, replied),
            Err(why) => host_says(&format!("a reply the window sent could not be read: {why}")),
        }
    }

    fn moved(&self, number: u32, moved: serde_json::Value) {
        if self.board.moved(number, moved)
            && let Some(decider) = self.decider.get()
        {
            decider.moved(number);
        }
    }

    fn board(&self) -> Result<serde_json::Value, String> {
        self.board.whole()
    }

    /// The window went: what waits for its reply is let go of, and the board kept here hears
    /// each report among it (#2006).
    fn no_window(&self) {
        self.relaying.let_go();
        self.board.window_went();
        if let Some(decider) = self.decider.get() {
            decider.no_window();
        }
    }

    fn decides_with(&self, decider: Arc<dyn purlis_host::Decider>) {
        let board = self.board.clone();
        decider.given_board(Arc::new(move || {
            serde_json::to_value(board.board().kept()).unwrap_or_default()
        }));
        // Weakly: what holds the asks reads the decider.
        let holds = Arc::downgrade(&self.holds);
        decider.given_asks(Arc::new(move |chat| {
            holds.upgrade().is_some_and(|holds| holds.waits(chat))
        }));
        let _ = self.decider.set(decider);
    }

    fn starts_nothing(&self, number: u32) -> Option<String> {
        match self.decider.get() {
            Some(decider) => decider.starts_nothing(number),
            None => Some(purlis_host::NOT_KNOWN_TO_START.to_owned()),
        }
    }

    fn started_for(&self, asker: u32, number: u32, program: &str) -> Option<String> {
        match self.decider.get() {
            Some(decider) => decider.started_for(asker, number, program),
            None => Some(purlis_host::NOT_KNOWN_TO_START.to_owned()),
        }
    }

    fn home_notes(&self, link: u64, facts: &serde_json::Value) {
        if let Some(decider) = self.decider.get() {
            decider.notes_presses(link, facts);
        }
    }

    fn home_told(&self, link: u64, facts: serde_json::Value) -> Result<serde_json::Value, String> {
        self.holds
            .telling(|decider| decider.told(link, facts))
            .unwrap_or(Ok(serde_json::Value::Null))
    }

    fn home_takes_masks(&self, link: u64, part: &str) -> Result<(), String> {
        self.holds
            .telling(|decider| decider.takes_masks(link, part))
            .unwrap_or_else(|| Err("this host takes no masks".to_owned()))
    }

    fn home_gives_masks(&self, link: u64, list: &str, at: usize) -> Result<String, String> {
        self.holds
            .telling(|decider| decider.gives_masks(link, list, at))
            .unwrap_or_else(|| Err("this host has no masks to give".to_owned()))
    }

    fn asks(&self) -> Vec<purlis_session_protocol::asks::AskShown> {
        self.holds.shown()
    }

    fn asks_moved_tells(&self, moved: purlis_host::AsksMoved) {
        self.holds.moved_tells(moved);
    }

    fn answer_ask(
        &self,
        answer: &purlis_session_protocol::asks::AnswerToCarry,
    ) -> purlis_session_protocol::asks::AskOutcome {
        self.holds.answer(answer)
    }

    /// A window holds the project: the logins and undeclared runs that waited for one are
    /// handed on to it now (#10009).
    fn window_holds(&self, _link: u64) {
        self.holds.may_have_moved();
        self.relaying.a_window_holds();
    }

    fn link_let_go(&self, _link: u64) {
        self.holds.may_have_moved();
    }

    fn link_takes(&self, link: u64) {
        if let Some(decider) = self.decider.get() {
            decider.held_by(link);
        }
    }

    fn link_leaves(&self, link: u64) {
        if let Some(decider) = self.decider.get() {
            decider.let_go_by(link);
        }
    }

    /// Each slot a chat's server dials in on goes only to a window the host links now.
    fn windows_linked(&self, is_one: Arc<dyn Fn(u32) -> bool + Send + Sync + 'static>) {
        self.relaying.handing_slots_only_to(is_one);
    }

    fn ended_with_no_window(&self, number: u32, exit: &session::Exit) {
        self.board.ended(number, exit);
        if let Some(decider) = self.decider.get() {
            decider.moved(number);
            let board = serde_json::to_value(self.board.board().kept()).unwrap_or_default();
            decider.ended_with_no_window(number, board);
        }
    }

    /// Under this host's own idle check, read off the board kept here while it is held (#5427).
    fn undo_turn(
        &self,
        turn: &purlis_host::TurnToUndo,
    ) -> Result<session::Answer, session::Refusal> {
        let Some(turns) = &self.turns else {
            return Err(session::Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host records no turns of its chats, so it has none to undo".into(),
                data: None,
            });
        };
        turns.undo(&self.board.board(), turn)
    }
}

/// The channel stops: every line still waiting on the window is let go of, then the socket, and
/// the build slots forget the project it was listed under.
impl Drop for HookChannel {
    fn drop(&mut self) {
        self.relaying.let_go();
        self.holds.let_go();
        #[cfg(unix)]
        self.relaying.stops_slotting();
        if let Some((sharing, house)) = &self.sharing {
            sharing.house_went(*house);
        }
        drop(
            self.reading
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

/// **The forge route a chat's start wired into `env`** (#9923), what a network git its host
/// runs for it goes through ([`crate::forgewire::this_chats_git_route`]), with this binary as
/// the helper git starts, which answers the sentinel. `None` where `env` carries no route; the
/// sentence where it carries one git cannot use. **A chat purlis's own wrap runs** (every
/// sandboxed chat on a Linux runner) starts with its environment carried under the wrap's names
/// (#2460): the route is read from what the wrap carries for it (#10019).
fn route_in(
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Option<Result<crate::worktree::git::NetworkRoute, String>> {
    let carried = purlis_linux_sandbox::carried::read(env.iter().cloned()).ok();
    let env = carried.as_deref().unwrap_or(env);
    // The last setting of a name wins, as it does for the program started with them.
    let var = |name: &str| {
        env.iter()
            .rev()
            .find(|(key, _)| key == name)
            .and_then(|(_, value)| value.to_str().map(str::to_owned))
    };
    match std::env::current_exe() {
        Ok(exe) => crate::forgewire::this_chats_git_route(&var, &exe)
            .map(|routed| routed.map_err(|why| why.to_string())),
        Err(why) => var(crate::forge::gitcredential::SENTINEL_ENV).map(|_| Err(why.to_string())),
    }
}

#[cfg(all(test, unix))]
mod stops_tests;
#[cfg(test)]
mod tests;
