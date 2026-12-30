// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A prompt known to be empty by proof** (#10601): the harness reported the whole prompt it took,
//! and it is the whole line the person's keys made, so nothing else was in it.
//!
//! The two are compared by digest ([`WholePrompt`]), under the chat's prompt key: the hook sends no
//! words, and who follows the keys keeps none past Enter.
//!
//! **What proves it**, and only for a harness measured
//! (`docs/adr/0139/2026-12-29-what-the-harnesses-leave-in-their-prompts.md`):
//!
//! - The report is the last line sent, and no key was written since its Enter. A key may put the
//!   line back, or stop the turn that was to take it.
//! - No line before it is the same, or was one that could not be followed whole. Its report may be
//!   the one heard. Once the harness says it sits idle, none of theirs is still to come. Where it
//!   never says so, a quiet minute at rest is taken for it ([`super::Followed::never_says_idle`]).
//! - Every key of the chat's run was seen.
//!
//! An interrupt, an idle notice and a turn's end prove nothing.
//!
//! **The words being typed are held only where they may prove something, and only at the harness's
//! own prompt, as far as the hooks tell** ([`Proof::holds_words`]): not before the run said that its
//! session started, not while a question may be open, and not after a command, or a line that may be
//! one, which may open a dialog no hook tells of. That is over with the report of that very line, or
//! of a later one ([`Proof::reported`]), and never with another's. A dialog the harness opens with no
//! line sent and no hook run is not known of here.

use crate::harness::Harness;
use crate::skillspan::PromptSalt;

/// The most lines kept while no report proves one. Past it, nothing is proven until the harness says
/// that it sits idle.
const MOST_LINES: usize = 32;

/// What the digest is made of besides the prompt, so it is never one of
/// [`crate::skillspan::PromptMarks`]', which are made under the same key.
const LABEL: &[u8] = b"purlis whole prompt 1\0";

/// **The digest of a whole prompt**, white space cut at both ends as the harnesses cut it:
/// HMAC-SHA256 under the chat's prompt key ([`PromptSalt`]). Compared in constant time, and its
/// `Debug` shows nothing. It is heard live alone and never kept ([`crate::hookwire::Report`]).
#[derive(Clone, Copy)]
pub struct WholePrompt([u8; 32]);

impl WholePrompt {
    /// The digest of `prompt` under `key`; none for one that holds nothing.
    pub fn of(prompt: &str, key: &PromptSalt) -> Option<Self> {
        use hmac::{KeyInit, Mac};
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return None;
        }
        let mut keyed = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.expose().as_bytes())
            .expect("HMAC takes a key of any length");
        keyed.update(LABEL);
        keyed.update(prompt.as_bytes());
        Some(Self(keyed.finalize().into_bytes().into()))
    }

    /// What a hook in a chat with `env` sends of `prompt`: none outside a chat with a prompt key,
    /// or on a harness that was not measured.
    pub(crate) fn reported(prompt: &str, env: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        Self::of(prompt, &key_of(env)?)
    }

    fn of_hex(text: &str) -> Option<Self> {
        if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let mut digest = [0; 32];
        for (at, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
        }
        Some(Self(digest))
    }

    /// Reads one off a hook's line. One that cannot be read is none, and proves nothing: the rest
    /// of the report still counts.
    pub(crate) fn lenient<'de, D: serde::Deserializer<'de>>(
        from: D,
    ) -> Result<Option<Box<Self>>, D::Error> {
        let said = <Option<serde_json::Value> as serde::Deserialize>::deserialize(from)?;
        let said = said.as_ref().and_then(serde_json::Value::as_str);
        Ok(said.and_then(Self::of_hex).map(Box::new))
    }
}

impl PartialEq for WholePrompt {
    fn eq(&self, other: &Self) -> bool {
        use subtle::ConstantTimeEq;
        self.0.ct_eq(&other.0).into()
    }
}

impl Eq for WholePrompt {}

impl std::fmt::Debug for WholePrompt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WholePrompt(..)")
    }
}

impl serde::Serialize for WholePrompt {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&crate::extension::hex(&self.0))
    }
}

