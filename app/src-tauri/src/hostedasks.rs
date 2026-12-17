// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's permission asks, held by this machine's session host** (#9756): the window gives
//! its host each ask as it shows it, for a chat on this machine and for one on a runner alike,
//! answers through it, and carries out on the chat's own hook each answer the host took.
//!
//! The window stays where an ask is held for its hook: only it knows what to mask, and the
//! hook's answer goes back through it. The host is where every client reads the ask, and where
//! the first answer wins. With a host before session protocol 1.115, or one that cannot be
//! reached, the window answers its chat's ask itself, as it did before.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::asks::{
    AnswerOnce, AnswerToCarry, AskChoice, AskOutcome, AskShown, AsksNowHeld,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::session::{self, Answer, Command};

use purlis_core::harness::asks::{Admitted, Answerer, Raised};
use purlis_core::harness::hooked::HookAsks;
use purlis_core::harness::model::{Action, Choice, ChoiceKind, ChoiceScope, Risk, Summary};

/// How long the host has to take a project's asks.
const TAKEN_WITHIN: Duration = Duration::from_secs(5);

/// How long the host has to say what an answer came to: longer than it waits for the window to
/// carry it out (30 seconds).
const ANSWERED_WITHIN: Duration = Duration::from_secs(35);

/// What the person reads where nobody knows whether their answer landed.
const NOT_KNOWN: &str = "purlis's session host did not say whether this answer reached the \
                         chat. Look at the chat before you answer again.";

/// The window's side of a project's asks: what it shows, and what carries an answer out.
pub(crate) trait AsksHere: Send + Sync {
    /// Every permission ask open in the project now, as a client is shown it: none where the
    /// project is let go of.
    fn shown(&self) -> Option<Vec<AskShown>>;

    /// Carries out the answer the host took, on the chat's own hook.
    fn carry(&self, answer: &AnswerToCarry) -> AskOutcome;
}

/// What sends the host a command for the project held there, on one link.
pub(crate) trait Host {
    /// The project's id there.
    fn project(&self) -> &str;

    /// Whether it holds asks.
    fn holds_asks(&self) -> bool;

    /// Its answer, or why not, within `within`.
    fn call(&self, command: Command, within: Duration) -> Result<Answer, session::Refusal>;
}

/// The project's asks, as the host holds them for this window.
#[derive(Default)]
pub(crate) struct AsksInTheHost {
    here: Mutex<Option<Arc<dyn AsksHere>>>,
    /// Whether the host was given any: held while a list is made and sent, so a later list is
    /// never overtaken by the one before it.
    given: Mutex<bool>,
}

impl AsksInTheHost {
    pub(crate) fn kept_by(&self, here: Arc<dyn AsksHere>) {
        *self.here.lock().unwrap_or_else(PoisonError::into_inner) = Some(here);
    }

    pub(crate) fn here(&self) -> Option<Arc<dyn AsksHere>> {
        self.here
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// **Gives the host every ask open now**, reached by `host`, which is asked for only where
    /// there is one to give or to take back. What it holds of them, or none where it holds none
    /// for this window.
    pub(crate) fn give<H: Host>(
        &self,
        host: impl FnOnce() -> Option<H>,
    ) -> Option<(H, AsksNowHeld)> {
        let here = self.here()?;
        let mut given = self.given.lock().unwrap_or_else(PoisonError::into_inner);
        let asks = here.shown()?;
        if asks.is_empty() && !*given {
            return None;
        }
        let some = !asks.is_empty();
        let host = host()?;
        if !host.holds_asks() {
            return None;
        }
        let command = Command::HoldAsks {
            project: host.project().to_owned(),
            asks,
        };
        match host.call(command, TAKEN_WITHIN) {
            Ok(Answer::AsksHeld(held)) => {
                *given = some;
                Some((host, held))
            }
            Ok(_) => None,
            Err(refused) => {
                // It may hold the list before: the next one is sent whatever it holds.
                *given = true;
                tracing::warn!(
                    "purlis: the session host did not take this project's asks: {}",
                    refused.why
                );
                None
            }
        }
    }

    /// **Answers chat `session`'s ask `ask` with `option` through the host**, as the person in
    /// this window. `None` where the host holds no such ask, so the window answers it itself.
    pub(crate) fn answer<H: Host>(
        &self,
        host: impl FnOnce() -> Option<H>,
        session: u32,
        ask: &str,
        option: &str,
    ) -> Option<Result<(), String>> {
        let (host, held) = self.give(host)?;
        let digest = held.asks.into_iter().find(|one| one.ask == ask)?.digest;
        let command = Command::Answer {
            chat: session.to_string(),
            ask: ask.to_owned(),
            answer: option.to_owned(),
            once: Some(Box::new(AnswerOnce {
                action: ulid::Ulid::generate().to_string(),
                store: held.store,
                project: host.project().to_owned(),
                digest,
                seen_at: crate::sandboxing::now_secs(),
            })),
        };
        match host.call(command, ANSWERED_WITHIN) {
            Ok(Answer::AskAnswered(answered)) => Some(said(answered.outcome)),
            // Refused before it was read as an answer: nothing was done.
            Err(refused)
                if [
                    session::UNKNOWN_COMMAND,
                    session::MALFORMED,
                    session::NOT_ALLOWED,
                    session::NO_SUCH_CHAT,
                    session::NO_SUCH_PROJECT,
                ]
                .contains(&refused.code.as_str()) =>
            {
                None
            }
            Ok(_) | Err(_) => Some(Err(NOT_KNOWN.to_owned())),
        }
    }
}

/// What the person is told of `outcome`: nothing, where their answer was taken.
fn said(outcome: AskOutcome) -> Result<(), String> {
    Err(match outcome {
        AskOutcome::Done {} | AskOutcome::KeptForTheRetry {} => return Ok(()),
        AskOutcome::AnsweredElsewhere { by } => format!(
            "This ask was answered first from {}, so your answer was not used.",
            named(&by)
        ),
        AskOutcome::Changed { .. } => {
            "What this ask shows has changed, so your answer was not used. Read it again, then \
             answer it."
                .to_owned()
        }
        AskOutcome::Gone {} => {
            "This ask is no longer waiting, so your answer was not used.".to_owned()
        }
        AskOutcome::TooOld {} => {
            "This answer was given too long ago, so it was not used. Answer the ask again."
                .to_owned()
        }
        AskOutcome::Refused { why } => why,
        AskOutcome::NotKnown {} => NOT_KNOWN.to_owned(),
    })
}

/// Where an answer by a client of the scope `by` came from, as the person is told it.
fn named(by: &str) -> &'static str {
    match Scope::from_word(by) {
        Some(Scope::LocalUi) => "a purlis window",
        Some(Scope::Approval) => "a terminal",
        _ => "another client",
    }
}

