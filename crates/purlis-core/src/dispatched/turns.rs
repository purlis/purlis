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
//! so a vault value read after the entry was kept is masked too. A read takes its page
//! ([`Turns::take`]) while the caller holds the ledger, and masks it ([`Taken::masked`]) once the
//! caller has let go of it, so masking holds nothing up. An entry the masks cannot vouch
//! for is [`Kind::Withheld`], and the rest still reads.
//!
//! **Masked whole, then cut.** A text is masked before it is cut to [`ENTRY_MOST_BYTES`], so a
//! value the cut would part is masked first. A level-3 reply, gathered in pieces, is gathered
//! past the cut by more than the longest value remembered and [`SHAPE_REACH`], so a value that
//! starts before the cut is whole when it is masked; where that much could not be gathered, or
//! what was gathered of a reply that ran over holds a backslash anywhere, the reply is withheld.
//! That much is counted as the text reads with its percent-encoding and its HTML character
//! references decoded, however long they spell a character ([`goes_far_enough`]).
//! So is a reply parted by the next turn beginning before it ended, or by an event of it that was
//! never heard ([`Turns::missed`]).
//!
//! **A cut entry is vouched for only against the values known when it was cut.** What was cut
//! off is gone, so its kept end could be the head of a value remembered later, which the mask
//! at read can no longer find whole. An entry that was cut is therefore withheld when it is read
//! once any value has been remembered since it was cut ([`crate::secrets::seen::generation`]).
//!
//! **Bounded.** At most [`ENTRIES_KEPT`] entries and [`BYTES_KEPT`] bytes of text per ring, the
//! oldest dropped first; an entry's text at most [`ENTRY_MOST_BYTES`], cut with [`CUT_MARK`]. A
//! page at most [`PAGE_MOST_ENTRIES`] entries and [`PAGE_MOST_BYTES`] bytes of text.
//!
//! **Nothing prints its words.** No type here that holds a chat's text derives `Debug`: each
//! says its shape and numbers, never its text.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use crate::harness::model::{Said, Turn};

/// The most entries a ring keeps.
pub const ENTRIES_KEPT: usize = 200;

/// The most bytes of text a ring keeps, over all its entries.
pub const BYTES_KEPT: usize = 256 * 1024;

/// The most entries one page of a ring holds.
pub const PAGE_MOST_ENTRIES: usize = 50;

/// The most bytes of text one page of a ring holds, over all its entries.
pub const PAGE_MOST_BYTES: usize = 64 * 1024;

/// The most bytes of text one entry keeps, its [`CUT_MARK`] included.
pub const ENTRY_MOST_BYTES: usize = 8 * 1024;

/// What ends an entry's text that was cut to [`ENTRY_MOST_BYTES`].
pub const CUT_MARK: &str = "\n… the rest is on your computer";

/// **How far past the cut a level-3 reply is gathered for credential shapes**: more than
/// any real instance of a shape of [`crate::secretshape`] needs to be found, but for the one named
/// below, so a real credential that starts before the cut shows enough of itself to be masked.
///
/// **Not more than every match needs.** Some shapes have a middle with no bound (the words of a
/// private key's first line, the first part of a JWT, the blanks around an assignment's sign), so
/// a text made to match can need more than this reach. The one real credential that can is a JWT
/// whose first part carries a chain of certificates, and all that is then kept of it is from that
/// part, which holds no secret.
///
/// **It counts bytes as written, and only for a text with no backslash.** A shape is also read
/// through a text's backslashes: through its escapes, two rounds deep, where one character can
/// take over a hundred bytes, and across a backslash that ends a line, with any blanks and line
/// breaks after it, which read as nothing ([`crate::secretshape`]). Either can stretch a shape
/// that starts anywhere before the cut past any reach, so a reply that ran over and holds a
/// backslash anywhere in what was gathered of it is withheld instead.
pub const SHAPE_REACH: usize = 1024;

/// The most bytes of a level-3 reply gathered, whatever the longest value remembered.
const GATHER_MOST: usize = 64 * 1024;

/// How many runs a chat's ring remembers it moved past, so a late event of one is ignored.
const RUNS_PASSED: usize = 8;

