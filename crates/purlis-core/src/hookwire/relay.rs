// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The hook channel, heard in the session host and answered in the window** (#2000).
//!
//! With chats in the session host, the host owns each held project's hook socket and its chats'
//! tokens: it binds the socket, issues each chat its token as it starts the chat, records the
//! chat's program, and admits every line exactly as the window did, with the same
//! [`super::Listener`] and the same checks (the token, the process that sent it, each framed ask
//! again). The host is the chat's ancestor, so a hook that asks for a permission admits it
//! (`purlis_same_user::admit_host`), as it admitted the window.
//!
//! What a line moves (the board, Needs you, the asks, a dispatch) is still the window's to
//! decide, so the host hands each admitted line on to the window ([`Relaying`]), and the window
//! hears it with the very [`Hearing`] it listened with before ([`Heeding`]); the reply comes
//! back the same way and is written on the hook's connection. A line carries no token past the
//! listener ([`super::read_delivered`] takes it off), so none crosses to the window.
//!
//! **The host writes the event log; the window decides what a line moves** (#2003). A report, a
//! tool call and a refused commit are recorded in the event log, which the host alone writes
//! while chats run in it. The window hears each with its own hearing, and what that hearing
//! would have written (with what the board made of the line) is carried back with its reply
//! ([`carry`], [`Replied::Record`]); the host writes it on the thread that heard the line, so a
//! line its hook also spooled, and the host's drain recorded first, is recorded once (#952).
//!
//! **Each kind keeps its shape.** A report, a tool call and a refused commit are answered once
//! the window has taken them and the host has recorded them durably, or not, within a hook's
//! wait ([`A_RELAYED_LINE_IS_TAKEN_WITHIN`]);
//! an ask waits for its answer as long as the window takes, and the window is told when its
//! asker hangs up ([`Heard::AskerGone`]), and, where its asker reads such lines, tells the host
//! each time the work shows life ([`Replied::Alive`], #4161); a permission ask is held in the window until it is
//! answered there, its hook goes away or its deadline passes; a brokered `secret exec` runs in
//! the window, its asker's input handed one way and its frames the other. A line nobody is there
//! to hear, because no window holds the project, is answered as an app with nothing to answer
//! it would answer.
//!
//! **A browser login asked while nobody is there waits for the window** (#2050, spec #2041
//! story 14): on a runner whose desktop is away, `browser_login` is answered at once in words
//! that say the person is asked once they are back and the chat should carry on, and the ask is
//! kept, in memory, at most [`MOST_WAITING`], at most [`MOST_WAITING_FOR_A_CHAT`]
//! of one chat's, each chat's login once, for at most [`A_HANDED_LINE_WAITS_AT_MOST`]. As soon as a
//! window hears this host's lines again, each is handed on to it once, marked as one that
//! waited, so the window asks the person about it afresh whatever it was answered before; what
//! it came to is said to that chat at the start of its next browser call. One whose chat has
//! gone is let go of. No value is kept here: what waits is the login's name.
//!
//! **So does a run of an undeclared program refused while nobody is there** (#10009): the run is
//! refused at once as ever, and what the window shows of it ([`UndeclaredProgram`], names alone)
//! is kept in memory, the newest of each chat's in place of the one before, for at most
//! [`MOST_WAITING`] chats and only where each name is within [`UNDECLARED_NAME_KEPT_AT_MOST`],
//! and handed on once, with the logins, as soon as a window holds the project again
//! ([`Relaying::a_window_holds`]) or hears this host's next line. One whose chat has gone is let go of. It waits for no time limit: the line it shows
//! holds while the chat runs.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use super::permission::{Left, PermissionAsked, Waiting};
use super::{
    Answer, Ask, BrowseAsk, Browsing, ChatTokens, CommitAsk, CommitMade, CommitRefused, Doing,
    GitAsk, GitWork, HarnessReason, Hearing, MemoryEnded, PromptHeardLate, Report, SandboxBlocked,
    SessionSaved, StartedByHand, ToolCall, Touching, TurnOutput, UndeclaredProgram, UpdateStep,
};
use crate::eventlog::Entry;
use crate::harness::model::Choice;
use crate::secrets::brokered;

/// One line the host's hook channel admitted, as it is handed on to the window, or word of what
/// became of one handed on before.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// A [`Report`]: replied [`Replied::Taken`] once the window has recorded it.
    Report(Report),
    /// An [`Ask`], on the hook connection numbered `connection`: replied [`Replied::Answer`].
    Ask {
        connection: u64,
        ask: Ask,
        /// Whether the host reads [`Replied::Alive`] for it: its asker holds a pulse (#4161). An
        /// older host never says so, so an older host is never sent a reply it cannot read.
        #[serde(default)]
        alive: bool,
        /// Whether the host reads [`Replied::Waiting`] for it too (#10527). Unsaid by an older
        /// host, which is sent [`Replied::Alive`] in its place.
        #[serde(default)]
        tells: bool,
        /// The home of the chat, where it masks the value `ask` tells already, by when it began
        /// ([`Decision::KeptHere`], #10619). Unsaid by an older host, which keeps none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kept_at_home: Option<u64>,
    },
    /// A [`StartedByHand`]. Nothing is replied.
    StartedByHand(StartedByHand),
    /// A [`SessionSaved`]. Nothing is replied.
    Saved(SessionSaved),
    /// A [`CommitRefused`]: replied as a report is.
    Refused(CommitRefused),
    /// A [`ToolCall`]: replied as a report is.
    Tool(ToolCall),
    /// A [`Touching`]. Nothing is replied.
    Touching(Touching),
    /// A [`SandboxBlocked`]. Nothing is replied.
    Blocked(SandboxBlocked),
    /// A [`Doing`]. Nothing is replied.
    Doing(Doing),
    /// A [`TurnOutput`]. Nothing is replied.
    Output(TurnOutput),
    /// A [`HarnessReason`]. Nothing is replied.
    Reason(HarnessReason),
    /// A [`CommitMade`], said by the host that made it (#9796). Nothing is replied. A window
    /// older than it drops a kind it does not know, and fetches as the chat ends.
    Committed(CommitMade),
    /// An [`UndeclaredProgram`], said by a runner's host as it refuses the run (#9736). Nothing
    /// is replied. A window older than it drops a kind it does not know, and shows nothing, as
    /// before.
    Undeclared(UndeclaredProgram),
    /// A [`super::ValueUntaken`] (#10619). Nothing is replied. A window older than it drops a kind
    /// it does not know, and hears of the chat as it next tells its home, as before.
    ValueUntaken(super::ValueUntaken),
    /// A [`MemoryEnded`], said by a runner's host (#10429). Nothing is replied, and a window older
    /// than it drops it.
    MemoryEnded(MemoryEnded),
    /// A [`PromptHeardLate`], said by the host that drained it (#10601). Nothing is replied. A
    /// window older than it drops it, and its copy of the prompt stays not known, as before.
    PromptLate(PromptHeardLate),
    /// A [`PermissionAsked`]: replied [`Replied::Held`] or [`Replied::NotHeld`], and once
    /// held, [`Replied::Chosen`] or [`Replied::Ended`].
    Permission(PermissionAsked),
    /// The permission ask handed on as `of` ended in the host unanswered: its hook went away
    /// (`closed`) or its deadline passed.
    Left { of: u64, closed: bool },
    /// The asker on hook connection `connection` hung up while its ask was being answered.
    AskerGone { connection: u64 },
    /// A brokered `secret exec`: replied [`Replied::Wrote`] for what the command's frames say,
    /// then [`Replied::Ended`].
    SecretExec(brokered::Ask),
    /// One line of the asker's input to the `secret exec` handed on as `of`.
    Input { of: u64, line: String },
    /// The asker's input to the `secret exec` handed on as `of` has ended.
    InputEnded { of: u64 },
}

impl Heard {
    /// The chat the line says it comes from, where it names one: a line about a line handed on
    /// before (`Left`, `Input`, `InputEnded`) or a hook connection (`AskerGone`) names none.
    pub fn chat(&self) -> Option<u32> {
        match self {
            Heard::Report(report) => Some(report.chat),
            Heard::Ask { ask, .. } => Some(ask.chat()),
            Heard::StartedByHand(notice) => Some(notice.chat),
            Heard::Saved(saved) => Some(saved.chat),
            Heard::Refused(refused) => Some(refused.chat),
            Heard::Tool(call) => Some(call.chat),
            Heard::Touching(touching) => Some(touching.chat),
            Heard::Blocked(blocked) => Some(blocked.chat),
            Heard::Doing(doing) => Some(doing.chat),
            Heard::Output(output) => Some(output.chat),
            Heard::Reason(said) => Some(said.chat),
            Heard::Committed(made) => Some(made.chat),
            Heard::Undeclared(asked) => Some(asked.chat),
            Heard::ValueUntaken(untaken) => Some(untaken.chat),
            Heard::MemoryEnded(ended) => Some(ended.chat),
            Heard::PromptLate(late) => Some(late.chat),
            Heard::Permission(asked) => Some(asked.chat),
            Heard::SecretExec(ask) => Some(ask.chat),
            Heard::Left { .. }
            | Heard::AskerGone { .. }
            | Heard::Input { .. }
            | Heard::InputEnded { .. } => None,
        }
    }

    /// **Refuses the line, replying through `reply`** as each kind is refused, for `why`: a
    /// report, a tool call or a refused commit is not taken, an ask is answered no, a permission
    /// ask is not held, and a `secret exec` ends; nothing is replied to the rest.
    pub fn refuse(&self, reply: &Reply, why: &str) {
        match self {
            Heard::Report(_) | Heard::Refused(_) | Heard::Tool(_) => {
                reply(Replied::NotTaken {
                    why: why.to_owned(),
                });
            }
            Heard::Ask { .. } => reply(Replied::Answer(Answer::No {
                why: why.to_owned(),
            })),
            Heard::Permission(_) => reply(Replied::NotHeld),
            Heard::SecretExec(_) => reply(Replied::Ended),
            _ => {}
        }
    }
}

/// What the window replies to a line handed on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Replied {
    /// A report, a tool call or a refused commit is taken, with nothing for the host to record.
    Taken,
    /// A report, a tool call or a refused commit is taken, and this is what the host records of
    /// it in the event log (#2003): what the window's hearing would have written itself.
    Record(Entry),
    /// A report, a tool call or a refused commit is taken, and this is what the host records of
    /// it, naming no project (1.40, #3400): what the window sends a host that said it records a
    /// line under the project as it holds it ([`Replied::without_path`]).
    Line(LineRecord),
    /// It is not, for `why`: its hook spools it where it may.
    NotTaken { why: String },
    /// An ask's answer.
    Answer(Answer),
    /// The ask is still being worked on, and shows life: sent only for an ask handed on saying
    /// its host reads this ([`Heard::Ask`]'s `alive`), before its [`Replied::Answer`] (#4161).
    Alive,
    /// [`Replied::Alive`], and why the ask waits, for its asker to print: sent only for an ask
    /// handed on saying its host reads this ([`Heard::Ask`]'s `tells`) (#10527).
    Waiting { said: String },
    /// A permission ask is held, for at most `until_ms`.
    Held { until_ms: u64 },
    /// A permission ask is not held: the harness's own prompt decides.
    NotHeld,
    /// A held permission ask was answered with this option.
    Chosen(Choice),
    /// What a `secret exec`'s command wrote to its asker, as it wrote it.
    Wrote { text: String },
    /// A held permission ask will not be answered, or a `secret exec` has ended.
    Ended,
    /// **The values of a `secret exec` its chat's own host runs** (#2047, ADR 0078 §7): sent by
    /// the window, after its gate, for a runner chat's declared tool the runner's host said it
    /// runs ([`brokered::Ask::runs_as`]). The host runs it itself on them, for that one run,
    /// and keeps none. Its `Debug` names the keys alone.
    Handed(brokered::Handed),
}

/// **What the window sends back to record of a hook line, naming no project** (1.40, #3400): an
/// [`Entry::Report`], [`Entry::Tool`] or [`Entry::Refused`] without its `plane`. The host that
/// heard the line records it under the project as it holds it, so where the window keeps the
/// project never crosses to it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "entry", rename_all = "snake_case")]
pub enum LineRecord {
    /// [`Entry::Report`]'s.
    Report {
        report: super::Report,
        followed: crate::eventlog::Followed,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        begun: Option<String>,
    },
    /// [`Entry::Tool`]'s.
    Tool { call: super::ToolCall },
    /// [`Entry::Refused`]'s.
    Refused { chat: u32 },
}

impl LineRecord {
    /// The entry it is, of the project at `plane`.
    pub fn at(self, plane: std::path::PathBuf) -> Entry {
        match self {
            LineRecord::Report {
                report,
                followed,
                begun,
            } => Entry::Report {
                plane,
                report,
                followed,
                begun,
            },
            LineRecord::Tool { call } => Entry::Tool { plane, call },
            LineRecord::Refused { chat } => Entry::Refused { plane, chat },
        }
    }
}

impl Replied {
    /// **The reply as a host that records a line under the project as it holds it is sent it**
    /// (1.40, #3400): a hook line's record names no project ([`Replied::Line`]). Any other reply
    /// is sent as it is.
    pub fn without_path(self) -> Replied {
        match self {
            Replied::Record(Entry::Report {
                report,
                followed,
                begun,
                ..
            }) => Replied::Line(LineRecord::Report {
                report,
                followed,
                begun,
            }),
            Replied::Record(Entry::Tool { call, .. }) => Replied::Line(LineRecord::Tool { call }),
            Replied::Record(Entry::Refused { chat, .. }) => {
                Replied::Line(LineRecord::Refused { chat })
            }
            other => other,
        }
    }
}

