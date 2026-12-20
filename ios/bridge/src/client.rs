// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A paired phone's client of its home, as Swift drives it** (#9912; ADR 0135, ADR 0136 §3 and
//! §6). Swift holds each connection, with Apple's Network framework, and the keys; this holds
//! everything said on it and what outlives one connection: what the home last showed, the cursor
//! to follow it from, and every action that has no outcome yet.
//!
//! - **It reads a snapshot and follows changes** (ADR 0135 §2 and §3): the view is the home's
//!   snapshot with each change applied, handed to Swift whole each time it moves, so the page
//!   never merges anything. A new link follows from the cursor, and a new snapshot replaces what
//!   was held.
//! - **An action is made here from the view, never from the page** (ADR 0136 §6): the page names
//!   what it acts on, and this looks it up in what the home sent. So the words the phone's unlock
//!   is asked for, and the bytes the signing key signs, are the home's, and nothing a page shows
//!   can change them.
//! - **An action is sent once and kept until its outcome comes** (ADR 0135 §4 and §6), under the
//!   id made for it, and sent again with that id on each new link, once the home has had the
//!   settle time to show the link what it acts on. An action with no outcome after five minutes
//!   is dropped, linked or not: an Allow as ADR 0135 §4 asks, and every other kind the same, so
//!   the page never waits longer on one.
//! - **A link that hears nothing for 30 seconds is taken as gone**: the home pings every 10.
//! - **A chat's report and changes are read one at a time** (#10076), of the chat and in the run
//!   the home last showed, and answered in the page's own shape (`Read` in `app/src/phone`). A
//!   read is never sent again: one the home did not answer on its link, or within
//!   [`READ_WAITS`], is answered with none, and the page offers Try again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use purlis_client_protocol::{
    self as protocol, Act, Acted, Cursor, Doing, Follow, FromClient, FromHome, Moved, Outcome,
    ReadOf, ReadShown, Reading, Reads, Snapshot, signed,
};
use zeroize::Zeroizing;

use crate::link::Broke;
use crate::pairing::hex;
use crate::phone_link::{Heard, PhoneLink};
use crate::websocket::{self, Messages, Upgrade};
use crate::BridgeError;

/// The home's words when it refuses a key no phone record holds (`purlis-host`'s `phones`).
const NO_LONGER_PAIRED: &str = "this phone is no longer paired with this computer";

/// How long a link may hear nothing before it is taken as gone: the home's own deadline.
const SILENT_FOR: Duration = Duration::from_secs(30);

/// How long after a link's first view an action waiting is sent again: past the home's settle
/// time, so an Allow it holds is not refused as pressed too soon.
const RESENT_AFTER: Duration = Duration::from_secs(2);

/// How long an action waits for its outcome before the phone drops it: an Allow's limit (ADR 0135
/// §4), which the phone keeps for every kind.
const DROPPED_AFTER: Duration = Duration::from_secs(5 * 60);

/// How long a read waits for its answer: past the 20 seconds the home gives its window to make
/// it.
const READ_WAITS: Duration = Duration::from_secs(30);

/// The most characters of the home's words the unlock is asked for with.
const MOST_REASON_CHARS: usize = 150;

/// The client protocol's magic, and the most bytes of its hello's answer.
const MAGIC: &[u8; 8] = protocol::MAGIC;
const MOST_HELLO_BYTES: usize = 4096;

/// The most bytes one frame from the home is (`purlis-host`'s `serving`).
const MOST_HOME_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// What to send, and what happened, after a call.
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct ClientStep {
    pub send: Vec<u8>,
    pub events: Vec<ClientEvent>,
}

/// What happened, in order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ClientEvent {
    /// The handshake completed: the device key signs `bytes`, with no unlock, and Swift calls
    /// `prove` with the signature.
    Sign { bytes: Vec<u8> },
    /// The home let the link in and sent what it holds: the computer is reached.
    Linked,
    /// What the home shows now, as the protocol's snapshot in JSON.
    Shown { snapshot: String },
    /// What the action `action` came to, as the protocol's outcome in JSON.
    Acted { action: String, acted: String },
    /// What the read `read` came to, as the page's `Read` in JSON, or none where the computer
    /// did not answer it, or said the chat or its run is gone, or refused it.
    Read { read: u64, answer: Option<String> },
    /// The link ended, and why. Nothing more is read of it.
    Ended { why: LinkEnded },
}