/// **How far past the cut a reply must reach to be vouched for**: `longest`, the longest value
/// remembered, and [`SHAPE_REACH`]. Past every bound once a value could not be remembered.
fn reach(longest: Option<usize>) -> usize {
    longest.unwrap_or(0).saturating_add(SHAPE_REACH)
}

/// **Whether `text`, masked and of a reply that ran over, goes on far enough past the cut** for a
/// value or a shape that starts before the cut to be whole in it, given that `longest` is the
/// longest value remembered: as it is written, and as each encoding in it reads, where a character
/// may be spelled in any number of bytes. A value that ran on past the end of `text` would fill
/// every byte from the cut on, decoded, so none does where more are there than a value holds.
fn goes_far_enough(text: &str, longest: Option<usize>) -> bool {
    let cut = ENTRY_MOST_BYTES - CUT_MARK.len();
    let needed = reach(longest).saturating_add(CUT_MARK.len());
    if !crate::secrets::forphone::ON {
        return text.len() >= cut.saturating_add(needed);
    }
    crate::secrets::forphone::fewest_bytes_from(text, cut).is_some_and(|held| held >= needed)
}

/// **What the process remembers, as a reply is judged by it**: the generation is read first, so a
/// value remembered between the two reads, or at any time after them, is newer than it, and a
/// reply cut under it is withheld when it is read. Read the other way round, a new generation
/// would vouch for a longest value read before it.
#[derive(Clone, Copy)]
struct Known {
    /// The [`crate::secrets::seen::generation`].
    generation: u64,
    /// The longest value remembered ([`crate::secrets::seen::longest`]).
    longest: Option<usize>,
}

impl Known {
    fn now() -> Self {
        Self::read_with(|| {})
    }

    /// [`Self::now`], with `between` run between its two reads.
    fn read_with(between: impl FnOnce()) -> Self {
        let generation = crate::secrets::seen::generation();
        between();
        let longest = crate::secrets::seen::longest();
        Self {
            generation,
            longest,
        }
    }
}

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
#[derive(Clone, PartialEq, Eq)]
pub struct TaskEnded {
    pub outcome: String,
    /// Its report's first line, where it sent one.
    pub says: Option<String>,
}

impl fmt::Debug for TaskEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskEnded")
            .field("says", &self.says.is_some())
            .finish_non_exhaustive()
    }
}

/// What one entry records.
#[derive(Clone, PartialEq, Eq)]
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

impl fmt::Debug for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sent { by, act, state, .. } => f
                .debug_struct("Sent")
                .field("by", by)
                .field("act", act)
                .field("state", state)
                .finish_non_exhaustive(),
            Self::Asked { .. } => f.debug_struct("Asked").finish_non_exhaustive(),
            Self::Ran { exit, failed, .. } => f
                .debug_struct("Ran")
                .field("exit", exit)
                .field("failed", failed)
                .finish_non_exhaustive(),
            Self::Answered { .. } => f.debug_struct("Answered").finish_non_exhaustive(),
            Self::Ask { outcome, .. } => f
                .debug_struct("Ask")
                .field("ended", &outcome.is_some())
                .finish_non_exhaustive(),
            Self::Task { chat, ended, .. } => f
                .debug_struct("Task")
                .field("chat", chat)
                .field("ended", ended)
                .finish_non_exhaustive(),
            Self::Withheld => f.debug_struct("Withheld").finish(),
        }
    }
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
        for text in self.texts_mut() {
            match crate::secrets::forphone::masked_for_a_phone(text) {
                Some(masked) => *text = masked,
                None => return Self::Withheld,
            }
        }
        self
    }

    /// **Itself masked and cut to [`ENTRY_MOST_BYTES`]**, and whether any text was cut: masked
    /// whole first, so a value the cut would part is still found, then each text cut to its
    /// share of what is left. A command is put on one line, and masked again on it.
    fn kept(self) -> (Self, bool) {
        let mut kind = self.masked();
        if let Self::Ran { line, .. } = &mut kind
            && line.contains(['\n', '\r'])
        {
            *line = line.replace(['\n', '\r'], " ");
            kind = kind.masked();
        }
        let texts = kind.texts_mut();
        let share = ENTRY_MOST_BYTES / texts.len().max(1);
        let mut was_cut = false;
        for text in texts {
            was_cut |= cut(text, share);
        }
        (kind, was_cut)
    }
}

