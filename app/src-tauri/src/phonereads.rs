// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone's screens show of a project, and a phone's read of a chat** (#9913,
//! ADR 0135 §2), on the window's side: only the window knows a chat's name and words, and the
//! vault values it read, so only it can mask them.
//!
//! - **What every screen shows** ([`summary`]): the project's name, each open chat's name, each
//!   chat that finished a turn and waits for the person with the first line of what it said, and
//!   whether the person is Quiet or away. Given to the session host, which every phone reads.
//! - **A read** ([`read`]): a chat's last message, what its branch changed, or its terminal
//!   screen as the host holds it, read only when a phone asks, kept nowhere, every value this
//!   process read from a vault and every credential-shaped stretch masked
//!   (`purlis_core::secrets::forphone`).
//!
//! **Nothing is sent where purlis is in doubt.** A chat that does not run in its sandbox may have
//! read a secret in its own process, which this one never saw, so its words, changes and screen
//! are never read for a phone. A text the masks cannot be sure of, a change outside a branch of
//! the chat's own, and a read too large to mask whole each answer *open it on your computer*.

use std::collections::HashMap;
use std::sync::Mutex;

use purlis_core::secrets::forphone;
use purlis_session_protocol::phones::{
    ChatFinished, ChatNamed, PhoneDiff, PhoneFileChanged, PhoneHunk, PhoneRead, PhoneReads,
    PhoneSummary, QuietUntil, ReadForAPhone,
};

use crate::piecefiles::{ChangeMark, FileDiff};
use crate::planes::Held;

/// The most files of a branch's changes a phone is sent: the rest are left out.
const MOST_FILES: usize = 200;

/// The most bytes of text a read of changes carries: a file past it is said as too large.
const MOST_TEXT_BYTES: usize = 1 << 20;

/// The most bytes of the first line of what a finished chat said.
const MOST_SAYS_BYTES: usize = 200;

/// When the window first saw each chat finished, and on what it said: a chat that finishes again
/// is new from then.
#[derive(Default)]
pub(crate) struct FirstSeen(Mutex<HashMap<u32, (String, u64)>>);

/// **What a phone's screens show of the project `held`**, at `now`, in seconds since 1970.
pub(crate) fn summary(held: &Held, first_seen: &FirstSeen, now: u64) -> PhoneSummary {
    let chats = held.chats();
    let open = chats.open_now();
    let mut seen = first_seen
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut finished = Vec::new();
    let mut still = HashMap::new();
    for one in open.iter().filter(|one| one.harness.is_some()) {
        let glance = held.board().glance(one.session);
        if glance.in_its_turn() || glance.asking {
            continue;
        }
        let Some(said) = held
            .tasks()
            .ledger()
            .last_said(one.session)
            .map(str::to_owned)
        else {
            continue;
        };
        let at = match seen.get(&one.session) {
            Some((was, at)) if *was == said => *at,
            _ => now,
        };
        finished.push(ChatFinished {
            chat: one.session,
            says: first_line_masked(&said),
            at,
        });
        still.insert(one.session, (said, at));
    }
    *seen = still;
    finished.sort_by(|a, b| b.at.cmp(&a.at));
    let (quiet, away_since) = crate::asknotify::quiet_and_away();
    PhoneSummary {
        name: held
            .root()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        chats: open
            .iter()
            .filter_map(|one| {
                let name = chats.shown_name(one.session)?;
                Some(ChatNamed {
                    chat: one.session,
                    name: forphone::masked_for_a_phone(&name)?,
                })
            })
            .collect(),
        finished,
        quiet: quiet.then(QuietUntil::default),
        away_since,
    }
}

/// The first line of `said`, masked, at most [`MOST_SAYS_BYTES`]: none where it cannot be
/// masked.
fn first_line_masked(said: &str) -> Option<String> {
    let masked = forphone::masked_for_a_phone(said)?;
    let line = masked.lines().find(|line| !line.trim().is_empty())?.trim();
    let mut end = line.len().min(MOST_SAYS_BYTES);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    Some(if end < line.len() {
        format!("{}…", &line[..end])
    } else {
        line.to_owned()
    })
}

