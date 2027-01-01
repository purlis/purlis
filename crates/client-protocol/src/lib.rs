// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The client protocol** (ADR 0135, #9758): what a paired phone reads of its home, and the
//! closed list of what it may ask its home to do.
//!
//! It is a protocol of its own, beside the session protocol and never inside it: its own magic
//! ([`MAGIC`]), its own version ([`VERSION`]) and its own closed set of frames. A change to the
//! session protocol does not move it, and a client is never sent a frame of that one.
//!
//! **A client reads a snapshot and follows changes** ([`Follow`]): every item at a revision
//! ([`Snapshot`]), then each change in order ([`Change`]), or a new snapshot where the home cannot
//! continue from the client's cursor.
//!
//! **A client acts once** ([`Act`]): each action carries an id the client made, names what it acts
//! on as the client was shown it, and is answered with one outcome ([`Acted`]). What it may do is
//! [`Doing`], and nothing else is an action: no terminal, no shell, no secret, no setting, no
//! rule. **An action whose kind or field the home does not know is refused**, never carried out
//! without it ([`read_act`]).
//!
//! **Some actions carry a signature** by a key the phone uses only after its own unlock
//! ([`signed`]). The home checks it, so the unlock is the home's rule and not the app's promise.

pub mod pairing;
pub mod signed;

use serde::{Deserialize, Serialize};

/// What a client protocol stream opens with, so it is never taken for another protocol's: the
/// shape the session protocol's magic has, with letters of its own.
pub const MAGIC: &[u8; 8] = b"\x89PCP\r\n\x1a\n";

/// The version this build speaks, as its major and minor. 1.0 (#9758): follow, act, the chats
/// and the asks. 1.1 (#9764): each chat names the last turn it began ([`ChatShown::turn`]),
/// which a message names. 1.2 (#9913): what each screen of the phone shows, the names of chats
/// and projects, finished work and the person's marks in the snapshot, and a chat's report and
/// changes read one at a time ([`ReadOf`]). 1.3 (#9757): the asks seen and snoozed among the
/// marks ([`Marks::seen`], [`Marks::snoozed`]), and a mark of an ask carried out
/// ([`Doing::Mark`]). 1.4 (#10098): what the phone's Chats tab needs, each optional: on a chat
/// its workspace, the chat that started it, its kind, its Chat state, when it last did
/// something, its last line, its persona, harness and branch and how much it changed
/// ([`ChatShown`]); on an ask the chat that asks ([`AskShown::ask_chat`]); in the snapshot the
/// projects and the computer's name ([`Snapshot::projects`], [`Snapshot::home_name`]). 1.5
/// (#10104): a chat's conversation, read a page at a time ([`Reads::Conversation`],
/// [`ReadOf::page`]). 1.6 (#9918): a chat's terminal screen watched as masked text, one at a time
/// ([`FromClient::Watch`], [`FromHome::Screen`]), and its history read a page at a time
/// ([`Reads::History`]). 1.7 (#9914): a chat started on its first message in a project that says it
/// takes a start ([`Doing::StartChat`], [`ProjectShown::starts`]), and on a chat an action started
/// that action's id ([`ChatShown::action`]). 1.8 (#10351): a chat's conversation followed, one at a
/// time, from a cursor ([`FromClient::FollowChat`], [`FromHome::Conversation`]), with the time of
/// each entry in milliseconds and the id of the action that sent a message
/// ([`EntryShown::at_ms`], [`EntryKind::Sent::action`]); a word that an action is kept, before what
/// it came to ([`FromHome::Taken`]); and a word that a value was learned, so what a client keeps of
/// its conversations goes ([`Moved::ForgetConversations`]). 1.9 is passed over: another change
/// held the number, and no home and no phone speaks it. 1.10 (ADR 0136 as amended 2026-12-26): what the home holds of this phone's approval key ([`Approves`]), a new key given
/// to it and a key said to be gone ([`Doing::UseApprovalKey`], [`Doing::ApprovalKeyGone`]), and a
/// refusal that says what is wrong with the key ([`Outcome::NoApprovalKey`]). 1.11 (#10585): that a
/// screen or a read is on the computer because its chat began before what the home knows of its
/// secrets ([`ScreenShown::OpenOnYourComputer`], [`Reading::OpenOnYourComputer`]). 1.12 (#10619): that what
/// is not sent may be shown by itself soon (`waits` in these two and in
/// [`Followed::OpenOnYourComputer`]), which a client before it reads past.
pub const VERSION: (u16, u16) = (1, 12);

/// The version whose home sends names, finished work and marks, and answers a read (#9913).
pub const READS: (u16, u16) = (1, 2);

/// The version whose home sends the asks seen and snoozed, and carries out a mark (#9757).
pub const MARKS: (u16, u16) = (1, 3);

/// The version whose home sends what the Chats tab needs, and the projects (#10098).
pub const CHATS: (u16, u16) = (1, 4);

/// The version whose home answers a read of a chat's conversation (#10104). A home before it
/// cannot read that frame at all and ends the link, so a client never sends it one.
pub const CONVERSATION: (u16, u16) = (1, 5);

/// The version whose home shows a chat's terminal screen, and answers a read of its history
/// (#9918). A home before it cannot read those frames at all and ends the link, so a client never
/// sends it one.
pub const SCREEN: (u16, u16) = (1, 6);

