// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What answers a held project's chats' quick questions in the home itself (#10617, ADR 0134):
//! the binary's, built on the core, as [`crate::Compose`] is, so this crate links none of it.
//!
//! **The home decides, and the window is its client.** A chat's hook asks whether anybody is at
//! it, which policy it runs under, what its project needs of the person, and which chats there
//! are. Each is asked of the project's [`Decider`] before it is handed to a window, so it is
//! answered the same with a window, with none, and while one comes back. What the decider does
//! not answer still goes to the window.
//!
//! **What it answers from is the home's own record** of its chats, which the window tells it
//! ([`Decider::told`]) and which only gets stricter by what the home hears itself. A chat it was
//! never told of is not one it answers for: a runner's chats are their desktop's.

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

/// Opens the decider of each project the host holds.
pub trait Decide: Send + Sync + 'static {
    /// The decider of `project`, which is at `path` on this machine: none where this host
    /// decides nothing, and every question goes to the window as before.
    fn open(&self, project: &str, path: &Path) -> Option<Arc<dyn Decider>>;
}

/// What a decider reads of the channel that asks it, only where the question needs it.
pub trait Asking {
    /// The board the channel keeps, whole, as the board says it.
    fn board(&self) -> Value;
    /// The hook connection it was asked on, numbered by the channel.
    fn connection(&self) -> u64;
    /// Whether whoever asked still waits for the answer.
    fn still_waits(&self) -> bool;
}

/// What a decider makes of a question.
#[derive(Debug, Clone, PartialEq)]
pub enum Decided {
    /// The answer, which no window is asked for.
    Answered(Value),
    /// The answer where no window is there. The home cannot check something a window may be able
    /// to, and answers as strictly as that asks.
    WithNoWindow(Value),
    /// The window's, as [`Self::NotMine`], and what it told is masked here from now on (#10619), for
    /// as long as this decider goes on, which began then, in milliseconds since 1970.
    KeptHere(u64),
    /// Not its question, or not a chat it knows: the window's.
    NotMine,
}

/// **A line that may hand its chat a value** ([`Decider::a_value_may_go`]), until this is dropped:
/// just before the line's answer goes back.
pub trait ValueLine: Send {
    /// It is about to be handed to every window there is now.
    fn handed_on(&self);
    /// Some of its answer is about to go back, and more is to come.
    fn answers_some(&self);
    /// No window took it: it handed nothing over.
    fn nobody_took_it(self: Box<Self>);
}

/// **What a decider may do to its own project's chats** (#2226), with a window there or none. Each call
/// names a program, never a chat's number, so it never reaches one started since. A program of
/// another project, and one that is no chat's, is not there.
///
/// Each may wait on the program and call back into the project's channel: with nothing held, and off the
/// host's runtime.
pub trait Hands: Send + Sync + 'static {
    /// The program that chat `number` runs now; none where it runs none here.
    fn program_of(&self, number: u32) -> Option<String>;
    /// Types `bytes`, purlis's own, into `program`, or says why they did not reach it.
    fn types(&self, program: &str, bytes: &[u8]) -> Result<(), String>;
    /// Ends `program`, as the person's own stop does, and returns once it has ended. Where the chat that
    /// asked for it was not told so (`told`), its end is told of as one nobody saw.
    fn ends(&self, program: &str, told: bool) -> Result<(), String>;
    /// Has `program` kept as it is now for the next host, with what the decider keeps of its stop
    /// ([`Decider::stop_to_keep`]), and returns once it is. Nothing where this host keeps none.
    fn keeps(&self, _program: &str) {}
    /// What the home holds moved: each window that holds the project asks for it. Returns at once.
    fn home_moved(&self) {}
}

/// What a chat's own start is refused with where nothing here knows whose chat it is.
pub const NOT_KNOWN_TO_START: &str =
    "this session host was not told of the chat that asks, so it starts none for it";

