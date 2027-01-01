// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Consents and command confirmations are Blocking asks** (#6000, ADR 0121 decision 2): what
//! stops a chat, or a `purlis` command, until the person answers is listed in Asks, counted on
//! the ✋ and notified, whatever drew it before.
//!
//! - **What a project expects and this machine has not allowed** ([`sandbox_expects`]): the
//!   sandbox consent ("Allow on this machine"), without which a sandboxed chat of the project is
//!   refused what it expects. While it can be answered it is in Asks alone (R-205): its Notice
//!   draws nothing beside it, and both read the one state (`sandbox::services::awaiting`), so
//!   its answer settles it everywhere. Where policy locks it, or nothing listed can be allowed
//!   here, there is nothing to decide: it is no ask, and its Notice alone says so.
//! - **A `purlis` command's confirmation in the window** ([`confirmation`]): a pool sign-in, a
//!   profile taken off a pool, a signing check. It is answered on its row alone, with the code
//!   its command's terminal shows, and no dialog over the window (#6136); its two minutes still
//!   run in the core (`poolsignin_confirm`). It is listed under the one project it was filed
//!   under, so one confirmation is counted once.
//! - **A persona whose hosts or tools wait for an Allow on this machine** ([`persona_allows`]):
//!   its chats reach none of its hosts and run none of its tools until the person allows them,
//!   as they were shown, and a list that changed since an Allow waits again. One ask per persona,
//!   however many of its chats are refused. Its Notice (`PersonaHostsNotice.tsx`) stays and is
//!   drawn from this same ask in the window, so one answer settles both. Not now puts it away
//!   until the project is opened again, the list changes or the answers kept here are lost
//!   ([`Later`]); nothing is kept. Where those answers could not be read, its row says so first,
//!   until what waited of it then is answered (#10281).

use super::{AnswerPath, AskSource, Offered, Shown, said_in_full, said_inertly};
use crate::poolsignin_confirm::{Asks, PoolSignInAsk};
use crate::sandboxing::{ExpectedItem, GrantWhat, PersonaHosts, PersonaLineState, ProjectExpects};
use purlis_core::sandbox::persona::AnswersLost;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What the expects consent's Allow says, here and on Settings › Sandbox
/// (`ProjectExpectsNotice.tsx`).
pub const ALLOW_EXPECTS: &str = "Allow on this machine";
/// The option id of the expects consent's Allow on this machine.
pub const ALLOW: &str = "allow";
/// The option id of its Not now.
pub const NOT_NOW: &str = "not-now";
/// The option id of a command confirmation's yes.
pub const YES: &str = "yes";
/// The option id of a command confirmation's no.
pub const NO: &str = "no";

fn offered(id: &str, label: &str, allows: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        label: label.to_owned(),
        allows,
        preselected: None,
        scope: None,
        confirm: None,
    }
}

/// A row of no chat's, from `chain`, saying `says`, offering `options` on `answer`.
fn of_no_chat(
    ask: String,
    chain: &str,
    says: &str,
    options: Vec<Offered>,
    source: AskSource,
    answer: AnswerPath,
) -> Shown {
    Shown {
        session: 0,
        ask,
        says: said_inertly(says),
        options,
        source,
        chain: vec![said_inertly(chain)],
        answer,
        since: None,
        held_until: None,
        expires: None,
        blocks: None,
        timed_out: None,
        risk: None,
        writes: None,
        lines: None,
        last_message: None,
        login: None,
        fill: None,
        earlier_messages: None,
        turn: None,
        dispatch: None,
        rule: None,
        secret: None,
        run: None,
    }
}

/// How an expected item is named on the row: as an Allow would keep it.
fn named(one: &ExpectedItem) -> String {
    let kind = if one.what == GrantWhat::Socket {
        "the local socket"
    } else {
        "the system service"
    };
    format!("{kind} {}", one.named)
}

