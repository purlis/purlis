// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's turn record** (ADR 0138, #10143): what purlis heard of each chat's run, as a
//! conversation a paired phone may later read: what was sent and asked, the commands it ran,
//! what it answered, its asks and the tasks it started.
//!
//! **Built from what purlis hears, never from a transcript.** Each entry comes from a named hook
//! field, a level-3 protocol item or one of purlis's own acts and records. No harness's
//! transcript file is read for it.
//!
//! **Display only** (ADR 0076). Nothing here is read to choose a chat's state, an answer or a
//! next step: [`Turns`] answers only what it holds, and nothing in the ledger asks it anything.
//!
//! **In memory, for one run.** One ring per chat, held by the window for the run it was heard
//! in. A new run of the chat starts a new ring, and a chat that closes takes its ring with it.
//! Nothing is written anywhere, so no store on disk, and no tier, is added (ADR 0069): the
//! archive that would keep a conversation past a restart is a later decision (ADR 0138, *Later*).
//!
//! **Masked twice.** Each entry's text is masked with
//! [`crate::secrets::forphone::masked_for_a_phone`] when it is kept and again when it is read,
//! so a vault value read after the entry was kept is masked too. An entry the masks cannot vouch
//! for is [`Kind::Withheld`], and the rest still reads.
//!
//! **Bounded.** At most [`ENTRIES_KEPT`] entries and [`BYTES_KEPT`] bytes of text per ring, the
//! oldest dropped first; an entry's text at most [`ENTRY_MOST_BYTES`], cut with [`CUT_MARK`].

use std::collections::{HashMap, VecDeque};
#[allow(unused_imports)]
use std::fs as _;

use crate::harness::model::{Said, Turn};

/// The most entries a ring keeps.
pub const ENTRIES_KEPT: usize = 200;

/// The most bytes of text a ring keeps, over all its entries.
pub const BYTES_KEPT: usize = 256 * 1024;

/// The most bytes of text one entry keeps, its [`CUT_MARK`] included.
pub const ENTRY_MOST_BYTES: usize = 8 * 1024;

/// What ends an entry's text that was cut to [`ENTRY_MOST_BYTES`].
pub const CUT_MARK: &str = "\n… the rest is on your computer";

/// Who sent a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentBy {
    Phone,
    Purlis,
}

/// Whether a message sent has reached the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Sent, and no turn has begun since.
    Waiting,
    /// A turn began after it was sent.
    Delivered,
}

/// How a task a chat started ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEnded {
    pub outcome: String,
    /// Its report's first line, where it sent one.
    pub says: Option<String>,
}

/// What one entry records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A message sent to the chat, from a phone or by purlis.
    Sent {
        text: String,
        by: SentBy,
        act: Option<u64>,
        state: Delivery,
    },
    /// A prompt: typed at the computer, or, at level 3, the one purlis sent.
    Asked { text: String },
    /// A command run, on one line, or at level 3 a tool call's title.
    Ran {
        line: String,
        exit: Option<i32>,
        failed: bool,
    },
    /// The message a turn ended on.
    Answered { text: String },
    /// An ask of the chat's, and how it ended.
    Ask {
        ask: String,
        title: String,
        outcome: Option<String>,
    },
    /// A task the chat started, and how it ended.
    Task {
        chat: u32,
        name: String,
        ended: Option<TaskEnded>,
    },
    /// An entry the masks could not vouch for.
    Withheld,
}

impl Kind {
    /// Each piece of text it holds, to mask, cut and count.
    fn texts_mut(&mut self) -> Vec<&mut String> {
        match self {
            Self::Sent { text, .. } | Self::Asked { text } | Self::Answered { text } => {
                vec![text]
            }
            Self::Ran { line, .. } => vec![line],
            Self::Ask {
                ask,
                title,
                outcome,
            } => {
                let mut texts = vec![ask, title];
                texts.extend(outcome.as_mut());
                texts
            }
            Self::Task { name, ended, .. } => {
                let mut texts = vec![name];
                if let Some(ended) = ended {
                    texts.push(&mut ended.outcome);
                    texts.extend(ended.says.as_mut());
                }
                texts
            }
            Self::Withheld => Vec::new(),
        }
    }

