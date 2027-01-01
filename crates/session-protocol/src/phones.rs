// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The phones paired with this host, and the route they come in on** (1.116, M82; ADR 0136), as
//! the window and a terminal of the same machine read and change them.
//!
//! A phone speaks none of this. It is the `phone` scope, which carries the client protocol and
//! nothing else ([`crate::auth::Scope::Phone`]). What is here is the person's side, on their
//! computer: the list, taking a phone out of it, turning the route on, and pairing.
//!
//! No key crosses here, not even a public one: a phone is named by the device id the host gave
//! it and by the name it gave itself, and a new key that waits for the person's press by its hash.

use serde::{Deserialize, Serialize};

/// **The most bytes of a message a phone sends a chat** (1.117, #9764): what a message between
/// chats is held to, so it is handed to the chat as one is.
pub const MOST_MESSAGE_BYTES: usize = 4096;

/// **A message the person sent a chat from a paired phone, for the window to deliver**
/// ([`crate::session::Pushed::DeliverMessage`], 1.117, #9764), answered with
/// [`crate::session::Command::MessageDelivered`]. The window hands it to the chat as data from
/// the person, at the chat's next turn, by the chat's own hook, and types nothing of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageToDeliver {
    pub question: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by (never the chat's own id, ADR 0066), and the run the
    /// phone saw it in: the window delivers it to no other.
    pub program: String,
    pub run: String,
    /// Who sent it: `phone:<its device id>`.
    pub by: String,
    /// The message, at most [`MOST_MESSAGE_BYTES`], with no control character but a line's end.
    pub words: String,
    /// The action of the phone's that sends it, by the id the phone made for it (1.127), so the
    /// entry it becomes says which it is. None from a host before 1.127.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// **What the window says of a project for a paired phone's screens** (1.119, #9913):
/// [`crate::session::Command::PhoneSummary`], given again whenever it changes. Names, finished
/// work and the person's marks: never a chat's words beyond the first line of what it said last,
/// masked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneSummary {
    /// The project's name, as the window shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Each open chat's name, by its number in the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chats: Vec<ChatNamed>,
    /// Each chat that finished a turn and waits for the person, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finished: Vec<ChatFinished>,
    /// Quiet, and until when where it ends by itself, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<QuietUntil>,
    /// Since when the person has been away from every window, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away_since: Option<u64>,
    /// Each ask snoozed now, as the project's snooze record has it (1.120, #9757).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snoozed: Vec<AskSnoozed>,
    /// Each ask the person has seen, as the project's seen record has it (1.120, #9757).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<AskSeen>,
    /// What a phone's Chats tab shows of each open chat, by its number (1.121, #10098).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub about: Vec<ChatAbout>,
}

/// **The eight Chat states** (ADR 0121 decision 17), by the keys the window's mark has them by
/// (`app/src/shownState.ts`, `CHAT_STATES`): the only words a [`ChatAbout::chat_state`] is passed
/// on as (#10130). The rule that picks one stays the window page's alone.
pub const CHAT_STATES: [&str; 8] = [
    "needs",
    "stuck",
    "failed",
    "working",
    "waiting",
    "idle",
    "ended",
    "cant-tell",
];

/// The most bytes of a name in a [`ChatAbout`] the host passes on to a phone (#10130): its
/// workspace's, its persona's, its harness's or its branch's. Longer, it is clipped.
pub const MOST_ABOUT_NAME_BYTES: usize = 256;

/// The most bytes of a [`ChatAbout::line`] the host passes on to a phone (#10130). Longer, it
/// is clipped.
pub const MOST_ABOUT_LINE_BYTES: usize = 512;

