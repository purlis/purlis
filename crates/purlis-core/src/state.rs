// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a chat's state is, and the only thing allowed to move it.
//!
//! Nothing here reads a harness's output (ADR 0018, spec decision 3). A state changes for
//! exactly two reasons: a harness hook reported an [`Event`], or the session's own program
//! exited — which is the process telling the app, not a screen charter read.
//!
//! [`run`] is where a RUN's state lives (ADR 0076): nine states, each move naming one cause.

pub mod children;
pub mod kept;
pub mod run;

pub use kept::{Keeper, Kept, Move};

use crate::harness::model::{Ask, Began, Item, Said, Session, Turn};
use crate::hookwire::Conversation;

/// A chat's state, as the sidebar draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// No state hook has ever reported. The harness carries none, or has not started.
    Unknown,
    /// A turn is in flight.
    Running,
    /// The harness has handed control back: it asked something, or its turn ended.
    Waiting,
    /// The session itself ended, and its program was content.
    Done,
    /// The session's program exited non-zero.
    Failed,
}

/// What a `SessionStart` was for, where the harness said.
///
/// Claude Code's payload carries `source`. Only two of its four values are a session
/// beginning; `compact` fires in the middle of a turn, and `clear` ends one. Guessing from
/// the state charter happened to be holding got one of the two wrong whichever way round it
/// was written, which is how this field came to be carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Started {
    /// A session is here: `startup`, or `resume`.
    Freshly,
    /// The conversation was cleared. The turn, if there was one, is over.
    Cleared,
    /// The conversation was compacted. Nothing about the turn changed.
    Compacted,
    /// No `source` was readable. Treated as a session beginning, which is what a
    /// `SessionStart` means when nothing says otherwise.
    #[default]
    Unsaid,
}

impl Started {
    /// Whether this is a session arriving, as opposed to something happening inside one.
    ///
    /// Read by the app's curation, which types a prompt only into a session that has just
    /// begun. It is answered by the neutral model ([`Event::said`]), so the board and the
    /// curation can never disagree about which `SessionStart` began a session.
    pub fn began_a_session(self) -> bool {
        let detail = Detail {
            started: self,
            ..Detail::default()
        };
        matches!(
            Event::SessionStart.said(detail),
            Said::Session(Session::Began(_))
        )
    }

    /// What Claude Code's `source` means, measured on 2.1.276 (`startup` seen live; the
    /// others are the harness's own documented values). Codex sends the same field with the
    /// same words — `startup`, and `resume` on `codex resume <id>`, both seen on codex-cli
    /// 0.147.0 (#27).
    pub fn of(source: Option<&str>) -> Self {
        match source {
            Some("startup" | "resume") => Self::Freshly,
            Some("clear") => Self::Cleared,
            Some("compact") => Self::Compacted,
            _ => Self::Unsaid,
        }
    }
}

/// What a `SessionEnd` was for, where the harness said.
///
/// **`/clear` fires `SessionEnd` before `SessionStart`, and this is measured, not assumed.**
/// On claude 2.1.276, typing `/clear` produces `SessionEnd(reason=clear)` on the old
/// conversation and then `SessionStart(source=clear)` on the new one, from the same process.
/// A `SessionEnd` that ends the chat would therefore end every cleared chat — the C6 "follow"
/// would be unreachable, and the chat would read `done` until its process exited. A review
/// predicted it from the `reason` field's existence; the measurement settled it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// The conversation was cleared. The SESSION did not end, and another begins at once.
    Cleared,
    /// The session itself is over.
    #[default]
    ForGood,
}

impl Ending {
    /// What Claude Code's `reason` means, measured on 2.1.276: `clear` seen live across a
    /// `/clear`, and `other` on the way out of a `-p` run.
    pub fn of(reason: Option<&str>) -> Self {
        match reason {
            Some("clear") => Self::Cleared,
            _ => Self::ForGood,
        }
    }
}

/// Everything a harness said about an event beyond its name.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Detail {
    pub started: Started,
    pub ending: Ending,
    /// On a `UserPromptSubmit`: the prompt was `/purlis-smart-close` ([`smart_close_typed`]). Never the
    /// prompt itself: the app hears one bit of it, and only this bit. Absent from an older hook,
    /// which reads as no. It never issues a pass on its own: the app issues one on the line the
    /// person typed into the chat's pane, and this bit can only withhold it (#1332, #1361).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smart_close: bool,
    /// The harness said it runs with its permission prompts off
    /// ([`crate::attendance::says_prompts_off`] of the payload's `permission_mode`): one bit,
    /// which the chat's attendance fact hears ([`crate::attendance::Fact::heard`], #1446, T1-22).
    /// It can only ever lower the fact, never raise it, so a line that leaves it out, as an
    /// older hook's does, takes nothing away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unattended: bool,
    /// The permission mode the chat's own harness said it runs in, as that harness's adapter
    /// reads the payload's `permission_mode` ([`crate::harness::HarnessAdapter::reported_mode`],
    /// #3787): the app keeps the last one said as the chat's
    /// [`crate::dispatchmode::Heard`], which a task it dispatches starts from. Absent where
    /// the payload names none, from an older hook, and on a harness whose word is not read,
    /// so the line is the one it always was and the record is left as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<crate::dispatchmode::Reported>,
    /// The Claude Code permission mode the payload's `permission_mode` names, as the measured
    /// strings read it ([`crate::attendance::ClaudeCodeMode`], T1-17): what the chat's
    /// [`crate::attendance::Fact`] hears. Only Claude Code's adapter reads it
    /// ([`crate::harness::HarnessAdapter::attendance_mode`]); absent on every other harness,
    /// where the payload names none, from an older hook, and on a line that cannot prove it
    /// came from the chat's armed hook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_code_mode: Option<crate::attendance::ClaudeCodeMode>,
    /// On a `Stop`: the harness said helpers of the chat's own are still at work in the
    /// background and will wake it ([`crate::hookwire::helpers_at_work`], #1626), so the turn
    /// has not handed the chat to the person. Absent from an older hook, and from a harness
    /// that does not say, which reads as no: the end of the turn is the person's, as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub helpers_at_work: bool,
    /// On a `Stop`: the work of its own the harness said the chat waits on, which wakes it
    /// ([`crate::ownwork`], #3878), so its turn's end is waiting and not the person's: in
    /// seconds from the turn's end, which the board stamps on the app's clock. Absent from an
    /// older hook, and from a harness that does not say, which reads as nothing (or as
    /// [`Detail::helpers_at_work`] says, from an older hook).
    #[serde(default, skip_serializing_if = "crate::ownwork::Said::is_nothing")]
    pub own_work: crate::ownwork::Said,
    /// On a `Notification`: the harness said it is the nudge of a chat sitting idle at its
    /// prompt, and not a permission or a question (Claude Code's `notification_type` of
    /// `idle_prompt`, #1626). Absent from an older hook, which reads the nudge as an ask, as
    /// before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub idle: bool,
    /// On a `Notification`: which prompt its terminal shows, or that it only informs (#1691,
    /// [`Notified`]). Absent from an older hook, which reads as a prompt of no kind, as before.
    #[serde(default, skip_serializing_if = "Notified::is_unsaid")]
    pub notified: Notified,
    /// On a `SessionStart`: the model the harness said the session runs on, as its provider
    /// names it (Claude Code's payload carries `model`). What a commit's `Assisted-by` names
    /// once the app has recorded it for the chat (ADR 0087 §6, #1021). Absent where the harness
    /// said none, from an older hook, and on every other event.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "Model::lenient"
    )]
    pub model: Option<Model>,
    /// On a `UserPromptSubmit`: which line starts the prompt holds, as a filter of their digests
    /// ([`crate::skillspan::PromptMarks`]), so a skill Use skill… typed is known to be in the
    /// prompt sent (#2775). Never the prompt itself, and never kept at rest
    /// ([`crate::hookwire::Report::at_rest`]). Absent from an older hook, and on every other
    /// event, which reads as holding nothing.
    #[serde(
        default,
        skip_serializing_if = "crate::skillspan::PromptMarks::is_empty"
    )]
    pub prompt_marks: crate::skillspan::PromptMarks,
    /// On a `UserPromptSubmit` of a harness whose prompt was measured: the digest of the whole
    /// prompt ([`crate::promptline::WholePrompt`]), so the session host knows that the line it
    /// typed is all there was in it (#10601). Never the prompt itself, never kept at rest
    /// ([`crate::hookwire::Report::at_rest`]) and never on a board
    /// ([`crate::hookwire::Report::without_its_digest`]). Absent from an older hook, and on every
    /// other event, which proves nothing.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::promptline::WholePrompt::lenient"
    )]
    pub whole_prompt: Option<Box<crate::promptline::WholePrompt>>,
    /// On a `StopFailure`: which kind of error ended the turn, as the harness's own category
    /// names it (#5718). Absent on every other event, and from an older hook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<Failed>,
    /// On a `StopFailure`: the harness's own category names its sign-in as what was refused (Claude
    /// Code's `authentication_failed`, #10438), so every chat on the profile is refused until it is
    /// signed in again. Beside [`Detail::failed`] and not a kind of it, which an older purlis would
    /// not read. Absent on every other event, and from an older hook.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sign_in_refused: bool,
    /// On a `Stop`: the harness said this turn ended before, and that a hook had stopped it from
    /// ending (`stop_hook_active`), so what was heard between belongs to it (#10601). Absent on
    /// every other event, and from an older hook.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub went_on: bool,
    /// The folder the chat's harness says it works in now, as its adapter reads the payload's
    /// `cwd` ([`crate::harness::HarnessAdapter::reported_folder`], #6367): where a relative path
    /// in its pane starts ([`crate::panelinks::folder`]), and nothing else. Never kept at rest
    /// ([`crate::hookwire::Report::at_rest`]). Absent from an older hook, on a harness whose word
    /// is not read, and where the payload names no plain absolute folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<std::path::PathBuf>,
}

impl Detail {
    /// On a `Stop`: whether the chat's own work is still out, which may wake it for a turn no line
    /// began.
    pub fn work_is_out(&self) -> bool {
        self.helpers_at_work || !self.own_work.is_nothing()
    }
}

/// **Which kind of error ended a turn** (#5718), read from the harness's own category of it
/// (Claude Code's `StopFailure` `error`), never from what it printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failed {
    /// Its usage limit was reached (`rate_limit`).
    UsageLimit,
    /// It could not reach its service (`server_error`, which Claude Code names a connection's
    /// failure by).
    Unreachable,
    /// Any other: a service at capacity, a sign-in, a bill, a request it refused, or one purlis
    /// does not know.
    Other,
}

impl Failed {
    /// The kind the category `error` names.
    pub fn of(error: Option<&str>) -> Self {
        match error {
            Some("rate_limit") => Self::UsageLimit,
            Some("server_error") => Self::Unreachable,
            _ => Self::Other,
        }
    }
}

/// **What a harness's notification says it is** (#1691): a prompt its terminal shows, of the
/// kind it names, or a notice that asks nothing. Read from Claude Code's `notification_type`
/// ([`crate::hookwire::Report::read`]); the idle nudge is [`Detail::idle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notified {
    /// It said no kind, or one purlis does not know: a prompt, so nothing waits unseen.
    #[default]
    Unsaid,
    /// A prompt of this kind.
    Asks(crate::harness::model::Prompt),
    /// Something told that asks nothing: no state moves on it.
    Informs,
    /// The prompt it showed was answered (a form's answer sent): the turn goes on.
    Answered,
}

impl Notified {
    fn is_unsaid(&self) -> bool {
        *self == Self::Unsaid
    }
}

/// A model's name as a harness reported it: one word of printable ASCII, at most
/// [`Model::MOST`] bytes, so it can stand on one trailer line (`Assisted-by: <harness>:<model>`).
///
/// Held inline so a [`Detail`] stays `Copy`. A name that is not one such word is no name: it
/// is never cut to fit, because a model shown without its tail is another model.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Model {
    len: u8,
    bytes: [u8; Model::MOST],
}

impl Model {
    /// The longest name kept: what is left of a provenance trailer value's 100 bytes once
    /// the longest harness word and its colon (`claude-code:`) stand in front of it, so
    /// `Assisted-by: <harness>:<model>` always fits the bound its reader holds it to.
    pub const MOST: usize = 100 - "claude-code:".len();

    /// `name` where it is one word of printable ASCII no longer than [`Self::MOST`].
    pub fn new(name: &str) -> Option<Self> {
        let raw = name.as_bytes();
        if raw.is_empty() || raw.len() > Self::MOST || !raw.iter().all(u8::is_ascii_graphic) {
            return None;
        }
        let mut bytes = [0; Self::MOST];
        bytes[..raw.len()].copy_from_slice(raw);
        Some(Self {
            len: u8::try_from(raw.len()).ok()?,
            bytes,
        })
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        // Only ASCII is ever kept, so this cannot fail.
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }

    /// A line's `model`, read leniently: a value that is not a name reads as none, and never
    /// costs the rest of the line.
    fn lenient<'de, D: serde::Deserializer<'de>>(into: D) -> Result<Option<Self>, D::Error> {
        let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(into)?;
        Ok(value
            .as_ref()
            .and_then(serde_json::Value::as_str)
            .and_then(Self::new))
    }
}

impl std::fmt::Debug for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Model").field(&self.as_str()).finish()
    }
}

impl serde::Serialize for Model {
    fn serialize<S: serde::Serializer>(&self, into: S) -> Result<S::Ok, S::Error> {
        into.serialize_str(self.as_str())
    }
}

/// Whether a prompt a harness hands its `UserPromptSubmit` hook is the person typing purlis's
/// smart-close skill as a slash command: `/purlis-smart-close`, or with the plugin's prefix
/// (`/purlis:purlis-smart-close`), or by a name that reads as it (`/purlis:smart-close`, the old
/// prefix's), alone or with words after it. Anything else, a sentence that only mentions it or a
/// bare `/smart-close`, which is any skill's name, included, is not (#1332).
pub fn smart_close_typed(prompt: &str) -> bool {
    let Some(command) = prompt.split_whitespace().next() else {
        return false;
    };
    let Some(command) = command.strip_prefix('/') else {
        return false;
    };
    command == SMART_CLOSE_SKILL
        || matches!(
            purlis_skills::Reference::parse(command),
            Some(purlis_skills::Reference::BuiltIn(name)) if name == SMART_CLOSE_SKILL
        )
}

/// The smart-close skill's name, as a person types it after the `/`.
pub const SMART_CLOSE_SKILL: &str = "purlis-smart-close";

/// A state-carrying hook, by the event a harness fires it on.
///
/// On the wire it is the word `charter hook` takes, so a report is readable by eye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// A session began — or was cleared, or compacted. [`Report::started`] says which.
    SessionStart,
    UserPromptSubmit,
    Notification,
    SubagentStop,
    Stop,
    /// **A turn an API error ended**, in place of its `Stop` (#5718): [`Detail::failed`] says
    /// which kind of error, as the harness named it.
    StopFailure,
    SessionEnd,
}

impl Event {
    /// The event this word names, or none. The word is what `charter hook <word>` takes, and
    /// it is the harness's own event name lowercased — the shape the Python charter's
    /// `hooks/hooks.json` already uses (`charter hook sessionstart`).
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "sessionstart" => Self::SessionStart,
            "userpromptsubmit" => Self::UserPromptSubmit,
            "notification" => Self::Notification,
            "subagentstop" => Self::SubagentStop,
            "stop" => Self::Stop,
            "stopfailure" => Self::StopFailure,
            "sessionend" => Self::SessionEnd,
            // Every other word is a TOOL hook (`hookreg`), answered by the guards and never
            // reported: a tool call carries no chat state the app draws.
            _ => return None,
        })
    }

    /// What this hook word means in the neutral harness model (ADR 0073), with `detail`, what
    /// its payload said beyond the event's name.
    ///
    /// The words are charter's own, the same for every harness: each adapter's hooks run
    /// `charter hook <word>`, so this reading is not any one harness's. It sits beside the
    /// words, so the model knows nothing of them.
    pub fn said(self, detail: Detail) -> Said {
        match self {
            Self::SessionStart => Said::Session(match detail.started {
                Started::Freshly | Started::Unsaid => Session::Began(Began::Fresh),
                Started::Cleared => Session::Began(Began::Cleared),
                Started::Compacted => Session::Compacted,
            }),
            Self::UserPromptSubmit => Said::Turn(Turn::Began),
            Self::Notification if detail.idle => Said::Turn(Turn::SitsIdle),
            Self::Notification => match detail.notified {
                Notified::Informs => Said::Item(Item::Told),
                Notified::Answered => Said::Item(Item::Answered),
                Notified::Asks(prompt) => Said::Ask(Ask {
                    prompt,
                    ..Ask::default()
                }),
                Notified::Unsaid => Said::Ask(Ask::default()),
            },
            Self::SubagentStop => Said::Item(Item::ChildEnded),
            Self::Stop if !detail.own_work.is_nothing() => {
                Said::Turn(Turn::WaitsOnItsOwnWork(detail.own_work))
            }
            // An older hook's line, which said only that helpers were at work (#1626).
            Self::Stop if detail.helpers_at_work => Said::Turn(Turn::WaitsOnItsOwnWork(
                crate::ownwork::Said::helpers_of_an_older_hook(),
            )),
            Self::Stop => Said::Turn(Turn::Ended),
            // An error ended the turn: the next move is the person's, as at any turn's end.
            Self::StopFailure => Said::Turn(Turn::Ended),
            Self::SessionEnd => Said::Session(match detail.ending {
                Ending::Cleared => Session::ClearedAway,
                Ending::ForGood => Session::Ended,
            }),
        }
    }

    /// The word `charter hook` takes for this event.
    pub fn word(self) -> &'static str {
        match self {
            Self::SessionStart => "sessionstart",
            Self::UserPromptSubmit => "userpromptsubmit",
            Self::Notification => "notification",
            Self::SubagentStop => "subagentstop",
            Self::Stop => "stop",
            Self::StopFailure => "stopfailure",
            Self::SessionEnd => "sessionend",
        }
    }
}

/// Why a chat needs the person when no hook of its own says so (#1448): something the app
/// found out about it. Each is a needs-you item on that chat, which says the reason, until the
/// chat's next prompt, the person's Ignore, or the chat's end.
///
/// **Where a new reason goes.** A chat waiting on a dispatch grant is the next one (#1437): a
/// variant here, raised with [`Board::needs`], and a sentence for it in the window.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    /// The chat reported, and its report has nowhere to go: the chat that asked for it,
    /// `asker` as the person saw it, has gone. The report is kept for that chat's workspace.
    ReportUndelivered { asker: String },
    /// The chat asked purlis to update the project's root (`purlis worktree update`), and the
    /// update was left for a reason no chat can settle: a file the chat's sandbox denies, a
    /// conflict, a project not put back ([`crate::planegit::Left::needs_the_person`], #3877).
    /// Bringing the remote's commits in is then the person's to do, with the window's Update
    /// (qw348). Raised by the app from its own answer, so its words are the app's and never
    /// the chat's. The guard's refusal of a git command that would update the root raises
    /// nothing: it names that command, which the chat runs itself.
    RootUpdateRefused,
}

/// **What a chat whose turn has ended is waiting on that is not the person** (#1491), as the
/// app's own records say at the moment its harness speaks: the tasks below it, and the chat
/// that dispatched it. The board holds no lineage of its own, so whoever applies a report says
/// ([`Board::reported_while`]); a report applied with nothing said waits on nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Waits {
    /// How many tasks below it, at any depth, are still working, asking, or owing a report.
    pub tasks: u32,
    /// Whether it is a task paused on a question to the chat that dispatched it: that chat is
    /// the one who can answer, and its row reads `asking <chat>`. Only while that chat is open
    /// and its program runs: a question to a chat that has gone is nobody's to answer.
    pub its_asker: bool,
    /// **Whether it is a task the chat that dispatched it waits on** (#6036, ADR 0107, ADR 0121
    /// decision 2): a task reports to that chat, so the end of any turn of its, an answer to a
    /// follow-up included, is that chat's next move and not the person's, while that chat is
    /// open and its program runs. What it asks the person directly (a prompt mid-turn, a secret,
    /// a sandbox block) is an ask of its own all the same. A task the person asked for from a
    /// chat's tab is theirs, and so is one whose dispatcher has gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub its_dispatcher: bool,
    /// Whether a line of purlis's own is about to start a turn of it: a report or a question
    /// landed that it has not been told of and it takes a line, or the line was typed and its
    /// harness has not yet said the turn began. The end of this turn is then not the person's:
    /// the next turn starts by itself, and its end is.
    pub line_coming: bool,
    /// Whether its turn ended waiting on the person's answer to a sandbox block's Notice raised
    /// in it (#1663): that is an ask, so a turn ended on work of its own is the person's at
    /// once (#3878). Not something other than the person, so never [`Waits::on_something`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_a_notice: bool,
    /// **Whether the turn that begins now is a background turn** (#4562): a line of purlis's own
    /// or the chat's own work began it, and the person sent nothing since. Asked of a
    /// `UserPromptSubmit`. A wait on the person holds through such a turn ([`Chat::over_a_wait`]);
    /// any other begun turn is their reply, and ends the wait.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background_turn: bool,
    /// **The app's clock as it applies this**, in seconds since 1970, or 0 where it said none
    /// (#3878): what a turn's end on work of its own is stamped at ([`crate::ownwork::Said::at`]).
    /// The board reads no clock of its own, so a move replayed elsewhere stamps the same.
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub now: i64,
}

fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

impl Waits {
    /// Whether the end of its turn leaves the next move with somebody other than the person.
    pub fn on_something(self) -> bool {
        self.tasks > 0 || self.its_asker || self.its_dispatcher || self.line_coming
    }
}

/// **A task that came to nothing, as the chat that asked for it is flagged for it** (#1491,
/// V100-15): it failed, it ended without a report, or it did not start. A needs-you item on
/// the asking chat that says which task and why, whatever that chat and its other tasks are
/// doing. A task that finished as done, or was cancelled, is none: it changes a count.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FailedTask {
    /// What names this failure, and nothing else does: its dispatch record's id, which its
    /// finished row carries too, or a word of the app's own for a task that never had a
    /// record. Two tasks of one name are two failures.
    pub id: String,
    /// The task's chat, by number, where it is still open (a task that reported blocked
    /// stays open as the chat it is): what going to the failure shows.
    pub chat: Option<u32>,
    /// The task, by the name the person sees it under.
    pub task: String,
    /// Which of the three it was.
    pub how: HowFailed,
    /// Why, in a few words ([`FailedTask::in_a_few_words`]): what its report said, or what
    /// refused its start. Empty where nothing says.
    pub why: String,
}

/// How a task came to nothing ([`FailedTask`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowFailed {
    /// It reported that it failed, or that it was blocked: it did not do the work.
    Failed,
    /// Its program ended while it still owed its report.
    Unreported,
    /// It was asked for and never started.
    DidNotStart,
    /// Its turns ended without a report, and purlis sent its last message in its place
    /// (#1981): the person reads what it said, since the task did not send it as its report.
    LastMessage,
}

impl HowFailed {
    /// The word the window is sent for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Unreported => "unreported",
            Self::DidNotStart => "did_not_start",
            Self::LastMessage => "last_message",
        }
    }
}

impl FailedTask {
    /// The most characters of a reason an item says: a few words, never a report.
    pub const WHY_AT_MOST: usize = 60;

    /// The failure `id` names: `task` came to nothing as `how`, for `why` cut to a few words.
    pub fn new(id: &str, task: &str, how: HowFailed, why: &str) -> Self {
        Self {
            id: id.to_owned(),
            chat: None,
            task: task.to_owned(),
            how,
            why: Self::in_a_few_words(why),
        }
    }

    /// `text` as a few words: its first line that says anything, on one line, cut at
    /// [`Self::WHY_AT_MOST`] characters with an ellipsis where it was longer.
    pub fn in_a_few_words(text: &str) -> String {
        let line = text
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .find(|line| !line.is_empty())
            .unwrap_or_default();
        if line.chars().count() <= Self::WHY_AT_MOST {
            return line;
        }
        let cut: String = line.chars().take(Self::WHY_AT_MOST - 1).collect();
        format!("{}…", cut.trim_end())
    }

    /// This failure, of a task whose chat `chat` is still open.
    #[must_use]
    pub fn of_open_chat(mut self, chat: u32) -> Self {
        self.chat = Some(chat);
        self
    }
}

/// Where a chat stands with the person at one moment ([`Board::standing`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// Whether it is in the needs-you queue.
    pub queued: bool,
    /// How many reasons of the app's own it is there for.
    pub reasons: usize,
}

/// **Whether a move from `was` to `now` raised something for the person** (#1491): the chat
/// came into the queue, or a reason was added to one already in it (a second task failed, a
/// commit was refused). A chat that only moved while its item stood raised nothing, and
/// neither did one that left the queue.
pub fn raised(was: Standing, now: Standing) -> bool {
    now.queued && (!was.queued || now.reasons > was.reasons)
}