/// How long the host waits for the window to take a report, a tool call or a refused commit,
/// and to say whether it holds a permission ask: inside a hook's own wait for its answer, so a
/// window that does not answer in time leaves the hook time to spool its line.
pub const A_RELAYED_LINE_IS_TAKEN_WITHIN: Duration = Duration::from_millis(1500);

/// How often an ask's asker is looked at for having hung up while the window answers it.
const AN_ASKER_IS_LOOKED_AT_EVERY: Duration = Duration::from_millis(100);

/// What a line nobody is there to hear is answered with.
pub const NOBODY_HEARS: &str = "purlis's window is not there to take this";

/// The most lines that wait for the window at once, browser logins (#2050) and `secret exec`s
/// (#2047) together.
///
/// This bound, [`MOST_WAITING_FOR_A_CHAT`] and `MOST_TOLD` are purlis's own, the same on
/// every runner, and never a pool's settings (D-2050-14): they hold the memory a runner's host
/// keeps for what waits (names alone, never a value) and keep one chat from crowding out
/// another's, the same for a browser login as for a `secret exec`. A team tunes how its runners
/// behave, not how much the host remembers for an absent desktop.
pub const MOST_WAITING: usize = 16;

/// The most of them one chat's: no chat crowds out another's.
pub const MOST_WAITING_FOR_A_CHAT: usize = 4;

/// **How long a line handed on waits for the person** (#2050, #2047): a browser login or a
/// `secret exec` asked longer ago is let go of, and its chat told so, rather than raised when the
/// person comes back hours later; and a runner chat's command waits no longer for their answer.
pub const A_HANDED_LINE_WAITS_AT_MOST: Duration = Duration::from_secs(15 * 60);

/// [`A_HANDED_LINE_WAITS_AT_MOST`] in words, for what a chat is told.
pub fn waits_at_most_said() -> String {
    let minutes = A_HANDED_LINE_WAITS_AT_MOST.as_secs() / 60;
    format!("{minutes} minutes")
}

/// How long a login that waited, handed on, waits for the window to answer it: its Ask raised.
pub const A_WAITED_LOGIN_IS_ANSWERED_WITHIN: Duration = Duration::from_secs(60);

/// The most things one chat's next browser call is told of logins that waited, and the most
/// chats told.
const MOST_TOLD: usize = 8;

/// What a chat is told of its browser login `login`, asked while nobody is there (#2050).
pub fn login_waits_said(login: &str) -> String {
    format!(
        "the person's desktop is not connected, so purlis did not log in with {login}: if they \
         are back within {within} they are asked about it, and nothing is filled unless they \
         allow it. Go on with what needs no login; a later browser call says how it went",
        within = waits_at_most_said()
    )
}

/// What a chat's next browser call says first of its login `login` that waited, which came to
/// `outcome` once a window heard it.
fn waited_said(login: &str, outcome: &str) -> String {
    format!(
        "while the person was away, this chat asked purlis to log in with {login}; now they are \
         back: {outcome}"
    )
}

/// What a chat is told of its login `login` that waited longer than [`A_HANDED_LINE_WAITS_AT_MOST`].
fn waited_too_long_said(login: &str) -> String {
    format!(
        "the person was not back within {within} of this chat asking purlis to log in with \
         {login}, so the login was let go of and nothing was filled: call browser_login again \
         if it is still needed",
        within = waits_at_most_said()
    )
}

/// What a chat is told of its login `login` that waited, where the window went before it answered.
fn waited_unanswered_said(login: &str) -> String {
    format!(
        "the person's desktop went again before it answered this chat's login with {login}, and \
         nothing was filled: call browser_login again if it is still needed"
    )
}

/// What a chat is told of a login refused because too many wait.
fn too_many_wait_said(login: &str) -> String {
    format!(
        "the person's desktop is not connected, and too many logins wait for them already, so \
         purlis did not log in with {login} and keeps nothing of it: go on with what needs no \
         login, and ask again once they are back"
    )
}

/// One browser login that waits for the window: the hook connection it came on, the call, and
/// when it began to wait.
struct LoginWaits {
    connection: u64,
    browse: BrowseAsk,
    since: Instant,
}

/// What hands a line on to the window, numbered: `false` when nothing holds the project to hear
/// it.
pub type HandOn = Box<dyn Fn(u64, &Heard) -> bool + Send + Sync + 'static>;

/// Whether process `pid` is a window the host links now.
pub type IsAWindow = std::sync::Arc<dyn Fn(u32) -> bool + Send + Sync + 'static>;

/// A chat composed here in a branch folder (#9608).
#[derive(Debug, Clone)]
struct InAFolder {
    folder: std::path::PathBuf,
    persona: Option<String>,
    chat: Option<String>,
    /// How it started, as its start said ([`Relaying::started_as`]).
    how: HowItStarted,
}

/// **How a chat this host composed in a branch folder started** (#9923): what the git this host
/// runs for it takes from its start, rather than from this machine or its project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HowItStarted {
    /// The chat's own forge route, as its start wired it: what a network git this host runs for
    /// it goes through (ADR 0128). `None` where its start wired none, which refuses every
    /// update here for it as the app refuses one on the person's machine; the sentence where
    /// it wired one git cannot use, which refuses it too.
    pub route: Option<Result<crate::worktree::git::NetworkRoute, String>>,
    /// The person's commit name and email its start carried: what a commit the update writes
    /// is made as, as the app's git for a chat on the person's machine commits as the operator.
    pub name: Option<String>,
    pub email: Option<String>,
    /// Whether this host confined it: then it is judged as sandboxed whatever the project says.
    pub confined: bool,
}

/// What a push's answer that is neither said nor refused is told as: never the answer's own form.
const ODD_ANSWER: &str =
    "purlis got an answer to this push that a push does not give, so it was not pushed";

/// **One answer of a push this host could not make and the window's** (#10175): why the runner
/// did not push, as a warning, then what the window said, whose status it takes.
fn handed_home(here: Answer, home: Answer) -> Answer {
    use crate::repocmd::Say;
    let mut lines = match here {
        Answer::Said { lines, .. } => lines,
        Answer::No { why } => vec![Say::Warn(why.into())],
        _ => vec![Say::Warn(ODD_ANSWER.into())],
    };
    lines.push(Say::Info(
        "This runner did not push it, so purlis asked your machine to push the branch as it \
         fetched it from here"
            .into(),
    ));
    let code = match home {
        Answer::Said { lines: said, code } => {
            lines.extend(said);
            code
        }
        Answer::No { why } => {
            lines.push(Say::Fail(why.into()));
            1
        }
        _ => {
            lines.push(Say::Fail(ODD_ANSWER.into()));
            1
        }
    };
    Answer::Said { lines, code }
}

/// **What a commit made here says of its signing, as made on the pool's runner** (#9924): the
/// core's line for a commit made unsigned names the person's own machine, where a key may be set
/// up; a runner never signs, so the line names where the commit was made instead.
fn made_on_a_runner(lines: &mut [crate::repocmd::Say]) {
    use crate::gitbroker::commit::{UNSIGNED, UNSIGNED_ON_A_RUNNER};
    use crate::repocmd::Say;
    let unsigned = crate::tui::Markup::from(UNSIGNED);
    for line in lines {
        if matches!(line, Say::Info(said) if said.as_str() == unsigned.as_str()) {
            *line = Say::Info(UNSIGNED_ON_A_RUNNER.into());
        }
    }
}

/// **The host's half**: hands every line its hook channel admits on to the window, and gives
/// the hook what the window replied ([`Relaying::hearing`]).
pub struct Relaying {
    hand_on: HandOn,
    /// The chats composed here in a branch folder (#9608), whose commits are made here.
    folders: Mutex<HashMap<u32, InAFolder>>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Awaiting>>,
    /// Where what the window carries back is recorded, where this host keeps the event log.
    keeping: Option<Keeping>,
    /// The browser logins asked while nobody was there, oldest first (#2050).
    logins_waiting: Mutex<Vec<LoginWaits>>,
    /// What each chat's next browser call is told first: what its logins that waited came to.
    told: Mutex<HashMap<u32, Vec<String>>>,
    /// **The newest undeclared run of each chat refused while no window heard** (#10009), told
    /// to the window that hears this host again: one a chat, at most [`MOST_WAITING`] chats,
    /// names alone ([`Self::tell_undeclared`]).
    undeclared_waiting: Mutex<HashMap<u32, UndeclaredProgram>>,
    /// The last process of each chat ended for want of memory while no window heard (#10429), as
    /// [`Self::undeclared_waiting`] keeps a run.
    memory_ended_waiting: Mutex<HashMap<u32, MemoryEnded>>,
    /// How a runner's chats share its memory, and this channel's number there (#10429); none, and
    /// nothing is ended here.
    sharing_memory: Mutex<Option<(crate::runnermemory::Sharing, u64)>>,
    /// The channel's own tokens, which say whether a chat is still there.
    tokens: Mutex<Option<Arc<ChatTokens>>>,
    /// Where the project is on this machine, where this host composes its chats: what a `secret
    /// exec` of a chat composed here is run against when the window sends its values (#2047).
    root: Mutex<Option<std::path::PathBuf>>,
    /// How many lines of each chat's wait for the window, browser logins and `secret exec`s
    /// together ([`Self::admit`]).
    waiting_lines: Mutex<HashMap<u32, usize>>,
    /// What runs a `secret exec` here on the values the window sent: the brokered run, or a
    /// test's stand-in for it.
    runs_handed: hosted::RunsHanded,
    /// What a minting tool's run asks of the cluster first (#4207).
    in_cluster: hosted::InCluster,
    /// How soon each chat's tool asks the cluster again, once refused (#4332).
    port_paced: hosted::Paced,
    /// How soon each chat's tool asks the window again, once both have refused it (#4332).
    asks_paced: hosted::Paced,
    /// Each chat's tool's run that is asking now: the others started with it wait (#4374).
    ask_turns: hosted::Turns,
    /// The window's socket each slot a chat's server dials in is handed on over (#3316), where
    /// it was told one; none, and every slot is refused.
    slots_to: Mutex<Option<std::path::PathBuf>>,
    /// Which processes are windows its host links now, which alone a slot is handed to; none
    /// told, and every slot is refused.
    windows: Mutex<Option<IsAWindow>>,
    /// What answers its chats' quick questions here (#10617); none, and each is the window's.
    decides: std::sync::OnceLock<Decides>,
    /// What is told as a line that may hand a chat a value goes on (#10619); none, and nobody is.
    value_goes: std::sync::OnceLock<ValueGoes>,
    /// What is told of a value no window said it keeps (#10619); none, and nobody is.
    value_untaken: std::sync::OnceLock<ValueUntaken>,
    /// What holds its chats' permission asks here where no window takes them (#10619); none, and
    /// each is left to its pane.
    holds: std::sync::OnceLock<Holds>,
    /// The queues of its chats' messages it carries to the window, where it does (#4804).
    carrying: carrying::Carrying,
    /// Whether a message waits to be carried once a window hears this host again.
    carry_waits: std::sync::atomic::AtomicBool,
    /// The host's build slots, shared by every project it holds, and this channel's number
    /// among them (#9561); none, and every `build_slot` line is told nothing pools here.
    #[cfg(unix)]
    build_slots: Mutex<Option<(crate::buildslots::Slots, u64)>>,
}

/// **The longest name an undeclared run waiting for a window keeps** (#10009), each of its
/// persona, program, vault and each value's variable, key and way of handing: past it the run is
/// not kept, so what one entry costs the host is bounded by this and not by a line's frame. The
/// window shows no line for a name a tool may not take, so nothing it would show is lost.
pub const UNDECLARED_NAME_KEPT_AT_MOST: usize = 256;

/// Whether `undeclared` is small enough to wait for a window: every name within
/// [`UNDECLARED_NAME_KEPT_AT_MOST`], and no more values than one tool is handed.
fn small_enough_to_keep(undeclared: &UndeclaredProgram) -> bool {
    let fits = |name: &str| name.len() <= UNDECLARED_NAME_KEPT_AT_MOST;
    fits(&undeclared.persona)
        && fits(&undeclared.program)
        && fits(&undeclared.vault)
        && undeclared.values.len() <= crate::sandbox::tools::MOST_VALUES
        && undeclared
            .values
            .iter()
            .all(|one| fits(&one.var) && fits(&one.key) && fits(&one.handed))
}

/// The number the next channel to take build slots is known by among them: chat numbers are
/// a project's own, so the pool tells chats apart by channel and number (#9561).
#[cfg(unix)]
static NEXT_HOUSE: AtomicU64 = AtomicU64::new(1);

/// What [`Keeping::heard_from`] is told: chat `chat` was heard from, with line `heard`.
pub type HeardFrom = Box<dyn Fn(u32, &Heard) + Send + Sync + 'static>;

/// What [`Keeping::unheard`] is told: line `heard`, handed on as `id`, went unheard.
pub type Unheard = Box<dyn Fn(u64, &Heard) + Send + Sync + 'static>;

