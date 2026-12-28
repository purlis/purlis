// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The line the person has typed into a chat's pane since their last Enter, read from their own
//! keys (#1361): followed by the window, and by the session host for its own copy (#10601). It is
//! what a smart-close pass is issued on: a `UserPromptSubmit` report comes from inside the chat,
//! where anything can send one, and the person's keys never do.
//!
//! **Known, or not.** Printable keys, a paste and Backspace are followed; Ctrl+C empties the
//! line, as the harnesses' own prompts do. Anything else — an arrow, Tab, a history key, the
//! harness's newline (`ESC CR`, Shift+Enter and Option+Enter), a backslash before Enter, a line
//! longer than [`LONGEST`] — leaves the line unknown until the next Enter. An unknown line is
//! never the smart-close command, so a line the app cannot follow costs the person the typed
//! pass, never more: the record is still written, and the window offers Close tab
//! (`Phase::KeptOpen`).
//!
//! **A picker's Enter on a typed prefix counts** (D-1361-6). The harnesses offer their commands
//! as the person types `/`, and Enter on `/sm` runs the one the picker highlights. A prefix of
//! the skill's name from `/purlis-sm` on, or of `/purlis:purlis-sm` on, is the person asking for
//! it, and so is one of a name a picker finds it by, `/sm` on. The `UserPromptSubmit` that follows
//! must still say it was purlis's smart close (`smartclose::heard`). `/` and `/s` alone never count: too many everyday commands start so.
//! An arrow in the picker means the person chose something other than the top match, which
//! the keys cannot name, so it stays unknown.
//!
//! **What the prompt holds is asked too**, before purlis types its line for a phone's message
//! ([`Followed::left`]). There, Ctrl+C empties only a line that was followed, in a chat at rest:
//! after a key that was not, which may have changed what the prompt shows, one Ctrl+C may not
//! empty it, and during a turn it may stop the turn and leave the words. What the prompt holds is
//! then not known until the person sends a line. Nor is it in a chat whose keys were not followed
//! from its start ([`Followed::from_now`]).
//!
//! **A line sent holds the prompt back until its own turn begins** ([`Followed::own_turn_began`]):
//! a command may change what the prompt shows, and one sent during a turn may run only once that
//! turn is over. The hook that says a turn began does not say who began it, so it is that line's
//! only where nothing else could have begun it: one line, sent at rest, with none of purlis's own
//! and no work of the chat's that may wake it. A turn takes one line, and those it left may each
//! still begin one ([`Followed::lapse`]): what the prompt holds is not known until none is left and
//! the person sends another.

use std::time::{Duration, Instant};

use crate::dispatched::InPrompt;

mod unsure;
pub use unsure::Unsure;

/// The longest line followed, as a bound on what is held per chat. Words after the command
/// count, so it is room for a sentence, not for the command alone.
const LONGEST: usize = 4096;

/// How much of a command's name a typed prefix must have, after its `/` and any prefix: `sm`.
const FLOOR: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Exactly these bytes are in the prompt.
    Typed(Vec<u8>),
    /// Something this cannot follow happened since the last Enter.
    Unknown,
}

impl Default for Line {
    fn default() -> Self {
        Self::Typed(Vec::new())
    }
}

/// What a chat is doing as the person's keys reach it, which says where they go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatIs {
    /// Waiting for the person's next line.
    AtRest,
    /// Waiting for it too, with work of its own still out that may begin a turn first.
    AtRestWithWorkOut,
    /// In a turn, or not heard to have ended one.
    InATurn,
    /// Stopped on a prompt its harness shows: the keys may go to that prompt.
    ShowingAPrompt,
}

impl ChatIs {
    /// Whether it waits for the person's next line.
    pub fn at_rest(self) -> bool {
        matches!(self, Self::AtRest | Self::AtRestWithWorkOut)
    }
}

