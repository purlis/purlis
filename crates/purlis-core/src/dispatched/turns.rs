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
//! **Masked again only once what is remembered moved** (#10349). A read keeps what the masks made of
//! each entry ([`AsRead`]) with the [`crate::secrets::seen::generation`] it was made under, and the
//! next read takes it only while that is the generation still. The masks always go over the entry's
//! own text, never over what an earlier read made of it, so a longer value remembered later is
//! found whole. An entry withheld where the masks had only so long ([`TakenToFollow::masked`]) is not
//! kept, as there may only have been too little time. A page is of one generation: where that moves
//! while it is masked, it is masked afresh ([`MASKED_AT_MOST`]).
//!
//! **Masked whole, then cut.** A text is masked before it is cut to [`ENTRY_MOST_BYTES`], so a
//! value the cut would part is masked first. A level-3 reply, gathered in pieces, is gathered
//! past the cut by more than the longest value remembered and [`SHAPE_REACH`], so a value that
//! starts before the cut is whole when it is masked; where that much could not be gathered, or
//! what was gathered of a reply that ran over holds a backslash anywhere, the reply is withheld.
//! That much is counted as the text reads with its percent-encoding and its HTML character
//! references decoded, however long they spell a character ([`goes_far_enough`]).
//! So is a reply parted by the next turn beginning before it ended, or by an event of it that was
//! never heard ([`Turns::missed`]). A text a hook had already cut is held to the same rule
//! ([`Masked::may_be_cut`]).
//!
//! **A level-3 turn's final message is the last text of the turn**: what the agent wrote after
//! its last tool call that text followed, and not the first of everything it wrote. A value that
//! runs from the text before into it would lose its head, so such a message is withheld, and one
//! that had text before it counts as cut.
//!
//! **Fed by the window** (#10244): the hooks its chats' harnesses run, and what purlis sends,
//! shows and records itself, in `dispatched.rs` of the app; at level 3, each event with the count
//! of those dropped before it ([`crate::acp::Heard`]).
//!
//! **A cut entry is vouched for only against the values known when it was cut.** What was cut
//! off is gone, so its kept end could be the head of a value remembered later, which the mask
//! at read can no longer find whole. An entry that was cut is therefore withheld when it is read
//! once any value has been remembered since it was cut ([`crate::secrets::seen::generation`]).
//!
//! So is one whose words were changed as they were put on one line: a value that held a line break
//! or other white space there no longer stands in it as it is remembered.
//!
//! **Masked before any lock is taken.** Finding every value in a text takes time, and the ledger
//! that holds this record is one lock for the whole project. So the record takes its words only
//! as [`Masked`], made before the ledger is taken; what a level-3 turn's end lets go of is handed
//! back as [`Unmasked`], to be masked once the ledger is let go and kept by [`Turns::keep_heard`].
//!
//! **Bounded.** At most [`ENTRIES_KEPT`] entries and [`BYTES_KEPT`] bytes of text per ring, the
//! oldest dropped first; an entry's text at most [`ENTRY_MOST_BYTES`], cut with [`CUT_MARK`]. A
//! page at most [`PAGE_MOST_ENTRIES`] entries and [`PAGE_MOST_BYTES`] bytes of text.
//!
//! **Followed by a cursor** (#10351, ADR 0135): each ring counts what is added to it and changed in
//! it, and has an epoch, a random id, which is another one whenever what a reader holds could no
//! longer be put right by what moved: a new run, a value learned to mask, an entry taken back.
//! [`Turns::take_followed`] answers a [`Cursor`] with the whole of what moved after it, or with the
//! newest page to start again from. Whoever follows a chat is told as its ring moves
//! ([`Turns::wake`]), from inside the ledger, and only that it did.
//!
//! **Nothing prints its words.** No type here that holds a chat's text derives `Debug`: each
//! says its shape and numbers, never its text.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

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

/// The most bytes of masked text kept for the next read, over every entry of every chat, where it is
/// not the entry's own text. Of one chat it is at most [`BYTES_KEPT`], as none longer than the
/// text it stands for is kept.
pub const MASKED_KEPT: usize = 4 * 1024 * 1024;

/// How many times a page is masked before it is withheld: each time but the first because a value
/// was remembered meanwhile.
const MASKED_AT_MOST: usize = 5;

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
/// **It counts bytes as the masks read them** ([`crate::secrets::forphone::fewest_bytes_from`]), and
/// only for a text with no backslash: a reply that ran over and holds one anywhere in what was
/// gathered of it is withheld.
///
/// **A private key's block is not held to it**: a message that a block runs into from the text
/// before it is looked for over all of that text that was gathered
/// ([`crate::secrets::forphone::a_key_runs_in_from`]).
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

/// **`kind` masked, or withheld where `ran_over` says its text had lost its end and what is left
/// cannot be vouched for**: it holds a backslash anywhere, as a shape is read through one further
/// than any reach, or, once masked and however it is read, it does not reach the longest value
/// remembered and [`SHAPE_REACH`] past the cut ([`goes_far_enough`]), as a value at the cut could
/// then run on past its end.
fn vouched_for(mut kind: Kind, ran_over: bool, known: Known) -> Kind {
    if !ran_over {
        return kind.masked();
    }
    if kind.texts_mut().iter().any(|text| text.contains('\\')) {
        return Kind::Withheld;
    }
    let mut kind = kind.masked();
    if !goes_far_enough(&kind.joined(), known.longest) {
        return Kind::Withheld;
    }
    kind
}

/// **Whether a value or a shape runs from `before` into `text`**, which was written right after
/// it: masked together, the end is not what `text` is masked alone. Its head would be left out of
/// the message, and its tail shown.
fn runs_in_from(before: &str, text: &str) -> bool {
    use crate::secrets::forphone::masked_for_a_phone;
    if before.is_empty() || text.is_empty() {
        return false;
    }
    match (
        masked_for_a_phone(&format!("{before}{text}")),
        masked_for_a_phone(text),
    ) {
        (Some(both), Some(alone)) => !both.ends_with(&alone),
        _ => true,
    }
}

/// Cuts `text` from its start to at most `most` bytes, on a character's edge.
fn keep_end(text: &mut String, most: usize) {
    let mut from = text.len().saturating_sub(most);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    text.drain(..from);
}