/// The version whose home starts a chat a client asks for (#9914). A home before it does not know
/// the action and refuses it.
pub const STARTS: (u16, u16) = (1, 7);

/// The version whose home sends what moves in the conversation a client follows (#10351). A home
/// before it cannot read that frame at all and ends the link, so a client never sends it one.
pub const FOLLOWS: (u16, u16) = (1, 8);

/// The version whose home takes a new approval key from a paired phone, and says what it holds of
/// one (ADR 0136 as amended 2026-12-26). A home before it refuses the actions.
pub const APPROVAL_KEYS: (u16, u16) = (1, 10);

/// The most rows of a screen a client is sent.
pub const MOST_SCREEN_ROWS: usize = 200;

/// The most columns of a screen a client is sent.
pub const MOST_SCREEN_COLUMNS: u16 = 500;

/// The most bytes of text of a screen, or of a page of its history.
pub const MOST_SCREEN_BYTES: usize = 64 * 1024;

/// The most rows a page of a screen's history holds.
pub const MOST_HISTORY_PAGE: usize = 50;

/// How many rows of a screen's history can be read, the newest.
pub const MOST_HISTORY: usize = 200;

/// The most entries a page of a conversation holds, and one batch of what moved in it.
pub const MOST_PAGE_ENTRIES: usize = 50;

/// The most bytes of text a page of a conversation holds, and one batch of what moved in it.
pub const MOST_PAGE_BYTES: usize = 64 * 1024;

/// The most bytes a client's frame is: an action's words and its names. A longer one ends the
/// link.
pub const MOST_CLIENT_FRAME_BYTES: usize = 64 * 1024;

/// The most bytes of words a reply or a message carries.
pub const MOST_WORDS_BYTES: usize = 32 * 1024;

/// A frame a client sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromClient {
    /// Follow the home from a cursor, or from a new snapshot.
    Follow(Follow),
    /// Do one thing, once. Its action is read on its own ([`read_act`]), so one this home cannot
    /// read is still answered by its `id`.
    Act { id: u64, act: serde_json::Value },
    /// Read one long thing of a chat (1.2): answered by its `id` ([`FromHome::ReadAnswer`]).
    Read { id: u64, read: ReadOf },
    /// Watch the terminal screen of the chat `chat`, in the run `run` (1.6): it is sent now and
    /// each time it moves ([`FromHome::Screen`]), until the client unwatches it, the run ends or
    /// the link does. A second watch replaces the first, and none goes on by itself on another
    /// link. It only shows: a client has no frame that types into a terminal.
    Watch { id: u64, chat: String, run: String },
    /// Watch the screen watched as `id` no longer (1.6). Nothing where it is watched no more.
    Unwatch { id: u64 },
    /// **Follow the conversation of the chat `chat`, in the run `run`** (1.8): from the cursor
    /// `since` where the home can go on from it, and else from its newest page. Always answered, if
    /// only by nothing having moved, and then each time something does
    /// ([`FromHome::Conversation`]), until the client unfollows it, the run ends or the link does. A
    /// second one replaces the first. It is no read, and takes none of a client's.
    FollowChat {
        id: u64,
        chat: String,
        run: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<ChatCursor>,
    },
    /// Follow the conversation followed as `id` no longer (1.8). Nothing where it is followed no
    /// more.
    UnfollowChat { id: u64 },
}

/// **How far a client has followed one conversation** (1.8): the epoch it read in, a random id the
/// home makes, and how many changes had been made. A client keeps it as it came and compares its
/// epoch and its count with another's of the same chat, and with nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCursor {
    pub epoch: String,
    pub count: u64,
}

/// **What a client that follows a conversation is told** (1.8, ADR 0135). Its `Debug` says how many
/// entries there are, and never what is in them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Followed {
    /// **Start again**: the client lets go of all it holds of the conversation and holds this, its
    /// newest page. `earlier` and `from_start` are a read's ([`ReadShown::Conversation`]).
    Start {
        cursor: ChatCursor,
        #[serde(default, deserialize_with = "entries_known")]
        entries: Vec<EntryShown>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
        #[serde(default)]
        from_start: bool,
    },
    /// **All that moved after the client's cursor**, each entry whole and as it is now, put in place
    /// by its id. None where nothing did.
    Moved {
        cursor: ChatCursor,
        #[serde(default, deserialize_with = "entries_known")]
        entries: Vec<EntryShown>,
    },
    /// Not sent: purlis could not be sure every secret in it is masked. The client lets go of all it
    /// holds. The follow goes on, and a [`Self::Start`] may come.
    OpenOnYourComputer {
        /// Whether it is so only until the home knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// The home cannot send it now, and why. The follow is over. What the client holds stays, and is
    /// no longer kept up to date.
    Refused { why: String },
    /// The chat, or the run named, is there no more. The follow is over, and all it said came before
    /// this.
    Gone {},
}

impl std::fmt::Debug for Followed {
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
            Self::OpenOnYourComputer { waits } => f
                .debug_struct("OpenOnYourComputer")
                .field("waits", waits)
                .finish(),
            Self::Refused { why } => f.debug_struct("Refused").field("why", why).finish(),
            Self::Gone {} => f.write_str("Gone"),
        }
    }
}