/// **The expects consent, as a Blocking ask** (#6000): what the project at hand expects and this
/// machine has not allowed, while the person is still to be asked and something listed can be
/// allowed here: Allow on this machine, Not now, answered on its row alone (R-205). None otherwise.
pub fn sandbox_expects(expects: Option<&ProjectExpects>) -> Option<Shown> {
    let expects = expects?;
    let allowable = expects.items.iter().any(|one| one.refused.is_none());
    if !expects.asked || expects.locked.is_some() || !allowable {
        return None;
    }
    let listed: Vec<String> = expects.items.iter().map(named).collect();
    let says = format!(
        "This project expects more than this machine allows: {}",
        listed.join(", ")
    );
    Some(of_no_chat(
        "sandbox-expects".to_owned(),
        "purlis",
        &says,
        vec![
            offered(ALLOW, ALLOW_EXPECTS, true),
            offered(NOT_NOW, "Not now", false),
        ],
        AskSource::SandboxExpects,
        AnswerPath::SandboxExpects {
            items: expects.items.clone(),
        },
    ))
}

/// **A command's confirmation in the window, as a Blocking ask** (#6000): its question, with the
/// code its command's terminal shows, its yes and its no, answered on its row
/// (`answer_pool_sign_in`, #6136).
/// `until` is when it is taken back as a no: the window reads the list again then.
pub fn confirmation(asked: &PoolSignInAsk, until: u32) -> Shown {
    let (command, says, yes) = match asked.asks {
        Asks::SignIn => (
            "purlis profile sign-in",
            format!(
                "Asks to sign {} in on pool {}. Its terminal shows the code {}.",
                asked.profile, asked.pool, asked.code
            ),
            "Sign in",
        ),
        Asks::TakeOff => (
            "purlis pool remove-profile",
            format!(
                "Asks to take {} off pool {}. Its terminal shows the code {}.",
                asked.profile, asked.pool, asked.code
            ),
            "Take it off",
        ),
        Asks::SigningCheck => (
            "purlis signing check",
            format!(
                "Asks to check {} in {} on {}. Its terminal shows the code {}.",
                asked.pool,
                asked.profile,
                asked.on.as_deref().unwrap_or("GitHub"),
                asked.code
            ),
            "Check it",
        ),
    };
    let mut shown = of_no_chat(
        format!("confirmation:{}", asked.id),
        command,
        &says,
        vec![offered(YES, yes, true), offered(NO, "Cancel", false)],
        AskSource::Confirmation,
        AnswerPath::Confirmation { id: asked.id },
    );
    shown.held_until = Some(until);
    // It is taken back as a no at `until`: an Expiring ask (ADR 0121 decision 5, #6006).
    shown.expires = Some(until);
    shown
}

/// **The personas the person said Not now to, in a project while it is open** (#1362's Not now,
/// as an ask): each by the digest of the list it was said to, so a list that changes asks again.
/// Held in memory with the project, as the Notice's Not now always was: nothing is kept, and
/// opening the project again asks again.
///
/// **And what waited when this machine's answers were lost** (#10281), held the same way: the
/// loss and each part of each persona not answered since. So a line or a persona listed after it,
/// and one answered since, is not said to be lost, and a loss takes back every Not now said
/// before it. A project opened after a loss takes everything that waits then as lost: what is
/// new since is not known.
#[derive(Debug, Default)]
pub struct Later {
    said: Mutex<HashMap<String, String>>,
    lost: Mutex<Option<Lost>>,
}

/// One loss of answers ([`Later`]): which, and what of it is not answered since, each a persona
/// and the digest of its hosts or of one tool line.
#[derive(Debug)]
struct Lost {
    loss: AnswersLost,
    unanswered: HashSet<(String, String)>,
}

fn locked<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Later {
    /// Not now, to `persona`'s list as it was shown, `digest`.
    pub fn say(&self, persona: &str, digest: &str) {
        locked(&self.said).insert(persona.to_owned(), digest.to_owned());
    }

    /// Whether Not now was said to `persona`'s list as it stands, `digest`.
    pub fn holds(&self, persona: &str, digest: &str) -> bool {
        locked(&self.said)
            .get(persona)
            .is_some_and(|said| said == digest)
    }

    /// Takes in every persona of the project as just read: a loss not seen before, or what was
    /// answered since the one seen. A line that only left the list stays, so that one put back
    /// is still said to be lost. None listed (its file being written, say) says nothing.
    fn follow(&self, personas: &[PersonaHosts]) {
        let Some(first) = personas.first() else {
            return;
        };
        let mut lost = locked(&self.lost);
        let Some(loss) = &first.answers_lost else {
            *lost = None;
            return;
        };
        let part = |one: &PersonaHosts, digest: &str| (one.persona.clone(), digest.to_owned());
        if let Some(seen) = lost.as_mut().filter(|seen| loss.is_still(&seen.loss)) {
            seen.loss = loss.clone();
            for one in personas {
                for digest in answered(one) {
                    seen.unanswered.remove(&part(one, digest));
                }
            }
            return;
        }
        locked(&self.said).clear();
        *lost = Some(Lost {
            loss: loss.clone(),
            unanswered: personas
                .iter()
                .flat_map(|one| waiting(one).map(move |digest| part(one, digest)))
                .collect(),
        });
    }

    /// Whether something of `one` that waits had its answer lost and none given since.
    fn lost(&self, one: &PersonaHosts) -> bool {
        locked(&self.lost).as_ref().is_some_and(|seen| {
            waiting(one).any(|digest| {
                seen.unanswered
                    .contains(&(one.persona.clone(), digest.to_owned()))
            })
        })
    }
}