/// **What a phone's Chats tab shows of one open chat** (1.121, #10098), as the window has it.
///
/// What is the plane's own (its workspace, the chat that started it, whether it is a task, its
/// persona and harness) is given for every open chat, each name masked. What the chat said or
/// changed (its last line, its branch) is given only where a phone may read the chat, as its
/// name and its finished line are: never a word more than those rules give.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAbout {
    pub chat: u32,
    /// The workspace it works in, by the name it is filed under, only where masking leaves that
    /// whole. None for a chat at the project's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// That workspace's name, masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    /// The number of the chat that started it, where another did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// Whether it was started as a task, which owes that chat a report.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub task: bool,
    /// Its Chat state, as the window's mark has it (ADR 0121 decision 17): one of
    /// [`CHAT_STATES`]. None where the window does not know it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_state: Option<String>,
    /// When it last did something, in seconds since 1970: when the window saw it come into its
    /// Chat state. None where the window did not see that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<u64>,
    /// The first line of what it said last, masked, where a phone may read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The persona it runs as, masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    /// The harness it runs in, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The name of the branch folder it works in, masked, where a phone may read the chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// How much that branch changed, where the window knows it without reading the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<ChangedCount>,
}

/// **How much a branch changed** (1.121): files, and lines added and taken away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedCount {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

/// **One ask snoozed** (1.120, #9757): put away with its chat, until `until` where it comes back
/// by itself, and otherwise until its chat asks something new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskSnoozed {
    pub chat: u32,
    pub ask: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// **One ask the person has seen** (1.120, #9757), on any client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskSeen {
    pub chat: u32,
    pub ask: String,
}

/// **A paired phone's mark of an ask, for the window to keep** (1.120, #9757):
/// [`crate::session::Pushed::MarkForAPhone`], answered with
/// [`crate::session::Command::PhoneMarked`]. The project's seen and snooze records are the
/// window's to write, so a mark made on a phone is the same record a mark made in the window is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkForAPhone {
    pub question: u64,
    /// The project the ask is in, by its id.
    pub project: String,
    /// The number of the chat that asks, in its project.
    pub chat: u32,
    pub ask: String,
    /// Who marked it: `phone:<its device id>`.
    pub by: String,
    pub mark: PhoneMark,
}

/// **A chat a paired phone asks for, for the window to start** (1.126, #9914):
/// [`crate::session::Pushed::StartForAPhone`], answered with
/// [`crate::session::Command::PhoneStarted`]. It names a project and a first message and nothing
/// else: the window picks the persona, the harness and the folder.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartForAPhone {
    pub question: u64,
    /// The project it starts in, by its id.
    pub project: String,
    /// Who asked for it: `phone:<its device id>`.
    pub by: String,
    /// The action it is, by the id the phone made for it.
    pub action: String,
    /// Its first message, at most [`MOST_MESSAGE_BYTES`], with no control character but a
    /// line's end.
    pub words: String,
}

/// Says how long the message is, and never its words.
impl std::fmt::Debug for StartForAPhone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartForAPhone")
            .field("question", &self.question)
            .field("project", &self.project)
            .field("by", &self.by)
            .field("action", &self.action)
            .field("words", &format_args!("{} bytes", self.words.len()))
            .finish()
    }
}

/// How a phone marks an ask: seen, or snoozed until a time of the host's. Nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneMark {
    Seen {},
    Snoozed { until: u64 },
}

/// One chat's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNamed {
    pub chat: u32,
    pub name: String,
}

/// One chat that finished a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatFinished {
    pub chat: u32,
    /// The first line of what it said last, masked for a phone. None where it could not be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// When the window first saw it finished, in seconds since 1970.
    pub at: u64,
}

/// Quiet, as the window has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietUntil {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// **What a paired phone asked to read of a chat, for the window to mask and answer** (1.119,
/// #9913): [`crate::session::Pushed::ReadForAPhone`], answered with
/// [`crate::session::Command::PhoneRead`]. Pushed only when the phone asks, never kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadForAPhone {
    pub question: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by, and the run the phone saw it in: the window reads no
    /// other.
    pub program: String,
    pub run: String,
    /// Who asked: `phone:<its device id>`.
    pub by: String,
    pub what: PhoneReads,
    /// Which page of a conversation (1.123), or of a screen's history (1.124): none for the
    /// newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PhonePage>,
}