/// **Cuts `before`, the text a message came after, to an end as long as [`reach`]**, however it is
/// read ([`crate::secrets::forphone::fewest_bytes_from`]), so a value that runs into the message
/// from it is whole in the two. One whose readings cannot be counted is left as long as it is.
/// False where it was itself cut to [`GATHER_MOST`], and does not go back that far or cannot be
/// counted.
fn keep_what_reaches(before: &mut String, longest: Option<usize>) -> bool {
    let needed = reach(longest);
    if needed > GATHER_MOST {
        return false;
    }
    // What was gathered of it is cut on a character's edge, so it may be a little under the most.
    let is_whole = before.len() + char::MAX.len_utf8() <= GATHER_MOST;
    let mut most = needed;
    loop {
        let mut from = before.len().saturating_sub(most);
        while !before.is_char_boundary(from) {
            from -= 1;
        }
        match crate::secrets::forphone::fewest_bytes_from(before, from) {
            None => return is_whole,
            Some(held) if held >= needed => {
                before.drain(..from);
                return true;
            }
            Some(_) if from == 0 => return is_whole,
            Some(_) => most = most.saturating_mul(2),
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
    /// Sent, and not known to have reached the chat.
    Waiting,
    /// A phone's message once the chat's hook read it, and purlis's own line once a turn began
    /// after it.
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
        /// The id of the phone's action that sent it, where one did.
        action: Option<String>,
        state: Delivery,
    },
    /// A prompt: typed at the computer, or, at level 3, the one purlis sent. A prompt nobody
    /// typed is not kept ([`Masked::asked`]).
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
            Self::Sent {
                by, action, state, ..
            } => f
                .debug_struct("Sent")
                .field("by", by)
                .field("action", action)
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

    /// Its texts, one after another.
    fn joined(&mut self) -> String {
        self.texts_mut()
            .into_iter()
            .map(|text| text.as_str())
            .collect()
    }

    /// **Itself with every text masked for a phone**, or [`Kind::Withheld`] where any one cannot
    /// be.
    fn masked(self) -> Self {
        self.masked_with(crate::secrets::forphone::masked_for_a_phone)
    }

    /// [`Self::masked`], each text by `mask`.
    fn masked_with(mut self, mask: impl Fn(&str) -> Option<String>) -> Self {
        for text in self.texts_mut() {
            match mask(text) {
                Some(masked) => *text = masked,
                None => return Self::Withheld,
            }
        }
        self
    }

    /// **Itself masked and cut to [`ENTRY_MOST_BYTES`]**, and whether any text was cut: masked
    /// whole first, so a value the cut would part is still found, then each text cut to its
    /// share of what is left. A command is put on one line, and masked again on it. One that was
    /// not on one line counts as cut: a value of several lines is not found on it later.
    fn kept(self) -> (Self, bool) {
        let mut kind = self.masked();
        let mut was_joined = false;
        if let Self::Ran { line, .. } = &mut kind
            && line.contains(['\n', '\r'])
        {
            *line = line.replace(['\n', '\r'], " ");
            was_joined = true;
            kind = kind.masked();
        }
        let was_cut = kind.cut_to_share();
        (kind, was_cut || was_joined)
    }

    /// Cuts each text to its share of [`ENTRY_MOST_BYTES`]; true where any was cut.
    fn cut_to_share(&mut self) -> bool {
        let texts = self.texts_mut();
        let share = ENTRY_MOST_BYTES / texts.len().max(1);
        let mut was_cut = false;
        for text in texts {
            was_cut |= cut(text, share);
        }
        was_cut
    }
}

/// The bytes of masked text kept, of [`MASKED_KEPT`] in all.
struct Room {
    most: usize,
    taken: AtomicUsize,
}

static ROOM: Room = Room::of(MASKED_KEPT);

impl Room {
    const fn of(most: usize) -> Self {
        Self {
            most,
            taken: AtomicUsize::new(0),
        }
    }
}

/// Texts the masks made, which take of [`Room`] for as long as they are kept.
struct Texts {
    texts: Vec<Box<str>>,
    bytes: usize,
    room: &'static Room,
}

impl Texts {
    /// `texts`, or none where `room` has too little left.
    fn kept_in(room: &'static Room, texts: Vec<Box<str>>) -> Option<Self> {
        let bytes = texts.iter().map(|text| text.len()).sum();
        room.taken
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |taken| {
                taken.checked_add(bytes).filter(|all| *all <= room.most)
            })
            .ok()?;
        Some(Self { texts, bytes, room })
    }
}

