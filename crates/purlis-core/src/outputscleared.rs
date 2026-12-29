// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's build outputs, cleared while disk was low** (D4.2, #8207, R-242): what a chat
//! standing in the folder is told, once, at its next turn. One clearing is one event in the event
//! log, read back as a human edit is ([`crate::humanedit`]): since the chat's last prompt. It
//! adds no store.
//!
//! **Only a clearing for low disk space is told** (R-615), since that is what the sentence says:
//! one of a folder whose commits reached its base, or the person's own, writes no event.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::eventlog::Event;
use crate::humanedit::HumanEdit;

/// The event's kind in the log.
pub const KIND: &str = "disk.outputs_cleared";

/// The sentence a chat is told, once however many clearings its folder had.
pub const SAID: &str = "purlis cleared this folder's build outputs while disk was low; the next \
                        build is a full one.";

/// One clearing, as its event's body holds it: the folder, and never a path of the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputsCleared {
    pub ws: String,
    pub repo: String,
    pub piece: String,
    /// What they held, as last measured.
    pub bytes: u64,
    /// The id of every chat that stood in the folder, each told at its next turn.
    pub chat_ids: Vec<String>,
}

impl OutputsCleared {
    /// The event's body.
    pub fn body(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// The clearing an event records; `None` for an event of any other kind.
    pub fn of(event: &Event) -> Option<Self> {
        (event.kind == KIND)
            .then(|| serde_json::from_value(event.body.clone()).ok())
            .flatten()
    }
}

/// **What chat `chat` (its id) is told of its folder since its last prompt**: each edit the
/// operator made there by hand, and whether its build outputs were cleared. One read back of
/// `logs`, since a chat's hook waits for the answer.
pub fn told_since_last_turn(logs: &Path, chat: &str) -> io::Result<(Vec<HumanEdit>, bool)> {
    let names = |ids: &[String]| ids.iter().any(|id| id == chat);
    let found = crate::humanedit::naming_since_last_turn(logs, chat, |event| {
        match (HumanEdit::of(event), OutputsCleared::of(event)) {
            (Some(edit), _) if names(&edit.chat_ids) => Some(Some(edit)),
            (_, Some(cleared)) if names(&cleared.chat_ids) => Some(None),
            _ => None,
        }
    })?;
    let cleared = found.iter().any(Option::is_none);
    Ok((found.into_iter().flatten().collect(), cleared))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eventlog::{ArgsKey, Entry, Log, Recorder};

    const CHAT: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VC";

    /// The words are the spec's.
    #[test]
    fn the_sentence_is_the_one_the_spec_gives() {
        crate::unsteered!();
        assert_eq!(
            SAID,
            "purlis cleared this folder's build outputs while disk was low; the next build is a \
             full one."
        );
    }

    #[test]
    fn a_clearing_is_told_to_the_chats_it_names_and_to_no_other() {
        crate::unsteered!();
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("events");
        let mut recorder = Recorder::new(
            Log::open(&logs, "DEVICE").unwrap(),
            ArgsKey::open(&logs).unwrap(),
        );
        let told = |chat: &str| told_since_last_turn(&logs, chat).unwrap();
        assert_eq!(told(CHAT), (Vec::new(), false), "nothing was cleared");
        let cleared = OutputsCleared {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "one".to_owned(),
            bytes: 7,
            chat_ids: vec![CHAT.to_owned()],
        };
        recorder
            .apply(Entry::Audited {
                plane: dir.path().to_owned(),
                number: None,
                kind: KIND.to_owned(),
                body: cleared.body(),
            })
            .unwrap();
        assert_eq!(told(CHAT), (Vec::new(), true));
        assert_eq!(told("01JDQ8Z2X5M3N4P6Q7R8S9T0VD"), (Vec::new(), false));
    }
}