/// Which page a phone reads: of a chat's conversation by an entry's id (1.123, #10104), and of its
/// screen's history by how many rows, counted up from the screen, are newer than the page (1.124,
/// #9918), only [`Self::Before`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhonePage {
    /// The newest entries older than this one.
    Before(u64),
    /// The oldest entries newer than this one.
    After(u64),
}

/// What a phone reads of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneReads {
    Report,
    Changes,
    /// A page of the chat's conversation, to a window of 1.123 or later (#10104).
    Conversation,
    /// A page of its terminal's history, to a window of 1.124 or later (#9918).
    History,
}

/// **Show a phone the terminal screen of a chat, for as long as it watches** (1.124, #9918, ADR
/// 0139 §2): [`crate::session::Pushed::WatchForAPhone`]. The window answers with a whole masked
/// screen now and each time it moves ([`crate::session::Command::PhoneScreen`]), until it is told
/// the phone watches no more ([`crate::session::Pushed::UnwatchForAPhone`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchForAPhone {
    /// The watch, by the number the host gave it: never used again while the host runs.
    pub watch: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by, and the run the phone saw it in: the window shows no
    /// other.
    pub program: String,
    pub run: String,
    /// Who watches: `phone:<its device id>`.
    pub by: String,
}

/// **The screen a phone watches, as the window shows it now** (1.124, #9918): each a whole one. Its
/// `Debug` says how many rows there are, and never what is on them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneScreen {
    /// Its rows, masked, top to bottom, with no control character in them.
    Shown {
        rows: Vec<String>,
        columns: u16,
        /// None where the program hid it, and on a row with a mask.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<PhoneCursor>,
        /// How many values the window learned since the watch began. Where it moved, the pages of
        /// history read before were masked without the newest of them.
        #[serde(default, skip_serializing_if = "none_yet")]
        learned: u64,
    },
    /// The last one sent still stands. The window says so where nothing moves for a while, to be
    /// told whether the phone still watches; the phone is sent nothing.
    Unchanged {},
    /// Not sent: the window could not be sure every secret on it is masked.
    OpenOnYourComputer {
        /// Whether that is because the chat began before what the window knows of its secrets
        /// (1.137, #10585).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_before: bool,
        /// Whether it is so only until the window knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// Not sent: larger than a phone is sent.
    TooLarge {},
    /// The chat, or the run the phone saw, is there no more.
    Gone {},
}

fn none_yet(count: &u64) -> bool {
    *count == 0
}

impl std::fmt::Debug for PhoneScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Shown {
                rows,
                columns,
                cursor,
                learned,
            } => f
                .debug_struct("Shown")
                .field("rows", &rows.len())
                .field("columns", columns)
                .field("cursor", cursor)
                .field("learned", learned)
                .finish(),
            Self::Unchanged {} => f.write_str("Unchanged"),
            Self::OpenOnYourComputer { from_before, waits } => f
                .debug_struct("OpenOnYourComputer")
                .field("from_before", from_before)
                .field("waits", waits)
                .finish(),
            Self::TooLarge {} => f.write_str("TooLarge"),
            Self::Gone {} => f.write_str("Gone"),
        }
    }
}

/// A place on a screen, its row and its column counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneCursor {
    pub row: u16,
    pub column: u16,
}

/// **The most bytes a read's answer is, as JSON**: half a control frame, so the answer and what
/// carries it fit one however its text is escaped. A larger one is answered
/// [`PhoneRead::TooLarge`].
pub const MOST_READ_BYTES: usize = crate::link::MOST_CONTROL_FRAME_BYTES / 2;