impl Drop for Texts {
    fn drop(&mut self) {
        self.room.taken.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// What the masks made of an entry's texts.
enum Made {
    /// The texts as they are: they hide nothing.
    AsItIs,
    /// These in their place.
    Hidden(Texts),
    /// Nothing that may be shown.
    Withheld,
}

/// **What a read made of one entry's texts**, for the next read of the same ones: the entry is given
/// another as its texts change ([`Ring::change`]), so what a read under way makes of the old ones
/// is let go of with them. A read keeps it with no hold of the ledger.
#[derive(Clone, Default)]
struct AsRead(Arc<Mutex<Option<(u64, Made)>>>);

impl AsRead {
    fn held(&self) -> MutexGuard<'_, Option<(u64, Made)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `kind` as it was masked under `now`: none where it was not.
    fn under(&self, now: u64, kind: &Kind) -> Option<Kind> {
        let held = self.held();
        let (_, made) = held.as_ref().filter(|(under, _)| *under == now)?;
        let mut kind = kind.clone();
        match made {
            Made::AsItIs => {}
            Made::Withheld => return Some(Kind::Withheld),
            Made::Hidden(kept) => {
                for (text, masked) in kind.texts_mut().into_iter().zip(&kept.texts) {
                    *text = masked.to_string();
                }
            }
        }
        Some(kind)
    }

    /// Keeps `masked`, which the masks made of `kind` under `now`, within `room`. Nothing is kept
    /// where it is longer than `kind`, or where there is no room: it is then masked at each read.
    fn keep(&self, now: u64, kind: &Kind, masked: &Kind, room: &'static Room) {
        // What it held gives its room back first.
        *self.held() = None;
        let made = if masked == kind {
            Made::AsItIs
        } else if *masked == Kind::Withheld {
            Made::Withheld
        } else {
            let mut masked = masked.clone();
            if masked.bytes() > kind.clone().bytes() {
                return;
            }
            let texts = masked.texts_mut().into_iter();
            let texts = texts.map(|text| text.as_str().into()).collect();
            let Some(texts) = Texts::kept_in(room, texts) else {
                return;
            };
            Made::Hidden(texts)
        };
        *self.held() = Some((now, made));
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

/// The first line of `text` that is not blank, trimmed.
fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// **Whether the first line of `report` may hold the head of a value cut in two**, where purlis
/// made it from a long last message and cut its middle out
/// ([`crate::handback::its_middle_may_be_cut_at`]). A value remembered between the two is not
/// found in the report, as only its head is there.
///
/// It may where the line ends at the cut, and where the longest value remembered, `longest`,
/// reaches from the line to the cut over the lines between them.
fn first_line_may_be_parted(report: &str, longest: Option<usize>) -> bool {
    let report = report.trim();
    let Some(cut_at) = crate::handback::its_middle_may_be_cut_at(report) else {
        return false;
    };
    let line_ends = report.find('\n').unwrap_or(report.len());
    let between = cut_at.saturating_sub(line_ends);
    between == 0 || longest.is_some_and(|longest| longest > between)
}

/// **An entry's words, masked and cut before the record is reached for**: the only form it takes
/// them in, so nothing is masked while the ledger is held.
#[derive(Debug, Clone)]
pub struct Masked {
    kind: Kind,
    /// The [`crate::secrets::seen::generation`] read before its words were masked.
    under: u64,
    /// Whether any of its words were cut or put on one line, here or before they came.
    cut: bool,
}

impl Masked {
    /// `kind`, masked whole, then cut.
    pub fn of(kind: Kind) -> Self {
        Self::under(kind, crate::secrets::seen::generation(), false)
    }

    /// **[`Self::of`] of a text that had already been cut** where `cut` says so: withheld where a
    /// value or a shape could run on past where it was cut, as a level-3 reply that ran over is
    /// ([`vouched_for`]).
    pub fn may_be_cut(kind: Kind, cut: bool) -> Self {
        let known = Known::now();
        Self::under(vouched_for(kind, cut, known), known.generation, cut)
    }

    /// **The prompt a hook reported, as what was asked**: none for a prompt nobody typed
    /// ([`crate::harness::claude::is_a_task_notification`]), which is not the person's words.
    pub fn asked(text: String) -> Option<Self> {
        let cut = crate::hookwire::Output::may_be_cut(&text);
        if crate::harness::claude::is_a_task_notification(&text, cut) {
            return None;
        }
        Some(Self::may_be_cut(Kind::Asked { text }, cut))
    }

    /// **[`Self::of`] of words that were masked, then cut or put on one line, before they came**, as
    /// an ask's line is ([`crate::harness::model::Summary`]). They were whole when they were masked,
    /// so they are shown; a value remembered later may not be found in them, so they are withheld
    /// from then on. `under` is the [`crate::secrets::seen::generation`] read before they were
    /// masked, as a value may have been remembered since.
    pub fn already_cut(kind: Kind, under: u64) -> Self {
        Self::under(kind, under, true)
    }

    /// A message `by` sends, which waits for the chat's next turn, by the phone's action `action`
    /// where one sent it.
    pub fn sent(text: String, by: SentBy, action: Option<String>) -> Self {
        Self::of(Kind::Sent {
            text,
            by,
            action,
            state: Delivery::Waiting,
        })
    }

    /// How an ask ended: `outcome`.
    pub fn ask_ended(outcome: &str) -> Self {
        Self::of(Kind::Ask {
            ask: String::new(),
            title: String::new(),
            outcome: Some(outcome.to_owned()),
        })
    }

    /// How a task ended.
    pub fn task_ended(ended: TaskEnded) -> Self {
        Self::of(Kind::Task {
            chat: 0,
            name: String::new(),
            ended: Some(ended),
        })
    }

    /// **How a task ended that sent `report`**: `outcome`, and the report's first line, taken once
    /// the whole of it is masked, so a value of several lines is found. No line where the masks
    /// cannot vouch for the report.
    ///
    /// **The line counts as cut where the report goes on past it**: a value remembered later could
    /// run from it into what was left out.
    ///
    /// **No line where it may hold the head of a value cut in two before the report came**
    /// ([`first_line_may_be_parted`]).
    pub fn task_reported(outcome: String, report: &str) -> Self {
        // Read before the report is masked, so a value remembered meanwhile is newer than it.
        Self::task_reported_as(outcome, report, Known::now())
    }

    /// [`Self::task_reported`], as though `known` were what the process remembers.
    fn task_reported_as(outcome: String, report: &str, known: Known) -> Self {
        let says = crate::secrets::forphone::masked_for_a_phone(report)
            .filter(|_| !first_line_may_be_parted(report, known.longest))
            .and_then(|text| first_line(&text));
        let goes_on = says.is_some() && report.trim().contains('\n');
        let ended = TaskEnded { outcome, says };
        let kind = Kind::Task {
            chat: 0,
            name: String::new(),
            ended: Some(ended),
        };
        Self::under(kind, known.generation, goes_on)
    }

    /// `kind` masked and cut, where `generation` was read before, and `ran_over` says its text had
    /// already lost its end: it then counts as cut, though its masks left it too short to be cut
    /// here.
    fn under(kind: Kind, generation: u64, ran_over: bool) -> Self {
        let (kind, was_cut) = kind.kept();
        Self {
            kind,
            under: generation,
            cut: was_cut || ran_over,
        }
    }
}

/// **What a level-3 event gave the record to keep, not masked yet** ([`Turns::heard_over_acp`]).
/// [`Self::masked`] once the record is let go, then [`Turns::keep_heard`], before the chat's next
/// event is heard, so its entries stay in order.
#[must_use = "what was heard is kept only once it is masked and handed back"]
pub struct Unmasked {
    chat: u32,
    run: String,
    at: u64,
    turn: u32,
    words: Words,
    known: Known,
}

/// It says its numbers, never its words.
impl fmt::Debug for Unmasked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Unmasked")
            .field("chat", &self.chat)
            .field("turn", &self.turn)
            .finish_non_exhaustive()
    }
}

/// The words of [`Unmasked`].
enum Words {
    /// A tool call's title.
    Title(String),
    /// A turn's message.
    Answer {
        text: String,
        /// The end of the turn's text before it.
        after: String,
        /// Whether it ran past what was gathered of it.
        ran_over: bool,
    },
    /// A message with a hole in it.
    Parted,
}

/// [`Unmasked`] once it is masked, for [`Turns::keep_heard`].
#[derive(Debug)]
pub struct HeardMasked {
    chat: u32,
    run: String,
    at: u64,
    turn: u32,
    words: Masked,
}

impl Unmasked {
    /// Itself masked whole, then cut, or withheld where the masks cannot vouch for it.
    pub fn masked(self) -> HeardMasked {
        let known = self.known;
        let (kind, lost_an_end) = match self.words {
            Words::Title(line) => (
                Kind::Ran {
                    line,
                    exit: None,
                    failed: false,
                },
                false,
            ),
            Words::Parted => (Kind::Withheld, false),
            Words::Answer {
                text,
                mut after,
                ran_over,
            } => {
                // What came before the message is gone from it, as what is cut off is: a value
                // remembered later could run into it from there, so it counts as cut.
                let lost_an_end = ran_over || !after.is_empty();
                // Looked for before what came before is cut, as a key is longer than any reach.
                let runs_in = !after.is_empty()
                    && (crate::secrets::forphone::a_key_runs_in_from(&after, &text)
                        || !keep_what_reaches(&mut after, known.longest));
                let kind = if runs_in || runs_in_from(&after, &text) {
                    Kind::Withheld
                } else {
                    vouched_for(Kind::Answered { text }, ran_over, known)
                };
                (kind, lost_an_end)
            }
        };
        HeardMasked {
            chat: self.chat,
            run: self.run,
            at: self.at,
            turn: self.turn,
            words: Masked::under(kind, known.generation, lost_an_end),
        }
    }
}

/// One entry of a ring.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its number in its ring, from 1, never used again in that ring.
    pub id: u64,
    /// When it was heard, in milliseconds since 1970, as the caller's clock said.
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
    /// The oldest [`crate::secrets::seen::generation`] any of its text was masked under.
    under: u64,
    /// Where any of its text was cut, or ran past what was gathered of it, the oldest generation
    /// text so cut was masked under before the cut: past it, what was cut off could have ended a
    /// value now remembered. Text kept whole counts for nothing here, as it is masked again when
    /// it is read.
    cut_under: Option<u64>,
    /// The ask it was kept as ([`Turns::asked`]), which stays known though it is withheld.
    ask: Option<String>,
    /// The number a phone's message is kept for the chat's hook under ([`Turns::sent`]).
    message: Option<u32>,
    /// The ring's count as this was last changed.
    moved: u64,
    /// What the last read made of its texts.
    as_read: AsRead,
}

/// **One chat's ring, for one run.**
#[derive(Default)]
struct Ring {
    run: String,
    /// What a [`Cursor`] of it names: another once what was read of it cannot be put right.
    epoch: String,
    /// The [`crate::secrets::seen::generation`] that epoch was made under.
    learned: u64,
    /// How many entries were added or changed in place, over all its epochs.
    count: u64,
    /// The highest count of an entry dropped at the bounds.
    dropped_at: u64,
    /// The runs of the chat this ring's run followed, the newest last, at most [`RUNS_PASSED`].
    passed: VecDeque<String>,
    held: VecDeque<Held>,
    bytes: usize,
    next: u64,
    turn: u32,
    dropped: bool,
    /// At level 3, the message of the turn under way, so far: its last text.
    answer: String,
    /// Whether a tool call came since that text, so the next text begins the message afresh.
    answer_closed: bool,
    /// The end of the turn's text before that message began, long enough to find a value that
    /// runs from it into the message.
    answer_after: String,
    /// The end of all the turn's text so far, as long: what `answer_after` is taken from.
    answer_tail: String,
    /// How many of the chat's level-3 events were dropped before the last one heard.
    events_dropped: u64,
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
            .field("epoch", &self.epoch)
            .field("count", &self.count)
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
            epoch: new_epoch(),
            learned: crate::secrets::seen::generation(),
            passed,
            next: 1,
            ..Self::default()
        }
    }

    /// Its cursor now.
    fn cursor(&self) -> Cursor {
        Cursor {
            epoch: self.epoch.clone(),
            count: self.count,
        }
    }

    /// An entry was added, or changed in place: the count it is known by.
    fn counted(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    /// The entries that moved after `since`, or none where they would not put right what a reader
    /// at `since` holds: it read another epoch, a change it has not read was dropped at the bounds,
    /// or more moved than one page holds.
    fn moved_after(&self, since: &Cursor) -> Option<Vec<&Held>> {
        if since.epoch != self.epoch || since.count > self.count || since.count < self.dropped_at {
            return None;
        }
        let moved: Vec<&Held> = self
            .held
            .iter()
            .filter(|held| held.moved > since.count)
            .collect();
        let bytes: usize = moved
            .iter()
            .map(|held| held.entry.kind.clone().bytes())
            .sum();
        (moved.len() <= PAGE_MOST_ENTRIES && bytes <= PAGE_MOST_BYTES).then_some(moved)
    }

    /// Forgets the level-3 message gathered so far, and what was before it.
    fn answer_dropped(&mut self) {
        self.answer.clear();
        self.answer_ran_over = false;
        self.answer_closed = false;
        self.answer_after.clear();
        self.answer_tail.clear();
    }

    /// Every message sent that `reached` picks, by its sender and its number, is delivered.
    fn delivered(&mut self, reached: impl Fn(SentBy, Option<u32>) -> bool) {
        for held in &mut self.held {
            if let Kind::Sent { state, by, .. } = &mut held.entry.kind
                && *state != Delivery::Delivered
                && reached(*by, held.message)
            {
                *state = Delivery::Delivered;
                self.count += 1;
                held.moved = self.count;
            }
        }
    }

    /// Lets go of each entry `goes` picks. What moved cannot say that one is gone, so a reader of
    /// the ring starts again.
    fn let_go(&mut self, goes: impl Fn(&Entry) -> bool) {
        let held_before = self.held.len();
        let mut gone = 0;
        self.held.retain_mut(|held| {
            let goes = goes(&held.entry);
            if goes {
                gone += held.entry.kind.bytes();
            }
            !goes
        });
        self.bytes -= gone;
        if self.held.len() != held_before {
            self.epoch = new_epoch();
        }
    }

    /// Keeps `words`, heard at `at` in turn `turn`.
    fn keep(&mut self, at: u64, turn: u32, words: Masked) {
        self.keep_as(at, turn, words, None);
    }

    /// [`Self::keep`], as the ask `ask` where it is one.
    fn keep_as(&mut self, at: u64, turn: u32, words: Masked, ask: Option<String>) {
        let Masked {
            mut kind,
            under,
            cut,
        } = words;
        let bytes = kind.bytes();
        let moved = self.counted();
        self.held.push_back(Held {
            entry: Entry {
                id: self.next,
                at,
                turn,
                kind,
            },
            under,
            cut_under: cut.then_some(under),
            ask,
            message: None,
            moved,
            as_read: AsRead::default(),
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
            self.dropped_at = self.dropped_at.max(oldest.moved);
        }
    }

    /// Hands the latest entry `pick` finds, and what `words` holds, to `change`, and keeps the
    /// count of bytes and the bounds as they would be had it come so. Where `words` could not be
    /// masked, the entry is withheld.
    ///
    /// **Nothing is masked here**, so the entry keeps the older of the two generations: its own
    /// words, cut to make room, are then withheld once a value was remembered since they were
    /// masked, as what was cut off cannot be masked again. Where only `words` came cut, theirs is
    /// the generation that counts.
    fn change(
        &mut self,
        pick: impl Fn(&Kind) -> bool,
        words: &Masked,
        change: impl FnOnce(&mut Kind, Kind),
    ) {
        let Some(held) = self
            .held
            .iter_mut()
            .rev()
            .find(|held| pick(&held.entry.kind))
        else {
            return;
        };
        let kind = &mut held.entry.kind;
        self.bytes -= kind.bytes();
        if words.kind == Kind::Withheld {
            *kind = Kind::Withheld;
        } else {
            change(kind, words.kind.clone());
        }
        let was_cut = kind.cut_to_share();
        self.bytes += kind.bytes();
        held.as_read = AsRead::default();
        held.under = held.under.min(words.under);
        held.cut_under = [
            held.cut_under,
            words.cut.then_some(words.under),
            was_cut.then_some(held.under),
        ]
        .into_iter()
        .flatten()
        .min();
        self.count += 1;
        held.moved = self.count;
        self.drop_past_bounds();
    }
}

/// A random id no ring had before.
fn new_epoch() -> String {
    ulid::Ulid::generate().to_string()
}

/// **How far a reader has followed one ring** (#10351, ADR 0135): the ring's epoch, and how many
/// changes had been made to it. It says nothing of what they were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub epoch: String,
    pub count: u64,
}

