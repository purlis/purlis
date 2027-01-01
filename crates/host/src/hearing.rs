// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What hears a held project's chats' hooks (#2000): the binary's, built on the core, as
//! [`crate::Compose`] is, so this crate links none of it.
//!
//! **The host owns each held project's hook channel.** As it first holds a project it opens the
//! project's channel ([`Hear::open`]): the socket the project's chats' hooks write to, and the
//! chats' tokens it checks each line against. As it starts a chat it issues the chat its token
//! and names the socket in the chat's start ([`Channel::report_to`]), records the chat's program
//! once it runs ([`Channel::bind`]), and lets both go as the program ends or the chat is closed.
//! The token goes from the channel into the chat's environment and nowhere else.
//!
//! **What a line moves is the window's to decide.** Each line the channel admits is handed on
//! ([`HandOn`]) and pushed to the links that hold the project, the window's, which reply with
//! what the window answered ([`Channel::replied`]).
//!
//! **The board is kept here** (#2194). The channel keeps the project's board: the window tells
//! it each move it makes on its own copy ([`Channel::moved`]), and reads it whole as it holds
//! the project ([`Channel::board`]). While no window holds the project, the channel moves the
//! board itself by the lines it admits, and the host tells it of a program that ends
//! ([`Channel::ended_with_no_window`]), so a window that comes back reads every chat as the
//! host kept it.

use std::path::Path;
use std::sync::Arc;

use purlis_session_protocol::session::{
    Answer, Exit, PromptHolds, PromptKey, Refusal, Reporting, Whose,
};

/// Hands line `id`, as JSON, on to whoever holds the project: `false` when nobody is there to
/// hear it.
pub type HandOn = Arc<dyn Fn(u64, serde_json::Value) -> bool + Send + Sync + 'static>;

/// Tells the host that the asks a channel holds moved ([`Channel::asks_moved_tells`]).
pub type AsksMoved = Arc<dyn Fn() + Send + Sync + 'static>;

/// Opens a held project's hook channel.
pub trait Hear: Send + Sync + 'static {
    /// Opens the hook channel of `project`, which is at `path` on this machine, handing each
    /// line it admits on through `hand_on`: none where this host hears no hooks, or why it
    /// cannot, in a sentence. The channel listens until it is dropped.
    fn open(
        &self,
        project: &str,
        path: &Path,
        hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String>;

    /// **Each of `left`, of the project at `path`, the last host left running and this one is about
    /// to take back** (#10269): told before the project's channel is opened, which then hears
    /// each from its first line, with the token it was given and from the process it is. A
    /// hearer that hears no hooks ignores it. One that is not taken back after all is forgotten
    /// ([`Channel::forget`]).
    fn left_running(&self, _path: &Path, _left: &[RunsOn<'_>]) {}

    /// **Who holds the machine's build slots, and who waits** (#9561): every build the pool its
    /// channels share holds or keeps waiting, each named by the project its channel was opened
    /// for. None where this host keeps no build slots.
    fn build_slots(&self) -> Option<purlis_session_protocol::session::BuildSlots> {
        None
    }
}

/// **A chat that runs on from the last host** (#10269).
#[derive(Debug, Clone, Copy)]
pub struct RunsOn<'a> {
    /// As the last host started it.
    pub started: &'a crate::Started,
    /// The run it is in now.
    pub run: Option<&'a str>,
    /// Its hook token, where it was given one.
    pub token: Option<&'a str>,
    /// The folder it works in.
    pub folder: Option<&'a Path>,
    pub process: u32,
    /// What its prompt was known to hold as the last host stopped, where it was (#10601).
    pub prompt: Option<&'a HandedPrompt>,
    /// Its prompt key, for a harness's chat.
    pub prompt_key: Option<&'a PromptKey>,
}

/// Who is told of the next line heard of a chat ([`Channel::prompt_to_keep`]).
pub type WhenHeard = Box<dyn FnOnce() + Send>;

/// **What a chat's prompt is known to hold, for the next host** (#10601): said only as a host stops
/// to be started again ([`Channel::prompt_to_keep`]). Never the words, nor how many.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HandedPrompt {
    pub holds: PromptHolds,
    /// The harness the chat runs, as its environment names it: its prompt is followed by that.
    pub harness: String,
}