/// **What the window answers a phone's read with** (1.119, #9913). Its `Debug` says how many rows a
/// page of a terminal's history has, and never what is on them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneRead {
    /// The chat's last message, masked. None where it has said nothing yet.
    Report {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// What the chat's branch changed against `base`, every side masked.
    Changes {
        base: String,
        files: Vec<PhoneFileChanged>,
    },
    /// A page of what the window heard of the chat in this run, each entry masked (1.123,
    /// #10104).
    Conversation {
        /// Oldest first.
        entries: Vec<PhoneEntry>,
        /// Where the window holds older entries: the id to read [`PhonePage::Before`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
        /// False where the window let older entries go.
        from_start: bool,
        /// Where the conversation stood as the page was taken (1.127).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<PhoneChatCursor>,
    },
    /// A page of its terminal's history, masked together with the screen (1.124, #9918).
    History {
        /// Oldest first.
        rows: Vec<String>,
        /// Where there are older rows: what to read them [`PhonePage::Before`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
    },
    /// Not sent: the window could not be sure every secret in it is masked.
    OpenOnYourComputer {
        /// Whether that is because the chat began before what the window knows of its secrets
        /// (1.137, #10585).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_before: bool,
        /// Whether it is so only until the window knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// Not sent: larger than [`MOST_READ_BYTES`].
    TooLarge {},
    /// The chat, or the run the phone saw, is there no more.
    Gone {},
}

impl std::fmt::Debug for PhoneRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Report { text } => f.debug_struct("Report").field("text", text).finish(),
            Self::Changes { base, files } => f
                .debug_struct("Changes")
                .field("base", base)
                .field("files", files)
                .finish(),
            Self::Conversation {
                entries,
                earlier,
                from_start,
                cursor,
            } => f
                .debug_struct("Conversation")
                .field("entries", entries)
                .field("earlier", earlier)
                .field("from_start", from_start)
                .field("cursor", cursor)
                .finish(),
            Self::History { rows, earlier } => f
                .debug_struct("History")
                .field("rows", &rows.len())
                .field("earlier", earlier)
                .finish(),
            Self::OpenOnYourComputer { from_before, waits } => f
                .debug_struct("OpenOnYourComputer")
                .field("from_before", from_before)
                .field("waits", waits)
                .finish(),
            Self::TooLarge {} => f.write_str("TooLarge"),
            Self::Gone {} => f.write_str("Gone"),
        }
    }
}

/// The most entries a page of a conversation holds ([`PhoneRead::Conversation`]), and one batch of
/// what moved in it ([`PhoneConversation`]).
pub const MOST_PAGE_ENTRIES: usize = 50;

/// The most bytes of text one batch of a conversation holds ([`PhoneConversation`]).
pub const MOST_PAGE_BYTES: usize = 64 * 1024;

/// **How far a conversation is followed** (1.127, #10351): the window's own epoch, a random id, and
/// how many changes it had made in it. The host passes it on as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneChatCursor {
    pub epoch: String,
    pub count: u64,
}

/// **Follow the conversation of a chat for a phone** (1.127, #10351):
/// [`crate::session::Pushed::FollowForAPhone`]. The window answers with what moved after `since`,
/// or with its newest page, and then each time something moves
/// ([`crate::session::Command::PhoneConversation`]), until it is told the phone follows no more
/// ([`crate::session::Pushed::UnfollowForAPhone`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowForAPhone {
    /// The follow, by the number the host gave it: never used again while the host runs.
    pub follow: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by, and the run the phone saw it in: the window sends no
    /// other.
    pub program: String,
    pub run: String,
    /// Who follows: `phone:<its device id>`.
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<PhoneChatCursor>,
}

/// **What the window sends a phone that follows a conversation** (1.127, #10351), each entry masked.
/// Its `Debug` says how many entries there are, and never what is in them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneConversation {
    /// Its newest page, in place of all the phone holds. It takes the place of a batch the phone's
    /// link has not taken.
    Start {
        cursor: PhoneChatCursor,
        entries: Vec<PhoneEntry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
        from_start: bool,
    },
    /// All that moved after the phone's cursor, each entry whole and as it is now. Refused where the
    /// batch before it is not taken yet.
    Moved {
        cursor: PhoneChatCursor,
        entries: Vec<PhoneEntry>,
    },
    /// Nothing moved for a while. The window says so to be told whether the phone still follows; the
    /// phone is sent nothing.
    Unchanged {},
    /// Not sent: the window could not be sure every secret in it is masked. It takes the place of a
    /// batch not taken.
    OpenOnYourComputer {
        /// Whether it is so only until the window knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// The window cannot send it now, and why. The follow is over.
    Refused { why: String },
    /// The chat, or the run the phone saw, is there no more. The follow is over, and the phone is
    /// told so behind a batch not taken.
    Gone {},
}