/// One chat's state, and everything that is allowed to move it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Chat {
    state: State,
    /// Whether the harness has asked for the operator, as opposed to merely not running.
    needs_you: bool,
    /// Whether the session's program is gone. Hooks run as the harness's children and can
    /// outlive it by a moment; one that lands afterwards must not resurrect the chat.
    ///
    /// **Only [`Chat::exited`] sets this, and that is the fix for a defect a review found.**
    /// `SessionEnd` used to set it too, which made a cleared chat unreachable for the rest of
    /// its life — and let anything in the chat's own process tree freeze a WORKING chat at
    /// `done` with one forged report. The exit status comes from the operating system and
    /// cannot be forged, and it already does this job: it overwrites whatever the board
    /// holds, so a dead chat can never look alive.
    ended: bool,
    /// The chats that have reported back to this one since it was last prompted, by the name
    /// the operator sees them under (charter-app#259). The report itself reaches this chat's
    /// next turn as context, which is why the next prompt is what clears them. **Not a
    /// needs-you item** (#1448): a report goes to the chat that asked, not to the person. A
    /// chat that is in the queue for a reason of its own says `<child> reported back` there.
    reports: Vec<String>,
    /// The chats this one started that the operator stopped since it was last prompted, by
    /// name (#1448). purlis's own word, kept apart from `reports`, which are what chats said:
    /// the row says `<child> was stopped`. No needs-you item, and cleared as reports are.
    stopped: Vec<String>,
    /// Why the chat needs the person when no hook of its own said so ([`Need`], #1448).
    needs: Vec<Need>,
    /// Whether the chat has reported to the chat that asked, in the turn it is in (#1448). Its
    /// turn ending then waits on that chat and not on the person, so it raises no needs-you
    /// item. The next prompt starts new work and clears it.
    reported: bool,
    /// The commits of this chat charter's `pre-commit` refused since it was last prompted, each
    /// as the one masked line the item says (SQ-16, [`crate::diffscan`]). A needs-you item of
    /// its own kind, like a report back, and the next prompt clears them the same way.
    refusals: Vec<String>,
    /// Whether the chat stopped in the middle of a turn to ask the operator something — a
    /// permission or a question — and the turn has not ended since (Smart close, ADR 0064).
    ///
    /// **A `Notification` while a turn runs, and only then.** Claude Code also nudges a chat
    /// left idle after its turn with a `Notification`, and that one asks nothing: the turn is
    /// over and the chat is only waiting. Both put the chat in the needs-you queue, which is
    /// why this is a fact of its own and not `needs_you`. Only while the chat still waits on
    /// that prompt is it part of what a reader is shown ([`Chat::waits_on_its_prompt`], #1601).
    asking: bool,
    /// The prompt its terminal shows while it asks, as its nudge named it (#1691): what a
    /// row says of it. Meaningful only while [`Chat::waits_on_its_prompt`].
    prompt: crate::harness::model::Prompt,
    /// Whether a tool of the chat's own began after it came to wait on its prompt (#1601): what
    /// a tool that comes back must follow to say the chat got past the prompt
    /// ([`Chat::tool_said`]). Cleared by each prompt it asks and each turn it begins.
    began_past_its_prompt: bool,
    /// Who asked the prompts it waits on (#1644): the chat itself, its helpers, or both.
    /// Meaningful only while [`Chat::waits_on_its_prompt`]; a fresh wait begins it anew.
    askers: Askers,
    /// How many prompts have started a turn of this chat since the app started it.
    turns: u32,
    /// The child agents of its current run, shown under it (FD-18, W8).
    children: children::Children,
    /// Whether its turn ended while it waited on something that is not the person ([`Waits`],
    /// #1491): a task below it still at work, or the answer of the chat that dispatched it. No
    /// needs-you item was raised for that end. Its next prompt clears it; [`Chat::rested`]
    /// turns it into the item when what it waited on is over and nothing will prompt it.
    held: bool,
    /// **What it waits on of its own** (#3878): its turn ended while helpers, monitors or a
    /// background command of its own were in flight, or a wake-up of its own was due
    /// ([`Turn::WaitsOnItsOwnWork`]). It is waiting, and no needs-you item was raised for that
    /// end. Its next turn, an ask and its end clear it; [`Chat::own_work_lapsed`] turns the end
    /// into what it would have been once the wait's limit passes with no wake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_work: Option<crate::ownwork::OwnWork>,
    /// **The wait on its own work a sandbox block's ask ended** ([`Chat::blocked_while_waiting`],
    /// R-290): given back if that ask is withdrawn ([`Chat::block_withdrawn`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blocked_over: Option<crate::ownwork::OwnWork>,
    /// **The turn it is in is a background turn, begun over a wait on the person** (#4562): the
    /// needs-you item it stood in stays, with its reasons, until the person answers. Meaningful
    /// only while the turn runs ([`Chat::background_turn`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    over_a_wait: bool,
    /// **Its own work is still out, though the wait on it ended for the person** (#4647): the
    /// wait lapsed ([`Chat::own_work_lapsed`]), a sandbox block's Notice went up during it
    /// ([`Chat::blocked_while_waiting`]), or one went up in the turn that ended on it. A turn
    /// that work wakes later is its own, not the person's reply ([`Chat::wakes_on_its_own_work`]).
    /// A turn that is no background turn, a turn's end and a new session forget it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    own_work_out: bool,
    /// **Its session said it was over for good, and nothing of it began since**: what tells a
    /// clean end from another where its program's exit code is lost ([`Board::program_ended`],
    /// #10269). Never an end of its own: only [`Chat::exited`] ends a chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    said_over: bool,
    /// The tasks it asked for that came to nothing and the person has not looked at yet
    /// ([`FailedTask`], #1491), oldest first. **Each is a needs-you item of its own kind, and
    /// its next prompt does not clear it**: the chat is typed a line when a report lands, so a
    /// reason its next turn cleared would be gone before anybody saw it. The person's look
    /// ([`Chat::failures_seen`]), their Ignore, a cleared row and the chat's end clear it.
    failed: Vec<FailedTask>,
}

/// What a reader of a chat is shown, so a move can be told from no move by comparing it before
/// and after ([`Chat::seen`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    state: State,
    background_turn: bool,
    needs_you: bool,
    waits_on_its_prompt: bool,
    reports: usize,
    refusals: usize,
    needs: usize,
    stopped: usize,
    failed: usize,
    own_work: Option<crate::ownwork::OwnWork>,
}

/// Who asked the prompts a chat waits on (#1644): the chat itself, and each helper of its that
/// asked and has not moved past its prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Askers {
    /// The chat itself asked.
    own: bool,
    /// The helpers that asked, by agent id, each with whether a tool of its own began since it
    /// asked (the chat's own `began_past_its_prompt` rule, per helper).
    helpers: Vec<(String, bool)>,
    /// **Those of them whose permission hook gave up** (R-204, Q266): the chat itself (`None`) or
    /// a helper, by agent id. The host would not hold the ask (too big, not its harness's, too
    /// late, or the 32-open cap), so that asker's prompt asks in the pane and nothing held
    /// answers it. Each is one that asked, and stands until that asker moves past its prompt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gave_up: Vec<Option<String>>,
}

impl Askers {
    /// `helper` asked, or the chat itself where it is `None`. A helper that asks again wants a
    /// tool of its own begun past this prompt too.
    fn add(&mut self, helper: Option<&str>) {
        match helper {
            None => self.own = true,
            Some(helper) => {
                self.helpers.retain(|(asked, _)| asked != helper);
                self.helpers.push((helper.to_owned(), false));
            }
        }
    }

    /// `helper`'s permission hook gave up, or the chat's own where it is `None` (R-204): it
    /// asked, and its prompt stands in the pane until it moves past it.
    fn hook_gave_up(&mut self, helper: Option<&str>) {
        self.add(helper);
        if !self
            .gave_up
            .iter()
            .any(|gave_up| gave_up.as_deref() == helper)
        {
            self.gave_up.push(helper.map(str::to_owned));
        }
    }

    /// Whether an asker's prompt asks in the pane, which nothing held answers.
    fn in_its_terminal(&self) -> bool {
        !self.gave_up.is_empty()
    }

    /// The chat's own tools went on past its prompt: its own prompt goes, the one its hook gave
    /// up on with it.
    fn own_went_on(&mut self) {
        self.own = false;
        self.gave_up.retain(Option::is_some);
    }

    /// An ask of `helper`'s, or the chat's own where it is `None`, was answered in the window
    /// (Q266): its prompt goes, unless its hook gave up on one, which stands in the pane.
    fn answered_in_the_window(&mut self, helper: Option<&str>) {
        if self
            .gave_up
            .iter()
            .any(|gave_up| gave_up.as_deref() == helper)
        {
            return;
        }
        match helper {
            None => self.own = false,
            Some(helper) => self.helpers.retain(|(asked, _)| asked != helper),
        }
    }

    /// An ask whose asker was not read was answered in the window: every prompt goes but those
    /// that ask in the pane.
    fn all_answered_in_the_window(&mut self) {
        let gave_up = &self.gave_up;
        self.own = gave_up.contains(&None);
        self.helpers.retain(|(helper, _)| {
            gave_up
                .iter()
                .any(|gave_up| gave_up.as_deref() == Some(helper.as_str()))
        });
    }

    /// `helper` asks no more, its prompt in the pane with it. Answers whether it was one that
    /// asked.
    fn helper_gone(&mut self, helper: &str) -> bool {
        self.gave_up
            .retain(|gave_up| gave_up.as_deref() != Some(helper));
        let was = self.helpers.len();
        self.helpers.retain(|(asked, _)| asked != helper);
        self.helpers.len() != was
    }

    /// A tool of helper `helper`'s own said `said`: whether that helper got past its prompt,
    /// by [`Chat::tool_said`]'s rule. It then asks no more.
    fn helper_tool_said(&mut self, helper: &str, said: &crate::doing::Said) -> bool {
        let Some((_, began)) = self.helpers.iter_mut().find(|(asked, _)| asked == helper) else {
            return false;
        };
        if said.starts_a_tool_of_its_own() {
            *began = true;
            return false;
        }
        said.goes_on_past_a_prompt() && *began && self.helper_gone(helper)
    }

    /// Whether nobody's prompt is open.
    fn nobody(&self) -> bool {
        !self.own && self.helpers.is_empty()
    }
}

impl Chat {
    /// A chat nothing has reported yet.
    pub fn new() -> Self {
        Self {
            state: State::Unknown,
            needs_you: false,
            ended: false,
            reports: Vec::new(),
            stopped: Vec::new(),
            needs: Vec::new(),
            reported: false,
            refusals: Vec::new(),
            asking: false,
            prompt: crate::harness::model::Prompt::Unsaid,
            began_past_its_prompt: false,
            askers: Askers::default(),
            turns: 0,
            children: children::Children::default(),
            held: false,
            own_work: None,
            blocked_over: None,
            over_a_wait: false,
            own_work_out: false,
            said_over: false,
            failed: Vec::new(),
        }
    }

    /// The child agents of the chat's current run, oldest first.
    pub fn children(&self) -> &[children::Child] {
        self.children.list()
    }

    /// A tool call of child agent `agent` was heard: it is at work, so a child that completed
    /// was given another turn (#2455). Answers whether anything a reader can see changed.
    pub fn child_heard(&mut self, agent: &str) -> bool {
        !self.ended && self.children.at_work(agent)
    }

    /// Child agent `agent` said `said`, on its parent's hooks. Answers whether anything a
    /// reader can see changed.
    ///
    /// **Only its ask is the chat's** (ADR 0076 §6): a child is never `input-required`, so
    /// what it asks the operator, the chat asks. Its own turn, its session and its end move
    /// the child alone, so a fan-out of sub-agents never blinks the chat out of `running`.
    ///
    /// A prompt or an ask says the child is at work: one that completed was given another
    /// turn, and works again (#2455). Anything else only says it is there.
    pub fn child_said(&mut self, agent: &str, said: &Said) -> bool {
        if self.ended {
            return false;
        }
        match said {
            Said::Item(Item::ChildEnded) => {
                let ended = self.children.ended(agent);
                self.helper_gone(agent) || ended
            }
            Said::Ask(ask) => {
                let working = self.children.at_work(agent);
                self.asked(ask, Waits::default(), Some(agent)) || working
            }
            Said::Turn(Turn::Began) => self.children.at_work(agent),
            _ => self.children.seen(agent),
        }
    }

    /// Whether the chat is asking the operator something in the middle of a turn: a
    /// permission or a question, never the nudge of a chat that has finished its turn.
    pub fn asking(&self) -> bool {
        self.asking
    }

    /// **Whether the chat is stopped on the prompt it asked mid-turn, now** (#1601): it asked
    /// ([`Chat::asking`]) and nothing has moved it on since: no answer in the window or past
    /// its prompt ([`Chat::answered`]), no end of its turn, no new prompt and no end of its
    /// program. What the window keeps a chat's "waiting on you" Notice up for, past purlis's
    /// own hold of the prompt.
    pub fn waits_on_its_prompt(&self) -> bool {
        self.asking && self.state == State::Waiting
    }

    /// **Which prompt its terminal shows, while it waits on it** (#1691): `None` once nothing
    /// holds it there ([`Chat::waits_on_its_prompt`]).
    pub fn its_prompt(&self) -> Option<crate::harness::model::Prompt> {
        self.waits_on_its_prompt().then_some(self.prompt)
    }

    /// **Its permission hook gave up** (R-204, #6426): the host would not hold the ask, so the
    /// harness's own permission prompt asks in the pane. The chat waits on that prompt, asked by
    /// `asker`, as a nudge that named it would say, whatever its harness nudges: a permission
    /// hook runs only in the middle of a turn, so it is taken as one even where the board heard
    /// no turn begin. It is `asker`'s alone (Q266): only that asker's tools going on past it, that
    /// helper's end or the turn's end move the chat past it ([`Chat::waits_in_its_terminal`]),
    /// never an ask answered in the window. The cause is the hook's line alone, never what the
    /// terminal shows (ADR 0076). Answers whether anything a reader can see changed.
    pub fn hook_gave_up(&mut self, asker: &crate::harness::hooked::Asker) -> bool {
        if self.ended {
            return false;
        }
        let was = (self.seen(), self.waits_in_its_terminal());
        if !self.waits_on_its_prompt() {
            self.state = State::Running;
        }
        let helper = match asker {
            crate::harness::hooked::Asker::Helper(helper) => Some(helper.as_str()),
            crate::harness::hooked::Asker::Chat | crate::harness::hooked::Asker::Unread => None,
        };
        let another = self.asked(
            &Ask {
                prompt: crate::harness::model::Prompt::Permission,
                ..Ask::default()
            },
            Waits::default(),
            helper,
        );
        if self.waits_on_its_prompt() {
            self.askers.hook_gave_up(helper);
        }
        another || was != (self.seen(), self.waits_in_its_terminal())
    }

    /// **Whether it waits in its terminal on a prompt its permission hook gave up on**, now
    /// (R-204, Q266): an asker's [`Chat::hook_gave_up`] that nothing has moved past since. Only
    /// that asker's tools going on ([`Chat::tool_said`], [`Chat::child_tool_said`]), that
    /// helper's end or the turn's end does; an ask answered in the window does not
    /// ([`Chat::answered_by`]).
    pub fn waits_in_its_terminal(&self) -> bool {
        self.waits_on_its_prompt() && self.askers.in_its_terminal()
    }

    /// How many prompts have started a turn of this chat, as the app has heard them.
    pub fn turns(&self) -> u32 {
        self.turns
    }

    /// The state as it stands.
    pub fn state(&self) -> State {
        self.state
    }

    /// **The state as the person reads it** (#4562): `waiting` through a background turn, whose
    /// wait on them holds. [`Chat::state`] stays the truth about the turn, which is what a stop,
    /// a task's end and a typed line go by.
    pub fn shown_state(&self) -> State {
        if self.background_turn() {
            State::Waiting
        } else {
            self.state
        }
    }

    /// **Whether a background turn is running over its wait on the person** (#4562): it works,
    /// and they still have the next move.
    pub fn background_turn(&self) -> bool {
        self.over_a_wait && self.needs_you && self.state == State::Running
    }

    /// Whether this chat belongs in the "needs you" queue.
    ///
    /// **The queue's rules, in one place** (#1448, #1491):
    ///
    /// - **A turn that ends hands the chat to the person**, and so does the nudge of a chat
    ///   left idle. That is the falling edge the queue is for.
    /// - **Unless the next move is somebody else's.** A chat that reported to the chat that
    ///   asked waits on that chat. A chat whose turn ended while a task below it, at any
    ///   depth, is still working, asking or owing its report waits on its tasks, and its row
    ///   says `waiting on n tasks`. A task paused on a question to the chat that dispatched it
    ///   waits on that chat's answer, and its row says `asking <chat>`. A task of a chat that is
    ///   open and running waits on that chat at any turn's end (#6036, ADR 0107): it reports to
    ///   it, and an answer to its follow-up is its move. None of the four is an item ([`Waits`],
    ///   [`Chat::heard_while`]).
    /// - **A turn that ends while work of its own is in flight is waiting** (#1626, #3878):
    ///   helpers, monitors, a background command or a wake-up of its own wake it
    ///   ([`Turn::WaitsOnItsOwnWork`]), so nothing is raised. The turn they wake is the one
    ///   whose end may be the person's, and a wait whose limit passes with no wake is the
    ///   person's then ([`Chat::own_work_lapsed`]). An ask ends the wait at once. A harness
    ///   that does not say hands the person every end, as before.
    /// - **A chat that waited on its tasks becomes an item only once every one of them has
    ///   reported or ended and it has then stopped with nothing to do**: it is typed a line
    ///   when a report lands, reads it in a turn of its own, and that turn's end is the item.
    ///   A turn that ends with a line of purlis's own about to start the next is held too.
    /// - **A chat that needs the person is never left at rest with no hand.** The hold is
    ///   only a hold: wherever what a chat waits on may have gone, the app asks its records
    ///   again and, where nothing is left and nothing will prompt the chat, says so
    ///   ([`Chat::rested`]). Held in memory, and gone with the app, as every item is.
    /// - **A real prompt always is an item, whatever its tasks are doing**: a permission or a
    ///   question asked mid-turn ([`Chat::asking`]), a reason the app found ([`Need`]), a
    ///   refused commit, and a task of its that failed, ended without a report or did not
    ///   start ([`FailedTask`]). A task that finished as done, or was cancelled, is none.
    /// - **A background turn leaves it as it was** (#4562): a turn a line of purlis's own or the
    ///   chat's own work began is no reply, so the item, its reasons and the state the person
    ///   reads stand through it ([`Chat::background_turn`]). Only their line ends the wait: the
    ///   turn it begins, or at once where it waits behind a background turn ([`Chat::replied`]).
    /// - **The person's Ignore drops the item until the chat asks again** ([`Chat::ignored`]),
    ///   and a chat whose program has ended asks for nobody.
    pub fn needs_you(&self) -> bool {
        self.needs_you || !self.failed.is_empty()
    }

    /// Whether it needs the person for a reason of its own, leaving out the tasks of its that
    /// came to nothing: those are updates in the Inbox, and ask nothing of the person (#1693).
    pub fn needs_you_for_itself(&self) -> bool {
        self.needs_you
    }

    /// Whether its turn ended waiting on its tasks or on its asker, and no item was raised for
    /// it ([`Waits`]).
    pub fn held(&self) -> bool {
        self.held
    }

    /// The tasks it asked for that came to nothing and the person has not looked at, oldest
    /// first.
    pub fn failed_tasks(&self) -> &[FailedTask] {
        &self.failed
    }

    /// A task this chat asked for failed, ended without a report, or did not start (#1491): a
    /// needs-you item on this chat that says which and why, whatever it is doing, and its
    /// state is not touched. Answers whether anything a reader can see changed: nothing does
    /// for a failure it already says.
    pub fn task_failed(&mut self, failed: FailedTask) -> bool {
        if self.ended || self.failed.iter().any(|one| one.id == failed.id) {
            return false;
        }
        self.failed.push(failed);
        true
    }

    /// The person looked at what failed below this chat: the items for it go, and whatever
    /// else the chat needs them for stays. Answers whether anything a reader can see changed.
    pub fn failures_seen(&mut self) -> bool {
        !std::mem::take(&mut self.failed).is_empty()
    }

    /// The person looked at failure `id`, or cleared its row: that one item goes, and every
    /// other stays. Answers whether anything a reader can see changed.
    pub fn failure_cleared(&mut self, id: &str) -> bool {
        let was = self.failed.len();
        self.failed.retain(|failed| failed.id != id);
        was != self.failed.len()
    }

    /// How many reasons of the app's own it is an item for: what it needs the person for
    /// beyond its own hooks, its refused commits and its failed tasks. One more than before
    /// is a reason raised ([`Board::standing`]).
    fn reasons(&self) -> usize {
        self.needs.len() + self.refusals.len() + self.failed.len()
    }

    /// **What this chat waited on is over, and nothing will prompt it** (#1491): every task
    /// below it has reported or ended, or its asker answered, and the app typed it no line.
    /// The end of turn that was held is the needs-you item now. Nothing for a chat no end was
    /// held for, one that has begun a turn since, or one that reported to its asker. Answers
    /// whether anything a reader can see changed.
    pub fn rested(&mut self) -> bool {
        if self.ended
            || !self.held
            || self.state != State::Waiting
            || self.reported
            || self.own_work.is_some()
        {
            return false;
        }
        let was = self.seen();
        self.held = false;
        self.needs_you = true;
        was != self.seen()
    }

    /// The chats that reported back to this one and have not been read yet, oldest first.
    pub fn reports(&self) -> &[String] {
        &self.reports
    }

    /// What a reader of this chat is shown, so a move can be told from no move by comparing
    /// it before and after. The turn count is not part of it, and [`Chat::asking`] only while
    /// the chat waits on its prompt (#1601): the end of that wait is a move even where the
    /// chat stays waiting, as at the end of the turn that asked.
    fn seen(&self) -> Seen {
        Seen {
            state: self.state,
            background_turn: self.background_turn(),
            needs_you: self.needs_you(),
            waits_on_its_prompt: self.waits_on_its_prompt(),
            reports: self.reports.len(),
            refusals: self.refusals.len(),
            needs: self.needs.len(),
            stopped: self.stopped.len(),
            failed: self.failed.len(),
            own_work: self.own_work,
        }
    }

    /// The chats this one started that the operator stopped and it has not been told of yet,
    /// oldest first.
    pub fn stopped(&self) -> &[String] {
        &self.stopped
    }

    /// The operator stopped `from`, a chat this one started (#1448). The word waits for this
    /// chat's next turn, as a report does, and is no needs-you item. Answers whether anything
    /// a reader can see changed.
    pub fn stopped_below(&mut self, from: &str) -> bool {
        if self.ended {
            return false;
        }
        self.stopped.push(from.to_owned());
        true
    }

    /// Why the chat needs the person beyond what its own hooks said, oldest first.
    pub fn needs(&self) -> &[Need] {
        &self.needs
    }

    /// The app found that this chat needs the person, for `need` (#1448). A needs-you item
    /// whatever the chat is doing, and its state is not touched. Answers whether anything a
    /// reader can see changed: nothing does for a need it already has.
    pub fn needs_the_person(&mut self, need: Need) -> bool {
        if self.ended {
            return false;
        }
        let was = self.seen();
        if !self.needs.contains(&need) {
            self.needs.push(need);
        }
        self.needs_you = true;
        was != self.seen()
    }

    /// This chat's report reached the chat that asked for it (#1448). The turn it is in then
    /// ends waiting on that chat: no needs-you item is raised for it, and the nudge of a chat
    /// left idle raises none either. A question it asks mid-turn still does.
    pub fn reported_to_its_asker(&mut self) {
        if !self.ended {
            self.reported = true;
        }
    }

    /// The commits of this chat that were refused and not yet seen, oldest first.
    pub fn refusals(&self) -> &[String] {
        &self.refusals
    }

    /// charter's `pre-commit` refused a commit this chat made (SQ-16): `what` is the masked
    /// line the item says. It needs the operator whatever it is doing, and its state is not
    /// touched — the agent has git's refusal in front of it and its turn goes on. Answers
    /// whether anything a reader can see changed.
    pub fn commit_refused(&mut self, what: &str) -> bool {
        if self.ended {
            return false;
        }
        self.refusals.push(what.to_owned());
        self.needs_you = true;
        true
    }

    /// A chat this one handed work to, `from`, has reported back (charter-app#259). The report
    /// waits for this chat's next turn. Answers whether anything a reader can see changed.
    ///
    /// **Not a needs-you item** (#1448): the report is this chat's to read, not the person's.
    /// **And not its state.** A chat in the middle of a turn is still running; the report does
    /// not end the turn and nothing is typed into it.
    pub fn reported_back(&mut self, from: &str) -> bool {
        if self.ended {
            return false;
        }
        self.reports.push(from.to_owned());
        true
    }

    /// A hook reported `event`. Answers whether anything a reader can see changed.
    pub fn reported(&mut self, event: Event) -> bool {
        self.reported_from(event, Detail::default())
    }

    /// The same, with what the harness said about the event beyond its name.
    pub fn reported_from(&mut self, event: Event, detail: Detail) -> bool {
        self.heard(&event.said(detail))
    }

    /// The harness said `said`, in the neutral model (ADR 0073), at whatever level it runs.
    /// Answers whether anything a reader can see changed.
    pub fn heard(&mut self, said: &Said) -> bool {
        self.heard_while(said, Waits::default())
    }