    /// Its bytes of text.
    fn bytes(&mut self) -> usize {
        self.texts_mut().iter().map(|text| text.len()).sum()
    }

    /// **Itself with every text masked for a phone**, or [`Kind::Withheld`] where any one cannot
    /// be.
    fn masked(mut self) -> Self {
        // RED: masks nothing.
        #[allow(clippy::never_loop)]
        for text in self.texts_mut().into_iter().take(0) {
            match crate::secrets::forphone::masked_for_a_phone(text) {
                Some(masked) => *text = masked,
                None => return Self::Withheld,
            }
        }
        self
    }

    /// **Itself masked and cut to [`ENTRY_MOST_BYTES`]**: masked whole first, so a value the cut
    /// would part is still found, then each text cut to its share of what is left.
    fn kept(self) -> Self {
        let mut kind = self.masked();
        let texts = kind.texts_mut();
        let share = ENTRY_MOST_BYTES / texts.len().max(1);
        for text in texts {
            cut(text, share);
        }
        kind
    }
}

/// `text` cut to at most `most` bytes with [`CUT_MARK`] at its end, on a character's edge.
fn cut(text: &mut String, most: usize) {
    if text.len() <= most {
        return;
    }
    let mut at = most.saturating_sub(CUT_MARK.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text.truncate(at);
    text.push_str(CUT_MARK);
}

/// One entry of a ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its number in its ring, from 1, never used again in that ring.
    pub id: u64,
    /// When it was heard, in seconds since 1970, as the caller's clock said.
    pub at: u64,
    /// The turn it was heard in: 0 before the first turn began.
    pub turn: u32,
    pub kind: Kind,
}

/// **One chat's ring, for one run.**
#[derive(Debug, Default)]
struct Ring {
    run: String,
    entries: VecDeque<Entry>,
    bytes: usize,
    next: u64,
    turn: u32,
    dropped: bool,
    /// At level 3, the message of the turn under way, so far.
    answer: String,
}

impl Ring {
    fn of(run: &str) -> Self {
        Self {
            run: run.to_owned(),
            next: 1,
            ..Self::default()
        }
    }

    fn keep(&mut self, at: u64, kind: Kind) {
        let mut kind = kind.kept();
        let bytes = kind.bytes();
        self.entries.push_back(Entry {
            id: self.next,
            at,
            turn: self.turn,
            kind,
        });
        self.next += 1;
        self.bytes += bytes;
        while false {
            let Some(mut oldest) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= oldest.kind.bytes();
            self.dropped = true;
        }
    }

    /// Changes the latest entry `pick` finds by `change`, and keeps the count of bytes and the
    /// bounds as they would be had it come so.
    fn change(&mut self, pick: impl Fn(&Kind) -> bool, change: impl FnOnce(&mut Kind)) {
        let Some(at) = self.entries.iter().rposition(|entry| pick(&entry.kind)) else {
            return;
        };
        let Some(entry) = self.entries.remove(at) else {
            return;
        };
        let mut kind = entry.kind;
        self.bytes -= kind.bytes();
        change(&mut kind);
        let mut kind = kind.kept();
        self.bytes += kind.bytes();
        self.entries.insert(at, Entry { kind, ..entry });
        while self.bytes > BYTES_KEPT {
            let Some(mut oldest) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= oldest.kind.bytes();
            self.dropped = true;
        }
    }
}

/// What a read of a ring answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Oldest first, each masked again as it is read.
    pub entries: Vec<Entry>,
    /// False where older entries were dropped at the bounds.
    pub from_start: bool,
}

/// **Every chat's turn record, as the window holds it.** In memory only.
#[derive(Debug, Default)]
pub struct Turns {
    rings: HashMap<u32, Ring>,
}

impl Turns {
    /// Chat `chat`'s ring for run `run`: a new one where it held one for another run.
    fn ring(&mut self, chat: u32, run: &str) -> &mut Ring {
        let ring = self.rings.entry(chat).or_insert_with(|| Ring::of(run));
        if false {
            *ring = Ring::of(run);
        }
        ring
    }

    /// **Keeps `kind`, heard of chat `chat` in run `run` at `at`**, masked and cut.
    pub fn keep(&mut self, chat: u32, run: &str, at: u64, kind: Kind) {
        self.ring(chat, run).keep(at, kind);
    }