impl std::fmt::Debug for PhoneConversation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Start {
                cursor,
                entries,
                earlier,
                from_start,
            } => f
                .debug_struct("Start")
                .field("cursor", cursor)
                .field("entries", &entries.len())
                .field("earlier", earlier)
                .field("from_start", from_start)
                .finish(),
            Self::Moved { cursor, entries } => f
                .debug_struct("Moved")
                .field("cursor", cursor)
                .field("entries", &entries.len())
                .finish(),
            Self::Unchanged {} => f.write_str("Unchanged"),
            Self::OpenOnYourComputer { waits } => f
                .debug_struct("OpenOnYourComputer")
                .field("waits", waits)
                .finish(),
            Self::Refused { why } => f.debug_struct("Refused").field("why", why).finish(),
            Self::Gone {} => f.write_str("Gone"),
        }
    }
}

/// One entry of a chat's conversation, as a phone is shown it (1.123, #10104).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneEntry {
    pub id: u64,
    /// When the window heard it, in seconds since 1970.
    pub at: u64,
    /// The turn it was heard in, from 1: none before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u32>,
    pub kind: PhoneEntryKind,
    /// [`Self::at`] in milliseconds (1.127).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

/// How many bytes of text `entries` hold: what one batch of a conversation is measured by
/// ([`MOST_PAGE_BYTES`]).
pub fn bytes_of_text(entries: &[PhoneEntry]) -> usize {
    entries
        .iter()
        .map(|entry| match &entry.kind {
            PhoneEntryKind::Sent { text, .. }
            | PhoneEntryKind::Asked { text }
            | PhoneEntryKind::Answered { text } => text.len(),
            PhoneEntryKind::Ran { line, .. } => line.len(),
            PhoneEntryKind::Ask { title, outcome, .. } => {
                title.len() + outcome.as_ref().map_or(0, String::len)
            }
            PhoneEntryKind::Task { name, ended, .. } => {
                let says = ended.as_ref().and_then(|ended| ended.says.as_ref());
                name.len() + says.map_or(0, String::len)
            }
            PhoneEntryKind::Withheld {} => 0,
        })
        .sum()
}

/// What an entry is, each text masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneEntryKind {
    /// A message sent to the chat: from a phone where `from_a_phone`, and else by purlis.
    Sent {
        text: String,
        from_a_phone: bool,
        /// Retired (1.127): no window has sent it, and its name is not used again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        act: Option<u64>,
        delivered: bool,
        /// The phone's action that sent it (1.127, [`MessageToDeliver::action`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<String>,
    },
    Asked {
        text: String,
    },
    Ran {
        line: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
        failed: bool,
    },
    Answered {
        text: String,
    },
    Ask {
        ask: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
    },
    Task {
        chat: u32,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<PhoneTaskEnded>,
    },
    /// The masks could not vouch for it.
    Withheld {},
}

/// How a task a chat started ended, and the first line of its report where it sent one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneTaskEnded {
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// One file a chat's branch changed, as a phone is shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneFileChanged {
    pub path: String,
    pub mark: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub diff: PhoneDiff,
}

/// One file's change, as a phone is shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PhoneDiff {
    /// How many lines each side has, and each hunk with a few lines around it: never a side
    /// whole.
    Text {
        base_lines: u32,
        head_lines: u32,
        hunks: Vec<PhoneHunk>,
    },
    Binary,
    TooLarge {
        bytes: u32,
    },
}

/// One hunk, as a unified diff writes it: each line led by `' '`, `-` or `+`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<String>,
}

