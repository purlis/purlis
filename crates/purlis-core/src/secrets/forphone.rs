// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone may be shown of a chat's words** (#9913, ADR 0135 §2): a chat's report,
//! what its branch changed and its terminal screen, each with every value this process read from
//! a vault ([`super::seen`]) and every credential-shaped stretch ([`crate::secretshape`]) masked,
//! or nothing at all.
//!
//! **Nothing is sent where purlis cannot be sure the masks hold.** Each of these makes a text
//! one no phone is shown, and the phone says to open it on the computer:
//!
//! - this process could not remember a value it read, so it cannot say where one stands;
//! - the text holds a control character other than a line's end or a tab, which can hide what it
//!   draws from the masks;
//! - a stretch to mask runs over a line's end, so masking it would move every line after it;
//! - on a screen, a value or a credential-shaped stretch runs from one line on into the next,
//!   where the terminal wrapped it and neither line holds it whole;
//! - the text, once masked, still holds something a mask finds.

use std::ops::Range;

/// The text that stands in for a stretch masked.
pub const MASK: &str = "***";

/// **`text` with every value and credential-shaped stretch masked**, or `None` where it cannot be
/// shown to a phone at all.
pub fn masked_for_a_phone(text: &str) -> Option<String> {
    masked_with(text, &Process)
}

/// **A terminal screen's lines, masked as [`masked_for_a_phone`] masks a text**, joined by line
/// ends, or `None` where they cannot be shown to a phone, also where a value runs on from one
/// line into the next.
pub fn screen_for_a_phone(lines: &[String]) -> Option<String> {
    screen_with(lines, &Process)
}

/// Where the masks find what to hide.
trait Masks {
    /// Whether a value was read that could not be remembered.
    fn blind(&self) -> bool;
    /// Each stretch of `text` a mask hides.
    fn found_in(&self, text: &str) -> Vec<Range<usize>>;
}

/// This process's own: the values it read, and the shapes of credentials.
struct Process;

impl Masks for Process {
    fn blind(&self) -> bool {
        super::seen::longest() == Some(usize::MAX)
    }

    fn found_in(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = super::seen::found_in(text);
        found.extend(
            crate::secretshape::leak_spans_whole_and_by_line(text)
                .into_iter()
                .map(|(span, _)| span),
        );
        found
    }
}

fn masked_with(text: &str, masks: &dyn Masks) -> Option<String> {
    if masks.blind() {
        return None;
    }
    if text
        .chars()
        .any(|one| one.is_control() && one != '\n' && one != '\t')
    {
        return None;
    }
    let found = masks.found_in(text);
    if found
        .iter()
        .any(|span| text.get(span.clone()).is_none_or(|hid| hid.contains('\n')))
    {
        return None;
    }
    let masked = super::mcpstart::replaced(text, found);
    // What the masks left must hold nothing they find: a mask that met another could have joined
    // the ends of two stretches into a third.
    let left = masks.found_in(&masked.replace(MASK, "\n"));
    left.is_empty().then_some(masked)
}

fn screen_with(lines: &[String], masks: &dyn Masks) -> Option<String> {
    if masks.blind() {
        return None;
    }
    // Where each line starts in the lines run together, as the terminal wrapped them.
    let mut starts = Vec::with_capacity(lines.len());
    let mut together = String::new();
    for line in lines {
        starts.push(together.len());
        together.push_str(line);
    }
    let crosses = |span: &Range<usize>| {
        starts
            .iter()
            .any(|start| span.start < *start && *start < span.end)
    };
    if masks.found_in(&together).iter().any(crosses) {
        return None;
    }
    masked_with(&lines.join("\n"), masks)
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

        fn found_in(&self, text: &str) -> Vec<Range<usize>> {
            let mut found: Vec<Range<usize>> = self
                .values
                .iter()
                .flat_map(|value| {
                    text.match_indices(value.as_str())
                        .map(|(at, _)| at..at + value.len())
                        .collect::<Vec<_>>()
                })
                .collect();
            found.extend(
                crate::secretshape::leak_spans_whole_and_by_line(text)
                    .into_iter()
                    .map(|(span, _)| span),
            );
            found
        }
    }

    /// A made-up token of a documented shape, built in halves so no scanner takes this line for
    /// one.
    fn a_token() -> String {
        ["ghp_", &"Ab1".repeat(12)].concat()
    }

    #[test]
    fn a_vault_value_on_a_screen_is_shown_masked() {
        let lines = vec![
            "$ deploy".to_owned(),
            "using password plain-vault-words-77".to_owned(),
        ];
        let shown = screen_with(&lines, &Values::of(&["plain-vault-words-77"]));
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
    fn a_value_the_terminal_wrapped_over_two_lines_is_not_sent() {
        let lines = vec![
            "using password plain-vault".to_owned(),
            "-words-77 now".to_owned(),
        ];
        assert_eq!(
            screen_with(&lines, &Values::of(&["plain-vault-words-77"])),
            None,
            "neither line holds the value whole, so no mask finds it in either: nothing is sent"
        );
    }

    #[test]
    fn nothing_is_sent_where_a_value_read_could_not_be_remembered() {
        let mut masks = Values::of(&[]);
        masks.blind = true;
        assert_eq!(masked_with("nothing secret here", &masks), None);
        assert_eq!(screen_with(&["plain".to_owned()], &masks), None);
    }

    #[test]
    fn a_text_with_an_escape_in_it_is_not_sent() {
        let text = format!("ghp_\u{1b}[0m{}", &"Ab1".repeat(12));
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
}