    /// [`Chat::heard`], while the chat waits on `waits`: what the end of its turn leaves the
    /// next move with ([`Chat::needs_you`] has the rule).
    pub fn heard_while(&mut self, said: &Said, waits: Waits) -> bool {
        if self.ended {
            return false;
        }
        let was = self.seen();
        match said {
            // A fresh chat, and every chat a relaunch puts back, wants a first prompt. It
            // has asked for nothing, and a launch that filled the queue would empty the
            // queue of its meaning.
            //
            // Nothing at all: a compaction is not a new session. Claude Code fires
            // `SessionStart` with a `source` of `startup`, `resume`, `clear` or `compact`,
            // and auto-compact fires it in the MIDDLE of a turn — which used to put the chat
            // back to `waiting` while the agent was still working. A review found that, and
            // then found that guessing from "is a turn running" got `/clear` wrong in the
            // other direction. The payload says which, so nothing has to be guessed.
            Said::Session(Session::Compacted) => {}
            Said::Session(Session::Began(_)) => {
                self.said_over = false;
                self.state = State::Waiting;
                self.asking = false;
                self.own_work = None;
                self.own_work_out = false;
            }
            // The turn that begins now is the one a waiting report is handed to, as context
            // (`handback`), so it is read and no longer waiting.
            //
            // **A background turn is no reply** (#4562): a line of purlis's own or the chat's own
            // work began it, so what it was handed goes, and what the person owes stays.
            Said::Turn(Turn::Began) => {
                self.said_over = false;
                self.over_a_wait = waits.background_turn && self.needs_you;
                self.state = State::Running;
                if !self.over_a_wait {
                    self.needs_you = false;
                    self.refusals.clear();
                    self.needs.clear();
                    self.own_work_out = false;
                }
                self.reports.clear();
                self.stopped.clear();
                self.reported = false;
                self.asking = false;
                self.began_past_its_prompt = false;
                self.held = false;
                self.own_work = None;
                self.turns = self.turns.saturating_add(1);
            }
            // The turn has not ended, but it cannot go on without an answer.
            Said::Ask(ask) => return self.asked(ask, waits, None),
            // The nudge the harness says is one, of a chat sitting idle at its prompt: never a
            // question, even where its turn was last heard running (#1626). A prompt it asked
            // and still shows stands, as it does under any nudge.
            //
            // **The nudge says no agent of its is in flight** (#3878): Claude Code holds it back
            // while background agents run (2.1.288), so a wait on helpers or workflows is over.
            // Whether it is held for monitors, background shells or a wake-up is unmeasured, and
            // a wait on those holds: they end it themselves, or at its limit.
            Said::Turn(Turn::SitsIdle) => {
                self.state = State::Waiting;
                if let Some(work) = self.own_work.as_mut() {
                    work.helpers = 0;
                    work.workflows = 0;
                    if work.is_nothing() {
                        self.own_work = None;
                    }
                }
                self.nudged(waits);
            }
            // The falling edge: the agent has nothing more to do, so the next move is the
            // operator's. After a `Notification` the STATE does not change and the reason
            // does, which is why the queue is answered separately from the state.
            //
            // Unconditional, and a surviving mutant is why. This used to queue only a chat
            // whose `UserPromptSubmit` the app had seen — a guard for a sequence no harness
            // fires (nothing produces a `Stop` before a prompt), so no test could reach it.
            // The case it would really have caught is the app MISSING a prompt event, and
            // there the guard gives the wrong answer: a turn has still ended, and the
            // operator still has the next move.
            //
            // **But not for a chat that reported to the chat that asked, in this turn**
            // (#1448): the next move is that chat's. What it already needed the person for
            // stays.
            //
            // **And not for a chat that waits on its tasks, or on its asker's answer**
            // (#1491): the end is held, and is the item only once what it waits on is over
            // and it has stopped with nothing to do.
            //
            // **A turn that ends on work of its own is this edge too** where a sandbox block's
            // Notice was raised in it, which is an ask (#3878), or where the wait has a limit and
            // no clock was said to time it by, which fails toward telling the person.
            Said::Turn(Turn::Ended) => self.turn_ended(waits),
            Said::Turn(Turn::WaitsOnItsOwnWork(work))
                if waits.on_a_notice || work.at(waits.now).is_none() =>
            {
                self.turn_ended(waits);
                self.own_work_out = true;
            }
            // **Not the falling edge: waiting** (#1626, #3878). Its turn has ended while work of
            // its own is in flight, which wakes it, so the next move is nobody's yet: no item is
            // raised, and nothing it already needed the person for goes. The turn that follows
            // is the one whose `Stop` may be the edge, and the app ends the wait at its limit
            // where none follows ([`Chat::own_work_lapsed`]). A prompt it still shows (a
            // helper's permission, say) is left standing: the person has it in front of them.
            Said::Turn(Turn::WaitsOnItsOwnWork(work)) => {
                if !self.waits_on_its_prompt() {
                    self.state = State::Waiting;
                    self.over_a_wait = false;
                    self.asking = false;
                    self.held = false;
                    self.own_work = work.at(waits.now);
                    self.own_work_out = false;
                }
            }
            // Emphatically not `Stop`: a dispatched sub-agent finishing does not end the
            // turn that dispatched it, and a fan-out would blink the chat out of `running`
            // several times over (`charter/hooks.py:stop`).
            Said::Item(Item::ChildEnded) => {}
            // A notice that asks nothing (#1691): a prompt it showed stands.
            Said::Item(Item::Told) => {}
            // The harness said the prompt it showed was answered, wherever (#1691).
            // Only a form's or a link's answer: it says nothing of a permission prompt or a
            // question the chat waits on, which stands until the chat moves.
            Said::Item(Item::Answered) => {
                if self.waits_on_its_prompt()
                    && matches!(
                        self.prompt,
                        crate::harness::model::Prompt::Form | crate::harness::model::Prompt::Link
                    )
                {
                    self.state = State::Running;
                    self.needs_you = self.over_a_wait;
                }
            }
            // **`/clear` ends a CONVERSATION, not the session** — measured on claude 2.1.276,
            // where typing it fires `SessionEnd(reason=clear)` and then
            // `SessionStart(source=clear)` from the same process. The `SessionStart` that
            // follows says what the chat is now.
            Said::Session(Session::ClearedAway) => {}
            Said::Session(Session::Ended) => {
                self.said_over = true;
                self.state = State::Done;
                self.needs_you = false;
                self.asking = false;
                self.own_work = None;
                self.own_work_out = false;
            }
            // Neither is a state a reader is shown, at any level.
            Said::Plan(_) | Said::Usage(_) => {}
        }
        was != self.seen()
    }

    /// A nudge reached the chat: a mid-turn ask, or the nudge of a chat left idle. A question
    /// it asked mid-turn always needs the person. The nudge of a chat that reported to the chat
    /// that asked is not it waiting on the person (#1448), and neither is the nudge of one that
    /// waits on its tasks or on its asker's answer (#1491): that end is held.
    ///
    /// Nor is the nudge of one waiting on its own work (#3878): that wait holds until its work
    /// wakes it or its limit passes.
    fn nudged(&mut self, waits: Waits) {
        if self.asking || !(self.reported || waits.on_something() || self.own_work.is_some()) {
            self.needs_you = true;
        } else if !self.reported && self.own_work.is_none() {
            self.held = true;
        }
    }

    /// The falling edge: its turn has ended with nothing of its own it waits on.
    fn turn_ended(&mut self, waits: Waits) {
        self.state = State::Waiting;
        self.over_a_wait = false;
        self.own_work = None;
        self.own_work_out = false;
        self.turn_over(waits);
        self.asking = false;
    }

    /// **A sandbox block's Notice went up while it waits on its own work** (#3878): a block of
    /// one of its monitors or background commands, heard after its turn ended. That is an ask:
    /// the wait ends, and the person has the next move at once. Nothing for a chat that waits
    /// on nothing of its own. Answers whether anything a reader can see changed.
    pub fn blocked_while_waiting(&mut self) -> bool {
        if self.ended || self.own_work.is_none() {
            return false;
        }
        let was = self.seen();
        self.blocked_over = self.own_work.take();
        self.own_work_out = true;
        self.needs_you = true;
        was != self.seen()
    }

    /// **The held connection whose ask ended its wait on its own work is a block now, its ask
    /// withdrawn** (R-290, Q240): the needs-you mark that ask set is taken back, and the chat
    /// waits on its own work again, as it did. Nothing where no such ask ended a wait, or the
    /// chat has moved since. Answers whether anything a reader can see changed.
    pub fn block_withdrawn(&mut self) -> bool {
        let Some(work) = self.blocked_over.take() else {
            return false;
        };
        if self.ended || self.own_work.is_some() || !self.own_work_out || !self.needs_you {
            return false;
        }
        let was = self.seen();
        self.own_work = Some(work);
        self.own_work_out = false;
        self.needs_you = false;
        was != self.seen()
    }

    /// Its turn is over with nothing of its own in flight: the next move is the person's,
    /// unless it reported to its asker in this turn (#1448) or waits on its tasks or its
    /// asker's answer (#1491), whose end is held.
    fn turn_over(&mut self, waits: Waits) {
        match (self.reported, waits.on_something()) {
            (true, _) => {}
            (false, true) => self.held = true,
            (false, false) => self.needs_you = true,
        }
    }

    /// **What it waits on of its own** (#3878), while its turn's end waits on it.
    pub fn own_work(&self) -> Option<crate::ownwork::OwnWork> {
        self.own_work
    }

    /// **Whether a turn that begins now may be its own work's wake** (#4647): it waits on its own
    /// work, or that work is still out though the wait ended for the person. What tells a wake
    /// from the person's reply ([`Waits::background_turn`]); read before the turn begins.
    pub fn wakes_on_its_own_work(&self) -> bool {
        self.own_work.is_some() || self.own_work_out
    }

    /// **The wait on its own work has passed its limit at `now`** (seconds since 1970), and
    /// nothing woke it (#3878): its turn's end is what it would have been with nothing in
    /// flight, read with `waits`, what it waits on beside the person now. Nothing for a chat
    /// that waits on nothing of its own, or whose wait has not lapsed. Answers whether
    /// anything a reader can see changed.
    pub fn own_work_lapsed(&mut self, now: i64, waits: Waits) -> bool {
        if self.ended || !self.own_work.is_some_and(|work| work.lapsed_at(now)) {
            return false;
        }
        let was = self.seen();
        self.own_work = None;
        self.own_work_out = true;
        self.turn_over(waits);
        was != self.seen()
    }

    /// The chat, or its helper `helper`, asked: the turn has not ended, but it cannot go on
    /// without an answer. Answers whether anything a reader can see changed.
    ///
    /// **Who asked is kept** (#1644): the chat's own tools coming back say only that its own
    /// prompt was answered ([`Chat::tool_said`]), and a helper's prompt stands until that
    /// helper moves past it. A fresh wait forgets who asked the last one.
    ///
    /// **A second prompt within one wait is its own wait** (#2098): where the chat already
    /// waited on a prompt and this ask changes the prompt or who asked, it is a move a reader
    /// sees, though no other field of [`Self::seen`] changes. The window keys a line the person
    /// put away by the move it belongs to, and counts each wait by it.
    fn asked(&mut self, ask: &Ask, waits: Waits, helper: Option<&str>) -> bool {
        let was = self.seen();
        let fresh = !self.waits_on_its_prompt();
        let before = (self.prompt, self.askers.clone());
        // Asked in the middle of a turn, or while it waits on its own work (#3878): the wait
        // ends there, and the ask is the person's at once. After a turn has ended with
        // nothing in flight it is only a nudge.
        let at_work = self.state == State::Running || self.own_work.take().is_some();
        if at_work || !ask.prompt.is_unsaid() {
            self.prompt = ask.prompt;
        }
        self.asking = self.asking || at_work;
        self.state = State::Waiting;
        self.began_past_its_prompt = false;
        if fresh {
            self.askers = Askers::default();
        }
        if self.waits_on_its_prompt() {
            self.askers.add(helper);
        }
        self.nudged(waits);
        let another = !fresh
            && self.waits_on_its_prompt()
            && (self.prompt != before.0 || self.askers != before.1);
        was != self.seen() || another
    }

    /// Helper `helper` ended (#1644): whatever it asked, it asks no more. The chat goes on once
    /// nothing else it waits on asks. Answers whether anything a reader can see changed.
    fn helper_gone(&mut self, helper: &str) -> bool {
        if !self.waits_on_its_prompt() || !self.askers.helper_gone(helper) {
            return false;
        }
        self.askers.nobody() && self.answered()
    }

    /// The operator dismissed this chat's request without answering it (charter-app#248).
    /// Answers whether anything a reader can see changed.
    ///
    /// **Only the request goes; the chat is still `Waiting`**, because it is: nothing was
    /// typed into it. And that is what makes "until the chat asks again" free: the next `Stop`
    /// or `Notification` sets `needs_you` again, and the pair it is compared on differs, so a
    /// new request on a chat that never stopped waiting still counts as a change.
    ///
    /// Held nowhere but here, so a relaunch forgets it — and a relaunch starts with nothing
    /// asking anyway (charter-app#247).
    ///
    /// A report back (charter-app#259) is a request of its own kind and goes with it: the item
    /// leaves the queue. The report itself still reaches the chat's next turn — ignoring the
    /// item is not unreading what another chat said.
    pub fn ignored(&mut self) -> bool {
        let had_reports = !self.reports.is_empty()
            || !self.refusals.is_empty()
            || !self.needs.is_empty()
            || !self.stopped.is_empty()
            || !self.failed.is_empty();
        self.failed.clear();
        self.stopped.clear();
        self.reports.clear();
        self.refusals.clear();
        self.needs.clear();
        self.over_a_wait = false;
        std::mem::replace(&mut self.needs_you, false) || had_reports
    }

    /// The person answered, in the window, the prompt this chat showed in the middle of a turn
    /// (HP-6), or in its pane, as its tools say ([`Chat::tool_said`], #1601). The turn goes on:
    /// it is running again and no longer waits on them, and `asking` stays set until the turn ends, as it does for a prompt answered anywhere. Nothing for a
    /// chat that was not asking mid-turn. Answers whether anything a reader can see changed.
    pub fn answered(&mut self) -> bool {
        if self.ended || !self.asking || self.state != State::Waiting {
            return false;
        }
        let was = self.seen();
        self.state = State::Running;
        // A prompt a background turn asked is not what the wait under it waited on (#4562).
        self.needs_you = self.over_a_wait;
        was != self.seen()
    }

    /// **The person sent the chat a line while a background turn runs** (#4562): their reply
    /// ends the wait now, because their line waits behind that turn and may begin no turn of its
    /// own. Nothing for a chat in no such turn, where the turn their line begins says so. Answers
    /// whether anything a reader can see changed.
    pub fn replied(&mut self) -> bool {
        if self.ended || !self.background_turn() {
            return false;
        }
        let was = self.seen();
        self.over_a_wait = false;
        self.needs_you = false;
        self.refusals.clear();
        self.needs.clear();
        was != self.seen()
    }

    /// The person answered, in the window, the prompt `asker` showed (#1644): only that
    /// prompt goes, and the turn goes on once nobody else's is open. Where who asked is
    /// [`Asker::Unread`], every prompt the chat waits on goes, as [`Chat::answered`] does.
    /// Answers whether anything a reader can see changed.
    ///
    /// **A prompt its hook gave up on stands** (Q266): it asks in the pane, which no answer in
    /// the window reaches, until that asker moves past it ([`Chat::waits_in_its_terminal`]).
    ///
    /// [`Asker::Unread`]: crate::harness::hooked::Asker::Unread
    pub fn answered_by(&mut self, asker: &crate::harness::hooked::Asker) -> bool {
        use crate::harness::hooked::Asker;
        if self.waits_on_its_prompt() {
            match asker {
                Asker::Chat => self.askers.answered_in_the_window(None),
                Asker::Helper(helper) => self.askers.answered_in_the_window(Some(helper)),
                Asker::Unread => self.askers.all_answered_in_the_window(),
            }
            if !self.askers.nobody() {
                return false;
            }
        }
        self.answered()
    }

    /// A tool hook of the chat's own (never a helper's) said `said` (#1601): whether the
    /// person answered, in the chat's pane, the prompt it is stopped on, which no hook says.
    /// Answers whether anything a reader can see changed.
    ///
    /// **A tool that came back says it only after one that began past the prompt.** A tool
    /// already at work when the chat asked (a call run beside the asked one, or the asked call
    /// itself, heard late) comes back whatever the person does, so its end is no answer. A
    /// tool that began since cannot be the asked call heard late once one of its own has come
    /// back after it: the turn went on. The cost is one tool more before the Notice goes.
    ///
    /// **It answers the chat's own prompt only** (#1644): the main agent works on beside a
    /// background helper that asks, so a helper's prompt stands until it is answered in the
    /// window, the helper ends, or the turn does.
    pub fn tool_said(&mut self, said: &crate::doing::Said) -> bool {
        if !self.waits_on_its_prompt() {
            return false;
        }
        if said.starts_a_tool_of_its_own() {
            self.began_past_its_prompt = true;
            return false;
        }
        // Only the chat's own prompt: its helpers' stand while it works beside them (#1644).
        if said.goes_on_past_a_prompt() && self.began_past_its_prompt && self.askers.own {
            self.askers.own_went_on();
            return self.askers.nobody() && self.answered();
        }
        false
    }

    /// A tool hook of helper `agent` said `said` (#1644): whether the person answered, in the
    /// chat's pane, the prompt that helper is stopped on, by [`Chat::tool_said`]'s rule. Only
    /// that helper's prompt: the chat goes on once nobody else's is open. Answers whether
    /// anything a reader can see changed.
    pub fn child_tool_said(&mut self, agent: &str, said: &crate::doing::Said) -> bool {
        self.waits_on_its_prompt()
            && self.askers.helper_tool_said(agent, said)
            && self.askers.nobody()
            && self.answered()
    }

    /// The session's program exited. Answers whether anything a reader can see changed.
    ///
    /// No hook reports this and none can — the process is gone. An exit status is the
    /// program telling the app directly, which is not the harness OUTPUT that ADR 0018
    /// forbids reading.
    pub fn exited(&mut self, code: Option<i32>) -> bool {
        let was = self.seen();
        // No code at all is what a signal leaves behind, and that is not a clean end.
        self.state = if code == Some(0) {
            State::Done
        } else {
            State::Failed
        };
        self.needs_you = false;
        self.asking = false;
        self.held = false;
        self.own_work = None;
        self.ended = true;
        // Nothing will prompt it again, so nothing it was waiting to read is an item any more.
        self.reports.clear();
        self.stopped.clear();
        self.refusals.clear();
        self.needs.clear();
        self.failed.clear();
        // A child still working ends with its parent, in the parent's end (ADR 0076 §6). It
        // shares the parent's process group, so the stop that ended the parent ended it.
        let children = self.children.end_with(self.state);
        was != self.seen() || children
    }
}

impl Default for Chat {
    fn default() -> Self {
        Self::new()
    }
}

/// What every chat is doing, in one place: the app's whole answer to "which one needs me".
///
/// It is the only thing that applies a [`Report`](crate::hookwire::Report), and it applies one
/// only to a chat the app started, from the conversation the app started it under.
#[derive(Debug, Default)]
pub struct Board {
    chats: std::collections::BTreeMap<u32, Tracked>,
    /// Who is told each move it makes, where another process keeps it too (#2194).
    told: kept::Told,
}

/// How many times anything on any board in this process has moved. See [`Board::moved_at`].
///
/// **One count for every board, not one each**, because each project has its own board and
/// the project strip's show-more menu orders projects by their newest move (ADR 0054,
/// charter#401). Counts taken per board cannot be compared across them: a project that moved
/// fifty times an hour ago would read above one that moved once just now.
static MOVES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Tracked {
    /// The board's count at the last move a reader could see. See [`Board::moved_at`].
    moved_at: u32,
    chat: Chat,
    /// The conversation this chat holds, where charter knows it.
    ///
    /// Claude Code is started under an id charter chose, so this is set before the harness
    /// exists. Codex names no flag to choose one (openai/codex#14482), so it arrives with the
    /// first report and is adopted then (ADR 0024, decision 2).
    conversation: Option<String>,
    /// The harness pid this chat has adopted, once one has reported.
    ///
    /// Learned from a report and never from the process charter started: behind a wrapper
    /// profile the process charter started is the wrapper's, not the harness's (ADR 0024).
    pid: Option<u32>,
    /// Whether a report has been adopted for this chat yet.
    adopted: bool,
    /// Whether this chat's harness reports its own process id.
    ///
    /// The chat's, not the report's: it is what decides which rule a report is judged by, and
    /// letting a report choose its own rulebook is how a nested `claude` took a Codex chat.
    reports_pid: bool,
    /// Whether this chat is a grade's (SK-16, #3583), which the window draws nowhere: never in
    /// the queue, whatever it asks, as the grade ends it at its first ask. `false` in a board
    /// kept before #3583.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    kept_from_the_window: bool,
    /// **The last messages its turns ended on, as the window keeps them** (#4709, #4563):
    /// oldest first, masked and bounded as a report's text is, told here by the window
    /// ([`Board::keep_said`]) so they outlive it in the session host. Never read to decide
    /// anything: a window that takes the board whole hands them back to the ledger, which is
    /// what the strip reads. Empty in a board kept before #4709.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    said: Vec<String>,
}

impl Tracked {
    /// Whether it is in the queue: it needs the person, and it is not a grade's chat, which
    /// the window draws nowhere (#3583).
    fn queued(&self) -> bool {
        !self.kept_from_the_window && self.chat.needs_you()
    }

    /// Whether this report is this chat's harness speaking, adopting or following it if so.
    ///
    /// **Which rulebook applies is decided by the CHAT's harness, never by the report's own
    /// shape.** A review found the version that branched on whether the report carried a pid:
    /// a `claude` started inside a Codex chat's shell carries one, so it took the
    /// pid-bearing branch, found nothing to contradict it, and adopted the chat — after
    /// which the real Codex was refused for the rest of the chat's life. The Python charter
    /// cannot reach that, because `_record_harness_session` drops a report whose harness is
    /// not the chat's before `_record_harness_report` ever sees it, and its docstring names
    /// this exact case.
    fn take(&mut self, report: &crate::hookwire::Report) -> bool {
        let said = match &report.conversation {
            Conversation::Named(said) => Some(said.clone()),
            // Something is reporting a conversation that is not the one its own process is
            // in. That is never this chat's harness, adopted or not.
            Conversation::Contradicted => return false,
            // A harness speaking a dialect charter cannot read. Before this chat has adopted
            // anything there is nothing to compare it against and the event is taken; after,
            // the chat has a harness and this is not it — a nested `opencode` inherits
            // `CLAUDE_PID` and names its conversation under a key charter does not read, so
            // without this it marked the outer chat waiting, mid-turn.
            Conversation::Foreign if self.adopted => return false,
            Conversation::Foreign => None,
            // Charter read nothing at all — its own deadline, or a cut pipe. Not evidence of
            // anything; the pid below is what says whose report this is.
            Conversation::Unknown => None,
        };
        // A malformed id must not be able to use up the one report an adoption gets
        // (`charter/hooks.py:_record_harness_report`, which validates it first and says why).
        if said
            .as_deref()
            .is_some_and(|said| crate::harness::SessionId::new(said).is_err())
        {
            return false;
        }
        if self.reports_pid {
            self.claude_code(said, report.pid)
        } else {
            self.naming_its_own(said, report.pid)
        }
    }

    /// A harness that reports its process — Claude Code. Adopt, follow, or ignore, by pid.
    fn claude_code(&mut self, said: Option<String>, pid: Option<u32>) -> bool {
        // "No default: a report with no `$CLAUDE_PID` … before adoption it never adopts,
        // after it it is not the adopted pid" (`charter/hooks.py`).
        let Some(pid) = pid else { return false };
        match self.pid {
            // Nothing adopted yet. It must be the conversation charter chose, where charter
            // chose one — a report of some other id, before adoption, is not this chat's.
            None => {
                let Some(said) = said else { return false };
                if self
                    .conversation
                    .as_ref()
                    .is_some_and(|known| *known != said)
                {
                    return false;
                }
                self.pid = Some(pid);
                self.conversation = Some(said);
                self.adopted = true;
                true
            }
            // A different pid is a harness running INSIDE the chat (C5). It reports its own
            // conversation and must move nothing.
            Some(adopted) if pid != adopted => false,
            // The adopted process. It IS this chat's harness, so the event counts whatever
            // charter managed to read of the payload — an id it has not seen before is
            // `/clear` (C6) and the chat follows it; none at all leaves the link alone.
            //
            // Taking the event here is the fix for a regression an earlier version had: a
            // slow payload made `conversation` unreadable and the chat's OWN `Stop` was then
            // dropped, leaving it `running` for ever.
            Some(_) => {
                if let Some(said) = said {
                    self.conversation = Some(said);
                }
                true
            }
        }
    }

    /// **Whether `speaker` is the run this chat adopted** (#1601): never adopting and never
    /// following, so a tool line can move only a chat whose harness already spoke through
    /// [`Tracked::take`]. Judged by the same rulebook as a report: a harness that reports its
    /// process by its pid, and its conversation where one was read; any other by its
    /// conversation alone, and never by a line that names a process.
    fn spoke(&self, speaker: &crate::hookwire::Speaker) -> bool {
        if !self.adopted {
            return false;
        }
        let said = match &speaker.conversation {
            Conversation::Named(said) => Some(said.as_str()),
            Conversation::Contradicted | Conversation::Foreign => return false,
            Conversation::Unknown => None,
        };
        let ours = |said: &str| self.conversation.as_deref() == Some(said);
        if self.reports_pid {
            speaker.pid.is_some() && speaker.pid == self.pid && said.is_none_or(ours)
        } else {
            speaker.pid.is_none() && said.is_some_and(ours)
        }
    }