/// **The key a chat with `env` is proven under**: its prompt key, where its harness is one whose
/// prompt was measured, Claude Code or Codex. None for a shell, which has neither.
pub fn key_of(env: &dyn Fn(&str) -> Option<String>) -> Option<PromptSalt> {
    let harness = crate::hookwire::chat_harness(env)?;
    is_measured(Harness::of_registry_or_kind(&harness)?)
        .then(|| PromptSalt::read(env))
        .flatten()
}

/// Whether `harness` is one whose prompt was measured.
pub fn is_measured(harness: Harness) -> bool {
    matches!(harness, Harness::ClaudeCode | Harness::Codex)
}

/// The line sent that a report of the harness is of, whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Taken {
    /// It was sent after the last Ctrl+S.
    pub(super) since_put_aside: bool,
    /// It was sent once the turn of the first line after that Ctrl+S was over.
    pub(super) after_the_first: bool,
    /// It is the last, and nothing was typed since: the prompt is empty.
    pub(super) empties: bool,
}

/// A line sent.
#[derive(Clone, PartialEq, Eq)]
struct Sent {
    /// None for a line that could not be followed whole.
    digest: Option<WholePrompt>,
    /// As [`Taken::after_the_first`] says.
    after_the_first: bool,
    /// Whether it is a command, or may be one: it may open a dialog.
    may_open_a_dialog: bool,
}

/// **The lines sent that no report was matched with**, in order, as digests alone.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Proof {
    /// None once nothing can be proven any more: a key was missed.
    key: Option<PromptSalt>,
    sent: Vec<Sent>,
    /// Whether more lines went unmatched than are kept: any of them may be the one reported.
    too_many: bool,
    /// How many of them were sent before the last Ctrl+S.
    before_put_aside: usize,
    /// Whether no key was written since the last line's Enter.
    untouched: bool,
    /// Whether every key of the chat's run was seen.
    saw_every_key: bool,
    /// Whether the harness may show a dialog no hook tells of: a line that may be a command was sent,
    /// and neither it nor a later one was reported.
    may_show_a_dialog: bool,
}

/// Neither the digests nor how many lines there are.
impl std::fmt::Debug for Proof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Proof(..)")
    }
}

impl Proof {
    /// For a chat whose keys are followed from its start.
    pub(super) fn under(key: PromptSalt) -> Self {
        Self {
            key: Some(key),
            sent: Vec::new(),
            before_put_aside: 0,
            too_many: false,
            untouched: false,
            saw_every_key: true,
            may_show_a_dialog: true,
        }
    }

    /// For a chat whose keys were not followed from its start: nothing is ever proven.
    pub(super) fn of_keys_missed() -> Self {
        Self {
            key: None,
            sent: Vec::new(),
            before_put_aside: 0,
            too_many: false,
            untouched: false,
            saw_every_key: false,
            may_show_a_dialog: true,
        }
    }

    /// Whether the words typed now are held: they may prove something, and go to the harness's own
    /// prompt.
    pub(super) fn holds_words(&self) -> bool {
        self.key.is_some() && !self.too_many && !self.may_show_a_dialog
    }

    /// Whether no line sent waits for its report, and the harness is at its own prompt.
    pub(super) fn is_settled(&self) -> bool {
        self.sent.is_empty() && self.holds_words()
    }

    /// The harness reported that a session started, so it is at its own prompt: not where two lines
    /// that may be commands were sent, as the later one may have opened a dialog since.
    pub(super) fn session_started(&mut self) {
        let commands = self.sent.iter().filter(|line| line.may_open_a_dialog);
        if !self.too_many && commands.count() < 2 {
            self.may_show_a_dialog = false;
        }
    }

    /// **The harness sits idle, so no report of a line sent before is still to come**: a line it
    /// took was reported, and a command of its own never is.
    pub(super) fn none_is_to_be_reported(&mut self) {
        self.sent.clear();
        self.before_put_aside = 0;
        self.too_many = false;
    }

    /// A key was written, or purlis wrote something.
    pub(super) fn touched(&mut self) {
        self.untouched = false;
    }

    /// Keys were written that nobody said whose they were, or that never arrived. Ctrl+S may have
    /// been one of them, so nothing is proven for the rest of the chat's run.
    pub(super) fn missed_a_key(&mut self) {
        self.saw_every_key = false;
        self.key = None;
        self.sent.clear();
    }