/// **What a client reads of a chat** (1.2, #9913): of the chat it names, in the run it saw, and
/// only when it shows it ([`FromHome::ReadAnswer`]). Never part of a snapshot or a change, and
/// never kept by the home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadOf {
    pub chat: String,
    pub run: String,
    pub what: Reads,
    /// Which page of a conversation (1.5) or of a screen's history (1.6): none for the newest. No
    /// other read has pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageOf>,
}

/// **Which page is read**: of a conversation (1.5) by an entry's id ([`EntryShown::id`]), and of a
/// screen's history (1.6) by how many of its rows, counted up from the screen, are newer than the
/// page ([`ReadShown::History::earlier`]). A history is read only [`Self::Before`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageOf {
    /// The newest entries older than this one.
    Before(u64),
    /// The oldest entries newer than this one: a client that follows reads on until a page has
    /// none.
    After(u64),
}

/// The long things of a chat a client may read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reads {
    /// The chat's last message, in its own words.
    Report,
    /// What the chat's branch changed against the branch it was cut from.
    Changes,
    /// What was asked of the chat, what it ran and what it answered, a page at a time (1.5).
    Conversation,
    /// The rows of its terminal that scrolled off the top of the screen, a page at a time (1.6).
    History,
}

/// **What a read came to** (1.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// The thing, with every value purlis handed out and every credential-shaped stretch masked.
    Shown(ReadShown),
    /// Not sent: purlis could not be sure every secret in it is masked. Open it on the computer.
    OpenOnYourComputer {
        /// Whether that is because the chat began before what the home knows of its secrets, and the
        /// person can let phones be shown it, at the computer (1.11, #10585): the same read answers so
        /// until they have.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_before: bool,
        /// Whether it is so only until the home knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// Too large to send whole: open it on the computer.
    TooLarge {},
    /// The chat, or the run named, is there no more.
    Gone {},
    /// This phone may not read it, or the home cannot now, and why.
    Refused { why: String },
}

/// The thing a read shows. Its `Debug` says how many rows a page of a terminal's history has, and
/// never what is on them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadShown {
    /// The chat's last message, Markdown, none where it has said nothing yet.
    Report {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Each file the branch changed, against `base`.
    Changes {
        base: String,
        files: Vec<FileChanged>,
    },
    /// A page of the chat's conversation (1.5): at most [`MOST_PAGE_ENTRIES`] entries and 64 KiB
    /// of text, of what the home heard in this run since the chat's start.
    Conversation {
        /// Oldest first. One of a kind this version does not know is left out as it is read.
        #[serde(default, deserialize_with = "entries_known")]
        entries: Vec<EntryShown>,
        /// Where the home holds older entries than these: the id to read [`PageOf::Before`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
        /// Whether the home still holds the first entry of the run: false where it let older
        /// ones go.
        #[serde(default)]
        from_start: bool,
        /// Where the conversation stood as the page was taken (1.8), so a client that follows it
        /// knows a page of an epoch that is over, and which copy of an entry is the newer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<ChatCursor>,
    },
    /// A page of the terminal's history (1.6): at most [`MOST_HISTORY_PAGE`] rows, oldest first,
    /// of its newest [`MOST_HISTORY`], masked together with the screen under them. A full-screen
    /// program's screen has none. Rows move up as the chat writes more, so pages read one after
    /// the other while it does can share a row or miss one.
    History {
        rows: Vec<String>,
        /// Where there are older rows to read: what to read them [`PageOf::Before`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        earlier: Option<u64>,
    },
}

impl std::fmt::Debug for ReadShown {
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
        }
    }
}

/// **What a client is shown of the screen it watches** (1.6, ADR 0139 §2): each a whole one, in
/// place of the last. Anything but [`Self::Shown`] takes away what was shown before it. Its `Debug`
/// says how many rows there are, and never what is on them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenShown {
    /// Its text, a row at a time, top to bottom, every value purlis handed out and every
    /// credential-shaped stretch masked: at most [`MOST_SCREEN_ROWS`] rows and
    /// [`MOST_SCREEN_BYTES`], with no control character, colour, link or title in it.
    Shown {
        rows: Vec<String>,
        /// How many columns wide the terminal is, at most [`MOST_SCREEN_COLUMNS`].
        columns: u16,
        /// Where its cursor is. None where the program hid it, and on a row with a mask.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<CursorAt>,
        /// How many values the home learned since the watch began. Where it moved, the pages of
        /// history read before ([`ReadShown::History`]) were masked without the newest of them: a
        /// client lets go of them, and reads them again if they are asked for.
        #[serde(default, skip_serializing_if = "none_yet")]
        learned: u64,
    },
    /// Not sent: purlis could not be sure every secret on it is masked, or no window is open to
    /// show it. Open it on the computer. A later one may be shown.
    OpenOnYourComputer {
        /// Whether that is because the chat began before what the home knows of its secrets, and the
        /// person can let phones be shown it, at the computer (1.11, #10585). The watch goes on, and a
        /// screen comes once they have.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_before: bool,
        /// Whether it is so only until the home knows what the chat may show: it may be shown by
        /// itself then (#10619).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// Larger than is sent. A later one may be shown.
    TooLarge {},
    /// The chat, or the run named, is there no more: the watch is over.
    Gone {},
}

fn none_yet(count: &u64) -> bool {
    *count == 0
}

