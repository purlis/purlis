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
use std::sync::LazyLock;
use std::time::Instant;

use regex::Regex;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory as _};

pub mod screen;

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
    masked_with(text, &Process, Some(until))
}

/// **`text` masked, with each line in doubt hidden whole and every other line shown**: what a
/// phone reads of a long text, where one line must not hide the rest. A line is in doubt where a
/// stretch to mask runs over its end, or where it is coloured. Every line stands where it stood.
///
/// `None` where the doubt has no lines to be kept to: a value read could not be remembered, a
/// control character other than a colour's could draw over what the masks look at, or the masks
/// still find something in what is left. Where `until` passes first, too.
pub fn masked_by_line_for_a_phone(text: &str, until: Option<Instant>) -> Option<String> {
    by_line_with(text, &Process, until)
}

/// **The fewest bytes `text` holds from `from` on, over the ways the masks read it**: with its line
/// ends and characters as [`as_read`] gives them, as written and decoded, each blank counted as one
/// byte. `None` where it is not counted: past the bounds of what is read, or with a backslash in any
/// reading. It says how far a text goes on past a place.
pub(crate) fn fewest_bytes_from(text: &str, from: usize) -> Option<usize> {
    spelled::fewest_from(text, from)
}

/// **Whether a private key's block runs from `before` into `text`**, which was written right after
/// it, in any way the two are read together. Not where a block of `text` alone starts where `text`
/// does, as one with only its last line does: `text` is then masked from its start on its own. True
/// where the two cannot be read whole.
pub(crate) fn a_key_runs_in_from(before: &str, text: &str) -> bool {
    let place = as_read(before).len();
    let both = as_read(&format!("{before}{text}"));
    let read = Readings::of(&both, None);
    if read.in_doubt() {
        return true;
    }
    let runs_in = read
        .found_by(keys::blocks)
        .iter()
        .any(|block| block.start < place && place < block.end);
    runs_in && {
        let alone = as_read(text);
        let read = Readings::of(&alone, None);
        !read.found_by(keys::blocks).iter().any(|one| one.start == 0)
    }
}

/// `text` as the masks look at it: each line ended by a line feed alone, and no character in it that
/// draws nothing.
fn as_read(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|one| !draws_nothing(*one))
        .collect()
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
    /// Each stretch of `text`, a screen's whose line ends may have been taken out, that is a
    /// value, a part of one ([`super::seen::pieces_in`]) or a credential by its shape.
    fn pieces_in(&self, text: &str) -> Vec<Range<usize>>;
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

    fn pieces_in(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = super::seen::found_in(text);
        found.extend(super::seen::pieces_in(text));
        found.extend(crate::secretshape::key_spans(text));
        found
    }
}

/// Each credential-shaped stretch of `text`.
fn shapes(text: &str) -> Vec<Range<usize>> {
    crate::secretshape::leak_spans_whole_and_by_line(text)
        .into_iter()
        .map(|(span, _)| span)
        .collect()
}

/// Whether `one` is a character a program draws a box, a rule or a bar with.
fn draws_a_box(one: char) -> bool {
    matches!(one, '\u{2500}'..='\u{259F}')
}

/// Whether `one` may stand at a line's edge as a border or a bullet and not as the line's words.
fn stands_at_an_edge(one: char) -> bool {
    one.is_whitespace() || matches!(one, '|' | '\u{2300}'..='\u{23FF}' | '\u{25A0}'..='\u{25FF}')
}

/// Whether `one` may stand beside a credential and be no part of it: an edge's, or what a banner
/// or a comment is drawn with. A value may end in one of those, so a value's search keeps them.
fn stands_at_a_words_edge(one: char) -> bool {
    stands_at_an_edge(one) || matches!(one, '*' | '#' | ':')
}

/// Whether `one` is a combining mark, drawn on the character before it.
fn is_a_mark(one: char) -> bool {
    one.general_category_group() == GeneralCategoryGroup::Mark
}

/// **`text` with what a screen lays it out by taken out** (ADR 0139 §2): the ends of its lines,
/// the blanks and borders at each line's edges, the boxes drawn around it, and every combining
/// mark and character that draws nothing. A box's character between two words is a blank. With it, where in `text` each of its bytes came from,
/// and where in it each line that holds anything begins. A value wrapped by hand, in a box or a
/// column, is whole again in it.
pub(super) fn squeezed(text: &str) -> (String, Vec<usize>, Vec<usize>) {
    squeezed_by(text, stands_at_an_edge)
}

