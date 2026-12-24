// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dropped send waits for the link, keeps its base and tries again** (#9347, D8 of the
//! code-to-runners design): what each way a send of code can fail does to it, and the loop that
//! follows that table. The bundle is the caller's, so a try never snapshots again.
//!
//! | Why it did not land | Counts as a try | What happens |
//! |---|---|---|
//! | `not_linked` | no | waits for the link |
//! | `not_answered`, a stall, a broken stream, `came_short` | yes | waits, sends again |
//! | the link went after every byte had | no | asks what the runner holds, never sends again |
//! | `busy`, `wrong_offset` | no | waits, sends again |
//! | anything else (`missing_base` among them) | | ends the send |

use std::time::{Duration, Instant};

use purlis_session_protocol::session::{self, CodeRef};
use purlis_session_protocol::steps::Cause;

use crate::hostedsessions::NotSent;

/// How long a send waits between one look at the link, or at what the runner holds, and the
/// next.
pub(crate) const LOOKS_AGAIN_EVERY: Duration = Duration::from_millis(200);

/// What a send's waiting ended with.
pub(crate) enum Back {
    /// The link is up.
    Up,
    /// The send's time ran out, the person cancelled, or the link will not come back.
    No,
}

/// The link a send goes over, as its tries read it.
pub(crate) trait Over {
    fn now(&self) -> Instant;
    /// Pauses, then waits until the link to the runner is up, at most until `until`.
    fn link_back(&self, until: Instant) -> Back;
    /// Whether the runner's connector says it stopped: asked before any wait.
    fn runner_stopped(&self) -> bool;
    /// What the runner holds, where it says.
    fn held(&self) -> Result<Vec<CodeRef>, String>;
    /// Waits one look's time.
    fn pause(&self);
}

/// **What one send has left**, shared by every try of it, the one made whole after a
/// `missing_base` among them.
pub(crate) struct Budget {
    most: u32,
    used: u32,
    until: Instant,
}

impl Budget {
    /// At most `most` tries, all of them, waits included, within `within` of `now`.
    pub(crate) fn new(most: u32, now: Instant, within: Duration) -> Budget {
        Budget {
            most,
            used: 0,
            until: now + within,
        }
    }

    /// Whether its time has run out at `now`.
    pub(crate) fn is_spent(&self, now: Instant) -> bool {
        now >= self.until
    }
}

/// What a failure does to its send: the design's §3.1.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// Every byte went and then the link did: the runner may have taken it.
    Reached,
    /// Tried again, counted against `codeTries` or not.
    Again { counts: bool },
    /// The send ends here.
    Ends,
}

pub(crate) fn row(not_sent: &NotSent) -> Row {
    if not_sent.cancelled {
        return Row::Ends;
    }
    let code = not_sent.code.as_str();
    let dropped = code == session::NOT_ANSWERED || not_sent.cause == Some(Cause::Ended);
    if not_sent.reached || (not_sent.went && dropped) {
        return Row::Reached;
    }
    if [session::NOT_LINKED, session::BUSY, session::WRONG_OFFSET].contains(&code) {
        return Row::Again { counts: false };
    }
    if dropped || code == session::CAME_SHORT || not_sent.cause == Some(Cause::Stalled) {
        return Row::Again { counts: true };
    }
    Row::Ends
}

/// Whether the runner's `held` names every one of `sent`.
fn names(held: &[CodeRef], sent: &[CodeRef]) -> bool {
    sent.iter()
        .all(|one| held.iter().any(|held| held.oid == one.oid))
}

/// **Sends with `once` until it lands, its row ends it, or `budget` runs out.** `once` is told
/// how long the send has left. `sent` names what the send carries, which is how one whose link
/// went after its last byte is known to have landed, waiting at most `answer_wait` for it;
/// `None` for a send the runner names nothing of, which is then never sent again.
pub(crate) fn tries<T>(
    over: &impl Over,
    budget: &mut Budget,
    sent: Option<&[CodeRef]>,
    answer_wait: Duration,
    landed: impl Fn(Vec<CodeRef>) -> T,
    mut once: impl FnMut(Duration) -> Result<T, NotSent>,
) -> Result<T, NotSent> {
    loop {
        let mut failed = match once(budget.until.saturating_duration_since(over.now())) {
            Ok(answer) => return Ok(answer),
            Err(failed) => failed,
        };
        // A runner that stopped makes any of these ends but the person's Cancel, and no wait
        // brings it back: asked first, once.
        let mut stopped = !failed.cancelled && over.runner_stopped();
        let counts = match row(&failed) {
            Row::Ends => return Err(failed),
            Row::Reached => {
                failed.reached = true;
                let Some(sent) = sent else {
                    return Err(failed);
                };
                if stopped || matches!(over.link_back(budget.until), Back::No) {
                    return Err(failed);
                }
                let until = budget.until.min(over.now() + answer_wait);
                loop {
                    if let Ok(held) = over.held()
                        && names(&held, sent)
                    {
                        return Ok(landed(held));
                    }
                    if over.now() >= until {
                        return Err(failed);
                    }
                    over.pause();
                }
            }
            Row::Again { counts } => counts,
        };
        budget.used += u32::from(counts);
        // Before the next try: the link up, and the runner answering over it. A runner that
        // does not say what it holds is never sent the code whole, and counts as a try.
        loop {
            if budget.used >= budget.most
                || over.now() >= budget.until
                || stopped
                || matches!(over.link_back(budget.until), Back::No)
            {
                return Err(failed);
            }
            if sent.is_none() || over.held().is_ok() {
                break;
            }
            budget.used += 1;
            stopped = over.runner_stopped();
        }
    }
}

#[cfg(test)]
#[path = "tries/tests.rs"]
mod tests;