/// Why a link ended.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LinkEnded {
    /// The home holds no record of this phone: it was removed there.
    NoLongerPaired,
    /// The home did not take the phone's first message: its link key is not the one pinned.
    NotThisComputer,
    /// The home speaks no version of the client protocol this app does.
    Outdated,
    /// The home said why, in `said`.
    Refused { said: String },
    /// The other end does not speak this link, or broke its rules.
    NotUnderstood,
    /// The connection ended.
    WentAway,
    /// Nothing came for longer than the home's own deadline.
    Silent,
}

/// **A read asked for**: its id, which its answer comes under, and what to send.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Asked {
    pub read: u64,
    pub step: ClientStep,
}

/// **An action made, waiting for its signature where it needs one.**
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Prepared {
    /// Its id, the same for every retry.
    pub action: String,
    /// Whether it needs the phone's unlock: then the signing key signs `signs`.
    pub needs_unlock: bool,
    pub signs: Vec<u8>,
    /// What the unlock is asked for, in the home's own words.
    pub reason: String,
}

/// **What making an action came to**: the action, or a word for why none was made, which the
/// page has words for (`nothing_shown`, `no_device`, `gone`, `changed`, `not_offered`,
/// `unsigned`, `unknown`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Made {
    pub prepared: Option<Prepared>,
    pub refused: Option<String>,
}

/// Why an action was not made: nothing was sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotMade {
    #[error("nothing has been read of the computer yet")]
    NothingShown,
    #[error("this phone does not know its own name on the computer")]
    NoDevice,
    #[error("what it names is no longer there")]
    Gone,
    #[error("what it names is no longer as it was shown")]
    Changed,
    #[error("this phone does not make that action")]
    NotOffered,
    #[error("the action needs the phone's unlock")]
    Unsigned,
    #[error("no action was made under that id")]
    Unknown,
}

impl NotMade {
    /// The word the page is told.
    fn word(&self) -> &'static str {
        match self {
            Self::NothingShown => "nothing_shown",
            Self::NoDevice => "no_device",
            Self::Gone => "gone",
            Self::Changed => "changed",
            Self::NotOffered => "not_offered",
            Self::Unsigned => "unsigned",
            Self::Unknown => "unknown",
        }
    }
}

enum Stage {
    Upgrading(Upgrade),
    Open(Messages),
}

/// The client protocol inside one link.
enum Inside {
    /// Its hello is sent, and its answer not read.
    Hello,
    /// Its frames.
    Frames,
}

/// One connection, from its upgrade to its end.
struct Connection {
    /// Counts the connections, so a read sent on one is not taken as answered on another.
    serial: u64,
    /// The minor version of the client protocol the home agreed to.
    minor: u16,
    stage: Stage,
    link: PhoneLink,
    inside: Inside,
    read: Vec<u8>,
    heard_at: Instant,
    /// When its first view came, once it has.
    viewed_at: Option<Instant>,
    next: u64,
    /// Which action each id sent on it is.
    sent: HashMap<u64, String>,
}

/// An action sent, or to be sent, until its outcome comes.
struct Pending {
    act: Act,
    made_at: Instant,
    /// Whether it went on the link open now.
    sent: bool,
}

/// A read sent, until its answer comes.
struct Waiting {
    read: u64,
    /// The connection it went on, and its id there.
    link: u64,
    id: u64,
    what: Reads,
    asked_at: Instant,
}

struct State {
    connection: Option<Connection>,
    /// How many connections were made.
    links: u64,
    view: Option<Snapshot>,
    prepared: HashMap<String, (Act, bool)>,
    pending: Vec<Pending>,
    /// How many reads were asked for.
    asked: u64,
    reading: Vec<Waiting>,
}

/// **This phone's client of one home.**
#[derive(uniffi::Object)]
pub struct Client {
    home: String,
    home_key: [u8; 32],
    at: String,
    device: Option<String>,
    state: Mutex<State>,
}

#[uniffi::export]
impl Client {
    /// A client of the home `home`, whose public link key is `home_key`, at `address` and
    /// `port`. `device` is this phone's device id there, where it heard one.
    #[uniffi::constructor]
    pub fn new(
        home: String,
        home_key: Vec<u8>,
        address: String,
        port: u16,
        device: Option<String>,
    ) -> Result<Arc<Self>, BridgeError> {
        let home_key: [u8; 32] = home_key
            .as_slice()
            .try_into()
            .map_err(|_| BridgeError::NotALinkKey)?;
        let at = address
            .parse::<std::net::IpAddr>()
            .map(|address| std::net::SocketAddr::new(address, port).to_string())
            .unwrap_or_else(|_| format!("{address}:{port}"));
        Ok(Arc::new(Self {
            home,
            home_key,
            at,
            device,
            state: Mutex::new(State {
                connection: None,
                links: 0,
                view: None,
                prepared: HashMap::new(),
                pending: Vec::new(),
                asked: 0,
                reading: Vec::new(),
            }),
        }))
    }