/// **The phones paired with this host, as it stands**: what `phones` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhonesNow {
    /// Every paired phone, in the order they were paired.
    pub phones: Vec<PairedPhone>,
    /// The route they come in on (#9759). None from a host that has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteNow>,
    /// The pairing that goes on, or how the last one ended (#9760). None where no code was made
    /// since the host began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<PairingNow>,
}

/// One paired phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPhone {
    /// The device id the host gave it when it was paired, a ULID.
    pub device: String,
    /// The name the phone gave itself, on one line with nothing hidden in it. The phone's words
    /// and never purlis's: a person tells phones apart by it, and nothing is decided by it.
    pub name: String,
    /// When it was paired, in seconds since 1970.
    pub paired_at: u64,
    /// When it was last linked, in seconds since 1970, where it ever was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<u64>,
    /// Whether it is linked now.
    pub linked: bool,
    /// What it approves with (1.129). None from a host before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approves: Option<PhoneApproves>,
    /// The new key it made and that waits for the person's press (1.129).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_key: Option<WaitingKey>,
}

/// **What a paired phone approves with** (1.129, ADR 0136 as amended 2026-12-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "with", rename_all = "snake_case")]
pub enum PhoneApproves {
    /// A key that works only with this unlock.
    ApprovalKey { unlock: PhoneUnlock },
    /// The key it was paired with before there were approval keys, until `until`, in seconds since
    /// 1970.
    OldKey { until: u64 },
    /// Nothing: it is reading only.
    Nothing,
}

/// The unlock an approval key takes, as its phone said: for the words alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneUnlock {
    Face,
    Touch,
}

/// **A new key of a phone's that waits for the person's press** (1.129): it signs nothing until
/// [`crate::session::Command::SettlePhoneKey`] names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingKey {
    /// The key's hash.
    pub key: String,
    pub unlock: PhoneUnlock,
    /// When the phone gave it, in seconds since 1970. It waits 7 days.
    pub given_at: u64,
}

/// **The route phones come in on, as it stands** (#9759, ADR 0136 §5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteNow {
    /// Whether the person turned it on.
    pub on: bool,
    pub port: u16,
    /// The network they chose, whether or not this machine is on it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkShown>,
    /// The networks this machine is on now, which it may be chosen from.
    #[serde(default)]
    pub networks: Vec<NetworkShown>,
    /// The addresses it listens on now, each with its port: none while nothing listens.
    #[serde(default)]
    pub listening: Vec<String>,
    /// Why it is on and listens on nothing, where something is in its way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<RouteTrouble>,
}

/// One network of this machine's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkShown {
    /// What [`crate::session::Command::SetRoute`] names it by. Opaque to a client.
    pub id: String,
    pub kind: NetworkKind,
    /// What the system calls the interface it is on.
    pub interface: String,
    /// Its addresses, as a range.
    pub range: String,
}

/// What kind of network one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkKind {
    /// One with a router: a home's or an office's.
    Local,
    /// One with none, such as a VPN.
    Private,
}

/// Why a route that is on listens on nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteTrouble {
    /// This machine is not on the network the person chose.
    AnotherNetwork,
    /// Another program listens on the port.
    PortTaken,
    /// A chat that runs now was let reach the port.
    PortAChatMayReach,
    /// The system would not let it listen, or a part of the setting could not be read.
    CannotListen,
    /// This machine's link key could not be read.
    NoKey,
    /// One a later version gives.
    #[serde(other)]
    Other,
}

/// **The pairing that goes on, or how the last one ended** (#9760, ADR 0136 §4). It says neither
/// the code nor the number: the person reads the number off their phone and types it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingNow {
    /// How many whole seconds the code lives on, or the phone that used it still waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds_left: Option<u64>,
    /// Whether a phone used the code. It works for no other then.
    pub used: bool,
    /// The name of the phone that waits for its number to be typed, in its own words, on one line
    /// with nothing hidden in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    /// Whether the phone that waits brought no key to approve with, so it is reading only (1.129).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reads_only: bool,
    /// How many connections failed to prove they held the code.
    #[serde(default)]
    pub tried: u32,
    /// How it ended, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<PairingEnded>,
}