/// [`squeezed`], where `at_an_edge` says what a line's edges are cleared of.
fn squeezed_by(text: &str, at_an_edge: fn(char) -> bool) -> (String, Vec<usize>, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let kept: Vec<(usize, char)> = line
            .char_indices()
            .filter(|(_, one)| !draws_nothing(*one) && !is_a_mark(*one))
            .map(|(offset, one)| (offset, if draws_a_box(one) { ' ' } else { one }))
            .collect();
        let first = kept.iter().position(|(_, one)| !at_an_edge(*one));
        let last = kept.iter().rposition(|(_, one)| !at_an_edge(*one));
        if let (Some(first), Some(last)) = (first, last) {
            lines.push(out.len());
            for (offset, one) in &kept[first..=last] {
                out.push(*one);
                from.extend((0..one.len_utf8()).map(|byte| at + offset + byte));
            }
        }
        at += line.len();
    }
    (out, from, lines)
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
    let text = as_read(text);
    let found = to_mask(&text, masks, until)?;
    Some(super::mcpstart::replaced(&text, found))
}

fn by_line_with(text: &str, masks: &dyn Masks, until: Option<Instant>) -> Option<String> {
    if masks.blind() {
        return None;
    }
    let text = as_read(text);
    // Without its colours it is the text they are drawn on, so the masks look at it whole.
    let (text, coloured) = without_colours(&text)?;
    let mut hidden = to_mask_by_line(&text, masks, until)?;
    hidden.extend(
        lines_of(&text)
            .into_iter()
            .zip(coloured)
            .filter_map(|(line, coloured)| coloured.then_some(line)),
    );
    Some(super::mcpstart::replaced(&text, hidden))
}

/// Each line of `text`, without its end.
fn lines_of(text: &str) -> Vec<Range<usize>> {
    let mut at = 0;
    text.split('\n')
        .map(|line| {
            let whole = at..at + line.len();
            at = whole.end + 1;
            whole
        })
        .collect()
}