    /// **A new connection**, as the holder of the link key `link_key`: the first bytes to send.
    /// One open before ends.
    pub fn connect(&self, link_key: Vec<u8>) -> Result<Vec<u8>, BridgeError> {
        let private: [u8; 32] = link_key
            .as_slice()
            .try_into()
            .map_err(|_| BridgeError::NotALinkKey)?;
        let (upgrade, request) =
            Upgrade::asked(&self.at, websocket::PHONE).map_err(|_| BridgeError::NoRandomness)?;
        let mut state = self.state();
        state.links += 1;
        state.connection = Some(Connection {
            serial: state.links,
            minor: 0,
            stage: Stage::Upgrading(upgrade),
            link: PhoneLink::new(&self.home, self.home_key, Zeroizing::new(private)),
            inside: Inside::Hello,
            read: Vec::new(),
            heard_at: Instant::now(),
            viewed_at: None,
            next: 0,
            sent: HashMap::new(),
        });
        for pending in &mut state.pending {
            pending.sent = false;
        }
        Ok(request)
    }

    /// Takes in `bytes` read from the connection.
    pub fn heard(&self, bytes: Vec<u8>) -> ClientStep {
        self.heard_at(&bytes, Instant::now())
    }

    /// The device key's `signature` over what `Sign` gave: what to send.
    pub fn prove(&self, signature: Vec<u8>) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        let proved = state
            .connection
            .as_mut()
            .ok_or(Broke::NotUnderstood)
            .and_then(|connection| connection.link.prove(&signature))
            .and_then(|sealed| Messages::message(&sealed).map_err(|_| Broke::NotUnderstood));
        match proved {
            Ok(message) => step.send = message,
            Err(_) => state.end(&mut step, LinkEnded::NotUnderstood),
        }
        step
    }

    /// Why the link ended, where the connection closed under it. Nothing more is read of it.
    pub fn closed(&self) -> LinkEnded {
        let mut state = self.state();
        let first = state
            .connection
            .take()
            .is_some_and(|connection| connection.link.at_the_first_message());
        if first {
            LinkEnded::NotThisComputer
        } else {
            LinkEnded::WentAway
        }
    }

    /// What time asks for, called every second or so, linked or not: a silent link ends, an
    /// action kept too long is dropped, and what waits is sent again once the home has shown the link what it acts on.
    pub fn tick(&self) -> ClientStep {
        self.tick_at(Instant::now())
    }

    /// Whether the home let the link in and sent what it holds.
    pub fn reached(&self) -> bool {
        self.state()
            .connection
            .as_ref()
            .is_some_and(|connection| connection.viewed_at.is_some())
    }

    /// What the home last showed, as the protocol's snapshot in JSON, where it has shown any.
    pub fn shown(&self) -> Option<String> {
        self.state().shown()
    }

    /// **Makes the action the page names** (the protocol's `Doing`, in JSON), from what the
    /// home showed. Nothing is sent until `act`.
    pub fn prepare(&self, doing: String) -> Made {
        match self.make(&doing) {
            Ok(prepared) => Made {
                prepared: Some(prepared),
                refused: None,
            },
            Err(why) => Made {
                prepared: None,
                refused: Some(why.word().to_owned()),
            },
        }
    }

    /// **Sends the action `action` made**, with the signing key's `signature` (DER) where it
    /// needs one, now if the link is open and else on the next. One that cannot go is answered
    /// at once as refused, under its id.
    pub fn act(&self, action: String, signature: Option<Vec<u8>>) -> ClientStep {
        self.send(action.clone(), signature).unwrap_or_else(|why| ClientStep {
            send: Vec::new(),
            events: vec![acted(
                &action,
                Outcome::Refused {
                    why: why.to_string(),
                },
            )],
        })
    }

    /// Forgets the action `action`, made and not sent: its unlock was declined.
    pub fn forget(&self, action: String) {
        self.state().prepared.remove(&action);
    }

    /// **Reads `what` (`report` or `changes`) of the chat `chat`**, in the run the home last
    /// showed it in. Its answer comes as `Read` under the id given, in this step or a later one.
    pub fn read(&self, chat: String, what: String) -> Asked {
        self.read_at(&chat, &what, Instant::now())
    }
}