/// The line, as the person's keys are followed into it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Followed {
    line: Line,
    /// Why what else the prompt holds is not known, where it is not, with no line sent since: a
    /// key was not followed, a Ctrl+C may have left words there, or the keys were not followed from
    /// the chat's start. The first cause since that line ([`Self::lose`]).
    lost: Option<Unsure>,
    /// How many lines the person sent that no turn has been heard to take.
    sent: usize,
    /// How many lines purlis typed that no turn has been heard to take.
    purlis_sent: usize,
    /// Whether the chat's next turn may be one no line began: a wake's, or its own work's.
    may_take_no_line: bool,
    /// When a line was last sent, or a turn of the chat's own last began or ended.
    moved: Option<Instant>,
    /// Whether purlis put text in the prompt for the person to send, with no line sent since.
    put_there: bool,
    /// Whether a turn ended with a line sent since the last one still to be taken
    /// ([`Self::own_turn_ended`]).
    said_not_taken: bool,
    /// The prompts and ends heard of the chat's own turns, for one heard late.
    turns: Turns,
}

/// **Which of a chat's own turns ended with no beginning heard**, which is what a prompt heard late
/// may pay for ([`Followed::prompt_heard_late`]). A prompt may be heard before the end of the turn
/// before its own, and several may share one turn, so those heard while a turn runs are together
/// the beginning of the turn after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Turns {
    /// Whether a turn runs whose beginning was heard.
    running: bool,
    /// Whether a prompt was heard while it runs.
    next_begun: bool,
    /// How many ended with no beginning heard, and a line sent before that no turn had taken.
    not_begun: usize,
    /// How many prompts were made up from what a turn did ([`Followed::own_turn_made_up`]) and
    /// never heard themselves.
    made_up: usize,
    /// Whether the next prompt told of is made up ([`Followed::next_prompt_is_made_up`]).
    next_is_made_up: bool,
}

impl Followed {
    /// The line in a chat whose keys are followed from now, not from its start: what its prompt
    /// already holds is not known.
    pub fn from_now() -> Self {
        Self {
            lost: Some(Unsure::NotFromItsStart),
            ..Self::default()
        }
    }

    /// What else the prompt holds is not known, for `cause`: the first one stands until the
    /// person sends a line.
    fn lose(&mut self, cause: Unsure) {
        self.lost = self.lost.or(Some(cause));
    }

    /// Why what the prompt holds stopped being known, where it did ([`Self::lose`]). None for a
    /// line that only waits for its own turn.
    pub fn lost(&self) -> Option<Unsure> {
        self.lost
    }

    /// Why what the prompt holds is not known, where [`Self::left`] says it is not.
    pub fn unsure(&self) -> Unsure {
        self.lost.unwrap_or(match self.line {
            Line::Unknown => Unsure::NotFollowed,
            Line::Typed(_) => Unsure::NotTakenYet,
        })
    }

    /// Keys followed here never reached the prompt. The lines sent before them still count.
    pub fn no_longer_known(&mut self) {
        self.lose(Unsure::NotDelivered);
        self.put_there = false;
        self.line = Line::default();
    }

    /// `bytes` were typed, and nobody said whose they are: what they did to the prompt is not
    /// known, and a line among them may begin the next turn.
    pub fn typed_by_no_one_said(&mut self, bytes: &[u8]) {
        self.lose(Unsure::NotFollowed);
        self.line = Line::Unknown;
        self.may_take_no_line |= bytes.contains(&b'\r');
    }

    /// purlis puts text in the prompt, for the person to send.
    pub fn put_there(&mut self) {
        self.put_there = true;
    }

    /// purlis types a line of its own, which begins a turn.
    pub fn purlis_sent(&mut self) {
        self.purlis_sent = self.purlis_sent.saturating_add(1);
        if self.sent > 0 {
            self.lose(Unsure::SentBeforeAnotherWasTaken);
        }
    }