    /// A harness that names no process — Codex, and anything else charter has measured.
    ///
    /// The first report of a chat is adopted and a later different id is ignored: nothing in
    /// a Codex report tells a nested run from a new conversation, so a new one is not
    /// followed (ADR 0024).
    fn naming_its_own(&mut self, said: Option<String>, pid: Option<u32>) -> bool {
        // A report that names a process is not from this harness at all — it is a Claude
        // Code running inside this chat's shell. Python refuses it one layer earlier, by the
        // chat's recorded `CHARTER_HARNESS`.
        if pid.is_some() {
            return false;
        }
        let Some(said) = said else {
            // Before anything is adopted there is nothing to check an unreadable id against,
            // so the event counts; afterwards the chat has an id and this is not it.
            return !self.adopted;
        };
        if self.adopted {
            return self.conversation.as_ref() == Some(&said);
        }
        if self
            .conversation
            .as_ref()
            .is_some_and(|known| *known != said)
        {
            return false;
        }
        self.conversation = Some(said);
        self.adopted = true;
        true
    }
}

impl Board {
    pub fn new() -> Self {
        Self::default()
    }

    /// The app started chat `number` running `harness`, under `conversation` where it chose
    /// one.
    ///
    /// `harness` is what decides how a report is judged. A program charter has NOT measured
    /// gets the narrowest rule there is — the pid-less one below, where the first report of a
    /// chat is adopted and a later different conversation is ignored.
    ///
    /// **Not a blanket refusal, and this was tried.** A review pointed out that the doc here
    /// once claimed such a chat "reports nothing", and suggested making the code match. It
    /// does not, because `Harness::of_command` cannot tell a plain shell from a harness
    /// charter has not measured yet — they are the same answer — so refusing one refuses the
    /// other, and a harness that genuinely reports its state would be shown as `unknown` for
    /// ever. The scenario tests proved it in the most direct way available: their own fake
    /// harness went dark.
    ///
    /// What is left is that something in a shell chat's own process tree can move that chat.
    /// ADR 0024 concedes exactly that class for every chat — "a `claude -p` in the chat's own
    /// shell carries them too" — so this is not a new hole, and the cost of closing it here
    /// is a harness that cannot speak at all.
    pub fn opened(
        &mut self,
        number: u32,
        harness: Option<crate::harness::Harness>,
        conversation: Option<String>,
    ) {
        self.opened_as(number, harness, conversation, false);
    }

    /// **[`Board::opened`], for a chat that is a grade's where `graded`** (SK-16, #3583): one the
    /// window draws nowhere, so it is never in the queue ([`Board::needs_you`]) and never stands
    /// there ([`Board::standing`]), whatever it asks before the grade ends it.
    pub fn opened_as(
        &mut self,
        number: u32,
        harness: Option<crate::harness::Harness>,
        conversation: Option<String>,
        graded: bool,
    ) {
        self.opened_reporting(
            number,
            harness.is_some_and(crate::harness::Harness::reports_its_process),
            conversation,
            graded,
        );
    }

    /// [`Board::opened`], by what decides how its reports are judged: whether its harness
    /// reports its own process; and whether it is a grade's, kept from the window.
    fn opened_reporting(
        &mut self,
        number: u32,
        reports_pid: bool,
        conversation: Option<String>,
        kept_from_the_window: bool,
    ) {
        self.tell(number, || Move::Opened {
            reports_its_process: reports_pid,
            conversation: conversation.clone(),
            kept_from_the_window,
        });
        let moved_at = self.moved();
        self.chats.insert(
            number,
            Tracked {
                moved_at,
                chat: Chat::new(),
                conversation,
                pid: None,
                adopted: false,
                reports_pid,
                kept_from_the_window,
                said: Vec::new(),
            },
        );
    }

    /// The chat is gone from the app altogether — closed, not merely ended.
    pub fn closed(&mut self, number: u32) {
        self.tell(number, || Move::Closed);
        self.chats.remove(&number);
    }

    /// Applies one report. Answers whether anything a reader can see changed.
    ///
    /// **Adopt, follow, or ignore** — the Python charter's rule, ported field for field from
    /// `charter/hooks.py:_record_harness_report` and ADR 0024:
    ///
    /// * **adopt** — nothing adopted yet, and the report is of the id charter chose for this
    ///   chat (C1, C3) or of any id where charter chose none. Its pid becomes the chat's.
    /// * **follow** — a different id from the ADOPTED PID is `/clear` (C6): the operator is
    ///   in a new conversation and the chat moves with them.
    /// * **ignore** — anything else: a different pid is a `claude` running inside the chat
    ///   (C5), and it must not be able to move the chat it is running in.
    ///
    /// The pid is the whole of what tells C6 from C5 — both report an id the chat has not
    /// seen. An earlier version of this file carried no pid, could not tell them apart, and
    /// answered both as "ignore": a chat that was `/clear`ed then showed one state for the
    /// rest of its life. An independent review found it.
    ///
    /// **Two deliberate divergences from Python**, both because this answers a different
    /// question — what a chat is DOING, where Python is maintaining the tab-to-session link:
    ///
    /// * Python refuses any report whose payload has no well-formed id. This takes one from
    ///   the adopted process, because charter's own read deadline is the commonest reason a
    ///   payload cannot be read and dropping the event leaves the chat `running` for ever. A
    ///   payload that PARSED and named no conversation charter reads is a different thing
    ///   ([`Conversation::Foreign`]) and is still refused.
    /// * Python records only the FIRST report of a Codex start (`adopt_report` is `O_EXCL`).
    ///   This accepts every later report naming the same conversation, because a state board
    ///   needs every `Stop`, not only the first.
    ///
    /// One case both share and neither closes: `charter hook stop` typed in the chat's own
    /// shell moves the chat. ADR 0024 concedes that class outright — "a `claude -p` in the
    /// chat's own shell carries them too" — and nothing in a report can distinguish it.
    pub fn reported(&mut self, report: &crate::hookwire::Report) -> bool {
        self.reported_while(report, Waits::default())
    }

    /// [`Board::reported`], while the chat the report names waits on `waits` (#1491): what the
    /// app's own records say is below it and above it at this moment. The board holds no
    /// lineage, so the one who applies the report reads it and says. A sub-agent's report is
    /// its chat's ask and never the end of its turn, so `waits` is not asked of it.
    pub fn reported_while(&mut self, report: &crate::hookwire::Report, waits: Waits) -> bool {
        self.tell(report.chat, || Move::Reported {
            report: report.without_its_digest(),
            waits,
        });
        let Some(tracked) = self.chats.get_mut(&report.chat) else {
            // A report for a chat the app does not have: one that was closed a moment ago,
            // or a stale environment in a process that outlived it.
            return false;
        };
        let was = tracked.conversation.clone();
        if !tracked.take(report) {
            return false;
        }
        // A sub-agent naming another conversation is not the chat's `/clear`: the chat stays in
        // the one it was in, and keeps its children.
        if report.agent.is_some() && was.is_some() {
            tracked.conversation.clone_from(&was);
        }
        // The chat followed its own harness onto another conversation (C6): a new run began
        // in the same process, and the old run's children were the old run's.
        let mut changed =
            was.is_some() && tracked.conversation != was && tracked.chat.children.superseded();
        let said = report.event.said(report.detail.clone());
        changed |= match &report.agent {
            Some(agent) => tracked.chat.child_said(agent, &said),
            None => tracked.chat.heard_while(&said, waits),
        };
        self.stamp(report.chat, changed)
    }