impl Client {
    pub(crate) fn make(&self, doing: &str) -> Result<Prepared, NotMade> {
        let doing: Doing = serde_json::from_str(doing).map_err(|_| NotMade::NotOffered)?;
        let device = self.device.clone().ok_or(NotMade::NoDevice)?;
        let mut state = self.state();
        let view = state.view.as_ref().ok_or(NotMade::NothingShown)?;
        let (allows, reason) = judged(view, &doing)?;
        let act = Act {
            action: ulid().ok_or(NotMade::NotOffered)?,
            store: view.store.clone(),
            device,
            seen_at: view.now,
            doing,
            signature: None,
        };
        let needs_unlock = act.doing.needs_the_unlock(allows);
        let signs = if needs_unlock {
            signed::bytes(&self.home, &act)
        } else {
            Vec::new()
        };
        let prepared = Prepared {
            action: act.action.clone(),
            needs_unlock,
            signs,
            reason,
        };
        state.prepared.insert(act.action.clone(), (act, allows));
        Ok(prepared)
    }

    pub(crate) fn send(
        &self,
        action: String,
        signature: Option<Vec<u8>>,
    ) -> Result<ClientStep, NotMade> {
        let mut state = self.state();
        let (mut act, allows) = state.prepared.remove(&action).ok_or(NotMade::Unknown)?;
        if act.doing.needs_the_unlock(allows) {
            let signature = signature.ok_or(NotMade::Unsigned)?;
            act.signature = Some(hex(&signature));
        }
        state.pending.push(Pending {
            act,
            made_at: Instant::now(),
            sent: false,
        });
        let mut step = ClientStep::default();
        state.send_waiting(&mut step, false);
        Ok(step)
    }

    pub(crate) fn read_at(&self, chat: &str, what: &str, now: Instant) -> Asked {
        let mut state = self.state();
        state.asked += 1;
        let read = state.asked;
        let mut step = ClientStep::default();
        if let Err(answer) = state.ask_read(read, chat, what, now, &mut step) {
            step.events.push(ClientEvent::Read { read, answer });
        }
        Asked { read, step }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn heard_at(&self, bytes: &[u8], now: Instant) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        if let Err(why) = state.went_on(bytes, now, &self.home, &mut step) {
            state.end(&mut step, why);
        }
        step
    }

    pub(crate) fn tick_at(&self, now: Instant) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        let silent = state
            .connection
            .as_ref()
            .is_some_and(|connection| now.duration_since(connection.heard_at) >= SILENT_FOR);
        if silent {
            state.end(&mut step, LinkEnded::Silent);
        }
        let link = state
            .connection
            .as_ref()
            .map(|connection| connection.serial);
        let mut unanswered = Vec::new();
        state.reading.retain(|waiting| {
            let waits =
                Some(waiting.link) == link && now.duration_since(waiting.asked_at) < READ_WAITS;
            if !waits {
                unanswered.push(waiting.read);
            }
            waits
        });
        for read in unanswered {
            step.events.push(ClientEvent::Read { read, answer: None });
        }
        let mut dropped = Vec::new();
        state.pending.retain(|pending| {
            let old = now.duration_since(pending.made_at) >= DROPPED_AFTER;
            if old {
                dropped.push(pending.act.action.clone());
            }
            !old
        });
        for action in dropped {
            step.events.push(acted(&action, Outcome::TooOld {}));
        }
        let settled = state
            .connection
            .as_ref()
            .and_then(|connection| connection.viewed_at)
            .is_some_and(|viewed| now.duration_since(viewed) >= RESENT_AFTER);
        state.send_waiting(&mut step, settled);
        step
    }

    /// Ages an action made, for a test of the five minutes.
    #[cfg(test)]
    pub(crate) fn age_pending(&self, by: Duration) {
        for pending in &mut self.state().pending {
            pending.made_at -= by;
        }
    }
}

impl State {
    fn shown(&self) -> Option<String> {
        self.view
            .as_ref()
            .and_then(|view| serde_json::to_string(view).ok())
    }

