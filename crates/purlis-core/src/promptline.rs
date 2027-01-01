// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The line the person has typed into a chat's pane since their last Enter, read from their own
//! keys (#1361): followed by the window, and by the session host for its own copy (#10601). It is
//! what a smart-close pass is issued on: a `UserPromptSubmit` report comes from inside the chat,
//! where anything can send one, and the person's keys never do.
//!
//! **Known, or not.** Printable keys, a paste and Backspace are followed, and a paste that has begun
//! counts as words until it has ended; Ctrl+C empties the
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
//! empty it, and during a turn it may stop the turn and leave the words, or put the last line sent
//! back. What the prompt holds is then not known until the person sends a line. Nor is it in a chat
//! whose keys were not followed from its start ([`Followed::from_now`]).
//!
//! **A line sent holds the prompt back until its own turn begins** ([`Followed::own_turn_began`]):
//! a command may change what the prompt shows, and one sent during a turn may run only once that
//! turn is over. The hook that says a turn began does not say who began it, so it is that line's
//! only where nothing else could have begun it: one line, sent at rest, with none of purlis's own
//! and no work of the chat's that may wake it. A turn takes one line, and those it left may each
//! still begin one ([`Followed::lapse`]): what the prompt holds is not known until none is left and
//! the person sends another.
//!
//! **A turn may run in a chat that reads as at rest**: the hook of a line sent during a turn is
//! heard before that turn's end, which then reads as the chat's. A line sent, or a Ctrl+C, is taken
//! as one in a turn wherever one may run. **A turn may also go on past an end that was heard**,
//! where a hook stopped it from ending, and nothing says so as it does.
//!
//! **Ctrl+S may put the words in the prompt aside**, and they come back once the next line is sent:
//! the prompt is known again once two later lines are taken. They may come back only as the turn of
//! the first ends, and not into a prompt that holds others, so the second counts only where all of
//! it was typed after that ([`Followed::the_first_is_over`]).
//!
//! **It is known by proof** where who follows the keys asks for that ([`Followed::proving`]): the
//! harness reported the whole prompt it took, and it is the whole line sent
//! (`promptline/proof.rs`). Then only lines matched so count after a Ctrl+S, and one key not seen
//! leaves it not known for the rest of the chat's run.

use std::time::{Duration, Instant};

use crate::dispatched::InPrompt;

#[cfg(test)]
mod orders;
mod proof;
mod unsure;
pub use proof::{WholePrompt, is_measured, key_of};
pub use unsure::Unsure;

/// The longest line followed, as a bound on what is held per chat. Words after the command
/// count, so it is room for a sentence, not for the command alone.
const LONGEST: usize = 4096;

/// How much of a command's name a typed prefix must have, after its `/` and any prefix: `sm`.
const FLOOR: usize = 2;

/// The part of the time a line is taken within that must be quiet before a nudge is believed: one
/// said before the last line was sent may be heard after it.
const A_NUDGE_IS_LATE_WITHIN: u32 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Exactly this is in the prompt.
    Typed(Typed),
    /// Something this cannot follow happened since the last Enter.
    Unknown,
}

impl Default for Line {
    fn default() -> Self {
        Self::Typed(Typed::default())
    }
}

/// What is typed on a line. **The words themselves only where who follows it asks for them**
/// ([`Followed::without_words`]): the rest of the rule needs how many characters there are and
/// which of them are backslashes.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Typed {
    characters: usize,
    /// Where its backslashes are: one at its end makes Enter a newline.
    backslashes: Vec<usize>,
    /// The bytes typed, or none where they are not kept.
    words: Vec<u8>,
}

/// The words leave memory with the line.
impl Drop for Typed {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.words);
    }
}

/// Neither the words nor how many: a log or a failed test may print it.
impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("..")
    }
}

impl Typed {
    fn is_empty(&self) -> bool {
        self.characters == 0
    }

    /// Adds `byte`, one of a character's, answering whether there was room for it.
    fn push(&mut self, byte: u8, keeps_words: bool) -> bool {
        if self.characters >= LONGEST || self.words.len() >= LONGEST {
            return false;
        }
        let goes_on = byte & 0xc0 == 0x80 && !self.is_empty();
        if !goes_on {
            if byte == b'\\' {
                self.backslashes.push(self.characters);
            }
            self.characters += 1;
        }
        if keeps_words {
            // Room for the longest from the first, so growing never leaves a copy behind.
            if self.words.capacity() < LONGEST {
                self.words.reserve_exact(LONGEST);
            }
            self.words.push(byte);
        }
        true
    }

    /// Takes back one character, however many bytes it is.
    fn backspace(&mut self) {
        self.characters = self.characters.saturating_sub(1);
        if self.backslashes.last() == Some(&self.characters) {
            self.backslashes.pop();
        }
        while self.words.pop().is_some_and(|byte| byte & 0xc0 == 0x80) {}
    }

    fn ends_with_a_backslash(&self) -> bool {
        self.backslashes
            .last()
            .is_some_and(|at| at + 1 == self.characters)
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
    /// Whether work of the chat's own was out at any time, or may have been. It wakes the chat for
    /// turns no line began, so from then on only a prompt heard as it was sent takes a line: a
    /// tool, or a prompt heard late, may be of such a turn.
    work_was_out: bool,
    /// Whether the words typed are not kept ([`Self::without_words`]).
    keeps_no_words: bool,
    /// How many lines are to be taken before words put aside are back and sent.
    put_aside: usize,
    /// Whether the line still to be taken was sent once the first since a Ctrl+S was over
    /// ([`Self::the_first_is_over`]).
    follows_the_first: bool,
    /// Whether a key of the line was typed before that.
    begun_too_soon: bool,
    /// Whether the harness may show a question ([`Self::asks`]).
    asked: bool,
    /// Whether an Escape was typed at any time, by the person or by purlis, or may have been: the
    /// prompt may then read letters as commands, which bring back other words.
    may_read_commands: bool,
    /// Whether its harness never says that it sits idle ([`Self::never_says_idle`]).
    never_says_idle: bool,
    /// Whether the turn heard to begin last can only be that of the last line sent, the one line that
    /// waited for one ([`Self::reported`]).
    took_the_only_line: bool,
    /// Whether a character was typed last on a line that is not known, so an Enter sends something.
    surely_holds_some: bool,
    /// What proves the prompt empty, where that is asked for ([`Self::proving`]).
    proof: Option<proof::Proof>,
    /// Whether a key went in, or may have, that was not followed here: the keys were followed from
    /// now only, never arrived, or nobody said whose they are.
    missed_a_key: bool,
    /// Whether the keys were followed from now only ([`Self::from_now`]).
    from_now_only: bool,
    /// Whether the line holds more than its words say: a paste, or characters whose words were not
    /// kept.
    not_whole: bool,
    /// How many bytes of its end marker came last in a paste that has begun and not ended
    /// ([`Self::pasted`]). None outside one.
    pasting: Option<usize>,
}

/// **Which of a chat's own turns ended with no beginning heard**, which is what a prompt heard late
/// may pay for ([`Followed::prompt_heard_late`]). A prompt may be heard before the end of the turn
/// before its own, and several may share one turn, so those heard while a turn runs are together
/// the beginning of the turn after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Turns {
    /// Whether a turn runs whose beginning was heard, or may. **It may say so once none does**: a
    /// line taken into the turn it was sent in, or a turn stopped with no end said, leaves it set.
    /// The next turn that starts a tool puts it right ([`Followed::own_tool_began`]).
    running: bool,
    /// Whether a prompt was heard while it runs.
    next_begun: bool,
    /// How many ended with no beginning heard, and a line sent before that no turn had taken.
    not_begun: usize,
    /// How many prompts were made up from what a turn did ([`Followed::own_tool_began`]) and
    /// never heard themselves.
    made_up: usize,
    /// How many lines were let go of ([`Followed::lapse`]) with no prompt heard since: the turn of
    /// one may still run.
    let_go: usize,
    /// Whether the next prompt told of is made up ([`Followed::next_prompt_is_made_up`]).
    next_is_made_up: bool,
    /// Whether the next end told of is another of the same turn ([`Followed::next_end_is_another`]).
    next_is_another_end: bool,
    /// Whether the turn that ended last may go on: a hook may have stopped it from ending. Not once
    /// the chat was quiet for the time a line is taken within, or its harness said it sits idle.
    may_go_on: bool,
    /// Whether its harness said that it sits idle, with nothing begun, ended or sent since.
    sits_idle: bool,
    /// Whether a turn went on past an end at any time, as one may again.
    went_on: bool,
    last: Last,
}

