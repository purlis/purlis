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
//!   the one heard.
//! - Every key of the chat's run was seen.
//!
//! An interrupt, an idle notice and a turn's end prove nothing.

use crate::harness::Harness;
use crate::skillspan::PromptSalt;

/// The most lines kept while no report proves one. Past it, nothing is proven for the rest of the
/// chat's run.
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
        let said = <Option<String> as serde::Deserialize>::deserialize(from)?;
        Ok(said.as_deref().and_then(Self::of_hex).map(Box::new))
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
    match Harness::of_registry_or_kind(&harness)? {
        Harness::ClaudeCode | Harness::Codex => PromptSalt::read(env),
        _ => None,
    }
}

/// What a report of the harness says of the lines sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Says {
    /// Nothing: it is none of them, or it cannot be told which.
    Nothing,
    /// It is one of them, whole. `since_put_aside` where it was sent after the last Ctrl+S.
    Taken { since_put_aside: bool },
    /// It is the last, and nothing was typed since: the prompt is empty.
    Empty { since_put_aside: bool },
}

/// **The lines sent that no report was matched with**, in order, as digests alone.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Proof {
    key: PromptSalt,
    /// None for a line that could not be followed whole.
    sent: Vec<Option<WholePrompt>>,
    /// How many of them were sent before the last Ctrl+S.
    before_put_aside: usize,
    /// Whether no key was written since the last line's Enter.
    untouched: bool,
    /// Whether every key of the chat's run was seen.
    saw_every_key: bool,
    /// Whether more lines went unmatched than are kept.
    too_many: bool,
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
            key,
            sent: Vec::new(),
            before_put_aside: 0,
            untouched: false,
            saw_every_key: true,
            too_many: false,
        }
    }

    /// A key was written, or purlis wrote something.
    pub(super) fn touched(&mut self) {
        self.untouched = false;
    }

    /// Keys were written that nobody said whose they were, or that never arrived. Ctrl+S may have
    /// been one of them, so nothing is proven for the rest of the chat's run.
    pub(super) fn missed_a_key(&mut self) {
        self.saw_every_key = false;
        self.sent.clear();
    }

    pub(super) fn saw_every_key(&self) -> bool {
        self.saw_every_key
    }

    /// Words may be put aside: only lines sent from now on say that they are back and gone.
    pub(super) fn puts_aside(&mut self) {
        self.before_put_aside = self.sent.len();
    }

    /// The person sent `words`, or a line that could not be followed whole.
    pub(super) fn line_sent(&mut self, words: Option<&[u8]>) {
        self.untouched = true;
        if !self.saw_every_key || self.too_many {
            return;
        }
        if self.sent.len() >= MOST_LINES {
            self.too_many = true;
            self.sent.clear();
            return;
        }
        let digest = words
            .and_then(|words| std::str::from_utf8(words).ok())
            .and_then(|words| WholePrompt::of(words, &self.key));
        self.sent.push(digest);
    }

    /// The harness reported it took the prompt `said`.
    pub(super) fn reported(&mut self, said: &WholePrompt) -> Says {
        if !self.sent.iter().flatten().any(|line| line == said) {
            return Says::Nothing;
        }
        // The oldest it may be: one not followed whole may be the same words.
        let Some(at) = self
            .sent
            .iter()
            .position(|line| line.is_none_or(|line| line == *said))
        else {
            return Says::Nothing;
        };
        let since_put_aside = at >= self.before_put_aside;
        if self.sent[at].is_some() && at + 1 == self.sent.len() {
            self.sent.clear();
            self.before_put_aside = 0;
            return if self.untouched {
                Says::Empty { since_put_aside }
            } else {
                Says::Taken { since_put_aside }
            };
        }
        let line = self.sent.remove(at);
        if !since_put_aside {
            self.before_put_aside -= 1;
        }
        match line {
            Some(_) => Says::Taken { since_put_aside },
            None => Says::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatched::InPrompt;
    use crate::promptline::{ChatIs, Followed};

    fn key() -> PromptSalt {
        PromptSalt::of_key(&"5f".repeat(32)).expect("a key")
    }

    /// A chat's line, followed and proven from its start.
    fn proving() -> Followed {
        Followed::default().without_words().proving(key())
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
        for does in [
            Followed::purlis_sent as fn(&mut Followed),
            Followed::interrupted,
        ] {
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
    fn a_line_before_it_that_was_not_followed_whole_may_be_the_one_reported() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"go n\x1b[Do\r");
        sent_in_a_turn(&mut line, "go on");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
        sent_in_a_turn(&mut line, "and on");
        took(&mut line, "and on");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_line_before_it_with_other_words_is_no_matter() {
        let mut line = proving();
        sent_in_a_turn(&mut line, "/a-command");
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
        let missed: [fn(&mut Followed); 2] = [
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
            }
        }
    }

    #[test]
    fn after_ctrl_s_only_two_lines_reported_whole_make_it_known() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"aside\x13");
        // The first is sent, and the words come back.
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        assert_eq!(line.left(), InPrompt::NotKnown, "the words are back");
        // They go with the second, so its report is not what was typed.
        types(&mut line, ChatIs::AtRest, b"two\r");
        took(&mut line, "asidetwo");
        assert_eq!(line.left(), InPrompt::NotKnown, "not reported whole");
        types(&mut line, ChatIs::AtRest, b"three\r");
        took(&mut line, "three");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn a_line_sent_before_ctrl_s_is_not_one_of_the_two() {
        let mut line = proving();
        types(&mut line, ChatIs::InATurn, b"before\r");
        types(&mut line, ChatIs::InATurn, b"\x13");
        took(&mut line, "before");
        types(&mut line, ChatIs::AtRest, b"one\r");
        took(&mut line, "one");
        assert_eq!(line.left(), InPrompt::NotKnown);
        types(&mut line, ChatIs::AtRest, b"two\r");
        took(&mut line, "two");
        assert_eq!(line.left(), InPrompt::Nothing);
    }

    #[test]
    fn past_the_most_lines_kept_nothing_is_proven() {
        let mut line = proving();
        for number in 0..=MOST_LINES {
            types(
                &mut line,
                ChatIs::InATurn,
                format!("/c{number}\r").as_bytes(),
            );
        }
        types(&mut line, ChatIs::InATurn, b"go on\r");
        took(&mut line, "go on");
        assert_eq!(line.left(), InPrompt::NotKnown);
    }

    #[test]
    fn the_words_are_held_until_enter_and_no_longer() {
        let mut line = proving();
        types(&mut line, ChatIs::AtRest, b"made-up");
        assert!(line.holds_words());
        let gone: [(&str, fn(&mut Followed)); 5] = [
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
        for bad in ["\"5f\"", "\"zz\"", "null"] {
            let read = WholePrompt::lenient(&mut serde_json::Deserializer::from_str(bad));
            assert_eq!(read.expect("the report is still read"), None, "{bad}");
        }
    }
}