impl std::fmt::Debug for ScreenShown {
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
pub struct CursorAt {
    pub row: u16,
    pub column: u16,
}

/// The entries of a page this version can read, in their order: one it cannot is left out, and
/// the rest still reads.
fn entries_known<'de, D: serde::Deserializer<'de>>(said: D) -> Result<Vec<EntryShown>, D::Error> {
    let said = Vec::<serde_json::Value>::deserialize(said)?;
    Ok(said
        .into_iter()
        .filter_map(|one| serde_json::from_value(one).ok())
        .collect())
}

/// **One entry of a conversation** (1.5): what the home heard, as itself and not as any
/// harness's screen or transcript has it, so a client draws it in its own way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryShown {
    /// Its number in the run, going up and never used again. An entry that changes, as an ask
    /// that ends, keeps its id.
    pub id: u64,
    /// When it was heard, in the home's time.
    pub at: u64,
    /// The turn it was heard in, counted from 1 by the window that heard it: none before the
    /// first. Not the turn a message names ([`ChatShown::turn`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u32>,
    pub kind: EntryKind,
    /// [`Self::at`] in milliseconds (1.8). A frame's own time less this is how long the home took
    /// to send it ([`FromHome::Conversation`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

impl EntryShown {
    /// This entry as a client of `minor` is sent it: one before 1.8 is sent no time in milliseconds
    /// and no action's id.
    pub fn known_at(mut self, minor: u16) -> Self {
        if minor < FOLLOWS.1 {
            self.at_ms = None;
            if let EntryKind::Sent { action, .. } = &mut self.kind {
                *action = None;
            }
        }
        self
    }
}

/// What an entry is, each text masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// A message sent to the chat.
    Sent {
        text: String,
        by: SentBy,
        /// Retired (1.8): no home has sent it, and its name is not used again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        act: Option<u64>,
        state: Delivery,
        /// The id of the phone's action that sent it ([`Act::action`], 1.8), so the phone knows its
        /// own message without comparing words. None where no phone's action did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<String>,
    },
    /// What the person prompted the chat with, wherever they did: at the computer, today.
    Asked { text: String },
    /// A command it ran, on one line, or a tool call's title.
    Ran {
        line: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
        #[serde(default)]
        failed: bool,
    },
    /// The message a turn ended on, Markdown.
    Answered { text: String },
    /// An ask of the chat's, by its id, and how it ended.
    Ask {
        ask: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
    },
    /// A task the chat started, by its number in the project ([`ChatShown::number`]), and how it
    /// ended.
    Task {
        chat: u32,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<TaskEnded>,
    },
    /// An entry that could not be masked: it is on the computer.
    Withheld {},
}

/// Who sent a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentBy {
    Phone,
    Purlis,
    /// Someone a later home names, whom this version has no word for. Its message is still
    /// drawn, and no home sends this.
    #[serde(other)]
    Other,
}

/// Whether a message sent has reached the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// No turn has begun since it was sent.
    Waiting,
    Delivered,
}

/// How a task ended, and the first line of its report where it sent one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskEnded {
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// One file a chat's branch changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChanged {
    pub path: String,
    /// `changed`, `added`, `deleted` or `renamed`, as the window marks a file (`ChangeMark`).
    pub mark: String,
    /// Where a renamed file came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub diff: DiffShown,
}

/// One file's change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DiffShown {
    /// Text: how many lines each side has, none where the file is absent, and each hunk with a
    /// few lines of what did not change around it. Never a side whole.
    Text {
        base_lines: u32,
        head_lines: u32,
        hunks: Vec<Hunk>,
    },
    /// A side git would call binary.
    Binary,
    /// A side too large to draw, by its size in bytes.
    TooLarge { bytes: u32 },
}

/// **One hunk, as a unified diff writes it**: where it starts on each side, counted from 1, how
/// many lines it holds of each, and its lines, each led by `' '` where it did not change, `-`
/// where only the base has it and `+` where only the head does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<String>,
}

/// **Follow the home** from the cursor `since` where it can continue from it. A second follow
/// on a link replaces the first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Cursor>,
}

/// **How far a client has read**: the home, the life of it that it read in, and the revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub home: String,
    pub epoch: String,
    pub revision: u64,
}

/// A frame the home sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromHome {
    /// Every item at a revision: a client that reads one replaces what it had.
    Snapshot(Box<Snapshot>),
    /// One change, in order.
    Change(Box<Change>),
    /// What the action sent as `id` came to.
    Acted { id: u64, acted: Box<Acted> },
    /// What the read sent as `id` came to (1.2).
    ReadAnswer { id: u64, read: Box<Reading> },
    /// The screen watched as `id`, as it is at `at` in the home's time (1.6). `n` goes up by one
    /// with each. Sent only as it moves, at most twice a second, and only the newest where the
    /// link is slow.
    Screen {
        id: u64,
        n: u64,
        at: u64,
        screen: Box<ScreenShown>,
    },
    /// **What the client is told of the conversation followed as `id`** (1.8), at `at_ms` in the
    /// home's time, in milliseconds. One batch at a time: the next is made once the link has taken
    /// this one, from the conversation as it is then.
    Conversation {
        id: u64,
        at_ms: u64,
        shown: Box<Followed>,
    },
    /// **The action sent as `id` is on the home's disk** (1.8), so it is not done twice, whatever
    /// becomes of the link or the home. What it came to is told as before ([`Self::Acted`]). Not
    /// said of an action refused before it is kept.
    Taken { id: u64 },
}