/// What was heard last of a chat's own turns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Last {
    #[default]
    Other,
    /// A prompt, with no tool since.
    Prompt,
    /// An end, with no line sent since.
    End,
}

impl Followed {
    /// The line in a chat whose keys are followed from now, not from its start: what its prompt
    /// already holds is not known.
    pub fn from_now() -> Self {
        Self {
            lost: Some(Unsure::NotFromItsStart),
            work_was_out: true,
            missed_a_key: true,
            from_now_only: true,
            may_read_commands: true,
            ..Self::default()
        }
    }

    /// **The line in a chat taken over with its prompt known to be empty** (#10601), at its harness's
    /// own prompt: every key before was seen by who handed it over, which said no more than that. So
    /// an Escape may have been typed before, and work of its own may have been out.
    pub fn taken_over() -> Self {
        Self {
            work_was_out: true,
            may_read_commands: true,
            ..Self::default()
        }
    }

    /// **Whether who takes the chat over may be told what its prompt holds**, in a chat at rest at
    /// `at`. That is all they are told, so nothing else may bear on it: every key was followed, no
    /// words are put aside, no paste goes on, no turn runs or goes on, the next one is not one that no
    /// line began, no line waits for one or for its report, and its harness is at its own
    /// prompt.
    pub fn may_be_handed_over(&self, at: Instant, within: Duration) -> bool {
        let is_over = !self.turns.may_go_on || self.quiet(at, within);
        is_over
            && !self.missed_a_key
            && self.lost.is_none()
            && self.put_aside == 0
            && self.sent == 0
            && self.purlis_sent == 0
            && !self.may_take_no_line
            && self.pasting.is_none()
            && !self.turns.running
            && self.turns.let_go == 0
            && !self.asked
            && self.proof.as_ref().is_none_or(proof::Proof::is_settled)
    }

    /// **Follows the keys without keeping what they typed**, for who never asks which words were
    /// sent: [`Line::is_smart_close`] then answers no.
    #[must_use]
    pub fn without_words(mut self) -> Self {
        self.keeps_no_words = true;
        self
    }

    /// **Proves the prompt empty by what the harness reports of it**, under the chat's prompt key,
    /// in a chat whose keys are followed from its start. The words of the line being
    /// typed are then held until Enter, whatever [`Self::without_words`] said, and only at the
    /// harness's own prompt, as far as that can be told ([`Self::asks`],
    /// [`Self::session_started`]).
    #[must_use]
    pub fn proving(mut self, key: crate::skillspan::PromptSalt) -> Self {
        self.proof = Some(proof::Proof::under(key));
        self
    }

    /// **Never known again, for the rest of the chat's run**: keys may have gone in before who
    /// follows them did, a Ctrl+S among them.
    #[must_use]
    pub fn never_proven(mut self) -> Self {
        self.proof = Some(proof::Proof::of_keys_missed());
        self
    }

    /// **The chat's harness never says that it sits idle** ([`crate::harness::Harness::says_when_idle`]):
    /// a quiet minute at rest is then taken for it, as nothing better comes. No such harness was seen
    /// to put words aside with Ctrl+S.
    pub fn never_says_idle(&mut self) {
        self.never_says_idle = true;
    }

    /// No turn runs, or goes on, and none of the lines sent is still to be reported.
    fn is_idle(&mut self) {
        self.turns.sits_idle = true;
        if let Some(proof) = &mut self.proof {
            proof.none_is_to_be_reported();
        }
    }

    /// The harness may show a question from now on, whatever the board says yet.
    pub fn asks(&mut self) {
        self.forgets_words();
        self.asked = true;
    }

    /// No question of the harness is open any more: the chat's own turn ended with no work of its own
    /// out. **A prompt it took says no such thing**: a line sent before the question may be heard
    /// while it is open.
    pub fn asks_no_more(&mut self) {
        self.asked = false;
    }

    /// Whether the harness may show a question.
    pub fn may_be_asked(&self) -> bool {
        self.asked
    }

    /// The chat's own run said that its session started, or was cleared, so its harness is at its own
    /// prompt. Never told of one compacted, which happens within a turn.
    pub fn session_started(&mut self) {
        self.asked = false;
        if let Some(proof) = &mut self.proof {
            proof.session_started();
        }
    }

    /// The words of the line being typed are let go of, where they are held for a proof: the
    /// harness shows a prompt of its own, or what its prompt holds is no longer known.
    pub fn forgets_words(&mut self) {
        if self.proof.is_some()
            && let Line::Typed(typed) = &mut self.line
        {
            self.not_whole |= !typed.is_empty();
            zeroize::Zeroize::zeroize(&mut typed.words);
        }
    }

    /// Something was written into the chat, so the report of a line sent before proves nothing.
    fn touched(&mut self) {
        if let Some(proof) = &mut self.proof {
            proof.touched();
        }
    }

    /// Whether a key typed now, while the chat is as `chat_is` says, comes after the turn of the
    /// first line since a Ctrl+S: the words put aside come back as that turn ends. **Only its harness
    /// says so**, where it ever does ([`Self::never_says_idle`]): a hook may hold a turn's end back
    /// for longer than a minute, with nothing said.
    fn the_first_is_over(&self, chat_is: ChatIs) -> bool {
        self.put_aside == 1
            && chat_is == ChatIs::AtRest
            && self.sent == 0
            && self.purlis_sent == 0
            && self.turns.let_go == 0
            && self.turns.sits_idle
    }

    /// The person sent `line`, or what was left in the prompt, `after_the_first` as
    /// [`Self::the_first_is_over`] says of all of it.
    fn sent_to_prove(&mut self, line: &Line, after_the_first: bool) {
        let whole = !std::mem::take(&mut self.not_whole);
        if let Some(proof) = &mut self.proof {
            let words = match line {
                Line::Typed(typed) if whole && !typed.is_empty() => Some(typed.words.as_slice()),
                Line::Typed(_) | Line::Unknown => None,
            };
            proof.line_sent(words, after_the_first);
        }
    }

    /// **The chat's own run reported it took the whole prompt `said`**, heard after
    /// [`Self::own_turn_began`]. Says nothing where no proof is asked for.
    pub fn reported(&mut self, said: &WholePrompt) {
        let only_line = std::mem::take(&mut self.took_the_only_line);
        let proof = self.proof.as_mut();
        let Some(taken) = proof.and_then(|proof| proof.reported(said, only_line)) else {
            return;
        };
        if taken.since_put_aside {
            self.put_aside = match self.put_aside {
                // Sent before the turn of the first was over, it may have gone before the words
                // came back.
                1 if !taken.after_the_first => 1,
                waits_for => waits_for.saturating_sub(1),
            };
        }
        if taken.empties {
            self.lost = None;
            self.sent = 0;
            self.said_not_taken = false;
        }
    }