/// **What the project's home makes of a chat's question** (#10617).
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// The answer, which no window is asked for.
    Answered(Answer),
    /// The answer where no window is there to give a better one.
    WithNoWindow(Answer),
    /// The window's to answer, and what the ask told is masked here from now on (#10619), by the home
    /// that began then, in milliseconds since 1970.
    KeptHere(u64),
}

/// What answers a chat's question in its home, told the hook connection it came on and whether its
/// asker still waits; none for one that is not its to answer, which is the window's.
pub type Decides =
    Box<dyn Fn(&Ask, u64, &dyn Fn() -> bool) -> Option<Decision> + Send + Sync + 'static>;

/// **Told as a line that may hand a chat a value is about to go to a window** (#10619). What it
/// answers is dropped before the line's answer goes back. It is told whether the line only waits
/// ([`crate::decider::word::only_waits`]).
pub type ValueGoes = Box<dyn Fn(bool) -> Option<Box<dyn ValueLine>> + Send + Sync + 'static>;

/// **Such a line, until its answer is about to go back**: then this is dropped.
pub trait ValueLine: Send {
    /// It is about to be handed to every window there is now.
    fn handed_on(&self);
    /// Some of its answer is about to go back, and more is to come.
    fn answers_some(&self);
    /// No window took it: it handed nothing over.
    fn nobody_took_it(self: Box<Self>);
}

/// Told each chat that read a value which no window said it keeps, with that value (#10619).
pub type ValueUntaken = Box<dyn Fn(u32, &str) + Send + Sync + 'static>;

/// No window took the line `value` is of.
fn nobody_took(value: Option<Box<dyn ValueLine>>) {
    if let Some(value) = value {
        value.nobody_took_it();
    }
}

/// **What the project's home makes of a permission ask no window took** (#10619).
pub enum HeldHere {
    /// The chat is not one the home holds: nobody is asked.
    NotItsChat,
    /// It is the home's, and its harness's own prompt decides in the pane.
    LeftToItsPane,
    /// It waits in the home for an answer.
    Held(Waiting),
}

/// **What holds the permission asks of a project's home** (#10619).
pub struct Holds {
    /// Holds one no window took.
    pub hold: Box<dyn Fn(PermissionAsked) -> HeldHere + Send + Sync + 'static>,
    /// A window took one: what the home still keeps of the same request goes.
    pub a_window_took: Box<dyn Fn(&PermissionAsked) + Send + Sync + 'static>,
}

/// **How the host keeps what its hook channel hears** (#2003): it writes the event log, and
/// looks at a chat's hook spool soon after one of its lines comes, as the window did.
pub struct Keeping {
    /// Writes one entry in the event log, durably: the hook is told its line is taken only once
    /// this answers `Ok`.
    pub record: Box<dyn Fn(Entry) -> io::Result<()> + Send + Sync + 'static>,
    /// Chat `chat` was heard from, with line `heard`: its spool is looked at soon after, and a
    /// runner's host records the boundary of its turn the line is (#5427).
    pub heard_from: HeardFrom,
    /// A report, a tool call or a refused commit was handed on, and the window it went to went
    /// before it replied ([`Relaying::let_go`]): the host's own board hears it, as it hears a
    /// line no window took (#2006). A window that is only slow is not this: it still moves its
    /// own board, and tells the host so. `id` is the number the line was handed on as.
    pub unheard: Unheard,
    /// Line `id` was handed on and the window did not reply to it in time (#2244): nothing
    /// waits for that reply any more, and the line is not heard again here. A window that is
    /// only slow still moves its own board for it, and tells the host so.
    pub unreplied: Box<dyn Fn(u64) + Send + Sync + 'static>,
}

/// What a line handed on waits for.
enum Awaiting {
    /// Its replies.
    Replies(mpsc::Sender<Replied>),
    /// A held permission ask's option.
    Choice(mpsc::Sender<Choice>),
}

/// What the asker of a `secret exec` is told in a chat that ran on while its session host was
/// started again.
const RAN_ON_SAID: &str = "this chat ran on while purlis's session host here was started again, \
                           and the new host does not know which tools it was given, so this did \
                           not run and was sent no value: restart the chat, then run it again";

impl Relaying {
    /// Hands each line on through `hand_on`.
    pub fn new(hand_on: HandOn) -> Arc<Relaying> {
        Self::built(hand_on, None)
    }

    /// Hands each line on through `hand_on`, and records what the window carries back of each
    /// in the event log through `keeping` (#2003).
    pub fn keeping(hand_on: HandOn, keeping: Keeping) -> Arc<Relaying> {
        Self::built(hand_on, Some(keeping))
    }

    fn built(hand_on: HandOn, keeping: Option<Keeping>) -> Arc<Relaying> {
        Arc::new(Relaying {
            hand_on,
            folders: Mutex::default(),
            next: AtomicU64::new(a_first_number()),
            waiting: Mutex::default(),
            keeping,
            logins_waiting: Mutex::default(),
            told: Mutex::default(),
            undeclared_waiting: Mutex::default(),
            memory_ended_waiting: Mutex::default(),
            sharing_memory: Mutex::default(),
            tokens: Mutex::default(),
            root: Mutex::default(),
            waiting_lines: Mutex::default(),
            runs_handed: Arc::new(brokered::serve_handed),
            in_cluster: Arc::new(hosted::in_cluster),
            port_paced: hosted::Paced::default(),
            asks_paced: hosted::Paced::default(),
            ask_turns: hosted::Turns::default(),
            slots_to: Mutex::default(),
            windows: Mutex::default(),
            decides: std::sync::OnceLock::new(),
            holds: std::sync::OnceLock::new(),
            value_goes: std::sync::OnceLock::new(),
            value_untaken: std::sync::OnceLock::new(),
            carrying: carrying::Carrying::default(),
            carry_waits: std::sync::atomic::AtomicBool::new(false),
            #[cfg(unix)]
            build_slots: Mutex::default(),
        })
    }

    /// **`decides` answers its chats' quick questions** (#10617, ADR 0134), before a window is
    /// asked. Given once, as the channel is opened.
    pub fn deciding_with(&self, decides: Decides) {
        let _ = self.decides.set(decides);
    }

    /// **`goes` is told of each line that may hand a chat a value** (#10619), before a window has
    /// it. Given once, as the channel is opened.
    pub fn telling_as_a_value_goes(&self, goes: ValueGoes) {
        let _ = self.value_goes.set(goes);
    }

    /// **`untaken` is told each chat that read a value no window said it keeps, and the value**
    /// (#10619). Given once, as the channel is opened.
    pub fn telling_of_values_untaken(&self, untaken: ValueUntaken) {
        let _ = self.value_untaken.set(untaken);
    }

    /// A line that may hand its chat a value is about to go to a window, or to be answered here.
    fn a_value_may_go(&self) -> Option<Box<dyn ValueLine>> {
        self.value_goes.get().and_then(|goes| goes(false))
    }

    /// [`Self::a_value_may_go`], where `ask` is such a line.
    fn a_value_may_go_for(&self, ask: &Ask) -> Option<Box<dyn ValueLine>> {
        use crate::decider::word::{may_hand_a_value, only_waits};
        let goes = self.value_goes.get().filter(|_| may_hand_a_value(ask))?;
        goes(only_waits(ask))
    }

    /// **`holds` holds its chats' permission asks where no window takes them** (#10619, ADR
    /// 0134). Given once, as the channel is opened.
    pub fn holding_with(&self, holds: Holds) {
        let _ = self.holds.set(holds);
    }

    /// **Its chats take build slots in `slots`** (#9561), the host's one pool, which every
    /// project's channel in it shares. The number this channel is known by among them, which
    /// the host names its project by in the window's list ([`crate::buildslots::Slots::house_is`]).
    #[cfg(unix)]
    pub fn slotting_builds_in(&self, slots: crate::buildslots::Slots) -> u64 {
        let house = NEXT_HOUSE.fetch_add(1, Ordering::Relaxed);
        *lock(&self.build_slots) = Some((slots, house));
        house
    }

    /// What hears a `build_slot` line here: its connection taken as the chat's lease in the
    /// host's pool, the chat named by the line's admission, which checked its token.
    #[cfg(unix)]
    fn slotting(self: &Arc<Self>) -> crate::buildslots::Leasing {
        let relaying = Arc::clone(self);
        Box::new(move |ask, lease| {
            let pooled = lock(&relaying.build_slots).clone();
            match pooled {
                Some((slots, house)) => slots.take(
                    crate::buildslots::Owner {
                        house,
                        chat: ask.chat,
                    },
                    crate::buildslots::Label::of(&ask.build_slot),
                    lease,
                ),
                None => (crate::buildslots::unpooled())(ask, lease),
            }
        })
    }

    #[cfg(not(unix))]
    fn slotting(self: &Arc<Self>) -> crate::buildslots::Leasing {
        crate::buildslots::unpooled()
    }

    /// **Hands each slot a chat's server dials in on to the window at `path`** (#3316,
    /// [`super::serve::hand_on`]): the window holds the doors. A slot it cannot hand on is
    /// refused.
    pub fn handing_slots_to(&self, path: &std::path::Path) {
        *lock(&self.slots_to) = Some(path.to_path_buf());
    }

    /// **Which processes are windows its host links now** (`is_one`, asked of a pid as each slot
    /// is handed on): a slot goes only to a window listening at the socket
    /// [`Self::handing_slots_to`] names, never to another process bound there.
    pub fn handing_slots_only_to(&self, is_one: IsAWindow) {
        *lock(&self.windows) = Some(is_one);
    }

    /// What hears a `serve` line here: each slot handed on to the window ([`Self::serve`]).
    #[cfg(unix)]
    fn serving(self: &Arc<Self>) -> super::Serves {
        let relaying = Arc::clone(self);
        Box::new(move |ask, slot| relaying.serve(&ask, slot))
    }

    #[cfg(not(unix))]
    fn serving(self: &Arc<Self>) -> super::Serves {
        super::serve::refusing()
    }

    /// A slot's ask and connection, handed on to the window, or refused where it cannot be.
    #[cfg(unix)]
    fn serve(&self, ask: &super::serve::ServeAsk, slot: super::serve::Slot) {
        let to = lock(&self.slots_to).clone();
        let windows = lock(&self.windows).clone();
        let is_a_window = |pid: u32| windows.as_ref().is_some_and(|is_one| is_one(pid));
        let handed = to.map(|path| super::serve::hand_on(&path, ask, &slot, is_a_window));
        match handed {
            Some(Ok(())) => {}
            Some(Err(_)) => super::serve::refused(slot, super::serve::NO_WINDOW),
            None => super::serve::refused(slot, super::serve::NOTHING_SERVES),
        }
    }

    /// **Its project is at `root` on this machine** (#2047): a `secret exec` of a chat this host
    /// composed there in a sandbox is run here when the window sends its values, and waits for
    /// the window while nobody is there ([`crate::hostedchats`]).
    pub fn of_project_at(&self, root: &std::path::Path) {
        *lock(&self.root) = Some(root.to_path_buf());
    }

    /// Where its project is on this machine, where it was told ([`Self::of_project_at`]): what
    /// a line's record that names no project is of. `None` where it was not told, and such a
    /// record is then not taken.
    fn at(&self) -> Option<std::path::PathBuf> {
        lock(&self.root).clone()
    }

    /// The number the next line is handed on as.
    #[cfg(test)]
    pub(crate) fn next_number(&self) -> u64 {
        self.next.load(Ordering::Relaxed)
    }

    /// The window replied `replied` to the line handed on as `id`. A reply to a line nothing
    /// waits for any more is dropped.
    pub fn replied(&self, id: u64, replied: Replied) {
        let mut waiting = self.waiting();
        match waiting.get(&id) {
            Some(Awaiting::Replies(replies)) => {
                if replies.send(replied).is_err() {
                    waiting.remove(&id);
                }
            }
            // A held ask has one more reply: its option, or that none will come.
            Some(Awaiting::Choice(chosen)) => {
                if let Replied::Chosen(choice) = replied {
                    let _ = chosen.send(choice);
                }
                waiting.remove(&id);
            }
            None => {}
        }
    }