impl FromHome {
    /// **This frame as a client of `minor` is sent it**, with only what that client's version
    /// has, or none where it knows no such frame. What a version does not have is never sent to
    /// a client of it, so a home sends nothing a client has no rule to show.
    pub fn known_at(self, minor: u16) -> Option<Self> {
        Some(match self {
            Self::Snapshot(snapshot) => Self::Snapshot(Box::new(snapshot.known_at(minor))),
            Self::Change(change) => {
                if !change.moved.known_at(minor) {
                    return None;
                }
                let Change {
                    epoch,
                    revision,
                    now,
                    moved,
                } = *change;
                Self::Change(Box::new(Change {
                    epoch,
                    revision,
                    now,
                    moved: moved.as_known_at(minor),
                }))
            }
            Self::Acted { id, acted } => {
                let Acted { class, outcome } = *acted;
                let outcome = match outcome {
                    Outcome::Changed { ask } => Outcome::Changed {
                        ask: ask.map(|ask| Box::new(ask.known_at(minor))),
                    },
                    Outcome::NoApprovalKey { why, .. } if minor < APPROVAL_KEYS.1 => {
                        Outcome::Refused { why }
                    }
                    outcome => outcome,
                };
                Self::Acted {
                    id,
                    acted: Box::new(Acted { class, outcome }),
                }
            }
            // Refused before it is read (the home's serving), and never sent if it came so far.
            Self::ReadAnswer { id, read }
                if minor < CONVERSATION.1
                    && matches!(*read, Reading::Shown(ReadShown::Conversation { .. })) =>
            {
                Self::ReadAnswer {
                    id,
                    read: Box::new(Reading::OpenOnYourComputer {
                        from_before: false,
                        waits: false,
                    }),
                }
            }
            Self::ReadAnswer { id, read }
                if minor < SCREEN.1
                    && matches!(*read, Reading::Shown(ReadShown::History { .. })) =>
            {
                Self::ReadAnswer {
                    id,
                    read: Box::new(Reading::OpenOnYourComputer {
                        from_before: false,
                        waits: false,
                    }),
                }
            }
            Self::ReadAnswer { id, read } if minor < FOLLOWS.1 => Self::ReadAnswer {
                id,
                read: Box::new(match *read {
                    Reading::Shown(ReadShown::Conversation {
                        entries,
                        earlier,
                        from_start,
                        cursor: _,
                    }) => Reading::Shown(ReadShown::Conversation {
                        entries: entries
                            .into_iter()
                            .map(|entry| entry.known_at(minor))
                            .collect(),
                        earlier,
                        from_start,
                        cursor: None,
                    }),
                    read => read,
                }),
            },
            Self::Screen { .. } if minor < SCREEN.1 => return None,
            Self::Conversation { .. } | Self::Taken { .. } if minor < FOLLOWS.1 => return None,
            frame @ (Self::ReadAnswer { .. }
            | Self::Screen { .. }
            | Self::Conversation { .. }
            | Self::Taken { .. }) => frame,
        })
    }
}

/// **What a client draws its first screen from.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The home's device id.
    pub home: String,
    /// The id of the home's store of outcomes: an action names it ([`Act::store`]).
    pub store: String,
    /// Made anew each time the home's session host starts.
    pub epoch: String,
    /// Goes up by one with each change to anything a snapshot holds.
    pub revision: u64,
    /// The home's time, in seconds since 1970: a client compares no clock of its own with it.
    pub now: u64,
    pub chats: Vec<ChatShown>,
    pub asks: Vec<AskShown>,
    /// Finished work not looked at yet (1.2), newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finished: Vec<FinishedShown>,
    /// The person's marks, as the computer has them (1.2).
    #[serde(default, skip_serializing_if = "Marks::is_empty")]
    pub marks: Marks,
    /// Each project a window of the home shows, with or without a chat now (1.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectShown>,
    /// The computer's name, as the person named it there (1.4). None where the home cannot
    /// read one. Never the names the home is found by on a network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_name: Option<String>,
    /// What this phone, and no other, approves with (1.10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approves: Option<Approves>,
}

/// **What the home holds of one phone's keys for approvals** (1.10, ADR 0136 as amended
/// 2026-12-26). It tells each phone of itself alone. A key is named by its hash
/// ([`signed::key_name`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approves {
    pub with: ApprovesWith,
    /// The new key that waits for the person's press at the computer. It signs nothing yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
}

/// What the home takes a phone's signature by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovesWith {
    /// The approval key `key`, which works only with the phone's Face ID or Touch ID.
    ApprovalKey { key: String },
    /// The key it was paired with before there were approval keys, until `until` in the home's
    /// time.
    OldKey { until: u64 },
    /// Nothing: the phone is reading only.
    Nothing {},
}

/// Which unlock an approval key takes, as its phone says. It picks words and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unlock {
    Face,
    Touch,
}

impl Unlock {
    /// The word it is written and signed by.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Touch => "touch",
        }
    }
}

