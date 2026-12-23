// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone may be shown of a chat's words** (#9913, ADR 0135 §2): a chat's report
//! and what its branch changed, each with every value this process read from a vault
//! ([`super::seen`]) and every credential-shaped stretch ([`crate::secretshape`]) masked, or
//! nothing at all. A value or a credential spelled in percent-encoding or HTML character
//! references is masked too (`spelled`), and a private key's whole block, a line at a time
//! (`keys`).
//!
//! **Only of a chat whose every secret this process saw** ([`may_read`]): one it started itself
//! since it began, without bringing back a conversation an earlier run held, in a sandbox it
//! composed that holds the chat's whole program and keeps every vault from it, so whatever
//! secret the chat holds came to it through this process.
//!
//! **Nothing is sent where purlis cannot be sure the masks hold.** Each of these makes a text
//! one no phone is shown, and the phone says to open it on the computer:
//!
//! - this process could not remember a value it read, so it cannot say where one stands;
//! - the text holds a control character other than a line's end or a tab, which can hide what it
//!   draws from the masks;
//! - a stretch to mask runs over a line's end, so masking it would move every line after it;
//! - it spells characters in more encodings, one inside another, or would take more bytes to read
//!   decoded, than purlis reads (`spelled`): the whole of it is then a stretch to mask, so a text
//!   of one line is shown as [`MASK`] alone;
//! - it was to be masked by a time, and that passed first ([`masked_for_a_phone_by`]);
//! - the text, once masked, still holds something a mask finds.
//!
//! A line ended by a carriage return and a line feed is read as ended by the line feed, and a
//! character that draws nothing (a zero-width space or joiner, a direction mark, a soft hyphen)
//! is taken out before the masks look, so none can part a value from its mask.

use std::ops::Range;
use std::time::Instant;

/// Whether the rules this change adds are on.
pub(crate) const ON: bool = false;

/// The text that stands in for a stretch masked.
pub const MASK: &str = "***";

/// **What the window knows of how a chat runs**, which says whether a phone may read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HowItRuns {
    /// This process started it, since this process began: not a chat it took back from the
    /// session host, whose secrets an earlier process may have handed it.
    pub started_by_this_process: bool,
    /// Its start brought back a conversation an earlier run held (a Restart, or a relaunch
    /// after the app restarted or was updated): what it says may repeat what that run held.
    pub resumes_an_earlier_conversation: bool,
    /// Its host composed it, as a runner composes its chats: this process holds no record of
    /// its sandbox.
    pub composed_by_its_host: bool,
    /// It runs in the sandbox this process composed for it.
    pub sandboxed: bool,
    /// Its sandbox holds its whole program, not only the commands the program runs.
    pub whole: bool,
    /// Its sandbox keeps every vault's storage from it, so nothing in it reads one.
    pub vaults_kept_out: bool,
    /// The run it is in, where it has one.
    pub run: Option<String>,
}

/// **Whether a phone may read the chat that runs as `how`, in the run `run` it saw**: only where
/// every secret the chat could hold came to it through this process, and only in that run.
pub fn may_read(how: &HowItRuns, run: &str) -> bool {
    how.started_by_this_process
        && !how.resumes_an_earlier_conversation
        && !how.composed_by_its_host
        && how.sandboxed
        && how.whole
        && how.vaults_kept_out
        && how.run.as_deref() == Some(run)
}

/// **`text` with every value and credential-shaped stretch masked**, or `None` where it cannot be
/// shown to a phone at all.
pub fn masked_for_a_phone(text: &str) -> Option<String> {
    masked_with(text, &Process, None)
}

/// **[`masked_for_a_phone`], done by `until`**, or `None`: a text may be long, and the masks slow.
/// The time is looked at between one pass over the text and the next.
pub fn masked_for_a_phone_by(text: &str, until: Instant) -> Option<String> {
    masked_with(text, &Process, ON.then_some(until))
}

/// **The fewest bytes `text` holds from `from` on, however it is read**: as it is written, or with
/// what it spells decoded, which is shorter. `None` where that cannot be said, as past the bounds of
/// what is read, or where what it spells holds a backslash. What asks how far a text goes on past a
/// place, for a value that may be spelled there.
pub(crate) fn fewest_bytes_from(text: &str, from: usize) -> Option<usize> {
    spelled::fewest_from(text, from)
}

mod keys;
mod spelled;

use spelled::Readings;