/// How a pairing ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "PairingEndedRead")]
pub enum PairingEnded {
    /// The phone is paired, as this device.
    Paired { device: String },
    /// No phone used the code while it lived.
    CodeExpired,
    /// A phone used it, and its number was not typed in time.
    NotConfirmed,
    /// Another number than the phone's was typed.
    WrongNumber,
    /// The person cancelled, or asked for a new code.
    Cancelled,
    /// The phone went away before it was paired.
    PhoneLeft,
    /// The phone did not prove its keys, or one is in use already; or its record could not be
    /// kept.
    Refused,
    /// One a later version gives.
    Other,
}

/// [`PairingEnded`] as it is read: a word or a shape this version does not know is
/// [`PairingEnded::Other`].
#[derive(Deserialize)]
#[serde(untagged)]
enum PairingEndedRead {
    Paired { paired: PairedAs },
    Word(String),
    Else(serde::de::IgnoredAny),
}

#[derive(Deserialize)]
struct PairedAs {
    device: String,
}

impl From<PairingEndedRead> for PairingEnded {
    fn from(read: PairingEndedRead) -> Self {
        match read {
            PairingEndedRead::Paired { paired } => Self::Paired {
                device: paired.device,
            },
            PairingEndedRead::Word(word) => match word.as_str() {
                "code_expired" => Self::CodeExpired,
                "not_confirmed" => Self::NotConfirmed,
                "wrong_number" => Self::WrongNumber,
                "cancelled" => Self::Cancelled,
                "phone_left" => Self::PhoneLeft,
                "refused" => Self::Refused,
                _ => Self::Other,
            },
            PairingEndedRead::Else(_) => Self::Other,
        }
    }
}

/// **A pairing code just made** (#9760): what `pair_phone` answers.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingText {
    /// The text of its QR code, for the window to draw and keep nowhere.
    pub text: String,
}

/// Wiped as it is dropped.
impl Drop for PairingText {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.text);
    }
}

/// Says that it is a pairing code's text, never which.
impl std::fmt::Debug for PairingText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairingText(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_says_nothing_of_its_words_in_a_log() {
        let command = crate::session::Command::PhoneScreen {
            watch: 1,
            screen: PhoneScreen::Shown {
                rows: vec!["plain words".into(); 3],
                columns: 80,
                cursor: None,
                learned: 0,
            },
        };
        let said = format!("{command:?}");
        assert!(!said.contains("words"), "{said}");
        assert!(said.contains("rows: 3"), "{said}");
    }

    #[test]
    fn a_batch_of_a_conversation_says_nothing_of_its_words_in_a_log() {
        let cursor = PhoneChatCursor {
            epoch: "01J9ZQ4B000000000000000001".into(),
            count: 3,
        };
        let entries = vec![
            PhoneEntry {
                id: 1,
                at: 1,
                turn: None,
                kind: PhoneEntryKind::Answered {
                    text: "plain words".into(),
                },
                at_ms: Some(1000),
            };
            3
        ];
        for shown in [
            PhoneConversation::Start {
                cursor: cursor.clone(),
                entries: entries.clone(),
                earlier: None,
                from_start: true,
            },
            PhoneConversation::Moved { cursor, entries },
        ] {
            let command = crate::session::Command::PhoneConversation { follow: 1, shown };
            let said = format!("{command:?}");
            assert!(!said.contains("words"), "{said}");
            assert!(said.contains("entries: 3"), "{said}");
        }
    }

    #[test]
    fn a_page_of_history_says_nothing_of_its_words_in_a_log() {
        let command = crate::session::Command::PhoneRead {
            question: 1,
            read: PhoneRead::History {
                rows: vec!["plain words".into(); 3],
                earlier: Some(50),
            },
        };
        let said = format!("{command:?}");
        assert!(!said.contains("words"), "{said}");
        assert!(said.contains("rows: 3"), "{said}");
        assert!(said.contains("earlier: Some(50)"), "{said}");
    }
}