impl Snapshot {
    /// This snapshot as a client of `minor` is sent it: one before 1.3 knows no seen or snoozed
    /// marks, one before 1.4 nothing of what the Chats tab needs, one before 1.7 nothing of a
    /// start, and one before 1.10 nothing of approval keys.
    pub fn known_at(mut self, minor: u16) -> Self {
        if minor < APPROVAL_KEYS.1 {
            self.approves = None;
        }
        self.marks = std::mem::take(&mut self.marks).known_at(minor);
        if minor < CHATS.1 {
            self.projects = Vec::new();
            self.home_name = None;
            self.asks = self
                .asks
                .into_iter()
                .map(|ask| ask.known_at(minor))
                .collect();
        }
        if minor < STARTS.1 {
            self.chats = self
                .chats
                .into_iter()
                .map(|chat| chat.known_at(minor))
                .collect();
            self.projects = self
                .projects
                .into_iter()
                .map(|project| project.known_at(minor))
                .collect();
        }
        self
    }
}

/// **A project a window of the home shows** (1.4), by its id and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectShown {
    pub project: String,
    /// Its name, as the window shows it, masked. None where it could not be masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether a client may start a chat in it now ([`Doing::StartChat`], 1.7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starts: bool,
}

impl ProjectShown {
    /// This project as a client of `minor` is sent it: one before 1.7 is not told of a start.
    pub fn known_at(self, minor: u16) -> Self {
        Self {
            starts: self.starts && minor >= STARTS.1,
            ..self
        }
    }
}

/// **A chat that finished a turn** and waits for the person (1.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishedShown {
    /// The chat, by the id it is listed by.
    pub chat: String,
    /// The first line of what it said last, masked. None where it could not be masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// When the home first saw it finished, in its time.
    pub at: u64,
}

/// **The person's marks, as the computer has them** (1.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    /// Quiet on the computer, and until when where it ends by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<Quiet>,
    /// Away from the computer, and since when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Away>,
    /// Each ask that waits snoozed, on any client (1.3, #9757).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snoozed: Vec<Snoozed>,
    /// Each ask that waits and the person has seen, on any client (1.3, #9757).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<AskNamed>,
}

impl Marks {
    pub fn is_empty(&self) -> bool {
        self.quiet.is_none()
            && self.away.is_none()
            && self.snoozed.is_empty()
            && self.seen.is_empty()
    }

    /// These marks as a client of `minor` is sent them: one before 1.3 knows no seen or snoozed.
    pub fn known_at(mut self, minor: u16) -> Self {
        if minor < MARKS.1 {
            self.snoozed = Vec::new();
            self.seen = Vec::new();
        }
        self
    }
}

/// **An ask snoozed** (1.3): put away with its chat until `until` where it comes back by itself,
/// and otherwise until its chat asks something new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snoozed {
    pub project: String,
    pub ask: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// An ask, by its project and its id (1.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskNamed {
    pub project: String,
    pub ask: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quiet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Away {
    pub since: u64,
}

/// A chat, in summary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatShown {
    /// Its id.
    pub chat: String,
    /// The project it is in, by id.
    pub project: String,
    /// Its number in that project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The run it is in: a stop names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// `running` or `ended`.
    pub state: String,
    /// Its name, as the window shows it (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its project's name (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    /// The last turn it began, as the home names it (1.1): a message names it as the last turn
    /// it saw ([`Doing::Send`]). None where the home counts none of its turns, and such a chat
    /// takes no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    /// The workspace it works in, by the name it is filed under, which [`Doing::Start`] names
    /// (1.4). None for a chat at the project's root, or where the name could not be sent whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// That workspace's name, as the window shows it, masked (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    /// The chat that started it, by its id (1.4). None for a chat the person started, or one
    /// whose starter is no longer listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// `chat` or `task` (1.4): a task owes the chat that started it a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Its Chat state (1.4, ADR 0121 decision 17), as the window's mark has it: `needs`,
    /// `stuck`, `failed`, `working`, `waiting`, `idle`, `ended` or `cant-tell`. None where the
    /// home does not know it. A client draws a word it does not know as [`Self::state`] says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_state: Option<String>,
    /// When it last did something, in the home's time (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<u64>,
    /// The first line of what it said last, masked (1.4). None where a phone may not be shown
    /// what it said, or the line could not be masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The persona it runs as, by name (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    /// The harness it runs in, by name (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The name of the branch folder it works in, masked (1.4). None where it works in none, or
    /// a phone may not be shown what it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// How much that branch changed against the branch it was cut from (1.4). None where the
    /// home does not know it without reading the whole change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<ChangedShown>,
    /// The id of the action that started it (1.7, ADR 0135 §2), so the client that made the action
    /// knows its chat. None for a chat no client's action started, or once the home restarted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

impl ChatShown {
    /// This chat as a client of `minor` is sent it: one before 1.7 is sent no action's id, and one
    /// before 1.4 nothing of what the Chats tab needs.
    pub fn known_at(mut self, minor: u16) -> Self {
        if minor < STARTS.1 {
            self.action = None;
        }
        if minor >= CHATS.1 {
            return self;
        }
        Self {
            workspace: None,
            workspace_name: None,
            parent: None,
            kind: None,
            chat_state: None,
            last: None,
            line: None,
            persona: None,
            harness: None,
            branch: None,
            changed: None,
            ..self
        }
    }
}

/// **How much a chat's branch changed** (1.4): files, and lines added and taken away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedShown {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