    /// **Sends the read `read`** of `what` of `chat`, or the answer it has at once: none where
    /// nothing names the chat or the link is not open, and that it is read on the computer where
    /// the home sends no reads or the chat has no run to read in.
    fn ask_read(
        &mut self,
        read: u64,
        chat: &str,
        what: &str,
        now: Instant,
        step: &mut ClientStep,
    ) -> Result<(), Option<String>> {
        let what = serde_json::Value::String(what.to_owned());
        let what: Reads = serde_json::from_value(what).map_err(|_| None::<String>)?;
        let shown = self
            .view
            .as_ref()
            .and_then(|view| view.chats.iter().find(|one| one.chat == chat))
            .ok_or(None::<String>)?;
        let run = shown.run.clone().ok_or_else(open_on_your_computer)?;
        let connection = self
            .connection
            .as_mut()
            .filter(|connection| connection.viewed_at.is_some())
            .ok_or(None::<String>)?;
        if (protocol::VERSION.0, connection.minor) < protocol::READS {
            return Err(open_on_your_computer());
        }
        connection.next += 1;
        let (link, id) = (connection.serial, connection.next);
        let read_of = ReadOf {
            chat: chat.to_owned(),
            run,
            what,
        };
        let frame =
            framed_u32(&FromClient::Read { id, read: read_of }).map_err(|_| None::<String>)?;
        if self.say_inside(&frame, step).is_err() {
            self.end(step, LinkEnded::NotUnderstood);
            return Err(None);
        }
        self.reading.push(Waiting {
            read,
            link,
            id,
            what,
            asked_at: now,
        });
        Ok(())
    }

    /// Ends the link open now, saying why.
    fn end(&mut self, step: &mut ClientStep, why: LinkEnded) {
        if self.connection.take().is_some() {
            step.events.push(ClientEvent::Ended { why });
        }
    }

    fn went_on(
        &mut self,
        bytes: &[u8],
        now: Instant,
        home: &str,
        step: &mut ClientStep,
    ) -> Result<(), LinkEnded> {
        let Some(connection) = self.connection.as_mut() else {
            return Ok(());
        };
        connection.heard_at = now;
        let carried = match &mut connection.stage {
            Stage::Upgrading(upgrade) => {
                let Some(answered) = upgrade.heard(bytes) else {
                    return Ok(());
                };
                let after = answered.map_err(|_| LinkEnded::NotUnderstood)?;
                let hello = Messages::message(&PhoneLink::opening())
                    .map_err(|_| LinkEnded::NotUnderstood)?;
                step.send.extend_from_slice(&hello);
                connection.stage = Stage::Open(Messages::default());
                return self.went_on(&after, now, home, step);
            }
            Stage::Open(messages) => {
                let read = messages
                    .heard(bytes)
                    .map_err(|_| LinkEnded::NotUnderstood)?;
                step.send.extend_from_slice(&read.answers);
                if read.closed && read.inside.is_empty() {
                    return Err(if connection.link.at_the_first_message() {
                        LinkEnded::NotThisComputer
                    } else {
                        LinkEnded::WentAway
                    });
                }
                read.inside
            }
        };
        let (send, heard) = connection
            .link
            .heard(&carried)
            .map_err(|_| LinkEnded::NotUnderstood)?;
        if !send.is_empty() {
            step.send
                .extend_from_slice(&Messages::message(&send).map_err(|_| LinkEnded::NotUnderstood)?);
        }
        for one in heard {
            match one {
                Heard::Sign { bytes } => step.events.push(ClientEvent::Sign { bytes }),
                Heard::Admitted => {
                    let hello = client_hello();
                    self.say_inside(&hello, step)?;
                }
                Heard::Inside(bytes) => self.read_inside(&bytes, now, home, step)?,
                Heard::Refused(said) if said == NO_LONGER_PAIRED => {
                    return Err(LinkEnded::NoLongerPaired);
                }
                Heard::Refused(said) => {
                    return Err(LinkEnded::Refused {
                        said: crate::pairing::shown(&said),
                    });
                }
            }
        }
        Ok(())
    }

    /// Sends `bytes` of the client protocol on the link.
    fn say_inside(&mut self, bytes: &[u8], step: &mut ClientStep) -> Result<(), LinkEnded> {
        let connection = self.connection.as_mut().ok_or(LinkEnded::WentAway)?;
        let sealed = connection
            .link
            .inside(bytes)
            .map_err(|_| LinkEnded::NotUnderstood)?;
        // One sealed frame to a message, as the route carries them.
        let mut at = 0;
        while at + 2 <= sealed.len() {
            let length = usize::from(u16::from_be_bytes([sealed[at], sealed[at + 1]]));
            let frame = &sealed[at..at + 2 + length];
            step.send
                .extend_from_slice(&Messages::message(frame).map_err(|_| LinkEnded::NotUnderstood)?);
            at += 2 + length;
        }
        Ok(())
    }