/// **What the phone asked to read of a chat of `held`**, masked, or why not.
pub(crate) fn read(held: &Held, read: &ReadForAPhone) -> PhoneRead {
    if !held.is_the_chat_a_phone_saw(read.chat, &read.program) {
        return PhoneRead::Gone {};
    }
    let chats = held.chats();
    // A chat outside its sandbox may hold a secret this process never read.
    if !(chats.runs_sandboxed(read.chat) || chats.sandboxed_by_its_host(read.chat)) {
        return PhoneRead::OpenOnYourComputer {};
    }
    let shown = match read.what {
        PhoneReads::Report => report(held, read.chat),
        PhoneReads::Screen => read.screen.as_ref().and_then(|screen| {
            Some(PhoneRead::Screen {
                text: forphone::screen_for_a_phone(&screen.lines)?,
                cols: screen.cols,
                rows: screen.rows,
            })
        }),
        PhoneReads::Changes => changes(held, read.chat),
    };
    shown.unwrap_or(PhoneRead::OpenOnYourComputer {})
}

fn report(held: &Held, chat: u32) -> Option<PhoneRead> {
    let said = held.tasks().ledger().last_said(chat).map(str::to_owned);
    Some(PhoneRead::Report {
        text: match said {
            Some(said) => Some(forphone::masked_for_a_phone(&said)?),
            None => None,
        },
    })
}

/// What chat `chat`'s branch of its own changed against the branch it was cut from: none where
/// it works in no branch of its own, or anything of it cannot be masked.
fn changes(held: &Held, chat: u32) -> Option<PhoneRead> {
    let cwd = held.chats().chat_at(chat)?.cwd?;
    let place = purlis_core::files::turns::place_of(held.root(), &cwd)?;
    let piece = Some(place.piece?);
    let branch = || crate::piecefiles::branch(&place.ws, &place.repo, &piece);
    let status = crate::piecefiles::status_of(held.root(), branch()).ok()?;
    let mut left = MOST_TEXT_BYTES;
    let mut files = Vec::new();
    for change in status.changes.into_iter().take(MOST_FILES) {
        let changed =
            crate::piecefiles::what_changed_of(held.root(), branch(), &change.path).ok()?;
        let diff = match changed.diff {
            FileDiff::Text { base, head, hunks } => {
                let bytes = base.len() + head.len();
                if bytes > left {
                    PhoneDiff::TooLarge {
                        bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
                    }
                } else {
                    left -= bytes;
                    PhoneDiff::Text {
                        base: forphone::masked_for_a_phone(&base)?,
                        head: forphone::masked_for_a_phone(&head)?,
                        hunks: hunks
                            .into_iter()
                            .map(|hunk| PhoneHunk {
                                old_start: hunk.old_start,
                                old_lines: hunk.old_lines,
                                new_start: hunk.new_start,
                                new_lines: hunk.new_lines,
                            })
                            .collect(),
                    }
                }
            }
            FileDiff::Binary => PhoneDiff::Binary,
            FileDiff::TooLarge { bytes } => PhoneDiff::TooLarge { bytes },
        };
        files.push(PhoneFileChanged {
            path: forphone::masked_for_a_phone(&change.path)?,
            mark: mark_word(change.mark).to_owned(),
            from: match change.from {
                Some(from) => Some(forphone::masked_for_a_phone(&from)?),
                None => None,
            },
            diff,
        });
    }
    Some(PhoneRead::Changes {
        base: status.base.unwrap_or_default(),
        files,
    })
}

fn mark_word(mark: ChangeMark) -> &'static str {
    match mark {
        ChangeMark::Changed => "changed",
        ChangeMark::Added => "added",
        ChangeMark::Deleted => "deleted",
        ChangeMark::Renamed => "renamed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_said_is_shown_trimmed_and_cut_where_it_is_long() {
        assert_eq!(
            first_line_masked("\n  All tests pass.  \nThen more.").as_deref(),
            Some("All tests pass.")
        );
        let long = "é".repeat(150);
        let shown = first_line_masked(&long).expect("plain words are shown");
        assert!(shown.ends_with('…'), "{shown}");
        assert!(shown.len() <= MOST_SAYS_BYTES + '…'.len_utf8(), "{shown}");
    }

    #[test]
    fn a_first_line_that_cannot_be_masked_is_not_shown() {
        assert_eq!(first_line_masked("done\u{1b}[0m"), None);
    }
}