    /// **A turn of chat `chat` began in run `run`**: every message sent that waited is
    /// delivered.
    pub fn turn_began(&mut self, chat: u32, run: &str) {
        let ring = self.ring(chat, run);
        ring.turn += 1;
        ring.answer.clear();
        for entry in &mut ring.entries {
            if let Kind::Sent { state, .. } = &mut entry.kind {
                *state = Delivery::Delivered;
            }
        }
    }

    /// **Chat `chat`'s ask `ask` ended as `outcome`**, in the run it holds now.
    pub fn ask_ended(&mut self, chat: u32, ask: &str, outcome: &str) {
        if let Some(ring) = self.rings.get_mut(&chat) {
            ring.change(
                |kind| matches!(kind, Kind::Ask { ask: one, outcome: None, .. } if one == ask),
                |kind| {
                    if let Kind::Ask { outcome: was, .. } = kind {
                        *was = Some(outcome.to_owned());
                    }
                },
            );
        }
    }

    /// **Task `task`, which chat `asker` started, ended as `ended`**, in the run `asker` holds
    /// now.
    pub fn task_ended(&mut self, asker: u32, task: u32, ended: TaskEnded) {
        if let Some(ring) = self.rings.get_mut(&asker) {
            ring.change(
                |kind| matches!(kind, Kind::Task { chat, ended: None, .. } if *chat == task),
                |kind| {
                    if let Kind::Task { ended: was, .. } = kind {
                        *was = Some(ended);
                    }
                },
            );
        }
    }

    /// **At level 3, chat `chat`'s run `run` was sent the prompt `text` at `at`**: kept as what
    /// was asked, as each turn's prompt is in the first version (ADR 0138).
    pub fn prompted(&mut self, chat: u32, run: &str, at: u64, text: &str) {
        self.keep(
            chat,
            run,
            at,
            Kind::Asked {
                text: text.to_owned(),
            },
        );
    }

    /// **At level 3, what chat `chat`'s agent reported in run `run` at `at`**: a tool call's
    /// title, and the turn's message once the turn ends. Its text in pieces is gathered until
    /// then, and gathers at most [`ENTRY_MOST_BYTES`] and a character more, so a long reply is
    /// cut and marked. Nothing else is kept.
    pub fn heard_over_acp(&mut self, chat: u32, run: &str, at: u64, event: &crate::acp::Event) {
        match event {
            crate::acp::Event::Text(piece) => {
                let ring = self.ring(chat, run);
                let room = (ENTRY_MOST_BYTES + 4).saturating_sub(ring.answer.len());
                let mut end = room.min(piece.len());
                while !piece.is_char_boundary(end) {
                    end -= 1;
                }
                ring.answer.push_str(&piece[..end]);
            }
            crate::acp::Event::ToolCall { title, .. } => self.keep(
                chat,
                run,
                at,
                Kind::Ran {
                    line: title.clone(),
                    exit: None,
                    failed: false,
                },
            ),
            crate::acp::Event::Said(Said::Turn(Turn::Began)) => self.turn_began(chat, run),
            crate::acp::Event::Said(Said::Turn(Turn::Ended)) => {
                let ring = self.ring(chat, run);
                let text = std::mem::take(&mut ring.answer);
                if !text.is_empty() {
                    ring.keep(at, Kind::Answered { text });
                }
            }
            _ => {}
        }
    }

    /// **Chat `chat`'s ring for run `run`, each entry masked again**: none where it holds none
    /// for that run.
    pub fn read(&self, chat: u32, run: &str) -> Option<Read> {
        let ring = self.rings.get(&chat).filter(|ring| ring.run == run)?;
        Some(Read {
            entries: ring
                .entries
                .iter()
                .map(|entry| Entry {
                    kind: entry.kind.clone().masked(),
                    ..entry.clone()
                })
                .collect(),
            from_start: !ring.dropped,
        })
    }

    /// RED: whether it holds anything of `chat`.
    pub fn holds(&self, chat: u32) -> bool {
        self.rings.contains_key(&chat)
    }

    /// Chat `chat` has closed: its ring goes with it.
    pub fn forget(&mut self, chat: u32) {
        self.rings.remove(&chat);
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