/// Who answers, for an answer the host took from a client of the scope `by`.
pub(crate) fn answerer(by: &str) -> Option<Answerer> {
    Answerer::admitted(match Scope::from_word(by)? {
        Scope::LocalUi => Admitted::LocalUi,
        Scope::Approval => Admitted::Approval,
        _ => return None,
    })
}

/// **Every permission ask `hooks` holds, as a client is shown it**: those that wait on their
/// hook, and those whose wait ended, which an answer still reaches.
pub(crate) fn shown(hooks: &HookAsks, now: std::time::Instant) -> Vec<AskShown> {
    let waiting = hooks
        .pending(now)
        .into_iter()
        .filter_map(|raised| one(raised, false));
    let lapsed = hooks
        .lapsed(now)
        .into_iter()
        .filter_map(|lapsed| one(lapsed.raised, true));
    waiting.chain(lapsed).collect()
}

fn one(raised: Raised, timed_out: bool) -> Option<AskShown> {
    let whole = shown_whole(&raised);
    let ask = raised.id.to_string();
    // When it was raised is in its id, so it is the same each time the ask is given.
    let since = purlis_core::eventlog::written_at_ms(&ask).map(|at| at / 1000);
    let ends = since
        .zip(raised.ask.deadline.duration())
        .map(|(since, within)| since.saturating_add(within.as_secs()));
    let (risk, elicits_a_secret) = (raised.ask.risk, raised.ask.elicits_secret);
    let choices = raised
        .ask
        .options
        .iter()
        .map(|option| AskChoice {
            id: option.id.clone(),
            // The harness's words, masked as the ask's own line is.
            label: Summary::of(&option.label).as_str().to_owned(),
            allows: option.kind == ChoiceKind::Allow,
            in_the_window: in_the_window(option, whole),
        })
        .collect();
    let drawn = crate::asking::permission(raised)?;
    Some(AskShown {
        ask,
        chat: drawn.session,
        chain: drawn.chain,
        says: drawn.says,
        choices,
        risk: risk_said(risk).map(str::to_owned),
        since,
        expires: ends,
        timed_out: ends.filter(|_| timed_out),
        elicits_a_secret,
    })
}

/// **Whether only the window gives `option`** (ADR 0135 §5): one that lasts past this one call,
/// and an allow of anything but a command shown `whole`.
fn in_the_window(option: &Choice, whole: bool) -> bool {
    option.scope != ChoiceScope::Once || (option.kind == ChoiceKind::Allow && !whole)
}

/// Whether the ask's one line is the whole of the command it would run: not cut, put on one
/// line, masked or escaped.
fn shown_whole(raised: &Raised) -> bool {
    let said = raised.ask.action.said();
    matches!(raised.ask.action, Action::Command { .. })
        && raised.ask.summary.as_str() == said
        && crate::asking::said_inertly(&said) == said
}

fn risk_said(risk: Risk) -> Option<&'static str> {
    match risk {
        Risk::Normal => None,
        Risk::ProtectedPush => Some("Pushes to a protected branch"),
        Risk::Delete => Some("Deletes something"),
        Risk::SecretUse => Some("Uses a secret"),
        Risk::ProductionHost => Some("Acts on a production host"),
    }
}

#[cfg(test)]
mod tests;