    /// The person's lines `bytes` holds are typed as the chat wakes: the turn that begins next may
    /// be its wake line's.
    pub fn handed(&mut self, bytes: &[u8]) {
        let sent = self.sent;
        if self.follow_while(ChatIs::InATurn, bytes).is_some() {
            self.may_take_no_line = true;
            // An Enter on an empty line sent nothing, and leaves the prompt as it was known.
            if self.sent > sent {
                self.lost = Some(Unsure::HandedAsItWoke);
            }
        }
    }

    /// A line was sent, or a turn of the chat's own began or ended, at `at`.
    pub fn moved(&mut self, at: Instant) {
        self.moved = Some(at);
    }

    /// **The lines no turn took are let go of**, in a chat at rest at `at` where nothing moved for
    /// `within`: one still to run would have begun its turn. A command may begin none. What they
    /// left in the prompt is not known all the same, until the person sends another.
    pub fn lapse(&mut self, at: Instant, within: Duration) {
        let still = self
            .moved
            .is_some_and(|moved| at.saturating_duration_since(moved) >= within);
        if still {
            if self.sent > 0 {
                self.lose(Unsure::BeganNoTurn);
            }
            self.sent = 0;
            self.purlis_sent = 0;
            self.may_take_no_line = false;
            // A prompt still to be heard was one of a line let go of here.
            self.turns = Turns::default();
        }
    }

    /// A turn of the chat's own began, as its prompt said when it was sent.
    pub fn own_turn_began(&mut self) {
        if std::mem::take(&mut self.turns.next_is_made_up) {
            return self.own_turn_made_up();
        }
        if self.turns.running {
            if self.turns.made_up > 0 {
                // The prompt that was made up, heard after all: it took its line then.
                self.turns.made_up -= 1;
                return;
            }
            self.turns.next_begun = true;
        }
        self.turns.running = true;
        self.takes_a_line();
    }

    /// The prompt [`Self::own_turn_began`] is told of next is one made up
    /// ([`Self::own_turn_made_up`]): said apart, where it comes the way a heard one does.
    pub fn next_prompt_is_made_up(&mut self) {
        self.turns.next_is_made_up = true;
    }

    /// A turn of the chat's own began whose prompt was not heard, as a tool it started says
    /// (#8904). That prompt may still be heard, and takes no second line. **Nothing where a turn
    /// runs already**: its prompt was heard before the end of the turn before it.
    pub fn own_turn_made_up(&mut self) {
        if self.turns.running {
            return;
        }
        self.turns.made_up = self.turns.made_up.saturating_add(1);
        self.turns.running = true;
        self.takes_a_line();
    }

    /// **A prompt of the chat's own was heard late**, from what its hook kept because nobody took
    /// it in time. It pays for the oldest turn that ended with no beginning heard, and for nothing
    /// where there is none: whose turn it was is then not known, and the lines sent stay as they
    /// are.
    pub fn prompt_heard_late(&mut self) {
        if self.turns.made_up > 0 {
            self.turns.made_up -= 1;
        } else if self.turns.not_begun > 0 {
            self.turns.not_begun -= 1;
            self.takes_a_line();
        }
    }

    /// A turn takes one line sent before it: purlis's first, so one of the person's is never let
    /// go of early. None where the turn may be one no line began.
    fn takes_a_line(&mut self) {
        if std::mem::take(&mut self.may_take_no_line) {
            return;
        }
        if self.purlis_sent > 0 {
            self.purlis_sent -= 1;
        } else {
            self.sent = self.sent.saturating_sub(1);
        }
        // No more turns are owed a prompt than lines are still to be taken.
        let to_take = self.sent.saturating_add(self.purlis_sent);
        self.turns.not_begun = self.turns.not_begun.min(to_take);
    }

    /// A turn of the chat's own ended. Answers [`Unsure::NotTakenYet`] the first time one ends
    /// with a line still to be taken and nothing else the matter: its turn was not heard to begin.
    pub fn own_turn_ended(&mut self) -> Option<Unsure> {
        if self.turns.running {
            self.turns.running = std::mem::take(&mut self.turns.next_begun);
        } else if self.turns.not_begun < self.sent.saturating_add(self.purlis_sent) {
            self.turns.not_begun += 1;
        }
        let not_taken = self.sent > 0 && self.lost.is_none();
        let first = not_taken && !std::mem::replace(&mut self.said_not_taken, not_taken);
        first.then_some(Unsure::NotTakenYet)
    }

