// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A permission ask as a client is shown it, and what each client may answer** (#9756, #10619):
//! one line with every known value masked, in words that draw as they read, the choices it
//! offers, and which of them only the window gives.
//!
//! **Written once.** A project's home shows its own chats' asks with it, a window there or not
//! (`crate::hookchannel`), and the window a runner's chats' asks, which are its own to give. No
//! ask is given to a session host unmasked.
//!
//! **It fails closed.** An ask of a chat that may repeat a value the masks do not know is a mask
//! alone, its choices in purlis's own words, and its Allow only the window's.

use std::time::Instant;

use purlis_session_protocol::asks::{AnswerToCarry, AskChoice, AskOutcome, AskShown};
use purlis_session_protocol::auth::Scope;

use crate::harness::asks::{Admitted, Answerer, HumanScope, Raised};
use crate::harness::hooked::HookAsks;
use crate::harness::model::{Action, Ask, Choice, ChoiceKind, ChoiceScope, Risk, Summary};
use crate::secrets::{forphone, seen};

/// **What an ask says, drawn safely** (#1688, I-1): one line, every credential shape masked, and
/// every character that draws as nothing (one that turns the text around, or hides what
/// follows) written out as its escape, so a folder's or a chat's name cannot make the line read
/// as something else, in the Inbox or on a pane.
pub fn said_inertly(says: &str) -> String {
    Summary::of(&crate::dispatchgrant::inert(says))
        .as_str()
        .to_owned()
}

/// **What `ask` asks, in one line**: its summary, or what it would do where it has none.
pub fn says(ask: &Ask) -> String {
    let said = ask.summary.as_str();
    if !said.is_empty() {
        return said_inertly(said);
    }
    said_inertly(&match &ask.action {
        Action::Command { line } => format!("Run {line}"),
        Action::Edit { path } => format!("Change {path}"),
        Action::Tool { name, .. } => format!("Use {name}"),
        Action::Elicit { .. } => "Asks you for values".to_owned(),
        Action::Question { .. } => "Asks you a question".to_owned(),
        Action::Unsaid => "Asks for your permission".to_owned(),
    })
}

/// How far up who-asked-whom a chain is followed: far past any depth a dispatch is allowed.
const MOST_CHAIN: usize = 64;

/// **Who is asking, as a chain of names** (I-9): the session first, chat `session` last, by
/// `asker_of`, the app's own record of who asked whom, and `name_of`. A link that loops ends it.
pub fn chain(
    session: u32,
    name_of: &dyn Fn(u32) -> Option<String>,
    asker_of: &dyn Fn(u32) -> Option<u32>,
) -> Vec<String> {
    let named = |chat: u32| {
        name_of(chat).map_or_else(
            || format!("chat {chat}"),
            |name| crate::dispatchgrant::inert(&name),
        )
    };
    let mut names = vec![named(session)];
    let mut seen = vec![session];
    let mut at = session;
    for _ in 0..MOST_CHAIN {
        match asker_of(at) {
            Some(asker) if !seen.contains(&asker) => {
                seen.push(asker);
                names.push(named(asker));
                at = asker;
            }
            _ => break,
        }
    }
    names.reverse();
    names
}

/// The scope `by` names: its word, which for a phone has the phone's device id behind it.
pub fn scope_of(by: &str) -> Option<Scope> {
    match by.split_once(':') {
        Some((word, _)) => Scope::from_word(word).filter(|scope| *scope == Scope::Phone),
        None => Scope::from_word(by),
    }
}

/// Who answers, for an answer the host took from a client of the scope `by`.
pub fn answerer(by: &str) -> Option<Answerer> {
    Answerer::admitted(match scope_of(by)? {
        Scope::LocalUi => Admitted::LocalUi,
        Scope::Approval => Admitted::Approval,
        Scope::Phone => Admitted::Phone,
        _ => return None,
    })
}

/// **Every permission ask `hooks` holds, as a client is shown it**: those that wait on their
/// hook, and those whose wait ended, which an answer still reaches. `chain` says who asks, for
/// the chat that does ([`chain`]). An ask of a chat that is `unknown`, one that may
/// repeat what the masks do not know (the window's `may_have_drawn_what_is_not_known`), is a
/// mask with its choices in purlis's own words.
pub fn shown(
    hooks: &HookAsks,
    now: Instant,
    chain: &dyn Fn(u32) -> Vec<String>,
    unknown: &dyn Fn(u32) -> bool,
) -> Vec<AskShown> {
    let waiting = hooks
        .pending(now)
        .into_iter()
        .filter_map(|raised| one(raised, false, chain, unknown));
    let lapsed = hooks
        .lapsed(now)
        .into_iter()
        .filter_map(|lapsed| one(lapsed.raised, true, chain, unknown));
    waiting.chain(lapsed).collect()
}