    /// Nothing replies from now on: every line that waits is let go of, and answered as a line
    /// nobody heard. A report, a tool call or a refused commit among them is told to the host's
    /// keeping as unheard ([`Keeping::unheard`]). What the host does when the window's link
    /// ends, and as the channel stops.
    pub fn let_go(&self) {
        self.waiting().clear();
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<u64, Awaiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fresh(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// Hands `heard` on, expecting no reply.
    fn tell(&self, heard: &Heard) {
        let id = self.fresh();
        (self.hand_on)(id, heard);
    }

    /// Hands `heard` on, and where something heard it, its number and where its replies come.
    fn exchange(&self, heard: &Heard) -> Option<(u64, mpsc::Receiver<Replied>)> {
        let id = self.fresh();
        let (replies, replied) = mpsc::channel();
        self.waiting().insert(id, Awaiting::Replies(replies));
        if (self.hand_on)(id, heard) {
            Some((id, replied))
        } else {
            self.done(id);
            None
        }
    }

    /// [`Self::exchange`], for a line that may hand its chat a value: `value` is told first, as the
    /// windows there are others than as the line came where it waited or something was slow.
    fn exchange_a_value(
        &self,
        value: Option<&dyn ValueLine>,
        heard: &Heard,
    ) -> Option<(u64, mpsc::Receiver<Replied>)> {
        if let Some(value) = value {
            value.handed_on();
        }
        self.exchange(heard)
    }

    /// Line `id` waits for nothing more.
    fn done(&self, id: u64) {
        self.waiting().remove(&id);
    }

    /// Hands chat `chat`'s line `heard` on and waits for the window to say it took it, and
    /// records what the window carried back of it.
    fn taken(self: &Arc<Self>, chat: u32, heard: &Heard) -> io::Result<()> {
        if let Some(keeping) = &self.keeping {
            (keeping.heard_from)(chat, heard);
        }
        let Some((id, replied)) = self.exchange(heard) else {
            return Err(io::Error::other(NOBODY_HEARS));
        };
        self.hand_on_the_logins_that_waited();
        self.hand_on_the_undeclared_that_waited();
        self.hand_on_the_memory_ended_that_waited();
        self.carry_what_waited();
        let reply = replied.recv_timeout(A_RELAYED_LINE_IS_TAKEN_WITHIN);
        self.done(id);
        match (&reply, &self.keeping) {
            (Err(mpsc::RecvTimeoutError::Disconnected), Some(keeping)) => {
                (keeping.unheard)(id, heard);
            }
            (Err(mpsc::RecvTimeoutError::Timeout), Some(keeping)) => (keeping.unreplied)(id),
            _ => {}
        }
        // A record naming no project is of the one this channel is of, which the keeping
        // records it under (#3400).
        let reply = reply.map(|replied| match replied {
            Replied::Line(line) => match self.at() {
                Some(root) => Replied::Record(line.at(root)),
                None => Replied::NotTaken {
                    why: "a record naming no project came back for a line of a channel that \
                          knows of none, so it was not recorded"
                        .to_owned(),
                },
            },
            other => other,
        });
        match reply {
            Ok(Replied::Taken) => Ok(()),
            Ok(Replied::Record(entry)) if of_the_line(&entry, heard) => self.record(entry),
            Ok(Replied::Record(_)) => Err(io::Error::other(
                "what the window sent back to record is not of this line, so it was not recorded",
            )),
            Ok(Replied::NotTaken { why }) => Err(io::Error::other(why)),
            Ok(other) => Err(io::Error::other(format!(
                "the window replied {other:?} to a line it was to take"
            ))),
            Err(_) => Err(io::Error::other("the window did not take it in time")),
        }
    }

    /// Records `entry`, what the window carried back of the line this thread is hearing: not
    /// where its spooled copy was recorded first (#952), and as nothing where this host keeps
    /// no event log, which a hook is told is taken as an app with no log tells it.
    fn record(&self, entry: Entry) -> io::Result<()> {
        if super::recorded_already() {
            return Ok(());
        }
        match &self.keeping {
            Some(keeping) => (keeping.record)(entry),
            None => Ok(()),
        }
    }

    /// **Chat `number` was composed here in branch folder `folder`** (#9608), as persona
    /// `persona` with the id `chat`: its commits are made here, never asked of the window,
    /// whose machine does not hold that folder's work.
    pub fn commits_in(
        &self,
        number: u32,
        folder: &std::path::Path,
        persona: Option<&str>,
        chat: Option<&str>,
    ) {
        let stands = InAFolder {
            folder: folder.to_path_buf(),
            persona: persona.map(str::to_owned),
            chat: chat.map(str::to_owned),
            how: HowItStarted::default(),
        };
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(number, stands);
    }

    /// **How chat `number` started** (#9923), said after [`Self::commits_in`]: its forge route,
    /// read from the environment its start was composed with, the person its start named, and
    /// whether this host confined it. A chat composed in no branch folder keeps none of it.
    pub fn started_as(&self, number: u32, how: HowItStarted) {
        if let Some(stands) = self
            .folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&number)
        {
            stands.how = how;
        }
    }

    /// Chat `number` has ended: nothing commits for its number until a start says where again.
    pub fn commits_nowhere(&self, number: u32) {
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&number);
    }

    /// The commit `ask` of a chat composed here in a branch folder, made by the same core code
    /// the app commits with for a chat on its own machine, unsigned: the signing key stays
    /// there. `None` for any other chat, whose ask the window answers.
    fn commit_here(self: &Arc<Self>, ask: &CommitAsk) -> Option<Answer> {
        let (root, asker, _) = self.asker_here(ask.chat)?;
        let identity = crate::worktree::git::Isolated::default();
        let (mut answer, refused) =
            crate::gitbroker::commit::answer_telling(&root, &asker, ask, &identity);
        // The person hears of a commit the scan stopped, as of one on their own machine.
        if let Some(commit_refused) = refused {
            let line = Heard::Refused(CommitRefused {
                chat: ask.chat,
                commit_refused,
            });
            if let Err(why) = self.taken(ask.chat, &line) {
                tracing::info!("purlis: the window was not told of a refused commit: {why}");
            }
        }
        // The window fetches it with the chat still open (#9796), and the chat's answer waits
        // for none of that.
        if let Answer::Said { lines, .. } = &mut answer {
            made_on_a_runner(lines);
            self.tell(&Heard::Committed(CommitMade { chat: ask.chat }));
        }
        Some(answer)
    }

    /// **`purlis worktree update` and `purlis worktree push` of a chat composed here in a branch
    /// folder** (#9923, #10175): run by the same core code the app runs for a chat on its own
    /// machine, by this host, which holds the folder's git data the chat's sandbox may not write,
    /// through the chat's own forge route. `None` for any other chat, or any other git work,
    /// whose ask the window answers: the window makes no branch folder for a chat on a pool, so
    /// it refuses either as one from another folder.
    fn network_git_here(self: &Arc<Self>, ask: &GitAsk) -> Option<Answer> {
        // A step that moved the branch is fetched by the window with the chat still open, as a
        // commit made here is (#9796). A push moves the branch only onto the forge's commit of its
        // own approved push (#10487), which the chat's next commit brings.
        let moves = match &ask.work {
            GitWork::WorktreeUpdate { step, .. } => {
                !matches!(step, UpdateStep::FetchOnly | UpdateStep::Abort)
            }
            GitWork::WorktreePush { .. } => false,
            _ => return None,
        };
        let (root, asker, how) = self.asker_here(ask.chat)?;
        // Committed as the person its start named, as the app commits as the operator.
        let identity =
            crate::worktree::git::Isolated::identity(how.name.as_deref(), how.email.as_deref());
        // As on the person's machine (ADR 0128), only through the chat's own route.
        let isolation = match how.route {
            None => {
                return Some(Answer::No {
                    why: crate::gitbroker::NO_ROUTE.to_owned(),
                });
            }
            Some(Ok(route)) => identity.through_route(route),
            Some(Err(why)) => {
                return Some(Answer::No {
                    why: format!(
                        "purlis could not read this chat's forge route ({why}), so nothing was \
                         fetched or sent. Start the chat again"
                    ),
                });
            }
        };
        let answer = crate::gitbroker::answer_telling(
            &root,
            &asker,
            ask,
            &isolation,
            jiff::Timestamp::now(),
        )
        .answer;
        if moves && matches!(answer, Answer::Said { code: 0, .. }) {
            self.tell(&Heard::Committed(CommitMade { chat: ask.chat }));
        }
        Some(answer)
    }

    /// **Who chat `chat` is, where this host composed it in a branch folder** (#9608): the
    /// project here, the asker the core's brokered git judges, judged sandboxed where this host
    /// confined it, and how it started. `None` for a chat composed elsewhere, or a host with no
    /// project.
    fn asker_here(
        &self,
        chat: u32,
    ) -> Option<(std::path::PathBuf, crate::gitbroker::Asker, HowItStarted)> {
        // Every chat composed here and not ended, so one folder has one writer (#3901).
        let (stands, live) = {
            let folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
            let stands = folders.get(&chat)?.clone();
            let live = folders
                .iter()
                .filter_map(|(number, one)| {
                    Some(crate::piececlaim::Live {
                        id: one.chat.clone()?,
                        chat: Some(*number),
                        back: true,
                        title: None,
                    })
                })
                .collect();
            (stands, live)
        };
        let root = self.at()?;
        let asker = crate::gitbroker::Asker {
            chat,
            cwd: Some(stands.folder),
            persona: stands.persona,
            harnessed: true,
            unsandboxed: false,
            open: crate::gitbroker::Open::FromAsker,
            roots_git_held: false,
            confined: stands.how.confined,
            unreadable: Vec::new(),
            config: None,
            id: stands.chat,
            live: Some(live),
            policy: None,
        };
        Some((root, asker, stands.how))
    }

    /// Hands an ask on, and waits as long as the window takes to answer it. While it waits it
    /// looks at the asker, and tells the window once it has hung up.
    fn answer(self: &Arc<Self>, tokens: &ChatTokens, connection: u64, ask: Ask) -> Answer {
        if let Ask::Commit(commit) = &ask {
            let value = self.a_value_may_go();
            if let Some(answer) = self.commit_here(commit) {
                return answer;
            }
            nobody_took(value);
        }
        // The project's home answers its chats' quick questions itself, window or no window
        // (#10617); what only purlis's app can verify, a window there still answers.
        let still_waits = || !tokens.asker_gone(connection);
        match self
            .decides
            .get()
            .and_then(|decides| decides(&ask, connection, &still_waits))
        {
            Some(Decision::Answered(answer)) => return answer,
            Some(Decision::WithNoWindow(answer)) => {
                return self
                    .from_a_window(tokens, connection, ask, None)
                    .unwrap_or(answer);
            }
            Some(Decision::KeptHere(since)) => {
                return self
                    .from_a_window(tokens, connection, ask, Some(since))
                    .unwrap_or_else(nobody);
            }
            None => {}
        }
        if let Ask::EndedForMemory(asked) = &ask {
            let (mut told, mut through) = (Vec::new(), 0);
            if let Some((sharing, house)) = lock(&self.sharing_memory).clone() {
                let owner = crate::runnermemory::Owner {
                    house,
                    chat: asked.chat,
                };
                match asked.told_through {
                    Some(through) => sharing.told_through(owner, through),
                    None => (told, through) = sharing.untold(owner),
                }
            }
            return Answer::EndedForMemory { told, through };
        }
        let value = matches!(ask, Ask::Git(_))
            .then(|| self.a_value_may_go())
            .flatten();
        if let Ask::Git(git) = &ask
            && let Some(answer) = self.network_git_here(git)
        {
            // **A push this host could not make goes on to the window** (#10175), which pushes
            // the branch its machine fetched from here: the chat hears both.
            if let GitWork::WorktreePush { repo, piece, .. } = &git.work
                && !matches!(answer, Answer::Said { code: 0, .. })
            {
                let (ws, repo, piece) = (git.workspace.clone(), repo.clone(), piece.clone());
                let mut home = self.by_the_window(tokens, connection, ask);
                // One the window's push had to ask the person for is noted here, where the branch
                // is, so its next push follows what they approve (#10487).
                if let (Answer::Said { lines, .. }, Some(root)) = (&mut home, self.at()) {
                    let piece = crate::pieceupdate::Piece {
                        root: &root,
                        ws: &ws,
                        repo: &repo,
                        piece: &piece,
                    };
                    let noted = crate::pieceupdate::note_held_by_the_window(&piece, lines);
                    lines.extend(noted);
                }
                return handed_home(answer, home);
            }
            return answer;
        }
        nobody_took(value);
        self.by_the_window(tokens, connection, ask)
    }

    /// [`Self::answer`], for an ask this host does not answer itself: handed on to the window.
    fn by_the_window(self: &Arc<Self>, tokens: &ChatTokens, connection: u64, ask: Ask) -> Answer {
        self.from_a_window(tokens, connection, ask, None)
            .unwrap_or_else(nobody)
    }

    /// The window's answer to `ask`, told which home keeps what that tells; none where no
    /// window is there to give one.
    fn from_a_window(
        self: &Arc<Self>,
        tokens: &ChatTokens,
        connection: u64,
        mut ask: Ask,
        kept_at_home: Option<u64>,
    ) -> Option<Answer> {
        // Only this host marks a call that waited: a hook line's own mark is cleared.
        if let Ask::Browse(browse) = &mut ask {
            browse.waited = false;
        }
        // A runner's host delivers what its chats queued itself (#4804).
        if let Some(answer) = self.carried(connection, &ask) {
            return Some(answer);
        }
        let browsing = match &ask {
            Ask::Browse(browse) => Some((**browse).clone()),
            _ => None,
        };
        // The asker holds a pulse only if it reads what the pulse says (#4080).
        let alive = super::alive::held().is_some();
        // Until this returns, just before the answer goes back.
        let only_waits = crate::decider::word::only_waits(&ask);
        let value = self.a_value_may_go_for(&ask);
        // Told before the line is over, so the window's next word is said knowing it.
        let untaken = |heard: &Heard| {
            if let Heard::Ask { ask, .. } = heard
                && let (Ask::VaultValueRead(read), Some(told)) = (ask, self.value_untaken.get())
            {
                told(read.chat, &read.value);
            }
        };
        let heard = Heard::Ask {
            connection,
            ask,
            alive,
            tells: alive,
            kept_at_home,
        };
        let Some((id, replied)) = self.exchange_a_value(value.as_deref(), &heard) else {
            untaken(&heard);
            nobody_took(value);
            return browsing.map(|browse| self.wait_for_the_window(connection, browse));
        };
        self.hand_on_the_logins_that_waited();
        self.hand_on_the_undeclared_that_waited();
        self.hand_on_the_memory_ended_that_waited();
        self.carry_what_waited();
        let answered = self.answered(tokens, connection, id, &replied, value.as_deref());
        if !matches!(answered, Some(Answer::Said { .. })) {
            untaken(&heard);
            // The home first, so a window that asks it for this hears of it.
            if let Heard::Ask { ask, .. } = &heard
                && let Ask::VaultValueRead(read) = ask
            {
                let chat = read.chat;
                self.tell(&Heard::ValueUntaken(super::ValueUntaken { chat }));
            }
        }
        let answer = match answered {
            None if browsing.is_none() => {
                // The window went as the chat waited for it: nothing was done, and nothing said.
                if only_waits {
                    nobody_took(value);
                }
                return None;
            }
            answer => answer.unwrap_or_else(nobody),
        };
        Some(match browsing {
            Some(browse) => self.told_first(browse.chat, answer),
            None => answer,
        })
    }

