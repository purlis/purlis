// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether an open chat holds a folder** (R-026; design §2.1, C44, C50): the one reading
//! every cleanup asks, over the folder's place and path and the chats open
//! ([`OpenChats`]). An open chat standing in it, one holding it by its claim, an open chat
//! with no id beside a claim no chat open by its id made, or not yet knowing who is open each
//! keep it.

use std::path::Path;

use crate::dispatchplace::{HostUnknown, OpenChats};
use crate::piececlaim::{self, Hold};
use crate::worktree::Located;

/// **Who holds a folder**, where something does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Holder {
    /// An open chat holds it by its claim, or stands in it: `by` names it, by its title where
    /// the app said one (cleaned, D28.14), else by its number; `why` says it as a clause, as
    /// prune says it.
    Chat { by: String, why: String },
    /// Which chat holds it, or whether one does, cannot be told: who is open is not known yet,
    /// an open chat has no id, or its claims could not be read. `why` as a clause; `host`, where
    /// it is who is open that is not known, why (H1.1, R-630): `None` where nothing said.
    NotKnown {
        why: String,
        host: Option<HostUnknown>,
    },
}

impl Holder {
    /// **The hold, as a kept reason** (F2.1, R-297): a named chat keeps its name, and a hold
    /// not known its cause, so the window can say each.
    pub(crate) fn kept(self) -> crate::sweep::PruneKept {
        match self {
            Self::Chat { by, why } => crate::sweep::PruneKept::HeldBy { by, why },
            Self::NotKnown { why, host } => crate::sweep::PruneKept::HeldNotKnown { why, host },
        }
    }
}

/// The most characters of a holding chat's title said: a title is chat-chosen text, so it is
/// cut, at a word, before it is said (D28.14).
const A_TITLE_SAYS_AT_MOST: usize = 80;

/// **Who holds the folder `at`, at `path`**, among the chats `open`, or `None` where nothing
/// does. `me` is the asking chat's id, where a chat asks. `path` is where the folder is; with
/// none, no chat is read as standing in it.
///
/// Not knowing who is open holds every folder and names no chat. An open chat with no id holds
/// a folder it stands in, and one a claim names whose chat is not open by its id (#8867). A
/// chat that stands in it or holds it by its claim is named by its title.
pub(crate) fn held(
    plane: &Path,
    at: &Located,
    path: Option<&Path>,
    open: &OpenChats,
    me: Option<&str>,
) -> Option<Holder> {
    // Before anything else of the chats: nothing they say can be judged until they are known.
    if open.unknown {
        return Some(Holder::NotKnown {
            why: "purlis does not know yet which chats are open".to_owned(),
            // Where the window has not heard from any host yet, it is the first cause (R-630).
            host: Some(open.unknown_why.unwrap_or(HostUnknown::NotAnswered)),
        });
    }
    let claim = piececlaim::claim_hold(plane, at, me, open.live.as_deref());
    // A chat stands in it: said as it always was. A stand carries no chat's identity, so it is
    // named by the claim's holder where a chat open here holds it by its claim (the usual case:
    // a chat stands in the folder it claims), else "a chat".
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if let Some(path) = path {
        let folder = real(path);
        if open
            .stand_at
            .iter()
            .any(|cwd| real(cwd).starts_with(folder.join("elsewhere")))
        {
            let by = match &claim {
                Some(Hold::Chat { number, title, .. }) => said(title.as_deref(), *number),
                _ => "a chat".to_owned(),
            };
            return Some(Holder::Chat {
                by,
                why: "an open chat stands in it".to_owned(),
            });
        }
    }
    match claim {
        // An open chat with no id holds what a claim could name it the holder of (#8867): a
        // claim whose chat is not open by its id may be that chat's. With no claim, nothing
        // names the folder and nothing holds it.
        Some(Hold::NotOpen) if open.unnamed => Some(Holder::NotKnown {
            why: "a chat with no id is open, and the chat that claimed it may be that one: once \
                  that chat is done with the folder, run `purlis worktree done` in it from your \
                  terminal"
                .to_owned(),
            host: None,
        }),
        None | Some(Hold::NotOpen) => None,
        Some(Hold::NotKnown(why)) => Some(Holder::NotKnown { why, host: None }),
        Some(Hold::Chat { why, number, title }) => Some(Holder::Chat {
            by: said(title.as_deref(), number),
            why,
        }),
    }
}

/// **A holding chat, as it is said**: its title as one plain line ([`one_line`]); else its
/// number. The title is chat-chosen text (D28.14): data, never read for meaning.
fn said(title: Option<&str>, number: Option<u32>) -> String {
    match title.and_then(one_line) {
        Some(title) => title,
        None => match number {
            Some(number) => format!("chat {number}"),
            None => "a chat".to_owned(),
        },
    }
}

/// **Text anyone could write, as one plain line** (D28.14): a chat's title, or the reason git
/// holds for a lock (C45). Its control characters part words, what draws as nothing or turns
/// the text around goes, and it is cut at a word to at most [`A_TITLE_SAYS_AT_MOST`]
/// characters. `None` where nothing is left to say. What goes is every character
/// [`crate::worktree::name::unseen`] names, the one test of D28.14's characters.
pub fn one_line(text: &str) -> Option<String> {
    let words = words_of(text);
    if words.is_empty() {
        return None;
    }
    let whole = words.join(" ");
    if whole.chars().count() <= A_TITLE_SAYS_AT_MOST {
        return Some(whole);
    }
    // Cut: one character of the most is the ellipsis's.
    let room = A_TITLE_SAYS_AT_MOST - 1;
    let mut out = String::new();
    for word in &words {
        let more = usize::from(!out.is_empty()) + word.chars().count();
        if out.chars().count() + more > room {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        // One word longer than the whole: cut inside it, as nothing else can be said.
        out = words[0].chars().take(room).collect();
    }
    out.push('…');
    Some(out)
}

/// **Text anyone could write, as one plain line, uncut**: [`one_line`]'s cleaning without its
/// cap, for what must be said whole, such as the path where a folder was set aside.
pub fn plain(text: &str) -> Option<String> {
    let words = words_of(text);
    (!words.is_empty()).then(|| words.join(" "))
}

/// The words of `text`: a control character (a line end, a tab, a bell) and a space that is not
/// the plain one (a no-break space, an ideographic space, an em space: Unicode's Zs) part words;
/// what draws as nothing, or turns the text around, goes.
///
/// A mark stacked on a base (a combining mark: `e` and U+0301, or a Zalgo stack of them) is text,
/// and is kept as it is: the 80-character cut counts characters, so a long stack draws tall, a
/// visual overflow that is never read for meaning (#9112).
fn words_of(text: &str) -> Vec<String> {
    use unicode_properties::{GeneralCategory, UnicodeGeneralCategory as _};
    let spaced: String = text
        .chars()
        .map(|c| {
            if c.is_control() || c.general_category() == GeneralCategory::SpaceSeparator {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !crate::worktree::name::unseen(*c))
        .collect();
    purlis_unicode::unhidden(&spaced, purlis_unicode::Breaks::Marked)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests;