/// What is told that the ring of a chat it follows moved ([`Turns::wake`]). It is called while the
/// ledger is held, so it does no more than wake whoever takes what moved.
pub type Wakes = Arc<dyn Fn() + Send + Sync>;

/// One [`Wakes`], as [`Turns`] keeps it.
struct Follower {
    chat: u32,
    wakes: Weak<dyn Fn() + Send + Sync>,
    /// The chat's cursor as it was last told.
    told_at: Option<Cursor>,
}

/// **What moved after a cursor, or a page to start again from, taken and not yet masked**
/// ([`Turns::take_followed`]).
#[derive(Debug)]
pub struct TakenToFollow {
    starts: bool,
    taken: Taken,
    /// The [`crate::secrets::seen::generation`] its epoch vouches for.
    learned: u64,
}

/// **One batch of what a chat's follower reads**, each entry masked. Its [`Read::cursor`] is where
/// the reader is once it has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    /// True where the reader lets go of all it holds and holds this page alone, and false where
    /// each entry takes its place among what it holds, by its id.
    pub starts: bool,
    pub read: Read,
}

/// What masking a batch came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Batch {
    Whole(Followed),
    /// A value was learned since it was taken, so its masks may have looked past it, and its epoch
    /// is over: it is let go of, and another is taken.
    Learned,
    /// It was not masked in time.
    TooSlow,
}

