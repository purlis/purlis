// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The triggers of phase 1** (R-081, V2 part; design §3.3's table): the project opening, who
//! is open being known, the startup resolution landing and the timer, shown and hidden. Each
//! row, on a schedule of its own: the scope its `Pending` reads, the delay from being told (or,
//! for the timer, from the schedule's start) to being due, and whether the forge is asked.

use purlis_core::sweep::{Freshness, Limits, Schedule, Scope, Timestamp, Trigger};

use super::{at, every, folders};

/// One row of the table.
struct Row {
    name: &'static str,
    /// Whether a window shows the project.
    shown: bool,
    /// What is told, if anything: the timer is the schedule's own.
    told: Option<(Trigger, Scope)>,
    scope: Scope,
    trigger: Trigger,
    /// Milliseconds from the start to the due.
    delay_ms: u64,
    forge: Freshness,
}

const THIRTY_MINUTES_MS: u64 = 30 * 60 * 1_000;

#[test]
fn each_open_and_timer_trigger_yields_its_scope_delay_and_forge() {
    let answered = folders(&[("alpha", "api", "one"), ("beta", "site", "two")]);
    let rows = [
        Row {
            name: "the project opening",
            shown: true,
            told: Some((Trigger::ProjectOpened, every(&["alpha", "beta"]))),
            scope: every(&["alpha", "beta"]),
            trigger: Trigger::ProjectOpened,
            delay_ms: 0,
            forge: Freshness::CacheOnly,
        },
        Row {
            name: "who is open is now known",
            shown: false,
            told: Some((Trigger::ProjectOpened, every(&["alpha", "beta"]))),
            scope: every(&["alpha", "beta"]),
            trigger: Trigger::ProjectOpened,
            delay_ms: 0,
            forge: Freshness::CacheOnly,
        },
        Row {
            name: "the startup resolution landing",
            shown: true,
            told: Some((Trigger::ProjectOpened, answered.clone())),
            scope: answered,
            trigger: Trigger::ProjectOpened,
            delay_ms: 0,
            forge: Freshness::CacheOnly,
        },
        Row {
            name: "the timer, shown",
            shown: true,
            told: None,
            scope: every(&["alpha", "beta"]),
            trigger: Trigger::Timer,
            delay_ms: THIRTY_MINUTES_MS,
            forge: Freshness::Fresh,
        },
        Row {
            name: "the timer, hidden",
            shown: false,
            told: None,
            scope: every(&["alpha", "beta"]),
            trigger: Trigger::Timer,
            delay_ms: THIRTY_MINUTES_MS,
            forge: Freshness::CacheOnly,
        },
    ];
    for row in rows {
        let start = at(5_000);
        let mut schedule = Schedule::new(
            Limits::default(),
            vec!["alpha".to_owned(), "beta".to_owned()],
            start,
        );
        schedule.shown(row.shown);
        if let Some((trigger, scope)) = row.told {
            schedule.told(trigger, scope, start);
        }
        let due_at: Timestamp = at(5_000 + row.delay_ms);
        assert_eq!(
            schedule.next_due(start),
            Some(due_at),
            "{}: when it is due",
            row.name
        );
        if row.delay_ms > 0 {
            assert_eq!(
                schedule.due(at(5_000 + row.delay_ms - 1)),
                None,
                "{}: not due a millisecond early",
                row.name
            );
        }
        let pending = schedule
            .due(due_at)
            .unwrap_or_else(|| panic!("{}: due", row.name));
        assert_eq!(pending.trigger, row.trigger, "{}: its trigger", row.name);
        assert_eq!(pending.scope, row.scope, "{}: its scope", row.name);
        assert_eq!(
            pending.forge, row.forge,
            "{}: whether the forge is asked",
            row.name
        );
    }
}