/// **Whether the window carries out `answer`**, read from the ask as it holds it and never from
/// what the host says: one that did not come from the window itself is only what a client other
/// than the window is offered ([`in_the_window`]), with the chats that are `unknown` as [`shown`]
/// has them.
pub fn may_carry(
    hooks: &HookAsks,
    now: Instant,
    answer: &AnswerToCarry,
    unknown: &dyn Fn(u32) -> bool,
) -> Result<(), AskOutcome> {
    if Scope::from_word(&answer.by) == Some(Scope::LocalUi) {
        return Ok(());
    }
    let raised = hooks
        .pending(now)
        .into_iter()
        .chain(hooks.lapsed(now).into_iter().map(|lapsed| lapsed.raised))
        .find(|raised| raised.id.to_string() == answer.ask)
        .ok_or_else(|| over(hooks, answer))?;
    let whole = shown_whole(&raised) && !is_of(&raised, unknown);
    let from_a_phone = scope_of(&answer.by) == Some(Scope::Phone);
    let given_here_alone = raised
        .ask
        .options
        .iter()
        .find(|option| option.id == answer.answer)
        .is_none_or(|option| {
            // Of an ask that elicits a secret, a phone gives a deny alone (ADR 0136 §6).
            let secret =
                raised.ask.elicits_secret && !(from_a_phone && option.kind != ChoiceKind::Allow);
            secret || in_the_window(option, whole)
        });
    if given_here_alone {
        return Err(AskOutcome::Refused {
            why: "this answer is given in purlis's window only".to_owned(),
        });
    }
    Ok(())
}

/// **What `answer` comes to where its ask waits no more**: who answered it first, where somebody
/// did, or that it is gone.
pub fn over(hooks: &HookAsks, answer: &AnswerToCarry) -> AskOutcome {
    let first = answer
        .ask
        .parse()
        .ok()
        .and_then(|id| hooks.answered_by(&answer.chat.to_string(), &id));
    let Some(first) = first else {
        return AskOutcome::Gone {};
    };
    let scope = match first.scope() {
        HumanScope::LocalUi => Scope::LocalUi,
        HumanScope::Approval => Scope::Approval,
        HumanScope::Phone => Scope::Phone,
    };
    AskOutcome::AnsweredElsewhere {
        by: scope.word().to_owned(),
    }
}

/// Whether `raised` is an ask of a chat that is `unknown`.
fn is_of(raised: &Raised, unknown: &dyn Fn(u32) -> bool) -> bool {
    raised.chat.parse::<u32>().is_ok_and(unknown)
}

/// `raised` as a client is shown it. Whether its chat is `unknown` is asked again once it is masked, as the masks
/// may have changed since.
fn one(
    raised: Raised,
    timed_out: bool,
    chain: &dyn Fn(u32) -> Vec<String>,
    unknown: &dyn Fn(u32) -> bool,
) -> Option<AskShown> {
    if !is_of(&raised, unknown) {
        let shown = as_shown(raised.clone(), timed_out, chain, false);
        if !is_of(&raised, unknown) {
            return shown;
        }
    }
    as_shown(raised, timed_out, chain, true)
}