/// An ask a chat waits on, as this client may be shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskShown {
    pub project: String,
    pub ask: String,
    /// The number of the chat that asks, in its project.
    pub chat: u32,
    /// Changes whenever what the ask shows does. An answer sends it back as it came.
    pub digest: String,
    /// Who asks, by name, the session first and the chat last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
    /// What would happen, in one line, every credential masked.
    pub says: String,
    /// The answers this client may give: each lasts for this one call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ChoiceShown>,
    /// Whether some answer is given on the computer alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answer_on_your_computer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    /// When its wait ended unanswered: an answer is then kept for the chat's same request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<u64>,
    /// The chat that asks, by its id (1.4). None where it is not listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask_chat: Option<String>,
}

impl AskShown {
    /// This ask as a client of `minor` is sent it: one before 1.4 is sent no asking chat's id.
    pub fn known_at(self, minor: u16) -> Self {
        if minor >= CHATS.1 {
            return self;
        }
        Self {
            ask_chat: None,
            ..self
        }
    }
}

/// One answer an ask offers this client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceShown {
    pub id: String,
    pub label: String,
    /// Whether it lets the call run: such an answer needs the phone's unlock ([`signed`]).
    pub allows: bool,
}

/// **One change**, and the revision it brings a client to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub epoch: String,
    pub revision: u64,
    pub now: u64,
    pub moved: Moved,
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moved {
    /// This chat is there, or is now as this says.
    Chat(Box<ChatShown>),
    /// The chat `chat` is there no more.
    ChatGone { chat: String },
    /// This ask waits, or is now as this says.
    Ask(Box<AskShown>),
    /// The ask waits no more: answered, by the client `by` names, or withdrawn.
    AskGone {
        project: String,
        ask: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Nothing: on a quiet stream, the home's time, at a steady interval.
    Nothing {},
    /// This chat finished, or is now as this says (1.2).
    Finished(Box<FinishedShown>),
    /// The chat `chat` waits as finished no more (1.2).
    FinishedGone { chat: String },
    /// The person's marks are now these (1.2).
    Marks(Marks),
    /// The projects are now these (1.4).
    Projects(Vec<ProjectShown>),
    /// **The home learned a value to mask** (1.8): every conversation it sent before may show it, so
    /// a client lets go of each it holds but the one it follows, which is started again. A snapshot
    /// in place of changes means the same.
    ForgetConversations {},
    /// What this phone approves with is now this (1.10): said once as it begins to follow, and
    /// each time it changes. It moves no revision, since each phone is told only of itself.
    Approves(Approves),
}

impl Moved {
    /// Whether a client of `minor` knows it: one that does not is never sent it.
    pub fn known_at(&self, minor: u16) -> bool {
        match self {
            Self::Finished(_) | Self::FinishedGone { .. } | Self::Marks(_) => minor >= READS.1,
            Self::Projects(_) => minor >= CHATS.1,
            Self::ForgetConversations {} => minor >= FOLLOWS.1,
            Self::Approves(_) => minor >= APPROVAL_KEYS.1,
            _ => true,
        }
    }

    /// This change as a client of `minor` is sent it, where it [knows it](Self::known_at): its
    /// marks, its chat, its ask and its projects with only the fields that client's version has.
    pub fn as_known_at(self, minor: u16) -> Self {
        match self {
            Self::Marks(marks) => Self::Marks(marks.known_at(minor)),
            Self::Chat(chat) => Self::Chat(Box::new(chat.known_at(minor))),
            Self::Ask(ask) => Self::Ask(Box::new(ask.known_at(minor))),
            Self::Projects(projects) => Self::Projects(
                projects
                    .into_iter()
                    .map(|project| project.known_at(minor))
                    .collect(),
            ),
            moved => moved,
        }
    }
}

/// **One action, made once** (ADR 0135 §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Act {
    /// The id the client made for it, a ULID, the same for every retry.
    pub action: String,
    /// The home's store of outcomes, as the snapshot named it.
    pub store: String,
    /// The phone's own device id. The home takes the device from the keys its link proved, and
    /// refuses an action that names another.
    pub device: String,
    /// The home's time of the last thing the client had been sent when the person did it.
    pub seen_at: u64,
    pub doing: Doing,
    /// The signature over [`signed::bytes`] by the phone's signing key, in lowercase hex of its
    /// DER form, where the action needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

/// **Everything a client may ask its home to do.** A kind that is not here is no action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Doing {
    /// Give the choice `answer` to an ask, as it was shown.
    Answer {
        project: String,
        chat: u32,
        ask: String,
        digest: String,
        answer: String,
    },
    /// Answer a chat's question in words.
    Reply {
        project: String,
        chat: u32,
        ask: String,
        digest: String,
        words: String,
    },
    /// Send a chat a message, where it has had no turn since `last_turn`.
    Send {
        chat: String,
        run: String,
        last_turn: String,
        words: String,
    },
    /// Stop a chat, in the run the client saw.
    Stop { chat: String, run: String },
    /// Start a stopped chat again, in the place of the run the client saw end.
    StartAgain { chat: String, run: String },
    /// Start a chat as a persona in a workspace.
    Start {
        project: String,
        workspace: String,
        persona: String,
    },
    /// Start a chat in `project` on its first message `words` (1.7). The home picks everything
    /// else: the persona, the harness and the folder it works in.
    StartChat { project: String, words: String },
    /// Mark an item as seen, or snooze it until a time of the home's.
    Mark {
        project: String,
        item: String,
        digest: String,
        mark: Mark,
    },
    /// Take this phone, and no other, out of the home's paired phones.
    RemoveThisPhone {},
    /// **Use `key` for this phone's approvals from now on** (1.10), once the person presses for it
    /// at the computer: its public half, compressed SEC1 in lowercase hex. The action is signed by
    /// the key the home holds now, and `proof` is the new key's own signature over
    /// [`signed::approval_key_bytes`], in lowercase hex of its DER form. Done means that the home
    /// holds the key and waits for the press.
    UseApprovalKey {
        key: String,
        unlock: Unlock,
        proof: String,
    },
    /// **The key named `key` is gone from this phone** (1.10, [`signed::key_name`]): the home
    /// forgets it. It only takes power away, so it needs no signature.
    ApprovalKeyGone { key: String },
}