impl TakenToFollow {
    /// **The batch, each entry masked again**, by `until`.
    pub fn masked(self, until: Instant) -> Batch {
        self.masked_under(crate::secrets::seen::generation, until)
    }

    /// [`Self::masked`], as though `generation` answered how what is remembered stands.
    fn masked_under(self, generation: impl Fn() -> u64, until: Instant) -> Batch {
        let read = self.taken.masked_by(&generation, Some(until));
        // Beside what the page asked: the value may have come between the taking and the masks.
        if generation() != self.learned {
            return Batch::Learned;
        }
        // An entry there was no time for reads as withheld, which it may not be.
        if Instant::now() > until {
            return Batch::TooSlow;
        }
        Batch::Whole(Followed {
            starts: self.starts,
            read,
        })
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
    held: Vec<TakenEntry>,
    older_held: bool,
    from_start: bool,
    /// Where the ring stood as it was taken.
    cursor: Cursor,
}

/// One entry of a page taken.
struct TakenEntry {
    entry: Entry,
    /// The generation it was cut under where it was cut ([`Held::cut_under`]).
    cut_under: Option<u64>,
    as_read: AsRead,
}

impl TakenEntry {
    fn of(held: &Held) -> Self {
        Self {
            entry: held.entry.clone(),
            cut_under: held.cut_under,
            as_read: held.as_read.clone(),
        }
    }

    /// **What a phone reads of it where `now` is the generation**: withheld where it was cut under
    /// another, what an earlier read made of it under this one, or what the masks make of it now, by
    /// `until` where one is given.
    /// None where `generation` moved while they did.
    fn kind_under(
        &self,
        now: u64,
        generation: &impl Fn() -> u64,
        until: Option<Instant>,
    ) -> Option<Kind> {
        if self.cut_under.is_some_and(|under| under != now) {
            return Some(Kind::Withheld);
        }
        let kind = &self.entry.kind;
        if let Some(made) = self.as_read.under(now, kind) {
            return Some(made);
        }
        let masked = match until {
            None => kind.clone().masked(),
            Some(until) => kind
                .clone()
                .masked_with(|text| crate::secrets::forphone::masked_for_a_phone_by(text, until)),
        };
        if generation() != now {
            return None;
        }
        // Withheld by `until`, it may be for want of time alone, which says nothing to the next read.
        if until.is_none() || masked != Kind::Withheld {
            self.as_read.keep(now, kind, &masked, &ROOM);
        }
        Some(masked)
    }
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
    /// **The page, each entry masked with every value remembered as this last looked at the
    /// generation**, once the whole page was masked: again, unless a read did so under that same
    /// generation. A value remembered after that look, though before this returns, is masked in the
    /// next read. An entry that was cut is withheld once a value was remembered since.
    pub fn masked(self) -> Read {
        self.masked_under(crate::secrets::seen::generation)
    }