/// `text` cut to at most `most` bytes with [`CUT_MARK`] at its end, on a character's edge; true
/// where it was cut.
///
/// No mark follows another: a text cut before is cut again only where it is longer than
/// `most`, so it is cut at or before `most` less a mark, which is before where its own mark
/// starts, and its mark goes with what is cut off.
fn cut(text: &mut String, most: usize) -> bool {
    if text.len() <= most {
        return false;
    }
    let mut at = most.saturating_sub(CUT_MARK.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text.truncate(at);
    text.push_str(CUT_MARK);
    true
}

/// One entry of a ring.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its number in its ring, from 1, never used again in that ring.
    pub id: u64,
    /// When it was heard, in seconds since 1970, as the caller's clock said.
    pub at: u64,
    /// The turn it was heard in: 0 before the first turn began.
    pub turn: u32,
    pub kind: Kind,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("at", &self.at)
            .field("turn", &self.turn)
            .field("kind", &self.kind)
            .finish()
    }
}

/// An entry as its ring holds it.
struct Held {
    entry: Entry,
    /// Where its text was cut, or ran past what was gathered of it, the
    /// [`crate::secrets::seen::generation`] it was masked under before the cut: past it, what was
    /// cut off could have ended a value now remembered.
    cut_under: Option<u64>,
}

/// **One chat's ring, for one run.**
#[derive(Default)]
struct Ring {
    run: String,
    /// The runs of the chat this ring's run followed, the newest last, at most [`RUNS_PASSED`].
    passed: VecDeque<String>,
    held: VecDeque<Held>,
    bytes: usize,
    next: u64,
    turn: u32,
    dropped: bool,
    /// At level 3, the message of the turn under way, so far.
    answer: String,
    /// Whether that message ran past what was gathered of it.
    answer_ran_over: bool,
    /// Whether the next turn began before that message ended, or something of it was missed
    /// ([`Turns::missed`]), so what follows of it would be gathered from its middle: nothing more
    /// of it is, and it is kept as withheld.
    answer_parted: bool,
}

impl fmt::Debug for Ring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ring")
            .field("run", &self.run)
            .field("entries", &self.held.len())
            .field("bytes", &self.bytes)
            .field("next", &self.next)
            .field("turn", &self.turn)
            .field("dropped", &self.dropped)
            .field("answer_bytes", &self.answer.len())
            .finish_non_exhaustive()
    }
}

impl Ring {
    fn of(run: &str, passed: VecDeque<String>) -> Self {
        Self {
            run: run.to_owned(),
            passed,
            next: 1,
            ..Self::default()
        }
    }

    /// Keeps `kind`, heard at `at` in turn `turn`, masked and cut; `generation` is the one read
    /// before its text was first masked, and `ran_over` whether its text had already lost its
    /// end: it then counts as cut, though its masks left it too short to be cut here.
    fn keep(&mut self, at: u64, turn: u32, kind: Kind, generation: u64, ran_over: bool) {
        let (mut kind, was_cut) = kind.kept();
        let bytes = kind.bytes();
        self.held.push_back(Held {
            entry: Entry {
                id: self.next,
                at,
                turn,
                kind,
            },
            cut_under: (was_cut || ran_over).then_some(generation),
        });
        self.next += 1;
        self.bytes += bytes;
        self.drop_past_bounds();
    }

    /// Drops the oldest entries until the ring is within its bounds.
    fn drop_past_bounds(&mut self) {
        while self.held.len() > ENTRIES_KEPT || self.bytes > BYTES_KEPT {
            let Some(mut oldest) = self.held.pop_front() else {
                break;
            };
            self.bytes -= oldest.entry.kind.bytes();
            self.dropped = true;
        }
    }