    /// The answer to the ask handed on as `id` on hook connection `connection`, waited for as
    /// long as the window takes, the window told once its asker hangs up. Words that go back before
    /// it are some of what `value` hands the chat.
    fn answered(
        &self,
        tokens: &ChatTokens,
        connection: u64,
        id: u64,
        replied: &mpsc::Receiver<Replied>,
        value: Option<&dyn ValueLine>,
    ) -> Option<Answer> {
        let mut told_gone = false;
        let answer = loop {
            match replied.recv_timeout(AN_ASKER_IS_LOOKED_AT_EVERY) {
                Ok(Replied::Answer(answer)) => break Some(answer),
                Ok(Replied::Alive) => super::alive::beat(),
                Ok(Replied::Waiting { said }) => {
                    if let Some(value) = value {
                        value.answers_some();
                    }
                    super::alive::tell(&said);
                }
                Ok(other) => {
                    break Some(Answer::No {
                        why: format!("the window replied {other:?} to an ask"),
                    });
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !told_gone && tokens.asker_gone(connection) {
                        told_gone = true;
                        self.tell(&Heard::AskerGone { connection });
                    }
                }
            }
        };
        self.done(id);
        answer
    }

    /// **Browser call `browse`, on hook connection `connection`, that nobody is there to hear**
    /// (#2050): a login waits for the window, and is said to; any other is answered as a line
    /// nobody heard.
    fn wait_for_the_window(&self, connection: u64, browse: BrowseAsk) -> Answer {
        let Browsing::LogIn { login, .. } = &browse.asked else {
            return nobody();
        };
        let login = login.clone();
        match self.waits(connection, browse, Instant::now()) {
            true => Answer::No {
                why: login_waits_said(&login),
            },
            false => Answer::No {
                why: too_many_wait_said(&login),
            },
        }
    }

    /// **Keeps `browse` waiting for the window, since `since`, where it is let**: once for each
    /// chat's login, at most [`MOST_WAITING`] and [`MOST_WAITING_FOR_A_CHAT`] of
    /// one chat's. Answers whether it waits.
    fn waits(&self, connection: u64, browse: BrowseAsk, since: Instant) -> bool {
        let mut waiting = lock(&self.logins_waiting);
        let same =
            |one: &LoginWaits| one.browse.chat == browse.chat && one.browse.asked == browse.asked;
        if waiting.iter().any(same) {
            return true;
        }
        if !self.admit(browse.chat) {
            return false;
        }
        waiting.push(LoginWaits {
            connection,
            browse,
            since,
        });
        true
    }

    /// **Admits one more line of chat `chat`'s to wait for the window**, a browser login or a
    /// `secret exec`, where the bounds let it: [`MOST_WAITING`] together, and
    /// [`MOST_WAITING_FOR_A_CHAT`] of one chat's. Answers whether it was admitted; one admitted
    /// is [`Self::release`]d once it waits no more.
    fn admit(&self, chat: u32) -> bool {
        let mut waiting = lock(&self.waiting_lines);
        let all: usize = waiting.values().sum();
        let its = waiting.get(&chat).copied().unwrap_or_default();
        if all >= MOST_WAITING || its >= MOST_WAITING_FOR_A_CHAT {
            return false;
        }
        *waiting.entry(chat).or_default() += 1;
        true
    }

    /// One of chat `chat`'s lines admitted to wait ([`Self::admit`]) waits no more.
    fn release(&self, chat: u32) {
        let mut waiting = lock(&self.waiting_lines);
        if let Some(count) = waiting.get_mut(&chat) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                waiting.remove(&chat);
            }
        }
    }

    /// **This channel stops** (#9561): the pool forgets the project its builds were listed
    /// under ([`crate::buildslots::Slots::house_went`]).
    #[cfg(unix)]
    pub fn stops_slotting(&self) {
        if let Some((slots, house)) = lock(&self.build_slots).clone() {
            slots.house_went(house);
        }
    }

    /// **Tells the window chat `undeclared.chat`'s run of an undeclared program was refused**
    /// (#9736), expecting no reply. Where no window hears it, it waits for one (#10009): the
    /// newest of the chat's in place of the one before, and a chat past [`MOST_WAITING`] waiting
    /// is not kept, so a runner can't grow what its host remembers.
    pub(super) fn tell_undeclared(&self, undeclared: UndeclaredProgram) {
        if let Some(unheard) = self.told_undeclared(undeclared)
            && small_enough_to_keep(&unheard)
        {
            self.keep_undeclared(unheard, true);
        }
    }

    /// **Tells the window a prompt was heard late** (#10601), expecting no reply. Where no window
    /// hears it, it is not kept: one that comes back does not know what its chats' prompts hold.
    pub fn tell_prompt_late(&self, late: PromptHeardLate) {
        self.tell(&Heard::PromptLate(late));
    }

    /// **Its chats share the runner's memory in `sharing`** (#10429), and what is ended of theirs
    /// is told to the window. The number this channel is known by there.
    pub fn sharing_memory_in(self: &Arc<Self>, sharing: crate::runnermemory::Sharing) -> u64 {
        let house = NEXT_HOUSE.fetch_add(1, Ordering::Relaxed);
        let relaying = Arc::downgrade(self);
        sharing.house(
            house,
            Arc::new(move |ended| {
                if let Some(relaying) = relaying.upgrade() {
                    relaying.tell_memory_ended(ended, true);
                }
            }),
        );
        *lock(&self.sharing_memory) = Some((sharing, house));
        house
    }

    /// Tells the window of `ended`, or keeps it for one: the last of its chat's (`newest`), or only
    /// where its chat has none waiting.
    fn tell_memory_ended(&self, ended: MemoryEnded, newest: bool) {
        let heard = Heard::MemoryEnded(ended.clone());
        if (self.hand_on)(self.fresh(), &heard) {
            return;
        }
        let mut waiting = lock(&self.memory_ended_waiting);
        let has = waiting.contains_key(&ended.chat);
        if (has && newest) || (!has && waiting.len() < MOST_WAITING) {
            waiting.insert(ended.chat, ended);
        }
    }

    /// Hands on what of a chat's was ended while no window heard, once each.
    fn hand_on_the_memory_ended_that_waited(&self) {
        let waited = std::mem::take(&mut *lock(&self.memory_ended_waiting));
        for (chat, ended) in waited {
            if self.still_there(chat) {
                self.tell_memory_ended(ended, false);
            }
        }
    }

    /// Hands `undeclared` on: `None` where a window heard it, else it back.
    fn told_undeclared(&self, undeclared: UndeclaredProgram) -> Option<UndeclaredProgram> {
        let heard = Heard::Undeclared(undeclared);
        if (self.hand_on)(self.fresh(), &heard) {
            return None;
        }
        match heard {
            Heard::Undeclared(undeclared) => Some(undeclared),
            _ => None,
        }
    }

    /// Keeps `undeclared` waiting for a window, in place of its chat's (`newest`) or only where
    /// its chat has none waiting, within [`MOST_WAITING`] chats.
    fn keep_undeclared(&self, undeclared: UndeclaredProgram, newest: bool) {
        use std::collections::hash_map::Entry;
        let mut waiting = lock(&self.undeclared_waiting);
        let full = waiting.len() >= MOST_WAITING;
        match waiting.entry(undeclared.chat) {
            Entry::Occupied(mut kept) if newest => {
                kept.insert(undeclared);
            }
            Entry::Vacant(room) if !full => {
                room.insert(undeclared);
            }
            Entry::Occupied(_) | Entry::Vacant(_) => {}
        }
    }

    /// **A window holds this host's project now** (#10009): every login and undeclared run that
    /// waited for one is handed on to it at once, not at some chat's next line, so a chat that
    /// waits for the person has its Notice shown as the window opens.
    pub fn a_window_holds(self: &Arc<Self>) {
        self.hand_on_the_logins_that_waited();
        self.hand_on_the_undeclared_that_waited();
        self.hand_on_the_memory_ended_that_waited();
    }

    /// **Hands every undeclared run that waited on to the window that hears this host again**
    /// (#10009), once each, as [`Self::hand_on_the_logins_that_waited`] does a login: one whose
    /// chat has gone is let go of, and one no window takes waits on, behind any newer one of its
    /// chat's that came meanwhile.
    fn hand_on_the_undeclared_that_waited(&self) {
        let waited = std::mem::take(&mut *lock(&self.undeclared_waiting));
        for (chat, undeclared) in waited {
            if !self.still_there(chat) {
                continue;
            }
            if let Some(unheard) = self.told_undeclared(undeclared) {
                self.keep_undeclared(unheard, false);
            }
        }
    }

    /// **Chat `chat` went** (#4374): what starts again under its number asks with no pace.
    pub fn chat_went(&self, chat: u32) {
        // Nor is an undeclared run of the chat before told for it (#10009).
        lock(&self.undeclared_waiting).remove(&chat);
        lock(&self.memory_ended_waiting).remove(&chat);
        if let Some((sharing, house)) = lock(&self.sharing_memory).clone() {
            sharing.went(crate::runnermemory::Owner { house, chat });
        }
        self.port_paced.chat_went(chat);
        self.asks_paced.chat_went(chat);
        // Its build slots end with it, whoever still holds their connections (#9561).
        #[cfg(unix)]
        if let Some((slots, house)) = lock(&self.build_slots).clone() {
            slots.chat_went(crate::buildslots::Owner { house, chat });
        }
    }

    /// Whether chat `chat` is still there: its token is held.
    fn still_there(&self, chat: u32) -> bool {
        lock(&self.tokens)
            .as_ref()
            .is_none_or(|tokens| tokens.holds(chat))
    }

    /// **Hands every login that waited on to the window that hears this host again** (#2050),
    /// each on a thread of its own, marked as one that waited, so the window asks the person
    /// about it afresh whatever it was answered before. One that waited too long is let go of
    /// and its chat told so; one whose chat has gone is let go of.
    fn hand_on_the_logins_that_waited(self: &Arc<Self>) {
        let waited = std::mem::take(&mut *lock(&self.logins_waiting));
        for one in &waited {
            self.release(one.browse.chat);
        }
        for one in waited {
            if !self.still_there(one.browse.chat) {
                continue;
            }
            let Browsing::LogIn { login, .. } = &one.browse.asked else {
                continue;
            };
            if one.since.elapsed() > A_HANDED_LINE_WAITS_AT_MOST {
                self.tell_its_chat(one.browse.chat, waited_too_long_said(login));
                continue;
            }
            let relaying = Arc::clone(self);
            let spawned = std::thread::Builder::new()
                .name("purlisd-login-waited".into())
                .spawn(move || relaying.hand_on_one_that_waited(one));
            if let Err(why) = spawned {
                tracing::warn!("purlisd: a login that waited was not handed on: {why}");
            }
        }
    }

    /// Hands one login that waited on, once: where no window takes it, it waits on, as it is
    /// let; once a window has it, it is never handed on again, whatever comes of it.
    fn hand_on_one_that_waited(&self, one: LoginWaits) {
        let LoginWaits {
            connection,
            mut browse,
            since,
        } = one;
        let Browsing::LogIn { login, .. } = browse.asked.clone() else {
            return;
        };
        browse.waited = true;
        let ask = Ask::Browse(Box::new(browse.clone()));
        let value = self.a_value_may_go();
        let heard = Heard::Ask {
            connection,
            ask,
            alive: false,
            tells: false,
            kept_at_home: None,
        };
        let Some((id, replied)) = self.exchange_a_value(value.as_deref(), &heard) else {
            nobody_took(value);
            browse.waited = false;
            let chat = browse.chat;
            if !self.waits(connection, browse, since) {
                self.tell_its_chat(chat, too_many_wait_said(&login));
            }
            return;
        };
        let reply = replied.recv_timeout(A_WAITED_LOGIN_IS_ANSWERED_WITHIN);
        self.done(id);
        let outcome = match reply {
            Ok(Replied::Answer(Answer::No { why })) => why,
            Ok(Replied::Answer(Answer::Browsed { browsed, .. })) => browsed
                .note
                .unwrap_or_else(|| "purlis performed it".to_owned()),
            Ok(_) => "the window answered it with something other than a browser's answer, and \
                      nothing was filled"
                .to_owned(),
            Err(_) => {
                self.tell_its_chat(browse.chat, waited_unanswered_said(&login));
                return;
            }
        };
        self.tell_its_chat(browse.chat, waited_said(&login, &outcome));
    }

    /// Keeps `said` for chat `chat`'s next browser call, within the bounds.
    fn tell_its_chat(&self, chat: u32, said: String) {
        let mut told = lock(&self.told);
        if !told.contains_key(&chat) && told.len() >= MOST_WAITING {
            return;
        }
        let its = told.entry(chat).or_default();
        if its.len() < MOST_TOLD {
            its.push(said);
        }
    }

    /// `answer` to a browser call of chat `chat`'s, after what its logins that waited came to,
    /// which it is told once.
    fn told_first(&self, chat: u32, mut answer: Answer) -> Answer {
        let Some(told) = lock(&self.told).remove(&chat) else {
            return answer;
        };
        let said = told.join(". ");
        match &mut answer {
            Answer::No { why } => *why = format!("{said}. {why}"),
            Answer::Browsed { browsed, .. } => {
                browsed.note = Some(match browsed.note.take() {
                    Some(note) => format!("{said}. {note}"),
                    None => said,
                });
            }
            // Nothing else answers a browser call: what it would say is kept for the next.
            _ => {
                lock(&self.told).insert(chat, told);
            }
        }
        answer
    }

    /// Hands a permission ask on: held where the window holds it, its option coming when it is
    /// chosen there, and the window told if the hook leaves first. **Where no window takes it,
    /// the project's home holds it** (#10619).
    fn permission(self: &Arc<Self>, asked: PermissionAsked) -> Option<Waiting> {
        let heard = Heard::Permission(asked);
        let Some((id, replied)) = self.exchange(&heard) else {
            let (Some(holds), Heard::Permission(asked)) = (self.holds.get(), heard) else {
                return None;
            };
            return match (holds.hold)(asked) {
                HeldHere::Held(waiting) => Some(waiting),
                HeldHere::NotItsChat | HeldHere::LeftToItsPane => None,
            };
        };
        if let (Some(holds), Heard::Permission(asked)) = (self.holds.get(), &heard) {
            (holds.a_window_took)(asked);
        }
        let until = match replied.recv_timeout(A_RELAYED_LINE_IS_TAKEN_WITHIN) {
            Ok(Replied::Held { until_ms }) => Duration::from_millis(until_ms),
            _ => {
                self.done(id);
                return None;
            }
        };
        let (chosen, answered) = mpsc::channel();
        {
            let mut waiting = self.waiting();
            // A reply that came between the hold and now is the option, or that none comes.
            let chosen_already = replied.try_iter().find_map(|reply| match reply {
                Replied::Chosen(choice) => Some(Some(choice)),
                Replied::Ended => Some(None),
                _ => None,
            });
            match chosen_already {
                Some(Some(choice)) => {
                    let _ = chosen.send(choice);
                    waiting.remove(&id);
                }
                Some(None) => {
                    waiting.remove(&id);
                }
                None if waiting.contains_key(&id) => {
                    waiting.insert(id, Awaiting::Choice(chosen));
                }
                // The window went meanwhile ([`Self::let_go`]): nobody is left to choose.
                None => drop(chosen),
            }
        }
        let relaying = Arc::clone(self);
        Some(Waiting {
            answered,
            until,
            left: Box::new(move |left| {
                relaying.done(id);
                relaying.tell(&Heard::Left {
                    of: id,
                    // A host lost further on went as a hook that went away does.
                    closed: left != Left::TimedOut,
                });
            }),
        })
    }

    /// Hands a `secret exec` on: the asker's input one way, line by line, and what the command
    /// writes the other, until the window says it has ended.
    fn secret_exec(
        self: &Arc<Self>,
        mut ask: brokered::Ask,
        reader: Box<dyn BufRead + Send>,
        mut writer: Box<dyn Write + Send>,
    ) {
        // Only this host says what it runs, whether it waited, and its run's number (#2047).
        ask.runs_as = None;
        ask.waited = false;
        ask.run = None;
        // Until the command has ended, and all it wrote has gone back.
        let value = self.a_value_may_go();
        // Out of the hold first: reading the chat's record reads its confinement's board too.
        let composed = self
            .at()
            .and_then(|root| crate::hostedchats::asker(&root, ask.chat));
        if let Some(asker) = composed {
            return self.secret_exec_composed_here(asker, ask, reader, writer, value.as_deref());
        }
        // One this host took back from the last (#10269): what its sandbox armed went with that
        // host, so nothing is run for it, here or by the window.
        if self
            .at()
            .is_some_and(|root| crate::hostedchats::is_running_on(&root, ask.chat))
        {
            return brokered::refused(writer, RAN_ON_SAID.to_owned());
        }
        let heard = Heard::SecretExec(ask);
        let Some((id, replied)) = self.exchange_a_value(value.as_deref(), &heard) else {
            nobody_took(value);
            brokered::not_answered(writer);
            return;
        };
        let relaying = Arc::clone(self);
        let input = std::thread::Builder::new()
            .name("purlisd-secret-input".into())
            .spawn(move || {
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    relaying.tell(&Heard::Input { of: id, line });
                }
                relaying.tell(&Heard::InputEnded { of: id });
            });
        if input.is_err() {
            self.done(id);
            brokered::not_answered(writer);
            return;
        }
        while let Ok(reply) = replied.recv() {
            match reply {
                // Only for a chat this host composed (#2047): never run, never written on.
                Replied::Handed(_) => break,
                Replied::Wrote { text } => {
                    if writer
                        .write_all(text.as_bytes())
                        .and_then(|()| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
                Replied::Ended => break,
                _ => {}
            }
        }
        self.done(id);
    }

    /// The [`Hearing`] the host's hook channel listens with: every line handed on, and the
    /// window's reply given back. `tokens` are the channel's own, which say whether an asker
    /// hung up.
    pub fn hearing(self: &Arc<Self>, tokens: Arc<ChatTokens>) -> Hearing {
        *lock(&self.tokens) = Some(Arc::clone(&tokens));
        let to = |relaying: &Arc<Relaying>| Arc::clone(relaying);
        Hearing {
            each: {
                let relaying = to(self);
                Box::new(move |report| relaying.taken(report.chat, &Heard::Report(report)))
            },
            answer: {
                let relaying = to(self);
                Box::new(move |connection, ask| relaying.answer(&tokens, connection, ask))
            },
            noticed: {
                let relaying = to(self);
                Box::new(move |notice| relaying.tell(&Heard::StartedByHand(notice)))
            },
            saved: {
                let relaying = to(self);
                Box::new(move |saved| relaying.tell(&Heard::Saved(saved)))
            },
            refused: {
                let relaying = to(self);
                Box::new(move |refused| relaying.taken(refused.chat, &Heard::Refused(refused)))
            },
            tool: {
                let relaying = to(self);
                Box::new(move |call| relaying.taken(call.chat, &Heard::Tool(call)))
            },
            permission: {
                let relaying = to(self);
                Box::new(move |asked| relaying.permission(asked))
            },
            touching: {
                let relaying = to(self);
                Box::new(move |touching| relaying.tell(&Heard::Touching(touching)))
            },
            blocked: {
                let relaying = to(self);
                Box::new(move |blocked| relaying.tell(&Heard::Blocked(blocked)))
            },
            doing: {
                let relaying = to(self);
                Box::new(move |doing| relaying.tell(&Heard::Doing(doing)))
            },
            output: {
                let relaying = to(self);
                Box::new(move |output| relaying.tell(&Heard::Output(output)))
            },
            reason: {
                let relaying = to(self);
                Box::new(move |said| relaying.tell(&Heard::Reason(said)))
            },
            secret_exec: {
                let relaying = to(self);
                Box::new(move |ask, reader, writer| relaying.secret_exec(ask, reader, writer))
            },
            serve: self.serving(),
            build_slot: self.slotting(),
        }
    }
}