/// The digest of each part of `one` that waits with no answer kept for it. Hosts that changed
/// since their Allow were answered.
fn waiting(one: &PersonaHosts) -> impl Iterator<Item = &str> {
    let changed = one.hosts_digest.as_deref().filter(|_| one.waiting);
    one.waits
        .iter()
        .flatten()
        .map(String::as_str)
        .filter(move |digest| Some(*digest) != changed)
}

/// The digest of each part of `one` the person answered as it is now: its hosts allowed, and
/// each tool line allowed or refused.
fn answered(one: &PersonaHosts) -> impl Iterator<Item = &str> {
    let hosts = one
        .hosts_digest
        .as_deref()
        .filter(|_| one.hosts_allowed == Some(true));
    let lines = one.lines.iter().flatten().filter(|line| {
        matches!(
            line.state,
            PersonaLineState::Allowed | PersonaLineState::Refused
        )
    });
    hosts
        .into_iter()
        .chain(lines.map(|line| line.digest.as_str()))
}

/// The option id of a persona's Allow.
pub const ALLOW_PERSONA: &str = "allow";

/// "a", "a and b", "a, b and c".
fn listed(items: &[String], and: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}{and}{last}", rest.join(", ")),
    }
}

/// **A persona whose hosts or tools wait for an Allow, as a Blocking ask** (ADR 0121 decision 2,
/// amended 2026-11-12): what `waitingPersonas` in `PersonaHostsNotice.tsx` draws a Notice for,
/// the same rule. Not allowed as it stands, and with hosts a chat would reach (none where policy
/// forbids persona hosts) or tools. Its Allow is the Notice's (`allow_persona_hosts`, sent the
/// digest of what the row showed); Not now is [`Later`]. Its risk is that of the first of its
/// hosts that looks like production (decision 8), so its Allow asks once more.
pub fn persona_allows(
    personas: &[PersonaHosts],
    hosts_locked: bool,
    later: &Later,
    risk: &purlis_core::askrisk::Facts,
) -> Vec<Shown> {
    later.follow(personas);
    personas
        .iter()
        .filter(|one| {
            !one.allowed
                && ((!hosts_locked && !one.reached.is_empty()) || !one.tools.is_empty())
                && !later.holds(&one.persona, &one.digest)
        })
        .map(|one| persona_allow(one, hosts_locked, later.lost(one), risk))
        .collect()
}

/// **What a persona's row opens with where its earlier answers were lost** (#10281, ADR 0067 as
/// amended 2026-12-23): why it is asked about again, and that a refusal may be among them. Fixed
/// words, with nothing in them from a chat or the project's file. It grants nothing.
const EARLIER_ANSWERS_LOST: &str = "purlis could not read your earlier answers about this \
                                    project's personas on this machine, any refusals included. ";