    fn read_inside(
        &mut self,
        bytes: &[u8],
        now: Instant,
        home: &str,
        step: &mut ClientStep,
    ) -> Result<(), LinkEnded> {
        let connection = self.connection.as_mut().ok_or(LinkEnded::WentAway)?;
        connection.read.extend_from_slice(bytes);
        loop {
            let connection = self.connection.as_mut().ok_or(LinkEnded::WentAway)?;
            match connection.inside {
                Inside::Hello => {
                    let Some(answer) = hello_answer(&mut connection.read)? else {
                        return Ok(());
                    };
                    connection.minor = answer.ok_or(LinkEnded::Outdated)?;
                    connection.inside = Inside::Frames;
                    let since = self.view.as_ref().filter(|view| view.home == home).map(|view| {
                        Cursor {
                            home: view.home.clone(),
                            epoch: view.epoch.clone(),
                            revision: view.revision,
                        }
                    });
                    let follow = FromClient::Follow(Follow { since });
                    let said = framed_u32(&follow)?;
                    self.say_inside(&said, step)?;
                }
                Inside::Frames => {
                    let Some(frame) = frame_u32(&mut connection.read)? else {
                        return Ok(());
                    };
                    let said: FromHome =
                        serde_json::from_slice(&frame).map_err(|_| LinkEnded::NotUnderstood)?;
                    self.took(said, now, step);
                }
            }
        }
    }

    /// Takes in one frame of the home's.
    fn took(&mut self, said: FromHome, now: Instant, step: &mut ClientStep) {
        match said {
            FromHome::Snapshot(snapshot) => {
                self.view = Some(*snapshot);
                self.viewed(now, step);
            }
            FromHome::Change(change) => {
                let Some(view) = self.view.as_mut() else {
                    return;
                };
                // A change of another life of the home is followed by a snapshot of it.
                if change.epoch != view.epoch {
                    return;
                }
                view.revision = change.revision;
                view.now = change.now;
                match change.moved {
                    Moved::Chat(chat) => {
                        match view.chats.iter_mut().find(|one| one.chat == chat.chat) {
                            Some(one) => *one = *chat,
                            None => view.chats.push(*chat),
                        }
                    }
                    Moved::ChatGone { chat } => view.chats.retain(|one| one.chat != chat),
                    Moved::Ask(ask) => match view
                        .asks
                        .iter_mut()
                        .find(|one| one.ask == ask.ask && one.project == ask.project)
                    {
                        Some(one) => *one = *ask,
                        None => view.asks.push(*ask),
                    },
                    Moved::AskGone { project, ask, .. } => view
                        .asks
                        .retain(|one| !(one.ask == ask && one.project == project)),
                    Moved::Nothing {} => {}
                    Moved::Finished(finished) => {
                        view.finished.retain(|one| one.chat != finished.chat);
                        view.finished.push(*finished);
                        // Newest first, as the snapshot has it, whatever order changes come in.
                        view.finished.sort_by_key(|one| std::cmp::Reverse(one.at));
                    }
                    Moved::FinishedGone { chat } => view.finished.retain(|one| one.chat != chat),
                    Moved::Marks(marks) => view.marks = marks,
                    Moved::Projects(projects) => view.projects = projects,
                }
                self.viewed(now, step);
            }
            FromHome::Acted { id, acted: outcome } => {
                let Some(action) = self
                    .connection
                    .as_mut()
                    .and_then(|connection| connection.sent.remove(&id))
                else {
                    return;
                };
                self.pending.retain(|pending| pending.act.action != action);
                if let Ok(acted) = serde_json::to_string(&outcome) {
                    step.events.push(ClientEvent::Acted { action, acted });
                }
            }
            FromHome::ReadAnswer { id, read } => {
                let link = self.connection.as_ref().map(|connection| connection.serial);
                let Some(at) = self
                    .reading
                    .iter()
                    .position(|waiting| Some(waiting.link) == link && waiting.id == id)
                else {
                    return;
                };
                let waiting = self.reading.remove(at);
                step.events.push(ClientEvent::Read {
                    read: waiting.read,
                    answer: for_the_page(waiting.what, *read),
                });
            }
        }
    }