    /// [`Self::masked`], as though nothing were remembered since any entry was cut, so a value
    /// another test remembers meanwhile withholds none.
    #[cfg(feature = "test-support")]
    pub fn masked_as_cut(mut self) -> Read {
        for taken in &mut self.held {
            taken.cut_under = None;
        }
        self.masked()
    }

    /// [`Self::masked`], as though `generation` answered how what is remembered stands. It is
    /// asked before the page is masked and after, so a page is only what was made of it while
    /// nothing was remembered.
    fn masked_under(self, generation: impl Fn() -> u64) -> Read {
        self.masked_by(generation, None)
    }

    /// Itself with nothing an earlier read made of it.
    #[cfg(test)]
    fn unread(mut self) -> Self {
        for one in &mut self.held {
            one.as_read = AsRead::default();
        }
        self
    }

    /// [`Self::masked_under`], done by `until` where one is given.
    fn masked_by(self, generation: impl Fn() -> u64, until: Option<Instant>) -> Read {
        let earlier = self
            .held
            .first()
            .filter(|_| self.older_held)
            .map(|taken| taken.entry.id);
        let kinds = (0..MASKED_AT_MOST).find_map(|_| {
            let now = generation();
            let kinds: Option<Vec<Kind>> = self
                .held
                .iter()
                .map(|taken| taken.kind_under(now, &generation, until))
                .collect();
            kinds.filter(|_| generation() == now)
        });
        let kinds = kinds.unwrap_or_else(|| vec![Kind::Withheld; self.held.len()]);
        Read {
            entries: self
                .held
                .into_iter()
                .zip(kinds)
                .map(|(taken, kind)| Entry {
                    kind,
                    ..taken.entry
                })
                .collect(),
            earlier,
            from_start: self.from_start,
            cursor: self.cursor,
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
    /// Where the ring stood as this was taken.
    pub cursor: Cursor,
}

/// **Every chat's turn record, as the window holds it.** In memory only.
#[derive(Default)]
pub struct Turns {
    rings: HashMap<u32, Ring>,
    /// The chats that closed, whose late events are ignored. A chat's number is dealt once in a
    /// launch, so none comes back under one.
    forgotten: HashSet<u32>,
    followers: Vec<Follower>,
}

impl fmt::Debug for Turns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Turns")
            .field("rings", &self.rings)
            .field("forgotten", &self.forgotten.len())
            .field("followers", &self.followers.len())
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

    /// **Hands itself to `keep`, then tells each who follows a chat whose ring moved meanwhile**: the
    /// one way in for whoever feeds it, so no path that changes an entry can leave a follower
    /// asleep.
    pub(super) fn kept(&mut self, keep: impl FnOnce(&mut Self)) {
        keep(self);
        self.wake_who_follows();
    }

    fn wake_who_follows(&mut self) {
        let Self {
            rings, followers, ..
        } = self;
        followers.retain_mut(|one| {
            let Some(wakes) = one.wakes.upgrade() else {
                return false;
            };
            let now = rings.get(&one.chat).map(Ring::cursor);
            if now != one.told_at {
                one.told_at = now;
                wakes();
            }
            true
        });
    }

    /// **`wakes` is called each time chat `chat`'s ring moves, starts afresh or goes**, for as long
    /// as its owner keeps it. It is not called for what is there already.
    pub fn wake(&mut self, chat: u32, wakes: &Wakes) {
        self.followers.push(Follower {
            chat,
            wakes: Arc::downgrade(wakes),
            told_at: self.rings.get(&chat).map(Ring::cursor),
        });
    }

    /// **What a reader at `since` of chat `chat`'s ring for run `run` has not read**, to be masked
    /// once the caller has let go of the ledger: each entry that moved, whole and as it is now, or
    /// the newest page to start again from where that would not put right what the reader holds.
    /// None where it holds no ring for that run.
    ///
    /// A value learned since the last one was taken starts a new epoch here, as all that was read
    /// before was masked without it.
    pub fn take_followed(
        &mut self,
        chat: u32,
        run: &str,
        since: Option<&Cursor>,
    ) -> Option<TakenToFollow> {
        self.take_followed_under(chat, run, since, crate::secrets::seen::generation())
    }

    /// [`Self::take_followed`], as though `generation` were what is remembered now.
    fn take_followed_under(
        &mut self,
        chat: u32,
        run: &str,
        since: Option<&Cursor>,
        generation: u64,
    ) -> Option<TakenToFollow> {
        let ring = self.rings.get_mut(&chat).filter(|ring| ring.run == run)?;
        if ring.learned != generation {
            ring.learned = generation;
            ring.epoch = new_epoch();
        }
        let moved = since
            .and_then(|since| ring.moved_after(since))
            .map(|moved| Taken {
                held: moved.into_iter().map(TakenEntry::of).collect(),
                older_held: false,
                from_start: !ring.dropped,
                cursor: ring.cursor(),
            });
        let starts = moved.is_none();
        let taken = match moved {
            Some(moved) => moved,
            None => self.take(chat, run, Page::Newest)?,
        };
        Some(TakenToFollow {
            starts,
            taken,
            learned: generation,
        })
    }

    /// **Keeps `words`, heard of chat `chat` in run `run` at `at`.**
    pub fn keep(&mut self, chat: u32, run: &str, at: u64, words: Masked) {
        if let Some(ring) = self.ring(chat, run) {
            let turn = ring.turn;
            ring.keep(at, turn, words);
        }
    }

    /// **Chat `chat` was sent `message` in run `run` at `at`** ([`Masked::sent`]), and it waits:
    /// purlis's own line for the next turn, a phone's message for the chat's hook to read it
    /// ([`Self::phone_read`]), which knows it by `number`. Answers its entry's number, which
    /// [`Self::not_sent`] takes it back by; none where nothing is kept.
    pub fn sent(
        &mut self,
        chat: u32,
        run: &str,
        at: u64,
        message: Masked,
        number: Option<u32>,
    ) -> Option<u64> {
        let ring = self.ring(chat, run)?;
        let (id, turn) = (ring.next, ring.turn);
        ring.keep(at, turn, message);
        if let Some(held) = ring.held.back_mut().filter(|held| held.entry.id == id) {
            held.message = number;
        }
        Some(id)
    }

    /// **What chat `chat` was sent as entry `id` of run `run` never reached it**: the entry goes,
    /// though a turn that began meanwhile had it down as delivered.
    pub fn not_sent(&mut self, chat: u32, run: &str, id: u64) {
        if let Some(ring) = self.rings.get_mut(&chat).filter(|ring| ring.run == run) {
            ring.let_go(|entry| entry.id == id);
        }
    }

    /// **The line that would have handed chat `chat` what waits for it was not taken**: every
    /// message sent that still waits goes, in the run it holds now. A phone's message its hook
    /// read is the chat's, and stays.
    pub fn none_sent(&mut self, chat: u32) {
        if let Some(ring) = self.rings.get_mut(&chat) {
            ring.let_go(|entry| {
                matches!(
                    entry.kind,
                    Kind::Sent {
                        state: Delivery::Waiting,
                        ..
                    }
                )
            });
        }
    }

    /// **Chat `chat`'s hook read the messages from phones kept for it as `numbers`**: each of them
    /// is delivered, in the run it holds now, and no other is. Said under the hold of the ledger
    /// the messages were read under, as each is kept here under the hold it is kept for the hook
    /// under, so one is delivered here exactly where it can no longer be taken back.
    pub fn phone_read(&mut self, chat: u32, numbers: &[u32]) {
        if let Some(ring) = self.rings.get_mut(&chat) {
            ring.delivered(|by, number| {
                by == SentBy::Phone && number.is_some_and(|number| numbers.contains(&number))
            });
        }
    }

    /// **A turn of chat `chat` began in run `run`**: every line of purlis's own that waited is
    /// delivered. A phone's message is not: only the hook that reads it hands it over
    /// ([`Self::phone_read`]), and until then it may still be taken back. A level-3 message heard
    /// in part before it began is parted: nothing more of it is gathered, and it is kept as
    /// withheld when its turn ends.
    pub fn turn_began(&mut self, chat: u32, run: &str) {
        let Some(ring) = self.ring(chat, run) else {
            return;
        };
        ring.turn += 1;
        ring.answer_parted |= !ring.answer.is_empty() || ring.answer_ran_over;
        ring.answer_dropped();
        ring.delivered(|by, _| by == SentBy::Purlis);
    }

    /// **At level 3, something chat `chat`'s agent reported in run `run` was never heard**, as an
    /// event dropped while too many were unread ([`crate::acp::Chat::events_dropped`]): the reply
    /// under way, or the next one where none is, may have a hole in it, so nothing more of it is
    /// gathered, and it is kept as withheld when its turn ends.
    ///
    /// **[`Self::heard_over_acp`] calls it**, for each event that says more were dropped before it
    /// than before the last. That count is the one that stood as the event was sent, so the hole
    /// is where it says: the older, whole replies still unread when an event was dropped are heard
    /// first and lose nothing.
    pub fn missed(&mut self, chat: u32, run: &str) {
        if let Some(ring) = self.ring(chat, run) {
            ring.answer_parted = true;
            ring.answer_dropped();
        }
    }

    /// **Chat `chat` asks `ask` in run `run`, kept as `shown`**: kept once, however often it is
    /// said to wait, and though it was kept as withheld.
    pub fn asked(&mut self, chat: u32, run: &str, at: u64, ask: &str, shown: Masked) {
        let Some(ring) = self.ring(chat, run) else {
            return;
        };
        if ring
            .held
            .iter()
            .any(|held| held.ask.as_deref() == Some(ask))
        {
            return;
        }
        let turn = ring.turn;
        ring.keep_as(at, turn, shown, Some(ask.to_owned()));
    }

    /// **Every ask kept as open that `waits` says no longer does ended as `outcome`**: withdrawn,
    /// or its time ran out, with no answer heard of it.
    pub fn asks_no_longer_wait(&mut self, waits: impl Fn(u32, &str) -> bool, outcome: &Masked) {
        let ended: Vec<(u32, String)> = self
            .rings
            .iter()
            .flat_map(|(chat, ring)| ring.held.iter().map(move |held| (*chat, held)))
            .filter_map(|(chat, held)| match &held.entry.kind {
                Kind::Ask {
                    ask, outcome: None, ..
                } if !waits(chat, ask) => Some((chat, ask.clone())),
                _ => None,
            })
            .collect();
        for (chat, ask) in ended {
            self.ask_ended(chat, &ask, outcome);
        }
    }

    /// **Chat `chat`'s ask `ask` ended as `outcome`** ([`Masked::ask_ended`]), in the run it holds now. Said again, the
    /// last word stands: an ask no longer waits a moment before what it was answered is known.
    pub fn ask_ended(&mut self, chat: u32, ask: &str, outcome: &Masked) {
        if let Some(ring) = self.rings.get_mut(&chat) {
            ring.change(
                |kind| matches!(kind, Kind::Ask { ask: one, .. } if one == ask),
                outcome,
                |kind, ended| {
                    if let (Kind::Ask { outcome: was, .. }, Kind::Ask { outcome, .. }) =
                        (kind, ended)
                    {
                        *was = outcome;
                    }
                },
            );
        }
    }

    /// **Task `task`, which chat `asker` started, ended as `ended`** ([`Masked::task_ended`]), in the run `asker` holds
    /// now. Said again, the last word stands.
    pub fn task_ended(&mut self, asker: u32, task: u32, ended: &Masked) {
        self.task_ends(
            asker,
            ended,
            |kind| matches!(kind, Kind::Task { chat, .. } if *chat == task),
        );
    }

    /// **Task `task`, which chat `asker` started, closed**: ended as `ended` where nothing said
    /// how it ended before.
    pub fn task_closed(&mut self, asker: u32, task: u32, ended: &Masked) {
        self.task_ends(
            asker,
            ended,
            |kind| matches!(kind, Kind::Task { chat, ended: None, .. } if *chat == task),
        );
    }

    fn task_ends(&mut self, asker: u32, ended: &Masked, pick: impl Fn(&Kind) -> bool) {
        if let Some(ring) = self.rings.get_mut(&asker) {
            ring.change(pick, ended, |kind, how| {
                if let (Kind::Task { ended: was, .. }, Kind::Task { ended, .. }) = (kind, how) {
                    *was = ended;
                }
            });
        }
    }

    /// **Task `old` is now `new`**: the same task, started again under a new number, so how it ends
    /// is still found.
    pub fn task_followed(&mut self, old: u32, new: u32) {
        for ring in self.rings.values_mut() {
            for held in &mut ring.held {
                if let Kind::Task { chat, .. } = &mut held.entry.kind
                    && *chat == old
                {
                    *chat = new;
                    ring.count += 1;
                    held.moved = ring.count;
                }
            }
        }
    }

    /// **Chat `chat`'s run `run` was handed `prompt` at `at`**: typed at the computer, or at level
    /// 3 the one purlis sent. Kept as what was asked, as each turn's prompt is in the first
    /// version (ADR 0138), in the turn it opens, since that turn begins only once it is sent.
    pub fn prompted(&mut self, chat: u32, run: &str, at: u64, prompt: Masked) {
        if let Some(ring) = self.ring(chat, run) {
            let turn = ring.turn.saturating_add(1);
            ring.keep(at, turn, prompt);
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
    ///
    /// **The message is the last text of the turn**: a text after a tool call begins it afresh,
    /// and it is withheld where a value or a shape runs into it from the text before.
    ///
    /// **An event dropped before this one is said by the event itself**
    /// ([`crate::acp::Heard::dropped`]), and calls [`Self::missed`] here before it is read, so
    /// whoever feeds the record cannot leave that out. A reply the chat's end finds with a hole in
    /// it is kept as withheld then, as the end of its turn may be what was dropped. A reply still
    /// under way as the chat ends goes with it.
    ///
    /// **Nothing is masked or kept here**: what there is to keep is answered, to be masked once
    /// the record is let go ([`Unmasked::masked`]) and handed back ([`Self::keep_heard`]).
    pub fn heard_over_acp(
        &mut self,
        chat: u32,
        run: &str,
        at: u64,
        heard: &crate::acp::Heard,
    ) -> Option<Unmasked> {
        let ring = self.ring(chat, run)?;
        if heard.dropped != ring.events_dropped {
            ring.events_dropped = heard.dropped;
            self.missed(chat, run);
        }
        self.heard_over_acp_as(chat, run, at, &heard.event, Known::now())
    }

    /// Keeps what [`Self::heard_over_acp`] answered, now masked.
    pub fn keep_heard(&mut self, heard: HeardMasked) {
        if let Some(ring) = self.ring(heard.chat, &heard.run) {
            ring.keep(heard.at, heard.turn, heard.words);
        }
    }

    /// [`Self::heard_over_acp`], as though `known` were what the process remembers.
    fn heard_over_acp_as(
        &mut self,
        chat: u32,
        run: &str,
        at: u64,
        event: &crate::acp::Event,
        known: Known,
    ) -> Option<Unmasked> {
        let ring = self.ring(chat, run)?;
        let words = match event {
            crate::acp::Event::Text(piece) => {
                // Once the reply ran over, nothing more of it is gathered, though a longer value
                // remembered since would make room: what came after the drop would join the
                // text across a hole, where a value the hole parts is never found whole.
                if ring.answer_parted || piece.is_empty() {
                    return None;
                }
                if ring.answer_closed {
                    ring.answer_closed = false;
                    ring.answer.clear();
                    ring.answer_ran_over = false;
                    ring.answer_after.clone_from(&ring.answer_tail);
                }
                ring.answer_tail.push_str(piece);
                // As much as is ever gathered, as a longer value may be remembered before the end.
                keep_end(&mut ring.answer_tail, GATHER_MOST);
                if ring.answer_ran_over {
                    return None;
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
                return None;
            }
            crate::acp::Event::ToolCall { title, .. } => {
                ring.answer_closed = true;
                Words::Title(title.clone())
            }
            crate::acp::Event::Said(Said::Turn(Turn::Began)) => {
                self.turn_began(chat, run);
                return None;
            }
            crate::acp::Event::Said(Said::Turn(Turn::Ended)) => {
                let text = std::mem::take(&mut ring.answer);
                let after = std::mem::take(&mut ring.answer_after);
                let ran_over = ring.answer_ran_over;
                let parted = std::mem::take(&mut ring.answer_parted);
                ring.answer_dropped();
                if parted {
                    Words::Parted
                } else if text.is_empty() {
                    return None;
                } else {
                    Words::Answer {
                        text,
                        after,
                        ran_over,
                    }
                }
            }
            crate::acp::Event::Ended => {
                ring.answer_dropped();
                if !std::mem::take(&mut ring.answer_parted) {
                    return None;
                }
                Words::Parted
            }
            _ => return None,
        };
        Some(Unmasked {
            chat,
            run: run.to_owned(),
            at,
            turn: ring.turn,
            words,
            known,
        })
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
            held: ring.held.range(first..last).map(TakenEntry::of).collect(),
            older_held: first > 0,
            from_start: !ring.dropped,
            cursor: ring.cursor(),
        })
    }

    /// The whole of chat `chat`'s ring for run `run`, masked.
    #[cfg(test)]
    fn read(&self, chat: u32, run: &str) -> Option<Read> {
        self.read_under(chat, run, crate::secrets::seen::generation())
    }

    /// [`Self::read`], as though `generation` were what is remembered now, and as a first read: what
    /// the test's process really remembers may have moved since another.
    #[cfg(test)]
    fn read_under(&self, chat: u32, run: &str, generation: u64) -> Option<Read> {
        self.take_at_most(chat, run, Page::Newest, usize::MAX, usize::MAX)
            .map(|taken| taken.unread().masked_under(|| generation))
    }

    /// Chat `chat` has closed: its ring goes with it, and what is heard of it later is ignored.
    pub fn forget(&mut self, chat: u32) {
        self.rings.remove(&chat);
        self.forgotten.insert(chat);
        self.wake_who_follows();
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