/// **The number a host's first line is handed on as** (#2047): random, below 2^62, so a host
/// started again does not number its lines as the one before did, and a reply the window sends
/// late, for a line of the host before, finds no line of this one under its number.
fn a_first_number() -> u64 {
    let mut bytes = [0u8; 8];
    match getrandom::fill(&mut bytes) {
        Ok(()) => (u64::from_le_bytes(bytes) >> 2).max(1),
        Err(_) => 1,
    }
}

fn nobody() -> Answer {
    Answer::No {
        why: NOBODY_HEARS.to_owned(),
    }
}

/// What the window replies through, from any thread, in the order it is called.
pub type Reply = Arc<dyn Fn(Replied) + Send + Sync + 'static>;

/// **The window's half**: hears each line the host handed on with the window's own
/// [`Hearing`], and replies what it answered.
pub struct Heeding {
    /// Shared with every heeding made [`Heeding::beside`] it.
    hearing: Arc<Hearing>,
    /// The hook connections whose askers hung up while their asks were answered.
    gone: Mutex<HashSet<u64>>,
    /// Each permission ask taken or held here, by the link it came over and the number it was
    /// handed on as: a host numbers its lines on each link.
    held: Mutex<HashMap<(u64, u64), Hold>>,
    /// The input of each `secret exec` handed on, by the number it was handed on as.
    inputs: Mutex<Inputs>,
    /// What tells each `secret exec` run here from one run before it under the same number.
    execs: AtomicU64,
    /// The link to the host the lines come over now, by its number: `None` before the first
    /// and after it ended.
    link: Mutex<Option<u64>>,
}

/// **The input of one `secret exec`** (#2271, #2571). The window's link hears the exec on a
/// thread of its own and its input, line by line, in order on another, so a line, and the
/// input's end, can be heard before the exec has begun. The exec is therefore tracked from the
/// moment its line is taken, in order, before its thread is started ([`Heeding::admit`]): what
/// comes for it before it begins is kept for it, and what comes for a number not tracked is of
/// no exec here and is dropped. Every entry is an exec its chat has in flight, so how many a
/// chat and a link track is bounded ([`EXECS_A_CHAT_HAS_TRACKED_AT_MOST`],
/// [`EXECS_A_LINK_TRACKS_AT_MOST`]), as is what waits for those not begun
/// ([`AN_EXEC_NOT_BEGUN_IS_KEPT_AT_MOST`], [`EXECS_NOT_BEGUN_ARE_KEPT_AT_MOST`]). None outlives
/// its exec or the link it came over ([`Heeding::linked`], [`Heeding::unlinked`]).
enum Input {
    /// The exec, of chat `chat`, has not begun: the lines that came for it, their bytes, and
    /// whether its input has ended, and why.
    Early {
        chat: u32,
        lines: Vec<String>,
        bytes: usize,
        ending: Ending,
    },
    /// The exec, of chat `chat` and numbered `exec`, runs and reads what is sent through `to`:
    /// `None` once its input has ended, and what still comes for it is dropped.
    Running {
        chat: u32,
        to: Option<mpsc::Sender<String>>,
        exec: u64,
    },
}

impl Input {
    fn chat(&self) -> u32 {
        match self {
            Input::Early { chat, .. } | Input::Running { chat, .. } => *chat,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Input::Early { bytes, .. } => *bytes,
            Input::Running { .. } => 0,
        }
    }
}

/// The `secret exec` inputs, held with the link the lines come over now.
type InputsOn<'a> = (MutexGuard<'a, Option<u64>>, MutexGuard<'a, Inputs>);

/// **The `secret exec`s the current link tracks** (#2571): at most
/// [`EXECS_A_LINK_TRACKS_AT_MOST`] of them, and [`EXECS_A_CHAT_HAS_TRACKED_AT_MOST`] of one
/// chat's, with the bytes kept for those not begun and the execs of each chat counted as they
/// come and go, and whether this link was warned that a cap was passed. Every entry goes in
/// through [`Inputs::track`] and out through [`Inputs::untrack`].
#[derive(Default)]
struct Inputs {
    by_exec: HashMap<u64, Input>,
    /// How many each chat has tracked.
    of_chat: HashMap<u32, usize>,
    /// What every [`Input::Early`] holds together.
    kept: usize,
    /// Whether this link was warned of input past what is kept for execs not begun.
    warned_of_bytes: bool,
    /// Whether this link was warned of execs past what it, or a chat, may have tracked.
    warned_of_count: bool,
}

impl Inputs {
    /// Tracks `input` for `exec`, a number not tracked, where its chat and the link have room
    /// for one more: false where not, warned of once on the link, and nothing is tracked.
    fn track(&mut self, exec: u64, input: Input) -> bool {
        debug_assert!(!self.by_exec.contains_key(&exec), "a number tracked twice");
        let chat = input.chat();
        let of_chat = self.of_chat.get(&chat).copied().unwrap_or(0);
        if self.by_exec.len() >= EXECS_A_LINK_TRACKS_AT_MOST
            || of_chat >= EXECS_A_CHAT_HAS_TRACKED_AT_MOST
        {
            if !self.warned_of_count {
                self.warned_of_count = true;
                tracing::warn!(
                    "purlis: a secret exec was not run: its chat, or the link to the session \
                     host, has as many in flight as are tracked \
                     ({EXECS_A_CHAT_HAS_TRACKED_AT_MOST} for a chat, \
                     {EXECS_A_LINK_TRACKS_AT_MOST} for a link)"
                );
            }
            return false;
        }
        self.kept += input.bytes();
        *self.of_chat.entry(chat).or_default() += 1;
        self.by_exec.insert(exec, input);
        true
    }

    /// What is tracked for `exec`, no longer tracked.
    fn untrack(&mut self, exec: u64) -> Option<Input> {
        let input = self.by_exec.remove(&exec)?;
        let bytes = input.bytes();
        debug_assert!(self.kept >= bytes, "more bytes given back than were kept");
        self.kept -= bytes;
        let chat = input.chat();
        if let Some(count) = self.of_chat.get_mut(&chat) {
            *count -= 1;
            if *count == 0 {
                self.of_chat.remove(&chat);
            }
        }
        Some(input)
    }