/// A held project's decider, while the host holds the project.
pub trait Decider: Send + Sync + 'static {
    /// What it may do to this project's chats. Given once, before it is asked anything.
    fn given_hands(&self, _hands: Arc<dyn Hands>) {}
    /// `_reads` answers the board the channel keeps, as [`Asking::board`] gives it, whenever it is
    /// asked. Given once, before it is asked anything.
    fn given_board(&self, _reads: Arc<dyn Fn() -> Value + Send + Sync>) {}
    /// `_reads` answers whether a permission ask of a chat waits in the channel for its answer. Given
    /// once, before it is asked anything.
    fn given_asks(&self, _reads: Arc<dyn Fn(u32) -> bool + Send + Sync>) {}
    /// Bytes are about to be typed into chat `number`, `whose` they are where the client said, as
    /// [`crate::Channel::typed`] is told.
    fn typed(&self, _number: u32, _whose: Option<purlis_session_protocol::session::Whose>) {}
    /// What it makes of `ask`, a chat's question as the hook channel reads it.
    fn decide(&self, ask: &Value, asking: &dyn Asking) -> Decided;
    /// What the home holds of open chat `number` (#10619); none for one it was not told of.
    fn chat(&self, _number: u32) -> Option<Value> {
        None
    }
    /// What the window on `link` tells of its chats, kept from now; answers what the home holds
    /// that the window should too, or why nothing was kept, in a sentence.
    fn told(&self, link: u64, facts: Value) -> Result<Value, String>;
    /// **`facts` came by `link`, which holds the project**, and [`Self::told`] is about to be given them
    /// once it has its turn: what the person pressed is noted before that, and before the end of a program
    /// that comes behind it. Returns at once.
    fn notes_presses(&self, _link: u64, _facts: &Value) {}
    /// `link` holds the project now. What a link that holds it no more told is not answered
    /// from while another holds it (#10773). Told under the host's hold ([`crate::Channel::link_takes`]).
    fn held_by(&self, link: u64);
    /// `link`, which held the project, holds it no more. Told as [`Self::held_by`] is.
    fn let_go_by(&self, link: u64);
    /// **Takes `part` of what the window on `link` masks** (#10619), as the core says it, or says why
    /// not, in a sentence that quotes none of it. The window's own machine's home alone takes any.
    fn takes_masks(&self, _link: u64, _part: &str) -> Result<(), String> {
        Err("this host takes no masks".to_owned())
    }
    /// **A chat's line that may hand it a value is about to go to a window** (#10619), told before it
    /// does. One that `only_waits` has the window do nothing before it answers. None where that
    /// changes nothing here.
    fn a_value_may_go(&self, _only_waits: bool) -> Option<Box<dyn ValueLine>> {
        None
    }
    /// No window took `value`, which chat `number` said that it read (#10619): none was there, or the
    /// one that was did not say that it keeps it. Told before the line is answered.
    fn no_window_took_the_value(&self, _number: u32, _value: &str) {}
    /// **Part `at` of the list `list` of what this home alone masks** (#10619), for the window on
    /// `link`, as the core says it, or why it is given none. Never logged.
    fn gives_masks(&self, _link: u64, _list: &str, _at: usize) -> Result<String, String> {
        Err("this host has no masks to give".to_owned())
    }
    /// Chat `number`'s program starts, before a line of it is read.
    fn starts(&self, _number: u32) {}
    /// The channel admitted `line` of chat `number`.
    fn heard(&self, number: u32, line: &Value);
    /// Chat `number` moved on the board.
    fn moved(&self, number: u32);
    /// Chat `number`'s program ended.
    fn ended(&self, number: u32);
    /// Chat `number`'s program ended while no window held the project, and its end is kept already. `board`
    /// is the board the channel keeps, as [`Asking::board`] gives it.
    fn ended_with_no_window(&self, _number: u32, _board: Value) {}
    /// Chat `number` is closed: nothing of it is kept.
    fn closed(&self, number: u32);
    /// **Why chat `number` may start no chat** (#2226), in a sentence: it, or one it is below, is being
    /// stopped, or whose chat it is is not known here. None where it may. Asked with nothing held.
    fn starts_nothing(&self, _number: u32) -> Option<String> {
        Some(NOT_KNOWN_TO_START.to_owned())
    }
    /// **This host started `program`, chat `number`, for chat `asker`**, which could start one as it was
    /// asked ([`Self::starts_nothing`]). Why it ends at once, in a sentence, where `asker`, or one it is
    /// below, came under a stop meanwhile; none where it stays, and then a stop of `asker` that a window
    /// presses before it knows of this chat ends it too. Asked with nothing held.
    fn started_for(&self, _asker: u32, _number: u32, _program: &str) -> Option<String> {
        Some(NOT_KNOWN_TO_START.to_owned())
    }
    /// What the next host's decider needs to go on with the stop of chat `number`, kept with the rest of
    /// the chat, in memory alone; none where it is not being stopped here. Asked with nothing of the
    /// decider's held.
    fn stop_to_keep(&self, _number: u32) -> Option<Value> {
        None
    }
    /// Chat `number` ran on from the last host, whose decider kept `kept` of its stop
    /// ([`Self::stop_to_keep`]).
    fn takes_a_stop_over(&self, _number: u32, _kept: &Value) {}
    /// No window holds the project now.
    fn no_window(&self);
}

/// A host whose binary decides nothing: every question goes to the window.
pub struct DecidesNothing;

impl Decide for DecidesNothing {
    fn open(&self, _project: &str, _path: &Path) -> Option<Arc<dyn Decider>> {
        None
    }
}