    /// Changes the latest entry `pick` finds by `change`, and keeps the count of bytes and the
    /// bounds as they would be had it come so. An entry cut before a value was remembered is
    /// withheld in place of changed, as what was cut off cannot be masked again.
    fn change(&mut self, pick: impl Fn(&Kind) -> bool, change: impl FnOnce(&mut Kind)) {
        let generation = crate::secrets::seen::generation();
        let Some(at) = self.held.iter().rposition(|held| pick(&held.entry.kind)) else {
            return;
        };
        let Some(Held { entry, cut_under }) = self.held.remove(at) else {
            return;
        };
        let mut kind = entry.kind;
        self.bytes -= kind.bytes();
        let (mut kind, cut_under) = if cut_under.is_some_and(|under| under != generation) {
            (Kind::Withheld, None)
        } else {
            change(&mut kind);
            let (kind, was_cut) = kind.kept();
            (kind, cut_under.or(was_cut.then_some(generation)))
        };
        self.bytes += kind.bytes();
        self.held.insert(
            at,
            Held {
                entry: Entry { kind, ..entry },
                cut_under,
            },
        );
        self.drop_past_bounds();
    }
}

/// Which page of a ring is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    /// The newest entries.
    #[default]
    Newest,
    /// The newest entries older than the one of this id.
    Before(u64),
    /// The oldest entries newer than the one of this id.
    After(u64),
}

/// **A page taken from a ring and not yet masked for its read**: its words are reached only
/// through [`Self::masked`].
pub struct Taken {
    /// Each entry, with the generation it was cut under where it was cut ([`Held::cut_under`]).
    held: Vec<(Entry, Option<u64>)>,
    older_held: bool,
    from_start: bool,
}

impl fmt::Debug for Taken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Taken")
            .field("entries", &self.held.len())
            .field("older_held", &self.older_held)
            .field("from_start", &self.from_start)
            .finish()
    }
}

impl Taken {
    /// **The page, each entry masked again.** An entry that was cut is withheld once a value was
    /// remembered since.
    pub fn masked(self) -> Read {
        self.masked_under(crate::secrets::seen::generation)
    }

    /// [`Self::masked`], as though `generation` answered how what is remembered stands. It is
    /// asked after the entry is masked, so a value remembered while it was is newer than the cut.
    fn masked_under(self, generation: impl Fn() -> u64) -> Read {
        let earlier = self
            .held
            .first()
            .filter(|_| self.older_held)
            .map(|(entry, _)| entry.id);
        Read {
            entries: self
                .held
                .into_iter()
                .map(|(entry, cut_under)| {
                    let kind = entry.kind.masked();
                    let vouched = cut_under.is_none_or(|under| under == generation());
                    Entry {
                        kind: if vouched { kind } else { Kind::Withheld },
                        ..entry
                    }
                })
                .collect(),
            earlier,
            from_start: self.from_start,
        }
    }
}

/// What a read of a ring answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Oldest first, each masked again as it is read.
    pub entries: Vec<Entry>,
    /// The id of the first of them, where the ring holds older ones: what to read
    /// [`Page::Before`] for those.
    pub earlier: Option<u64>,
    /// False where older entries were dropped at the bounds.
    pub from_start: bool,
}

/// **Every chat's turn record, as the window holds it.** In memory only.
#[derive(Default)]
pub struct Turns {
    rings: HashMap<u32, Ring>,
    /// The chats that closed, whose late events are ignored. A chat's number is dealt once in a
    /// launch, so none comes back under one.
    forgotten: HashSet<u32>,
}

impl fmt::Debug for Turns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Turns")
            .field("rings", &self.rings)
            .field("forgotten", &self.forgotten.len())
            .finish()
    }
}

impl Turns {
    /// **Chat `chat`'s ring for run `run`**: a new one where it held one for another run, and
    /// none for a chat that closed or a run the chat has moved past, whose event came late.
    fn ring(&mut self, chat: u32, run: &str) -> Option<&mut Ring> {
        if self.forgotten.contains(&chat) {
            return None;
        }
        let ring = self
            .rings
            .entry(chat)
            .or_insert_with(|| Ring::of(run, VecDeque::new()));
        if ring.run != run {
            if ring.passed.iter().any(|passed| passed == run) {
                return None;
            }
            let mut passed = std::mem::take(&mut ring.passed);
            passed.push_back(std::mem::take(&mut ring.run));
            while passed.len() > RUNS_PASSED {
                passed.pop_front();
            }
            *ring = Ring::of(run, passed);
        }
        Some(ring)
    }

