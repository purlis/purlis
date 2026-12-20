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
//! **It keeps the project's kept board** (#2194, [`KeptBoard`]), which outlives the window.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::session;

use crate::eventlog::{Entry, Recorder};
use crate::files::Reader;
use crate::hookwire::relay::{Keeping, Relaying};
use crate::state::kept::ByTheRecord;

mod record;
pub use record::{how_its_run_ended, its_run_ends, its_run_hibernates};
mod turns;
pub use turns::HostedTurns;

/// One line in the host's log: the window keeps what its own host says, and `purlis serve` says
/// it on its standard error.
fn host_says(line: &str) {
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
) -> impl FnMut(crate::hookwire::spool::Drained) -> std::io::Result<()> + 'a {
    move |item| {
        let (event, durable) = {
            let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
            (log.spooled(root, item), log.durable())
        };
        durable.through(event?.seq)
    }
}

/// **Drains the hook spool beside `socket`, of the project at `root`, into `log`, as the project
/// is held**: by the window, or by the session host as it first holds the project (#2003),
/// whichever writes the event log. With no log, the keys of the chats the reopen record does not
/// bring back are dropped, unless their spools still hold a line.
pub fn drain_at_open(socket: &Path, root: &Path, log: Option<&Mutex<Recorder>>) {
    let dir = crate::hookwire::spool::dir_for(socket);
    let record = crate::reopen::path(root)
        .is_file()
        .then(|| crate::reopen::read_or_refusal(root).ok())
        .flatten();
    let chats = record.map(|record| record.chats).unwrap_or_default();
    // The numbers of the chats this open brings back.
    let back: Vec<u32> = chats.iter().filter_map(|chat| chat.number).collect();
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
    let durable = log.durable();
    let drained = crate::hookwire::spool::drain_at_open(&dir, &back, &mut |item| {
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
        Some(log) => spool::end_chat(&dir, chat, &mut into_the_log(log, root)),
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
/// runs, where it holds a line ([`watching_spools`]).
pub fn drain_while_running(dir: &Path, root: &Path, log: &Mutex<Recorder>, chat: u32) {
    use crate::hookwire::spool;
    if !spool::holds_lines(dir, chat) {
        return;
    }
    if let Err(why) = spool::drain_running(dir, chat, &mut into_the_log(log, root)) {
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
    /// project's reopen record for a line that can end a turn, and for no other.
    fn hear_with_no_window(&self, heard: &crate::hookwire::relay::Heard) {
        use crate::hookwire::relay::Heard;
        let asks_the_record = matches!(
            heard,
            Heard::Report(report) if crate::state::kept::ends_or_nudges_a_turn(report)
        );
        let record = asks_the_record.then(|| self.record()).flatten();
        let here = self.here().clone();
        let runs_here = |number: u32| here.contains(&number);
        let by = record.as_ref().map(|record| ByTheRecord {
            record,
            runs_here: &runs_here,
        });
        self.board()
            .hear_by(heard, jiff::Timestamp::now().as_second(), by.as_ref());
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
    pub fn window_went(&self) {
        self.settle();
    }

    /// What hands each line on through `hand_on`, the board moved by one no window took.
    pub fn handing_on(&self, hand_on: purlis_host::HandOn) -> crate::hookwire::relay::HandOn {
        let kept = self.clone();
        Box::new(move |id, heard| {
            let told = serde_json::to_value(heard).is_ok_and(|line| hand_on(id, line));
            if !told {
                kept.hear_with_no_window(heard);
            }
            told
        })
    }

    /// The window made `moved` of chat `number` on its own board: whether this host read it.
    /// One it cannot read moves nothing, and is said in the log.
    pub fn moved(&self, number: u32, moved: serde_json::Value) -> bool {
        match serde_json::from_value::<crate::state::Move>(moved) {
            Ok(moved) => {
                self.board().make(number, moved);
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
    /// window took is.
    fn unheard(&self, heard: &crate::hookwire::relay::Heard) {
        self.hear_with_no_window(heard);
    }

    /// Chat `number`'s program ended, `exit`, with no window there to say so. **Each end of turn
    /// held here that waited on it, and on nothing else now, is the person's** (#2244): a task
    /// that ends is the last thing the chats above it may have waited on, and a chat that ends is
    /// what its tasks' turns waited on.
    pub fn ended(&self, number: u32, exit: &session::Exit) {
        let code = match exit {
            session::Exit::Code(code) => i32::try_from(*code).ok(),
            // A signal leaves no code behind, and it is not a clean end.
            session::Exit::Signal(_) => None,
        };
        self.board().exited(number, code);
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
    /// The machine's build slots, one pool for every project this host holds (#9561).
    #[cfg(unix)]
    build_slots: crate::buildslots::Slots,
}

impl HookChannels {
    /// Each held project's hook channel, recording in `log`.
    pub fn keeping(log: EventLog) -> HookChannels {
        HookChannels {
            log,
            spools_after: A_SPOOL_IS_LOOKED_AT_AFTER,
            carries_messages: false,
            records_turns: None,
            #[cfg(unix)]
            build_slots: crate::buildslots::Slots::of_this_machine(),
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
    fn open(
        &self,
        project: &str,
        path: &Path,
        hand_on: purlis_host::HandOn,
    ) -> Result<Option<Arc<dyn purlis_host::Channel>>, String> {
        let at = socket_for(Some(path));
        let listener = crate::hookwire::Listener::bind(&at.within, &at.socket)
            .map_err(|why| format!("its hook socket at {} ({why})", at.socket.display()))?;
        let socket = listener.path().to_path_buf();
        // What its chats' hooks spooled while nobody took their lines, before a chat is started
        // here and issued a token (FD-30), as the window drains it as it binds the socket.
        let log = self.log.clone();
        drain_at_open(&socket, path, log.recorder().as_deref());
        let tokens = listener.tokens();
        let board = KeptBoard::of_project_at(path);
        // A chat's spool drained while it runs (#952), set off by its lines.
        let spooled = {
            let (dir, root, log) = (
                crate::hookwire::spool::dir_for(&socket),
                path.to_path_buf(),
                log.clone(),
            );
            watching_spools(self.spools_after, move |chat| {
                if let Some(recorder) = log.recorder() {
                    drain_while_running(&dir, &root, &recorder, chat);
                }
            })
        };
        let turns = self
            .records_turns
            .clone()
            .map(|reader| Arc::new(HostedTurns::new(path.to_path_buf(), reader)));
        let begun = Arc::new(TurnsBegun::default());
        let relaying = Relaying::keeping(
            board.handing_on(hand_on),
            Keeping {
                record: hook_lines_recorded(log.clone(), path),
                heard_from: {
                    let turns = turns.clone();
                    let begun = Arc::clone(&begun);
                    Box::new(move |chat, heard| {
                        spooled.heard_from(chat);
                        begun.heard(chat, heard);
                        if let Some(turns) = &turns {
                            turns.heard(chat, heard);
                        }
                    })
                },
                unheard: {
                    let board = board.clone();
                    Box::new(move |heard| board.unheard(heard))
                },
            },
        );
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
        let reading = listener.hear(relaying.hearing(Arc::clone(&tokens)));
        Ok(Some(Arc::new(HookChannel {
            socket,
            root: path.to_path_buf(),
            log,
            tokens,
            relaying,
            board,
            turns,
            begun,
            reading: Mutex::new(Some(reading)),
        })))
    }

    #[cfg(unix)]
    fn build_slots(&self) -> Option<purlis_session_protocol::session::BuildSlots> {
        Some(crate::buildslots::listed(&self.build_slots))
    }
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

impl purlis_host::Channel for HookChannel {
    fn report_to(&self, number: u32) -> Result<session::Reporting, String> {
        let token = self.tokens.issue(number).map_err(|why| why.to_string())?;
        Ok(session::Reporting {
            socket: self.socket.display().to_string(),
            token: token.expose().to_owned(),
        })
    }

    fn bind(&self, number: u32, pid: u32) {
        self.board.runs_here(number);
        match crate::hookwire::Program::of(pid) {
            Some(program) => self.tokens.bind(number, program),
            None => host_says(&format!(
                "chat {number}'s program (pid {pid}) could not be confirmed as it started, so \
                 none of its lines will be read until it is restarted"
            )),
        }
    }

    fn ended(&self, number: u32, pid: u32) {
        // A token the operator minted for it goes as it ends, window or no window (#4207, #3808):
        // not where the chat has started again under this number since.
        if self.tokens.program_ended(number, pid) {
            self.board.runs_here_no_more(number);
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
        self.board.runs_here_no_more(number);
        self.relaying.commits_nowhere(number);
        self.tokens.forget(number);
        self.begun.forget(number);
        // Its turns' refs go with it (#5427).
        if let Some(turns) = &self.turns {
            turns.removed(number);
        }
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

    fn turns_begun(&self, number: u32) -> Option<u64> {
        self.begun.of(number)
    }

    fn replied(&self, id: u64, reply: serde_json::Value) {
        match serde_json::from_value(reply) {
            Ok(replied) => self.relaying.replied(id, replied),
            Err(why) => host_says(&format!("a reply the window sent could not be read: {why}")),
        }
    }

    fn moved(&self, number: u32, moved: serde_json::Value) {
        self.board.moved(number, moved);
    }

    fn board(&self) -> Result<serde_json::Value, String> {
        self.board.whole()
    }

    /// The window went: what waits for its reply is let go of, and the board kept here hears
    /// each report among it (#2006).
    fn no_window(&self) {
        self.relaying.let_go();
        self.board.window_went();
    }

    /// A window holds the project: the logins and undeclared runs that waited for one are
    /// handed on to it now (#10009).
    fn window_holds(&self) {
        self.relaying.a_window_holds();
    }

    /// Each slot a chat's server dials in on goes only to a window the host links now.
    fn windows_linked(&self, is_one: Arc<dyn Fn(u32) -> bool + Send + Sync + 'static>) {
        self.relaying.handing_slots_only_to(is_one);
    }

    fn ended_with_no_window(&self, number: u32, exit: &session::Exit) {
        self.board.ended(number, exit);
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
        #[cfg(unix)]
        self.relaying.stops_slotting();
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

#[cfg(test)]
mod tests;
