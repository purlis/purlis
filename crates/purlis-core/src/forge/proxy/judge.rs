// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The policy, asked of each act a forge request spans** (M75-30a, #7039; ADR 0128, amended
//! 2026-11-27, §1).
//!
//! Once a write has passed the mapping table and every structural check, the route asks the one
//! decision function ([`crate::policy::decide`]) about each [`PolicyAct`] it spans, and **one refusal
//! refuses the request**: nothing of it is sent. A refusal names the rule that decided it, by its
//! `@id`, level and owner ([`said`]).
//!
//! **Who decides.** In the app, the session host decides for the chat by what it records of it
//! ([`crate::policy::decide::for_chats_route`]), under the policy in force. A route built with no
//! judge decides as a process outside any plane does: the shipped default under `strict`
//! ([`ShippedDefault`]). Neither is ever looser than the other's shipped rules.
//!
//! **Every act is judged before any is spent.** The route asks about each act twice: first
//! foreseeing ([`Pass::Foresee`]: a Once grant that would serve is shown serving, and stays unspent),
//! then, only when every act was allowed, deciding ([`Pass::Spend`]), which spends the grants that
//! serve. A request refused for any act never uses up a grant another act would have spent. An act
//! the request names twice is judged once, and the policy is asked after every other check that
//! can refuse the request (its credential's), so nothing refuses it once a grant is spent (#8755).
//!
//! **An ask is not raised here yet**: a rule that asks the person about a forge operation refuses
//! it, and the chat is told to ask the person (#7804 and #7806 raise the ask and hold the request).

use crate::policy::decide::{self, Decision, Outcome};

use super::operations::PolicyAct;
use super::sentinel::ChatId;

/// **What the policy answered of one act**: it goes, or the chat is told why it does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    Allow,
    /// Refused, with what the chat is told.
    Refuse(String),
}

/// **Which of the route's two passes over a request's acts a decision is.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Every act, before anything is spent: a Once grant that would serve shows serving and stays
    /// unspent.
    Foresee,
    /// Every act again, once all were allowed: a Once grant that serves is spent.
    Spend,
}

/// **What decides a forge route's acts for a chat.**
pub trait ForgeJudge: Send + Sync {
    /// The policy's answer for chat `chat`'s `act`, in `pass`.
    fn judge(&self, chat: &ChatId, act: &PolicyAct, pass: Pass) -> Judged;
}

/// **The shipped default under `strict`**: a route with no session host to ask.
pub struct ShippedDefault;

impl ForgeJudge for ShippedDefault {
    fn judge(&self, _chat: &ChatId, act: &PolicyAct, _pass: Pass) -> Judged {
        judged(
            &decide::route_locally(act.rewrites, act.action, (act.kind, &act.id)),
            act,
        )
    }
}

/// **The route's answer from a decision**: an allow goes; a deny, and an ask the route cannot raise
/// yet, are refused, naming the rules that decided. A decision for a chat the host does not have
/// open (`None`) is refused too: nothing was decided, so nothing is sent.
pub fn judged(decision: &Decision, act: &PolicyAct) -> Judged {
    match decision.after_mode {
        Outcome::Allow => Judged::Allow,
        outcome => Judged::Refuse(said(outcome, decision, act)),
    }
}

/// What the chat is told of a refused act: the act, the rules that decided it (each by its `@id`,
/// level and owner), and what to do.
pub fn said(outcome: Outcome, decision: &Decision, act: &PolicyAct) -> String {
    let what = format!("`{}` on {}", act.action, act.id);
    match outcome {
        // The route raises a forge Ask to the person with the first permit-required actions,
        // M75-30d (#7806); until then an Ask is refused and says so.
        Outcome::Ask => format!(
            "purlis's policy asks the person before this chat does {what}, decided by {}. The forge \
             route does not raise that ask yet, so nothing was sent: ask the person to do it.",
            decision.rules_said()
        ),
        _ => format!(
            "purlis's policy does not let this chat do {what}, decided by {}. Nothing was sent; \
             ask the person if it is needed.",
            decision.rules_said()
        ),
    }
}

/// What the chat is told where the host could decide nothing for it (it does not have the chat
/// open): refused, never let through undecided.
pub fn undecided(act: &PolicyAct) -> Judged {
    Judged::Refuse(format!(
        "purlis could not decide `{}` on {} for this chat (the app does not have it open), so \
         nothing was sent.",
        act.action, act.id
    ))
}