    /// **Keeps `kind`, heard of chat `chat` in run `run` at `at`**, masked and cut.
    pub fn keep(&mut self, chat: u32, run: &str, at: u64, kind: Kind) {
        let generation = crate::secrets::seen::generation();
        if let Some(ring) = self.ring(chat, run) {
            let turn = ring.turn;
            ring.keep(at, turn, kind, generation, false);
        }
    }

    /// **A turn of chat `chat` began in run `run`**: every message sent that waited is
    /// delivered. A level-3 message heard in part before it began is parted: nothing more of it
    /// is gathered, and it is kept as withheld when its turn ends.
    pub fn turn_began(&mut self, chat: u32, run: &str) {
        let Some(ring) = self.ring(chat, run) else {
            return;
        };
        ring.turn += 1;
        ring.answer_parted |= !ring.answer.is_empty() || ring.answer_ran_over;
        ring.answer.clear();
        ring.answer_ran_over = false;
        for held in &mut ring.held {
            if let Kind::Sent { state, .. } = &mut held.entry.kind {
                *state = Delivery::Delivered;
            }
        }
    }

    /// **At level 3, something chat `chat`'s agent reported in run `run` was never heard**, as an
    /// event dropped while too many were unread ([`crate::acp::Chat::events_dropped`]): the reply
    /// under way, or the next one where none is, may have a hole in it, so nothing more of it is
    /// gathered, and it is kept as withheld when its turn ends.
    ///
    /// **The count moves before the hole is reached.** An event is dropped behind those still
    /// unread, so the reply that ends next may be an older, whole one, which would take the mark
    /// with it. Whoever feeds the record compares the count after it receives each event and
    /// before it passes it on, and once it has moved calls this before each event, until it has
    /// found nothing left unread, and once more then.
    pub fn missed(&mut self, chat: u32, run: &str) {
        if let Some(ring) = self.ring(chat, run) {
            ring.answer_parted = true;
            ring.answer.clear();
            ring.answer_ran_over = false;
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
    /// was asked, as each turn's prompt is in the first version (ADR 0138), in the turn it
    /// opens, since that turn begins only once it is sent.
    pub fn prompted(&mut self, chat: u32, run: &str, at: u64, text: &str) {
        let generation = crate::secrets::seen::generation();
        if let Some(ring) = self.ring(chat, run) {
            let turn = ring.turn.saturating_add(1);
            let text = text.to_owned();
            ring.keep(at, turn, Kind::Asked { text }, generation, false);
        }
    }

    /// **At level 3, what chat `chat`'s agent reported in run `run` at `at`**: a tool call's
    /// title, and the turn's message once the turn ends. Its text in pieces is gathered until
    /// then, to twice [`ENTRY_MOST_BYTES`], the longest value remembered and [`SHAPE_REACH`]
    /// (at most 64 KiB), masked whole, then cut and marked. Once a message runs past what is
    /// gathered, nothing more of it is. A message that ran past what was gathered is withheld
    /// where what was gathered of it holds a backslash anywhere, as a shape is read through a
    /// backslash further than any reach, or where, once masked and however it is read, it does not
    /// reach the longest value remembered and [`SHAPE_REACH`] past the cut
    /// ([`goes_far_enough`]), as a value at the cut could then run on past its end. A message
    /// parted by the next turn beginning before it ended is withheld, and nothing more of it is
    /// gathered. Nothing else is kept.
    pub fn heard_over_acp(&mut self, chat: u32, run: &str, at: u64, event: &crate::acp::Event) {
        self.heard_over_acp_as(chat, run, at, event, Known::now());
    }

    /// [`Self::heard_over_acp`], as though `known` were what the process remembers.
    fn heard_over_acp_as(
        &mut self,
        chat: u32,
        run: &str,
        at: u64,
        event: &crate::acp::Event,
        known: Known,
    ) {
        match event {
            crate::acp::Event::Text(piece) => {
                let Some(ring) = self.ring(chat, run) else {
                    return;
                };
                // Once the reply ran over, nothing more of it is gathered, though a longer value
                // remembered since would make room: what came after the drop would join the
                // text across a hole, where a value the hole parts is never found whole.
                if ring.answer_ran_over || ring.answer_parted {
                    return;
                }
                let most = ENTRY_MOST_BYTES
                    .saturating_add(reach(known.longest))
                    .saturating_mul(2)
                    .min(GATHER_MOST);
                let room = most.saturating_sub(ring.answer.len());
                let mut end = room.min(piece.len());
                while !piece.is_char_boundary(end) {
                    end -= 1;
                }
                ring.answer.push_str(&piece[..end]);
                ring.answer_ran_over |= end < piece.len();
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
                let Some(ring) = self.ring(chat, run) else {
                    return;
                };
                let text = std::mem::take(&mut ring.answer);
                let ran_over = std::mem::take(&mut ring.answer_ran_over);
                let parted = std::mem::take(&mut ring.answer_parted);
                let kind = if parted || (ran_over && text.contains('\\')) {
                    Kind::Withheld
                } else if text.is_empty() {
                    return;
                } else {
                    match (Kind::Answered { text }).masked() {
                        Kind::Answered { text }
                            if ran_over && !goes_far_enough(&text, known.longest) =>
                        {
                            Kind::Withheld
                        }
                        kind => kind,
                    }
                };
                let turn = ring.turn;
                ring.keep(at, turn, kind, known.generation, ran_over);
            }
            _ => {}
        }
    }

    /// **The page `page` of chat `chat`'s ring for run `run`**, to be masked once the caller has
    /// let go of the ledger: none where it holds no ring for that run. At most
    /// [`PAGE_MOST_ENTRIES`] entries and [`PAGE_MOST_BYTES`] bytes of text.
    pub fn take(&self, chat: u32, run: &str, page: Page) -> Option<Taken> {
        self.take_at_most(chat, run, page, PAGE_MOST_ENTRIES, PAGE_MOST_BYTES)
    }

    fn take_at_most(
        &self,
        chat: u32,
        run: &str,
        page: Page,
        most_entries: usize,
        most_bytes: usize,
    ) -> Option<Taken> {
        let ring = self.rings.get(&chat).filter(|ring| ring.run == run)?;
        // Ids only go up in a ring, so its entries stand in their order.
        let (from, to) = match page {
            Page::Newest => (0, ring.held.len()),
            Page::Before(id) => (0, ring.held.partition_point(|held| held.entry.id < id)),
            Page::After(id) => (
                ring.held.partition_point(|held| held.entry.id <= id),
                ring.held.len(),
            ),
        };
        let mut left = most_bytes;
        let mut fits = |at: &usize| {
            let bytes = ring.held[*at].entry.kind.clone().bytes();
            let fits = bytes <= left;
            left = left.saturating_sub(bytes);
            fits
        };
        let (first, last) = if matches!(page, Page::After(_)) {
            let taken = (from..to).take(most_entries).take_while(&mut fits).count();
            (from, from + taken)
        } else {
            let taken = (from..to)
                .rev()
                .take(most_entries)
                .take_while(&mut fits)
                .count();
            (to - taken, to)
        };
        Some(Taken {
            held: ring
                .held
                .range(first..last)
                .map(|held| (held.entry.clone(), held.cut_under))
                .collect(),
            older_held: first > 0,
            from_start: !ring.dropped,
        })
    }

    /// The whole of chat `chat`'s ring for run `run`, masked.
    #[cfg(test)]
    fn read(&self, chat: u32, run: &str) -> Option<Read> {
        self.read_under(chat, run, crate::secrets::seen::generation())
    }

    /// [`Self::read`], as though `generation` were what is remembered now.
    #[cfg(test)]
    fn read_under(&self, chat: u32, run: &str, generation: u64) -> Option<Read> {
        self.take_at_most(chat, run, Page::Newest, usize::MAX, usize::MAX)
            .map(|taken| taken.masked_under(|| generation))
    }

    /// Chat `chat` has closed: its ring goes with it, and what is heard of it later is ignored.
    pub fn forget(&mut self, chat: u32) {
        self.rings.remove(&chat);
        self.forgotten.insert(chat);
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