/// One persona's ask ([`persona_allows`]), opening with [`EARLIER_ANSWERS_LOST`] where `lost`.
/// What it says is never cut: its Allow is of every host and tool it names.
fn persona_allow(
    one: &PersonaHosts,
    hosts_locked: bool,
    lost: bool,
    risk: &purlis_core::askrisk::Facts,
) -> Shown {
    let hosts: &[String] = if hosts_locked { &[] } else { &one.reached };
    let what = match (hosts.is_empty(), one.tools.is_empty()) {
        (false, false) => "hosts and tools",
        (true, false) => "tools",
        _ => "hosts",
    };
    let who = if one.default {
        format!("chats as {}, and chats that name no persona,", one.persona)
    } else {
        format!("chats as {}", one.persona)
    };
    let lets = [
        (!hosts.is_empty()).then(|| format!("reach {}", listed(hosts, " and "))),
        (!one.tools.is_empty()).then(|| format!("run {}", listed(&one.tools, "; and "))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", and ");
    // One reason, not two: where answers were lost, that is why it waits.
    let said = if one.waiting && !lost {
        format!(
            "You allowed {}'s {what} on this machine and they have changed since, so no chat gets \
             them until you allow them again. Allowed, {who} {lets}.",
            one.persona
        )
    } else {
        format!(
            "{}'s {what} wait for your Allow on this machine: until then {who} get none of them. \
             Allowed, they {lets}.",
            one.persona
        )
    };
    let why = if lost { EARLIER_ANSWERS_LOST } else { "" };
    let allow = if one.default {
        format!(
            "Allow for {} chats and chats that name no persona",
            one.persona
        )
    } else {
        format!("Allow for {} chats", one.persona)
    };
    let mut shown = of_no_chat(
        format!("persona-allow:{}", one.persona),
        &one.persona,
        &said,
        vec![
            offered(ALLOW_PERSONA, &allow, true),
            offered(NOT_NOW, "Not now", false),
        ],
        AskSource::PersonaAllow,
        AnswerPath::PersonaAllow {
            persona: one.persona.clone(),
            digest: one.digest.clone(),
            waits: one.waits.clone().unwrap_or_default(),
        },
    );
    shown.says = said_in_full(&format!("{why}{said}"));
    shown.risk = hosts
        .iter()
        .find_map(|host| risk.of_host(host))
        .map(Into::into);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(refused: Option<&str>) -> ExpectedItem {
        ExpectedItem {
            what: GrantWhat::Service,
            target: "com.example.helper".to_owned(),
            named: "com.example.helper".to_owned(),
            says: "It is a service on this machine.".to_owned(),
            refused: refused.map(str::to_owned),
        }
    }

    fn expects(asked: bool, locked: Option<&str>, items: Vec<ExpectedItem>) -> ProjectExpects {
        ProjectExpects {
            items,
            locked: locked.map(str::to_owned),
            asked,
        }
    }

    fn ids(shown: &Shown) -> Vec<&str> {
        shown.options.iter().map(|one| one.id.as_str()).collect()
    }

    /// **#6000: a consent the person is still to give is a Blocking ask of no chat's**, answered
    /// with its Notice's own words, and sent back the items it drew.
    #[test]
    fn a_consent_still_to_give_is_an_ask_of_no_chat_with_its_notices_answers() {
        let waiting = expects(true, None, vec![item(None)]);
        let shown = sandbox_expects(Some(&waiting)).expect("it is an ask");
        assert_eq!(shown.session, 0);
        assert_eq!(shown.source, AskSource::SandboxExpects);
        assert_eq!(shown.chain, ["purlis"]);
        assert_eq!(ids(&shown), [ALLOW, NOT_NOW]);
        assert_eq!(shown.options[0].label, "Allow on this machine");
        assert!(shown.options[0].allows);
        assert!(
            shown.says.contains("the system service com.example.helper"),
            "{}",
            shown.says
        );
        assert_eq!(
            shown.answer,
            AnswerPath::SandboxExpects {
                items: waiting.items.clone()
            }
        );
    }

    /// **A decision with nothing to decide stays a Notice** (ADR 0121 decision 2): answered
    /// already, locked by policy, nothing that can be allowed here, or nothing declared.
    #[test]
    fn a_consent_answered_locked_or_with_nothing_to_allow_is_no_ask() {
        assert_eq!(sandbox_expects(None), None);
        assert_eq!(
            sandbox_expects(Some(&expects(false, None, vec![item(None)]))),
            None
        );
        assert_eq!(
            sandbox_expects(Some(&expects(true, Some("Locked by IT"), vec![item(None)]))),
            None
        );
        assert_eq!(
            sandbox_expects(Some(&expects(true, None, vec![item(Some("not here"))]))),
            None
        );
        assert_eq!(sandbox_expects(Some(&expects(true, None, vec![]))), None);
    }

    fn asked(asks: Asks) -> PoolSignInAsk {
        PoolSignInAsk {
            id: 7,
            asks,
            profile: "work".to_owned(),
            pool: "team".to_owned(),
            code: "A1B2C3".to_owned(),
            on: None,
        }
    }

    /// **#6000: a command's confirmation is a Blocking ask**, named by its command, showing its
    /// code, answered on its dialog's path, and read again when its two minutes end.
    #[test]
    fn a_commands_confirmation_is_an_ask_named_by_its_command_until_it_is_taken_back() {
        for (asks, command, yes) in [
            (Asks::SignIn, "purlis profile sign-in", "Sign in"),
            (Asks::TakeOff, "purlis pool remove-profile", "Take it off"),
            (Asks::SigningCheck, "purlis signing check", "Check it"),
        ] {
            let shown = confirmation(&asked(asks), 1_000);
            assert_eq!(shown.session, 0);
            assert_eq!(shown.source, AskSource::Confirmation);
            assert_eq!(shown.chain, [command]);
            assert_eq!(ids(&shown), [YES, NO]);
            assert_eq!(shown.options[0].label, yes);
            assert!(shown.says.contains("A1B2C3"), "{}", shown.says);
            assert_eq!(shown.answer, AnswerPath::Confirmation { id: 7 });
            assert_eq!(shown.held_until, Some(1_000));
            assert_eq!(shown.ask, "confirmation:7");
        }
    }

    /// **#6006: a confirmation is an Expiring ask**, ending when its two minutes do, while the
    /// expects consent waits for its answer and ends at no time of its own.
    #[test]
    fn a_confirmation_expires_when_it_is_taken_back_and_the_expects_consent_never_does() {
        assert_eq!(
            confirmation(&asked(Asks::SignIn), 1_000).expires,
            Some(1_000)
        );
        let consent = sandbox_expects(Some(&expects(true, None, vec![item(None)])))
            .expect("a consent to give");
        assert_eq!(consent.expires, None);
        assert_eq!(consent.blocks, None);
    }

    fn persona(name: &str, hosts: &[&str], tools: &[&str]) -> PersonaHosts {
        PersonaHosts {
            persona: name.to_owned(),
            hosts: hosts.iter().map(|one| (*one).to_owned()).collect(),
            reached: hosts.iter().map(|one| (*one).to_owned()).collect(),
            tools: tools.iter().map(|one| (*one).to_owned()).collect(),
            digest: format!("{name}-digest"),
            allowed: false,
            default: false,
            waiting: false,
            cautions: None,
            refused: None,
            hosts_allowed: None,
            hosts_digest: None,
            hosts_held: None,
            lines: None,
            waits: Some(vec![format!("{name}-line")]),
            answers_lost: None,
        }
    }

    /// **A persona whose list changed since its Allow is a Blocking ask** (ADR 0121, amended
    /// 2026-11-12): the person's report of 2026-11-12, steward's tools `changed`, waited as a
    /// Notice no one found while steward's chats were refused their tool. One ask for the
    /// persona, of no chat's, answered with its Notice's Allow and the digest it showed.
    #[test]
    fn a_persona_whose_tools_changed_since_its_allow_is_one_ask_with_its_notices_allow() {
        let mut steward = persona(
            "steward",
            &[],
            &["gh with token from vault devops as GH_TOKEN"],
        );
        steward.waiting = true;
        let asks = persona_allows(
            &[steward],
            false,
            &Later::default(),
            &purlis_core::askrisk::Facts::default(),
        );
        let [shown] = asks.as_slice() else {
            panic!("one ask for the persona: {asks:?}");
        };
        assert_eq!(shown.session, 0);
        assert_eq!(shown.ask, "persona-allow:steward");
        assert_eq!(shown.source, AskSource::PersonaAllow);
        assert_eq!(shown.chain, ["steward"]);
        assert_eq!(ids(shown), [ALLOW_PERSONA, NOT_NOW]);
        assert_eq!(shown.options[0].label, "Allow for steward chats");
        assert!(shown.options[0].allows);
        assert!(shown.says.contains("changed since"), "{}", shown.says);
        assert!(shown.says.contains("run gh with token"), "{}", shown.says);
        assert_eq!(
            shown.answer,
            AnswerPath::PersonaAllow {
                persona: "steward".to_owned(),
                digest: "steward-digest".to_owned(),
                waits: vec!["steward-line".to_owned()],
            }
        );
        assert_eq!(shown.risk, None);
    }

    /// **Allowed, nothing to allow, or put away with Not now, it is no ask**; a list that
    /// changed after its Not now asks again, and hosts a policy forbids are not asked about.
    #[test]
    fn a_persona_allowed_with_nothing_waiting_or_said_not_now_to_is_no_ask() {
        let facts = purlis_core::askrisk::Facts::default();
        let later = Later::default();
        let mut allowed = persona("scribe", &["api.example.com"], &[]);
        allowed.allowed = true;
        let empty = persona("quiet", &[], &[]);
        let hosts_only = persona("ops", &["api.example.com"], &[]);
        assert!(persona_allows(&[allowed, empty], false, &later, &facts).is_empty());
        assert!(
            persona_allows(std::slice::from_ref(&hosts_only), true, &later, &facts).is_empty(),
            "hosts a policy forbids are not asked about"
        );

        later.say("ops", "ops-digest");
        assert!(
            persona_allows(std::slice::from_ref(&hosts_only), false, &later, &facts).is_empty()
        );
        let mut changed = hosts_only.clone();
        changed.digest = "ops-digest-2".to_owned();
        assert_eq!(persona_allows(&[changed], false, &later, &facts).len(), 1);
    }

    /// **One ask per persona, however many chats wait on it**, and a production host is its
    /// risk (decision 8), so its Allow asks once more.
    #[test]
    fn each_persona_is_one_ask_and_a_production_host_is_its_risk() {
        let asks = persona_allows(
            &[
                persona("ops", &["api.example.com", "db.prod.example.com"], &[]),
                persona("steward", &[], &["kubectl"]),
            ],
            false,
            &Later::default(),
            &purlis_core::askrisk::Facts::default(),
        );
        let keys: Vec<&str> = asks.iter().map(|one| one.ask.as_str()).collect();
        assert_eq!(keys, ["persona-allow:ops", "persona-allow:steward"]);
        let risk = asks[0].risk.as_ref().expect("a production host");
        assert_eq!(risk.class, crate::asking::RiskClass::ProductionHost);
        assert!(risk.why.contains("db.prod.example.com"), "{}", risk.why);
        assert_eq!(asks[1].risk, None);
    }

    /// What a persona's row says where its earlier answers were lost (#10281).
    const LOST: &str = "purlis could not read your earlier answers about this project's personas \
                        on this machine, any refusals included. ";

    /// A project that lists devops's hosts and two of its tools, and ops's hosts.
    const COMMITTED: &str = "[sandbox]\nmode = \"on\"\n\n\
                             [sandbox.personas.devops]\nhosts = [\"10.0.0.7:6443\"]\n\
                             tools = { sentry-read = { program = \"sentry-cli\", vault = \
                             \"devops\", as = \"SENTRY_TOKEN env\", key = \"read\" }, sentry-write \
                             = { program = \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN \
                             env\", key = \"write\" } }\n\n\
                             [sandbox.personas.ops]\nhosts = [\"10.0.0.5:6443\"]\n";

    fn commit(root: &std::path::Path, text: &str) {
        std::fs::write(root.join("charter.toml"), text).expect("toml");
    }

    /// This machine's file of answers for the project at `root` no longer reads.
    fn damage(root: &std::path::Path) {
        let file = purlis_core::sandbox::local::path(root);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
        std::fs::write(file, "{ \"persona_hosts_mine\": [").expect("cut");
    }

    /// A write that answers nothing, a chat start's: it sets a file that does not read aside.
    fn set_aside(root: &std::path::Path) {
        use purlis_core::sandbox::local;
        local::count(root, local::Started::Sandboxed).expect("counted");
    }

    fn listed_as(root: &std::path::Path, name: &str) -> purlis_core::sandbox::persona::Shown {
        purlis_core::sandbox::persona::shown(root)
            .into_iter()
            .find(|one| one.persona == name)
            .expect("listed")
    }

    /// The person allows `name`'s hosts, or takes their Allow back.
    fn answer_hosts(root: &std::path::Path, name: &str, allow: bool) {
        use purlis_core::sandbox::persona;
        let one = listed_as(root, name);
        let digest = persona::digest(&one.hosts, one.default);
        persona::keep_hosts(root, &one, &digest, allow).expect("kept");
    }

    /// The person presses `press` on devops's `tool`.
    fn answer_tool(
        root: &std::path::Path,
        tool: &str,
        press: purlis_core::sandbox::persona::Press,
    ) {
        let one = listed_as(root, "devops");
        let line = one.lines.iter().find(|line| line.tool.name == tool);
        let digest = line.expect("listed").digest.clone();
        purlis_core::sandbox::persona::keep_line(root, &one, tool, &digest, press).expect("kept");
    }

    /// Each persona's row in Asks for the project at `root`, as the asks registry reads it.
    fn asks_of(root: &std::path::Path, later: &Later) -> Vec<Shown> {
        let (personas, hosts_locked) = crate::sandboxing::persona_hosts_here(root);
        let facts = purlis_core::askrisk::Facts::default();
        persona_allows(&personas, hosts_locked, later, &facts)
    }

    /// Each row of [`asks_of`]: its persona, and whether it opens with [`LOST`].
    fn rows(root: &std::path::Path, later: &Later) -> Vec<(String, bool)> {
        asks_of(root, later)
            .into_iter()
            .map(|one| (one.chain[0].clone(), one.says.starts_with(LOST)))
            .collect()
    }

    fn row(name: &str, lost: bool) -> (String, bool) {
        (name.to_owned(), lost)
    }

    /// The person says Not now to `name`'s row, as it stands.
    fn not_now(root: &std::path::Path, later: &Later, name: &str) {
        later.say(name, &listed_as(root, name).digest);
    }

    /// **#10281: a persona's row says that its earlier answers could not be read**, before a
    /// write sets their file aside and after it, until the person answers what waits of it. A
    /// list changed after that is said as changed, and a file damaged later is said again.
    #[test]
    fn a_persona_s_row_says_its_earlier_answers_were_lost_until_it_is_answered() {
        use purlis_core::sandbox::persona::Press;
        let project = tempfile::tempdir().expect("a project");
        let (root, later) = (project.path(), Later::default());
        commit(root, COMMITTED);
        assert_eq!(
            rows(root, &later),
            [row("devops", false), row("ops", false)],
            "never answered: nothing was lost"
        );
        let answer_devops = || {
            answer_hosts(root, "devops", true);
            answer_tool(root, "sentry-read", Press::Allow);
        };
        answer_hosts(root, "ops", true);
        answer_devops();
        answer_tool(root, "sentry-write", Press::Refuse);
        assert!(rows(root, &later).is_empty(), "each answered");

        damage(root);
        let both = [row("devops", true), row("ops", true)];
        assert_eq!(rows(root, &later), both, "as it was found");
        set_aside(root);
        assert_eq!(rows(root, &later), both, "once a write set it aside");

        // One persona answered, whose list then changes: it was answered since.
        answer_hosts(root, "ops", true);
        assert_eq!(rows(root, &later), [row("devops", true)]);
        commit(root, &COMMITTED.replace("10.0.0.5", "10.0.0.6"));
        assert_eq!(rows(root, &later), [row("devops", true), row("ops", false)]);
        answer_hosts(root, "ops", true);

        // One of two lines answered: the other's answer is still the one that was lost.
        answer_devops();
        assert_eq!(rows(root, &later), [row("devops", true)]);
        answer_tool(root, "sentry-write", Press::Refuse);
        assert!(rows(root, &later).is_empty(), "each answered again");

        // A line listed after that is new.
        commit(root, &COMMITTED.replace("sentry-write", "sentry-admin"));
        assert_eq!(
            rows(root, &later),
            [row("devops", false), row("ops", false)]
        );

        damage(root);
        assert_eq!(rows(root, &later), both, "said again for another file");
    }

    /// **#10281: a row that says so is still read whole before its Allow**: word for word as
    /// `PersonaAllowAsk.stories.tsx` draws it, and with every host and tool line however many.
    #[test]
    fn a_row_whose_earlier_answers_were_lost_names_every_host_and_tool_its_allow_is_of() {
        // Not read from a project: a tool is listed only where its program may be one here.
        let mut steward = persona(
            "steward",
            &[],
            &["gh with token from vault devops as GH_TOKEN env"],
        );
        steward.answers_lost = Some(AnswersLost::Unread);
        let facts = purlis_core::askrisk::Facts::default();
        let asks = persona_allows(&[steward], false, &Later::default(), &facts);
        assert_eq!(
            asks[0].says,
            "purlis could not read your earlier answers about this project's personas on this \
             machine, any refusals included. steward's tools wait for your Allow on this machine: \
             until then chats as steward get none of them. Allowed, they run gh with token from \
             vault devops as GH_TOKEN env."
        );

        let project = tempfile::tempdir().expect("a project");
        let root = project.path();
        commit(root, COMMITTED);
        damage(root);
        let devops = &asks_of(root, &Later::default())[0];
        assert!(devops.says.starts_with(LOST), "{}", devops.says);
        for granted in [
            "10.0.0.7:6443",
            "with read from vault devops as SENTRY_TOKEN env",
            "with write from vault devops as SENTRY_TOKEN env",
        ] {
            assert!(devops.says.contains(granted), "{granted}: {}", devops.says);
        }
    }

    /// **#10281: a file damaged after a Not now brings the row back**, whether the persona was
    /// answered in between or not. The write that sets that same file aside does not.
    #[test]
    fn answers_lost_after_a_not_now_bring_its_row_back_once_for_each_file() {
        let project = tempfile::tempdir().expect("a project");
        let (root, later) = (project.path(), Later::default());
        commit(
            root,
            "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.ops]\nhosts = [\"10.0.0.5:6443\"]\n",
        );
        assert_eq!(rows(root, &later), [row("ops", false)]);
        not_now(root, &later, "ops");
        assert!(rows(root, &later).is_empty(), "put away");
        answer_hosts(root, "ops", true);
        assert!(rows(root, &later).is_empty(), "answered in Settings");

        for file in ["the first", "the second"] {
            damage(root);
            assert_eq!(rows(root, &later), [row("ops", true)], "{file}");
            not_now(root, &later, "ops");
            assert!(rows(root, &later).is_empty(), "{file}, put away");
            set_aside(root);
            assert!(rows(root, &later).is_empty(), "{file}, set aside");
        }
    }

    /// **#10281: what was never answered, or was answered since, is not said to be lost**: a
    /// persona and a line listed after the loss, and hosts allowed again and taken back.
    #[test]
    fn a_new_line_and_hosts_taken_back_are_not_said_to_have_lost_answers() {
        let project = tempfile::tempdir().expect("a project");
        let (root, later) = (project.path(), Later::default());
        commit(root, COMMITTED);
        damage(root);
        set_aside(root);
        assert_eq!(rows(root, &later), [row("devops", true), row("ops", true)]);

        let more = format!("{COMMITTED}\n[sandbox.personas.scribe]\nhosts = [\"10.0.0.9:443\"]\n");
        commit(root, &more);
        let with_scribe = |ops: bool| [row("devops", true), row("ops", ops), row("scribe", false)];
        assert_eq!(rows(root, &later), with_scribe(true), "a new persona");

        answer_hosts(root, "ops", true);
        assert_eq!(
            rows(root, &later),
            [row("devops", true), row("scribe", false)]
        );
        answer_hosts(root, "ops", false);
        assert_eq!(rows(root, &later), with_scribe(false), "taken back");
        let ops_tool = more.replace(
            "hosts = [\"10.0.0.5:6443\"]\n",
            "tools = { sentry-cli = { vault = \"devops\", as = \"SENTRY_TOKEN env\", key = \"read\" } }\n",
        );
        commit(root, &ops_tool);
        assert_eq!(rows(root, &later), with_scribe(false), "a new line");

        // A line taken out and put back was never answered meanwhile.
        commit(root, "[sandbox]\nmode = \"on\"\n");
        assert!(rows(root, &later).is_empty());
        commit(root, &more);
        assert_eq!(rows(root, &later), with_scribe(false), "put back");

        // Its hosts answered since and changed, its lines not: one reason is given, not two.
        answer_hosts(root, "devops", true);
        commit(root, &more.replace("10.0.0.7", "10.0.0.8"));
        let devops = &asks_of(root, &later)[0];
        assert!(devops.says.starts_with(LOST), "{}", devops.says);
        assert!(!devops.says.contains("changed since"), "{}", devops.says);
    }
}