    /// [`Self::follow_while`], in a chat at rest.
    #[cfg(test)]
    pub fn follow(&mut self, bytes: &[u8]) -> Option<Line> {
        self.follow_while(ChatIs::AtRest, bytes)
    }

    /// The person's `bytes`, typed at `at`, are followed as [`Self::follow_while`] says, answering
    /// the line they sent. **A digit that picks an option of the prompt its harness shows is not
    /// followed**: it goes to that prompt, which takes it with no Enter. The lines no turn took
    /// `within` this long are let go of first ([`Self::lapse`]).
    pub fn person_typed(
        &mut self,
        chat_is: ChatIs,
        bytes: &[u8],
        at: Instant,
        within: Duration,
    ) -> Option<Line> {
        if chat_is == ChatIs::ShowingAPrompt && matches!(bytes, [b'0'..=b'9']) {
            return None;
        }
        if chat_is.at_rest() && bytes.contains(&b'\r') {
            self.lapse(at, within);
        }
        let submitted = self.follow_while(chat_is, bytes);
        if submitted.is_some() {
            self.moved(at);
        }
        submitted
    }

    /// Follows the person's `bytes`, typed while the chat is as `chat_is` says, answering the
    /// line the first Enter in them submitted, if one did. Only the first: it is the one that can
    /// land in a chat waiting for the person, and every later one lands in the turn the first
    /// began.
    pub fn follow_while(&mut self, chat_is: ChatIs, bytes: &[u8]) -> Option<Line> {
        let mut submitted = None;
        let mut rest = bytes;
        while let Some(&byte) = rest.first() {
            if let Some(body) = rest.strip_prefix(PASTE_STARTS) {
                let end = find(body, PASTE_ENDS).unwrap_or(body.len());
                for &pasted in &body[..end] {
                    // A newline in a paste is a newline in the prompt, never an Enter.
                    if matches!(pasted, b'\r' | b'\n') || pasted < 0x20 {
                        self.lose(Unsure::NotFollowed);
                        self.line = Line::Unknown;
                    } else {
                        self.push(pasted);
                    }
                }
                rest = body.get(end + PASTE_ENDS.len()..).unwrap_or_default();
                continue;
            }
            rest = &rest[1..];
            match byte {
                b'\r' => {
                    let line = std::mem::take(&mut self.line);
                    // A backslash before Enter is a newline to the harnesses, not a submit.
                    if matches!(&line, Line::Typed(typed) if typed.ends_with(b"\\")) {
                        self.lose(Unsure::NotFollowed);
                        self.line = Line::Unknown;
                        continue;
                    }
                    if chat_is == ChatIs::ShowingAPrompt {
                        // An option picked there sends nothing typed before it. Words with it may
                        // be the answer, or still be in the chat's prompt.
                        if line.len().is_some_and(|typed| typed > 0) {
                            self.lose(Unsure::AnsweredWithWords);
                        }
                    } else if line != Line::default() || self.put_there {
                        // An Enter on an empty line sends nothing: what is shown may differ.
                        // Only a line sent at rest, with none before it still to be taken, is
                        // known to be what the next turn takes.
                        self.lost = match chat_is {
                            ChatIs::AtRest => (self.sent > 0 || self.purlis_sent > 0)
                                .then_some(Unsure::SentBeforeAnotherWasTaken),
                            ChatIs::AtRestWithWorkOut => Some(Unsure::SentWithWorkOut),
                            ChatIs::InATurn | ChatIs::ShowingAPrompt => Some(Unsure::SentInATurn),
                        };
                        self.put_there = false;
                        self.said_not_taken = false;
                        self.sent = self.sent.saturating_add(1);
                        self.may_take_no_line |= chat_is == ChatIs::AtRestWithWorkOut;
                    }
                    if submitted.is_none() {
                        submitted = Some(line);
                    }
                }
                0x7f | 0x08 => self.line.backspace(),
                0x03 => {
                    // Deliberate: outside a chat at rest it may stop the turn and leave the words
                    // in the prompt, so only a prompt already known to be empty stays known. A turn
                    // whose prompt was heard before the end of the one before it runs in a chat
                    // that reads as at rest.
                    let holds_words = self.put_there || self.line != Line::default();
                    if self.line == Line::Unknown {
                        self.lose(Unsure::NotFollowed);
                    } else if (!chat_is.at_rest() || self.turns.running) && holds_words {
                        self.lose(Unsure::StoppedWithWords);
                    }
                    self.put_there = false;
                    self.line = Line::default();
                }
                0x1b => {
                    self.not_followed(chat_is);
                    rest = past_escape(rest);
                }
                0x00..=0x1f => self.not_followed(chat_is),
                _ => self.push(byte),
            }
        }
        submitted
    }