/// Not what it holds: it is in no log.
impl std::fmt::Debug for HandedPrompt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HandedPrompt(..)")
    }
}

/// **How a chat starts in a branch folder this host made for it** (#9608, #9923): what its
/// channel needs to commit and update there for it.
#[derive(Debug, Clone, Copy)]
pub struct InABranchFolder<'a> {
    /// The app's number for the chat.
    pub number: u32,
    /// The branch folder it stands in.
    pub folder: &'a Path,
    /// The persona it runs as, and its stable id.
    pub persona: Option<&'a str>,
    pub chat: Option<&'a str>,
    /// What its program is started with, which holds the forge route its start wired, if any.
    pub env: &'a [(std::ffi::OsString, std::ffi::OsString)],
    /// The person's commit name and email its start carried.
    pub name: Option<&'a str>,
    pub email: Option<&'a str>,
    /// Whether this host runs it sandboxed, as it applies the sandbox to what it starts.
    pub sandboxed: bool,
}

/// A held project's hook channel, while the host holds the project.
pub trait Channel: Send + Sync + 'static {
    /// Where chat `number`'s hooks report, and a fresh token for it, replacing any it had: what
    /// its start is composed with.
    fn report_to(&self, number: u32) -> Result<Reporting, String>;
    /// The run chat `number` is in now, where this channel knows: a `/clear` begins another.
    fn run_of(&self, _number: u32) -> Option<String> {
        None
    }
    /// Chat `number`'s program is process `pid`: its lines are read from it, and from what runs
    /// inside it, and from nothing else.
    fn bind(&self, number: u32, pid: u32);
    /// Chat `number` is about to be started with `env`, before [`Self::bind`]: this channel reads
    /// there what it needs to know of its prompt (#10601).
    fn starts_with(&self, _number: u32, _env: &[(std::ffi::OsString, std::ffi::OsString)]) {}
    /// Chat `number`'s program `pid` ended: its token and its program are forgotten.
    fn ended(&self, number: u32, pid: u32);
    /// Chat `number` is closed: a line for it is not read from now on.
    fn forget(&self, number: u32);
    /// **Chat `number`, said to run on from the last host ([`Hear::left_running`]), did not**
    /// (#10269): it ended with that host. A line for it is not read from now on, and what it
    /// recorded of its turns stays, as it does for any chat that ended and was not closed.
    fn did_not_run_on(&self, _number: u32) {}
    /// **A chat that did not run on ([`Self::did_not_run_on`]) is closed** (#10514): what it
    /// recorded of its turns goes with it, as at [`Self::forget`]. `chat` is its id, and `folder`
    /// where it worked, which this channel was never told or has forgotten.
    fn closed_after_its_host(&self, _number: u32, _chat: &str, _folder: &Path) {}
    /// Whether chat `number` has said that its session is over for good, in the run it is in:
    /// asked as its program ends, before [`Self::ended`], where its exit code is lost (#10514).
    fn session_is_over(&self, _number: u32) -> bool {
        false
    }
    /// **What the binary holds of chat `number` that the next host's needs** to run its secrets'
    /// tools as this one does (#10464): the host keeps it with the rest of the chat, in memory
    /// alone, reads nothing in it, and hands it to [`Self::takes_back`]. None where it holds none.
    fn to_keep(&self, _number: u32) -> Option<serde_json::Value> {
        None
    }
    /// **Chat `number` is this host's now** (#10464), its confinement standing again: `kept` is
    /// what [`Self::to_keep`] answered the last host, and `live` reads that confinement as it is.
    /// One whose `kept` cannot be used whole is held as if there were none.
    fn takes_back(&self, _number: u32, _kept: &serde_json::Value, _live: Option<crate::ReachOf>) {}
    /// What the next host needs to go on with the stop of chat `number`
    /// ([`crate::Decider::stop_to_keep`]).
    fn stop_to_keep(&self, _number: u32) -> Option<serde_json::Value> {
        None
    }
    /// Chat `number` ran on from the last host, which kept `kept` of its stop.
    fn takes_a_stop_over(&self, _number: u32, _kept: &serde_json::Value) {}
    /// **A chat starts in a branch folder this host made for it** (#9608, #9923): its commits
    /// and its branch folder's updates are made here, not asked of the window. A channel that
    /// makes none ignores it.
    fn commits_in(&self, _starts: &InABranchFolder<'_>) {}
    /// **`bytes` are about to be typed into chat `number`** (#10601), and `whose` they are,
    /// where the client said: told before its program reads them, so before any hook they set
    /// off. A channel that follows no prompt ignores it.
    fn typed(&self, _number: u32, _whose: Option<Whose>, _bytes: &[u8]) {}
    /// What [`Self::typed`] told of chat `number` last did not reach its program.
    fn not_typed(&self, _number: u32) {}
    /// What chat `number`'s prompt holds, by what [`Self::typed`] told of it (#10601). A channel
    /// that follows no prompt can't say.
    fn prompt_holds(&self, _number: u32) -> PromptHolds {
        PromptHolds::NotKnown
    }
    /// **What chat `number`'s prompt is known to hold, for the next host** (#10601), asked once
    /// nothing more is typed into it here. None where that is not known, or could change with no key
    /// typed. The next host's channel is told it at [`Hear::left_running`].
    ///
    /// **`heard` is called once, as anything is heard of the chat after this**, before whoever said
    /// it is answered: the next host never hears that line, so the answer here holds no more.
    fn prompt_to_keep(&self, _number: u32, _heard: WhenHeard) -> Option<HandedPrompt> {
        None
    }
    /// What the window replied to line `id`.
    fn replied(&self, id: u64, reply: serde_json::Value);
    /// The window made `moved` of chat `number` on its board: the board this channel keeps
    /// makes it too, after every move told before it. A channel that keeps no board ignores it.
    fn moved(&self, _number: u32, _moved: serde_json::Value) {}
    /// The board this channel keeps, whole, as the board says it: `null` where it keeps none,
    /// or why it cannot be handed over whole, in a sentence: one larger than an answer carries
    /// (#2006).
    fn board(&self) -> Result<serde_json::Value, String> {
        Ok(serde_json::Value::Null)
    }
    /// Chat `number`'s program ended, `exit`, while no window held the project: the board this
    /// channel keeps says so, as the window says it when it is there.
    fn ended_with_no_window(&self, _number: u32, _exit: &Exit) {}
    /// No window holds the project now: its last link ended (#2006). A line handed on that
    /// waits for that window's reply is let go of, and heard by the board this channel keeps.
    fn no_window(&self) {}
    /// **`link` holds the project now** (#10009), told each time one does, outside the host's
    /// hold: what the channel kept for a window while none held it is handed on to it now. A
    /// channel that keeps nothing for a window ignores it.
    fn window_holds(&self, _link: u64) {}
    /// **`link` takes the project** (#10619), told under the host's hold and before any line is
    /// handed to it, so its [`crate::Decider`] never learns late who a line went to. It returns at
    /// once, and calls nothing of the host.
    fn link_takes(&self, _link: u64) {}
    /// `link` holds the project no more, told as [`Self::link_takes`] is.
    fn link_leaves(&self, _link: u64) {}
    /// **`link` holds the project no more** (#10773), told outside the host's hold: another may
    /// still. Where none does, [`Self::no_window`] is told after it.
    fn link_let_go(&self, _link: u64) {}
    /// **Which processes are windows this host links now**: `is_one` answers for a pid each time
    /// it is asked, and never once the host has gone. Told once, as the channel is opened. A
    /// channel that hands a window nothing over a socket of the window's own ignores it.
    fn windows_linked(&self, _is_one: Arc<dyn Fn(u32) -> bool + Send + Sync + 'static>) {}
    /// **What answers this project's chats' quick questions in the home** (#10617): asked before
    /// a window is. Given once, as the channel is opened. A channel given none, or that asks
    /// none, hands every question to the window.
    fn decides_with(&self, _decider: Arc<dyn crate::Decider>) {}
    /// Why chat `_number` may start no chat ([`crate::Decider::starts_nothing`]). A channel that knows
    /// nothing of its chats lets none start one.
    fn starts_nothing(&self, _number: u32) -> Option<String> {
        Some(crate::NOT_KNOWN_TO_START.to_owned())
    }
    /// This host started `_program`, chat `_number`, for chat `_asker`: why it ends at once, where it does
    /// ([`crate::Decider::started_for`]).
    fn started_for(&self, _asker: u32, _number: u32, _program: &str) -> Option<String> {
        Some(crate::NOT_KNOWN_TO_START.to_owned())
    }
    /// The window on `link` is about to tell `_facts` ([`crate::Decider::notes_presses`]).
    fn home_notes(&self, _link: u64, _facts: &serde_json::Value) {}
    /// The window on `link` told `facts` of this project's chats, for its decider (1.130):
    /// answers what the home holds that the window should too, `null` where nothing decides here, or why
    /// nothing was kept, in a sentence.
    fn home_told(
        &self,
        _link: u64,
        _facts: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        Ok(serde_json::Value::Null)
    }
    /// **The asks this channel holds itself** (#10619, ADR 0134): its project's home raises them,
    /// whether a window holds the project or none does. Each as a client is shown it, masked. A
    /// channel that raises none holds none, and the asks of its project are the window's to give.
    fn asks(&self) -> Vec<purlis_session_protocol::asks::AskShown> {
        Vec::new()
    }
    /// `moved` is called each time [`Self::asks`] may answer otherwise, from any thread and with
    /// nothing of the channel's locked. Given once, as the channel is opened.
    fn asks_moved_tells(&self, _moved: AsksMoved) {}
    /// **Carries out `answer`, the first the host took to an ask of [`Self::asks`]**, on the hook
    /// that waits for it. It blocks, so the host calls it off its runtime.
    fn answer_ask(
        &self,
        _answer: &purlis_session_protocol::asks::AnswerToCarry,
    ) -> purlis_session_protocol::asks::AskOutcome {
        purlis_session_protocol::asks::AskOutcome::Gone {}
    }
    /// **The window on `link` gives its project's home `part` of what it masks** (#10619), as the
    /// core says it, or why it was not taken, in a sentence that quotes none of it.
    fn home_takes_masks(&self, _link: u64, _part: &str) -> Result<(), String> {
        Err("this host takes no masks".to_owned())
    }
    /// **Part `at` of the list `list` of what the project's home alone masks** (#10619), for the
    /// window on `link`, or why it is given none, in a sentence that quotes none of it.
    fn home_gives_masks(&self, _link: u64, _list: &str, _at: usize) -> Result<String, String> {
        Err("this host has no masks to give".to_owned())
    }
    /// **Undo `turn`** (1.78, #5427): its files put back under this channel's idle check of the
    /// chats it hears, answered [`Answer::TurnUndone`] or [`Answer::UndoWaits`]. A channel that
    /// records no turns refuses it.
    fn undo_turn(&self, _turn: &TurnToUndo) -> Result<Answer, Refusal> {
        Err(crate::hosting::records_no_turns())
    }
    /// **How many turns chat `number` has begun**, by its own hooks, since this channel was
    /// opened or the number was last let go of (#9764): what a phone's message names as the last
    /// turn it saw. None where the channel counts none.
    fn turns_begun(&self, _number: u32) -> Option<u64> {
        None
    }
}

/// **A turn a window asks the host to undo** (1.78, #5427): turn `number` of chat `chat`, in
/// `workspace`'s clone `repo`, or its branch folder `piece`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnToUndo {
    pub workspace: String,
    pub repo: String,
    pub piece: Option<String>,
    pub chat: String,
    pub number: u32,
}

/// A host whose binary hears no hooks: a held project has no channel, and a chat's start keeps
/// what its launch says of where it reports.
pub struct HearsNothing;

impl Hear for HearsNothing {
    fn open(
        &self,
        _project: &str,
        _path: &Path,
        _hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(None)
    }
}
