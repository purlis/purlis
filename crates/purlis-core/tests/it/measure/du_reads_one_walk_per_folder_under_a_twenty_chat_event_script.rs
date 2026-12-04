// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`du` reads one walk per dirty folder under a 20-chat event script** (R-544's later part,
//! design §12): 20 chats in 5 of 10 folders, each ending tool calls and then itself over a
//! minute, as a busy afternoon does. Once the folders are quiet, each of the 5 is walked exactly
//! once more than the launch pass did, and the 5 nobody worked in are not walked again.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::worker::{Cause, Shown};

use super::{Recorded, SECOND, advance_to_its_due, folder, project, readings, then_idle, worker};

const PIECES: [&str; 10] = ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9"];

#[test]
fn du_reads_one_walk_per_folder_under_a_twenty_chat_event_script() {
    let p = project(&PIECES);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::default());
    let shown = Shown::new();
    let worker = worker(&p.plane, &clock, &measure, &shown, Carried::default(), None);
    then_idle(&clock, || worker.set_view_open(true));
    then_idle(&clock, || worker.swept(&readings(&PIECES), &[]));
    for piece in PIECES {
        assert_eq!(
            measure.walks_of(&p.plane, piece),
            1,
            "{piece}: the launch pass"
        );
    }

    // Chat n works in folder n % 5: three tool calls end, then the chat, one event a second.
    for second in 0..60 {
        let chat = second % 20;
        let cause = if second / 20 < 2 {
            Cause::ToolCallEnded
        } else {
            Cause::ChatEnded
        };
        then_idle(&clock, || {
            worker.dirtied(folder(PIECES[chat % 5]), cause);
        });
        clock.advance(SECOND);
    }
    // Folder n's last mark is at second 55 + n, so it is due 30 s later, at 85 + n. At 84 none
    // is due, so the worker, waiting for 85, cannot have walked one whatever it is doing: a bare
    // advance is safe here, and `then_idle` would wait for ever, since no wait ends.
    clock.advance(24 * SECOND);
    for piece in &PIECES[..5] {
        assert_eq!(
            measure.walks_of(&p.plane, piece),
            1,
            "{piece}: not yet quiet"
        );
    }
    // Each second from 85 to 89 ends the worker's wait and makes one more folder due.
    for (n, due) in PIECES[..5].iter().enumerate() {
        advance_to_its_due(&clock, SECOND);
        assert_eq!(
            measure.walks_of(&p.plane, due),
            2,
            "{due}: walked once it is quiet"
        );
        for piece in &PIECES[n + 1..5] {
            assert_eq!(
                measure.walks_of(&p.plane, piece),
                1,
                "{piece}: not yet quiet when {due} is due"
            );
        }
    }

    for piece in &PIECES[..5] {
        assert_eq!(
            measure.walks_of(&p.plane, piece),
            2,
            "{piece}: one walk more"
        );
    }
    for piece in &PIECES[5..] {
        assert_eq!(
            measure.walks_of(&p.plane, piece),
            1,
            "{piece}: nobody worked in it"
        );
    }
    assert_eq!(
        measure.walked().len(),
        15,
        "10 at launch and 5 after the script"
    );
}