    /// A key that cannot be followed. Where the harness shows a prompt it goes to that prompt, so
    /// a line known to be empty before it still is once an option is picked there.
    fn not_followed(&mut self, chat_is: ChatIs) {
        if chat_is != ChatIs::ShowingAPrompt
            || self.put_there
            || self.line.len().is_some_and(|typed| typed > 0)
        {
            self.lose(Unsure::NotFollowed);
        }
        self.line = Line::Unknown;
    }

    fn push(&mut self, byte: u8) {
        if let Line::Typed(typed) = &mut self.line {
            if typed.len() < LONGEST {
                typed.push(byte);
            } else {
                self.lose(Unsure::NotFollowed);
                self.line = Line::Unknown;
            }
        }
    }

    /// What is left in the prompt, as far as it could be followed.
    pub fn left(&self) -> InPrompt {
        match &self.line {
            Line::Typed(_) if self.put_there => InPrompt::PutThere,
            Line::Typed(typed) if !typed.is_empty() => InPrompt::Words,
            Line::Typed(_) if self.lost.is_none() && self.sent == 0 => InPrompt::Nothing,
            _ if self.lost == Some(Unsure::NotFromItsStart) => InPrompt::NotSeen,
            Line::Typed(_) | Line::Unknown => InPrompt::NotKnown,
        }
    }
}

impl Line {
    /// How many bytes are typed, where this could follow them.
    pub fn len(&self) -> Option<usize> {
        match self {
            Self::Typed(typed) => Some(typed.len()),
            Self::Unknown => None,
        }
    }

    /// Takes back one character, however many bytes it is.
    fn backspace(&mut self) {
        if let Self::Typed(typed) = self {
            while typed.pop().is_some_and(|byte| byte & 0xc0 == 0x80) {}
        }
    }

    /// Whether this is the person asking for purlis's smart-close skill as a slash command, by
    /// its name or one that reads as it ([`crate::state::smart_close_typed`]), alone or with
    /// words after it, or a prefix of one that a picker completes ([`picks_smart_close`]).
    pub fn is_smart_close(&self) -> bool {
        let Self::Typed(typed) = self else {
            return false;
        };
        let Ok(typed) = std::str::from_utf8(typed) else {
            return false;
        };
        let typed = typed.trim();
        crate::state::smart_close_typed(typed) || picks_smart_close(typed)
    }
}