/// Where the masks find what to hide.
trait Masks {
    /// Whether a value was read that could not be remembered.
    fn blind(&self) -> bool;
    /// Each stretch of the text `read` is of that a mask hides.
    fn found_in(&self, read: &Readings<'_>) -> Vec<Range<usize>>;
    /// Whether a mask finds anything in `left`: what is left of a reading of a text whose every
    /// stretch [`Self::found_in`] found is hidden, a line's end in place of each.
    fn find_in_what_is_left(&self, left: &str) -> bool;
}

/// This process's own: the values it read, and the shapes of credentials.
struct Process;

impl Masks for Process {
    fn blind(&self) -> bool {
        super::seen::longest() == Some(usize::MAX)
    }

    fn found_in(&self, read: &Readings<'_>) -> Vec<Range<usize>> {
        let text = read.text();
        if read.in_doubt() {
            return std::iter::once(0..text.len()).collect();
        }
        let mut found = read.values();
        found.extend(read.found_by(shapes));
        found.extend(
            read.found_by(keys::blocks)
                .into_iter()
                .flat_map(|block| keys::by_line(text, block)),
        );
        found
    }

    /// Only the shapes and the keys are looked for: a remembered value is hidden wherever it
    /// stands, so what is left between two masks holds none.
    fn find_in_what_is_left(&self, left: &str) -> bool {
        !shapes(left).is_empty() || !keys::blocks(left).is_empty()
    }
}

/// Each credential-shaped stretch of `text`.
fn shapes(text: &str) -> Vec<Range<usize>> {
    crate::secretshape::leak_spans_whole_and_by_line(text)
        .into_iter()
        .map(|(span, _)| span)
        .collect()
}

/// Whether `one` draws nothing, so it could stand inside a value unseen.
fn draws_nothing(one: char) -> bool {
    matches!(
        one,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

fn masked_with(text: &str, masks: &dyn Masks, until: Option<Instant>) -> Option<String> {
    if masks.blind() {
        return None;
    }
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|one| !draws_nothing(*one))
        .collect();
    if text
        .chars()
        .any(|one| one.is_control() && one != '\n' && one != '\t')
    {
        return None;
    }
    let read = Readings::of(&text, until);
    let found = masks.found_in(&read);
    if found
        .iter()
        .any(|span| text.get(span.clone()).is_none_or(|hid| hid.contains('\n')))
    {
        return None;
    }
    // What the masks left must hold nothing they find: one stretch could have stood over the
    // beginning of another. Where nothing was found there is nothing left to look at again.
    if !found.is_empty()
        && read
            .left(&found)
            .iter()
            .any(|left| masks.find_in_what_is_left(left))
    {
        return None;
    }
    // Last, as each look above stops where the time has passed.
    (!read.late()).then(|| super::mcpstart::replaced(&text, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Masks that hide each of `values`, wherever it stands, and are blind where told.
    struct Values {
        values: Vec<String>,
        blind: bool,
    }

    impl Values {
        fn of(values: &[&str]) -> Self {
            Self {
                values: values.iter().map(|one| (*one).to_owned()).collect(),
                blind: false,
            }
        }
    }

    impl Masks for Values {
        fn blind(&self) -> bool {
            self.blind
        }

        fn found_in(&self, read: &Readings<'_>) -> Vec<Range<usize>> {
            self.found(read.text())
        }

        fn find_in_what_is_left(&self, left: &str) -> bool {
            !self.found(left).is_empty()
        }
    }

    impl Values {
        fn found(&self, text: &str) -> Vec<Range<usize>> {
            let mut found: Vec<Range<usize>> = self
                .values
                .iter()
                .flat_map(|value| {
                    text.match_indices(value.as_str())
                        .map(|(at, _)| at..at + value.len())
                        .collect::<Vec<_>>()
                })
                .collect();
            found.extend(shapes(text));
            found
        }
    }

    /// `text` masked with `masks`, however long it takes.
    fn masked_with(text: &str, masks: &Values) -> Option<String> {
        super::masked_with(text, masks, None)
    }

    /// A made-up token of a documented shape, built in halves so no scanner takes this line for
    /// one.
    fn a_token() -> String {
        ["ghp_", &"Ab1".repeat(12)].concat()
    }

    /// A chat this process started in a sandbox of its own, whole and with every vault kept out,
    /// in the run `R1`.
    fn readable() -> HowItRuns {
        HowItRuns {
            started_by_this_process: true,
            resumes_an_earlier_conversation: false,
            composed_by_its_host: false,
            sandboxed: true,
            whole: true,
            vaults_kept_out: true,
            run: Some("R1".into()),
        }
    }

    #[test]
    fn a_vault_value_is_shown_masked() {
        let text = "$ deploy\nusing password plain-vault-words-77";
        let shown = masked_with(text, &Values::of(&["plain-vault-words-77"]));
        assert_eq!(
            shown.as_deref(),
            Some("$ deploy\nusing password ***"),
            "a value purlis read is masked, and the rest is shown"
        );
    }

    #[test]
    fn a_credential_shaped_stretch_is_shown_masked() {
        let text = format!("export GITHUB_TOKEN={}\ndone", a_token());
        let shown = masked_with(&text, &Values::of(&[])).expect("a token alone can be masked");
        assert!(!shown.contains(&a_token()), "{shown}");
        assert!(shown.ends_with("\ndone"), "{shown}");
    }

    #[test]
    fn nothing_is_sent_where_a_value_read_could_not_be_remembered() {
        let mut masks = Values::of(&[]);
        masks.blind = true;
        assert_eq!(masked_with("nothing secret here", &masks), None);
    }

    #[test]
    fn a_text_with_an_escape_in_it_is_not_sent() {
        let text = format!("ghp_\u{1b}[0m{}", "Ab1".repeat(12));
        assert_eq!(masked_with(&text, &Values::of(&[])), None);
    }

    #[test]
    fn a_value_over_several_lines_is_not_sent() {
        let value = "first-line-of-a-key\nsecond-line-of-a-key";
        let text = format!("key:\n{value}\nend");
        assert_eq!(masked_with(&text, &Values::of(&[value])), None);
    }

    #[test]
    fn a_text_with_nothing_to_mask_is_shown_as_it_is() {
        assert_eq!(
            masked_with("All tests pass.\n\tNothing else.", &Values::of(&[])).as_deref(),
            Some("All tests pass.\n\tNothing else.")
        );
    }

    #[test]
    fn a_value_parted_by_a_character_that_draws_nothing_is_still_masked() {
        for unseen in ['\u{200B}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{00AD}'] {
            let text = format!("password plain-vault{unseen}-words-77 end");
            let shown = masked_with(&text, &Values::of(&["plain-vault-words-77"]));
            assert_eq!(
                shown.as_deref(),
                Some("password *** end"),
                "U+{:04X} hid the value from its mask",
                unseen as u32
            );
        }
        let token = a_token();
        let parted = format!("{}\u{200B}{}", &token[..10], &token[10..]);
        let shown = masked_with(&parted, &Values::of(&[])).expect("a token alone can be masked");
        assert!(!shown.contains(&token[10..]), "{shown}");
    }

    #[test]
    fn lines_ended_by_a_carriage_return_are_shown_masked_not_withheld() {
        let text = "line one\r\npassword plain-vault-words-77\r\nend\r\n";
        assert_eq!(
            masked_with(text, &Values::of(&["plain-vault-words-77"])).as_deref(),
            Some("line one\npassword ***\nend\n")
        );
        assert_eq!(
            masked_with("over\rwritten", &Values::of(&[])),
            None,
            "a carriage return alone can draw one line over another"
        );
    }

    #[test]
    fn a_chat_this_process_started_whole_in_its_own_sandbox_may_be_read_in_its_run() {
        assert!(may_read(&readable(), "R1"));
    }

    #[test]
    fn a_chat_may_not_be_read_in_another_run_than_its_own() {
        assert!(!may_read(&readable(), "R0"));
        let none = HowItRuns {
            run: None,
            ..readable()
        };
        assert!(!may_read(&none, "R1"));
    }

    #[test]
    fn a_chat_taken_back_from_the_session_host_may_not_be_read() {
        let taken_back = HowItRuns {
            started_by_this_process: false,
            ..readable()
        };
        assert!(!may_read(&taken_back, "R1"));
    }

    #[test]
    fn a_chat_that_resumed_an_earlier_conversation_may_not_be_read() {
        let resumed = HowItRuns {
            resumes_an_earlier_conversation: true,
            ..readable()
        };
        assert!(!may_read(&resumed, "R1"));
    }

    #[test]
    fn a_chat_its_host_composed_may_not_be_read() {
        let a_runners = HowItRuns {
            composed_by_its_host: true,
            ..readable()
        };
        assert!(!may_read(&a_runners, "R1"));
    }

    #[test]
    fn a_chat_outside_a_sandbox_or_held_only_in_part_may_not_be_read() {
        for how in [
            HowItRuns {
                sandboxed: false,
                ..readable()
            },
            HowItRuns {
                whole: false,
                ..readable()
            },
            HowItRuns {
                vaults_kept_out: false,
                ..readable()
            },
        ] {
            assert!(!may_read(&how, "R1"), "{how:?}");
        }
    }
}
