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
//!   settle time to show the link what it acts on. An Allow, and every other action but an
//!   answer that lets nothing run or a reply, with no outcome after five minutes is dropped,
//!   linked or not, as ADR 0135 §4 asks, and is made only on a link that has reached the home.
//! - **A Deny or a reply is kept for a day** (#9765, [`crate::kept`]): made with or without a
//!   link, it waits for its outcome through a close of the app, for up to 24 hours, and what it
//!   came to is kept for the page for as long. One ask has at most one answer waiting.
//! - **A link that hears nothing for 30 seconds is taken as gone**: the home pings every 10.
//! - **A chat's report and changes are read one at a time** (#10076), of the chat and in the run
//!   the home last showed, and answered in the page's own shape (`Read` in `app/src/phone`). A
//!   read is never sent again: one the home did not answer on its link, or within
//!   [`READ_WAITS`], is answered with none, and the page offers Try again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use purlis_client_protocol::{
    self as protocol, Act, Acted, Approves, ApprovesWith, ChatCursor, ChatShown, Cursor, Doing, Follow, Followed, FromClient,
    FromHome, Moved, Outcome, PageOf, ReadOf, ReadShown, Reading, Reads, ScreenShown, Snapshot,
    signed,
};
use purlis_client_protocol::signed::PhoneKey;
use zeroize::Zeroizing;

use crate::BridgeError;
use crate::approval::{
    self, Biometry, BiometryStands, Going, HeldKeys, KeysNow, Phone,
};
use crate::kept::{self, Kept, Named, ShownAnswer, Written};
use crate::link::Broke;
use crate::pairing::hex;
use crate::phone_link::{Heard, PhoneLink};
use crate::usage_data::Did;
use crate::websocket::{self, Messages, Upgrade};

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

/// What happened, in order. Its `Debug` says how long what the computer showed is, and never what
/// it says.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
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
    /// The screen the page watches, as it is now, as the page's `ScreenSaid` in JSON: in place of
    /// the one before. Never one of a watch that ended.
    Screen { screen: String },
    /// What the conversation the page follows says next, as the page's `FollowSaid` in JSON: each
    /// matters, and they come in order. Never one of a follow that ended.
    Conversation { said: String },
    /// Every conversation the page keeps, but the one it follows, is let go of: the home learned a
    /// value to mask, or began to show itself afresh.
    Forget,
    /// The person did this from the phone, and the computer took it: what the phone's own Usage
    /// data counts, where the person said yes to it (#10713).
    Did { did: Did },
    /// The link ended, and why. Nothing more is read of it.
    Ended { why: LinkEnded },
    /// What is kept for the day moved: Swift writes `kept` where it outlives the app, and hands
    /// it back to `restore` when the app opens again; the page reads `answers`.
    Kept { kept: String, answers: String },
}

impl std::fmt::Debug for ClientEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sign { bytes } => f.debug_struct("Sign").field("bytes", &bytes.len()).finish(),
            Self::Linked => f.write_str("Linked"),
            Self::Shown { snapshot } => f
                .debug_struct("Shown")
                .field("snapshot", &snapshot.len())
                .finish(),
            Self::Acted { action, acted } => f
                .debug_struct("Acted")
                .field("action", action)
                .field("acted", acted)
                .finish(),
            Self::Read { read, answer } => f
                .debug_struct("Read")
                .field("read", read)
                .field("answer", &answer.as_ref().map(String::len))
                .finish(),
            Self::Screen { screen } => f
                .debug_struct("Screen")
                .field("screen", &screen.len())
                .finish(),
            Self::Conversation { said } => f
                .debug_struct("Conversation")
                .field("said", &said.len())
                .finish(),
            Self::Forget => f.write_str("Forget"),
            Self::Did { did } => f.debug_struct("Did").field("did", did).finish(),
            Self::Ended { why } => f.debug_struct("Ended").field("why", why).finish(),
            Self::Kept { kept, answers } => f
                .debug_struct("Kept")
                .field("kept", &kept.len())
                .field("answers", &answers.len())
                .finish(),
        }
    }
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
/// `unsigned`, `unknown`, `not_reached`, `waiting`, `too_many`, `reads_only`).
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
    #[error("only a Deny or a reply is made while the computer is not reached")]
    NotReached,
    #[error("an answer to this is already waiting to be sent")]
    Waiting,
    #[error("too many answers are waiting to be sent")]
    TooMany,
    #[error("the computer holds no key of this phone's to approve with")]
    ReadsOnly,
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
            Self::NotReached => "not_reached",
            Self::Waiting => "waiting",
            Self::TooMany => "too_many",
            Self::ReadsOnly => "reads_only",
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
    /// Whether the home said on it what this phone approves with.
    approves_told: bool,
    next: u64,
    /// Which action each id sent on it is.
    sent: HashMap<u64, String>,
    /// The id of the one screen watched on it. It goes with the link, and no other takes it up.
    watching: Option<u64>,
    /// The id the conversation followed was asked for as on it, once it was.
    following: Option<u64>,
}

/// **The one conversation the page follows** (#10351), over every link until the page follows it no
/// more or the home ends it.
struct Chased {
    chat: String,
    run: String,
    /// How far the page has been given it: none has nothing.
    since: Option<ChatCursor>,
}

/// An action sent, or to be sent, until its outcome comes.
struct Pending {
    act: Act,
    made_at: Instant,
    /// Whether it went on the link open now.
    sent: bool,
    /// Where it is kept for the day: when it was made by the phone's clock, and what the page
    /// names it by.
    day: Option<(u64, Named)>,
    /// Whether it waited for a link: made with none, carried over to another, or taken back after
    /// the app closed. Only what waited is listed for the page with what it came to.
    waited: bool,
}