    pub(super) fn saw_every_key(&self) -> bool {
        self.saw_every_key
    }

    /// Words may be put aside: only lines sent from now on say that they are back and gone.
    pub(super) fn puts_aside(&mut self) {
        self.before_put_aside = self.sent.len();
    }

    /// `words` were sent, or a line that could not be followed whole, `after_the_first` as
    /// [`Taken::after_the_first`] says.
    pub(super) fn line_sent(&mut self, words: Option<&[u8]>, after_the_first: bool) {
        self.untouched = true;
        // A command may open a dialog that asks for anything, and no hook tells of it.
        let may_open_a_dialog =
            words.is_none_or(|words| words.trim_ascii_start().starts_with(b"/"));
        self.may_show_a_dialog |= may_open_a_dialog;
        let Some(key) = &self.key else {
            return;
        };
        if self.too_many || self.sent.len() >= MOST_LINES {
            self.none_is_to_be_reported();
            self.too_many = true;
            return;
        }
        let digest = words
            .and_then(|words| std::str::from_utf8(words).ok())
            .and_then(|words| WholePrompt::of(words, key));
        self.sent.push(Sent {
            digest,
            after_the_first,
            may_open_a_dialog,
        });
    }

    /// The harness reported it took the prompt `said`: the line that was, where that is known. **The
    /// lines before it stay** until it sits idle: a report of one may still come, and would be taken
    /// for a later line's of the same words.
    ///
    /// `only_line` says that the turn begun now can only be the last line's
    /// ([`super::Followed::took_the_only_line`]). So a last line that was not followed whole is
    /// known by it, and proves nothing.
    pub(super) fn reported(&mut self, said: &WholePrompt, only_line: bool) -> Option<Taken> {
        let is_it = |line: &Sent| line.digest.is_some_and(|line| line == *said);
        if !self.sent.iter().any(is_it) {
            if only_line && self.sent.last().is_some_and(|last| last.digest.is_none()) {
                self.sent.pop();
                self.before_put_aside = self.before_put_aside.min(self.sent.len());
                self.may_show_a_dialog = false;
            }
            return None;
        }
        // The oldest it may be: one not followed whole may be the same words.
        let at = self
            .sent
            .iter()
            .position(|line| line.digest.is_none() || is_it(line))?;
        let line = self.sent.remove(at);
        let since_put_aside = at >= self.before_put_aside;
        if !since_put_aside {
            self.before_put_aside -= 1;
        }
        // It went to the prompt, and so no dialog of a line before it is open.
        if line.digest.is_some() && !self.sent[at..].iter().any(|line| line.may_open_a_dialog) {
            self.may_show_a_dialog = false;
        }
        line.digest.map(|_| Taken {
            since_put_aside,
            after_the_first: line.after_the_first,
            empties: self.untouched && at == self.sent.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::dispatched::InPrompt;
    use crate::promptline::{ChatIs, Followed};

    fn key() -> PromptSalt {
        PromptSalt::of_key(&"5f".repeat(32)).expect("a key")
    }

    /// What happens to a chat's line in one row of a test.
    type Does = fn(&mut Followed);

    const WITHIN: Duration = Duration::from_secs(60);

    /// A chat's line, followed and proven from its start, once its session's start was heard.
    fn proving() -> Followed {
        let mut line = Followed::default().without_words().proving(key());
        line.session_started();
        line
    }

    /// Its turn ended, and its harness said a minute later that it sits idle.
    fn rests(line: &mut Followed) {
        let ended = Instant::now();
        line.own_turn_ended();
        line.moved(ended);
        assert!(line.sits_idle(ended + WITHIN, WITHIN), "it counts");
    }

    /// Its turn ended with nothing of its own out, as the host hears it.
    fn ends(line: &mut Followed) {
        line.own_turn_ended();
        line.asks_no_more();
    }

    /// The harness took `prompt`, as its hook reports it.
    fn took(line: &mut Followed, prompt: &str) {
        line.own_turn_began();
        line.reported(&WholePrompt::of(prompt, &key()).expect("a prompt"));
    }

    fn types(line: &mut Followed, chat_is: ChatIs, keys: &[u8]) {
        line.follow_while(chat_is, keys);
    }

    /// Lines after which main's own rule cannot say what the prompt holds.
    fn sent_in_a_turn(line: &mut Followed, words: &str) {
        types(line, ChatIs::InATurn, words.as_bytes());
        types(line, ChatIs::InATurn, b"\r");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_reported_whole_leaves_the_prompt_empty_though_it_was_sent_in_a_turn() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn without_a_key_the_same_report_says_nothing() {
        let mut line = Followed::default().without_words();
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn only_the_white_space_at_both_ends_may_differ() {
        for (reported, left) in [
            ("go on", InPrompt::Nothing),
            ("go  on", InPrompt::NotKnown),
            ("Go on", InPrompt::NotKnown),
            ("left there go on", InPrompt::NotKnown),
            ("go on\nand on", InPrompt::NotKnown),
        ] {
            let mut line = proving();
            sent_in_a_turn(&mut line, "  go on ");
            took(&mut line, reported);
            assert_eq!(line.left(), left, "{reported:?}");
        }
    }

    #[test]
    fn a_key_after_the_enter_and_before_the_report_proves_nothing() {
        for key in [b"\x1b".as_slice(), b"\x03", b"\x7f", b"\r", b"\x1b[A"] {
            let mut line = proving();
            sent_in_a_turn(&mut line, "go on");
            types(&mut line, ChatIs::InATurn, key);
            took(&mut line, "go on");
            assert_eq!(line.left(), InPrompt::NotKnown, "{key:?}");
        }
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"go on\rx\x7f");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown, "in the same bytes");
    }

    #[test]
    fn a_key_after_the_report_is_followed_as_ever() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        types(&mut line, ChatIs::InATurn, b"x");
        assert_eq!(line.left(), InPrompt::Words);
        types(&mut line, ChatIs::InATurn, b"\x7f");
        assert_eq!(line.left(), InPrompt::Nothing);
        types(&mut line, ChatIs::InATurn, b"\x1b");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn what_purlis_types_or_stops_after_the_enter_proves_nothing() {
        for does in [Followed::purlis_sent as Does, Followed::interrupted] {
            let mut line = proving();
            sent_in_a_turn(&mut line, "go on");
            does(&mut line);
            took(&mut line, "go on");
            assert_eq!(line.left(), InPrompt::NotKnown);
        }
    }

    #[test]
    fn a_line_handed_over_as_the_chat_wakes_proves_nothing() {
        let mut line = proving();
        line.handed(b"go on\r");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_after_a_paste_was_cleared_with_ctrl_c_is_whole_again() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"\x1b[200~pasted\x1b[201~\x03");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);

        // The paste was still there.
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"\x1b[200~pasted\x1b[201~\x03");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "pastedgo on");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn the_same_words_sent_twice_are_proven_by_the_second_report_alone() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "go on");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_line_not_followed_whole_is_known_only_by_a_turn_that_can_be_no_other_s() {
        // Sent alone, at rest.
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"go n\x1b[Do\r");
        took(&mut line, "go on");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(
            line.left(),
            InPrompt::Nothing,
            "it is in no later one's way"
        );

        // Sent in a turn, the report heard may be one of a prompt somebody else began.
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"go n\x1b[Do\r");
        took(&mut line, "another");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_before_it_with_other_words_is_no_matter() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "and on");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_late_report_of_a_line_before_is_not_taken_for_a_later_one_of_the_same_words() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "go on");
        sent_in_a_turn(&mut line, "and on");
        took(&mut line, "and on");
        assert_eq!(line.left(), InPrompt::Nothing);
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown, "the first one's");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_line_purlis_typed_is_known_by_its_report_and_proves_nothing_itself() {
        for typed in [b"go on\r".as_slice(), b"\x1b[200~go on\x1b[201~\r"] {
            let mut line = proving();
            line.purlis_typed(typed);
            sent_in_a_turn(&mut line, "go on");
            took(&mut line, "go on");
            assert_eq!(line.left(), InPrompt::NotKnown, "purlis's");
            took(&mut line, "go on");
            assert_eq!(line.left(), InPrompt::Nothing, "the person's");
        }
        // Once it is reported, it stands in no later line's way.
        let mut line = proving();
        line.purlis_typed(b"a task reported\r");
        took(&mut line, "a task reported");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_paste_or_words_typed_at_a_question_are_never_a_whole_line() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"\x1b[200~go on\x1b[201~\r");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown, "pasted");

        let mut line = proving();
        types(&mut line, ChatIs::ShowingAPrompt, b"go ");
        assert!(!line.holds_words(), "at a question");
        types(&mut line, ChatIs::InATurn, b"on\r");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown, "at a question");
    }

    #[test]
    fn a_key_nobody_said_is_theirs_or_that_never_arrived_ends_proof_for_the_run() {
        let missed: [Does; 2] = [
            |line| line.typed_by_no_one_said(b"x"),
            Followed::no_longer_known,
        ];
        for missed in missed {
            let mut line = proving();
            missed(&mut line);
            for words in ["go on", "and on", "and on again"] {
                types(&mut line, ChatIs::AtRest, words.as_bytes());
                types(&mut line, ChatIs::AtRest, b"\r");
                took(&mut line, words);
                line.own_turn_ended();
                assert_eq!(line.left(), InPrompt::NotKnown, "{words}");
                types(&mut line, ChatIs::AtRest, b"made-up");
                assert!(!line.holds_words(), "they can prove nothing");
                types(&mut line, ChatIs::AtRest, b"\x03");
            }
        }
    }

    #[test]
    fn keys_not_followed_from_the_chats_start_leave_it_not_known_for_the_run() {
        let mut line = Followed::from_now().without_words().never_proven();
        assert_eq!(line.left(), InPrompt::NotSeen);
        line.session_started();
        for words in ["go on", "and on", "and on again"] {
            types(&mut line, ChatIs::AtRest, words.as_bytes());
            assert!(!line.holds_words());
            types(&mut line, ChatIs::AtRest, b"\r");
            took(&mut line, words);
            rests(&mut line);
            assert_eq!(line.left(), InPrompt::NotKnown, "{words}");
        }
    }

    #[test]
    fn after_ctrl_s_only_two_lines_reported_whole_make_it_known() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"aside\x13");
        // The first is sent, and the words come back as its turn ends.
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        rests(&mut line);
        assert_eq!(line.left(), InPrompt::NotKnown, "the words are back");
        // They go with the second, so its report is not what was typed.
        types(&mut line, ChatIs::AtRest, b"two\r");
        took(&mut line, "asidetwo");
        rests(&mut line);
        assert_eq!(line.left(), InPrompt::NotKnown, "not reported whole");
        types(&mut line, ChatIs::AtRest, b"three\r");
        took(&mut line, "three");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn after_ctrl_s_a_line_sent_before_the_first_ones_turn_was_over_does_not_count() {
        let too_soon: [(&str, ChatIs, Does); 3] = [
            ("in its turn", ChatIs::InATurn, |_| {}),
            // A hook may have stopped it from ending, and nothing says so.
            ("as it may go on", ChatIs::AtRest, |line| {
                line.own_turn_ended();
            }),
            ("with its work out", ChatIs::AtRestWithWorkOut, rests),
        ];
        for (when, chat_is, comes) in too_soon {
            let mut line = proving();
            types(&mut line, ChatIs::AtRest, b"aside\x13");
            types(&mut line, ChatIs::AtRest, b"one\r");
            took(&mut line, "one");
            comes(&mut line);
            types(&mut line, chat_is, b"two\r");
            took(&mut line, "two");
            assert_eq!(line.left(), InPrompt::NotKnown, "{when}");
            rests(&mut line);
            assert_eq!(
                line.left(),
                InPrompt::NotKnown,
                "{when}: the words are back"
            );
            types(&mut line, ChatIs::AtRest, b"three\r");
            took(&mut line, "three");
            assert_eq!(line.left(), InPrompt::Nothing, "{when}: they went with it");
        }
    }

    #[test]
    fn a_line_sent_before_ctrl_s_is_not_one_of_the_two() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"before\r");
        types(&mut line, ChatIs::InATurn, b"\x13");
        took(&mut line, "before");
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        rests(&mut line);
        assert_eq!(line.left(), InPrompt::NotKnown);
        types(&mut line, ChatIs::AtRest, b"two\r");
        took(&mut line, "two");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn after_ctrl_s_a_line_begun_in_the_first_one_s_turn_does_not_count() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"aside\x13");
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        types(&mut line, ChatIs::InATurn, b"two");
        rests(&mut line);
        types(&mut line, ChatIs::AtRest, b"\r");
        took(&mut line, "two");
        assert_eq!(
            line.left(),
            InPrompt::NotKnown,
            "the words come back after it"
        );
        rests(&mut line);
        types(&mut line, ChatIs::AtRest, b"three\r");
        took(&mut line, "three");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn commands_never_reported_and_lines_edited_take_no_room_for_good() {
        let mut line = proving();
        let mut at = Instant::now();
        for _ in 0..=MOST_LINES {
            for keys in [&b"/a-command\r"[..], b"go n\x1b[Do\r"] {
                line.person_typed(ChatIs::AtRest, keys, at, WITHIN);
                at += WITHIN;
            }
            took(&mut line, "go on");
            ends(&mut line);
            line.moved(at);
            at += WITHIN;
            assert!(line.sits_idle(at, WITHIN), "it counts");
        }
        types(&mut line, ChatIs::AtRest, b"aside\x13");
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        rests(&mut line);
        types(&mut line, ChatIs::AtRest, b"two\r");
        took(&mut line, "two");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn past_the_most_lines_kept_nothing_is_proven_until_it_sits_idle() {
        let mut line = proving();
        for number in 0..=MOST_LINES {
            types(
                &mut line,
                ChatIs::InATurn,
                format!("line {number}\r").as_bytes(),
            );
        }
        types(&mut line, ChatIs::InATurn, b"go on");
        assert!(!line.holds_words(), "they can prove nothing");
        types(&mut line, ChatIs::InATurn, b"\r");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);

        rests(&mut line);
        // The last of them was not followed whole, so it may be a command: this one says it is not.
        line.lapse(Instant::now() + 2 * WITHIN, WITHIN);
        types(&mut line, ChatIs::AtRest, b"and on\r");
        took(&mut line, "and on");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn the_words_are_held_until_enter_and_no_longer() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"made-up");
        assert!(line.holds_words());
        let gone: [(&str, Does); 5] = [
            ("sent", |line| types(line, ChatIs::AtRest, b"\r")),
            ("cleared", |line| types(line, ChatIs::AtRest, b"\x03")),
            ("not followed", |line| {
                types(line, ChatIs::AtRest, b"\x1b[A")
            }),
            ("stopped", Followed::interrupted),
            ("a question", Followed::forgets_words),
        ];
        for (how, goes) in gone {
            let mut line = line.clone();
            goes(&mut line);
            assert!(!line.holds_words(), "{how}");
        }
        let mut long = proving();
        types(&mut long, ChatIs::AtRest, &[b'a'; 5000]);
        assert!(!long.holds_words(), "past the most kept");
        assert_eq!(long.left(), InPrompt::NotKnown);
    }

    #[test]
    fn words_are_held_only_once_the_run_said_it_is_at_its_prompt() {
        let mut line = Followed::default().without_words().proving(key());
        types(&mut line, ChatIs::AtRest, b"made-up");
        assert!(!line.holds_words(), "a dialog may be open as it starts");
        line.session_started();
        types(&mut line, ChatIs::AtRest, b" words");
        assert!(!line.holds_words(), "the line is not whole");
        types(&mut line, ChatIs::AtRest, b"\r");
        took(&mut line, "made-up words");
        types(&mut line, ChatIs::InATurn, b"made-up");
        assert!(line.holds_words());
    }

    #[test]
    fn a_command_may_open_a_dialog_so_no_words_are_held_until_a_later_line_is_reported() {
        for command in [
            b"/a-command\r".as_slice(),
            b" /a-command\r",
            b"/a-c\x1b[B\r",
        ] {
            let mut line = proving();
            let at = Instant::now();
            line.person_typed(ChatIs::AtRest, command, at, WITHIN);
            types(&mut line, ChatIs::AtRest, b"made-up");
            assert!(!line.holds_words(), "{command:?}");
            line.person_typed(ChatIs::AtRest, b"\r", at + WITHIN, WITHIN);
            took(&mut line, "made-up");
            types(&mut line, ChatIs::InATurn, b"made-up");
            assert!(line.holds_words(), "{command:?}: it is at its prompt");
        }
    }

    #[test]
    fn only_the_report_of_a_command_or_of_a_later_line_says_that_no_dialog_is_open() {
        // One sent before it, whose report is heard after it.
        let mut line = proving();
        sent_in_a_turn(&mut line, "go on");
        types(&mut line, ChatIs::InATurn, b"/a-command\r");
        took(&mut line, "go on");
        let mut its_own = line.clone();
        types(&mut line, ChatIs::InATurn, b"made-up");
        assert!(!line.holds_words(), "a line's before it");
        took(&mut its_own, "/a-command");
        types(&mut its_own, ChatIs::InATurn, b"made-up");
        assert!(its_own.holds_words(), "its own");

        // One no line of the person's began, where work of the chat's own was out.
        let mut line = proving();
        line.work_is_out();
        let at = Instant::now();
        line.person_typed(ChatIs::AtRest, b"/a-command\r", at, WITHIN);
        line.person_typed(ChatIs::AtRest, b"a-code\r", at + WITHIN, WITHIN);
        took(&mut line, "a task ended");
        types(&mut line, ChatIs::InATurn, b"made-up");
        assert!(!line.holds_words(), "a task's");
    }

    #[test]
    fn a_session_that_starts_says_that_no_dialog_is_open_unless_two_commands_were_sent() {
        let cases: [(&[&[u8]], bool); 2] = [
            (&[b"/clear\r"], true),
            (&[b"/clear\r", b"/a-command\r"], false),
        ];
        for (commands, held) in cases {
            let mut line = proving();
            for command in commands {
                types(&mut line, ChatIs::AtRest, command);
            }
            line.session_started();
            types(&mut line, ChatIs::AtRest, b"made-up");
            assert_eq!(line.holds_words(), held, "{commands:?}");
        }
    }

    #[test]
    fn a_question_wipes_the_words_and_none_are_held_until_a_turn_ends() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"made-up");
        line.asks();
        assert!(!line.holds_words());
        // The board does not show it yet.
        types(&mut line, ChatIs::InATurn, b"an-answer");
        assert!(!line.holds_words());
        types(&mut line, ChatIs::InATurn, b"\x03");
        // A line sent before it was asked is taken while it is open.
        took(&mut line, "go on");
        types(&mut line, ChatIs::InATurn, b"an-answer");
        assert!(!line.holds_words(), "a report says nothing of the question");
        types(&mut line, ChatIs::InATurn, b"\x03");
        ends(&mut line);
        types(&mut line, ChatIs::AtRest, b"made-up");
        assert!(line.holds_words());
        // And where only the board shows one, a digit picks an option of it.
        let at = Instant::now();
        line.person_typed(ChatIs::ShowingAPrompt, b"1", at, WITHIN);
        assert!(!line.holds_words());
    }

    #[test]
    fn no_dump_shows_the_words_the_key_or_a_digest() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"made-up\rand-more");
        let digest = WholePrompt::of("made-up", &key()).expect("a digest");
        let sent = serde_json::to_string(&digest).expect("it is sent");
        let dump = format!("{line:?} {digest:?}");
        for hidden in [
            "made-up",
            "and-more",
            &"5f".repeat(32),
            sent.trim_matches('"'),
        ] {
            assert!(!dump.contains(hidden), "{dump}");
        }
    }

    #[test]
    fn the_digest_is_of_its_key_and_its_label_and_reads_back_as_sent() {
        let digest = WholePrompt::of("go on", &key()).expect("a digest");
        let other = PromptSalt::of_key(&"9c".repeat(32)).expect("a key");
        assert_ne!(Some(digest), WholePrompt::of("go on", &other));
        let marks = crate::skillspan::PromptMarks::digest("go on", &key());
        assert_ne!(digest.0[..8], marks.to_le_bytes(), "a digest of its own");
        assert_eq!(WholePrompt::of(" \n", &key()), None);

        let sent = serde_json::to_string(&digest).expect("it is sent");
        let read = WholePrompt::lenient(&mut serde_json::Deserializer::from_str(&sent));
        assert_eq!(read.expect("it is read"), Some(Box::new(digest)));
        for bad in ["\"5f\"", "\"zz\"", "null", "7", "[1]", "{}"] {
            let read = WholePrompt::lenient(&mut serde_json::Deserializer::from_str(bad));
            assert_eq!(read.expect("the report is still read"), None, "{bad}");
        }
    }
}
