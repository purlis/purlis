// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The line the person has typed into a chat's pane since their last Enter, read from their own
//! keys (#1361). It is what a smart-close pass is issued on: a `UserPromptSubmit` report comes
//! from inside the chat, where anything can send one, and the person's keys never do.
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
//! after a key that was not, which may have opened a menu, one Ctrl+C may leave that menu open,
//! and during a turn it may stop the turn and leave the words. What the prompt holds is then not
//! known until the person sends a line. Nor is it in a chat whose keys were not followed from its
//! start ([`Followed::from_now`]).
//!
//! **A line sent holds the prompt back until the chat's own next turn begins**
//! ([`Followed::own_turn_began`]): it may be a command of the harness's own, whose menu no hook
//! reports, and one sent during a turn may run only once that turn is over.

use purlis_core::dispatched::InPrompt;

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
    /// In a turn, or not heard to have ended one.
    InATurn,
    /// Stopped on a prompt its harness shows: the keys may go to that prompt.
    ShowingAPrompt,
}

/// The line, as the person's keys are followed into it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Followed {
    line: Line,
    /// Whether what else the prompt holds is not known, with no line sent since: a key was not
    /// followed, a Ctrl+C may have left words there, or the keys were not followed from the
    /// chat's start.
    lost: bool,
    /// Whether a line was sent and no turn of the chat's own has begun since.
    awaits_turn: bool,
    /// Whether purlis put text in the prompt for the person to send, with no line sent since.
    put_there: bool,
}

impl Followed {
    /// The line in a chat whose keys are followed from now, not from its start: what its prompt
    /// already holds is not known.
    pub fn from_now() -> Self {
        Self {
            lost: true,
            ..Self::default()
        }
    }

    /// purlis puts text in the prompt, for the person to send.
    pub fn put_there(&mut self) {
        self.put_there = true;
    }

    /// A turn of the chat's own began: the line sent before it was taken.
    pub fn own_turn_began(&mut self) {
        self.awaits_turn = false;
    }

    /// [`Self::follow_while`], in a chat at rest.
    pub fn follow(&mut self, bytes: &[u8]) -> Option<Line> {
        self.follow_while(ChatIs::AtRest, bytes)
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
                        self.lost = true;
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
                        self.lost = true;
                        self.line = Line::Unknown;
                        continue;
                    }
                    if chat_is == ChatIs::ShowingAPrompt {
                        // An option picked there sends nothing typed before it. Words with it may
                        // be the answer, or still be in the chat's prompt.
                        self.lost |= line.len().is_some_and(|typed| typed > 0);
                    } else if line != Line::default() || self.put_there {
                        // An Enter on an empty line sends nothing: it may be a menu's.
                        self.lost = false;
                        self.put_there = false;
                        self.awaits_turn = true;
                    }
                    if submitted.is_none() {
                        submitted = Some(line);
                    }
                }
                0x7f | 0x08 => self.line.backspace(),
                0x03 => {
                    // Deliberate: outside a chat at rest it may stop the turn and leave the words
                    // in the prompt, so only a prompt already known to be empty stays known.
                    let holds_words = self.put_there || self.line != Line::default();
                    self.lost |=
                        self.line == Line::Unknown || (chat_is != ChatIs::AtRest && holds_words);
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
        self.lost |= chat_is != ChatIs::ShowingAPrompt
            || self.put_there
            || self.line.len().is_some_and(|typed| typed > 0);
        self.line = Line::Unknown;
    }

    fn push(&mut self, byte: u8) {
        if let Line::Typed(typed) = &mut self.line {
            if typed.len() < LONGEST {
                typed.push(byte);
            } else {
                self.lost = true;
                self.line = Line::Unknown;
            }
        }
    }

    /// What is left in the prompt, as far as it could be followed.
    pub fn left(&self) -> InPrompt {
        match &self.line {
            Line::Typed(_) if self.put_there => InPrompt::PutThere,
            Line::Typed(typed) if !typed.is_empty() => InPrompt::Words,
            Line::Typed(_) if !self.lost && !self.awaits_turn => InPrompt::Nothing,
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
    /// its name or one that reads as it ([`purlis_core::state::smart_close_typed`]), alone or with
    /// words after it, or a prefix of one that a picker completes ([`picks_smart_close`]).
    pub fn is_smart_close(&self) -> bool {
        let Self::Typed(typed) = self else {
            return false;
        };
        let Ok(typed) = std::str::from_utf8(typed) else {
            return false;
        };
        let typed = typed.trim();
        purlis_core::state::smart_close_typed(typed) || picks_smart_close(typed)
    }
}

/// Whether `typed` is a prefix of the skill's name without or with its prefix, under the plugin's
/// namespace or none, long enough to reach [`FLOOR`] letters past them. What a picker completes;
/// the hook still has to hear the name it completed to ([`Line::is_smart_close`]).
fn picks_smart_close(typed: &str) -> bool {
    let namespace = purlis_core::names::SKILL_NAMESPACE;
    let own = purlis_core::skills::RESERVED_PREFIX;
    let Some(leaf) = purlis_core::state::SMART_CLOSE_SKILL.strip_prefix(own) else {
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
            assert_eq!(line.left(), InPrompt::NotKnown, "{keys:?}");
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