    /// One line of the input to `of`: kept for it where it has not begun, handed to it where it
    /// runs, and dropped where its input ended or it is not tracked.
    fn input(&mut self, of: u64, line: String) {
        let Inputs {
            by_exec,
            kept,
            warned_of_bytes,
            ..
        } = self;
        match by_exec.get_mut(&of) {
            Some(Input::Early {
                lines,
                bytes,
                ending: ending @ Ending::Open,
                ..
            }) => {
                let more = line.len() + 1;
                if *bytes + more > AN_EXEC_NOT_BEGUN_IS_KEPT_AT_MOST
                    || *kept + more > EXECS_NOT_BEGUN_ARE_KEPT_AT_MOST
                {
                    if !*warned_of_bytes {
                        *warned_of_bytes = true;
                        tracing::warn!(
                            "purlis: a secret exec that has not begun was sent more input than \
                             is kept for it ({AN_EXEC_NOT_BEGUN_IS_KEPT_AT_MOST} bytes, \
                             {EXECS_NOT_BEGUN_ARE_KEPT_AT_MOST} for all on a link); its input \
                             ends there, and so does any other's on this link that passes it"
                        );
                    }
                    *ending = Ending::PastTheCap;
                } else {
                    *bytes += more;
                    *kept += more;
                    lines.push(line);
                }
            }
            Some(Input::Running { to: Some(to), .. }) => {
                let _ = to.send(line);
            }
            Some(Input::Early { .. } | Input::Running { to: None, .. }) | None => {}
        }
    }

    /// The host said `of`'s input ended: one not begun reads what came, then the end; one that
    /// runs reads to the end.
    fn input_ended(&mut self, of: u64) {
        match self.by_exec.get_mut(&of) {
            Some(Input::Early { ending, .. }) => *ending = Ending::Told,
            Some(Input::Running { to, .. }) => *to = None,
            None => {}
        }
    }

    /// Exec `exec`, handed on as `id`, of chat `chat`, begins, reading through `to`: what was
    /// kept for it is sent, and where its input ended, the end. False where it may not begin:
    /// its chat or the link has no room for it, or another runs under its number.
    fn begin(&mut self, id: u64, chat: u32, exec: u64, to: mpsc::Sender<String>) -> bool {
        let (chat, lines, ending) = match self.untrack(id) {
            Some(Input::Early {
                chat,
                lines,
                ending,
                ..
            }) => (chat, lines, ending),
            Some(running @ Input::Running { .. }) => {
                self.track(id, running);
                return false;
            }
            None => (chat, Vec::new(), Ending::Open),
        };
        for line in lines {
            let _ = to.send(line);
        }
        let to = (ending == Ending::Open).then_some(to);
        self.track(id, Input::Running { chat, to, exec })
    }

    /// Exec `exec`, handed on as `id`, ended: it is no longer tracked, and what still comes for
    /// it is dropped. An exec under its number from a link before is not this one.
    fn finished(&mut self, id: u64, exec: u64) {
        if matches!(
            self.by_exec.get(&id),
            Some(Input::Running { exec: running, .. }) if *running == exec
        ) {
            self.untrack(id);
        }
    }
}

/// Whether, and why, the input kept for a `secret exec` not begun has ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// More may come.
    Open,
    /// More came than is kept: the exec reads what was, then the end, and what still comes is
    /// dropped.
    PastTheCap,
    /// The host said its input ended: nothing more comes.
    Told,
}

/// The most bytes of input, newlines counted, kept for one `secret exec` that has not begun: a
/// line past it is dropped, and the exec's input ends there.
pub const AN_EXEC_NOT_BEGUN_IS_KEPT_AT_MOST: usize = 64 * 1024;

/// The most bytes of input kept for every `secret exec` not begun on a link together: a line
/// past it is dropped, and its exec's input ends there.
pub const EXECS_NOT_BEGUN_ARE_KEPT_AT_MOST: usize = 4 * AN_EXEC_NOT_BEGUN_IS_KEPT_AT_MOST;

/// The most `secret exec`s a link tracks at once, every chat's together: from when each is
/// taken until it ends. One past it is not run, and its host is told it ended.
pub const EXECS_A_LINK_TRACKS_AT_MOST: usize = 256;

/// The most `secret exec`s one chat has tracked on a link at once, so one chat's cannot crowd
/// out another's: one past it is not run, and its host is told it ended.
pub const EXECS_A_CHAT_HAS_TRACKED_AT_MOST: usize = 16;

/// What the asker of a `secret exec` is told where it was not run for want of room.
pub const TOO_MANY_SECRET_EXECS: &str =
    "too many secret commands are running at once; run it again once one has ended";

/// **A permission ask from the time its line is taken** (#3800). It is taken in the order the
/// lines came ([`Heeding::admit`]) and held on a thread of its own, so its host can be lost in
/// between, or its hook leave: a mark taken then says so, and the ask is let go of as it is
/// held.
enum Hold {
    /// Taken, not yet held.
    Taken,
    /// Taken, and gone before it was held, as it is told when let go of: its host lost, or its
    /// hook left. Nothing waits for its answer.
    Gone(Left),
    /// Held in the window, and what it is told if it ends unanswered.
    Holding(LetGo),
}

/// What a permission ask held in the window is told as it ends unanswered.
type LetGo = Box<dyn FnOnce(Left) + Send + 'static>;

/// How much longer than its deadline the window holds a permission ask the host has not let go
/// of: the host's word that it has is on its way.
const A_HELD_ASK_OUTLIVES_ITS_DEADLINE_BY: Duration = Duration::from_secs(5);

/// How often a held permission ask is looked at for having been let go of by the host.
const A_HELD_ASK_IS_LOOKED_AT_EVERY: Duration = Duration::from_millis(100);

impl Heeding {
    /// Hears every line with `hearing`.
    pub fn new(hearing: Hearing) -> Heeding {
        Heeding::hearing_with(Arc::new(hearing))
    }

    /// **Hears another host's lines with this one's hearing** (#2046): the lines of a pool's
    /// runner, beside this machine's host. Its links, its secret execs' input, its held asks
    /// and its askers that hung up are its own, since each host numbers its own lines and its
    /// own hook connections.
    pub fn beside(&self) -> Heeding {
        Heeding::hearing_with(Arc::clone(&self.hearing))
    }

    fn hearing_with(hearing: Arc<Hearing>) -> Heeding {
        Heeding {
            hearing,
            gone: Mutex::default(),
            held: Mutex::default(),
            inputs: Mutex::default(),
            execs: AtomicU64::new(1),
            link: Mutex::default(),
        }
    }

    /// The lines come over link `link` to the host from now on. A link other than the one
    /// they came over before is a host that may have started again, numbering its lines from
    /// the start: nothing kept of a `secret exec`'s input from before is kept on.
    pub fn linked(&self, link: u64) {
        let mut on = lock(&self.link);
        if *on != Some(link) {
            *on = Some(link);
            *lock(&self.inputs) = Inputs::default();
        }
    }

    /// Link `link` to the host ended. Every permission ask held here that came over it is let
    /// go of, as its host has let go of the hook (#10619). Where the lines came over it still,
    /// every `secret exec`'s input ends, and nothing kept of one is kept on. Whether they did.
    pub fn unlinked(&self, link: u64) -> bool {
        self.let_go_of_the_asks_over(link);
        let mut on = lock(&self.link);
        let is_its = *on == Some(link);
        if is_its {
            *on = None;
            *lock(&self.inputs) = Inputs::default();
        }
        is_its
    }

    /// **The host these lines come from is lost to the host that relays them** (#3408, #3800):
    /// the relay's link to it went down, and that host let go of every line it had handed on, so
    /// nothing of it waits for this window any more. Every permission ask held here that came
    /// over `link` is let go of as [`Left::Lost`], as one whose host said it left is
    /// ([`Heard::Left`]), so the window's Ask goes and an answer to it says why. Each `secret
    /// exec`'s input ends here, one taken but not yet begun too, so whatever waits on its asker
    /// hears that it went: a run on a pool's runner lets go of the person's Ask and reads no
    /// vault. The link the lines come over stays, and what comes over it next is taken as before.
    /// Lost over a link the lines no longer come over, no input changes, as [`Self::unlinked`]
    /// does.
    pub fn lost_its_host(&self, link: u64) {
        self.let_go_of_the_asks_over(link);
        let Some((_on, mut inputs)) = self.inputs_on(link) else {
            return;
        };
        let execs: Vec<u64> = inputs.by_exec.keys().copied().collect();
        for exec in execs {
            inputs.input_ended(exec);
        }
    }

    /// Lets go of every permission ask that came over `link`, as [`Left::Lost`].
    fn let_go_of_the_asks_over(&self, link: u64) {
        let going: Vec<LetGo> = {
            let mut held = lock(&self.held);
            // One taken and not yet held is let go of as it is held.
            for (_, hold) in held.iter_mut().filter(|((on, _), _)| *on == link) {
                if matches!(hold, Hold::Taken) {
                    *hold = Hold::Gone(Left::Lost);
                }
            }
            held.extract_if(|(on, _), hold| *on == link && matches!(hold, Hold::Holding(_)))
                .filter_map(|(_, hold)| match hold {
                    Hold::Holding(left) => Some(left),
                    _ => None,
                })
                .collect()
        };
        // Told out of the hold: the window's hearing takes its own locks.
        for left in going {
            left(Left::Lost);
        }
    }

    /// **Takes line `id`, heard over link `link`, in the order the lines came**, before it is
    /// heard ([`Heeding::hear`]), which for a line that waits is on a thread of its own: a
    /// `secret exec` is tracked from here, so input that comes for it before it begins is kept
    /// for it (#2571). False where it is not to be heard, and its host was told through `reply`
    /// that it ended: an exec from a link other than the current one, one under a number taken
    /// already, or one its chat or the link has no room for, whose asker is told why. Every
    /// other line is taken.
    pub fn admit(&self, link: u64, id: u64, heard: &Heard, reply: &Reply) -> bool {
        // A permission ask is known from here, so a host lost before it is held lets it go too.
        if let Heard::Permission(_) = heard {
            lock(&self.held).insert((link, id), Hold::Taken);
            return true;
        }
        let Heard::SecretExec(ask) = heard else {
            return true;
        };
        let tracked = self.inputs_on(link).and_then(|(_on, mut inputs)| {
            // The host numbers each line once on a link.
            (!inputs.by_exec.contains_key(&id)).then(|| {
                inputs.track(
                    id,
                    Input::Early {
                        chat: ask.chat,
                        lines: Vec::new(),
                        bytes: 0,
                        ending: Ending::Open,
                    },
                )
            })
        });
        match tracked {
            Some(true) => return true,
            Some(false) => brokered::refused(
                Box::new(Frames {
                    reply: Arc::clone(reply),
                    pending: Vec::new(),
                }),
                TOO_MANY_SECRET_EXECS.to_owned(),
            ),
            None => {}
        }
        reply(Replied::Ended);
        false
    }

    /// The `secret exec` or permission ask handed on as `id` over link `link` will not be heard
    /// here (the thread it was to be heard on could not be had): what still comes for it is
    /// dropped, and the host is told it ended.
    pub fn not_begun(&self, link: u64, id: u64, reply: &Reply) {
        lock(&self.held).remove(&(link, id));
        if let Some((_on, mut inputs)) = self.inputs_on(link) {
            inputs.untrack(id);
        }
        reply(Replied::Ended);
    }