fn as_shown(
    raised: Raised,
    timed_out: bool,
    chain: &dyn Fn(u32) -> Vec<String>,
    unknown: bool,
) -> Option<AskShown> {
    let whole = shown_whole(&raised) && !unknown;
    let ask = raised.id.to_string();
    let (action, whole_text) = (raised.ask.action.said(), raised.ask.summed_up());
    // When it was raised is in its id, so it is the same each time the ask is given.
    let since = crate::eventlog::written_at_ms(&ask).map(|at| at / 1000);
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
            label: if unknown {
                label_of_its_kind(option).to_owned()
            } else {
                label_for_a_client(option, &action)
            },
            allows: option.kind == ChoiceKind::Allow,
            in_the_window: in_the_window(option, whole),
        })
        .collect();
    let chat = raised.chat.parse().ok()?;
    let line = says(&raised.ask);
    Some(AskShown {
        ask,
        chat,
        chain: chain(chat)
            .iter()
            .map(|name| masked_for_a_client(&said_inertly(name), name))
            .collect(),
        says: if unknown {
            forphone::MASK.to_owned()
        } else {
            masked_for_a_client(&line, &whole_text)
        },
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

/// The most of an ask's text that is looked through for a told value: an ask shows one line of it.
const LOOKED_THROUGH: usize = 8 * 1024;

/// **`line`, which an ask shows of `text`, as a client other than this window is shown it**: with
/// each value a chat told masked too ([`seen::found_for_a_phone`]).
///
/// It is a mask alone unless each told value `text` holds, as written and with its escapes read,
/// stands on `line` as it does there, and so is masked whole: one that was cut, put on one line or
/// written otherwise does not. A value this process read itself is masked in `line` already
/// ([`Summary::of`]). What this window draws is not changed.
pub fn masked_for_a_client(line: &str, text: &str) -> String {
    let read = &text[..text.floor_char_boundary(LOOKED_THROUGH)];
    let stands = |text: &str| {
        let own = seen::found_in(text);
        seen::found_for_a_phone(text).into_iter().all(|span| {
            let held = &text[span.clone()];
            own.iter()
                .any(|own| own.start <= span.start && span.end <= own.end)
                || line.matches(held).count() >= text.matches(held).count()
        })
    };
    // Of a longer text, what is read has to be all that `line` can show of it.
    let reaches = read.len() == text.len()
        || read
            .split_whitespace()
            .map(|word| word.len() + 1)
            .sum::<usize>()
            > line.len();
    let plain = crate::secretshape::unescaped(read);
    if !reaches || !stands(read) || plain.is_some_and(|plain| !stands(&plain)) {
        return forphone::MASK.to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for span in seen::found_for_a_phone(line) {
        out.push_str(&line[at..span.start]);
        out.push_str(forphone::MASK);
        at = span.end;
    }
    out.push_str(&line[at..]);
    out
}

/// The label of `option`, the harness's words, masked and drawn inertly as the ask's own line is.
/// One that was cut as it was read names what the ask would do, which `action` says whole.
fn label_for_a_client(option: &Choice, action: &str) -> String {
    let label = option.label.as_str();
    let text = if label.ends_with('…') {
        action
    } else {
        label
    };
    masked_for_a_client(&said_inertly(label), text)
}

/// What `option` does, in purlis's words and none of the harness's.
fn label_of_its_kind(option: &Choice) -> &'static str {
    match (option.kind, option.scope) {
        (ChoiceKind::Allow, ChoiceScope::Once) => "Allow",
        (ChoiceKind::Allow, ChoiceScope::Session) => "Allow for this session",
        (ChoiceKind::Allow, ChoiceScope::Always) => "Always allow",
        (ChoiceKind::Reject, ChoiceScope::Once) => "Deny",
        (ChoiceKind::Reject, ChoiceScope::Session) => "Deny for this session",
        (ChoiceKind::Reject, ChoiceScope::Always) => "Always deny",
        (ChoiceKind::Cancel, _) => "Cancel the turn",
    }
}

/// Whether the ask's one line is the whole of the command it would run, as every client is shown
/// it: not cut, put on one line, masked or escaped.
pub fn shown_whole(raised: &Raised) -> bool {
    let said = raised.ask.action.said();
    matches!(raised.ask.action, Action::Command { .. })
        && raised.ask.summary.as_str() == said
        && said_inertly(&said) == said
        && seen::found_for_a_phone(&said).is_empty()
        && masked_for_a_client(&said, &said) == said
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
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::harness::asks::Asks;
    use crate::harness::hooked::Source;

    #[test]
    fn an_ask_says_who_asks_and_each_choice_is_drawn_inertly() {
        let hooks = HookAsks::new(Arc::new(Asks::new()));
        let now = Instant::now();
        let payload = serde_json::json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "Bash",
            "tool_input": {"command": "ls"},
        });
        let mut raised = hooks
            .raise("3", Source::ClaudeCode, &payload, now)
            .expect("held")
            .raised;
        raised.ask.options[0].label = "Allow\u{202E} once\nmore".into();

        let chain = |chat: u32| vec!["plan".into(), format!("fix\u{202E} login {chat}")];
        let shown = one(raised, false, &chain, &|_| false).expect("a chat of the project");

        assert_eq!(shown.chain[0], "plan");
        assert!(shown.chain[1].ends_with("login 3"), "{:?}", shown.chain);
        for said in [&shown.chain[1], &shown.choices[0].label] {
            assert!(!said.contains(['\u{202E}', '\n']), "{said}");
        }
    }

    /// #10619: its chat is known as it is asked, and no more once the line is made.
    #[test]
    fn an_ask_is_a_mask_where_its_chat_counts_as_unknown_as_it_is_made() {
        let hooks = HookAsks::new(Arc::new(Asks::new()));
        let payload = serde_json::json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "Bash",
            "tool_input": {"command": "ls the-folder"},
        });
        let raised = hooks
            .raise("3", Source::ClaudeCode, &payload, Instant::now())
            .expect("held")
            .raised;
        let asked = std::cell::Cell::new(0);
        let unknown = |_| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };

        let shown = one(raised.clone(), false, &|_| Vec::new(), &unknown).unwrap();

        assert_eq!(shown.says, forphone::MASK);
        let known = one(raised, false, &|_| Vec::new(), &|_| false).unwrap();
        assert!(known.says.contains("the-folder"), "{}", known.says);
    }
}