/// Whether `one` and `other` share a byte.
fn touch(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

/// **`text` without its colours**, and which of its lines had any. `None` where it holds another
/// control character than a line's end or a tab.
fn without_colours(text: &str) -> Option<(String, Vec<bool>)> {
    static COLOUR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\x1b\[[0-9;:]*m").expect("a pattern this module wrote"));
    let plain = COLOUR.replace_all(text, "");
    if plain
        .chars()
        .any(|one| one.is_control() && one != '\n' && one != '\t')
    {
        return None;
    }
    let coloured = text.split('\n').map(|line| COLOUR.is_match(line));
    Some((plain.to_string(), coloured.collect()))
}

/// **Each stretch of `text` to mask, none over a line's end**: where [`to_mask`] would refuse the
/// whole text, each line a stretch in doubt touches is one. `None` where that is not enough to
/// leave nothing a mask finds, or not by `until`.
fn to_mask_by_line(
    text: &str,
    masks: &dyn Masks,
    until: Option<Instant>,
) -> Option<Vec<Range<usize>>> {
    let read = Readings::of(text, until);
    let found = masks.found_in(&read);
    let lines = lines_of(text);
    let whole = |span: &Range<usize>| -> Vec<Range<usize>> {
        lines
            .iter()
            .filter(|line| touch(span, line))
            .cloned()
            .collect()
    };
    let leaves_some = |hidden: &[Range<usize>]| {
        !hidden.is_empty()
            && read
                .left(hidden)
                .iter()
                .any(|left| masks.find_in_what_is_left(left))
    };
    let mut hidden: Vec<Range<usize>> = found
        .iter()
        .flat_map(|span| match text.get(span.clone()) {
            Some(hid) if !hid.contains('\n') => vec![span.clone()],
            _ => whole(span),
        })
        .collect();
    if leaves_some(&hidden) {
        hidden = found.iter().flat_map(whole).collect();
        if leaves_some(&hidden) {
            return None;
        }
    }
    (!read.late()).then_some(hidden)
}

/// **Each stretch of `text` to mask**, or `None` where masking them would not make it one a phone
/// may be shown, or not by `until`. `text` holds no character that draws nothing.
fn to_mask(text: &str, masks: &dyn Masks, until: Option<Instant>) -> Option<Vec<Range<usize>>> {
    if text
        .chars()
        .any(|one| one.is_control() && one != '\n' && one != '\t')
    {
        return None;
    }
    let read = Readings::of(text, until);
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
    (!read.late()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Masks that hide each of `values`, wherever it stands, and are blind where told.
    pub(super) struct Values {
        values: Vec<String>,
        pub(super) blind: bool,
    }

    impl Values {
        pub(super) fn of(values: &[&str]) -> Self {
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

        fn pieces_in(&self, text: &str) -> Vec<Range<usize>> {
            let runs = |value: &str| -> Vec<Vec<u8>> {
                value
                    .as_bytes()
                    .windows(crate::secrets::seen::PIECE)
                    .map(<[u8]>::to_vec)
                    .collect()
            };
            let mut found: Vec<Range<usize>> = Vec::new();
            for value in &self.values {
                for run in runs(value).into_iter().chain(runs(&squeezed(value).0)) {
                    found.extend(
                        text.as_bytes()
                            .windows(run.len())
                            .enumerate()
                            .filter(|(_, here)| *here == run)
                            .map(|(at, here)| at..at + here.len()),
                    );
                }
                found.extend(
                    text.match_indices(value.as_str())
                        .map(|(at, _)| at..at + value.len()),
                );
            }
            found.extend(crate::secretshape::key_spans(text));
            found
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
    pub(super) fn a_token() -> String {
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

    /// `text` masked a line at a time with masks that hide `values`.
    fn by_line(text: &str, values: &[&str]) -> Option<String> {
        by_line_with(text, &Values::of(values), None)
    }

    #[test]
    fn a_line_in_doubt_is_hidden_alone_and_every_other_line_of_a_long_text_is_shown() {
        let mut lines: Vec<String> = (1..=60)
            .map(|at| format!("Step {at}: the pages on keys and secrets."))
            .collect();
        lines[30] = "Step 31: \u{1b}[31mred\u{1b}[0m words".to_owned();
        let text = lines.join("\n");
        assert_eq!(
            masked_with(&text, &Values::of(&[])),
            None,
            "it hides them all"
        );

        lines[30] = "***".to_owned();
        assert_eq!(by_line(&text, &[]), Some(lines.join("\n")));
    }

    #[test]
    fn a_value_over_several_lines_hides_those_lines_alone() {
        let value = "first-line-of-a-key\nsecond-line-of-a-key";
        let text = format!("one\nkey: {value} end\ntwo");
        assert_eq!(
            by_line(&text, &[value]).as_deref(),
            Some("one\n***\n***\ntwo")
        );
    }

    #[test]
    fn a_value_goes_on_being_hidden_on_the_lines_after_a_coloured_one() {
        let value = "first-line-of-a-key\nsecond-line-of-a-key";
        let coloured = value.replace("-line-of-a-key\n", "-line\u{1b}[1m-of-a-key\n");
        let text = format!("one\n{coloured}\ntwo");
        assert_eq!(
            by_line(&text, &[value]).as_deref(),
            Some("one\n***\n***\ntwo")
        );
    }

    #[test]
    fn a_text_in_doubt_with_no_lines_to_keep_it_to_is_not_shown() {
        for text in [
            "one\n\u{1b}[2Aover the line above",
            "one\nover\rwritten\ntwo",
            "one\nover\u{8}written\ntwo",
            "one\n\u{1b}[3\u{1b}[0m1mtwo",
            "one\n\u{1b}]0;title\u{7}two",
        ] {
            assert_eq!(by_line(text, &[]), None, "{text:?}");
        }
        let mut masks = Values::of(&[]);
        masks.blind = true;
        assert_eq!(by_line_with("one", &masks, None), None);
    }

    #[test]
    fn a_text_with_no_line_in_doubt_is_masked_as_any_text_is() {
        let value = "plain-vault-words-77";
        for text in [
            format!("one\npassword {value}, and more\n\n\ttwo\n"),
            format!("export TOKEN={}\r\ndone", a_token()),
            "nothing".to_owned(),
        ] {
            let shown = by_line(&text, &[value]);
            assert_eq!(shown, masked_with(&text, &Values::of(&[value])));
            assert!(shown.is_some_and(|shown| !shown.contains(value)));
        }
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