/// Whether `typed` is a prefix of the skill's name without or with its prefix, under the plugin's
/// namespace or none, long enough to reach [`FLOOR`] letters past them. What a picker completes;
/// the hook still has to hear the name it completed to ([`Line::is_smart_close`]).
fn picks_smart_close(typed: &str) -> bool {
    let namespace = crate::names::SKILL_NAMESPACE;
    let own = crate::skills::RESERVED_PREFIX;
    let Some(leaf) = crate::state::SMART_CLOSE_SKILL.strip_prefix(own) else {
        return false;
    };
    std::iter::once("")
        .chain(std::iter::once(namespace.write))
        .chain(namespace.reads.iter().copied())
        .flat_map(|namespace| [namespace.to_owned(), format!("{namespace}{own}")])
        .any(|prefix| {
            let whole = format!("/{prefix}{leaf}");
            whole.starts_with(typed) && typed.len() >= 1 + prefix.len() + FLOOR
        })
}

const PASTE_STARTS: &[u8] = b"\x1b[200~";
const PASTE_ENDS: &[u8] = b"\x1b[201~";

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// What follows an escape sequence whose `ESC` is behind `rest`: a CSI's parameters and its
/// final byte, an SS3's one key, or the one byte an Alt key or `ESC CR` carries.
fn past_escape(rest: &[u8]) -> &[u8] {
    match rest.first() {
        Some(b'[') => {
            let body = &rest[1..];
            let end = body
                .iter()
                .position(|byte| (0x40..=0x7e).contains(byte))
                .map_or(body.len(), |at| at + 1);
            &body[end..]
        }
        Some(b'O') => rest.get(2..).unwrap_or_default(),
        Some(_) => &rest[1..],
        None => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line the first Enter in `keys`, each one write, submitted.
    fn submitted(keys: &[&[u8]]) -> Option<Line> {
        let mut line = Followed::default();
        keys.iter().find_map(|key| line.follow(key))
    }

    fn is_smart_close(keys: &[&[u8]]) -> bool {
        submitted(keys).is_some_and(|line| line.is_smart_close())
    }

    #[test]
    fn the_command_typed_alone_is_smart_close() {
        assert!(is_smart_close(&[b"/purlis-smart-close\r"]));
        assert!(is_smart_close(&[b"/purlis:smart-close", b"\r"]));
        assert!(is_smart_close(&[b"/purlis:purlis-smart-close", b"\r"]));
        assert!(is_smart_close(&[
            b"go on",
            b"\x03",
            b"/purlis-smart-close\r"
        ]));
        assert!(is_smart_close(&[
            b"\x1b[200~/purlis-smart-close\x1b[201~",
            b"\r"
        ]));

        // A line starts empty after each Enter.
        let mut line = Followed::default();
        line.follow(b"anything\r");
        assert!(
            line.follow(b"/purlis-smart-close\r")
                .is_some_and(|l| l.is_smart_close())
        );
    }

    #[test]
    fn a_line_that_is_more_or_other_than_the_command_is_not() {
        for keys in [
            &[&b"\r"[..]][..],
            &[b"go on\r"],
            &[b"/purlis-smart-closer\r"],
            &[b"/purlis-smart-close", b"\x03", b"go on\r"],
            &[b"/purlis-smart-close", b"\x03", b"\r"],
            &[b"/\r"],
            &[b"/s\r"],
            &[b"/purlis:s\r"],
            &[b"/purlis:\r"],
            &[b"/smx\r"],
            &[b"/sm now\r"],
            &[b"/purlis-smart-close", b"\x1b\r"],
            &[b"/purlis-smart-close\\", b"\r", b"\r"],
            &[b"/purlis-smart-close\x1b\r\r"],
            &[b"\x1b[200~/purlis-smart-close\nx\x1b[201~\r"],
        ] {
            assert!(!is_smart_close(keys), "{keys:?}");
        }
    }

    #[test]
    fn keys_it_cannot_follow_leave_the_line_unknown_until_the_next_enter() {
        for keys in [
            &[&b"\x1b[A"[..], b"\r"][..],
            &[b"/smart", b"\t", b"\r"],
            &[b"/purlis-smart-close", b"\x1b[D", b"\r"],
            &[b"\x15/smart-close\r"],
            &[b"\x1bOA/smart-close\r"],
        ] {
            assert_eq!(submitted(keys), Some(Line::Unknown), "{keys:?}");
        }
        let mut line = Followed::default();
        assert_eq!(line.follow(b"\x1b[A\r"), Some(Line::Unknown));
        assert!(
            line.follow(b"/purlis-smart-close\r")
                .is_some_and(|l| l.is_smart_close())
        );
    }

    #[test]
    fn words_after_the_whole_command_count() {
        assert!(is_smart_close(&[b"/purlis-smart-close now", b"\r"]));
        assert!(is_smart_close(&[b"/purlis:smart-close and tidy up\r"]));
    }

    #[test]
    fn a_picker_s_enter_on_a_prefix_from_sm_counts() {
        for keys in [
            &[&b"/sm\r"[..]][..],
            &[b"/", b"s", b"m", b"\r"],
            &[b"/smart\r"],
            &[b"/purlis:sm\r"],
            &[b"/purlis-sm\r"],
            &[b"/purlis:purlis-sm\r"],
            &[b"/charter:smart-cl\r"],
        ] {
            assert!(is_smart_close(keys), "{keys:?}");
        }
    }

    #[test]
    fn a_picker_chosen_with_an_arrow_or_tab_is_unknown() {
        for keys in [
            &[&b"/sm"[..], b"\x1b[B", b"\r"][..],
            &[b"/s", b"\x1b[A", b"\r"],
            &[b"/sm", b"\t", b"\r"],
        ] {
            assert_eq!(submitted(keys), Some(Line::Unknown), "{keys:?}");
        }
    }

    #[test]
    fn ctrl_c_clears_a_typed_smart_close() {
        let mut line = Followed::default();
        assert_eq!(line.follow(b"/purlis-smart-close"), None);
        assert_eq!(line.follow(b"\x03"), None);
        assert_eq!(line, Followed::default());
        assert!(!line.follow(b"\r").is_some_and(|l| l.is_smart_close()));
    }

    #[test]
    fn keys_followed_from_now_leave_the_prompt_not_known_until_a_line_is_sent() {
        for keys in [&b""[..], b"x\x7f", b"x\x03", b"\r"] {
            let mut line = Followed::from_now();
            line.follow(keys);
            assert_eq!(line.left(), InPrompt::NotSeen, "{keys:?}");
        }
        let mut line = Followed::from_now();
        line.follow(b"go on");
        assert_eq!(line.left(), InPrompt::Words);
        line.follow(b"\r");
        assert_eq!(line.left(), InPrompt::NotKnown, "a line sent, no turn yet");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn keys_that_never_reached_the_prompt_leave_the_lines_sent_before_them_counted() {
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.no_longer_known();
        line.follow(b"go on\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::NotKnown, "two lines, one turn");
    }

    #[test]
    fn a_prompt_heard_late_pays_for_the_turn_that_ended_with_no_beginning() {
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::NotKnown);
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_prompt_heard_late_pays_for_nothing_while_no_such_turn_has_ended() {
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown, "its turn has not ended");

        // A turn whose beginning was heard, and a line sent after it.
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.own_turn_began();
        line.own_turn_ended();
        line.follow(b"and on\r");
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown, "the newer line's is due");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_line_a_heard_prompt_took_leaves_no_turn_for_a_late_one_to_pay_for() {
        let mut line = Followed::default();
        line.follow(b"go on\r");
        // The end of the turn before it, said twice.
        line.own_turn_ended();
        line.own_turn_began();
        line.own_turn_ended();
        line.follow(b"and on\r");
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_prompt_heard_before_the_end_of_the_turn_before_it_begins_its_own_turn() {
        let mut line = Followed::default();
        line.own_turn_began();
        // Two lines sent in it, whose prompts are heard before it ends, and share the turn after.
        line.follow_while(ChatIs::InATurn, b"one\r");
        line.follow_while(ChatIs::InATurn, b"two\r");
        line.own_turn_began();
        line.own_turn_began();
        line.own_turn_ended();
        line.own_turn_ended();
        assert_eq!(line.turns, Turns::default(), "both turns had a beginning");

        line.follow(b"three\r");
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown, "nothing is due to it");
    }

    /// A chat in the turn of a line whose prompt was heard before the end of the turn before it.
    fn in_the_turn_of_a_line_sent_in_the_one_before() -> Followed {
        let mut line = Followed::default();
        line.own_turn_began();
        line.follow_while(ChatIs::InATurn, b"one\r");
        line.own_turn_began();
        line.own_turn_ended();
        line
    }

    #[test]
    fn a_tool_in_a_turn_whose_prompt_was_heard_takes_no_line_sent_since() {
        let mut line = in_the_turn_of_a_line_sent_in_the_one_before();
        line.follow(b"two\r");
        line.own_turn_made_up();
        assert_eq!(line.left(), InPrompt::NotKnown, "its own prompt is due");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn ctrl_c_in_a_turn_whose_prompt_was_heard_early_empties_no_words() {
        let mut line = Followed::default();
        line.own_turn_began();
        line.own_turn_began();
        line.own_turn_ended();
        line.follow(b"half a thought\x03");
        assert_eq!(line.left(), InPrompt::NotKnown);

        let mut line = Followed::default();
        line.own_turn_began();
        line.own_turn_ended();
        line.follow(b"half a thought\x03");
        assert_eq!(line.left(), InPrompt::Nothing, "at rest");
    }

    #[test]
    fn a_prompt_made_up_takes_the_line_and_the_prompt_itself_takes_no_second_one() {
        for heard_in_the_turn in [true, false] {
            let mut line = Followed::default();
            line.follow(b"go on\r");
            line.own_turn_made_up();
            assert_eq!(line.left(), InPrompt::Nothing);
            if heard_in_the_turn {
                line.own_turn_began();
                line.own_turn_ended();
                line.follow(b"and on\r");
            } else {
                line.own_turn_ended();
                line.follow(b"and on\r");
                line.own_turn_ended();
                line.prompt_heard_late();
            }
            assert_eq!(line.left(), InPrompt::NotKnown, "{heard_in_the_turn}");
        }
    }

    #[test]
    fn a_prompt_heard_late_of_a_line_let_go_of_takes_no_newer_line() {
        let start = Instant::now();
        let within = Duration::from_secs(1);
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.moved(start);
        line.own_turn_ended();
        line.lapse(start + within, within);
        line.follow(b"and on\r");
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown);
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_smart_close_typed_in_a_line_followed_from_now_is_one() {
        let mut line = Followed::from_now();
        assert!(
            line.follow(b"/purlis-smart-close\r")
                .is_some_and(|l| l.is_smart_close())
        );
    }

    #[test]
    fn text_put_in_the_prompt_is_there_until_it_is_sent_or_cleared() {
        for (keys, left) in [
            (&b""[..], InPrompt::PutThere),
            (b"x", InPrompt::PutThere),
            (b"x\x7f", InPrompt::PutThere),
            (b"\x1b[D", InPrompt::NotKnown),
            (b"\r", InPrompt::NotKnown),
            (b"\x03", InPrompt::Nothing),
        ] {
            let mut line = Followed::default();
            line.put_there();
            line.follow(keys);
            assert_eq!(line.left(), left, "{keys:?}");
        }
    }

    #[test]
    fn a_line_longer_than_any_command_is_not_followed() {
        let mut line = Followed::default();
        line.follow(&[b'x'; LONGEST + 1]);
        assert_eq!(line.line, Line::Unknown);
    }

    #[test]
    fn backspace_takes_back_a_whole_character() {
        assert!(is_smart_close(&[
            "/smart-closé".as_bytes(),
            b"\x7f",
            b"e\r"
        ]));
    }

    #[test]
    fn only_the_first_enter_in_one_write_is_the_one_answered() {
        assert_eq!(
            submitted(&[b"go on\r/smart-close\r"]),
            Some(Line::Typed(b"go on".to_vec()))
        );
    }
}