    /// What chat `number` waited on is over, and nothing will prompt it ([`Chat::rested`]).
    /// Answers whether anything a reader can see changed: nothing does for a chat the board
    /// does not have, or one no end of turn was held for.
    pub fn rested(&mut self, number: u32) -> bool {
        self.tell(number, || Move::Rested);
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.rested());
        self.stamp(number, changed)
    }

    /// What chat `number` waits on of its own, while its turn's end waits on it
    /// ([`Chat::own_work`], #3878).
    pub fn own_work(&self, number: u32) -> Option<crate::ownwork::OwnWork> {
        self.chats
            .get(&number)
            .and_then(|tracked| tracked.chat.own_work())
    }

    /// Whether a turn chat `number` begins now may be its own work's wake
    /// ([`Chat::wakes_on_its_own_work`], #4647).
    pub fn wakes_on_its_own_work(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.wakes_on_its_own_work())
    }

    /// The chats waiting on their own work with a limit, each with when its wait lapses, in
    /// seconds since 1970 (#3878): what a process that takes this board whole ends on time.
    pub fn own_work_limits(&self) -> Vec<(u32, i64)> {
        self.chats
            .iter()
            .filter_map(|(number, tracked)| Some((*number, tracked.chat.own_work()?.until?)))
            .collect()
    }

    /// The wait of chat `number` on its own work has passed its limit at `now`, seconds since
    /// 1970, read with `waits` ([`Chat::own_work_lapsed`], #3878). The app's clock says when:
    /// the board reads none. Answers whether anything a reader can see changed.
    pub fn own_work_lapsed(&mut self, number: u32, now: i64, waits: Waits) -> bool {
        self.tell(number, || Move::OwnWorkLapsed { now, waits });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.own_work_lapsed(now, waits));
        self.stamp(number, changed)
    }

    /// A sandbox block's Notice went up for chat `number` while it waits on its own work
    /// ([`Chat::blocked_while_waiting`], #3878). Answers whether anything a reader can see
    /// changed.
    pub fn blocked_while_waiting(&mut self, number: u32) -> bool {
        self.tell(number, || Move::BlockedWhileWaiting);
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.blocked_while_waiting());
        self.stamp(number, changed)
    }

    /// A held connection's ask that ended chat `number`'s wait on its own work was withdrawn
    /// ([`Chat::block_withdrawn`], R-290). Answers whether anything a reader can see changed.
    pub fn block_withdrawn(&mut self, number: u32) -> bool {
        self.tell(number, || Move::BlockWithdrawn);
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.block_withdrawn());
        self.stamp(number, changed)
    }

    /// Whether chat `number`'s turn ended waiting on its tasks or its asker ([`Chat::held`]).
    pub fn held(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.held())
    }

    /// A task chat `number` asked for came to nothing ([`Chat::task_failed`]). Answers whether
    /// anything a reader can see changed: nothing does for a chat the board does not have, or
    /// one whose program is gone.
    pub fn task_failed(&mut self, number: u32, failed: FailedTask) -> bool {
        self.tell(number, || Move::TaskFailed {
            failed: failed.clone(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.task_failed(failed));
        self.stamp(number, changed)
    }

    /// The tasks chat `number` asked for that came to nothing and the person has not looked
    /// at, oldest first.
    pub fn failed_tasks(&self, number: u32) -> Vec<FailedTask> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.failed_tasks().to_vec())
            .unwrap_or_default()
    }

    /// Whether chat `number` needs the person for a reason of its own
    /// ([`Chat::needs_you_for_itself`]): not only for tasks of its that came to nothing.
    pub fn needs_you_for_itself(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.needs_you_for_itself())
    }

    /// The person looked at what failed below chat `number` ([`Chat::failures_seen`]).
    ///
    /// **Not stamped as a move**, as an Ignore is not ([`Board::ignored`]): looking at a chat
    /// is not something the chat did.
    pub fn failures_seen(&mut self, number: u32) -> bool {
        self.tell(number, || Move::FailuresSeen);
        self.chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.failures_seen())
    }

    /// The person looked at failure `id` of chat `number`, or cleared its row
    /// ([`Chat::failure_cleared`]). Not stamped as a move, as an Ignore is not.
    pub fn failure_cleared(&mut self, number: u32, id: &str) -> bool {
        self.tell(number, || Move::FailureCleared { id: id.to_owned() });
        self.chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.failure_cleared(id))
    }

    /// **Where chat `number` stands with the person**: whether it is in the queue, and how
    /// many reasons of the app's own it is there for. Read before and after a move, it says
    /// whether the move is one to interrupt the person for ([`raised`]): a system notification
    /// is sent on the rising edge, never for a chat that merely moved while an item stood.
    pub fn standing(&self, number: u32) -> Standing {
        self.chats
            .get(&number)
            .map_or(Standing::default(), |tracked| Standing {
                queued: tracked.queued(),
                reasons: tracked.chat.reasons(),
            })
    }

    /// A tool hook of child agent `agent` of chat `number` was heard: a Codex child's first
    /// hook is one. Answers whether anything a
    /// reader can see changed: nothing does for a chat the board does not have.
    ///
    /// **Not checked against the chat's conversation** as a report is, because a tool call
    /// carries none. It is admitted by the chat's own token, as the event log admits it, so
    /// a sub-agent of a harness nested in the chat's shell can show as a child of the chat:
    /// a row that is wrong, never a state of the chat that is.
    pub fn child_heard(&mut self, number: u32, agent: &str) -> bool {
        self.tell(number, || Move::ChildHeard {
            agent: agent.to_owned(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.child_heard(agent));
        self.stamp(number, changed)
    }

    /// The child agents of chat `number`'s current run, oldest first; none for a chat the
    /// board does not have.
    pub fn children(&self, number: u32) -> Vec<children::Child> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.children().to_vec())
            .unwrap_or_default()
    }

    /// Chat `number` as the person reads it ([`Chat::shown_state`], #4562).
    pub fn shown_state(&self, number: u32) -> State {
        self.chats
            .get(&number)
            .map_or_else(|| self.state(number), |tracked| tracked.chat.shown_state())
    }

    /// **Whether chat `number`'s turn ended on the person** (#6036, ADR 0121 decision 2): it is
    /// waiting, and not on work of its own (#3878), which ends by itself, nor held for a chat it
    /// waits on (#1491). What tells a chat in the queue that waits on their reply from one there
    /// only for an update.
    pub fn turn_ended_on_the_person(&self, number: u32) -> bool {
        self.shown_state(number) == State::Waiting
            && self.own_work(number).is_none()
            && !self.held(number)
    }

    /// Whether a background turn runs over chat `number`'s wait on the person
    /// ([`Chat::background_turn`], #4562).
    pub fn background_turn(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.background_turn())
    }

    /// The person sent chat `number` a line ([`Chat::replied`], #4562). Answers whether anything
    /// a reader can see changed.
    pub fn replied(&mut self, number: u32) -> bool {
        self.tell(number, || Move::Replied);
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.replied());
        self.stamp(number, changed)
    }

    /// The operator ignored this chat's request (charter-app#248). Answers whether anything a
    /// reader can see changed: `false` for a chat that was not asking, or is not on the board.
    ///
    /// **Not stamped as a move.** [`Board::moved_at`] orders chats by what THEY last did
    /// (ADR 0039), and the operator dismissing a request is not something the chat did.
    pub fn ignored(&mut self, number: u32) -> bool {
        self.tell(number, || Move::Ignored);
        self.chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.ignored())
    }

    /// The person answered chat `number`'s prompt in the window ([`Chat::answered`]). Answers
    /// whether anything a reader can see changed.
    pub fn answered(&mut self, number: u32) -> bool {
        self.tell(number, || Move::Answered);
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.answered());
        self.stamp(number, changed)
    }

    /// The person answered, in the window, the prompt `asker` showed in chat `number`
    /// ([`Chat::answered_by`], #1644). Answers whether anything a reader can see changed.
    pub fn answered_by(&mut self, number: u32, asker: &crate::harness::hooked::Asker) -> bool {
        self.tell(number, || Move::AnsweredBy {
            asker: asker.clone(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.answered_by(asker));
        self.stamp(number, changed)
    }

    /// **Whether `speaker` is the harness run chat `number` adopted** (#1601, #1981): what a
    /// line that is not a report is judged by before the app keeps anything it says of the
    /// chat. A harness nested in the chat, or a job it started, holds the chat's token and sits
    /// in its process tree, and speaks for nobody.
    pub fn spoken_by(&self, number: u32, speaker: &crate::hookwire::Speaker) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.spoke(speaker))
    }

    /// **Whether this board would take `report` as the word of chat `number`'s own run**, for who
    /// hears it before the board does: the first one of a run is adopted, and one after a `/clear`
    /// followed, only as the board takes it. Moves nothing.
    pub fn would_take(&self, number: u32, report: &crate::hookwire::Report) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.clone().take(report))
    }

    /// A tool hook of chat `number`'s own said `said` ([`Chat::tool_said`], #1601): it may have
    /// got past the prompt it was stopped on. Only where `speaker` is the harness run chat
    /// `number` adopted: a harness nested in the chat, or a job it started, holds the chat's
    /// token and sits in its process tree, and must not say the chat got past its prompt.
    /// Answers whether anything a reader can see changed.
    pub fn tool_said_by(
        &mut self,
        number: u32,
        speaker: &crate::hookwire::Speaker,
        said: &crate::doing::Said,
    ) -> bool {
        self.tell(number, || Move::ToolSaidBy {
            speaker: speaker.clone(),
            said: said.clone(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .filter(|tracked| tracked.spoke(speaker))
            .is_some_and(|tracked| tracked.chat.tool_said(said));
        self.stamp(number, changed)
    }

    /// A tool hook of helper `agent` of chat `number` said `said` ([`Chat::child_tool_said`],
    /// #1644), only where `speaker` is the run the chat adopted, as [`Board::tool_said_by`]
    /// holds it. Answers whether anything a reader can see changed.
    pub fn child_tool_said_by(
        &mut self,
        number: u32,
        agent: &str,
        speaker: &crate::hookwire::Speaker,
        said: &crate::doing::Said,
    ) -> bool {
        self.tell(number, || Move::ChildToolSaidBy {
            agent: agent.to_owned(),
            speaker: speaker.clone(),
            said: said.clone(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .filter(|tracked| tracked.spoke(speaker))
            .is_some_and(|tracked| tracked.chat.child_tool_said(agent, said));
        self.stamp(number, changed)
    }

    /// The chat's program exited. Answers whether anything a reader can see changed.
    pub fn exited(&mut self, number: u32, code: Option<i32>) -> bool {
        self.tell(number, || Move::Exited { code });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.exited(code));
        self.stamp(number, changed)
    }

    /// **The chat's program ended with `exit`** ([`Board::exited`]). A signal leaves no code and is
    /// no clean end. **One whose code is lost**, as a program's is that ran on past the host that
    /// started it (#10269), ended cleanly only where its session said first that it was over, as
    /// its run's end in the event log says (V27b).
    pub fn program_ended(&mut self, number: u32, exit: &crate::session::Exit) -> bool {
        let code = match exit {
            // Its host may have heard its session say so with no window linked (#10514).
            lost if lost.not_known() => (lost.after_its_session()
                || self
                    .chats
                    .get(&number)
                    .is_some_and(|tracked| tracked.chat.said_over))
            .then_some(0),
            crate::session::Exit::Code(code) => i32::try_from(*code).ok(),
            crate::session::Exit::Signal(_) => None,
        };
        self.exited(number, code)
    }

    /// When this chat last moved, as a count of moves on every board in this process — bigger
    /// is more recent, on this board and against any other ([`MOVES`]).
    ///
    /// **A count and not a clock, deliberately.** The only thing anything asks of it is an
    /// order: ADR 0039 puts the chat strip's overflow menu in last-activity order,
    /// and an order is all that needs. Three things follow from choosing the weaker fact:
    ///
    /// * There is no clock to disagree with. Two chats that moved in the same millisecond
    ///   still have an order, and nothing depends on the machine's time going forwards.
    /// * It is a `u32`, which is what can cross the app's boundary. `specta` refuses to
    ///   export a `u64` and the app panics at startup in a debug build when one is reached
    ///   for, so the obvious spelling of a wall-clock stamp is one this codebase cannot
    ///   carry.
    /// * A number that cannot be rendered as a date will not be drawn as one. "3 minutes
    ///   ago" is a claim this board cannot make — a hook fires when a turn moves, not on a
    ///   timer — and a field that could be formatted that way is one that eventually would
    ///   be.
    ///
    /// **It advances only when a reader would see a difference**, which is the same
    /// condition [`Board::reported`] and [`Board::exited`] already answer. A hook that
    /// fires and changes nothing pushes no event to any window, so a stamp that moved on it
    /// would be one no window could ever learn — and making every hook an event is the cost
    /// ADR 0039 names as the one not to pay ("a field on an event that already fires is
    /// cheap; a new event is not").
    ///
    /// **The cost of that, stated:** a long turn that fires fifty hooks and stays `running`
    /// throughout moved once, when it started running. The order is "which chat's state
    /// changed most recently", not "which chat is busiest", and those differ for exactly
    /// that chat.
    ///
    /// A chat the board does not have reads `0`. Every chat it does have has moved at least
    /// once, because opening it is a move — so `0` means "not on this board", and a reader
    /// sorting on it puts such a chat last.
    pub fn moved_at(&self, number: u32) -> u32 {
        self.chats
            .get(&number)
            .map_or(0, |tracked| tracked.moved_at)
    }

    /// Stamps `number` with a fresh move when `changed`, and answers `changed` unaltered.
    fn stamp(&mut self, number: u32, changed: bool) -> bool {
        if changed {
            let moved_at = self.moved();
            if let Some(tracked) = self.chats.get_mut(&number) {
                tracked.moved_at = moved_at;
            }
        }
        changed
    }

    /// The next move's count.
    ///
    /// Saturating rather than wrapping: at four billion moves the order stops improving,
    /// which is a menu in the wrong order, where a wrap would put the newest chat first at
    /// the top of the list one move and last the next. Nothing reaches it — a hook event a
    /// second for a century is three billion — and the arithmetic is written down anyway
    /// because `u32` is a boundary this file chose rather than one it was given.
    fn moved(&mut self) -> u32 {
        use std::sync::atomic::Ordering;
        // `try_update` only fails when the closure answers `None`, and this one never does,
        // so both arms hold the count as it was before this move.
        let was = MOVES
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |was| {
                Some(was.saturating_add(1))
            })
            .unwrap_or_else(|was| was);
        was.saturating_add(1)
    }

    /// The conversation this chat holds NOW, where charter knows one — the id charter started
    /// it under, or the one its own harness moved to on `/clear` (C6), which [`Tracked::take`]
    /// follows. `None` for a chat the board does not have, or one whose harness has not named
    /// a conversation yet.
    ///
    /// **Now, and not the one it was started under**, because the thing it names moves: Claude
    /// Code's `statusLine` payload carries the CURRENT session id, so the usage it records
    /// after a `/clear` is filed under the new one. A reader keyed on the start id would
    /// draw the conversation the operator cleared away. And never a nested harness's: the
    /// board refuses to follow a report from any process but the chat's own (C5).
    pub fn conversation(&self, number: u32) -> Option<&str> {
        self.chats.get(&number)?.conversation.as_deref()
    }

    /// What this chat is doing. A chat the app does not have is [`State::Unknown`], which is
    /// what it looks like from outside.
    pub fn state(&self, number: u32) -> State {
        self.chats
            .get(&number)
            .map_or(State::Unknown, |tracked| tracked.chat.state())
    }

    /// Whether this chat is asking the operator something mid-turn ([`Chat::asking`]). A chat
    /// the board does not have asks nothing.
    pub fn asking(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.asking())
    }

    /// Whether chat `number` is stopped on the prompt it asked mid-turn, now
    /// ([`Chat::waits_on_its_prompt`], #1601). A chat the board does not have waits on nothing.
    pub fn waits_on_its_prompt(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.waits_on_its_prompt())
    }

    /// Which prompt chat `number` waits on in its terminal now ([`Chat::its_prompt`], #1691).
    pub fn its_prompt(&self, number: u32) -> Option<crate::harness::model::Prompt> {
        self.chats
            .get(&number)
            .and_then(|tracked| tracked.chat.its_prompt())
    }

    /// Chat `number`'s permission hook gave up on an ask `asker` asked ([`Chat::hook_gave_up`],
    /// R-204). Only where `speaker` is the harness run chat `number` adopted, as
    /// [`Board::tool_said_by`] holds a tool line (Q266): a harness nested in the chat holds its
    /// token and sits in its process tree, and its prompt is none of the chat's. Answers whether
    /// anything a reader can see changed: nothing does for a chat the board does not have.
    pub fn hook_gave_up(
        &mut self,
        number: u32,
        speaker: &crate::hookwire::Speaker,
        asker: &crate::harness::hooked::Asker,
    ) -> bool {
        self.tell(number, || Move::HookGaveUp {
            speaker: speaker.clone(),
            asker: asker.clone(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .filter(|tracked| tracked.spoke(speaker))
            .is_some_and(|tracked| tracked.chat.hook_gave_up(asker));
        self.stamp(number, changed)
    }

    /// Whether chat `number` waits in its terminal on a prompt its permission hook gave up on
    /// ([`Chat::waits_in_its_terminal`], R-204). A chat the board does not have waits on nothing.
    pub fn waits_in_its_terminal(&self, number: u32) -> bool {
        self.chats
            .get(&number)
            .is_some_and(|tracked| tracked.chat.waits_in_its_terminal())
    }

    /// How many prompts have started a turn of this chat ([`Chat::turns`]); none for a chat the
    /// board does not have.
    pub fn turns(&self, number: u32) -> u32 {
        self.chats
            .get(&number)
            .map_or(0, |tracked| tracked.chat.turns())
    }

    /// A chat `number` handed work to, `from`, has reported back to it (charter-app#259).
    /// Answers whether anything a reader can see changed: nothing does for a chat the board
    /// does not have, or one whose program is gone.
    pub fn reported_back(&mut self, number: u32, from: &str) -> bool {
        self.tell(number, || Move::ReportedBack {
            from: from.to_owned(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.reported_back(from));
        self.stamp(number, changed)
    }

    /// The operator stopped `from`, a chat `number` started (#1448). Answers whether anything
    /// a reader can see changed: nothing does for a chat the board does not have, or one whose
    /// program is gone.
    pub fn stopped_below(&mut self, number: u32, from: &str) -> bool {
        self.tell(number, || Move::StoppedBelow {
            from: from.to_owned(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.stopped_below(from));
        self.stamp(number, changed)
    }

    /// The chats `number` started that the operator stopped and it has not been told of yet.
    pub fn stopped_of(&self, number: u32) -> Vec<String> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.stopped().to_vec())
            .unwrap_or_default()
    }

    /// The app found that chat `number` needs the person, for `need` (#1448). Answers whether
    /// anything a reader can see changed: nothing does for a chat the board does not have, or
    /// one whose program is gone.
    pub fn needs(&mut self, number: u32, need: Need) -> bool {
        self.tell(number, || Move::Needs { need: need.clone() });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.needs_the_person(need));
        self.stamp(number, changed)
    }

    /// Why chat `number` needs the person beyond what its own hooks said, oldest first.
    pub fn needs_of(&self, number: u32) -> Vec<Need> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.needs().to_vec())
            .unwrap_or_default()
    }

    /// Chat `number`'s report reached the chat that asked for it
    /// ([`Chat::reported_to_its_asker`]). Nothing a reader can see changes.
    pub fn reported_to_its_asker(&mut self, number: u32) {
        self.tell(number, || Move::ReportedToItsAsker);
        if let Some(tracked) = self.chats.get_mut(&number) {
            tracked.chat.reported_to_its_asker();
        }
    }

    /// charter's `pre-commit` refused a commit chat `number` made (SQ-16). Answers whether
    /// anything a reader can see changed: nothing does for a chat the board does not have, or
    /// one whose program is gone.
    pub fn commit_refused(&mut self, number: u32, what: &str) -> bool {
        self.tell(number, || Move::CommitRefused {
            what: what.to_owned(),
        });
        let changed = self
            .chats
            .get_mut(&number)
            .is_some_and(|tracked| tracked.chat.commit_refused(what));
        self.stamp(number, changed)
    }

    /// The refused commits of chat `number` not yet seen, oldest first.
    pub fn refusals(&self, number: u32) -> Vec<String> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.refusals().to_vec())
            .unwrap_or_default()
    }

    /// The chats that reported back to `number` and have not been read, oldest first.
    pub fn reports(&self, number: u32) -> Vec<String> {
        self.chats
            .get(&number)
            .map(|tracked| tracked.chat.reports().to_vec())
            .unwrap_or_default()
    }

    /// Every chat waiting on the operator, in the order they were opened. Which chats those
    /// are is [`Chat::needs_you`]'s rule, a grade's chat left out (#3583).
    pub fn needs_you(&self) -> Vec<u32> {
        self.chats
            .iter()
            .filter(|(_, tracked)| tracked.queued())
            .map(|(number, _)| *number)
            .collect()
    }
}

#[cfg(test)]
mod background_turn_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_answered_in_the_window_puts_the_turn_back_to_running_and_still_asking() {
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Notification);
        assert_eq!((chat.state(), chat.asking()), (State::Waiting, true));
        assert!(chat.needs_you());

        assert!(chat.answered());

        assert_eq!((chat.state(), chat.asking()), (State::Running, true));
        assert!(!chat.needs_you());
        // Once is all: a second answer, or one to a chat asking nothing, moves nothing.
        assert!(!chat.answered());
        let mut idle = Chat::new();
        idle.reported(Event::UserPromptSubmit);
        idle.reported(Event::Stop);
        assert!(!idle.answered());
        // The turn's end clears it, as it does any prompt.
        chat.reported(Event::Stop);
        assert_eq!((chat.state(), chat.asking()), (State::Waiting, false));
    }

    #[test]
    fn a_chat_nothing_has_reported_is_unknown_and_wants_nobody() {
        // Spec decision 3: a harness with no state hook shows `unknown`, labelled as unknown.
        // A chat that has reported nothing is indistinguishable from one that never will.
        let chat = Chat::new();

        assert_eq!(chat.state(), State::Unknown);
        assert!(!chat.needs_you());
    }

    use crate::harness::model::{Ask, Began, Item, Said, Session, Turn};

    fn said_started(started: Started) -> Detail {
        Detail {
            started,
            ..Detail::default()
        }
    }

    fn said_ending(ending: Ending) -> Detail {
        Detail {
            ending,
            ..Detail::default()
        }
    }

    #[test]
    fn a_session_start_is_a_session_beginning_unless_it_was_a_compaction() {
        assert_eq!(
            Event::SessionStart.said(said_started(Started::Freshly)),
            Said::Session(Session::Began(Began::Fresh))
        );
        // Nothing said which is what a session start means when nothing says otherwise.
        assert_eq!(
            Event::SessionStart.said(said_started(Started::Unsaid)),
            Said::Session(Session::Began(Began::Fresh))
        );
        assert_eq!(
            Event::SessionStart.said(said_started(Started::Cleared)),
            Said::Session(Session::Began(Began::Cleared))
        );
        assert_eq!(
            Event::SessionStart.said(said_started(Started::Compacted)),
            Said::Session(Session::Compacted)
        );
    }

    #[test]
    fn a_session_end_for_a_clear_is_not_the_session_ending() {
        // Measured on claude 2.1.276: `/clear` fires `SessionEnd(reason=clear)` and then
        // `SessionStart(source=clear)` from the same process.
        assert_eq!(
            Event::SessionEnd.said(said_ending(Ending::Cleared)),
            Said::Session(Session::ClearedAway)
        );
        assert_eq!(
            Event::SessionEnd.said(said_ending(Ending::ForGood)),
            Said::Session(Session::Ended)
        );
    }

    #[test]
    fn a_prompt_begins_a_turn_and_stop_ends_it() {
        assert_eq!(
            Event::UserPromptSubmit.said(Detail::default()),
            Said::Turn(Turn::Began)
        );
        assert_eq!(Event::Stop.said(Detail::default()), Said::Turn(Turn::Ended));
    }

    #[test]
    fn a_notification_is_an_ask_with_no_options_said() {
        assert_eq!(
            Event::Notification.said(Detail::default()),
            Said::Ask(Ask::default())
        );
    }

    #[test]
    fn a_child_agent_finishing_is_an_item_of_the_turn_and_not_its_end() {
        assert_eq!(
            Event::SubagentStop.said(Detail::default()),
            Said::Item(Item::ChildEnded)
        );
    }

    #[test]
    fn a_chat_moves_on_what_its_harness_said_in_the_neutral_model() {
        // ADR 0073: the board reads the neutral model, so a level-3 adapter that says a turn
        // began moves a chat exactly as a level-2 `UserPromptSubmit` does.
        use crate::harness::model::{Ask, Said, Turn};
        let mut chat = Chat::new();

        assert!(chat.heard(&Said::Turn(Turn::Began)));
        assert_eq!(chat.state(), State::Running);
        assert!(chat.heard(&Said::Ask(Ask::default())));
        assert!(chat.asking());
        assert!(chat.needs_you());
    }

    #[test]
    fn a_plan_or_usage_moves_no_chat() {
        // Neither is a state the board draws, at any level.
        use crate::harness::model::{Plan, Said, Turn, Usage};
        let mut chat = Chat::new();
        chat.heard(&Said::Turn(Turn::Began));

        assert!(!chat.heard(&Said::Plan(Plan::default())));
        assert!(!chat.heard(&Said::Usage(Usage::default())));
        assert_eq!(chat.state(), State::Running);
    }

    #[test]
    fn a_prompt_puts_a_chat_in_a_turn() {
        // Measured on claude 2.1.276: UserPromptSubmit is the turn's rising edge, and the
        // Python charter's `hooks.userpromptsubmit` calls it exactly that.
        let mut chat = Chat::new();

        assert!(chat.reported(Event::UserPromptSubmit));
        assert_eq!(chat.state(), State::Running);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_turn_that_ends_hands_the_chat_back_to_you() {
        // `Stop` is the falling edge. The agent has nothing more to do, so the next move is
        // the operator's — which is what the queue is for.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(chat.reported(Event::Stop));
        assert_eq!(chat.state(), State::Waiting);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_stop_from_an_older_hook_saying_helpers_work_waits_and_keeps_what_it_needed() {
        // #1626: the harness wakes it when its helpers finish, so this `Stop` is no edge. An
        // older hook's line says only that much (#3878): one helper, with no limit.
        let helpers = Detail {
            helpers_at_work: true,
            ..Detail::default()
        };
        let older = crate::ownwork::Said::helpers_of_an_older_hook();
        assert_eq!(
            Event::Stop.said(helpers.clone()),
            Said::Turn(Turn::WaitsOnItsOwnWork(older))
        );
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.commit_refused("a refused commit");

        // No clock is needed for a wait with no limit.
        chat.reported_from(Event::Stop, helpers);

        assert_eq!(chat.state(), State::Waiting);
        assert_eq!(chat.own_work().map(|work| work.helpers), Some(1));
        assert!(
            chat.needs_you(),
            "what it already needed the person for went"
        );
        assert!(!chat.held());
        // The turn after its helpers' end ends, with nothing in flight: the person's move.
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Stop);
        assert_eq!(chat.state(), State::Waiting);
        assert_eq!(chat.own_work(), None);
        assert!(chat.needs_you());
    }

    /// The app's clock as these turns end: 1000 seconds since 1970.
    const NOW: i64 = 1_000;

    /// What the app says as it applies a turn's end at [`NOW`], with nothing else waited on.
    const AT_NOW: Waits = Waits {
        background_turn: false,
        tasks: 0,
        its_asker: false,
        its_dispatcher: false,
        line_coming: false,
        on_a_notice: false,
        now: NOW,
    };

    /// A chat in a turn, whose turn ends saying it waits on `work`, applied with `waits`.
    fn ended_on(work: crate::ownwork::Said, waits: Waits) -> Chat {
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        let said = Event::Stop.said(Detail {
            own_work: work,
            ..Detail::default()
        });
        chat.heard_while(&said, waits);
        chat
    }

    /// One background command, whose wait lapses an hour after the turn's end.
    const A_SHELL: crate::ownwork::Said = crate::ownwork::Said {
        helpers: 0,
        workflows: 0,
        monitors: 0,
        shells: 1,
        wakes_in: None,
        lapses_in: Some(3_600),
    };

    /// Two monitors, which hold the wait with no limit.
    const TWO_MONITORS: crate::ownwork::Said = crate::ownwork::Said {
        helpers: 0,
        workflows: 0,
        monitors: 2,
        shells: 0,
        wakes_in: None,
        lapses_in: None,
    };

    #[test]
    fn a_turn_that_ends_on_work_of_its_own_is_waiting_and_needs_nobody() {
        let mut chat = ended_on(TWO_MONITORS, AT_NOW);

        assert_eq!(chat.state(), State::Waiting);
        assert_eq!(chat.own_work().map(|work| work.monitors), Some(2));
        assert!(!chat.needs_you());
        // The idle nudge of a chat waiting on its own work is no hand either.
        chat.reported_from(
            Event::Notification,
            Detail {
                idle: true,
                ..Detail::default()
            },
        );
        assert!(!chat.needs_you());
        // A wait with no limit never lapses.
        assert!(!chat.own_work_lapsed(i64::MAX, Waits::default()));
        // Its work woke it, and the turn after ends with nothing in flight: the person's.
        chat.reported(Event::UserPromptSubmit);
        assert_eq!(chat.own_work(), None);
        chat.reported(Event::Stop);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_wait_is_stamped_on_the_app_s_clock_as_its_turn_s_end_is_applied() {
        let wake = crate::ownwork::Said {
            wakes_in: Some(600),
            lapses_in: Some(900),
            ..crate::ownwork::Said::default()
        };
        let chat = ended_on(wake, AT_NOW);
        let work = chat.own_work().expect("waiting");
        assert_eq!(
            (work.wakes_at, work.until),
            (Some(NOW + 600), Some(NOW + 900))
        );
    }

    #[test]
    fn a_wait_with_a_limit_and_no_clock_to_time_it_is_the_person_s() {
        let chat = ended_on(A_SHELL, Waits::default());
        assert_eq!(chat.own_work(), None);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_wait_on_a_background_command_needs_the_person_once_its_limit_passes() {
        let mut chat = ended_on(A_SHELL, AT_NOW);
        let until = NOW + 3_600;

        assert!(!chat.own_work_lapsed(until - 1, Waits::default()));
        assert!(!chat.needs_you());

        assert!(chat.own_work_lapsed(until, Waits::default()));
        assert_eq!(chat.own_work(), None);
        assert!(chat.needs_you());
        // Lapsed once: a second look changes nothing.
        assert!(!chat.own_work_lapsed(until + 1_000, Waits::default()));
    }

    #[test]
    fn a_lapsed_wait_of_a_chat_waiting_on_its_tasks_is_held_for_them() {
        let mut chat = ended_on(A_SHELL, AT_NOW);
        // Its tasks ended while it waited: nothing rests it while its own wait holds.
        assert!(!chat.rested());

        let tasks = Waits {
            tasks: 2,
            ..Waits::default()
        };
        assert!(chat.own_work_lapsed(NOW + 3_600, tasks));
        assert!(!chat.needs_you());
        assert!(chat.held());
        // Its tasks over, it rests on the person.
        assert!(chat.rested());
        assert!(chat.needs_you());
    }

    #[test]
    fn an_ask_while_waiting_on_its_own_work_needs_the_person_at_once() {
        for ask in [
            Notified::Asks(crate::harness::model::Prompt::Permission),
            Notified::Asks(crate::harness::model::Prompt::Question),
            Notified::Unsaid,
        ] {
            let mut chat = ended_on(TWO_MONITORS, AT_NOW);

            chat.reported_from(
                Event::Notification,
                Detail {
                    notified: ask,
                    ..Detail::default()
                },
            );

            assert!(chat.needs_you(), "{ask:?}");
            assert!(chat.waits_on_its_prompt(), "{ask:?}");
            assert_eq!(chat.own_work(), None, "{ask:?}");
        }
    }

    #[test]
    fn a_turn_that_ends_on_its_own_work_after_a_sandbox_block_s_notice_is_the_person_s() {
        let chat = ended_on(
            TWO_MONITORS,
            Waits {
                on_a_notice: true,
                ..AT_NOW
            },
        );
        assert_eq!(chat.own_work(), None);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_sandbox_block_heard_while_it_waits_needs_the_person_at_once() {
        let mut chat = ended_on(TWO_MONITORS, AT_NOW);
        assert!(!chat.needs_you());

        assert!(chat.blocked_while_waiting());

        assert_eq!(chat.own_work(), None);
        assert!(chat.needs_you());
        // A chat that waits on nothing of its own is not moved by it.
        assert!(!chat.blocked_while_waiting());
        let mut working = Chat::new();
        working.reported(Event::UserPromptSubmit);
        assert!(!working.blocked_while_waiting());
        assert!(!working.needs_you());
    }

    #[test]
    fn a_waiting_chat_s_end_ends_its_wait() {
        let mut chat = ended_on(A_SHELL, AT_NOW);

        assert!(chat.exited(Some(0)));

        assert_eq!(chat.own_work(), None);
        assert!(!chat.own_work_lapsed(NOW + 3_600, Waits::default()));
        assert!(!chat.blocked_while_waiting());
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_harness_that_asks_something_mid_turn_needs_you_at_once() {
        // Claude Code fires `Notification` for a permission prompt: the turn has not ended,
        // but it cannot go on without an answer.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(chat.reported(Event::Notification));
        assert_eq!(chat.state(), State::Waiting);
        assert!(chat.needs_you());
    }

    #[test]
    fn answering_the_question_puts_the_chat_back_in_its_turn() {
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Notification);

        // The operator answered and the harness carried on: the next thing it fires is the
        // turn's own end, and until then it is running again.
        assert!(chat.reported(Event::UserPromptSubmit));
        assert_eq!(chat.state(), State::Running);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_turn_that_ends_after_a_question_still_needs_you() {
        // The chat was already `Waiting` from the `Notification`, so the STATE does not
        // change — but the reason did, and the queue must still hold it.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Notification);

        chat.reported(Event::Stop);
        assert_eq!(chat.state(), State::Waiting);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_chat_that_has_never_run_is_waiting_for_a_prompt_but_asks_for_nobody() {
        // A fresh chat, and every chat M1.7 puts back at a launch, is waiting on the
        // operator in the plainest sense — it wants a first prompt. It has not ASKED for
        // anything, and a launch that dropped twenty chats into the queue would empty the
        // queue of its meaning.
        let mut chat = Chat::new();

        assert!(chat.reported(Event::SessionStart));
        assert_eq!(chat.state(), State::Waiting);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_compaction_in_the_middle_of_a_turn_does_not_say_the_turn_is_over() {
        // **A defect an independent review found.** `SessionStart` is not only a launch:
        // Claude Code fires it for `clear` and `compact` too, and auto-compact fires mid
        // turn. The chat used to drop to `waiting` while the agent was still working, so the
        // sidebar said idle and the queue was wrong until the next event.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(!chat.reported_from(Event::SessionStart, from(Started::Compacted)));

        assert_eq!(chat.state(), State::Running);
        assert!(!chat.needs_you());
    }

    #[test]
    fn what_a_session_start_was_for_is_read_from_the_word_the_harness_used() {
        // A surviving mutant: `"clear"` mapped to `Compacted` passed everything, because the
        // behaviour tests construct `Started` directly and nothing tested the parsing. The two
        // words mean opposite things, so getting them the wrong way round is silent.
        assert_eq!(Started::of(Some("startup")), Started::Freshly);
        assert_eq!(Started::of(Some("resume")), Started::Freshly);
        assert_eq!(Started::of(Some("clear")), Started::Cleared);
        assert_eq!(Started::of(Some("compact")), Started::Compacted);
        // A harness that names none, or one charter has not measured. The plain meaning.
        assert_eq!(Started::of(None), Started::Unsaid);
        assert_eq!(Started::of(Some("something-new")), Started::Unsaid);
        assert!(Started::of(Some("clear")).began_a_session());
        assert!(!Started::of(Some("compact")).began_a_session());
    }

    #[test]
    fn clearing_the_conversation_does_end_the_turn() {
        // The other half, and the reason the payload's `source` is carried rather than
        // guessed at: `/clear` fires the same event as a compaction and means the opposite.
        // A rule of "never over a running turn" got this one wrong, and a rule of "always"
        // got the compaction wrong.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(chat.reported_from(Event::SessionStart, from(Started::Cleared)));

        assert_eq!(chat.state(), State::Waiting);
    }

    #[test]
    fn a_session_start_that_says_nothing_is_a_session_beginning() {
        // A harness that names no `source` means the plain thing. (Not Codex: it was believed
        // to name none, and measured sending `startup` — #27.)
        let mut chat = Chat::new();

        assert!(chat.reported_from(Event::SessionStart, from(Started::Unsaid)));

        assert_eq!(chat.state(), State::Waiting);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_turn_that_ends_needs_you_even_if_its_prompt_was_never_seen() {
        // The app can miss an event — a hook that could not reach it, or a harness attached
        // part-way. A `Stop` still means the turn is over and the next move is the
        // operator's, so it queues on its own rather than on a prompt the app remembers.
        let mut chat = Chat::new();
        chat.reported(Event::SessionStart);

        assert!(chat.reported(Event::Stop));
        assert_eq!(chat.state(), State::Waiting);
        assert!(chat.needs_you());
    }

    #[test]
    fn a_sub_agent_finishing_does_not_end_the_turn_that_dispatched_it() {
        // `charter/hooks.py:stop` says why this is not the same event: a fan-out would blink
        // the chat out of `running` several times over, in the middle of work still going.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(!chat.reported(Event::SubagentStop));
        assert_eq!(chat.state(), State::Running);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_session_that_ends_is_done_and_wants_nothing() {
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Stop);

        assert!(chat.reported(Event::SessionEnd));
        assert_eq!(chat.state(), State::Done);
        assert!(!chat.needs_you(), "an ended chat cannot be attended to");
    }

    #[test]
    fn a_program_that_exits_non_zero_failed() {
        // No hook reports this, and none can: the process is gone. The exit status is the
        // program telling the app directly, which is not the harness OUTPUT that ADR 0018
        // forbids reading.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);

        assert!(chat.exited(Some(1)));
        assert_eq!(chat.state(), State::Failed);
        assert!(!chat.needs_you());
    }

    #[test]
    fn a_program_that_exits_cleanly_is_done_even_with_no_hook_behind_it() {
        // A harness that carries no state hook at all is `unknown` for its whole life, and
        // then its program exits. "Done" is the honest word for that, and it is the one
        // thing such a chat can ever say.
        let mut chat = Chat::new();

        assert_eq!(chat.state(), State::Unknown);
        assert!(chat.exited(Some(0)));
        assert_eq!(chat.state(), State::Done);
    }

    #[test]
    fn a_program_killed_by_a_signal_failed() {
        // No code at all is what a signal leaves behind. It is not a clean end.
        let mut chat = Chat::new();

        assert!(chat.exited(None));
        assert_eq!(chat.state(), State::Failed);
    }

    #[test]
    fn a_hook_that_arrives_after_the_program_is_gone_changes_nothing() {
        // Hooks run as the harness's children and can outlive it by a moment. A `Stop` that
        // lands after the exit must not resurrect a dead chat into the queue.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.exited(Some(1));

        assert!(!chat.reported(Event::Stop));
        assert_eq!(chat.state(), State::Failed);
        assert!(!chat.needs_you());
    }

    #[test]
    fn every_event_survives_the_word_that_names_it() {
        for event in [
            Event::SessionStart,
            Event::UserPromptSubmit,
            Event::Notification,
            Event::SubagentStop,
            Event::Stop,
            Event::SessionEnd,
        ] {
            assert_eq!(Event::parse(event.word()), Some(event));
        }
    }

    #[test]
    fn the_words_are_the_ones_the_python_charter_s_hooks_json_already_uses() {
        // `hooks/hooks.json` in the charter plugin calls `charter hook sessionstart`,
        // `userpromptsubmit` and `stop`. The Rust binary takes the same words, so a plugin
        // pointed at it needs no new spelling.
        assert_eq!(Event::parse("sessionstart"), Some(Event::SessionStart));
        assert_eq!(
            Event::parse("userpromptsubmit"),
            Some(Event::UserPromptSubmit)
        );
        assert_eq!(Event::parse("stop"), Some(Event::Stop));
        assert_eq!(Event::parse("notification"), Some(Event::Notification));
        assert_eq!(Event::parse("subagentstop"), Some(Event::SubagentStop));
        assert_eq!(Event::parse("sessionend"), Some(Event::SessionEnd));
    }

    #[test]
    fn a_word_that_names_no_state_event_is_refused() {
        // `pretooluse` is the GUARD's, answered by the Python charter and not by this one.
        // Taking the word here would be answering less than the guard does.
        for word in [
            "pretooluse",
            "posttooluse",
            "",
            "SessionStart",
            "sessionstar",
        ] {
            assert_eq!(
                Event::parse(word),
                None,
                "{word:?} was taken as a state event"
            );
        }
    }

    use crate::harness::Harness;

    /// A `SessionStart` that says what it was for.
    fn from(started: Started) -> Detail {
        Detail {
            started,
            ..Detail::default()
        }
    }
    use crate::hookwire::Conversation;

    /// A conversation id both implementations accept (`SessionId`).
    const A: &str = "11111111-2222-4333-8444-555555555555";
    const B: &str = "22222222-3333-4444-8555-666666666666";
    const NESTED: &str = "99999999-9999-4999-8999-999999999999";

    /// A report from a harness that names a pid — Claude Code.
    fn report(chat: u32, event: Event, conversation: Option<&str>) -> crate::hookwire::Report {
        from_pid(chat, event, conversation, CLAUDE)
    }

    /// A chat running Claude Code, under the conversation charter chose for it.
    fn claude_chat(board: &mut Board, chat: u32, conversation: Option<&str>) {
        board.opened(
            chat,
            Some(Harness::ClaudeCode),
            conversation.map(str::to_owned),
        );
    }

    /// The pid one harness process keeps for its whole life. A second one is a second pid.
    const CLAUDE: u32 = 4242;

    fn from_pid(
        chat: u32,
        event: Event,
        conversation: Option<&str>,
        pid: u32,
    ) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: None,
            chat,
            event,
            conversation: match conversation {
                Some(said) => Conversation::Named(said.to_owned()),
                None => Conversation::Unknown,
            },
            pid: Some(pid),
            detail: Detail::default(),
        }
    }

    /// A report from a harness that names no pid — Codex, and anything not Claude Code.
    fn unsigned(chat: u32, event: Event, conversation: Option<&str>) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: None,
            chat,
            event,
            conversation: match conversation {
                Some(said) => Conversation::Named(said.to_owned()),
                None => Conversation::Unknown,
            },
            pid: None,
            detail: Detail::default(),
        }
    }

    #[test]
    fn the_board_moves_the_chat_a_report_names() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));

        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(A))));

        assert_eq!(board.state(7), State::Running);
        assert_eq!(board.needs_you(), Vec::<u32>::new());
    }

    #[test]
    fn a_harness_nested_inside_a_chat_cannot_move_the_chat_it_runs_in() {
        // ADR 0024, C5: a `claude` started inside the chat's own shell inherits
        // `CHARTER_CHAT` and reports a new id **from its own `CLAUDE_PID`**. Its `Stop`
        // would otherwise mark the outer chat as finished while it is still working.
        //
        // The pid is what makes this test about nesting. An earlier version wrote the nested
        // report with the chat's OWN pid, which is not a nested harness at all — it is
        // `/clear` (C6), and the two are not the same event.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(!board.reported(&from_pid(7, Event::Stop, Some(NESTED), CLAUDE + 1)));

        assert_eq!(board.state(7), State::Running);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_harness_that_names_its_own_conversation_is_adopted_at_its_first_report() {
        // Codex has no flag to choose an id (openai/codex#14482), so charter learns it from
        // the first report and holds the chat to it from then on (ADR 0024, decision 2).
        let mut board = Board::new();
        board.opened(7, Some(Harness::Codex), None);

        assert!(board.reported(&unsigned(7, Event::UserPromptSubmit, Some(A))));
        assert!(!board.reported(&unsigned(7, Event::Stop, Some(NESTED))));

        assert_eq!(board.state(7), State::Running);
    }

    /// A `SessionEnd` that says what it was for.
    fn ending(chat: u32, ending: Ending) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: None,
            chat,
            event: Event::SessionEnd,
            conversation: Conversation::Named(A.to_owned()),
            pid: Some(CLAUDE),
            detail: Detail {
                ending,
                ..Detail::default()
            },
        }
    }

    #[test]
    fn clearing_a_conversation_does_not_end_the_chat() {
        // **Measured on claude 2.1.276, not assumed.** Typing `/clear` fires
        // `SessionEnd(reason=clear)` on the old conversation and then
        // `SessionStart(source=clear)` on the new one, from the same process — in that order.
        //
        // A `SessionEnd` that ended the chat would therefore end every cleared chat, and the
        // `/clear` following built one commit earlier could never run: the chat would read
        // `done` until its process exited. That is the same defect a review found in the
        // identity rule, reached through a different door, and the review predicted this one
        // from the `reason` field's existence.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));

        // The measured sequence, in the measured order.
        board.reported(&ending(7, Ending::Cleared));
        assert_ne!(board.state(7), State::Done, "the chat was ended by a clear");

        let started = crate::hookwire::Report {
            detail: Detail {
                started: Started::Cleared,
                ..Detail::default()
            },
            ..report(7, Event::SessionStart, Some(B))
        };
        board.reported(&started);

        // And it is still heard afterwards, which is the whole point.
        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(B))));
        assert_eq!(board.state(7), State::Running);
        assert!(board.reported(&report(7, Event::Stop, Some(B))));
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_session_that_really_ends_still_says_so() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.reported(&ending(7, Ending::ForGood)));

        assert_eq!(board.state(7), State::Done);
        assert!(board.needs_you().is_empty());
    }

    /// #10269: a chat that ran on past the host that started it leaves no code to read.
    #[test]
    fn a_program_whose_code_is_lost_is_done_only_after_its_session_said_it_was_over() {
        use crate::session::{Exit, NOT_KNOWN, NOT_KNOWN_AFTER_ITS_SESSION};
        let lost = Exit::Signal(NOT_KNOWN.to_owned());
        let ended = |heard: &[crate::hookwire::Report], exit: &Exit| {
            let mut board = Board::new();
            claude_chat(&mut board, 7, Some(A));
            for one in heard {
                board.reported(one);
            }
            board.program_ended(7, exit);
            board.state(7)
        };
        let prompt = || report(7, Event::UserPromptSubmit, Some(A));
        let over = || ending(7, Ending::ForGood);

        assert_eq!(ended(&[prompt(), over()], &lost), State::Done);
        assert_eq!(ended(&[prompt()], &lost), State::Failed);
        assert_eq!(
            ended(&[over(), prompt()], &lost),
            State::Failed,
            "it went on"
        );
        assert_eq!(
            ended(&[prompt(), ending(7, Ending::Cleared)], &lost),
            State::Failed,
            "a /clear ends no session"
        );
        // #10514: this board heard none of it, and the host that did says so with the end.
        let over_by_its_host = Exit::Signal(NOT_KNOWN_AFTER_ITS_SESSION.to_owned());
        assert_eq!(ended(&[], &over_by_its_host), State::Done);
        // What is known decides alone.
        assert_eq!(ended(&[over()], &Exit::Code(3)), State::Failed);
        assert_eq!(
            ended(&[over()], &Exit::Signal("Killed".into())),
            State::Failed
        );
        assert_eq!(ended(&[prompt()], &Exit::Code(0)), State::Done);
    }

    #[test]
    fn a_session_end_does_not_freeze_a_chat_that_goes_on_working() {
        // `SessionEnd` used to latch the chat shut. Besides making `/clear` unreachable, that
        // let anything in the chat's own process tree freeze a WORKING chat at `done` with one
        // forged report. Only an exit — which comes from the operating system and cannot be
        // forged — closes a chat now.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&ending(7, Ending::ForGood));
        assert_eq!(board.state(7), State::Done);

        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(A))));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_hook_that_lands_after_the_program_is_gone_still_changes_nothing() {
        // What the latch was actually for, and it is the exit that does it — the one signal
        // in all of this that no report can imitate.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.exited(7, Some(1));

        assert!(!board.reported(&report(7, Event::Stop, Some(A))));
        assert!(!board.reported(&ending(7, Ending::Cleared)));

        assert_eq!(board.state(7), State::Failed);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn what_a_session_end_was_for_is_read_from_the_word_the_harness_used() {
        assert_eq!(Ending::of(Some("clear")), Ending::Cleared);
        // Every other value is the session really ending. `other` is what a `-p` run gives.
        assert_eq!(Ending::of(Some("other")), Ending::ForGood);
        assert_eq!(Ending::of(Some("exit")), Ending::ForGood);
        assert_eq!(Ending::of(Some("logout")), Ending::ForGood);
        assert_eq!(Ending::of(None), Ending::ForGood);
    }

    #[test]
    fn a_chat_that_was_cleared_keeps_reporting() {
        // **A defect an independent review found, kept as a test.** ADR 0024, C6: `/clear`
        // reports a NEW conversation id from the SAME pid. An earlier version of this file
        // carried no pid, so it could not tell that from a nested harness (C5) and refused
        // both — a chat the operator cleared then showed `running` for the rest of its life,
        // never entering the queue and never notifying again.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));

        // `/clear`: a new conversation, the same harness process. It moves the chat's link
        // and nothing a reader sees, so it is the turn AFTER it that proves the chat is
        // still being heard.
        board.reported(&report(7, Event::SessionStart, Some(B)));

        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(B))));
        assert_eq!(board.state(7), State::Running);
        assert!(board.reported(&report(7, Event::Stop, Some(B))));
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_nested_harness_is_told_from_a_clear_by_the_pid_and_only_by_the_pid() {
        // Both report a conversation the chat has not seen. The pid is the whole difference:
        // the same one is the operator clearing, a different one is a `claude` started
        // inside the chat's own shell (ADR 0024, C5 against C6).
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(
            !board.reported(&from_pid(7, Event::Stop, Some(NESTED), CLAUDE + 1)),
            "a report from another process moved the chat"
        );
        assert_eq!(board.state(7), State::Running);

        assert!(board.reported(&report(7, Event::Stop, Some(B))));
        assert_eq!(board.state(7), State::Waiting);
    }

    #[test]
    fn the_conversation_a_chat_holds_follows_a_clear_and_never_a_nested_harness() {
        // What the app's usage gauge is keyed on: Claude Code files a turn under its CURRENT
        // session id, so the gauge has to follow `/clear` (C6) — and must not follow a
        // `claude` running inside the chat (C5), whose turns are not this chat's.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        assert_eq!(board.conversation(7), Some(A), "the id charter chose");

        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&from_pid(7, Event::Stop, Some(NESTED), CLAUDE + 1));
        assert_eq!(
            board.conversation(7),
            Some(A),
            "a nested harness was followed"
        );

        board.reported(&report(7, Event::Stop, Some(B)));
        assert_eq!(
            board.conversation(7),
            Some(B),
            "the chat's own /clear was not followed"
        );

        assert_eq!(
            board.conversation(8),
            None,
            "a chat the board does not have"
        );
    }

    #[test]
    fn a_report_of_a_conversation_charter_did_not_choose_is_refused_before_adoption() {
        // `charter/hooks.py:_record_harness_report`: before adoption, a report must be of
        // the id this start chose. Otherwise the first thing to speak — which may be a
        // nested harness racing the real one — takes the chat's identity for good.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));

        assert!(!board.reported(&from_pid(7, Event::Stop, Some(NESTED), 999)));
        assert_eq!(board.state(7), State::Unknown);

        assert!(board.reported(&report(7, Event::Stop, Some(A))));
    }

    #[test]
    fn a_report_naming_no_conversation_is_refused_once_the_chat_has_adopted_one() {
        // A payload that disagreed with its environment names no conversation
        // (`hookwire::conversation`), and that is exactly what a nested harness produces.
        // Before adoption there is nothing to check it against; afterwards there is.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(!board.reported(&from_pid(7, Event::Stop, None, CLAUDE + 1)));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_payload_charter_could_not_read_still_counts_once_the_process_is_known() {
        // **A regression an earlier fix introduced, kept as a test.** Requiring the payload
        // and the environment to agree was right; dropping the report when the payload could
        // not be read at all was not. The commonest cause is charter's own read deadline, and
        // the cost landed on the honest harness: its `Stop` was dropped and the chat showed
        // `running` for ever.
        //
        // Once the process is adopted the pid says whose report this is, whatever charter
        // managed to read of the payload.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.reported(&report(7, Event::Stop, None)));

        assert_eq!(board.state(7), State::Waiting);
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_payload_charter_could_not_read_adopts_nothing() {
        // Before adoption there is no process to check it against, so it cannot be the one
        // report an adoption gets (`charter/hooks.py`: "a malformed report must not use up
        // the one report a start adopts").
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));

        assert!(!board.reported(&report(7, Event::UserPromptSubmit, None)));

        assert_eq!(board.state(7), State::Unknown);
    }

    /// A report whose payload contradicted its environment — a nested harness that charter
    /// could read both halves of.
    fn contradicting(chat: u32, event: Event, pid: u32) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: None,
            chat,
            event,
            conversation: Conversation::Contradicted,
            pid: Some(pid),
            detail: Detail::default(),
        }
    }

    /// A report in a dialect charter does not read — opencode's `sessionID`, say.
    fn foreign(chat: u32, event: Event, pid: Option<u32>) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: None,
            chat,
            event,
            conversation: Conversation::Foreign,
            pid,
            detail: Detail::default(),
        }
    }

    #[test]
    fn a_report_that_contradicts_its_own_environment_moves_nothing() {
        // A surviving mutant: deleting this refusal passed every test, because `Contradicted`
        // was only ever asserted where it is CONSTRUCTED. The whole C5 chain rested on it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        // Even from the adopted process: a payload that disagrees with its own environment is
        // not something to act on whoever is holding the file descriptor.
        assert!(!board.reported(&contradicting(7, Event::Stop, CLAUDE)));
        assert!(!board.reported(&contradicting(7, Event::Stop, CLAUDE + 1)));

        assert_eq!(board.state(7), State::Running);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_harness_speaking_a_dialect_charter_cannot_read_cannot_move_an_adopted_chat() {
        // **A defect a review reproduced.** A nested `opencode` inherits `CLAUDE_PID` from the
        // chat it runs in and names its conversation under `sessionID`, which charter does not
        // read — so the pid matched, the conversation was "unknown", and its `Stop` marked the
        // outer Claude chat as waiting in the middle of that chat's turn.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(!board.reported(&foreign(7, Event::Stop, Some(CLAUDE))));

        assert_eq!(board.state(7), State::Running);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_program_charter_has_not_measured_gets_the_narrowest_rule_and_not_a_refusal() {
        // `Harness::of_command` cannot tell a plain shell from a harness charter has not
        // measured yet, so refusing one refuses the other — and a harness that genuinely
        // reports its state would read `unknown` for ever. The scenario tests' own fake
        // harness is exactly this case, and went dark when it was tried the other way.
        let mut board = Board::new();
        board.opened(7, None, None);

        assert!(board.reported(&unsigned(7, Event::UserPromptSubmit, Some(A))));
        assert_eq!(board.state(7), State::Running);

        // The narrowest rule: a report naming a process is not from a harness that names
        // none, and a later different conversation is not this chat's.
        assert!(!board.reported(&report(7, Event::Stop, Some(A))));
        assert!(!board.reported(&unsigned(7, Event::Stop, Some(B))));
        assert!(board.reported(&unsigned(7, Event::Stop, Some(A))));
        assert_eq!(board.state(7), State::Waiting);
    }

    #[test]
    fn a_claude_running_inside_a_codex_chat_cannot_take_it() {
        // **A defect a review found.** A Codex chat has no conversation charter chose, so a
        // `claude` started in its shell had nothing to contradict it — it adopted the chat
        // AND its pid, and the real Codex was refused for the rest of the chat's life.
        //
        // Which rule applies is the CHAT's harness, never the report's shape. Python refuses
        // this one layer earlier, by the chat's recorded `CHARTER_HARNESS`, and its docstring
        // names this exact case.
        let mut board = Board::new();
        board.opened(7, Some(Harness::Codex), None);

        assert!(!board.reported(&from_pid(7, Event::SessionStart, Some(NESTED), 5150)));

        // And the real Codex, which names no process, is still heard.
        assert!(board.reported(&unsigned(7, Event::UserPromptSubmit, Some(A))));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_malformed_conversation_id_cannot_use_up_a_chat_s_one_adoption() {
        // `charter/hooks.py:_record_harness_report` validates the id FIRST and says why.
        // Anything in the chat's shell can write `{"session_id":""}`.
        let mut board = Board::new();
        board.opened(7, Some(Harness::Codex), None);

        for bad in ["", "-r", "a b", "a/../b", "x".repeat(129).as_str()] {
            assert!(
                !board.reported(&unsigned(7, Event::SessionStart, Some(bad))),
                "{bad:?} was adopted as a conversation"
            );
        }

        assert!(board.reported(&unsigned(7, Event::UserPromptSubmit, Some(A))));
    }

    #[test]
    fn a_report_for_a_chat_the_app_does_not_have_moves_nothing() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.closed(7);

        assert!(!board.reported(&report(7, Event::Stop, Some(A))));
        assert_eq!(board.state(7), State::Unknown);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn the_queue_holds_every_chat_that_asked_for_you_in_the_order_they_opened() {
        let mut board = Board::new();
        for chat in [3, 1, 2] {
            claude_chat(&mut board, chat, Some(A));
            board.reported(&report(chat, Event::UserPromptSubmit, Some(A)));
        }
        board.reported(&report(3, Event::Stop, Some(A)));
        board.reported(&report(1, Event::Notification, Some(A)));

        assert_eq!(board.needs_you(), vec![1, 3]);
    }

    #[test]
    fn a_relaunch_that_puts_twenty_chats_back_puts_none_of_them_in_the_queue() {
        // Every chat M1.7 brings back fires `SessionStart`, and each is `waiting` in the
        // plainest sense: it wants a first prompt. None has ASKED for anybody, and a launch
        // that filled the queue would empty the queue of its meaning. This is the one place
        // the state and the queue must disagree.
        let mut board = Board::new();
        for chat in 0..20 {
            claude_chat(&mut board, chat, Some(A));
            board.reported(&report(chat, Event::SessionStart, Some(A)));
            assert_eq!(board.state(chat), State::Waiting);
        }

        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_chat_the_operator_answers_leaves_the_queue() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);

        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_chat_whose_program_died_leaves_the_queue() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);

        assert!(board.exited(7, Some(1)));

        assert_eq!(board.state(7), State::Failed);
        assert!(board.needs_you().is_empty());
    }

    /// #3583: a grade's chat is drawn nowhere, so its ask never puts it in the queue, and the
    /// board kept in the session host holds it so too.
    #[test]
    fn a_grades_chat_that_asks_is_never_in_the_queue_3583() {
        let mut board = Board::new();
        let moves = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        board.told_to({
            let moves = std::sync::Arc::clone(&moves);
            std::sync::Arc::new(move |number, moved: &Move| {
                moves.lock().unwrap().push((number, moved.clone()));
            })
        });
        claude_chat(&mut board, 7, Some(A));
        board.opened_as(8, Some(Harness::ClaudeCode), Some(B.to_owned()), true);
        for (chat, conversation) in [(7, A), (8, B)] {
            board.reported(&report(chat, Event::UserPromptSubmit, Some(conversation)));
            board.reported(&report(chat, Event::Notification, Some(conversation)));
        }
        assert_eq!(board.needs_you(), vec![7], "the grade's chat is left out");
        assert!(!board.standing(8).queued);
        assert!(board.standing(7).queued);

        let mut host = Board::new();
        for (number, moved) in moves.lock().unwrap().drain(..) {
            host.make(number, moved);
        }
        assert_eq!(host.needs_you(), vec![7], "the host's board moves the same");
        let mut taken = Board::new();
        taken.keep(serde_json::from_value(serde_json::to_value(host.kept()).unwrap()).unwrap());
        assert_eq!(taken.needs_you(), vec![7], "and a board taken whole too");
    }

    // ----- ignoring a chat that asked (charter-app#248) -----

    #[test]
    fn an_ignored_chat_leaves_the_queue_and_is_still_waiting() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);

        assert!(board.ignored(7), "ignoring a chat that asked is a change");

        assert!(board.needs_you().is_empty());
        assert_eq!(board.state(7), State::Waiting);
    }

    #[test]
    fn an_ignored_chat_that_stops_again_asks_again() {
        // "Until the chat asks again": the next turn's end is a new request, and it counts.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));
        board.ignored(7);

        assert!(
            board.reported(&report(7, Event::Stop, Some(A))),
            "a new stop on a chat still waiting was answered as no change"
        );

        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn an_ignored_chat_that_asks_mid_turn_asks_again() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Notification, Some(A)));
        board.ignored(7);

        assert!(board.reported(&report(7, Event::Notification, Some(A))));

        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn ignoring_a_chat_that_asked_for_nothing_changes_nothing() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(!board.ignored(7));
        assert!(!board.ignored(9), "a chat the board does not have");
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn ignoring_one_chat_leaves_the_others_asking() {
        let mut board = Board::new();
        claude_chat(&mut board, 1, Some(A));
        claude_chat(&mut board, 2, Some(A));
        board.reported(&report(1, Event::Stop, Some(A)));
        board.reported(&report(2, Event::Stop, Some(A)));

        board.ignored(1);

        assert_eq!(board.needs_you(), vec![2]);
    }

    #[test]
    fn ignoring_a_chat_is_not_the_chat_doing_something() {
        // The strip's overflow menu is in last-activity order (ADR 0039), and the operator
        // dismissing a request is not activity of the chat's.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));
        let before = board.moved_at(7);

        board.ignored(7);

        assert_eq!(board.moved_at(7), before);
    }

    // ----- asking, and how many turns a chat has had (Smart close, ADR 0064) -----

    #[test]
    fn a_notification_in_the_middle_of_a_turn_is_the_chat_asking_until_the_turn_ends() {
        // A permission or a question: the turn cannot go on without an answer, and a prompt
        // sent now would land in the question rather than after it.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        assert!(!chat.asking());

        chat.reported(Event::Notification);
        assert!(chat.asking());

        chat.reported(Event::Stop);
        assert!(
            !chat.asking(),
            "the turn ended, so nothing is asked any more"
        );
    }

    #[test]
    fn a_notification_after_the_turn_ended_is_a_nudge_and_not_a_question() {
        // Claude Code nudges a chat left idle after its turn with a `Notification` of its own.
        // The turn is over and nothing is being asked: the chat is only waiting.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Stop);

        chat.reported(Event::Notification);

        assert!(!chat.asking());
        assert!(chat.needs_you());
    }

    #[test]
    fn a_question_is_answered_by_the_next_prompt_a_new_session_or_the_program_ending() {
        for ends in [
            |chat: &mut Chat| {
                chat.reported(Event::UserPromptSubmit);
            },
            |chat: &mut Chat| {
                chat.reported(Event::SessionStart);
            },
            |chat: &mut Chat| {
                chat.exited(Some(0));
            },
        ] {
            let mut chat = Chat::new();
            chat.reported(Event::UserPromptSubmit);
            chat.reported(Event::Notification);

            ends(&mut chat);

            assert!(!chat.asking());
        }
    }

    #[test]
    fn a_chat_counts_the_prompts_that_started_its_turns() {
        let mut chat = Chat::new();
        assert_eq!(chat.turns(), 0);

        chat.reported(Event::SessionStart);
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Stop);
        chat.reported(Event::UserPromptSubmit);

        assert_eq!(chat.turns(), 2);
    }

    #[test]
    fn a_question_that_ends_with_its_turn_is_a_move_and_raises_nothing() {
        // #1601: the window draws a chat stopped on its prompt, so the end of that wait is a
        // move it is told of, even where the chat stays waiting and in the queue. It is no
        // second item: nothing is raised for the person.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));
        let was = board.standing(7);

        assert!(board.reported(&report(7, Event::Stop, Some(A))));
        assert!(!board.asking(7));
        assert!(!raised(was, board.standing(7)));
    }

    #[test]
    fn a_chat_waits_on_its_prompt_from_the_question_to_its_answer_or_its_turn_s_end() {
        // #1601: what the window keeps a Notice for. Asked mid-turn and not answered yet.
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        assert!(!chat.waits_on_its_prompt(), "working");

        chat.reported(Event::Notification);
        assert!(chat.waits_on_its_prompt());

        // Answered: the turn goes on, and nothing waits on the person, though the turn is
        // still one that asked.
        assert!(chat.answered());
        assert!(chat.asking());
        assert!(!chat.waits_on_its_prompt());

        // Asked again, then the turn ends: not waiting on its prompt, only idle.
        chat.reported(Event::Notification);
        assert!(chat.waits_on_its_prompt());
        chat.reported(Event::Stop);
        assert!(!chat.waits_on_its_prompt());

        // The nudge of a chat left idle is no prompt of its own.
        chat.reported(Event::Notification);
        assert!(!chat.waits_on_its_prompt());

        // And the program's end ends it.
        let mut ended = Chat::new();
        ended.reported(Event::UserPromptSubmit);
        ended.reported(Event::Notification);
        ended.exited(Some(1));
        assert!(!ended.waits_on_its_prompt());
    }

    #[test]
    fn only_a_tool_that_began_past_its_prompt_and_came_back_says_it_was_answered_in_its_pane() {
        // #1601: the person answers the prompt in the chat's own pane, which no hook says.
        use crate::doing::{Kind, Said as Tool};
        let began = Tool::Began {
            kind: Kind::Command,
            name: None,
        };
        let back = Tool::Ended {
            kind: Some(Kind::Command),
        };
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        // A tool begun before the chat asked, run beside the asked one: it comes back whatever
        // the person does, so its end is no answer.
        assert!(!chat.tool_said(&began));
        chat.reported(Event::Notification);
        assert!(!chat.tool_said(&back));
        assert!(chat.waits_on_its_prompt());

        // A helper's start is no sign of it: another helper may be the one asking.
        assert!(!chat.tool_said(&Tool::Began {
            kind: Kind::Helper,
            name: None,
        }));
        assert!(!chat.tool_said(&back));
        assert!(chat.waits_on_its_prompt());

        // A tool that began past the prompt, then one of its own that came back: answered.
        assert!(!chat.tool_said(&began));
        assert!(chat.tool_said(&back));
        assert_eq!(
            (chat.state(), chat.waits_on_its_prompt()),
            (State::Running, false)
        );
        // Once: a chat at work is past nothing.
        assert!(!chat.tool_said(&back));

        // A second prompt in the same turn wants a tool of its own begun past it again.
        chat.reported(Event::Notification);
        assert!(chat.waits_on_its_prompt());
        assert!(!chat.tool_said(&back));
        assert!(chat.waits_on_its_prompt());
    }

    #[test]
    fn a_chat_says_which_prompt_its_terminal_shows_while_it_waits_on_it() {
        // #1691: a harness's notice names the prompt it shows; one that only informs asks
        // nothing.
        use crate::harness::model::Prompt;
        let notice = |notified| Detail {
            notified,
            ..Detail::default()
        };
        let mut chat = Chat::new();
        chat.reported(Event::UserPromptSubmit);
        assert!(!chat.reported_from(Event::Notification, notice(Notified::Informs)));
        assert_eq!((chat.state(), chat.its_prompt()), (State::Running, None));

        chat.reported_from(Event::Notification, notice(Notified::Asks(Prompt::Form)));
        assert_eq!(chat.its_prompt(), Some(Prompt::Form));
        // A notice that informs while it waits leaves the prompt standing.
        chat.reported_from(Event::Notification, notice(Notified::Informs));
        assert_eq!(chat.its_prompt(), Some(Prompt::Form));
        // Its answer sent: the turn goes on.
        chat.reported_from(Event::Notification, notice(Notified::Answered));
        assert_eq!((chat.state(), chat.its_prompt()), (State::Running, None));
        chat.reported_from(Event::Notification, notice(Notified::Asks(Prompt::Link)));
        chat.reported(Event::Stop);
        assert_eq!(chat.its_prompt(), None);

        // A notice that names no kind is still a prompt, of no kind it named.
        chat.reported(Event::UserPromptSubmit);
        chat.reported(Event::Notification);
        assert_eq!(chat.its_prompt(), Some(Prompt::Unsaid));
        assert!(chat.answered());
        assert_eq!(chat.its_prompt(), None, "answered");

        // A form's answer says nothing of a permission prompt the chat waits on: it stands.
        chat.reported(Event::UserPromptSubmit);
        chat.reported_from(
            Event::Notification,
            notice(Notified::Asks(Prompt::Permission)),
        );
        chat.reported_from(Event::Notification, notice(Notified::Answered));
        assert_eq!(chat.its_prompt(), Some(Prompt::Permission));
    }

    #[test]
    fn the_board_says_which_prompt_a_chat_waits_on() {
        use crate::harness::model::Prompt;
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        assert_eq!(board.its_prompt(7), None);
        let mut asked = report(7, Event::Notification, Some(A));
        asked.detail.notified = Notified::Asks(Prompt::Permission);
        board.reported(&asked);
        assert_eq!(board.its_prompt(7), Some(Prompt::Permission));
        assert_eq!(board.its_prompt(9), None, "a chat the board does not have");
    }

    #[test]
    fn a_second_prompt_within_one_wait_is_its_own_wait_and_stamps_the_chat() {
        // #2098: the person answers prompt X in the chat's own pane, and tool Y prompts before
        // any tool that began after X came back. Y is a wait of its own: the window keys a
        // dismissed line by the stamp, and counts each wait by it.
        use crate::harness::model::Prompt;
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let ask = |board: &mut Board, prompt: Prompt| {
            let mut asked = report(7, Event::Notification, Some(A));
            asked.detail.notified = Notified::Asks(prompt);
            board.reported(&asked)
        };
        assert!(ask(&mut board, Prompt::Permission));
        let first = board.moved_at(7);
        assert!(board.waits_on_its_prompt(7));

        assert!(
            ask(&mut board, Prompt::Question),
            "a different prompt is a move"
        );
        let second = board.moved_at(7);
        assert!(second > first, "{second} > {first}");
        assert_eq!(board.its_prompt(7), Some(Prompt::Question));

        // The same prompt said again is the same wait.
        assert!(!ask(&mut board, Prompt::Question));
        assert_eq!(board.moved_at(7), second);
    }

    #[test]
    fn the_board_says_which_chat_waits_on_its_prompt() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        assert!(!board.waits_on_its_prompt(7));
        board.reported(&report(7, Event::Notification, Some(A)));
        assert!(board.waits_on_its_prompt(7));
        assert!(board.answered(7));
        assert!(!board.waits_on_its_prompt(7));
        assert!(
            !board.waits_on_its_prompt(9),
            "a chat the board does not have"
        );
    }

    #[test]
    fn the_board_says_whether_a_chat_is_asking_and_how_many_turns_it_has_had() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));

        assert!(board.asking(7));
        assert_eq!(board.turns(7), 1);
        assert!(!board.asking(9), "a chat the board does not have");
        assert_eq!(board.turns(9), 0);
    }

    #[test]
    fn a_nested_harness_s_prompt_is_not_a_turn_of_the_chat_it_runs_in() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::SessionStart, Some(A)));

        board.reported(&from_pid(7, Event::UserPromptSubmit, Some(NESTED), 9999));

        assert_eq!(board.turns(7), 0);
    }

    // ----- when a chat last moved (ADR 0039) -----

    #[test]
    fn the_chat_that_moved_last_has_the_highest_count() {
        // The whole of what the overflow menu asks: an order over the chats, newest first.
        let mut board = Board::new();
        claude_chat(&mut board, 1, Some(A));
        claude_chat(&mut board, 2, Some(A));

        board.reported(&report(1, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(2, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(1, Event::Stop, Some(A)));

        assert!(
            board.moved_at(1) > board.moved_at(2),
            "chat 1 moved last and reads {} against {}",
            board.moved_at(1),
            board.moved_at(2)
        );
    }

    #[test]
    fn opening_a_chat_is_the_first_thing_that_moves_it() {
        // Otherwise every chat put back at a launch reads 0 and the menu's order is the
        // strip's, which is the thing it exists not to be. The chats also have to differ
        // from each other: they were put back one after another.
        let mut board = Board::new();

        claude_chat(&mut board, 1, Some(A));
        claude_chat(&mut board, 2, Some(A));

        assert!(board.moved_at(1) > 0);
        assert!(board.moved_at(2) > board.moved_at(1));
    }

    #[test]
    fn a_report_that_changes_nothing_a_reader_sees_does_not_move_the_chat() {
        // The stamp rides `chat-moved`, which is pushed only when a reader would see a
        // difference. A stamp that advanced here would be one no window could ever learn,
        // and making every hook an event is the cost ADR 0039 names as the one not to pay.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let running = board.moved_at(7);

        assert!(!board.reported(&report(7, Event::UserPromptSubmit, Some(A))));

        assert_eq!(board.moved_at(7), running);
    }

    #[test]
    fn a_report_that_is_not_this_chats_harness_does_not_move_the_chat() {
        // ADR 0024's C5, asked of the stamp: a `claude` running inside chat 7's own shell
        // must not be able to float that chat to the top of the menu either.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let running = board.moved_at(7);

        assert!(!board.reported(&from_pid(7, Event::Stop, Some(NESTED), CLAUDE + 1)));

        assert_eq!(board.moved_at(7), running);
    }

    #[test]
    fn a_program_that_exits_moves_its_chat() {
        // An exit is the one move no hook reports, and a chat that just failed is exactly
        // what an operator is looking for in the menu.
        let mut board = Board::new();
        claude_chat(&mut board, 1, Some(A));
        claude_chat(&mut board, 2, Some(A));
        board.reported(&report(2, Event::UserPromptSubmit, Some(A)));

        assert!(board.exited(1, Some(1)));

        assert!(board.moved_at(1) > board.moved_at(2));
    }

    #[test]
    fn a_move_on_one_board_counts_past_every_earlier_move_on_another() {
        // Each project has its own board, and the project strip's show-more menu orders the
        // projects by their newest move (ADR 0054, charter#401). A count per board would put
        // a project that moved fifty times an hour ago above one that moved once just now.
        let mut busy = Board::new();
        let mut quiet = Board::new();
        claude_chat(&mut busy, 1, Some(A));
        claude_chat(&mut quiet, 1, Some(A));
        for _ in 0..50 {
            busy.reported(&report(1, Event::UserPromptSubmit, Some(A)));
            busy.reported(&report(1, Event::Stop, Some(A)));
        }

        quiet.reported(&report(1, Event::UserPromptSubmit, Some(A)));

        assert!(
            quiet.moved_at(1) > busy.moved_at(1),
            "the quiet project moved last and reads {} against {}",
            quiet.moved_at(1),
            busy.moved_at(1)
        );
    }

    #[test]
    fn a_chat_the_board_does_not_have_moved_at_nothing() {
        let board = Board::new();

        assert_eq!(board.moved_at(7), 0);
    }

    // ----- a refused commit (SQ-16) ----------------------------------------------------------

    #[test]
    fn a_refused_commit_puts_the_chat_in_the_queue_with_what_it_was_refused_for() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.commit_refused(7, "commit refused in app: a.py:2  an email address  ad**"));

        assert_eq!(board.state(7), State::Running, "the turn goes on");
        assert_eq!(board.needs_you(), vec![7]);
        assert_eq!(
            board.refusals(7),
            vec!["commit refused in app: a.py:2  an email address  ad**".to_owned()]
        );
    }

    #[test]
    fn the_next_prompt_or_an_ignore_takes_a_refused_commit_away() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.commit_refused(7, "one");
        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(A))));
        assert!(board.refusals(7).is_empty());
        assert!(board.needs_you().is_empty());

        board.commit_refused(7, "two");
        assert!(board.ignored(7));
        assert!(board.refusals(7).is_empty());
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_refused_commit_in_a_chat_whose_program_has_gone_changes_nothing() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.exited(7, Some(0));
        assert!(!board.commit_refused(7, "one"));
        assert!(!board.commit_refused(8, "one"));
        assert!(board.refusals(7).is_empty());
    }

    // ----- a report back (charter-app#259) --------------------------------------------------

    #[test]
    fn a_report_back_is_the_asking_chat_s_to_read_and_no_needs_you_item() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.reported_back(7, "drop commons"));

        assert_eq!(board.state(7), State::Running, "nothing is typed into it");
        assert!(
            board.needs_you().is_empty(),
            "a report goes to the chat that asked, not to the person"
        );
        assert_eq!(board.reports(7), vec!["drop commons".to_owned()]);
    }

    #[test]
    fn a_chat_already_in_the_queue_says_who_reported_back_to_it() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));

        board.reported_back(7, "drop commons");

        assert_eq!(board.needs_you(), vec![7], "for its own turn's end");
        assert_eq!(board.reports(7), vec!["drop commons".to_owned()]);
    }

    // ----- a chat it started was stopped (#1448) ----------------------------------------------

    #[test]
    fn a_stopped_child_is_said_on_the_chat_that_started_it_and_is_no_needs_you_item() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.stopped_below(7, "drop commons"));

        assert_eq!(board.stopped_of(7), vec!["drop commons".to_owned()]);
        assert!(board.reports(7).is_empty(), "it reported nothing");
        assert!(board.needs_you().is_empty());
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_stopped_child_is_forgotten_at_the_next_prompt_an_ignore_or_the_end() {
        for ends in [
            |board: &mut Board| {
                board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
            },
            |board: &mut Board| {
                board.ignored(7);
            },
            |board: &mut Board| {
                board.exited(7, Some(0));
            },
        ] {
            let mut board = Board::new();
            claude_chat(&mut board, 7, Some(A));
            board.stopped_below(7, "drop commons");

            ends(&mut board);

            assert!(board.stopped_of(7).is_empty());
        }
        let mut gone = Board::new();
        assert!(!gone.stopped_below(7, "drop commons"), "not on the board");
    }

    // ----- what the app found a chat needs the person for (#1448) -----------------------------

    fn undelivered() -> Need {
        Need::ReportUndelivered {
            asker: "steward 3".to_owned(),
        }
    }

    #[test]
    fn a_report_with_nowhere_to_go_is_a_needs_you_item_on_the_chat_that_wrote_it() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.needs(7, undelivered()));

        assert_eq!(board.needs_you(), vec![7]);
        assert_eq!(board.needs_of(7), vec![undelivered()]);
        assert_eq!(board.state(7), State::Running, "its state is its own");
        assert!(!board.needs(7, undelivered()), "said once");
        assert_eq!(board.needs_of(7).len(), 1);
    }

    #[test]
    fn a_chat_refused_an_update_of_the_root_is_a_needs_you_item_said_once_while_it_runs() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.needs(7, Need::RootUpdateRefused));

        assert_eq!(board.needs_you(), vec![7]);
        assert_eq!(board.state(7), State::Running, "the refusal ends no turn");
        assert!(
            !board.needs(7, Need::RootUpdateRefused),
            "refused twice, asked once"
        );
        assert_eq!(board.needs_of(7), vec![Need::RootUpdateRefused]);
    }

    #[test]
    fn what_a_chat_needs_the_person_for_goes_at_its_next_prompt_an_ignore_or_its_end() {
        for ends in [
            |board: &mut Board| {
                board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
            },
            |board: &mut Board| {
                board.ignored(7);
            },
            |board: &mut Board| {
                board.exited(7, Some(0));
            },
        ] {
            let mut board = Board::new();
            claude_chat(&mut board, 7, Some(A));
            board.needs(7, undelivered());

            ends(&mut board);

            assert!(board.needs_of(7).is_empty());
            assert!(board.needs_you().is_empty());
        }
    }

    #[test]
    fn nothing_is_needed_of_the_person_for_a_chat_that_is_gone() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.exited(7, Some(0));

        assert!(!board.needs(7, undelivered()));
        assert!(!board.needs(8, undelivered()), "not on the board");
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_chat_that_reported_to_its_asker_ends_its_turn_without_needing_the_person() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_to_its_asker(7);

        board.reported(&report(7, Event::Stop, Some(A)));

        assert_eq!(board.state(7), State::Waiting);
        assert!(
            board.needs_you().is_empty(),
            "it waits on the chat that asked, not on the person"
        );
        // Claude Code's nudge of a chat left idle is not it asking either.
        board.reported(&report(7, Event::Notification, Some(A)));
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_chat_that_reported_still_needs_the_person_for_a_question_and_for_its_next_turn() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_to_its_asker(7);

        // A permission prompt in the same turn, after the report.
        board.reported(&report(7, Event::Notification, Some(A)));
        assert_eq!(board.needs_you(), vec![7], "a question for the person");

        // The person prompts it again: new work, whose end is theirs to read.
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_report_with_nowhere_to_go_outlasts_the_turn_that_wrote_it() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.needs(7, undelivered());

        board.reported(&report(7, Event::Stop, Some(A)));

        assert_eq!(board.needs_you(), vec![7]);
        assert_eq!(board.needs_of(7), vec![undelivered()]);
    }

    #[test]
    fn the_next_prompt_reads_the_reports_and_takes_the_item_away() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));
        board.reported_back(7, "drop commons");
        board.reported_back(7, "retry hooks");

        assert!(board.reported(&report(7, Event::UserPromptSubmit, Some(A))));

        assert!(board.reports(7).is_empty());
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn ignoring_a_reported_back_item_takes_it_out_of_the_queue() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));
        board.reported_back(7, "drop commons");

        assert!(board.ignored(7));

        assert!(board.needs_you().is_empty());
        assert!(board.reports(7).is_empty());
        assert_eq!(
            board.state(7),
            State::Waiting,
            "the chat itself is untouched"
        );
    }

    #[test]
    fn a_report_back_to_a_chat_the_board_does_not_have_changes_nothing() {
        let mut board = Board::new();

        assert!(!board.reported_back(7, "drop commons"));
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_report_back_to_a_chat_whose_program_has_gone_changes_nothing() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.exited(7, Some(0));

        assert!(!board.reported_back(7, "drop commons"));
        assert!(board.reports(7).is_empty());
    }

    #[test]
    fn a_report_back_is_a_move() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        claude_chat(&mut board, 8, Some(A));
        let before = board.moved_at(7);

        board.reported_back(7, "drop commons");

        assert!(board.moved_at(7) > before);
        assert!(board.moved_at(7) > board.moved_at(8));
    }

    // ----- child agents (FD-18, W8) ---------------------------------------------------------

    /// A report from sub-agent `agent` of a Claude Code chat: its own process and conversation,
    /// as Claude Code sends a sub-agent's hooks.
    fn from_agent(chat: u32, event: Event, agent: &str) -> crate::hookwire::Report {
        crate::hookwire::Report {
            agent: Some(agent.to_owned()),
            ..report(chat, event, Some(A))
        }
    }

    fn children_of(board: &Board, chat: u32) -> Vec<(String, State)> {
        board
            .children(chat)
            .into_iter()
            .map(|child| (child.agent, child.state))
            .collect()
    }

    #[test]
    fn a_claude_code_sub_agent_shows_under_its_chat_and_completes_at_its_subagent_stop() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(board.reported(&from_agent(7, Event::Notification, "a1")));
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Running)]);
        assert_eq!(board.state(7), State::Waiting, "its ask was the chat's");

        assert!(board.reported(&from_agent(7, Event::SubagentStop, "a1")));
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Done)]);
        // A helper that ended asks nothing any more (#1644): the turn goes on.
        assert_eq!(board.state(7), State::Running);
    }

    /// A tool of the chat's own that began, then came back: what says the person answered the
    /// chat's own prompt in its pane (`Chat::tool_said`, #1601).
    fn a_tool_of_its_own_ran(board: &mut Board, chat: u32) -> bool {
        use crate::doing::{Kind, Said as Tool};
        let ours = ours();
        let began = board.tool_said_by(
            chat,
            &ours,
            &Tool::Began {
                kind: Kind::Command,
                name: None,
            },
        );
        let back = board.tool_said_by(
            chat,
            &ours,
            &Tool::Ended {
                kind: Some(Kind::Command),
            },
        );
        began || back
    }

    /// The run [`claude_chat`] adopts under `A` by [`CLAUDE`], as its tool lines name it.
    fn ours() -> crate::hookwire::Speaker {
        spoken(Some(CLAUDE), Conversation::Named(A.to_owned()))
    }

    /// The harness run a tool line says it came from: a pid and a conversation.
    fn spoken(pid: Option<u32>, conversation: Conversation) -> crate::hookwire::Speaker {
        crate::hookwire::Speaker { pid, conversation }
    }

    /// A tool of its own began and came back, said by `speaker`.
    fn ran_as(board: &mut Board, chat: u32, speaker: &crate::hookwire::Speaker) -> bool {
        use crate::doing::{Kind, Said as Tool};
        let began = Tool::Began {
            kind: Kind::Command,
            name: None,
        };
        let back = Tool::Ended {
            kind: Some(Kind::Command),
        };
        let a = board.tool_said_by(chat, speaker, &began);
        let b = board.tool_said_by(chat, speaker, &back);
        a || b
    }

    /// A Claude Code chat, adopted under `A` by [`CLAUDE`], stopped on its own prompt.
    fn stopped_on_its_prompt(board: &mut Board, chat: u32) {
        claude_chat(board, chat, Some(A));
        board.reported(&report(chat, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(chat, Event::Notification, Some(A)));
        assert!(board.waits_on_its_prompt(chat));
    }

    #[test]
    fn only_the_adopted_run_s_tools_say_its_prompt_was_answered_in_the_pane() {
        // #1601 hardening: a tool line is taken on the chat's token and process tree, which a
        // harness nested in the chat, or a job it started, also holds. Only the run the chat
        // adopted, by its pid and its conversation, says the chat got past its prompt.
        let named = |id: &str| Conversation::Named(id.to_owned());
        for (why, speaker) in [
            ("a nested harness", spoken(Some(CLAUDE + 1), named(NESTED))),
            ("another pid, same id", spoken(Some(CLAUDE + 1), named(A))),
            ("no pid", spoken(None, named(A))),
            ("another conversation", spoken(Some(CLAUDE), named(B))),
            (
                "contradicted",
                spoken(Some(CLAUDE), Conversation::Contradicted),
            ),
            ("foreign", spoken(Some(CLAUDE), Conversation::Foreign)),
        ] {
            let mut board = Board::new();
            stopped_on_its_prompt(&mut board, 7);
            assert!(!ran_as(&mut board, 7, &speaker), "{why}");
            assert!(board.waits_on_its_prompt(7), "{why}");
        }

        for (why, speaker) in [
            ("its own run", spoken(Some(CLAUDE), named(A))),
            (
                "its pid, payload unread",
                spoken(Some(CLAUDE), Conversation::Unknown),
            ),
        ] {
            let mut board = Board::new();
            stopped_on_its_prompt(&mut board, 7);
            assert!(ran_as(&mut board, 7, &speaker), "{why}");
            assert!(!board.waits_on_its_prompt(7), "{why}");
        }
    }

    #[test]
    fn a_harness_naming_no_pid_is_checked_by_its_conversation_alone() {
        let named = |id: &str| Conversation::Named(id.to_owned());
        let codex = |board: &mut Board| {
            board.opened(7, Some(Harness::Codex), None);
            board.reported(&unsigned(7, Event::UserPromptSubmit, Some(A)));
            board.reported(&unsigned(7, Event::Notification, Some(A)));
            assert!(board.waits_on_its_prompt(7));
        };
        for (why, speaker, answers) in [
            ("its conversation", spoken(None, named(A)), true),
            ("another conversation", spoken(None, named(B)), false),
            ("unread", spoken(None, Conversation::Unknown), false),
            (
                "a process naming a pid",
                spoken(Some(CLAUDE), named(A)),
                false,
            ),
        ] {
            let mut board = Board::new();
            codex(&mut board);
            assert_eq!(ran_as(&mut board, 7, &speaker), answers, "{why}");
        }
    }

    #[test]
    fn the_chat_s_own_tools_do_not_clear_a_helper_s_open_prompt() {
        // #1644 line 4: the main agent works on beside a background helper that asks. Its own
        // tools coming back say nothing of the helper's prompt, which stays until that helper
        // moves past it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&from_agent(7, Event::Notification, "a1"));
        assert!(board.waits_on_its_prompt(7));

        assert!(!a_tool_of_its_own_ran(&mut board, 7));
        assert!(!a_tool_of_its_own_ran(&mut board, 7));

        assert!(board.waits_on_its_prompt(7), "the helper still asks");
        assert_eq!(board.state(7), State::Waiting);
    }

    #[test]
    fn a_helper_s_prompt_goes_when_that_helper_ends_and_not_when_another_does() {
        // #1644 line 4: a helper that ended asks nothing any more. Another helper ending says
        // nothing of it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a2");
        board.reported(&from_agent(7, Event::Notification, "a1"));

        board.reported(&from_agent(7, Event::SubagentStop, "a2"));
        assert!(board.waits_on_its_prompt(7), "a2 was not the one asking");

        assert!(board.reported(&from_agent(7, Event::SubagentStop, "a1")));
        assert!(!board.waits_on_its_prompt(7));
        assert_eq!(board.state(7), State::Running);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn the_chat_s_own_prompt_answered_in_its_pane_leaves_a_helper_s_still_open() {
        // #1644 line 4: both asked. The chat's own tools say its own prompt was answered; the
        // helper's stands until the helper moves past it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&from_agent(7, Event::Notification, "a1"));
        board.reported(&report(7, Event::Notification, Some(A)));

        a_tool_of_its_own_ran(&mut board, 7);
        assert!(board.waits_on_its_prompt(7), "a1 still asks");

        board.reported(&from_agent(7, Event::SubagentStop, "a1"));
        assert!(!board.waits_on_its_prompt(7));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_helper_s_own_tools_past_its_prompt_say_it_was_answered_and_another_helper_s_do_not() {
        // #1644: a helper's prompt goes when that helper moves past it, as the chat's own goes
        // when the chat's tools do: one of its tools began past the prompt, then came back.
        use crate::doing::{Kind, Said as Tool};
        let began = Tool::Began {
            kind: Kind::Command,
            name: None,
        };
        let back = Tool::Ended {
            kind: Some(Kind::Command),
        };
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a2");
        // A tool the helper began before it asked comes back whatever the person does.
        board.child_tool_said_by(7, "a1", &ours(), &began);
        board.reported(&from_agent(7, Event::Notification, "a1"));
        assert!(!board.child_tool_said_by(7, "a1", &ours(), &back));
        assert!(board.waits_on_its_prompt(7));

        // Another helper's tools say nothing of a1's prompt.
        assert!(!board.child_tool_said_by(7, "a2", &ours(), &began));
        assert!(!board.child_tool_said_by(7, "a2", &ours(), &back));
        assert!(board.waits_on_its_prompt(7));

        // Nor do a1's own words from a run the chat did not adopt (#1601).
        let nested = spoken(Some(CLAUDE + 1), Conversation::Named(NESTED.to_owned()));
        assert!(!board.child_tool_said_by(7, "a1", &nested, &began));
        assert!(!board.child_tool_said_by(7, "a1", &nested, &back));
        assert!(board.waits_on_its_prompt(7));

        assert!(!board.child_tool_said_by(7, "a1", &ours(), &began));
        assert!(board.child_tool_said_by(7, "a1", &ours(), &back));
        assert!(!board.waits_on_its_prompt(7));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_helper_moving_past_its_prompt_leaves_the_chat_s_own_standing() {
        use crate::doing::{Kind, Said as Tool};
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));
        board.reported(&from_agent(7, Event::Notification, "a1"));

        board.child_tool_said_by(
            7,
            "a1",
            &ours(),
            &Tool::Began {
                kind: Kind::Reading,
                name: None,
            },
        );
        board.child_tool_said_by(7, "a1", &ours(), &Tool::Ended { kind: None });

        assert!(board.waits_on_its_prompt(7), "the chat's own still asks");
        assert!(a_tool_of_its_own_ran(&mut board, 7));
        assert!(!board.waits_on_its_prompt(7));
    }

    #[test]
    fn a_window_answer_clears_only_the_prompt_it_answered() {
        // #1644 / #1700: the chat and a helper both asked. Answering one in the window leaves
        // the other open; answering both lets the turn go on.
        use crate::harness::hooked::Asker;
        let both = || {
            let mut board = Board::new();
            claude_chat(&mut board, 7, Some(A));
            board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
            board.reported(&from_agent(7, Event::Notification, "a1"));
            board.reported(&report(7, Event::Notification, Some(A)));
            board
        };

        let mut board = both();
        assert!(!board.answered_by(7, &Asker::Helper("a1".to_owned())));
        assert!(board.waits_on_its_prompt(7), "the chat's own still asks");
        assert!(board.answered_by(7, &Asker::Chat));
        assert!(!board.waits_on_its_prompt(7));
        assert_eq!(board.state(7), State::Running);

        let mut board = both();
        assert!(!board.answered_by(7, &Asker::Chat));
        assert!(board.waits_on_its_prompt(7), "a1 still asks");
        assert!(!board.answered_by(7, &Asker::Helper("a2".to_owned())));
        assert!(board.waits_on_its_prompt(7), "a2 never asked");
        assert!(board.answered_by(7, &Asker::Helper("a1".to_owned())));
        assert_eq!(board.state(7), State::Running);

        // Who asked unread: as before, the answer clears every prompt the chat waits on.
        let mut board = both();
        assert!(board.answered_by(7, &Asker::Unread));
        assert_eq!(board.state(7), State::Running);

        // Only the chat asked: its answer lets the turn go on, as it always did.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));
        assert!(board.answered_by(7, &Asker::Chat));
        assert_eq!(board.state(7), State::Running);
        assert!(
            !board.answered_by(9, &Asker::Chat),
            "a chat the board does not have"
        );
    }

    #[test]
    fn the_chat_s_own_prompt_is_still_answered_by_its_own_tools() {
        // #1601 stays as it was where only the chat itself asked.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Notification, Some(A)));

        assert!(a_tool_of_its_own_ran(&mut board, 7));
        assert!(!board.waits_on_its_prompt(7));
        assert_eq!(board.state(7), State::Running);
    }

    #[test]
    fn a_child_s_turn_is_not_its_chat_s() {
        // ADR 0076 §6: no child move changes the chat's own state. A child that ends its own
        // turn has not ended the turn that dispatched it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        board.reported(&from_agent(7, Event::Stop, "a1"));
        board.reported(&from_agent(7, Event::SessionStart, "a1"));

        assert_eq!(board.state(7), State::Running);
        assert!(board.needs_you().is_empty());
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Running)]);
    }

    #[test]
    fn a_child_reporting_another_conversation_does_not_move_its_chat_onto_it() {
        // A sub-agent's report names a conversation, and a different one is not the chat's
        // `/clear`: the chat stays where it is, and keeps its children.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a1");

        board.reported(&crate::hookwire::Report {
            agent: Some("a2".to_owned()),
            ..report(7, Event::Notification, Some(B))
        });

        assert_eq!(board.conversation(7), Some(A));
        assert_eq!(
            children_of(&board, 7),
            [
                ("a1".to_owned(), State::Running),
                ("a2".to_owned(), State::Running)
            ]
        );
    }

    #[test]
    fn a_report_naming_an_agent_id_no_harness_would_send_is_no_child_and_still_the_chat_s_ask() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let huge = "x".repeat(70 * 1024);

        assert!(!board.child_heard(7, &huge));
        board.reported(&from_agent(7, Event::Stop, &huge));
        assert_eq!(board.state(7), State::Running, "still a child's turn");
        assert!(board.reported(&from_agent(7, Event::Notification, &huge)));

        assert_eq!(board.state(7), State::Waiting);
        assert!(board.children(7).is_empty());
    }

    #[test]
    fn a_codex_child_shows_under_its_chat_from_its_first_tool_call() {
        // A Codex child's first hook charter hears is a tool call carrying `agent_id`.
        let mut board = Board::new();
        board.opened(3, Some(Harness::Codex), None);
        board.reported(&unsigned(3, Event::UserPromptSubmit, Some(A)));

        assert!(board.child_heard(3, "thread-2"));
        assert!(!board.child_heard(3, "thread-2"));

        assert_eq!(
            children_of(&board, 3),
            [("thread-2".to_owned(), State::Running)]
        );
        assert_eq!(board.state(3), State::Running);
    }

    #[test]
    fn a_codex_child_completes_at_its_subagent_stop() {
        // #1086: Codex runs `SubagentStop` with the child's `agent_id` at the end of its turn
        // (`plugin::CODEX`), so its child reads done rather than working until the chat ends.
        let mut board = Board::new();
        board.opened(3, Some(Harness::Codex), None);
        board.reported(&unsigned(3, Event::UserPromptSubmit, Some(A)));
        board.child_heard(3, "thread-2");

        assert!(board.reported(&crate::hookwire::Report {
            agent: Some("thread-2".to_owned()),
            ..unsigned(3, Event::SubagentStop, Some(A))
        }));

        assert_eq!(
            children_of(&board, 3),
            [("thread-2".to_owned(), State::Done)]
        );
        assert_eq!(board.state(3), State::Running, "the parent's turn goes on");
    }

    #[test]
    fn a_codex_child_given_another_turn_works_again_and_completes_at_its_next_subagent_stop() {
        // #2455: Codex runs `SubagentStop` at the end of each turn of a child, and a parent can
        // give a finished child another turn (`send_input`), whose hooks name the same id.
        let mut board = Board::new();
        board.opened(3, Some(Harness::Codex), None);
        board.reported(&unsigned(3, Event::UserPromptSubmit, Some(A)));
        let stop = crate::hookwire::Report {
            agent: Some("thread-2".to_owned()),
            ..unsigned(3, Event::SubagentStop, Some(A))
        };
        board.child_heard(3, "thread-2");
        board.reported(&stop);

        assert!(
            board.child_heard(3, "thread-2"),
            "its next turn's tool call"
        );
        assert_eq!(
            children_of(&board, 3),
            [("thread-2".to_owned(), State::Running)]
        );
        assert!(!board.child_heard(3, "thread-2"), "working already");

        assert!(board.reported(&stop));
        assert_eq!(
            children_of(&board, 3),
            [("thread-2".to_owned(), State::Done)]
        );
        assert_eq!(board.state(3), State::Running, "the parent's turn goes on");
    }

    #[test]
    fn a_claude_code_sub_agent_resumed_after_its_subagent_stop_works_again_and_completes_again() {
        // #2455: a sub-agent resumed by its parent sends its hooks under the same `agent_id`.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a1");
        board.reported(&from_agent(7, Event::SubagentStop, "a1"));

        assert!(board.reported(&from_agent(7, Event::UserPromptSubmit, "a1")));
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Running)]);

        assert!(board.reported(&from_agent(7, Event::SubagentStop, "a1")));
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Done)]);

        board.child_heard(7, "a1");
        assert_eq!(
            children_of(&board, 7),
            [("a1".to_owned(), State::Running)],
            "a tool call of a third turn"
        );
        board.reported(&from_agent(7, Event::SubagentStop, "a1"));
        assert!(
            board.reported(&from_agent(7, Event::Notification, "a1")),
            "an ask is the chat's, and its child is at work"
        );
        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Running)]);
        assert_eq!(board.state(7), State::Waiting, "its ask was the chat's");
    }

    #[test]
    fn a_completed_child_heard_from_without_new_work_stays_completed() {
        // Only a prompt, a tool call or an ask is work. A hook of a finished child that says
        // nothing of new work (its own `Stop`, its session's start or end) reopens nothing.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a1");
        board.reported(&from_agent(7, Event::SubagentStop, "a1"));

        board.reported(&from_agent(7, Event::Stop, "a1"));
        board.reported(&from_agent(7, Event::SessionEnd, "a1"));
        board.reported(&from_agent(7, Event::SessionStart, "a1"));

        assert_eq!(children_of(&board, 7), [("a1".to_owned(), State::Done)]);
    }

    #[test]
    fn a_child_that_ended_with_its_parent_is_not_brought_back_by_a_late_hook() {
        // Only a child that completed at its own stop works again: one that ended with its
        // parent ended for good (ADR 0076 §6), however its parent ended.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a1");
        board.child_heard(7, "a2");
        board.reported(&from_agent(7, Event::SubagentStop, "a2"));
        board.exited(7, Some(0));

        assert!(!board.child_heard(7, "a1"));
        assert!(!board.child_heard(7, "a2"));
        assert!(!board.reported(&from_agent(7, Event::UserPromptSubmit, "a1")));

        assert_eq!(
            children_of(&board, 7),
            [
                ("a1".to_owned(), State::Done),
                ("a2".to_owned(), State::Done)
            ]
        );
    }

    #[test]
    fn stopping_the_parent_ends_every_child_still_working_with_it() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&from_agent(7, Event::Notification, "a1"));
        board.child_heard(7, "a2");
        board.reported(&from_agent(7, Event::SubagentStop, "a2"));

        // A stop signals the group, and a signal leaves no code.
        assert!(board.exited(7, None));

        assert_eq!(
            children_of(&board, 7),
            [
                ("a1".to_owned(), State::Failed),
                ("a2".to_owned(), State::Done)
            ]
        );
        assert!(
            !board.child_heard(7, "a3"),
            "a chat that ended spawns nothing"
        );
        assert!(!board.reported(&from_agent(7, Event::SubagentStop, "a1")));
    }

    #[test]
    fn a_sub_agent_of_a_harness_nested_in_the_chat_is_not_the_chat_s_child() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let nested = crate::hookwire::Report {
            agent: Some("n1".to_owned()),
            ..from_pid(7, Event::Notification, Some(NESTED), 9999)
        };

        assert!(!board.reported(&nested));

        assert!(board.children(7).is_empty());
    }

    #[test]
    fn a_clear_shows_none_of_the_old_conversation_s_children() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.child_heard(7, "a1");

        board.reported(&crate::hookwire::Report {
            detail: from(Started::Cleared),
            ..report(7, Event::SessionStart, Some(B))
        });

        assert!(board.children(7).is_empty());
    }

    #[test]
    fn a_child_moving_is_a_move_of_its_chat() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        claude_chat(&mut board, 8, Some(A));
        let before = board.moved_at(7);

        board.child_heard(7, "a1");

        assert!(board.moved_at(7) > before);
        assert!(board.moved_at(7) > board.moved_at(8));
    }

    #[test]
    fn a_chat_the_board_does_not_have_has_no_children() {
        let mut board = Board::new();

        assert!(!board.child_heard(4, "a1"));
        assert!(board.children(4).is_empty());
    }

    // ----- a chat waiting on its tasks, or on its asker (#1491) -----

    /// A chat with `tasks` tasks below it still working, asking or owing a report.
    fn with_tasks(tasks: u32) -> Waits {
        Waits {
            background_turn: false,
            tasks,
            its_asker: false,
            its_dispatcher: false,
            line_coming: false,
            on_a_notice: false,
            now: 0,
        }
    }

    /// A task paused on a question to the chat that dispatched it.
    const ASKS_ITS_ASKER: Waits = Waits {
        background_turn: false,
        tasks: 0,
        its_asker: true,
        its_dispatcher: false,
        line_coming: false,
        on_a_notice: false,
        now: 0,
    };

    /// A chat a line of purlis's own is about to start a turn of.
    const A_LINE_IS_COMING: Waits = Waits {
        background_turn: false,
        tasks: 0,
        its_asker: false,
        its_dispatcher: false,
        line_coming: true,
        on_a_notice: false,
        now: 0,
    };

    /// A task the chat that dispatched it waits on (#6036).
    const A_TASK: Waits = Waits {
        background_turn: false,
        tasks: 0,
        its_asker: false,
        its_dispatcher: true,
        line_coming: false,
        on_a_notice: false,
        now: 0,
    };

    #[test]
    fn a_task_s_turn_end_waits_on_the_chat_that_dispatched_it_and_is_not_in_the_queue() {
        // #6036: a task's answer to its dispatcher's follow-up is that chat's next move.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        board.reported_while(&report(7, Event::Stop, Some(A)), A_TASK);

        assert_eq!(board.state(7), State::Waiting);
        assert!(board.needs_you().is_empty(), "it waits on its dispatcher");
        assert!(board.held(7), "waiting on a chat");
        assert!(!board.turn_ended_on_the_person(7));
        // Nor does the harness's nudge of a task left idle raise anything.
        board.reported_while(&report(7, Event::Notification, Some(A)), A_TASK);
        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_task_that_asks_the_person_mid_turn_is_in_the_queue_whatever_its_dispatcher_waits_on() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        // A prompt its harness shows: a permission, a question to the person.
        board.reported_while(&report(7, Event::Notification, Some(A)), A_TASK);

        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_task_whose_dispatcher_has_gone_is_in_the_queue_at_its_turn_end() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        board.reported_while(&report(7, Event::Stop, Some(A)), Waits::default());

        assert_eq!(board.needs_you(), vec![7]);
        assert!(board.turn_ended_on_the_person(7));
    }

    #[test]
    fn a_turn_ended_on_its_own_work_has_not_ended_on_the_person_whatever_else_it_is_queued_for() {
        // #6036: queued for an update (a report with nowhere to go, a root update left), its turn
        // ending on a background command of its own was read as ending on the person, and the
        // registry listed it as waiting on their reply.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.needs(7, Need::RootUpdateRefused);
        let mut stop = report(7, Event::Stop, Some(A));
        stop.detail.own_work = crate::ownwork::Said {
            shells: 1,
            lapses_in: Some(3_600),
            ..crate::ownwork::Said::default()
        };

        board.reported_while(
            &stop,
            Waits {
                now: 1_000,
                ..Waits::default()
            },
        );

        assert_eq!(board.state(7), State::Waiting);
        assert!(board.own_work(7).is_some());
        assert!(!board.turn_ended_on_the_person(7));
        // The turn its shell wakes, ending on nothing of its own, is the person's.
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert!(board.turn_ended_on_the_person(7));
    }

    #[test]
    fn a_session_whose_turn_ends_while_a_task_below_it_works_is_not_in_the_queue() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert!(
            board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(2)),
            "its state still moved: the turn is over"
        );

        assert_eq!(board.state(7), State::Waiting);
        assert!(board.needs_you().is_empty(), "it waits on its tasks");
        assert!(board.held(7));
    }

    #[test]
    fn a_task_any_depth_below_holds_the_session_as_one_right_under_it_does() {
        // The board is told a count and holds no lineage: a task two dispatches down is one
        // task below, as the app's records count it, and it holds the end the same.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));

        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn the_nudge_of_a_session_left_idle_while_its_tasks_work_raises_nothing_either() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));

        board.reported_while(&report(7, Event::Notification, Some(A)), with_tasks(1));

        assert!(board.needs_you().is_empty());
        assert!(!board.asking(7), "a nudge after the turn asks nothing");
    }

    #[test]
    fn a_session_is_an_item_once_its_tasks_have_reported_and_it_has_then_stopped() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));
        // The last report lands: the session is typed a line, reads it in a turn of its own,
        // and stops with nothing below it.
        board.reported_back(7, "talk");
        assert!(
            board.needs_you().is_empty(),
            "a report landing is no item: the session has it to read"
        );
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        assert!(!board.held(7));

        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(0));

        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_session_nothing_will_prompt_is_an_item_once_what_it_waited_on_is_over() {
        // The app typed it no line (its harness takes none, or the person had keys in its
        // pane), so no turn of its own follows the last report: the app says it is at rest.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));

        assert!(board.rested(7), "the held end is the item now");

        assert_eq!(board.needs_you(), vec![7]);
        assert!(!board.held(7));
        assert!(!board.rested(7), "and it is said once");
    }

    #[test]
    fn a_chat_no_end_was_held_for_is_not_put_in_the_queue_by_being_at_rest() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        claude_chat(&mut board, 8, Some(B));
        // 7 is mid-turn; 8 was held and has begun a turn since.
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&from_pid(8, Event::UserPromptSubmit, Some(B), 77));
        board.reported_while(&from_pid(8, Event::Stop, Some(B), 77), with_tasks(1));
        board.reported(&from_pid(8, Event::UserPromptSubmit, Some(B), 77));

        assert!(!board.rested(7));
        assert!(!board.rested(8));
        assert!(!board.rested(99), "a chat the board does not have");

        assert!(board.needs_you().is_empty());
    }

    #[test]
    fn a_task_paused_on_a_question_to_its_asker_is_not_in_the_queue() {
        // Its turn ended because it asked the chat that dispatched it, which is who can
        // answer: the #1484 leftover, where its row read "needs you".
        let mut board = Board::new();
        claude_chat(&mut board, 9, Some(A));
        board.reported(&report(9, Event::UserPromptSubmit, Some(A)));

        board.reported_while(&report(9, Event::Stop, Some(A)), ASKS_ITS_ASKER);

        assert_eq!(board.state(9), State::Waiting);
        assert!(board.needs_you().is_empty());
        // Answered, with no line typed into it: it is the person's to prompt.
        assert!(board.rested(9));
        assert_eq!(board.needs_you(), vec![9]);
    }

    #[test]
    fn a_real_prompt_is_an_item_whatever_the_tasks_below_are_doing() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        // A permission or a question, mid-turn.
        board.reported_while(&report(7, Event::Notification, Some(A)), with_tasks(3));
        assert_eq!(board.needs_you(), vec![7], "a prompt mid-turn");
        assert!(board.asking(7));

        // A reason the app found, on a session held for its tasks.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(3));
        board.needs(
            7,
            Need::ReportUndelivered {
                asker: "steward 1".to_owned(),
            },
        );
        assert_eq!(board.needs_you(), vec![7], "a Notice's reason");

        // A refused commit.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(3));
        board.commit_refused(7, "a key in app.env");
        assert_eq!(board.needs_you(), vec![7], "a refused commit");

        // A task paused on its asker that shows the person a prompt of its own.
        let mut board = Board::new();
        claude_chat(&mut board, 9, Some(A));
        board.reported(&report(9, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(9, Event::Notification, Some(A)), ASKS_ITS_ASKER);
        assert_eq!(board.needs_you(), vec![9], "its own prompt wins");
    }

    #[test]
    fn what_a_session_already_asked_for_stays_when_its_turn_then_ends_held() {
        // It asked mid-turn, was answered, and its turn then ended with a task at work: the
        // item it had is the prompt's, which is still the person's until they prompt it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Notification, Some(A)), with_tasks(1));

        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));

        assert_eq!(
            board.needs_you(),
            vec![7],
            "what it already asked for stays"
        );
    }

    #[test]
    fn a_held_session_the_person_ignored_stays_out_until_it_asks_again() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);
        board.ignored(7);

        // Ignored, then a task is at work below it at its next stop: still not an item.
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(1));
        assert!(board.needs_you().is_empty());

        // And the ignore's own rule holds: the next end with nothing below asks again.
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_task_that_failed_is_an_item_on_the_chat_that_asked_and_one_that_is_done_is_not() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported_while(&report(7, Event::Stop, Some(A)), with_tasks(2));

        // Done: the report is the session's to read, and no item.
        assert!(board.reported_back(7, "talk"));
        assert!(board.needs_you().is_empty());

        // Failed: an item on the session, though another task still works below it.
        assert!(board.task_failed(
            7,
            FailedTask::new(
                "r-build",
                "build",
                HowFailed::Failed,
                "the forge refused the push"
            )
        ));
        assert_eq!(board.needs_you(), vec![7]);
        // In the queue for the failure alone: nothing of its own asks the person (#1693).
        assert!(!board.needs_you_for_itself(7));
        assert_eq!(
            board.failed_tasks(7),
            vec![FailedTask {
                id: "r-build".to_owned(),
                chat: None,
                task: "build".to_owned(),
                how: HowFailed::Failed,
                why: "the forge refused the push".to_owned(),
            }]
        );
        assert!(
            !board.task_failed(
                7,
                FailedTask::new(
                    "r-build",
                    "build",
                    HowFailed::Failed,
                    "the forge refused the push"
                )
            ),
            "said once"
        );
    }

    #[test]
    fn a_failed_task_s_item_outlasts_the_turn_that_reads_its_report() {
        // The session is typed a line when the report lands, so its next prompt is moments
        // away: a reason that prompt cleared would be gone before anybody saw it.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.task_failed(
            7,
            FailedTask::new("r-build", "build", HowFailed::Unreported, ""),
        );

        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        assert_eq!(board.state(7), State::Running);
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn a_failed_task_s_item_goes_when_the_person_looks_or_clears_its_row_or_ignores_it() {
        let failed = || FailedTask::new("r-build", "build", HowFailed::Unreported, "");
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        // Looked at: the item goes, and the session goes on working.
        board.task_failed(7, failed());
        assert!(board.failures_seen(7));
        assert!(board.needs_you().is_empty());
        assert!(board.failed_tasks(7).is_empty());
        assert!(!board.failures_seen(7), "nothing left to look at");

        // Its row cleared: that task's item, and no other's.
        board.task_failed(7, failed());
        board.task_failed(
            7,
            FailedTask::new(
                "r-lint",
                "lint",
                HowFailed::DidNotStart,
                "no profile runs it",
            ),
        );
        assert!(board.failure_cleared(7, "r-build"));
        assert_eq!(
            board.failed_tasks(7),
            vec![FailedTask::new(
                "r-lint",
                "lint",
                HowFailed::DidNotStart,
                "no profile runs it"
            )]
        );
        assert_eq!(board.needs_you(), vec![7]);
        assert!(!board.failure_cleared(7, "r-build"));

        // Ignored: the person's dismissal takes it, as it takes every reason.
        assert!(board.ignored(7));
        assert!(board.needs_you().is_empty());

        // And the end of the session's program takes it too.
        board.task_failed(7, failed());
        board.exited(7, Some(0));
        assert!(board.needs_you().is_empty());
        assert!(
            !board.task_failed(7, failed()),
            "an ended chat asks for nobody"
        );
    }

    #[test]
    fn looking_at_a_failure_leaves_what_else_the_session_needs_the_person_for() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        board.reported(&report(7, Event::Stop, Some(A)));
        board.task_failed(
            7,
            FailedTask::new("r-build", "build", HowFailed::Failed, ""),
        );

        board.failures_seen(7);

        assert_eq!(board.needs_you(), vec![7], "its own end of turn still asks");
    }

    #[test]
    fn why_a_task_failed_is_said_in_a_few_words() {
        assert_eq!(
            FailedTask::in_a_few_words("\n  the  build\tbroke \nand more"),
            "the build broke"
        );
        assert_eq!(FailedTask::in_a_few_words(""), "");
        let long = "word ".repeat(40);
        let cut = FailedTask::in_a_few_words(&long);
        assert!(cut.chars().count() <= FailedTask::WHY_AT_MOST, "{cut}");
        assert!(cut.ends_with('…'), "{cut}");
        // Cut by characters, never inside one.
        let wide = "é".repeat(200);
        assert_eq!(
            FailedTask::in_a_few_words(&wide).chars().count(),
            FailedTask::WHY_AT_MOST
        );
    }

    #[test]
    fn a_turn_that_ends_with_a_line_about_to_start_the_next_is_held_and_released_if_none_does() {
        // A report landed mid-turn: purlis types its line as this turn ends, so the end is
        // not the person's. Where the line is never taken, the app says so and it is.
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));

        board.reported_while(&report(7, Event::Stop, Some(A)), A_LINE_IS_COMING);

        assert!(board.needs_you().is_empty());
        assert!(board.held(7));
        assert!(board.rested(7));
        assert_eq!(board.needs_you(), vec![7]);
    }

    #[test]
    fn two_tasks_of_one_name_that_fail_are_two_failures_and_each_is_cleared_by_itself() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        assert!(board.task_failed(7, FailedTask::new("r-1", "check", HowFailed::Failed, "")));
        assert!(board.task_failed(7, FailedTask::new("r-2", "check", HowFailed::Failed, "")));
        assert!(
            !board.task_failed(
                7,
                FailedTask::new("r-2", "check", HowFailed::Failed, "again")
            ),
            "one record is one failure"
        );

        assert!(board.failure_cleared(7, "r-1"));

        assert_eq!(
            board.failed_tasks(7),
            vec![FailedTask::new("r-2", "check", HowFailed::Failed, "")]
        );
        assert_eq!(board.needs_you(), vec![7], "the other still flags it");
    }

    #[test]
    fn a_move_raises_something_only_on_the_edge_into_the_queue_or_a_new_reason() {
        let mut board = Board::new();
        claude_chat(&mut board, 7, Some(A));
        board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        let mut was = board.standing(7);
        let mut moved = |board: &mut Board, act: &dyn Fn(&mut Board)| {
            act(board);
            let now = board.standing(7);
            let rose = raised(was, now);
            was = now;
            rose
        };

        // A task fails: the rising edge.
        assert!(moved(&mut board, &|board| {
            board.task_failed(7, FailedTask::new("r-1", "build", HowFailed::Failed, ""));
        }));
        // The chat reads the report in a turn of its own, and a helper of its comes and goes:
        // it moved, the item stands, and nothing was raised.
        assert!(!moved(&mut board, &|board| {
            board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        }));
        assert!(!moved(&mut board, &|board| {
            board.child_heard(7, "a1");
        }));
        assert!(!moved(&mut board, &|board| {
            board.reported(&report(7, Event::Stop, Some(A)));
        }));
        // A second task fails while the first still stands: a new reason.
        assert!(moved(&mut board, &|board| {
            board.task_failed(7, FailedTask::new("r-2", "lint", HowFailed::Failed, ""));
        }));
        // Looked at, both: it is still an item for its own stop, and nothing was raised.
        assert!(!moved(&mut board, &|board| {
            board.failure_cleared(7, "r-1");
            board.failure_cleared(7, "r-2");
        }));
        // Its next prompt takes it out; the stop after that is the edge again.
        assert!(!moved(&mut board, &|board| {
            board.reported(&report(7, Event::UserPromptSubmit, Some(A)));
        }));
        assert!(moved(&mut board, &|board| {
            board.reported(&report(7, Event::Stop, Some(A)));
        }));
    }
}