    /// Whether any of the words typed are held.
    #[cfg(test)]
    pub fn holds_words(&self) -> bool {
        matches!(&self.line, Line::Typed(typed) if !typed.words.is_empty())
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
            Line::Typed(_) if self.put_aside > 0 && self.sent == 0 => Unsure::PutAside,
            Line::Typed(_) => Unsure::NotTakenYet,
        })
    }

    /// Keys followed here never reached the prompt. The lines sent before them still count.
    pub fn no_longer_known(&mut self) {
        if let Some(proof) = &mut self.proof {
            proof.missed_a_key();
        }
        self.missed_a_key = true;
        self.lose(Unsure::NotDelivered);
        self.put_there = false;
        self.pasting = None;
        self.line = Line::default();
    }

    /// `bytes` were typed, and nobody said whose they are: what they did to the prompt is not
    /// known, and a line among them may begin the next turn.
    pub fn typed_by_no_one_said(&mut self, bytes: &[u8]) {
        if let Some(proof) = &mut self.proof {
            proof.missed_a_key();
        }
        self.missed_a_key = true;
        self.may_read_commands |= bytes.contains(&0x1b);
        if find(bytes, PASTE_ENDS).is_some() {
            self.pasting = None;
        }
        if bytes.contains(&PUTS_ASIDE) {
            self.puts_aside();
        }
        self.lose(Unsure::NotFollowed);
        self.line = Line::Unknown;
        self.surely_holds_some = false;
        self.may_take_no_line |= bytes.contains(&b'\r');
    }

    /// Words may be put aside, or put back. They come back once a line is sent, and go with the
    /// next: two lines sent after this are to be taken.
    fn puts_aside(&mut self) {
        self.lose(Unsure::PutAside);
        // Where a report says whether that is all it held, the next line is followed as if the
        // prompt were empty: one that was not is reported otherwise.
        self.line = if self.proof.is_some() {
            Line::default()
        } else {
            Line::Unknown
        };
        self.not_whole = false;
        self.surely_holds_some = false;
        self.follows_the_first = false;
        self.begun_too_soon = false;
        // Where lines are matched, only those sent from now on count ([`Self::reported`]).
        self.put_aside = if let Some(proof) = &mut self.proof {
            proof.puts_aside();
            2
        } else {
            self.sent.saturating_add(2)
        };
    }

    /// **A turn was stopped, or may have been**: words may be left in the prompt, or the last line
    /// sent put back there, so what it holds is not known, though it was empty before. By purlis's own
    /// interrupt, which is an Escape as the person's is ([`crate::dispatched::INTERRUPT`]).
    pub fn interrupted(&mut self) {
        self.may_read_commands = true;
        self.may_be_stopped();
    }

    /// [`Self::interrupted`], by a key of the person's.
    fn may_be_stopped(&mut self) {
        self.touched();
        self.forgets_words();
        self.lose(Unsure::StoppedWithWords);
        // What it left there keeps the words put aside from coming back.
        self.begun_too_soon |= self.put_aside > 0;
    }

    /// purlis puts text in the prompt, for the person to send.
    pub fn put_there(&mut self) {
        self.touched();
        self.forgets_words();
        self.not_whole = self.proof.is_some();
        self.put_there = true;
    }

    /// purlis types a line of its own, which begins a turn.
    pub fn purlis_sent(&mut self) {
        self.purlis_sent_line(None);
    }

    /// [`Self::purlis_sent`], where the line may be kept out yet ([`Self::purlis_did_not_send`]).
    /// Answers whether that alone made what the prompt holds not known.
    pub fn purlis_sends(&mut self) -> bool {
        let was_known = self.lost.is_none();
        self.purlis_sent_line(None);
        was_known && self.lost.is_some()
    }

    /// **The line [`Self::purlis_sends`] told of was not typed after all**, for certain: none of it
    /// reached the prompt. `made_it_unknown` is what that answered.
    pub fn purlis_did_not_send(&mut self, made_it_unknown: bool) {
        self.purlis_sent = self.purlis_sent.saturating_sub(1);
        if made_it_unknown && self.lost == Some(Unsure::SentBeforeAnotherWasTaken) {
            self.lost = None;
        }
    }

    /// [`Self::purlis_sent`], by the `bytes` it types: its report is then known for its own.
    pub fn purlis_typed(&mut self, bytes: &[u8]) {
        let line = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        let line = line
            .strip_prefix(PASTE_STARTS)
            .and_then(|pasted| pasted.strip_suffix(PASTE_ENDS))
            .unwrap_or(line);
        let is_words = |byte: &u8| *byte == b'\n' || (*byte >= 0x20 && *byte != 0x7f);
        let whole = !line.is_empty() && line.iter().all(is_words);
        self.purlis_sent_line(whole.then_some(line));
    }

    fn purlis_sent_line(&mut self, words: Option<&[u8]>) {
        self.forgets_words();
        if let Some(proof) = &mut self.proof {
            proof.line_sent(words, false);
        }
        self.touched();
        self.purlis_sent = self.purlis_sent.saturating_add(1);
        self.a_line_follows_the_end();
        if self.sent > 0 {
            self.lose(Unsure::SentBeforeAnotherWasTaken);
        }
    }

    /// The person's lines `bytes` holds are typed as the chat wakes: the turn that begins next may
    /// be its wake line's.
    pub fn handed(&mut self, bytes: &[u8]) {
        let sent = self.sent;
        let submitted = self.follow_while(ChatIs::InATurn, bytes);
        // Its report proves nothing: the wake line goes in beside it.
        self.touched();
        if submitted.is_some() {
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

    /// Whether nothing moved for `within` at `at`.
    fn quiet(&self, at: Instant, within: Duration) -> bool {
        self.moved
            .is_some_and(|moved| at.saturating_duration_since(moved) >= within)
    }

    /// An end heard after a line was sent is not the one before it said twice.
    fn a_line_follows_the_end(&mut self) {
        self.turns.sits_idle = false;
        if self.turns.last == Last::End {
            self.turns.last = Last::Other;
        }
    }

    /// Work of the chat's own is out, which may wake it for a turn no line began.
    pub fn work_is_out(&mut self) {
        self.work_was_out = true;
    }

    /// **The lines no turn took are let go of**, in a chat at rest at `at` where nothing moved for
    /// `within`: one still to run would have begun its turn. A command may begin none. What they
    /// left in the prompt is not known all the same, until the person sends another, and a turn of
    /// theirs that was never heard may still run. So may one thought to run in a chat that reads as
    /// at rest, which counts as one more.
    pub fn lapse(&mut self, at: Instant, within: Duration) {
        if self.quiet(at, within) {
            if self.sent > 0 {
                self.lose(Unsure::BeganNoTurn);
            }
            let let_go = self
                .sent
                .saturating_add(self.purlis_sent)
                .saturating_add(usize::from(self.may_take_no_line))
                .saturating_add(usize::from(self.turns.running));
            self.turns.let_go = self.turns.let_go.saturating_add(let_go);
            self.turns.running = false;
            self.turns.next_begun = false;
            self.put_aside = self.put_aside.min(2);
            self.follows_the_first = false;
            self.sent = 0;
            self.purlis_sent = 0;
            self.may_take_no_line = false;
            // A prompt still to be heard was one of a line let go of here.
            self.turns.not_begun = 0;
            self.turns.made_up = 0;
        }
    }

    /// A turn of the chat's own began, as its prompt said when it was sent.
    pub fn own_turn_began(&mut self) {
        self.turns.sits_idle = false;
        self.took_the_only_line = false;
        if std::mem::take(&mut self.turns.next_is_made_up) {
            return self.own_tool_began();
        }
        // It may have been heard in the turn of a line let go of, and begins the next then.
        let may_run = std::mem::take(&mut self.turns.let_go) > 0;
        if self.turns.running {
            if self.turns.made_up > 0 {
                // The prompt that was made up, heard after all: it took its line then.
                self.turns.made_up -= 1;
                self.turns.last = Last::Prompt;
                return;
            }
            self.turns.next_begun = true;
        }
        self.turns.next_begun |= may_run;
        self.turns.running = true;
        self.turns.last = Last::Prompt;
        self.took_the_only_line = self.sent == 1
            && self.purlis_sent == 0
            && self.lost.is_none()
            && !self.may_take_no_line
            && !self.work_was_out;
        self.takes_a_line();
    }

    /// The prompt [`Self::own_turn_began`] is told of next is one made up
    /// ([`Self::own_tool_began`]): said apart, where it comes the way a heard one does.
    pub fn next_prompt_is_made_up(&mut self) {
        self.turns.next_is_made_up = true;
    }

    /// The chat's own run began a tool.
    ///
    /// **In a turn, it says the prompts heard so far are that turn's**: a line sent during a tool
    /// call is taken into the turn, its prompt heard there, and begins none of its own. One whose
    /// prompt is heard as the last answer ends begins the next turn, with no tool between.
    ///
    /// **Where no turn was heard to begin, one runs all the same** whose prompt was not heard
    /// (#8904), and takes a line. That prompt may still be heard, and takes no second one. It takes
    /// none where the turn may be that of a line let go of, one the chat's own work began, or the
    /// last one, gone on past its end.
    pub fn own_tool_began(&mut self) {
        self.turns.sits_idle = false;
        self.turns.last = Last::Other;
        if self.turns.running {
            self.turns.next_begun = false;
            return;
        }
        self.turns.running = true;
        self.turns.went_on |= self.turns.may_go_on;
        if self.turns.let_go > 0 || self.work_was_out || self.turns.may_go_on {
            return;
        }
        self.turns.made_up = self.turns.made_up.saturating_add(1);
        self.takes_a_line();
    }

    /// **A prompt of the chat's own was heard late**, from what its hook kept because nobody took
    /// it in time. It pays for the oldest turn that ended with no beginning heard, and for nothing
    /// where there is none, or where the chat's own work may have begun that turn: whose it was is
    /// then not known, and the lines sent stay as they are.
    pub fn prompt_heard_late(&mut self) {
        if self.turns.made_up > 0 {
            self.turns.made_up -= 1;
        } else if self.turns.not_begun > 0 {
            self.turns.not_begun -= 1;
            if !self.work_was_out {
                self.takes_a_line();
            }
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
        } else if self.sent > 0 {
            self.sent -= 1;
            // Where lines are matched, only one that was counts ([`Self::reported`]).
            let follows_the_first = std::mem::take(&mut self.follows_the_first);
            if self.proof.is_none() && (self.put_aside != 1 || follows_the_first) {
                self.put_aside = self.put_aside.saturating_sub(1);
            }
        }
        // No more turns are owed a prompt than lines are still to be taken.
        let to_take = self.sent.saturating_add(self.purlis_sent);
        self.turns.not_begun = self.turns.not_begun.min(to_take);
    }

    /// The end [`Self::own_turn_ended`] is told of next is another of a turn that ended before: a
    /// hook had stopped it from ending, and one may again.
    pub fn next_end_is_another(&mut self) {
        self.turns.next_is_another_end = true;
        self.turns.went_on = true;
    }

    /// **The chat's harness said at `at` that it sits idle**, so no turn of it runs, or goes on. Not
    /// where something moved shortly before, by the time a line is taken `within`: a turn may have
    /// begun since it was said. Answers whether it counts.
    pub fn sits_idle(&mut self, at: Instant, within: Duration) -> bool {
        if !self.quiet(at, within / A_NUDGE_IS_LATE_WITHIN) {
            return false;
        }
        self.turns.running = false;
        self.turns.next_begun = false;
        self.turns.may_go_on = false;
        self.turns.let_go = 0;
        self.is_idle();
        true
    }

    /// A turn of the chat's own ended. Answers [`Unsure::NotTakenYet`] the first time one ends
    /// with a line still to be taken and nothing else the matter: its turn was not heard to begin.
    pub fn own_turn_ended(&mut self) -> Option<Unsure> {
        self.turns.sits_idle = false;
        let another = std::mem::take(&mut self.turns.next_is_another_end);
        let last = std::mem::replace(&mut self.turns.last, Last::End);
        if self.turns.running {
            self.turns.running = std::mem::take(&mut self.turns.next_begun);
            // Where it may be the last end said twice, a turn thought to run may run still. So may
            // one begun by a prompt heard while the last turn went on.
            let said_twice = last == Last::End && !self.turns.running;
            if said_twice || (another && last == Last::Prompt) {
                self.turns.let_go = self.turns.let_go.saturating_add(1);
            }
        } else if self.turns.let_go > 0 {
            self.turns.let_go -= 1;
        } else if !another
            && last != Last::End
            && self.turns.not_begun < self.sent.saturating_add(self.purlis_sent)
        {
            self.turns.not_begun += 1;
        }
        self.turns.may_go_on = true;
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
        if chat_is == ChatIs::ShowingAPrompt
            && self.pasting.is_none()
            && matches!(bytes, [b'0'..=b'9'])
        {
            self.touched();
            self.forgets_words();
            return None;
        }
        if self.quiet(at, within) {
            self.turns.may_go_on = false;
            if self.never_says_idle && self.may_be(chat_is) == ChatIs::AtRest {
                self.is_idle();
            }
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

    /// What the chat may be doing, where it reads as doing `chat_is`: in a turn, where one may run
    /// ([`Turns::running`]).
    fn may_be(&self, chat_is: ChatIs) -> ChatIs {
        if chat_is.at_rest() && self.turns.running {
            ChatIs::InATurn
        } else {
            chat_is
        }
    }

    /// Follows the person's `bytes`, typed while the chat is as `chat_is` says, answering the
    /// line the first Enter in them submitted, if one did. Only the first: it is the one that can
    /// land in a chat waiting for the person, and every later one lands in the turn the first
    /// began.
    pub fn follow_while(&mut self, chat_is: ChatIs, bytes: &[u8]) -> Option<Line> {
        self.work_was_out |= chat_is == ChatIs::AtRestWithWorkOut;
        let chat_is = self.may_be(chat_is);
        let at_a_question = chat_is == ChatIs::ShowingAPrompt;
        if at_a_question {
            self.forgets_words();
        }
        let mut submitted = None;
        let mut rest = bytes;
        while let Some(&byte) = rest.first() {
            self.touched();
            // Where a question is shown, only a character may be in the chat's own prompt.
            let is_pasted = self.pasting.is_some() || rest.starts_with(PASTE_STARTS);
            let is_text = is_pasted || (byte >= 0x20 && byte != 0x7f);
            if self.put_aside > 0
                && (is_pasted || byte != b'\r')
                && (is_text || !at_a_question)
                && !self.the_first_is_over(chat_is)
            {
                self.begun_too_soon = true;
            }
            if let Some(ends) = self.pasting {
                self.not_whole = self.proof.is_some();
                rest = self.pasted(ends, rest, at_a_question);
                continue;
            }
            if let Some(body) = rest.strip_prefix(PASTE_STARTS) {
                self.not_whole = self.proof.is_some();
                self.pasting = Some(0);
                rest = body;
                continue;
            }
            rest = &rest[1..];
            match byte {
                b'\r' => {
                    let line = std::mem::take(&mut self.line);
                    let surely_sends = std::mem::take(&mut self.surely_holds_some);
                    // A backslash before Enter is a newline to the harnesses, not a submit.
                    if matches!(&line, Line::Typed(typed) if typed.ends_with_a_backslash()) {
                        self.lose(Unsure::NotFollowed);
                        self.line = Line::Unknown;
                        continue;
                    }
                    if chat_is == ChatIs::ShowingAPrompt {
                        // An option picked there sends nothing typed before it. Words with it may
                        // be the answer, or still be in the chat's prompt.
                        if line.holds_some() {
                            self.lose(Unsure::AnsweredWithWords);
                            self.sent_to_prove(&Line::Unknown, false);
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
                        let follows_the_first = !std::mem::take(&mut self.begun_too_soon)
                            && self.the_first_is_over(chat_is);
                        self.sent_to_prove(&line, follows_the_first);
                        self.put_there = false;
                        self.said_not_taken = false;
                        self.a_line_follows_the_end();
                        self.sent = self.sent.saturating_add(1);
                        // Where it may have sent nothing, it is not one of the lines words put
                        // aside wait for.
                        if self.proof.is_none()
                            && self.put_aside > 0
                            && line == Line::Unknown
                            && !surely_sends
                        {
                            self.put_aside = self.put_aside.saturating_add(1);
                        } else {
                            self.follows_the_first |= follows_the_first;
                        }
                        self.may_take_no_line |= chat_is == ChatIs::AtRestWithWorkOut;
                    } else if self.lost.is_some() || self.put_aside > 0 {
                        // It sent what may have been left there, if anything was.
                        self.sent_to_prove(&Line::Unknown, false);
                        self.may_take_no_line = true;
                        self.turns.sits_idle = false;
                    }
                    if submitted.is_none() {
                        submitted = Some(line);
                    }
                }
                0x7f | 0x08 => {
                    self.surely_holds_some = false;
                    let held_some = self.line.holds_some();
                    self.line.backspace();
                    if self.may_read_commands && held_some && !self.line.holds_some() {
                        // What was counted may have been a command, and its words are there.
                        self.lose(Unsure::NotFollowed);
                    }
                }
                0x03 => {
                    // It is known to empty the prompt only in a chat at rest, with no line still to
                    // be taken. Anywhere else it may stop a turn.
                    let may_be_busy = !chat_is.at_rest()
                        || self.work_was_out
                        || self.turns.let_go > 0
                        || self.turns.may_go_on
                        || self.turns.went_on;
                    let still_to_take = self.sent > 0 || self.purlis_sent > 0;
                    if self.line == Line::Unknown {
                        self.lose(Unsure::NotFollowed);
                    } else if still_to_take || may_be_busy {
                        self.may_be_stopped();
                    }
                    self.put_there = false;
                    self.surely_holds_some = false;
                    self.line = Line::default();
                    self.not_whole = false;
                }
                PUTS_ASIDE => self.puts_aside(),
                0x1b => {
                    let after = past_escape(rest);
                    let key = &rest[..rest.len() - after.len()];
                    self.may_read_commands |=
                        !matches!(key, [b'[' | b'O', ..]) || may_interrupt(key);
                    if spells_ctrl_s(key) {
                        self.puts_aside();
                    } else if !chat_is.at_rest() && may_interrupt(key) {
                        // A question its harness asks is asked in a turn, which either key ends.
                        self.may_be_stopped();
                    }
                    self.not_followed(chat_is);
                    rest = after;
                }
                0x00..=0x1f => self.not_followed(chat_is),
                _ => self.push(byte, at_a_question),
            }
        }
        submitted
    }

    /// Follows `bytes`, which go on a paste, up to its end marker where that is among them, and
    /// answers what comes after it. The marker may come over several writes: its first `ends` bytes
    /// were the last ones before these.
    fn pasted<'a>(&mut self, ends: usize, bytes: &'a [u8], at_a_question: bool) -> &'a [u8] {
        if ends > 0 {
            let marker = &PASTE_ENDS[ends..];
            if let Some(after) = bytes.strip_prefix(marker) {
                self.pasting = None;
                return after;
            }
            if marker.starts_with(bytes) {
                self.pasting = Some(ends + bytes.len());
                return &[];
            }
            // They were no marker, so they were pasted, an escape first.
            self.lose(Unsure::NotFollowed);
            self.line = Line::Unknown;
        }
        let end = find(bytes, PASTE_ENDS);
        let begun = (1..PASTE_ENDS.len())
            .rev()
            .find(|&long| bytes.ends_with(&PASTE_ENDS[..long]))
            .filter(|_| end.is_none())
            .unwrap_or(0);
        let pasted = &bytes[..end.unwrap_or(bytes.len() - begun)];
        for (at, &byte) in pasted.iter().enumerate() {
            // A newline in a paste is a newline in the prompt, never an Enter.
            if byte < 0x20 {
                let rest = &pasted[at + 1..];
                let key = &rest[..rest.len() - past_escape(rest).len()];
                // A Ctrl+S inside a paste counts as words put aside too.
                if byte == PUTS_ASIDE || (byte == 0x1b && spells_ctrl_s(key)) {
                    self.puts_aside();
                    self.not_whole = self.proof.is_some();
                }
                self.lose(Unsure::NotFollowed);
                self.line = Line::Unknown;
            } else {
                self.push(byte, at_a_question);
            }
        }
        self.pasting = end.is_none().then_some(begun);
        match end {
            Some(end) => &bytes[end + PASTE_ENDS.len()..],
            None => &[],
        }
    }

    /// A key that cannot be followed. Where the harness shows a prompt it goes to that prompt, so
    /// a line known to be empty before it still is once an option is picked there.
    fn not_followed(&mut self, chat_is: ChatIs) {
        if chat_is != ChatIs::ShowingAPrompt || self.put_there || self.line.holds_some() {
            self.lose(Unsure::NotFollowed);
        }
        self.line = Line::Unknown;
        self.surely_holds_some = false;
    }

    /// A character typed. **On a line that is not known it may be in the chat's prompt**, though the
    /// keys before it went to a prompt its harness showed.
    fn push(&mut self, byte: u8, at_a_question: bool) {
        let keeps_words = if let Some(proof) = &self.proof {
            self.not_whole |= at_a_question || self.asked || !proof.holds_words();
            !self.not_whole
        } else {
            !self.keeps_no_words
        };
        if let Line::Typed(typed) = &mut self.line
            && typed.push(byte, keeps_words)
        {
            return;
        }
        self.lose(Unsure::NotFollowed);
        self.line = Line::Unknown;
        self.surely_holds_some = true;
    }

    /// **Whether the prompt is empty for one who did not follow it**: every key since the chat's
    /// program started was followed here, and nothing is left ([`Self::left`]).
    pub fn is_empty_for_another(&self) -> bool {
        !self.missed_a_key && self.left() == InPrompt::Nothing
    }

    /// Whether the keys were followed from the chat's start, not from now only.
    pub fn followed_from_its_start(&self) -> bool {
        !self.from_now_only
    }

    /// What is left in the prompt, as far as it could be followed.
    pub fn left(&self) -> InPrompt {
        if self.pasting.is_some() {
            return InPrompt::Words;
        }
        let missed_a_key = |proof: &proof::Proof| !proof.saw_every_key();
        match &self.line {
            // A key that was not seen may have put words aside.
            Line::Typed(typed)
                if typed.is_empty()
                    && self.lost != Some(Unsure::NotFromItsStart)
                    && self.proof.as_ref().is_some_and(missed_a_key) =>
            {
                InPrompt::NotKnown
            }
            Line::Typed(_) if self.put_there => InPrompt::PutThere,
            Line::Typed(typed) if !typed.is_empty() => InPrompt::Words,
            Line::Typed(_) if self.lost.is_none() && self.sent == 0 && self.put_aside == 0 => {
                InPrompt::Nothing
            }
            _ if self.lost == Some(Unsure::NotFromItsStart) => InPrompt::NotSeen,
            Line::Typed(_) | Line::Unknown => InPrompt::NotKnown,
        }
    }
}

impl Line {
    /// How many bytes are typed, where this could follow them: how many characters, where their
    /// words are not kept.
    pub fn typed_len(&self) -> Option<usize> {
        match self {
            Self::Typed(typed) => Some(typed.words.len().max(typed.characters)),
            Self::Unknown => None,
        }
    }

    /// Whether something is known to be typed.
    fn holds_some(&self) -> bool {
        matches!(self, Self::Typed(typed) if !typed.is_empty())
    }

    fn backspace(&mut self) {
        if let Self::Typed(typed) = self {
            typed.backspace();
        }
    }

    /// Whether this is the person asking for purlis's smart-close skill as a slash command, by
    /// its name or one that reads as it ([`crate::state::smart_close_typed`]), alone or with
    /// words after it, or a prefix of one that a picker completes ([`picks_smart_close`]).
    pub fn is_smart_close(&self) -> bool {
        let Self::Typed(typed) = self else {
            return false;
        };
        let Ok(typed) = std::str::from_utf8(&typed.words) else {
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

/// Ctrl+S, which puts the words in Claude Code's prompt aside.
const PUTS_ASIDE: u8 = 0x13;

/// Whether an `ESC` with `sequence` behind it is Ctrl+S, as a terminal spells it by its number.
fn spells_ctrl_s(sequence: &[u8]) -> bool {
    matches!(sequence, b"[115;5u" | b"[27;5;115~")
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Whether an `ESC` with `sequence` behind it may be Escape or Ctrl+C: Escape alone or twice, or a
/// key a terminal spells by its number (`CSI … u`, `CSI 27 ; … ~`), whichever it is.
fn may_interrupt(sequence: &[u8]) -> bool {
    match sequence {
        [] | [0x1b] => true,
        [b'[', key @ ..] => key.ends_with(b"u") || key.starts_with(b"27;"),
        _ => false,
    }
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
    fn a_paste_that_has_begun_counts_as_words_until_it_has_ended() {
        let rows: [(&[&[u8]], InPrompt); 7] = [
            // Its start marker in a write of its own, with nothing pasted yet.
            (&[b"\x1b[200~"], InPrompt::Words),
            (&[b"\x1b[200~", b"pasted"], InPrompt::Words),
            // A newline or a Ctrl+C that is pasted sends nothing and clears nothing.
            (&[b"\x1b[200~", b"one\r", b"\x03"], InPrompt::Words),
            (&[b"\x1b[200~pasted\x1b[20"], InPrompt::Words),
            // Once it has ended it is followed as one that came in one write.
            (&[b"\x1b[200~", b"pasted", b"\x1b[201~"], InPrompt::Words),
            (&[b"\x1b[200~", b"\x1b[201~"], InPrompt::Nothing),
            (
                &[b"\x1b[200~", b"one\r", b"two\x1b[201~"],
                InPrompt::NotKnown,
            ),
        ];
        for (keys, left) in rows {
            let mut line = Followed::default();
            for key in keys {
                assert_eq!(line.follow(key), None, "{keys:?}: nothing was sent");
            }
            assert_eq!(line.left(), left, "{keys:?}");
        }
    }

    #[test]
    fn a_ctrl_s_inside_a_paste_counts_as_words_put_aside_too() {
        let key = crate::skillspan::PromptSalt::of_key(&"5f".repeat(32)).expect("a key");
        for pasted in [
            &b"one\x13two"[..],
            b"\x13",
            b"one\x1b[115;5u",
            b"\x1b[27;5;115~two",
        ] {
            for start in [
                Followed::default(),
                Followed::default().proving(key.clone()),
            ] {
                let mut line = start;
                line.session_started();
                line.follow(PASTE_STARTS);
                line.follow(pasted);
                assert_eq!(line.left(), InPrompt::Words, "{pasted:?}: it has not ended");
                line.follow(PASTE_ENDS);
                line.follow(b"\r");
                line.own_turn_began();
                line.own_turn_ended();
                assert_eq!(line.left(), InPrompt::NotKnown, "{pasted:?}");
            }
        }
    }

    #[test]
    fn a_paste_is_followed_the_same_wherever_its_bytes_are_cut() {
        for pasted in [
            &b"\x1b[200~/purlis-smart-close\x1b[201~\r"[..],
            b"\x1b[200~\x1b[20x\x1b[201~\r",
            b"\x1b[200~one\rtwo\x1b[201~\r",
        ] {
            let mut whole = Followed::default();
            let sent = whole.follow(pasted);
            assert!(sent.is_some(), "{pasted:?}");
            for cut in PASTE_STARTS.len()..pasted.len() {
                let mut line = Followed::default();
                assert_eq!(line.follow(&pasted[..cut]), None, "{pasted:?} at {cut}");
                assert_eq!(line.follow(&pasted[cut..]), sent, "{pasted:?} at {cut}");
                assert_eq!(line, whole, "{pasted:?} at {cut}");
            }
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
        assert_eq!(line.turns.not_begun, 0, "both turns had a beginning");
        assert!(!line.turns.running);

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
    fn a_line_sent_in_the_turn_of_a_line_queued_before_it_is_one_sent_in_a_turn() {
        let mut line = in_the_turn_of_a_line_sent_in_the_one_before();
        line.follow(b"two\r");
        line.own_tool_began();
        assert_eq!(line.left(), InPrompt::NotKnown, "its own prompt is due");
        // The prompt heard next may be one of the chat's own work.
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::NotKnown);
        assert_eq!(line.unsure(), Unsure::SentInATurn);
    }

    #[test]
    fn ctrl_c_in_the_turn_of_a_queued_line_leaves_the_prompt_not_known() {
        let start = Instant::now();
        let within = Duration::from_secs(1);
        // However long that turn has run.
        for at in [start, start + within] {
            let mut line = in_the_turn_of_a_line_sent_in_the_one_before();
            line.moved(start);
            line.person_typed(ChatIs::AtRest, b"two\r", at, within);
            line.person_typed(ChatIs::AtRest, b"half a thought\x03", at, within);
            line.own_turn_began();
            assert_eq!(line.left(), InPrompt::NotKnown);
        }

        let line = after(&[Prompt, End, Quiet, Keys(b"half a thought\x03")]);
        assert_eq!(line.left(), InPrompt::Nothing, "at rest");
    }

    /// What a chat hears, for [`after`].
    #[derive(Debug, Clone, Copy)]
    enum Hears {
        /// The person's keys, typed where it reads as at rest.
        Keys(&'static [u8]),
        /// The same, in a turn.
        InATurn(&'static [u8]),
        PurlisSends,
        Prompt,
        Tool,
        LatePrompt,
        End,
        /// Another end of the turn that ended last.
        AnotherEnd,
        Idle,
        /// The time a line is taken within passes.
        Quiet,
        /// The window makes up the prompt of a turn that a tool began, just before it hears the tool.
        MadeUp,
    }
    use Hears::{AnotherEnd, End, Idle, Keys, LatePrompt, Prompt, PurlisSends, Quiet, Tool};

    /// A chat that heard all of `heard`, in that order.
    fn after(heard: &[Hears]) -> Followed {
        let within = Duration::from_secs(60);
        let mut at = Instant::now();
        let mut line = Followed::default();
        for one in heard {
            at += Duration::from_secs(1);
            match *one {
                Keys(keys) => {
                    line.person_typed(ChatIs::AtRest, keys, at, within);
                    continue;
                }
                Hears::InATurn(keys) => {
                    line.person_typed(ChatIs::InATurn, keys, at, within);
                    continue;
                }
                Quiet => {
                    at += within;
                    continue;
                }
                Idle => {
                    line.sits_idle(at, within);
                    continue;
                }
                PurlisSends => line.purlis_sent(),
                Prompt => line.own_turn_began(),
                Tool => line.own_tool_began(),
                Hears::MadeUp => {
                    line.next_prompt_is_made_up();
                    line.own_turn_began();
                }
                LatePrompt => line.prompt_heard_late(),
                AnotherEnd => {
                    line.next_end_is_another();
                    line.own_turn_ended();
                }
                End => {
                    line.own_turn_ended();
                }
            }
            line.moved(at);
        }
        line
    }

    const HALF: Hears = Keys(b"half a thought\x03");
    const GO: Hears = Keys(b"go on\r");

    /// #11120: the window makes up the prompt of a turn that a tool began, and the session host does
    /// not. Whatever came before that turn and comes after its tool, they say the same of the prompt.
    #[test]
    fn a_turn_a_tool_began_reads_the_same_with_its_prompt_made_up_and_without() {
        let all = [GO, HALF, Prompt, Tool, End, LatePrompt, Quiet];
        let says = |heard: &[Hears]| {
            let line = after(heard);
            (line.left(), line.is_empty_for_another())
        };
        let mut known = 0;
        for before in all.iter().flat_map(|a| all.iter().map(move |b| [*a, *b])) {
            for then in all.iter().flat_map(|a| all.iter().map(move |b| [*a, *b])) {
                let host = [&before[..], &[Tool], &then[..]].concat();
                let window = [&before[..], &[Hears::MadeUp, Tool], &then[..]].concat();
                assert_eq!(says(&host), says(&window), "{before:?}, {then:?}");
                known += usize::from(says(&host).1);
            }
        }
        assert!(known > 0, "some of them are known to be empty");
    }

    #[test]
    fn ctrl_c_empties_the_prompt_only_once_the_last_turn_can_no_longer_go_on() {
        let left = |heard: &[Hears]| after(heard).left();
        assert_eq!(left(&[Prompt, End, HALF]), InPrompt::NotKnown);
        assert_eq!(left(&[Prompt, End, Keys(b"\x03")]), InPrompt::NotKnown);
        assert_eq!(left(&[Prompt, End, Quiet, HALF]), InPrompt::Nothing);
        let short = Duration::from_secs(20);
        let mut line = after(&[Prompt, End]);
        assert!(line.sits_idle(Instant::now() + short, Duration::from_secs(60)));
        line.follow(b"half a thought\x03");
        assert_eq!(line.left(), InPrompt::Nothing, "it sits idle");
        // Once a turn went on, the next may too.
        let went_on = [Prompt, End, AnotherEnd, Quiet, HALF];
        assert_eq!(left(&went_on), InPrompt::NotKnown);
        let by_a_tool = [Prompt, End, Tool, End, Quiet, HALF];
        assert_eq!(left(&by_a_tool), InPrompt::NotKnown);
    }

    #[test]
    fn a_turn_that_went_on_past_its_end_takes_no_line_sent_since() {
        let tool = [Prompt, End, GO, Tool];
        assert_eq!(after(&tool).left(), InPrompt::NotKnown);
        // Its prompt was heard and kept as well.
        let late = [Prompt, End, GO, AnotherEnd, LatePrompt];
        assert_eq!(after(&late).left(), InPrompt::NotKnown);
        // A prompt heard as it went on may begin the turn after it.
        let next = [
            Prompt,
            End,
            PurlisSends,
            Prompt,
            AnotherEnd,
            Quiet,
            GO,
            Tool,
        ];
        assert_eq!(after(&next).left(), InPrompt::NotKnown);

        let at_rest = [Prompt, End, Quiet, GO, Tool];
        assert_eq!(after(&at_rest).left(), InPrompt::Nothing);
        let its_own_prompt = [Prompt, End, GO, Prompt];
        assert_eq!(after(&its_own_prompt).left(), InPrompt::Nothing);
    }

    #[test]
    fn an_end_said_twice_ends_no_second_turn() {
        // purlis's second line runs, and its prompt was kept.
        let kept = [
            PurlisSends,
            PurlisSends,
            Prompt,
            End,
            End,
            LatePrompt,
            Quiet,
            GO,
            Tool,
        ];
        assert_eq!(after(&kept).left(), InPrompt::NotKnown);
        let queued = [Prompt, PurlisSends, Prompt, End, End, Quiet, HALF];
        assert_eq!(after(&queued).left(), InPrompt::NotKnown);
        // Two ends with a line sent between them are two.
        let two = [Prompt, End, GO, End, LatePrompt];
        assert_eq!(after(&two).left(), InPrompt::Nothing);
    }

    #[test]
    fn a_turn_that_may_be_a_let_go_line_s_leaves_ctrl_c_not_trusted_after_the_next_prompt() {
        let heard = [GO, Quiet, Keys(b"and on\r"), Prompt, End, Quiet, HALF];
        assert_eq!(after(&heard).left(), InPrompt::NotKnown);
    }

    #[test]
    fn ctrl_c_is_not_trusted_while_a_line_let_go_of_may_still_run() {
        let heard = [PurlisSends, Quiet, Keys(b"\r"), HALF];
        assert_eq!(after(&heard).left(), InPrompt::NotKnown);
        // Nor while a turn thought to run may.
        let runs = [Prompt, PurlisSends, Prompt, End, Quiet];
        assert_eq!(
            after(&[&runs[..], &[HALF]].concat()).left(),
            InPrompt::NotKnown
        );
        let let_go = [&runs[..], &[Keys(b"\r"), HALF]].concat();
        assert_eq!(after(&let_go).left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_prompt_made_up_before_the_lines_were_let_go_of_is_paid_for_no_more() {
        let heard = [
            GO,
            Tool,
            End,
            Quiet,
            Keys(b"\r"),
            Keys(b"and on\r"),
            End,
            LatePrompt,
        ];
        assert_eq!(after(&heard).left(), InPrompt::Nothing);
    }

    #[test]
    fn a_chat_interrupted_is_known_again_after_a_minute_at_rest_and_a_line() {
        let stopped = Hears::InATurn(b"\x1b");
        let and_on = Hears::InATurn(b"and on\r");
        for heard in [
            &[Prompt, stopped, Quiet, Idle, GO, Prompt][..],
            &[Prompt, stopped, Quiet, GO, Prompt],
            // A line sent at once, and turns with no tool.
            &[Prompt, stopped, and_on, Prompt, End, Quiet, GO, Prompt],
        ] {
            assert_eq!(after(heard).left(), InPrompt::Nothing);
        }
        let at_once = [Prompt, stopped, and_on, Prompt, End, GO, Prompt];
        assert_eq!(after(&at_once).left(), InPrompt::NotKnown);
        // It sits idle, so nothing is left to run.
        let idle = [Prompt, stopped, Quiet, Idle, GO, Prompt, End, Quiet, HALF];
        assert_eq!(after(&idle).left(), InPrompt::Nothing);
    }

    #[test]
    fn a_nudge_heard_after_the_line_sent_since_ends_no_turn() {
        let heard = [Prompt, End, Quiet, GO, Prompt, Idle, Quiet, HALF];
        assert_eq!(after(&heard).left(), InPrompt::NotKnown);
    }

    #[test]
    fn words_put_aside_leave_the_prompt_not_known_until_two_later_lines_are_taken() {
        for key in [&b"\x13"[..], b"\x1b[115;5u", b"\x1b[27;5;115~"] {
            let mut line = Followed::default();
            line.follow(b"a draft");
            line.follow(key);
            assert_eq!(line.unsure(), Unsure::PutAside, "{key:?}");
            line.follow(b"one\r");
            line.own_turn_began();
            line.own_tool_began();
            line.own_turn_ended();
            assert_eq!(line.left(), InPrompt::NotKnown, "{key:?}: it is back");
            assert_eq!(line.unsure(), Unsure::PutAside);
            once_idle(&mut line, b"two\r");
            line.own_turn_began();
            assert_eq!(line.left(), InPrompt::Nothing, "{key:?}");
        }
    }

    /// The person types `keys` in a chat at rest, once it said that it sits idle.
    fn once_idle(line: &mut Followed, keys: &[u8]) {
        let ended = Instant::now();
        line.moved(ended);
        let within = Duration::from_secs(60);
        assert!(line.sits_idle(ended + within, within), "it counts");
        line.person_typed(ChatIs::AtRest, keys, ended + within, within);
    }

    #[test]
    fn the_second_line_since_ctrl_s_counts_only_where_all_of_it_was_typed_after_the_first() {
        // Typed as the first's turn runs, and sent once the chat sits idle.
        for typed_too_soon in [&b"two"[..], b"tw\x03", b"\x1b[200~two\x1b[201~"] {
            let mut line = Followed::default();
            line.follow(b"a draft\x13");
            line.follow(b"one\r");
            line.own_turn_began();
            line.own_tool_began();
            line.follow_while(ChatIs::InATurn, typed_too_soon);
            line.own_turn_ended();
            once_idle(&mut line, b"o\r");
            line.own_turn_began();
            line.own_turn_ended();
            assert_eq!(line.left(), InPrompt::NotKnown, "{typed_too_soon:?}");
            once_idle(&mut line, b"three\r");
            line.own_turn_began();
            assert_eq!(line.left(), InPrompt::Nothing, "{typed_too_soon:?}");
        }
        // purlis stopped the first's turn, which may have left words there.
        let mut line = Followed::default();
        line.follow(b"a draft\x13");
        line.follow(b"one\r");
        line.own_turn_began();
        line.interrupted();
        line.own_turn_ended();
        once_idle(&mut line, b"two\r");
        line.own_turn_began();
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::NotKnown, "stopped");
        once_idle(&mut line, b"three\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing, "stopped");

        // An option picked where the first's turn asks is no part of the second.
        let mut line = Followed::default();
        line.follow(b"a draft\x13");
        line.follow(b"one\r");
        line.own_turn_began();
        line.follow_while(ChatIs::ShowingAPrompt, b"\x1b[B\r");
        line.own_turn_ended();
        once_idle(&mut line, b"two\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_quiet_minute_does_not_say_that_the_first_line_s_turn_since_ctrl_s_is_over() {
        let aside = [Keys(b"a draft\x13"), Keys(b"one\r"), Prompt, End, Quiet];
        let two = [Keys(b"two\r"), Prompt];
        let quiet = [&aside[..], &two].concat();
        assert_eq!(after(&quiet).left(), InPrompt::NotKnown);
        let idle = [&aside[..], &[Idle], &two].concat();
        assert_eq!(after(&idle).left(), InPrompt::Nothing);
    }

    #[test]
    fn a_quiet_minute_says_it_where_the_harness_never_says_that_it_sits_idle() {
        let within = Duration::from_secs(60);
        for (typed_in_its_turn, left) in
            [(&b""[..], InPrompt::Nothing), (b"tw", InPrompt::NotKnown)]
        {
            let mut line = Followed::default();
            line.never_says_idle();
            line.follow(b"a draft\x13");
            line.follow(b"one\r");
            line.own_turn_began();
            line.follow_while(ChatIs::InATurn, typed_in_its_turn);
            line.own_turn_ended();
            let ended = Instant::now();
            line.moved(ended);
            line.person_typed(ChatIs::AtRest, b"o\r", ended + within, within);
            line.own_turn_began();
            assert_eq!(line.left(), left, "{typed_in_its_turn:?}");
        }
        // Before the minute is over, its turn may go on.
        let mut line = Followed::default();
        line.never_says_idle();
        line.follow(b"a draft\x13");
        line.follow(b"one\r");
        line.own_turn_began();
        line.own_turn_ended();
        let ended = Instant::now();
        line.moved(ended);
        line.person_typed(ChatIs::AtRest, b"two\r", ended + within / 2, within);
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_letter_taken_back_after_an_escape_does_not_say_that_the_prompt_is_empty() {
        for escape in [&b"\x1b"[..], b"\x1b[27u", b"\x1bk"] {
            let mut line = Followed::default();
            line.follow(escape);
            line.follow(b"go on\r");
            line.own_turn_began();
            line.own_turn_ended();
            assert_eq!(
                line.left(),
                InPrompt::Nothing,
                "{escape:?}: a line was taken"
            );
            line.follow(b"\x7f");
            assert_eq!(
                line.left(),
                InPrompt::Nothing,
                "{escape:?}: none to take back"
            );
            line.follow(b"k\x7f");
            assert_eq!(line.left(), InPrompt::NotKnown, "{escape:?}");
        }
        // purlis's own interrupt is one.
        let mut line = Followed::default();
        line.interrupted();
        line.follow(b"go on\r");
        line.own_turn_began();
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::Nothing, "a line was taken");
        line.follow(b"k\x7f");
        assert_eq!(line.left(), InPrompt::NotKnown, "purlis's own");
        // An arrow is none.
        let mut line = Followed::default();
        line.follow(b"\x1b[Ago on\r");
        line.own_turn_began();
        line.follow(b"k\x7f");
        assert_eq!(line.left(), InPrompt::Nothing);
        // Keys from before it was followed may have held one.
        let mut line = Followed::from_now();
        line.follow(b"go on\r");
        line.own_turn_began();
        line.follow(b"k\x7f");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_sent_before_the_turn_of_the_first_since_ctrl_s_is_over_is_not_the_second() {
        // Where its end was heard, a hook may have stopped it from ending.
        for its_end_is_heard in [true, false] {
            let mut line = Followed::default();
            line.follow(b"a draft\x13");
            line.follow(b"one\r");
            line.own_turn_began();
            if its_end_is_heard {
                line.own_turn_ended();
            }
            line.follow(b"two\r");
            line.own_turn_began();
            line.own_turn_ended();
            assert_eq!(line.left(), InPrompt::NotKnown, "{its_end_is_heard}");
            once_idle(&mut line, b"three\r");
            line.own_turn_began();
            assert_eq!(line.left(), InPrompt::Nothing, "{its_end_is_heard}");
        }
    }

    #[test]
    fn a_line_of_purlis_s_that_was_not_typed_after_all_leaves_the_prompt_as_it_was_known() {
        let mut empty = Followed::default();
        let made_it_unknown = empty.purlis_sends();
        empty.purlis_did_not_send(made_it_unknown);
        assert_eq!(empty.purlis_sent, 0);
        assert_eq!(empty.left(), InPrompt::Nothing);

        // With one of the person's still to be taken.
        let mut waits = Followed::default();
        waits.follow(b"go on\r");
        let made_it_unknown = waits.purlis_sends();
        assert!(made_it_unknown);
        waits.purlis_did_not_send(made_it_unknown);
        waits.own_turn_began();
        assert_eq!(waits.left(), InPrompt::Nothing);
    }

    #[test]
    fn one_who_missed_a_key_never_tells_another_that_the_prompt_is_empty() {
        let mut saw_all = Followed::default();
        saw_all.follow(b"go on\r");
        assert!(!saw_all.is_empty_for_another(), "it is not taken yet");
        saw_all.own_turn_began();
        assert!(saw_all.is_empty_for_another());
        let missed: [fn() -> Followed; 3] = [
            Followed::from_now,
            || {
                let mut line = Followed::default();
                line.no_longer_known();
                line
            },
            || {
                let mut line = Followed::default();
                line.typed_by_no_one_said(b"x");
                line
            },
        ];
        for (at, line) in missed.into_iter().enumerate() {
            let mut line = line();
            line.follow(b"go on\r");
            line.own_turn_began();
            assert_eq!(line.left(), InPrompt::Nothing, "{at}: known here again");
            assert!(!line.is_empty_for_another(), "{at}");
        }
    }

    #[test]
    fn an_enter_that_may_have_sent_nothing_is_no_line_words_put_aside_wait_for() {
        let mut line = Followed::default();
        // One still to be taken from before counts for none either.
        line.follow(b"go on\r");
        line.follow(b"\x13\r");
        for _ in 0..2 {
            line.own_turn_began();
            line.own_turn_ended();
        }
        line.follow(b"one\r");
        line.own_turn_began();
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::NotKnown);
        once_idle(&mut line, b"two\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn words_typed_after_an_arrow_where_a_question_is_shown_leave_the_prompt_not_known() {
        // The board may still show one that is gone: the backslash makes Enter a new line.
        let mut line = Followed::default();
        line.own_turn_began();
        for keys in [&b"\x1b[B"[..], b"words\\", b"\r"] {
            line.follow_while(ChatIs::ShowingAPrompt, keys);
        }
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_turn_interrupted_leaves_an_empty_prompt_not_known_until_the_next_line_is_taken() {
        let keys = [
            &b"\x03"[..],
            b"\x1b",
            b"\x1b\x1b",
            b"\x1b[27u",
            b"\x1b[99;5u",
        ];
        for chat_is in [ChatIs::InATurn, ChatIs::ShowingAPrompt] {
            for key in keys {
                let mut line = Followed::default();
                line.own_turn_began();
                line.moved(Instant::now());
                line.follow_while(chat_is, key);
                assert_eq!(line.left(), InPrompt::NotKnown, "{chat_is:?}, {key:?}");
                assert_eq!(line.unsure(), Unsure::StoppedWithWords, "{key:?}");
                // No end is said of a turn that was stopped. The nudge of an idle chat comes.
                let within = Duration::from_secs(60);
                assert!(line.sits_idle(Instant::now() + within, within));
                assert_eq!(line.left(), InPrompt::NotKnown, "{chat_is:?}, {key:?}");
                line.follow(b"go on\r");
                line.own_turn_began();
                assert_eq!(line.left(), InPrompt::Nothing, "{chat_is:?}, {key:?}");
            }
        }
        // An arrow and Enter pick an option there, and stop nothing.
        let mut line = Followed::default();
        line.own_turn_began();
        line.follow_while(ChatIs::ShowingAPrompt, b"\x1b[B\r");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn ctrl_c_with_a_line_still_to_be_taken_leaves_the_prompt_not_known() {
        for keys in [&b"half a thought\x03"[..], b"\x03"] {
            for heard_late in [false, true] {
                let mut line = Followed::default();
                line.follow(b"go on\r");
                line.follow(keys);
                if heard_late {
                    line.own_turn_ended();
                    line.prompt_heard_late();
                } else {
                    line.own_turn_began();
                    line.own_turn_ended();
                }
                assert_eq!(line.left(), InPrompt::NotKnown, "{keys:?}, {heard_late}");

                // Until another line is sent at rest, and taken.
                line.follow(b"and on\r");
                line.own_turn_began();
                assert_eq!(line.left(), InPrompt::Nothing, "{keys:?}, {heard_late}");
            }
        }
    }

    #[test]
    fn a_line_taken_into_the_turn_it_was_sent_in_begins_no_turn_of_its_own() {
        let mut line = Followed::default();
        line.own_turn_began();
        line.follow_while(ChatIs::InATurn, b"one\r");
        line.own_turn_began();
        line.own_tool_began();
        line.own_turn_ended();
        line.follow(b"two\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing, "it was sent at rest");
    }

    #[test]
    fn a_turn_thought_to_run_after_the_last_one_ended_is_put_right_by_the_next_with_a_tool() {
        // Its line went into the last answer of the turn before, so it runs no turn.
        let mut line = in_the_turn_of_a_line_sent_in_the_one_before();
        line.follow(b"two\r");
        line.own_turn_began();
        line.own_tool_began();
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::NotKnown);
        line.follow(b"three\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_prompt_heard_late_before_the_end_of_its_turn_takes_no_line() {
        let mut line = Followed::default();
        line.follow(b"go on\r");
        line.prompt_heard_late();
        line.own_turn_ended();
        assert_eq!(line.left(), InPrompt::NotKnown);
        line.follow(b"and on\r");
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::NotKnown, "two lines, one prompt");
    }

    #[test]
    fn once_work_of_its_own_was_out_only_a_prompt_heard_in_time_takes_a_line() {
        let sent = || {
            let mut line = Followed::default();
            line.work_is_out();
            line.follow(b"go on\r");
            line
        };
        let mut line = sent();
        line.own_tool_began();
        assert_eq!(line.left(), InPrompt::NotKnown, "a tool");

        let mut line = sent();
        line.own_turn_ended();
        line.prompt_heard_late();
        assert_eq!(line.left(), InPrompt::NotKnown, "a prompt heard late");

        let mut line = sent();
        line.own_turn_began();
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_prompt_made_up_takes_the_line_and_the_prompt_itself_takes_no_second_one() {
        for heard_in_the_turn in [true, false] {
            let mut line = Followed::default();
            line.follow(b"go on\r");
            line.own_tool_began();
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
        let line = submitted(&[b"go on\r/purlis-smart-close\r"]).expect("a line");
        assert_eq!(line.typed_len(), Some("go on".len()));
        assert!(!line.is_smart_close());
    }

    #[test]
    fn a_line_followed_without_its_words_is_followed_the_same_and_holds_none() {
        for keys in [
            &b"go on"[..],
            "é\x7f".as_bytes(),
            "aé\x7f".as_bytes(),
            b"go on\\\r",
            b"go on\\\x7f\r",
            b"\\a\r",
            b"\x1b[200~pasted\x1b[201~",
        ] {
            let (mut whole, mut without) =
                (Followed::default(), Followed::default().without_words());
            whole.follow(keys);
            without.follow(keys);
            assert_eq!(without.left(), whole.left(), "{keys:?}");
            assert_eq!(without.sent, whole.sent, "{keys:?}");
            assert!(!without.holds_words(), "{keys:?}");
        }
    }

    #[test]
    fn what_is_typed_is_never_printed() {
        let mut line = Followed::default();
        line.follow(b"made-up words");
        let printed = format!("{line:?}");
        assert!(
            line.holds_words() && !printed.contains("made-up"),
            "{printed}"
        );
        let bytes = format!("{:?}", b"made-up words");
        assert!(!printed.contains(&bytes[1..bytes.len() - 1]), "{printed}");
    }
}
