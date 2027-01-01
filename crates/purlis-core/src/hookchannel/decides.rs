// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a held project's hook channel asks its decider** (#10617): a chat's question before a
//! window is asked it, and each line heard, whoever else hears it.

use super::{KeptBoard, TheDecider};
use crate::hookwire::Output;
use crate::hookwire::relay::{Decides, Decision, Heard};

/// The board the channel keeps, and whether the asker still waits, as a decider reads them.
struct Asking<'a> {
    board: &'a KeptBoard,
    connection: u64,
    still_waits: &'a dyn Fn() -> bool,
}

impl purlis_host::Asking for Asking<'_> {
    fn board(&self) -> serde_json::Value {
        serde_json::to_value(self.board.board().kept()).unwrap_or_default()
    }

    fn connection(&self) -> u64 {
        self.connection
    }

    fn still_waits(&self) -> bool {
        (self.still_waits)()
    }
}

/// What asks `decider`, once there is one, over `board`.
pub(super) fn asked_of(decider: TheDecider, board: KeptBoard) -> Decides {
    Box::new(move |ask, connection, still_waits| {
        let decider = decider.get()?;
        let ask = serde_json::to_value(ask).ok()?;
        let asking = Asking {
            board: &board,
            connection,
            still_waits,
        };
        match decider.decide(&ask, &asking) {
            purlis_host::Decided::Answered(answer) => {
                serde_json::from_value(answer).ok().map(Decision::Answered)
            }
            purlis_host::Decided::WithNoWindow(answer) => serde_json::from_value(answer)
                .ok()
                .map(Decision::WithNoWindow),
            purlis_host::Decided::KeptHere(since) => Some(Decision::KeptHere(since)),
            purlis_host::Decided::NotMine => None,
        }
    })
}

/// Tells `decider` of chat `chat`'s line `heard`: a report, or a command it ran, moves what it
/// holds. The board has not moved by it yet: that is told once it has
/// ([`KeptBoard::moved_tells`], or the window's word that it made the move).
pub(super) fn heard(decider: &dyn purlis_host::Decider, chat: u32, heard: &Heard) {
    let report = matches!(heard, Heard::Report(_));
    let ran = matches!(heard, Heard::Output(out) if matches!(out.turn_output, Output::Ran { .. }));
    if !report && !ran {
        return;
    }
    if let Ok(line) = serde_json::to_value(heard) {
        decider.heard(chat, &line);
    }
}