    /// The view moved: the page is told, and the first view of a link says it is reached.
    fn viewed(&mut self, now: Instant, step: &mut ClientStep) {
        if let Some(connection) = self.connection.as_mut()
            && connection.viewed_at.is_none()
        {
            connection.viewed_at = Some(now);
            step.events.push(ClientEvent::Linked);
        }
        if let Some(snapshot) = self.shown() {
            step.events.push(ClientEvent::Shown { snapshot });
        }
    }

    /// Sends what waits on the link: what was made since it opened, and, once `settled`, what
    /// was made before it.
    fn send_waiting(&mut self, step: &mut ClientStep, settled: bool) {
        let Some(connection) = self.connection.as_mut() else {
            return;
        };
        let Some(viewed) = connection.viewed_at else {
            return;
        };
        let mut said = Vec::new();
        for pending in &mut self.pending {
            // What was made before this link waits for the settle time; what is made on it goes.
            if pending.sent || (pending.made_at < viewed && !settled) {
                continue;
            }
            let Ok(act) = serde_json::to_value(&pending.act) else {
                continue;
            };
            connection.next += 1;
            let id = connection.next;
            connection.sent.insert(id, pending.act.action.clone());
            pending.sent = true;
            if let Ok(frame) = framed_u32(&FromClient::Act { id, act }) {
                said.push(frame);
            }
        }
        for frame in said {
            if self.say_inside(&frame, step).is_err() {
                self.end(step, LinkEnded::NotUnderstood);
                return;
            }
        }
    }
}

/// **Whether the page's `doing` may be made from `view`**: whether it allows something, and the
/// home's words the unlock is asked for with.
fn judged(view: &Snapshot, doing: &Doing) -> Result<(bool, String), NotMade> {
    match doing {
        Doing::Answer {
            project,
            chat,
            ask,
            digest,
            answer,
        } => {
            let shown = view
                .asks
                .iter()
                .find(|one| &one.ask == ask && &one.project == project && one.chat == *chat)
                .ok_or(NotMade::Gone)?;
            if &shown.digest != digest {
                return Err(NotMade::Changed);
            }
            let choice = shown
                .choices
                .iter()
                .find(|one| &one.id == answer)
                .ok_or(NotMade::Changed)?;
            Ok((
                choice.allows,
                format!("{}: {}", one_line(&choice.label), one_line(&shown.says)),
            ))
        }
        Doing::Send {
            chat,
            run,
            last_turn,
            words,
        } => {
            let shown = view
                .chats
                .iter()
                .find(|one| &one.chat == chat)
                .ok_or(NotMade::Gone)?;
            if shown.run.as_ref() != Some(run) || shown.turn.as_ref() != Some(last_turn) {
                return Err(NotMade::Changed);
            }
            if words.trim().is_empty() || words.len() > protocol::MOST_WORDS_BYTES {
                return Err(NotMade::NotOffered);
            }
            Ok((false, format!("Send this message: {}", one_line(words))))
        }
        Doing::Stop { chat, run } => {
            let running = view
                .chats
                .iter()
                .any(|one| &one.chat == chat && one.run.as_ref() == Some(run));
            if !running {
                return Err(NotMade::Gone);
            }
            Ok((false, String::new()))
        }
        Doing::RemoveThisPhone {} => {
            Ok((false, "Remove this phone from your computer".to_owned()))
        }
        // Not offered by this app yet: the home would judge each, and this app draws none.
        Doing::Reply { .. } | Doing::StartAgain { .. } | Doing::Start { .. } | Doing::Mark { .. } => {
            Err(NotMade::NotOffered)
        }
    }
}