/// **A new approval key about to be given to the home**: the id of the action that will give it,
/// and what it signs of itself.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NewKey {
    pub action: String,
    pub signs: Vec<u8>,
}

/// The new key being given, from before it has signed until its action is sent or forgotten.
struct Giving {
    action: String,
    key: PhoneKey,
    biometry: Biometry,
}

/// An action made and not yet sent: whether it allows something, and what the page names it by.
struct Unsent {
    act: Act,
    allows: bool,
    named: Named,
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
    prepared: HashMap<String, Unsent>,
    giving: Option<Giving>,
    pending: Vec<Pending>,
    /// The answers kept for the day that have their outcome, oldest first.
    settled: Vec<Kept>,
    /// Whether what is kept for the day moved since Swift was last told.
    kept_moved: bool,
    /// The actions that started a chat the home has not shown yet.
    started: Vec<String>,
    /// How many reads were asked for.
    asked: u64,
    reading: Vec<Waiting>,
    followed: Option<Chased>,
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
                giving: None,
                pending: Vec::new(),
                settled: Vec::new(),
                kept_moved: false,
                started: Vec::new(),
                asked: 0,
                reading: Vec::new(),
                followed: None,
            }),
        }))
    }

    /// **Takes back what was kept for the day** before the app last closed: `kept`, as a `Kept`
    /// event gave it. Only this home's, and this phone's, answers that let nothing run, and
    /// replies, come back, each within its day; anything else in it is left out.
    pub fn restore(&self, kept: String) {
        let Ok(written) = serde_json::from_str::<Written>(&kept) else {
            return;
        };
        if written.home != self.home {
            return;
        }
        let mut state = self.state();
        for one in written.answers {
            let known = state
                .pending
                .iter()
                .any(|pending| pending.act.action == one.act.action)
                || state
                    .settled
                    .iter()
                    .any(|settled| settled.act.action == one.act.action);
            if known
                || !one.may_come_back(self.device.as_deref())
                || state.pending.len() + state.settled.len() >= kept::MOST_KEPT
            {
                continue;
            }
            match one.acted {
                Some(_) => state.settled.push(one),
                None => state.pending.push(Pending {
                    made_at: Instant::now(),
                    sent: false,
                    waited: true,
                    day: Some((
                        one.made_at,
                        Named {
                            label: one.label,
                            says: one.says,
                        },
                    )),
                    act: one.act,
                }),
            }
        }
        // What passed its day while the app was closed is told as too old at the next tick.
    }

    /// **The answers kept for the day**, waiting or with what they came to, as the page reads
    /// them: a JSON list, oldest first.
    pub fn answers(&self) -> String {
        self.state().answers()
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
            approves_told: false,
            next: 0,
            sent: HashMap::new(),
            watching: None,
            following: None,
        });
        for pending in &mut state.pending {
            pending.sent = false;
            pending.waited = true;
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

    /// The computer's name, as it last showed it, where it has one.
    pub fn home_name(&self) -> Option<String> {
        self.state()
            .view
            .as_ref()
            .and_then(|view| view.home_name.clone())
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
        self.send(action.clone(), signature)
            .unwrap_or_else(|why| ClientStep {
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
        let mut state = self.state();
        state.prepared.remove(&action);
        if state.giving.as_ref().is_some_and(|new| new.action == action) {
            state.giving = None;
        }
    }

    /// **What to do with the phone's keys `held` now**, by what the home last said: which signs,
    /// and which the phone deletes.
    pub fn keys(&self, held: HeldKeys) -> KeysNow {
        let state = self.state();
        approval::keys_now(state.approves(), &held, state.going())
    }

    /// **What the page says of this phone's approvals**, in JSON (`Approval` in the page's
    /// `home.ts`): none before the home has shown anything. `gone` says that the phone found its
    /// approval key ended, and `outlasts` that the key in use is one a changed face does not end.
    pub fn approval(
        &self,
        held: HeldKeys,
        biometry: Biometry,
        stands: BiometryStands,
        gone: bool,
        outlasts: bool,
    ) -> Option<String> {
        let state = self.state();
        state.view.as_ref()?;
        let phone = Phone {
            biometry,
            stands,
            gone,
            outlasts,
        };
        let shown = approval::shown(state.approves(), &held, phone, state.going());
        serde_json::to_string(&shown).ok()
    }

    /// **Begins to give the home the new approval key `key`** (SEC1), in place of the old one:
    /// what that key signs first. None where the home takes none now: it holds no old key of this
    /// phone's, it is not reached, or an action of this phone's has no outcome yet.
    pub fn give_key(&self, key: Vec<u8>, biometry: Biometry) -> Option<NewKey> {
        let device = self.device.as_deref()?;
        let key = PhoneKey::read(&key)?;
        let mut state = self.state();
        let is_old = matches!(
            state.approves(),
            Some(Approves {
                with: ApprovesWith::OldKey { .. },
                ..
            })
        );
        let going = state.going();
        if !is_old || !going.reached || going.acting {
            return None;
        }
        let action = ulid()?;
        let signs = approval::proof_bytes(&self.home, device, &action, &key);
        state.giving = Some(Giving {
            action: action.clone(),
            key,
            biometry,
        });
        Some(NewKey { action, signs })
    }

    /// **Makes the action that gives the new key**, with that key's own `proof` (DER): the old key
    /// signs the whole of it, then `act` sends it. Its outcome *done* means that the home holds the
    /// key, and waits for the person's press.
    pub fn prove_key(&self, action: String, proof: Vec<u8>) -> Made {
        match self.make_key(&action, &proof) {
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

    /// **Tells the home that the approval key `key` (SEC1) is gone from this phone**, which needs
    /// no signature. Nothing where the home does not hold that key, or was told already, so Swift
    /// calls it on each link until it says nothing of the key.
    pub fn key_gone(&self, key: Vec<u8>) -> ClientStep {
        let mut step = ClientStep::default();
        let Some(name) = approval::name_of(&key) else {
            return step;
        };
        let Some(device) = self.device.clone() else {
            return step;
        };
        let mut state = self.state();
        let is_held = state.approves().is_some_and(|approves| {
            approves.waiting.as_ref() == Some(&name)
                || matches!(&approves.with, ApprovesWith::ApprovalKey { key } if *key == name)
        });
        let doing = Doing::ApprovalKeyGone { key: name };
        let is_said = state.pending.iter().any(|one| one.act.doing == doing);
        if !is_held || is_said {
            return step;
        }
        let Some((action, view)) = ulid().zip(state.view.as_ref()) else {
            return step;
        };
        let act = Act {
            action,
            store: view.store.clone(),
            device,
            seen_at: view.now,
            doing,
            signature: None,
        };
        let waited = !state.is_reached();
        state.pending.push(Pending {
            act,
            made_at: Instant::now(),
            sent: false,
            day: None,
            waited,
        });
        state.send_waiting(&mut step, false);
        step
    }

    /// **Reads `what` (`report`, `changes`, `conversation` or `history`) of the chat `chat`**, in
    /// the run the home last showed it in. `page` is which page of a conversation or a history, as
    /// the protocol's `PageOf` in JSON, and none for the newest. Its answer comes as `Read` under the id given, in this
    /// step or a later one.
    pub fn read(&self, chat: String, what: String, page: Option<String>) -> Asked {
        self.read_at(&chat, &what, page.as_deref(), Instant::now())
    }

    /// **Watches the terminal screen of the chat `chat`** (ADR 0139 §2), in the run the home last
    /// showed it in, in place of any watched before: each comes as `Screen`, in this step or a
    /// later one. Where it cannot be watched, this step says so. It ends with the link.
    pub fn watch(&self, chat: String) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        if let Err(said) = state.ask_to_watch(&chat, &mut step) {
            step.events.push(ClientEvent::Screen {
                screen: said.to_owned(),
            });
        }
        step
    }

    /// **Watches no screen any more.** Nothing where none is watched.
    pub fn unwatch(&self) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        state.stop_watching(&mut step);
        step
    }

    /// **Follows the conversation of the chat `chat`** (`docs/phone-follow.md`), in the run the home
    /// last showed it in, in place of any followed before, and from `since`, the protocol's
    /// `ChatCursor` in JSON, where the page holds some of it. What it says comes as `Conversation`,
    /// in this step or a later one, on this link and each after it. Where it can't be followed, this
    /// step says so, and the page reads it by page.
    pub fn follow(&self, chat: String, since: Option<String>) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        state.stop_following(&mut step);
        let run = state
            .view
            .as_ref()
            .and_then(|view| view.chats.iter().find(|one| one.chat == chat))
            .and_then(|one| one.run.clone());
        let Some(run) = run else {
            step.events.push(refused_to_follow());
            return step;
        };
        state.followed = Some(Chased {
            chat,
            run,
            // One this cannot read is none: the home sends the newest page.
            since: since.and_then(|since| serde_json::from_str(&since).ok()),
        });
        let has_said_hello = state
            .connection
            .as_ref()
            .is_some_and(|connection| matches!(connection.inside, Inside::Frames));
        if has_said_hello && state.ask_to_follow(&mut step).is_err() {
            state.end(&mut step, LinkEnded::NotUnderstood);
        }
        step
    }

    /// **Follows no conversation any more.** Nothing where none is followed.
    pub fn unfollow(&self) -> ClientStep {
        let mut state = self.state();
        let mut step = ClientStep::default();
        state.stop_following(&mut step);
        step
    }
}

impl Client {
    pub(crate) fn make(&self, doing: &str) -> Result<Prepared, NotMade> {
        let doing: Doing = serde_json::from_str(doing).map_err(|_| NotMade::NotOffered)?;
        let device = self.device.clone().ok_or(NotMade::NoDevice)?;
        let mut state = self.state();
        let view = state.view.as_ref().ok_or(NotMade::NothingShown)?;
        let (allows, reason, named) = judged(view, &doing)?;
        let for_the_day = kept::kept_for_the_day(&doing, allows);
        // With no link that has reached the home, only what is kept for the day is made: an
        // Allow is never queued (ADR 0135 §4 and §6).
        let reached = state
            .connection
            .as_ref()
            .is_some_and(|connection| connection.viewed_at.is_some());
        if !reached && !for_the_day {
            return Err(NotMade::NotReached);
        }
        if let Some(names) = kept::answers(&doing) {
            let waiting = state
                .pending
                .iter()
                .any(|pending| kept::answers(&pending.act.doing) == Some(names));
            if waiting {
                return Err(NotMade::Waiting);
            }
        }
        if for_the_day
            && state
                .pending
                .iter()
                .filter(|pending| pending.day.is_some())
                .count()
                >= kept::MOST_KEPT
        {
            return Err(NotMade::TooMany);
        }
        let needs_unlock = doing.needs_the_unlock(allows);
        let has_no_key = state
            .approves()
            .is_some_and(|approves| approves.with == ApprovesWith::Nothing {});
        if needs_unlock && has_no_key {
            return Err(NotMade::ReadsOnly);
        }
        let act = Act {
            action: ulid().ok_or(NotMade::NotOffered)?,
            store: view.store.clone(),
            device,
            seen_at: view.now,
            doing,
            signature: None,
        };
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
        state
            .prepared
            .insert(act.action.clone(), Unsent { act, allows, named });
        Ok(prepared)
    }

    fn make_key(&self, action: &str, proof: &[u8]) -> Result<Prepared, NotMade> {
        let device = self.device.clone().ok_or(NotMade::NoDevice)?;
        let mut state = self.state();
        let new = state
            .giving
            .as_ref()
            .filter(|new| new.action == action)
            .ok_or(NotMade::Unknown)?;
        let doing = Doing::UseApprovalKey {
            key: hex(&new.key.written()),
            unlock: new.biometry.unlock(),
            proof: hex(proof),
        };
        let view = state.view.as_ref().ok_or(NotMade::NothingShown)?;
        let act = Act {
            action: action.to_owned(),
            store: view.store.clone(),
            device,
            seen_at: view.now,
            doing,
            signature: None,
        };
        let prepared = Prepared {
            action: act.action.clone(),
            needs_unlock: true,
            signs: signed::bytes(&self.home, &act),
            reason: "Approve with a new key".to_owned(),
        };
        let unsent = Unsent {
            act,
            allows: false,
            named: Named::none(),
        };
        state.prepared.insert(action.to_owned(), unsent);
        Ok(prepared)
    }

    pub(crate) fn send(
        &self,
        action: String,
        signature: Option<Vec<u8>>,
    ) -> Result<ClientStep, NotMade> {
        let mut state = self.state();
        let Unsent {
            mut act,
            allows,
            named,
        } = state.prepared.remove(&action).ok_or(NotMade::Unknown)?;
        if act.doing.needs_the_unlock(allows) {
            let signature = signature.ok_or(NotMade::Unsigned)?;
            act.signature = Some(hex(&signature));
        }
        let day = kept::kept_for_the_day(&act.doing, allows).then(|| (wall_secs(), named));
        state.kept_moved |= day.is_some();
        let reached = state
            .connection
            .as_ref()
            .is_some_and(|connection| connection.viewed_at.is_some());
        // From here the pending action itself says that the key is being given.
        if state.giving.as_ref().is_some_and(|new| new.action == action) {
            state.giving = None;
        }
        state.pending.push(Pending {
            act,
            made_at: Instant::now(),
            sent: false,
            day,
            waited: !reached,
        });
        let mut step = ClientStep::default();
        state.send_waiting(&mut step, false);
        state.tell_kept(&self.home, &mut step);
        Ok(step)
    }

    pub(crate) fn read_at(
        &self,
        chat: &str,
        what: &str,
        page: Option<&str>,
        now: Instant,
    ) -> Asked {
        let mut state = self.state();
        state.asked += 1;
        let read = state.asked;
        let mut step = ClientStep::default();
        if let Err(answer) = state.ask_read(read, chat, (what, page), now, &mut step) {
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
        state.tell_kept(&self.home, &mut step);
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
        state.drop_the_old(now, wall_secs(), &mut step);
        let settled = state
            .connection
            .as_ref()
            .and_then(|connection| connection.viewed_at)
            .is_some_and(|viewed| now.duration_since(viewed) >= RESENT_AFTER);
        state.send_waiting(&mut step, settled);
        state.tell_kept(&self.home, &mut step);
        step
    }

    /// Ages an action made, for a test of the five minutes.
    #[cfg(test)]
    pub(crate) fn age_pending(&self, by: Duration) {
        for pending in &mut self.state().pending {
            pending.made_at -= by;
        }
    }

    /// Ages what is kept for the day by the phone's clock, for a test of the day.
    #[cfg(test)]
    pub(crate) fn age_kept(&self, by_secs: u64) {
        let mut state = self.state();
        for pending in &mut state.pending {
            if let Some((made_at, _)) = pending.day.as_mut() {
                *made_at -= by_secs;
            }
        }
        for settled in &mut state.settled {
            settled.made_at -= by_secs;
            if let Some(at) = settled.settled_at.as_mut() {
                *at -= by_secs;
            }
        }
    }
}

impl State {
    /// What the home last said this phone approves with.
    fn approves(&self) -> Option<&Approves> {
        self.view.as_ref()?.approves.as_ref()
    }

    /// Whether the home let the link open now in and sent what it holds.
    fn is_reached(&self) -> bool {
        self.connection
            .as_ref()
            .is_some_and(|connection| connection.viewed_at.is_some())
    }

    fn going(&self) -> Going {
        let gives = |one: &Pending| matches!(one.act.doing, Doing::UseApprovalKey { .. });
        Going {
            reached: self.is_reached(),
            told: self
                .connection
                .as_ref()
                .is_some_and(|connection| connection.approves_told),
            giving: self.giving.is_some() || self.pending.iter().any(gives),
            acting: self.giving.is_some() || !self.pending.is_empty(),
        }
    }

    /// The home answered that it holds the new key `doing` gives: it waits for its press from now
    /// on, also where the change that says so comes after the answer.
    fn key_was_taken(&mut self, doing: &Doing) -> bool {
        let Doing::UseApprovalKey { key, .. } = doing else {
            return false;
        };
        let name = approval::unhex(key).as_deref().and_then(approval::name_of);
        let Some(approves) = self.view.as_mut().and_then(|view| view.approves.as_mut()) else {
            return false;
        };
        let is_in_use =
            matches!(&approves.with, ApprovesWith::ApprovalKey { key } if Some(key) == name.as_ref());
        if name.is_none() || is_in_use || approves.waiting == name {
            return false;
        }
        approves.waiting = name;
        true
    }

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
        (what, page): (&str, Option<&str>),
        now: Instant,
        step: &mut ClientStep,
    ) -> Result<(), Option<String>> {
        let what = serde_json::Value::String(what.to_owned());
        let what: Reads = serde_json::from_value(what).map_err(|_| None::<String>)?;
        let page: Option<PageOf> = page
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| None::<String>)?;
        let paged = match (what, page) {
            (_, None) | (Reads::Conversation, _) => true,
            (Reads::History, Some(page)) => matches!(page, PageOf::Before(_)),
            _ => false,
        };
        if !paged {
            return Err(None);
        }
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
        // A home before the version that has it cannot read the frame at all, and would end the
        // link.
        let since = match what {
            Reads::Report | Reads::Changes => protocol::READS,
            Reads::Conversation => protocol::CONVERSATION,
            Reads::History => protocol::SCREEN,
        };
        if (protocol::VERSION.0, connection.minor) < since {
            return Err(open_on_your_computer());
        }
        connection.next += 1;
        let (link, id) = (connection.serial, connection.next);
        let read_of = ReadOf {
            chat: chat.to_owned(),
            run,
            what,
            page,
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

    /// **Sends the watch of `chat`'s screen**, or says why none is watched, as the page reads it:
    /// that it ended where no link is open or nothing names the chat, and that it is opened on the
    /// computer where the home shows none or the chat has no run.
    fn ask_to_watch(&mut self, chat: &str, step: &mut ClientStep) -> Result<(), &'static str> {
        self.stop_watching(step);
        let shown = self
            .view
            .as_ref()
            .and_then(|view| view.chats.iter().find(|one| one.chat == chat))
            .ok_or(SCREEN_ENDED)?;
        let run = shown.run.clone().ok_or(SCREEN_WITHHELD)?;
        let connection = self
            .connection
            .as_mut()
            .filter(|connection| connection.viewed_at.is_some())
            .ok_or(SCREEN_ENDED)?;
        // A home before 1.6 cannot read the frame at all, and would end the link.
        if (protocol::VERSION.0, connection.minor) < protocol::SCREEN {
            return Err(SCREEN_WITHHELD);
        }
        connection.next += 1;
        let id = connection.next;
        let watch = FromClient::Watch {
            id,
            chat: chat.to_owned(),
            run,
        };
        let sent = framed_u32(&watch)
            .ok()
            .is_some_and(|frame| self.say_inside(&frame, step).is_ok());
        if !sent {
            self.end(step, LinkEnded::NotUnderstood);
            return Err(SCREEN_ENDED);
        }
        if let Some(connection) = self.connection.as_mut() {
            connection.watching = Some(id);
        }
        Ok(())
    }

    /// Tells the home that the screen watched is watched no more, where one is.
    fn stop_watching(&mut self, step: &mut ClientStep) {
        let Some(id) = self
            .connection
            .as_mut()
            .and_then(|connection| connection.watching.take())
        else {
            return;
        };
        let sent = framed_u32(&FromClient::Unwatch { id })
            .ok()
            .is_some_and(|frame| self.say_inside(&frame, step).is_ok());
        if !sent {
            self.end(step, LinkEnded::NotUnderstood);
        }
    }

    /// **Sends the follow of the conversation the page follows**, where it follows one, on the link
    /// whose home said its version. A home before 1.8 cannot read the frame at all, and would end
    /// the link, so the page is told to read by page.
    fn ask_to_follow(&mut self, step: &mut ClientStep) -> Result<(), LinkEnded> {
        let (Some(followed), Some(connection)) = (&self.followed, self.connection.as_mut()) else {
            return Ok(());
        };
        if (protocol::VERSION.0, connection.minor) < protocol::FOLLOWS {
            self.followed = None;
            step.events.push(refused_to_follow());
            return Ok(());
        }
        connection.next += 1;
        let id = connection.next;
        connection.following = Some(id);
        let frame = framed_u32(&FromClient::FollowChat {
            id,
            chat: followed.chat.clone(),
            run: followed.run.clone(),
            since: followed.since.clone(),
        })?;
        self.say_inside(&frame, step)
    }

    /// Tells the home that the conversation followed is followed no more, where one is.
    fn stop_following(&mut self, step: &mut ClientStep) {
        self.followed = None;
        let Some(id) = self
            .connection
            .as_mut()
            .and_then(|connection| connection.following.take())
        else {
            return;
        };
        let sent = framed_u32(&FromClient::UnfollowChat { id })
            .ok()
            .is_some_and(|frame| self.say_inside(&frame, step).is_ok());
        if !sent {
            self.end(step, LinkEnded::NotUnderstood);
        }
    }

    /// Ends the link open now, saying why. A home that no longer knows this phone takes no
    /// action of it, so nothing waits for one: each is told so, and nothing is kept.
    fn end(&mut self, step: &mut ClientStep, why: LinkEnded) {
        if why == LinkEnded::NoLongerPaired {
            self.kept_moved |= self.pending.iter().any(|pending| pending.day.is_some());
            for pending in std::mem::take(&mut self.pending) {
                step.events.push(acted(
                    &pending.act.action,
                    Outcome::Refused {
                        why: NO_LONGER_PAIRED.to_owned(),
                    },
                ));
            }
            self.kept_moved |= !self.settled.is_empty();
            self.prepared.clear();
            self.settled.clear();
        }
        if self.connection.take().is_some() {
            step.events.push(ClientEvent::Ended { why });
        }
    }

    /// **Drops what waited too long**: an action not kept for the day after five minutes, one
    /// kept for the day after its day, by the phone's clock `wall`, and what one came to a day
    /// after it came. Each dropped action is told as too old.
    fn drop_the_old(&mut self, now: Instant, wall: u64, step: &mut ClientStep) {
        let mut too_old = Vec::new();
        for pending in std::mem::take(&mut self.pending) {
            let old = match &pending.day {
                // A clock moved by more than a day either way ends it too: the home judges the
                // day by its own clock, whatever this one says.
                Some((made_at, _)) => wall.abs_diff(*made_at) > kept::KEPT_FOR_SECS,
                None => now.duration_since(pending.made_at) >= DROPPED_AFTER,
            };
            if old {
                too_old.push(pending);
            } else {
                self.pending.push(pending);
            }
        }
        for mut pending in too_old {
            step.events
                .push(acted(&pending.act.action, Outcome::TooOld {}));
            // A day passed with no outcome: it waited, whatever links came and went.
            pending.waited = true;
            self.settle(pending, Outcome::TooOld {}.into(), wall);
        }
        let before = self.settled.len();
        self.settled.retain(|settled| {
            settled
                .settled_at
                .is_some_and(|at| wall.abs_diff(at) <= kept::KEPT_FOR_SECS)
        });
        self.kept_moved |= self.settled.len() != before;
    }

    /// Keeps what `pending` came to for the page, where it was kept for the day and waited for a
    /// link: one answered on the link it was made on is told on its own card, and listed no more.
    fn settle(&mut self, pending: Pending, acted: Acted, wall: u64) {
        let Some((made_at, named)) = pending.day else {
            return;
        };
        self.kept_moved = true;
        if !pending.waited {
            return;
        }
        // What the ask shows now is the snapshot's: only that it changed is kept.
        let acted = if matches!(acted.outcome, Outcome::Changed { .. }) {
            Outcome::Changed { ask: None }.into()
        } else {
            acted
        };
        self.settled.push(Kept {
            act: pending.act,
            made_at,
            label: named.label,
            says: named.says,
            acted: Some(acted),
            settled_at: Some(wall),
        });
        while self.settled.len() > kept::MOST_KEPT {
            self.settled.remove(0);
        }
        self.kept_moved = true;
    }

    /// What is kept for the day, as it is written for `home`.
    fn written(&self, home: &str) -> Written {
        let waiting = self.pending.iter().filter_map(|pending| {
            let (made_at, named) = pending.day.as_ref()?;
            Some(Kept {
                act: pending.act.clone(),
                made_at: *made_at,
                label: named.label.clone(),
                says: named.says.clone(),
                acted: None,
                settled_at: None,
            })
        });
        Written {
            home: home.to_owned(),
            answers: self.settled.iter().cloned().chain(waiting).collect(),
        }
    }

    /// The answers kept for the day, as the page reads them.
    fn answers(&self) -> String {
        let settled = self.settled.iter().filter_map(|settled| {
            ShownAnswer::of(
                &settled.act,
                &settled.label,
                &settled.says,
                settled.acted.as_ref(),
            )
            .and_then(|shown| serde_json::to_value(shown).ok())
        });
        let waiting = self.pending.iter().filter_map(|pending| {
            let (_, named) = pending.day.as_ref()?;
            let shown = ShownAnswer::of(&pending.act, &named.label, &named.says, None)?;
            serde_json::to_value(shown).ok()
        });
        serde_json::to_string(&settled.chain(waiting).collect::<Vec<_>>())
            .unwrap_or_else(|_| "[]".to_owned())
    }

    /// Tells Swift what is kept for the day, where it moved.
    fn tell_kept(&mut self, home: &str, step: &mut ClientStep) {
        if !std::mem::take(&mut self.kept_moved) {
            return;
        }
        let Ok(kept) = serde_json::to_string(&self.written(home)) else {
            return;
        };
        step.events.push(ClientEvent::Kept {
            kept,
            answers: self.answers(),
        });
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
            step.send.extend_from_slice(
                &Messages::message(&send).map_err(|_| LinkEnded::NotUnderstood)?,
            );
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
            step.send.extend_from_slice(
                &Messages::message(frame).map_err(|_| LinkEnded::NotUnderstood)?,
            );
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
                    let since = self
                        .view
                        .as_ref()
                        .filter(|view| view.home == home)
                        .map(|view| Cursor {
                            home: view.home.clone(),
                            epoch: view.epoch.clone(),
                            revision: view.revision,
                        });
                    let follow = FromClient::Follow(Follow { since });
                    let said = framed_u32(&follow)?;
                    self.say_inside(&said, step)?;
                    // With it, and not after its answer: one round trip brings both back.
                    self.ask_to_follow(step)?;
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
                // The home could not go on from what this phone had, so nor may what it kept. An
                // older home has no word for it, and none is made up.
                let forgets = self.connection.as_ref().is_some_and(|connection| {
                    (protocol::VERSION.0, connection.minor) >= protocol::FOLLOWS
                });
                if forgets {
                    step.events.push(ClientEvent::Forget);
                }
                self.view = Some(*snapshot);
                self.approves_were_told();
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
                    Moved::ForgetConversations {} => step.events.push(ClientEvent::Forget),
                    Moved::Finished(finished) => {
                        view.finished.retain(|one| one.chat != finished.chat);
                        view.finished.push(*finished);
                        // Newest first, as the snapshot has it, whatever order changes come in.
                        view.finished.sort_by_key(|one| std::cmp::Reverse(one.at));
                    }
                    Moved::FinishedGone { chat } => view.finished.retain(|one| one.chat != chat),
                    Moved::Marks(marks) => view.marks = marks,
                    Moved::Projects(projects) => view.projects = projects,
                    Moved::Approves(approves) => {
                        view.approves = Some(approves);
                        self.approves_were_told();
                    }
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
                let mut key_waits = false;
                let mut did = None;
                if let Some(at) = self
                    .pending
                    .iter()
                    .position(|pending| pending.act.action == action)
                {
                    let pending = self.pending.remove(at);
                    key_waits = matches!(outcome.outcome, Outcome::Done { .. })
                        && self.key_was_taken(&pending.act.doing);
                    if matches!(outcome.outcome, Outcome::Done { .. }) {
                        did = self.did(&pending.act);
                    }
                    self.settle(pending, (*outcome).clone(), wall_secs());
                }
                if let Ok(acted) = serde_json::to_string(&outcome) {
                    step.events.push(ClientEvent::Acted { action, acted });
                }
                if let Some(did) = did {
                    step.events.push(ClientEvent::Did { did });
                }
                self.started_are_shown(step);
                if key_waits {
                    self.viewed(now, step);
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
            // The action is kept there, and `acted` will say what it came to: a retry is sent
            // under the same id, so nothing here waits on this.
            FromHome::Taken { .. } => {}
            FromHome::Conversation { id, shown, .. } => {
                let Some(connection) = self.connection.as_mut() else {
                    return;
                };
                // One of a follow that ended, on its way as it did, is nobody's.
                if connection.following != Some(id) {
                    return;
                }
                let since = match &*shown {
                    Followed::Start { cursor, .. } | Followed::Moved { cursor, .. } => {
                        Some(cursor.clone())
                    }
                    Followed::OpenOnYourComputer { .. } => None,
                    Followed::Refused { .. } | Followed::Gone {} => {
                        connection.following = None;
                        self.followed = None;
                        None
                    }
                };
                if let Some(followed) = self.followed.as_mut() {
                    followed.since = since;
                }
                step.events.push(ClientEvent::Conversation {
                    said: conversation_for_the_page(*shown),
                });
            }
            FromHome::Screen { id, screen, .. } => {
                let Some(connection) = self.connection.as_mut() else {
                    return;
                };
                // One of a watch that ended, on its way as it did, is nobody's.
                if connection.watching != Some(id) {
                    return;
                }
                if matches!(*screen, ScreenShown::Gone {}) {
                    connection.watching = None;
                }
                step.events.push(ClientEvent::Screen {
                    screen: screen_for_the_page(*screen),
                });
            }
        }
    }

    /// The home said on the link open now what this phone approves with.
    fn approves_were_told(&mut self) {
        if let Some(connection) = self.connection.as_mut() {
            connection.approves_told = true;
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
        self.started_are_shown(step);
    }

    /// **What the person did by `act`**, which the home took, as Usage data counts it: a message
    /// uses its chat, and a start does once the home shows the chat ([`State::started_are_shown`]).
    /// The approval key's own actions are the phone's, and no act of the person's.
    fn did(&mut self, act: &Act) -> Option<Did> {
        match &act.doing {
            Doing::UseApprovalKey { .. } | Doing::ApprovalKeyGone { .. } => None,
            Doing::Start { .. } | Doing::StartChat { .. } => {
                self.started.push(act.action.clone());
                Some(Did::Acted)
            }
            Doing::Send { chat, .. } => Some(
                self.view
                    .iter()
                    .flat_map(|view| &view.chats)
                    .find(|one| one.chat == *chat)
                    .map_or(Did::Acted, used),
            ),
            Doing::Answer { .. }
            | Doing::Reply { .. }
            | Doing::Stop { .. }
            | Doing::StartAgain { .. }
            | Doing::Mark { .. }
            | Doing::RemoveThisPhone {} => Some(Did::Acted),
        }
    }

    /// Tells each chat a start of the person's made, once the home shows which one it is.
    fn started_are_shown(&mut self, step: &mut ClientStep) {
        let Some(view) = self.view.as_ref() else {
            return;
        };
        self.started.retain(|action| {
            let chat = view
                .chats
                .iter()
                .find(|one| one.action.as_ref() == Some(action));
            if let Some(chat) = chat {
                step.events.push(ClientEvent::Did { did: used(chat) });
            }
            chat.is_none()
        });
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

/// The person used `chat`.
fn used(chat: &ChatShown) -> Did {
    Did::UsedAChat {
        chat: chat.chat.clone(),
        agent: chat.harness.clone(),
        is_a_task: chat.kind.as_deref() == Some("task"),
    }
}

/// **Whether the page's `doing` may be made from `view`**: whether it allows something, and the
/// home's words the unlock is asked for with.
fn judged(view: &Snapshot, doing: &Doing) -> Result<(bool, String, Named), NotMade> {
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
            let named = Named {
                label: one_line(&choice.label),
                says: one_line(&shown.says),
            };
            Ok((
                choice.allows,
                format!("{}: {}", named.label, named.says),
                named,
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
            Ok((
                false,
                format!("Send this message: {}", one_line(words)),
                Named::none(),
            ))
        }
        Doing::StartChat { project, words } => {
            let shown = view
                .projects
                .iter()
                .find(|one| &one.project == project)
                .ok_or(NotMade::Gone)?;
            // An older home says so of no project, and would refuse it.
            if !shown.starts || words.trim().is_empty() || words.len() > protocol::MOST_WORDS_BYTES
            {
                return Err(NotMade::NotOffered);
            }
            let place = shown.name.as_deref().unwrap_or("your project");
            Ok((
                false,
                one_line(&format!("Start a chat in {place}: {words}")),
                Named::none(),
            ))
        }
        Doing::Stop { chat, run } => {
            let running = view
                .chats
                .iter()
                .any(|one| &one.chat == chat && one.run.as_ref() == Some(run));
            if !running {
                return Err(NotMade::Gone);
            }
            Ok((false, String::new(), Named::none()))
        }
        // It answers nothing: it only sorts what waits, so it needs no unlock.
        Doing::Mark {
            project,
            item,
            digest,
            ..
        } => {
            let shown = view
                .asks
                .iter()
                .find(|one| &one.ask == item && &one.project == project)
                .ok_or(NotMade::Gone)?;
            if &shown.digest != digest {
                return Err(NotMade::Changed);
            }
            Ok((false, String::new(), Named::none()))
        }
        Doing::RemoveThisPhone {} => Ok((
            false,
            "Remove this phone from your computer".to_owned(),
            Named::none(),
        )),
        // Not offered by this app yet: the home would judge each, and this app draws none. The
        // phone's own keys are given and reported by Swift (`give_key`, `key_gone`), never by the
        // page.
        Doing::Reply { .. }
        | Doing::StartAgain { .. }
        | Doing::Start { .. }
        | Doing::UseApprovalKey { .. }
        | Doing::ApprovalKeyGone { .. } => Err(NotMade::NotOffered),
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
        Reading::Shown(ReadShown::Conversation {
            entries,
            earlier,
            from_start,
            cursor,
        }) if what == Reads::Conversation => {
            let mut shown = serde_json::json!({ "entries": entries, "from_start": from_start });
            if let Some(earlier) = earlier {
                shown["earlier"] = earlier.into();
            }
            if let Some(cursor) = cursor {
                shown["cursor"] = serde_json::json!(cursor);
            }
            serde_json::json!({ "masked": true, "shown": shown })
        }
        Reading::Shown(ReadShown::History { rows, earlier }) if what == Reads::History => {
            let mut shown = serde_json::json!({ "rows": rows });
            if let Some(earlier) = earlier {
                shown["earlier"] = earlier.into();
            }
            serde_json::json!({ "masked": true, "shown": shown })
        }
        Reading::OpenOnYourComputer { waits: true, .. } => {
            serde_json::json!({ "masked": false, "waits": true })
        }
        Reading::OpenOnYourComputer {
            from_before: true, ..
        } => serde_json::json!({ "masked": false, "fromBefore": true }),
        Reading::OpenOnYourComputer { .. } => return open_on_your_computer(),
        Reading::TooLarge {} => serde_json::json!({ "masked": false, "tooLarge": true }),
        Reading::Shown(_) | Reading::Gone {} | Reading::Refused { .. } => return None,
    };
    Some(page.to_string())
}

/// The page's `ScreenSaid` of a screen that is on the computer, and of a watch that is over.
const SCREEN_WITHHELD: &str = r#"{"is":"withheld"}"#;
/// The same of one that may be shown by itself soon.
const WITHHELD_FOR_NOW: &str = r#"{"is":"withheld","waits":true}"#;
const SCREEN_ENDED: &str = r#"{"is":"ended"}"#;

/// **What a screen the home sent is to the page**: its `ScreenSaid`, in JSON.
fn screen_for_the_page(screen: ScreenShown) -> String {
    match screen {
        ScreenShown::Shown {
            rows,
            columns,
            cursor,
            learned,
        } => {
            let mut said = serde_json::json!({
                "is": "shown", "rows": rows, "columns": columns, "learned": learned,
            });
            if let Some(cursor) = cursor {
                said["cursor"] = serde_json::json!({ "row": cursor.row, "column": cursor.column });
            }
            said.to_string()
        }
        ScreenShown::OpenOnYourComputer { waits: true, .. } => WITHHELD_FOR_NOW.to_owned(),
        ScreenShown::OpenOnYourComputer {
            from_before: true, ..
        } => r#"{"is":"withheld","fromBefore":true}"#.to_owned(),
        ScreenShown::OpenOnYourComputer { .. } => SCREEN_WITHHELD.to_owned(),
        ScreenShown::TooLarge {} => r#"{"is":"too_large"}"#.to_owned(),
        ScreenShown::Gone {} => r#"{"is":"gone"}"#.to_owned(),
    }
}

/// The page's `FollowSaid` of a conversation it can't follow, and reads by page.
const FOLLOW_REFUSED: &str = r#"{"is":"refused"}"#;

fn refused_to_follow() -> ClientEvent {
    ClientEvent::Conversation {
        said: FOLLOW_REFUSED.to_owned(),
    }
}

/// **What the home said of a conversation followed is to the page**: its `FollowSaid`, in JSON.
fn conversation_for_the_page(shown: Followed) -> String {
    match shown {
        Followed::Start {
            cursor,
            entries,
            earlier,
            from_start,
        } => {
            let mut said = serde_json::json!({
                "is": "start", "cursor": cursor, "entries": entries, "from_start": from_start,
            });
            if let Some(earlier) = earlier {
                said["earlier"] = earlier.into();
            }
            said.to_string()
        }
        Followed::Moved { cursor, entries } => {
            serde_json::json!({ "is": "moved", "cursor": cursor, "entries": entries }).to_string()
        }
        Followed::OpenOnYourComputer { waits: true } => WITHHELD_FOR_NOW.to_owned(),
        Followed::OpenOnYourComputer { waits: false } => SCREEN_WITHHELD.to_owned(),
        Followed::Refused { .. } => FOLLOW_REFUSED.to_owned(),
        Followed::Gone {} => r#"{"is":"gone"}"#.to_owned(),
    }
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

/// The phone's clock, in seconds since 1970: what a day kept is judged by here.
fn wall_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Crockford's base 32, as a ULID writes it.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// **A new ULID**: the time in milliseconds, then 80 random bits, in 26 characters.
pub(crate) fn ulid() -> Option<String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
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