    /// The `secret exec` inputs, where `link` is the link the lines come over now: held with
    /// the link, so the link cannot change while they are changed.
    fn inputs_on(&self, link: u64) -> Option<InputsOn<'_>> {
        let on = lock(&self.link);
        if *on != Some(link) {
            return None;
        }
        let inputs = lock(&self.inputs);
        Some((on, inputs))
    }

    /// Whether hearing `heard` may wait as long as a person takes, or a command runs: such a
    /// line is heard on a thread of its own. Every other is heard at once and in order.
    pub fn waits(heard: &Heard) -> bool {
        matches!(
            heard,
            Heard::Ask { .. } | Heard::Permission(_) | Heard::SecretExec(_)
        )
    }

    /// Whether the asker on hook connection `connection` hung up while its ask was answered.
    pub fn asker_gone(&self, connection: u64) -> bool {
        lock(&self.gone).contains(&connection)
    }

    /// Hears the line handed on as `id` over link `link`, and replies through `reply`: returns
    /// once it is heard, which for an ask, a permission ask or a `secret exec` is once it is
    /// answered or ended. A `secret exec`, or its input, from a link other than the one the lines
    /// come over now is of a host that went or started again: it is dropped, and the exec told
    /// to its host as ended.
    pub fn hear(&self, link: u64, id: u64, heard: Heard, reply: Reply) {
        // What the hearing took, with what it would have recorded carried back to the host.
        let taken = |heard: (io::Result<()>, Option<Entry>)| match heard {
            (Ok(()), Some(entry)) => Replied::Record(entry),
            (Ok(()), None) => Replied::Taken,
            (Err(why), _) => Replied::NotTaken {
                why: why.to_string(),
            },
        };
        match heard {
            Heard::Report(report) => reply(taken(carrying(|| (self.hearing.each)(report)))),
            Heard::Ask {
                connection,
                mut ask,
                alive,
                tells,
                kept_at_home,
            } => {
                if let Ask::VaultValueRead(read) = &mut ask {
                    read.kept_at_home = kept_at_home;
                }
                // Whatever runs the ask beats this as it would the asker's own (#4161).
                let pulse = alive.then(|| {
                    let reply = Arc::clone(&reply);
                    super::alive::Pulse::telling(move |said| {
                        reply(match said.filter(|_| tells) {
                            Some(said) => Replied::Waiting {
                                said: said.to_owned(),
                            },
                            None => Replied::Alive,
                        });
                        true
                    })
                });
                let answer =
                    super::alive::within(pulse.as_ref(), || (self.hearing.answer)(connection, ask));
                if let Some(pulse) = &pulse {
                    pulse.end();
                }
                lock(&self.gone).remove(&connection);
                reply(Replied::Answer(answer));
            }
            Heard::StartedByHand(notice) => (self.hearing.noticed)(notice),
            Heard::Saved(saved) => (self.hearing.saved)(saved),
            Heard::Refused(refused) => {
                reply(taken(carrying(|| (self.hearing.refused)(refused))));
            }
            Heard::Tool(call) => reply(taken(carrying(|| (self.hearing.tool)(call)))),
            Heard::Touching(touching) => (self.hearing.touching)(touching),
            Heard::Blocked(blocked) => (self.hearing.blocked)(blocked),
            Heard::Doing(doing) => (self.hearing.doing)(doing),
            Heard::Output(output) => (self.hearing.output)(output),
            Heard::Reason(said) => (self.hearing.reason)(said),
            // The window takes it as it comes, ahead of this hearing: no socket line is one.
            Heard::Committed(_)
            | Heard::Undeclared(_)
            | Heard::ValueUntaken(_)
            | Heard::MemoryEnded(_)
            | Heard::PromptLate(_) => {}
            Heard::Permission(asked) => self.hold((link, id), asked, &reply),
            Heard::Left { of, closed } => {
                let why = if closed { Left::Closed } else { Left::TimedOut };
                let left = {
                    let mut held = lock(&self.held);
                    match held.get_mut(&(link, of)) {
                        Some(hold @ Hold::Taken) => {
                            // Not yet held: it is never raised.
                            *hold = Hold::Gone(why);
                            None
                        }
                        Some(Hold::Holding(_)) => held.remove(&(link, of)),
                        _ => None,
                    }
                };
                if let Some(Hold::Holding(left)) = left {
                    left(why);
                }
            }
            Heard::AskerGone { connection } => {
                lock(&self.gone).insert(connection);
            }
            Heard::SecretExec(ask) => self.secret_exec(link, id, ask, reply),
            Heard::Input { of, line } => self.input(link, of, line),
            Heard::InputEnded { of } => {
                if let Some((_on, mut inputs)) = self.inputs_on(link) {
                    inputs.input_ended(of);
                }
            }
        }
    }

    /// One line of the input to the `secret exec` handed on as `of`, over link `link`.
    fn input(&self, link: u64, of: u64, line: String) {
        if let Some((_on, mut inputs)) = self.inputs_on(link) {
            inputs.input(of, line);
        }
    }

    /// Holds a permission ask, handed on as `id` over its link, here until it is answered, the
    /// host lets it go or is lost, or it is past its deadline.
    fn hold(&self, id: (u64, u64), asked: PermissionAsked, reply: &Reply) {
        // Its host lost, or its hook gone, since its line was taken: the window never raises it.
        if matches!(lock(&self.held).get(&id), Some(Hold::Gone(_))) {
            lock(&self.held).remove(&id);
            reply(Replied::Ended);
            return;
        }
        let Some(Waiting {
            answered,
            until,
            left,
        }) = (self.hearing.permission)(asked)
        else {
            lock(&self.held).remove(&id);
            reply(Replied::NotHeld);
            return;
        };
        // Gone while the window raised it: it goes as it came.
        let gone = {
            let mut held = lock(&self.held);
            match held.insert(id, Hold::Holding(left)) {
                Some(Hold::Gone(why)) => held.remove(&id).map(|hold| (why, hold)),
                _ => None,
            }
        };
        if let Some((why, Hold::Holding(left))) = gone {
            left(why);
            reply(Replied::Ended);
            return;
        }
        reply(Replied::Held {
            until_ms: u64::try_from(until.as_millis()).unwrap_or(u64::MAX),
        });
        let began = Instant::now();
        loop {
            match answered.recv_timeout(A_HELD_ASK_IS_LOOKED_AT_EVERY) {
                Ok(choice) => {
                    lock(&self.held).remove(&id);
                    reply(Replied::Chosen(choice));
                    return;
                }
                // Nothing here will answer it.
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    lock(&self.held).remove(&id);
                    reply(Replied::Ended);
                    return;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // The host let it go, and said so.
                    if !lock(&self.held).contains_key(&id) {
                        return;
                    }
                    if began.elapsed() >= until + A_HELD_ASK_OUTLIVES_ITS_DEADLINE_BY {
                        let left = lock(&self.held).remove(&id);
                        if let Some(Hold::Holding(left)) = left {
                            left(Left::TimedOut);
                        }
                        reply(Replied::Ended);
                        return;
                    }
                }
            }
        }
    }

    /// Runs a `secret exec` here, its input the lines the host hands on, its frames replied.
    fn secret_exec(&self, link: u64, id: u64, ask: brokered::Ask, reply: Reply) {
        let exec = self.execs.fetch_add(1, Ordering::Relaxed);
        let (to, lines) = mpsc::channel();
        let begun = self
            .inputs_on(link)
            .is_some_and(|(_on, mut inputs)| inputs.begin(id, ask.chat, exec, to));
        if !begun {
            reply(Replied::Ended);
            return;
        }
        let reader = Box::new(std::io::BufReader::new(Lines {
            lines,
            pending: Vec::new(),
            at: 0,
        }));
        let writer = Box::new(Frames {
            reply: Arc::clone(&reply),
            pending: Vec::new(),
        });
        // Untracked and told ended however the command's run ends, a panic too.
        let _finishing = Finishing {
            heeding: self,
            id,
            exec,
            reply: Arc::clone(&reply),
        };
        // What the hearing may send its values through, once, for a run its chat's host runs
        // (#2047).
        handing(reply, || (self.hearing.secret_exec)(ask, reader, writer));
    }
}

/// **What ends a `secret exec` run here** as it goes, however its run ends: it is no longer
/// tracked, and its host is told it ended.
struct Finishing<'a> {
    heeding: &'a Heeding,
    id: u64,
    exec: u64,
    reply: Reply,
}

impl Drop for Finishing<'_> {
    fn drop(&mut self) {
        // Only this exec's own: a link to a host started again may have handed on another
        // under the same number since.
        lock(&self.heeding.inputs).finished(self.id, self.exec);
        (self.reply)(Replied::Ended);
    }
}

/// A `secret exec`'s input, as the lines the host hands on, each ended again by its newline.
struct Lines {
    lines: mpsc::Receiver<String>,
    pending: Vec<u8>,
    at: usize,
}

impl Read for Lines {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.pending.len() {
            let Ok(line) = self.lines.recv() else {
                return Ok(0);
            };
            self.pending = line.into_bytes();
            self.pending.push(b'\n');
            self.at = 0;
        }
        let read = buf.len().min(self.pending.len() - self.at);
        buf[..read].copy_from_slice(&self.pending[self.at..self.at + read]);
        self.at += read;
        Ok(read)
    }
}

/// What a `secret exec`'s command writes to its asker, replied a whole line at a time, so no
/// character is split between two replies.
struct Frames {
    reply: Reply,
    pending: Vec<u8>,
}

impl Frames {
    fn send(&mut self, upto: usize) {
        let text: Vec<u8> = self.pending.drain(..upto).collect();
        (self.reply)(Replied::Wrote {
            text: String::from_utf8_lossy(&text).into_owned(),
        });
    }
}

impl Write for Frames {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(buf);
        if let Some(last) = self.pending.iter().rposition(|byte| *byte == b'\n') {
            self.send(last + 1);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            let all = self.pending.len();
            self.send(all);
        }
        Ok(())
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// Whether `entry`, sent back with the reply to `heard`, is the record of that line: the same
/// kind of line, saying what it said, of the same chat. Nothing else is written through a
/// line's reply.
fn of_the_line(entry: &Entry, heard: &Heard) -> bool {
    match (entry, heard) {
        (Entry::Report { report, .. }, Heard::Report(line)) => report == line,
        (Entry::Tool { call, .. }, Heard::Tool(line)) => call == line,
        (Entry::Refused { chat, .. }, Heard::Refused(line)) => *chat == line.chat,
        _ => false,
    }
}

thread_local! {
    /// What replies to the `secret exec` this thread's hearing runs, while it runs one the host
    /// handed on (#2047): what [`hand_values`] sends the values through.
    static EXEC_REPLY: RefCell<Option<Reply>> = const { RefCell::new(None) };
}

/// **Runs `hear` with `reply` as what [`hand_values`] sends through on this thread** (#2047),
/// and with nothing once it returns, a panic too.
fn handing<T>(reply: Reply, hear: impl FnOnce() -> T) -> T {
    /// Clears what [`hand_values`] sends through as it is dropped.
    struct Cleared;
    impl Drop for Cleared {
        fn drop(&mut self) {
            EXEC_REPLY.with(|slot| *slot.borrow_mut() = None);
        }
    }
    EXEC_REPLY.with(|slot| *slot.borrow_mut() = Some(reply));
    let _cleared = Cleared;
    hear()
}

/// **Sends `handed`, the values of the `secret exec` this thread's hearing is running, to the
/// host that handed it on** (#2047), which runs it itself on them: what the window does for a
/// runner chat's declared tool once its gate has passed. Once for the exec: `handed` is given
/// back, and nothing sent, where this thread runs no exec a host handed on or sent its values
/// already.
pub fn hand_values(handed: brokered::Handed) -> Result<(), brokered::Handed> {
    match EXEC_REPLY.with(|slot| slot.borrow_mut().take()) {
        Some(reply) => {
            reply(Replied::Handed(handed));
            Ok(())
        }
        None => Err(handed),
    }
}

thread_local! {
    /// What the line this thread's hearing hears has asked to be recorded, while the window
    /// hears one the host handed on ([`carrying`]): `None` when no such line is being heard.
    static CARRIED: RefCell<Option<Option<Entry>>> = const { RefCell::new(None) };
}

/// **Carries `entry` back to the host with the reply to the line this thread is hearing**
/// (#2003): the window's hearing asks the event log for `entry` where it hears a line the host
/// handed on, and the host, which writes the log, records it. `entry` is handed back where no
/// such line is being heard on this thread, or one was carried for it already: the window then
/// writes it as it writes anything else. `None` once it is carried.
pub fn carry(entry: Entry) -> Option<Entry> {
    CARRIED.with(|carried| match &mut *carried.borrow_mut() {
        Some(slot @ None) => {
            *slot = Some(entry);
            None
        }
        _ => Some(entry),
    })
}

/// Runs `hear` with a line being heard on this thread, and answers what it answered and the
/// entry it asked to be recorded ([`carry`]).
fn carrying<T>(hear: impl FnOnce() -> T) -> (T, Option<Entry>) {
    CARRIED.with(|carried| *carried.borrow_mut() = Some(None));
    let heard = hear();
    let entry = CARRIED.with(|carried| carried.borrow_mut().take().flatten());
    (heard, entry)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

mod carrying;
mod hosted;

pub use hosted::exec_waits_said;

/// A host's hearing whose asks are answered by `answer` in a window, on a thread of the window's
/// own, what crosses going as JSON: for a test of an ask that runs there (#4161).
#[cfg(test)]
pub(crate) fn to_a_window_answering(tokens: Arc<ChatTokens>, answer: super::Answerer) -> Hearing {
    let heeding = Arc::new(Heeding::new(Hearing {
        each: Box::new(|_| Ok(())),
        answer,
        noticed: Box::new(|_| {}),
        saved: Box::new(|_| {}),
        refused: Box::new(|_| Ok(())),
        tool: Box::new(|_| Ok(())),
        permission: Box::new(|_| None),
        blocked: Box::new(|_| {}),
        doing: Box::new(|_| {}),
        output: Box::new(|_| {}),
        touching: Box::new(|_| {}),
        secret_exec: Box::new(|_, _, writer| brokered::not_answered(writer)),
        serve: super::serve::refusing(),
        build_slot: crate::buildslots::unpooled(),
        reason: Box::new(|_| {}),
    }));
    heeding.linked(1);
    let host: Arc<Mutex<Option<Arc<Relaying>>>> = Arc::default();
    let relaying = Relaying::new({
        let host = Arc::clone(&host);
        Box::new(move |id, heard| {
            let heard: Heard =
                serde_json::from_str(&serde_json::to_string(heard).expect("said")).expect("read");
            let host = Arc::clone(&host);
            let reply: Reply = Arc::new(move |replied: Replied| {
                let replied: Replied =
                    serde_json::from_str(&serde_json::to_string(&replied).expect("said"))
                        .expect("read");
                let relaying = host.lock().expect("the host").clone().expect("a host");
                relaying.replied(id, replied);
            });
            let heeding = Arc::clone(&heeding);
            std::thread::spawn(move || heeding.hear(1, id, heard, reply));
            true
        })
    });
    *host.lock().expect("the host") = Some(Arc::clone(&relaying));
    relaying.hearing(tokens)
}

#[cfg(test)]
mod tests;