/// How an item is marked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Mark {
    Seen {},
    Snoozed { until: u64 },
}

impl Doing {
    /// Its kind, in the word it is written and signed by.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Answer { .. } => "answer",
            Self::Reply { .. } => "reply",
            Self::Send { .. } => "send",
            Self::Stop { .. } => "stop",
            Self::StartAgain { .. } => "start_again",
            Self::Start { .. } => "start",
            Self::StartChat { .. } => "start_chat",
            Self::Mark { .. } => "mark",
            Self::RemoveThisPhone {} => "remove_this_phone",
            Self::UseApprovalKey { .. } => "use_approval_key",
            Self::ApprovalKeyGone { .. } => "approval_key_gone",
        }
    }

    /// The id of what it acts on, where it names one: an ask, a chat or an item.
    pub fn names(&self) -> Option<&str> {
        match self {
            Self::Answer { ask, .. } | Self::Reply { ask, .. } => Some(ask),
            Self::Send { chat, .. } | Self::Stop { chat, .. } | Self::StartAgain { chat, .. } => {
                Some(chat)
            }
            Self::Mark { item, .. } => Some(item),
            Self::Start { .. }
            | Self::StartChat { .. }
            | Self::RemoveThisPhone {}
            | Self::UseApprovalKey { .. }
            | Self::ApprovalKeyGone { .. } => None,
        }
    }

    /// **Whether it needs the phone's unlock, proved by a signature** (ADR 0136 §6), where
    /// `allows` says whether the choice an answer gives lets the call run. The home reads that
    /// from the ask it holds and never from the client. What only takes power away needs none.
    pub fn needs_the_unlock(&self, allows: bool) -> bool {
        match self {
            Self::Answer { .. } => allows,
            Self::Reply { .. }
            | Self::Send { .. }
            | Self::StartAgain { .. }
            | Self::Start { .. }
            | Self::StartChat { .. }
            | Self::RemoveThisPhone {}
            | Self::UseApprovalKey { .. } => true,
            Self::Stop { .. } | Self::Mark { .. } | Self::ApprovalKeyGone { .. } => false,
        }
    }
}

/// **Reads an action**, or says why it is none: a kind or a field this version does not know is
/// refused, so nothing is done without what it says.
pub fn read_act(said: serde_json::Value) -> Result<Act, String> {
    serde_json::from_value(said)
        .map_err(|_| "this home does not know this action, so nothing was done".to_owned())
}

/// **What an action came to**, with its class, so a client that does not know the outcome still
/// knows whether anything was done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acted {
    pub class: Class,
    pub outcome: Outcome,
}

/// The three classes every outcome is one of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Done,
    NothingDone,
    NotKnown,
}

/// What an action came to (ADR 0135 §4's table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It was carried out.
    Done {},
    /// The ask had timed out: the answer applies when the chat asks the same again.
    KeptForTheRetry {},
    /// Another answer was first, from the client `by` names.
    AnsweredElsewhere { by: String },
    /// What it names is no longer as it was shown. The ask is here as it is now, where it waits.
    Changed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<AskShown>>,
    },
    /// What it names is there no more.
    Gone {},
    /// It was made too long ago.
    TooOld {},
    /// This phone may not do it, or the home cannot.
    Refused { why: String },
    /// The home stopped while doing it: look before doing it again.
    NotKnown {},
    /// The home has no key it may take this phone's signature by, and why (1.10). A client before
    /// it is told [`Self::Refused`].
    NoApprovalKey { is: KeyIs, why: String },
}

/// What is wrong with the key a phone's action needs (1.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyIs {
    /// The home holds none for this phone.
    Missing,
    /// It signed with a key the home no longer takes, as another took its place.
    Retired,
    /// The old key's last day is over.
    PastItsDay,
}

impl Outcome {
    pub fn class(&self) -> Class {
        match self {
            Self::Done {} | Self::KeptForTheRetry {} => Class::Done,
            Self::NotKnown {} => Class::NotKnown,
            Self::AnsweredElsewhere { .. }
            | Self::Changed { .. }
            | Self::Gone {}
            | Self::TooOld {}
            | Self::Refused { .. }
            | Self::NoApprovalKey { .. } => Class::NothingDone,
        }
    }
}

impl From<Outcome> for Acted {
    fn from(outcome: Outcome) -> Self {
        Self {
            class: outcome.class(),
            outcome,
        }
    }
}

#[cfg(test)]
mod tests;