/// `said` on one line of at most [`MOST_REASON_CHARS`].
fn one_line(said: &str) -> String {
    let line = crate::pairing::shown(said);
    if line.chars().count() <= MOST_REASON_CHARS {
        return line;
    }
    let mut cut: String = line.chars().take(MOST_REASON_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// The page's `Read` of something it may not be shown here: open it on the computer.
fn open_on_your_computer() -> Option<String> {
    Some(r#"{"masked":false}"#.to_owned())
}

/// **What the home's answer to a read of `what` is to the page**: its `Read`, in JSON, or none
/// where there is nothing to show and nothing to open on the computer, or the home answered with
/// something else than was read.
pub(crate) fn for_the_page(what: Reads, reading: Reading) -> Option<String> {
    let page = match reading {
        Reading::Shown(ReadShown::Report { text }) if what == Reads::Report => {
            let mut shown = serde_json::Map::new();
            if let Some(text) = text {
                shown.insert("text".to_owned(), text.into());
            }
            serde_json::json!({ "masked": true, "shown": shown })
        }
        Reading::Shown(ReadShown::Changes { base, files }) if what == Reads::Changes => {
            serde_json::json!({ "masked": true, "shown": { "base": base, "files": files } })
        }
        Reading::OpenOnYourComputer {} => return open_on_your_computer(),
        Reading::TooLarge {} => serde_json::json!({ "masked": false, "tooLarge": true }),
        Reading::Shown(_) | Reading::Gone {} | Reading::Refused { .. } => return None,
    };
    Some(page.to_string())
}

fn acted(action: &str, outcome: Outcome) -> ClientEvent {
    ClientEvent::Acted {
        action: action.to_owned(),
        acted: serde_json::to_string(&Acted::from(outcome)).unwrap_or_default(),
    }
}

/// The client protocol's hello: its magic and the versions this app speaks.
fn client_hello() -> Vec<u8> {
    let (major, minor) = protocol::VERSION;
    let body = serde_json::json!({ "versions": [{ "major": major, "minor": minor }] });
    let body = serde_json::to_vec(&body).unwrap_or_default();
    let mut said = MAGIC.to_vec();
    said.extend_from_slice(&u16::try_from(body.len()).unwrap_or(u16::MAX).to_be_bytes());
    said.extend_from_slice(&body);
    said
}

/// The home's answer to the hello, once it has all come: the minor version it agreed to, where
/// this app speaks it.
fn hello_answer(read: &mut Vec<u8>) -> Result<Option<Option<u16>>, LinkEnded> {
    let Some(head) = read.get(..MAGIC.len() + 2) else {
        return Ok(None);
    };
    if &head[..MAGIC.len()] != MAGIC {
        return Err(LinkEnded::NotUnderstood);
    }
    let length = usize::from(u16::from_be_bytes([head[8], head[9]]));
    if length > MOST_HELLO_BYTES {
        return Err(LinkEnded::NotUnderstood);
    }
    let Some(body) = read.get(MAGIC.len() + 2..MAGIC.len() + 2 + length) else {
        return Ok(None);
    };
    let answer: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| LinkEnded::NotUnderstood)?;
    read.drain(..MAGIC.len() + 2 + length);
    let (major, minor) = protocol::VERSION;
    let agreed = answer
        .get("accept")
        .filter(|version| {
            version.get("major").and_then(serde_json::Value::as_u64) == Some(u64::from(major))
        })
        .and_then(|version| version.get("minor").and_then(serde_json::Value::as_u64))
        .and_then(|theirs| u16::try_from(theirs).ok())
        .filter(|theirs| *theirs <= minor);
    Ok(Some(agreed))
}

/// `said` in JSON, with its length before it as a big-endian `u32`, as the home's codec reads it.
fn framed_u32<T: serde::Serialize>(said: &T) -> Result<Vec<u8>, LinkEnded> {
    let body = serde_json::to_vec(said).map_err(|_| LinkEnded::NotUnderstood)?;
    let length = u32::try_from(body.len()).map_err(|_| LinkEnded::NotUnderstood)?;
    let mut framed = length.to_be_bytes().to_vec();
    framed.extend_from_slice(&body);
    Ok(framed)
}

/// The next whole frame of the home's, taken out of what was read.
fn frame_u32(read: &mut Vec<u8>) -> Result<Option<Vec<u8>>, LinkEnded> {
    let Some(head) = read.get(..4) else {
        return Ok(None);
    };
    let length = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
        .map_err(|_| LinkEnded::NotUnderstood)?;
    if length > MOST_HOME_FRAME_BYTES {
        return Err(LinkEnded::NotUnderstood);
    }
    if read.len() < 4 + length {
        return Ok(None);
    }
    let frame = read[4..4 + length].to_vec();
    read.drain(..4 + length);
    Ok(Some(frame))
}

/// Crockford's base 32, as a ULID writes it.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// **A new ULID**: the time in milliseconds, then 80 random bits, in 26 characters.
pub(crate) fn ulid() -> Option<String> {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
    let mut random = [0u8; 10];
    getrandom::fill(&mut random).ok()?;
    let mut value: u128 = (millis & ((1 << 48) - 1)) << 80;
    for (at, byte) in random.iter().enumerate() {
        value |= u128::from(*byte) << (8 * (9 - at));
    }
    Some(
        (0..26)
            .rev()
            .map(|at| char::from(CROCKFORD[usize::try_from((value >> (5 * at)) & 31).unwrap_or(0)]))
            .collect(),
    )
}
