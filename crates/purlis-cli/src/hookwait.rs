// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How long a reporting hook waits on the app, all told** (#10297).
//!
//! `sessionstart` and `userpromptsubmit` ask the app several things, one after another, and each
//! ask has a wait of its own. With an app that is there and slow those waits added up to more
//! than the harness gives the hook, which then discards everything the hook had to say, what it
//! had read off disk included. So the asks of one hook share [`THE_ASKS_TAKE_AT_MOST`]: once it
//! is spent the rest are not made, and the hook answers with what it has.
//!
//! Only the time spent waiting counts, never the hook's own work between two asks. A hook is a
//! process of its own, so what is left is the process's.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The longest the asks one reporting hook makes of the app hold it, together.
pub(crate) const THE_ASKS_TAKE_AT_MOST: Duration = Duration::from_millis(2_500);

/// What is left of [`THE_ASKS_TAKE_AT_MOST`] in this process.
static LEFT: Mutex<Duration> = Mutex::new(THE_ASKS_TAKE_AT_MOST);

/// What came of an ask.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Waited<T> {
    Answered(T),
    /// The ask was made and the time ran out on it: the app may still do what it was asked.
    OutOfTime,
    /// The time was spent already, so the app was asked nothing.
    NotAsked,
}

impl<T> Waited<T> {
    pub(crate) fn answer(self) -> Option<T> {
        match self {
            Self::Answered(answer) => Some(answer),
            Self::OutOfTime | Self::NotAsked => None,
        }
    }
}

/// Makes `ask`, within what this hook's asks have left.
pub(crate) fn asked<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> Waited<T> {
    asked_by(move |_| ask())
}

/// [`asked`], for an ask that must know when this hook stops waiting for it: one the app acts on
/// by answering.
pub(crate) fn asked_by<T: Send + 'static>(
    ask: impl FnOnce(Instant) -> T + Send + 'static,
) -> Waited<T> {
    asked_out_of(
        &mut LEFT.lock().unwrap_or_else(PoisonError::into_inner),
        ask,
    )
}

fn asked_out_of<T: Send + 'static>(
    left: &mut Duration,
    ask: impl FnOnce(Instant) -> T + Send + 'static,
) -> Waited<T> {
    if left.is_zero() {
        return Waited::NotAsked;
    }
    let began = Instant::now();
    let until = began + *left;
    let answer = bounded(*left, move || ask(until));
    *left = left.saturating_sub(began.elapsed());
    answer.map_or(Waited::OutOfTime, Waited::Answered)
}

/// `act`, or `None` once `limit` has passed without it finishing.
///
/// On a thread of its own, because an ask is several waits (the connection, who is asking, the
/// answer) and each has only its own bound. The thread is let go: the process is about to end.
pub(crate) fn bounded<T: Send + 'static>(
    limit: Duration,
    act: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("purlis-hook-ask".into())
        .spawn(move || {
            let _ = done.send(act());
        })
        .ok()?;
    finished.recv_timeout(limit).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never_answers(_until: Instant) {
        std::thread::sleep(Duration::from_secs(3600));
    }

    #[test]
    fn an_ask_that_is_never_answered_leaves_no_time_for_the_next() {
        let mut left = Duration::from_millis(20);
        assert_eq!(asked_out_of(&mut left, never_answers), Waited::OutOfTime);
        let (asks, asked) = std::sync::mpsc::channel();
        let next = asked_out_of(&mut left, move |_| asks.send(()));
        assert!(matches!(next, Waited::NotAsked));
        assert!(asked.recv().is_err(), "the app was asked nothing more");
    }

    #[test]
    fn an_ask_answered_at_once_leaves_the_next_its_time() {
        let mut left = Duration::from_secs(60);
        assert_eq!(asked_out_of(&mut left, |_| 1), Waited::Answered(1));
        assert_eq!(asked_out_of(&mut left, |_| 2), Waited::Answered(2));
    }

    /// Every hook that is not a guard ends by itself, with an app that never answers, before its
    /// harness would end it. A guard has its own budget (`guard::budget_tests`).
    #[cfg(unix)]
    #[test]
    fn every_reporting_hook_ends_inside_its_harness_timeout() {
        use crate::dispatch::{A_TAKE_TAKES_AT_MOST, AN_ACKNOWLEDGEMENT_TAKES_AT_MOST};
        use purlis_core::extension::briefing::Bounds;
        use purlis_core::harness::codex;
        use purlis_core::hookwire::{A_REPORT_IS_DELIVERED_WITHIN, A_REPORTING_HOOK_TELLS_WITHIN};
        // What a start is told of others: the extensions, the asks, and the take of its reports.
        let of_others = THE_ASKS_TAKE_AT_MOST + Bounds::SESSION_START.total + A_TAKE_TAKES_AT_MOST;
        let held = |name: &str, waits: Duration, timeout: u64| {
            let longest = crate::PAYLOAD_DEADLINE + waits;
            let harness = Duration::from_secs(timeout);
            assert!(longest < harness, "{name}: {longest:?} of {harness:?}");
        };
        for hook in purlis_core::hookreg::HANDLERS
            .iter()
            .filter(|hook| !hook.guards_a_call())
        {
            let waits = match hook.name {
                "sessionstart" => of_others + A_REPORT_IS_DELIVERED_WITHIN,
                "userpromptsubmit" => {
                    THE_ASKS_TAKE_AT_MOST
                        + AN_ACKNOWLEDGEMENT_TAKES_AT_MOST
                        + 2 * A_TAKE_TAKES_AT_MOST
                        + A_REPORT_IS_DELIVERED_WITHIN
                }
                _ if hook.event == "PostToolUseFailure" => {
                    crate::hooks::HOLDING_A_FAILURE_TAKES_AT_MOST + A_REPORTING_HOOK_TELLS_WITHIN
                }
                _ => A_REPORTING_HOOK_TELLS_WITHIN,
            };
            held(hook.name, waits, u64::from(hook.timeout));
        }
        // Codex hears a start in parts, each a hook of its own; this one asks what a whole start
        // asks of others.
        held(codex::QUOTED_WORD, of_others, codex::PART_HOOK_TIMEOUT);
    }
}
