// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Secret ask, answered in the window** (#5068, #5071, ADR 0109): the window's half of
//! [`purlis_core::secrets::ask`].
//!
//! A chat's brokered `secret exec` whose vault holds no value under a key it hands over waits on
//! a Secret ask (`crate::vaults::run_brokered`), listed with every other ask
//! (`crate::asking::secret_ask`). The person fills it, with a value typed into the ask's masked
//! field, or chooses Not now ([`answer_secret_ask`]); or it picks an entry it keeps already, which
//! the asked key comes to read as a Linked entry ([`link_secret_ask`], #5073), from the entries
//! [`secret_ask_entries`] lists vault by vault.
//!
//! - **Only the window answers.** [`answer_secret_ask`] and [`link_secret_ask`] are Tauri
//!   commands of the window's, never served on the link to `charterd`
//!   (`purlis_session_protocol::ui::WINDOW_ONLY`), and each answers as the window's own scope ([`crate::asking::the_window`]), the one that holds
//!   `AnswerASecret`. The core refuses any other answerer.
//! - **The value goes to the vault's provider and nowhere else.** It arrives as a
//!   [`crate::vaults::SecretValue`], which never prints itself, is handed to the core as a value
//!   wiped on drop, and is in no event, log or answer.
//! - **A chat whose command stopped waiting is nudged** ([`nudge`]): one line of purlis's own,
//!   naming the vault and key and never a value, sent as the person's message as the board allows
//!   (`crate::vaultroute::tell`, ADR 0064's gated send) and otherwise handed to its next turn.

use purlis_core::secrets::ask::{Answer, Answered, Named};
use purlis_core::secrets::links::{self, Target};
use purlis_core::secrets::{Ctx, Env, Zeroizing};

use crate::vaultroute::{Told, sent_as, tell};

/// **The person fills Secret ask `id`, or with no `value` says Not now** (#5068): a fill is
/// stored in the vault and every command that waits on it runs; Not now tells them it was
/// declined. Each chat that stopped waiting is nudged. A fill goes into `vault` under `key`
/// where the person chose either in place of the asked one (#5072), and the chats hear that
/// name.
#[tauri::command]
#[specta::specta]
pub async fn answer_secret_ask(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: u32,
    value: Option<crate::vaults::SecretValue>,
    vault: Option<String>,
    key: Option<String>,
    remember: Option<String>,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer("answer_secret_ask", "answering a secret ask", move || {
        secret_answered(
            &held,
            id,
            value.map(crate::vaults::SecretValue::into_value),
            Named { vault, key },
            remember.as_deref(),
        )
    })
    .await
}

/// **The person fills Secret ask `id` with an entry they keep** (#5073): the asked key becomes a
/// Linked entry reading `key` in `vault`, never a copy, and every command that waits on it runs
/// with that entry's value. The chat hears filled and the key's name, never the entry.
#[tauri::command]
#[specta::specta]
pub async fn link_secret_ask(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: u32,
    vault: String,
    key: String,
    remember: Option<String>,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "link_secret_ask",
        "linking a secret ask to an entry",
        move || {
            answered_with(
                &held,
                id,
                Answer::Link(Target { vault, key }),
                Named::as_asked(),
                remember.as_deref(),
            )
        },
    )
    .await
}

/// **What the person pressed on an ask to allow a program** (ADR 0112).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum RunGrantPress {
    /// One run of exactly this command.
    Once,
    /// This program with these variables and keys and any arguments, until the chat ends.
    Chat,
    /// As [`Self::Chat`], and write its line to the persona's tools (#5245).
    Always,
    /// Don't allow; on a notice with no program Allow, Keep blocked or Not now.
    Refuse,
    /// The vault's own Allow, on a notice with no program Allow (#5242): the persona is given the
    /// vault, as a refused vault's Allow gives it (#5160).
    AllowVault,
    /// Fill, on a notice of value fields alone (#5242).
    Fill,
}

/// **A value the person typed in a run's notice** (#5242): for one of its fields, by key. Never
/// printed, and wiped as it is dropped.
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct RunValue {
    pub key: String,
    pub value: crate::vaults::SecretValue,
}

/// **An entry the person picked for one of a run's fields** (#5080): the asked key becomes a
/// Linked entry reading `key` in `vault`, never a copy. Names only.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct RunLink {
    /// The field's key, in the run's vault.
    pub field: String,
    pub vault: String,
    pub key: String,
}

/// **A line *Remember this need for the persona* writes** (#5080, #5240): the field's key and the
/// purpose the person read and edited.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct RunNeedLine {
    pub key: String,
    pub purpose: String,
}

/// **What the person gave a run's notice besides the press** (#5080): a value typed or an entry
/// picked for each field, and the needs to remember, where they ticked Remember.
#[derive(Debug, Default)]
pub struct RunGiven {
    pub values: Vec<(String, purlis_core::secrets::Zeroizing<String>)>,
    pub links: Vec<RunLink>,
    pub remember: Vec<RunNeedLine>,
}

/// **The person answers the ask to allow a program `id`** (ADR 0112, #5239): the run that waits
/// on it goes on, or hears it was not allowed, and a chat whose command stopped waiting is nudged.
/// A field is filled by a value typed (`values`) or an entry picked (`links`, #5080), and
/// `remember` holds the lines the person ticked Remember for and read. Answers what the person
/// reads beside the press where there is one: Keep blocked on a vault the persona already holds
/// (#5890).
#[tauri::command]
#[specta::specta]
pub async fn answer_run_grant(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: u32,
    press: RunGrantPress,
    values: Vec<RunValue>,
    links: Vec<RunLink>,
    remember: Vec<RunNeedLine>,
) -> Result<Option<crate::vaultroute::VaultAnswered>, String> {
    let held = planes.held(&plane)?;
    let network = planes.network().cloned();
    crate::answer("answer_run_grant", "answering a run grant", move || {
        let values = values
            .into_iter()
            .map(|one| (one.key, one.value.into_value()))
            .collect();
        run_grant_given(
            &held,
            network.as_ref(),
            id,
            press,
            RunGiven {
                values,
                links,
                remember,
            },
        )
    })
    .await
}

/// [`run_grant_given`] with nothing given, carried out under
/// [`crate::planes::Held::run_answers`], which its caller holds: Keep blocked on a refused vault
/// answering a Run grant's ask on it.
pub fn run_grant_answered(
    held: &crate::planes::Held,
    network: Option<&purlis_core::sandboxblock::record::Record>,
    id: u32,
    press: RunGrantPress,
    held_by: Option<&crate::vaultroute::KeptButHeld>,
    told: &mut Vec<u32>,
) -> Result<(), String> {
    run_grant_carried_out(held, network, id, press, RunGiven::default(), held_by, told)
}

/// [`run_grant_given`] with typed values alone, as the tests press.
#[cfg(test)]
pub fn run_grant_filled(
    held: &crate::planes::Held,
    network: Option<&purlis_core::sandboxblock::record::Record>,
    id: u32,
    press: RunGrantPress,
    values: Vec<(String, purlis_core::secrets::Zeroizing<String>)>,
) -> Result<(), String> {
    run_grant_given(
        held,
        network,
        id,
        press,
        RunGiven {
            values,
            ..RunGiven::default()
        },
    )
    .map(|_| ())
}

/// [`answer_run_grant`]'s work: the values typed, an entry picked for a field where the person
/// used one (#5080), and the needs to remember. **A picked entry is held to every check a typed value is**, and more,
/// whatever is pressed and before anything is stored: the entry it reads is judged as the key is,
/// so no program and no tool is handed a browser's or a minter's key through a link; it is one in
/// a vault the persona may use, or the run's own on the vault's own Allow (#5744); and one every
/// persona of the run's vault may use (#5745). See `picked_refused`.
///
/// **One answer at a time, Keep blocked's among them** ([`crate::planes::Held::run_answers`],
/// #5617): Always allow writes its tool line before its ask is answered, so a Keep blocked
/// carried out in between would close the ask and leave the line. Held, a press made as Keep
/// blocked lands finds its ask answered before anything is written.
pub fn run_grant_given(
    held: &crate::planes::Held,
    network: Option<&purlis_core::sandboxblock::record::Record>,
    id: u32,
    press: RunGrantPress,
    given: RunGiven,
) -> Result<Option<crate::vaultroute::VaultAnswered>, String> {
    let Some(open) = held
        .secret_asks()
        .open_runs()
        .into_iter()
        .find(|open| open.id == id)
    else {
        return Err("This ask has already been answered, or its chat has closed.".to_owned());
    };
    // Keep blocked on a run's own notice holds at once, as on the refused vault's (#5617): the
    // mark and the take-back come before it waits for a press under way.
    if press == RunGrantPress::Refuse
        && matches!(
            open.offer,
            purlis_core::secrets::ask::run::Offer::Vault { .. }
        )
    {
        held.vault_refusals()
            .keep_blocked(open.bound.chat, &open.bound.vault);
        let kept = held
            .secret_asks()
            .keep_vault_blocked_taking(open.bound.chat, &open.bound.vault);
        crate::vaultroute::audit_kept_back(held, &kept.taken_back);
    }
    // On a vault its persona holds by now, the chat and the person hear what Keep blocked on the
    // refused vault's Notice tells them (#5890): decided once, here, for every run it answers.
    let held_by = (press == RunGrantPress::Refuse
        && matches!(
            open.offer,
            purlis_core::secrets::ask::run::Offer::Vault { .. }
        ))
    .then(|| {
        crate::vaultroute::kept_blocked_but_held(
            held.root(),
            Some(&open.persona),
            &open.bound.vault,
            crate::vaultroute::chain_policy(held, open.bound.chat).as_deref(),
        )
    })
    .flatten();
    let _one = held.run_answers(open.bound.chat);
    let mut told = Vec::new();
    run_grant_carried_out(held, network, id, press, given, held_by.as_ref(), &mut told)?;
    Ok(held_by.map(|kept| {
        crate::vaultroute::told_kept_but_held(
            held,
            open.bound.chat,
            &open.bound.vault,
            kept,
            told.contains(&open.bound.chat),
        )
    }))
}

/// [`run_grant_given`]'s work, with [`crate::planes::Held::run_answers`] held by its caller: the
/// checks first, then the values stored, then the grant audited and given (#5242). The values
/// stay stored whatever the person answers, but on Keep blocked and Not now, which store nothing,
/// and on Don't allow for a vault the persona may not use, which is not this persona's to fill.
///
/// **`held_by`, where the press is Keep blocked on a vault its persona holds by now** (#5890):
/// the run's chat is nudged with the line that says so, never that it was kept blocked, as a
/// chat is on the refused vault's Notice. `told` gathers the chats told so for the whole press, so
/// none is told twice.
fn run_grant_carried_out(
    held: &crate::planes::Held,
    network: Option<&purlis_core::sandboxblock::record::Record>,
    id: u32,
    press: RunGrantPress,
    given: RunGiven,
    held_by: Option<&crate::vaultroute::KeptButHeld>,
    told: &mut Vec<u32>,
) -> Result<(), String> {
    use purlis_core::secrets::ask::run::{Audited, Offer, RunAnswer};
    let RunGiven {
        values,
        links,
        remember,
    } = given;
    let answer = match press {
        RunGrantPress::Once => RunAnswer::Once,
        RunGrantPress::Chat => RunAnswer::ForChat,
        RunGrantPress::Always => RunAnswer::Always,
        RunGrantPress::Refuse => RunAnswer::Refuse,
        RunGrantPress::AllowVault => RunAnswer::AllowVault,
        RunGrantPress::Fill => RunAnswer::Fill,
    };
    let Some(open) = held
        .secret_asks()
        .open_runs()
        .into_iter()
        .find(|open| open.id == id)
    else {
        return Err("This ask has already been answered, or its chat has closed.".to_owned());
    };
    // Only what the notice offers, before anything is stored, granted, declared or audited: the
    // core's own check comes only as it answers.
    if !answer.is_offered_by(&open.offer) {
        return Err("That answer isn't offered on this notice.".to_owned());
    }
    // Keep blocked on a run's own notice stores, links and remembers nothing, and was marked
    // already ([`run_grant_given`]): nothing it was sent beside the press may stop it answering
    // the asks (#5617).
    let (links, remember) =
        if answer == RunAnswer::Refuse && matches!(open.offer, Offer::Vault { .. }) {
            (Vec::new(), Vec::new())
        } else {
            (links, remember)
        };
    // Keep blocked was pressed on this vault for this chat, and waits to answer the asks open on
    // it (#5617): nothing that opens the vault is given, written or audited meanwhile.
    if open.not_its_vault && answer.goes_on() && kept_blocked_on(held, &open) {
        return Err(kept_blocked_said(&open.bound.vault));
    }
    // The vault's own Allow holds to what a refused vault's does: never past policy's lock.
    if answer == RunAnswer::AllowVault {
        let locks = purlis_core::sandbox::policy::Locks::of(held.root());
        if let Some(why) = locks.vault_grants_refused() {
            return Err(why);
        }
    }
    // Ahead of its run there is no command to bind (#5244): before anything is audited or written.
    if open.ahead && !matches!(answer, RunAnswer::ForChat | RunAnswer::Refuse) {
        return Err(
            "Ahead of its run, a program is allowed for this chat or not at all: there is no \
             command yet to allow once."
                .to_owned(),
        );
    }
    // Policy holds here as it holds at the run: it may have come to lock this since it was shown.
    if matches!(
        answer,
        RunAnswer::Once | RunAnswer::ForChat | RunAnswer::Always
    ) {
        use purlis_core::sandbox::grant::Level;
        // Before any audit: nothing was given. The core holds to it again as it answers.
        if answer != RunAnswer::Once && !open.bound.reviewed_for_any_arguments() {
            return Err(format!(
                "{} is allowed one exact command at a time: purlis has not reviewed it for any \
                 arguments. Press Allow once, or declare it as a tool.",
                open.bound.program_name()
            ));
        }
        let locks = purlis_core::sandbox::policy::Locks::of(held.root());
        if let Some(why) = locks.refuses_run_grant(&open.persona, &open.bound.program_name()) {
            return Err(why);
        }
        let level = match answer {
            RunAnswer::Once => Level::Once,
            RunAnswer::Always => Level::Project,
            RunAnswer::ForChat | RunAnswer::Refuse | RunAnswer::AllowVault | RunAnswer::Fill => {
                Level::Chat
            }
        };
        if let Some(why) = locks.scope_removed(level) {
            return Err(why);
        }
        if open.not_its_vault
            && let Some(why) = locks.vault_grants_refused()
        {
            return Err(why);
        }
        // A key may have come to be a browser login's while the notice was up: Always allow would
        // declare the program a tool for it, which is never asked about again.
        // Asked ahead of its run, the keys its fields name: it has no variables yet (#5244).
        let handed = open.keys();
        let keys: Vec<&str> = handed.iter().map(String::as_str).collect();
        let ctx =
            purlis_core::secrets::Ctx::new(held.root(), purlis_core::secrets::Env::from_process());
        // And each entry a field is linked to: a link hands the program what the entry holds.
        let refused =
            purlis_core::secrets::brokered::no_program_is_handed(&ctx, &open.bound.vault, &keys)
                .or_else(|| {
                    links.iter().find_map(|link| {
                        purlis_core::secrets::brokered::no_program_is_handed(
                            &ctx,
                            &link.vault,
                            &[link.key.as_str()],
                        )
                    })
                });
        if let Some(why) = refused {
            let mut said = why.chars();
            let first = said.next().map(|c| c.to_uppercase().to_string());
            return Err(format!(
                "{}{}. Nothing was allowed.",
                first.unwrap_or_default(),
                said.as_str()
            ));
        }
    }
    // Every field filled before anything is given, stored or audited: the run reads them all.
    // A field takes one: a value typed or an entry picked, never both.
    if let Some(link) = links.iter().find(|link| {
        values
            .iter()
            .any(|(key, value)| *key == link.field && !value.is_empty())
    }) {
        return Err(format!(
            "{} has a value typed and an entry picked: keep one.",
            link.field
        ));
    }
    if let Some(link) = links
        .iter()
        .find(|link| !open.fills.iter().any(|fill| fill.key == link.field))
    {
        return Err(format!(
            "{} is not a value this notice asks for",
            link.field
        ));
    }
    // **Each entry picked, judged for whatever is pressed**, before anything is stored: a link
    // hands whatever reads the key what the entry holds, for good, so an entry no program may be
    // handed is never one, and nor is one in a vault the persona may not use.
    if !links.is_empty() {
        // Under the chat's chain policy, as the brokered read of each link is (#7153).
        let ctx =
            purlis_core::secrets::Ctx::new(held.root(), purlis_core::secrets::Env::from_process())
                .under_chain(crate::vaultroute::chain_policy(held, open.bound.chat).as_deref());
        // Read for this press, so a line that came in while the person read is seen; and the
        // broker's own rule for each link's vault, read again for each.
        let handed = purlis_core::secrets::brokered::NoProgram::read(&ctx);
        let may_use = |vault: &str| {
            purlis_core::secrets::brokered::authorise(&ctx, Some(&open.persona), vault).is_ok()
        };
        let read_through = |vault: &str| {
            purlis_core::secrets::brokered::read_through_by(&ctx, &open.bound.vault, vault)
        };
        let its_own_vault = allows_its_own_vault(held.root(), &open);
        if let Some(why) = links.iter().find_map(|link| {
            picked_refused(&handed, &may_use, &read_through, its_own_vault, &open, link)
        }) {
            return Err(why);
        }
    }
    if let Some(line) = remember
        .iter()
        .find(|line| !open.fills.iter().any(|fill| fill.key == line.key))
    {
        return Err(format!("{} is not a value this notice asks for", line.key));
    }
    if let Some(line) = remember.iter().find(|line| line.purpose.trim().is_empty()) {
        return Err(format!("Say what {} is for, or untick Remember.", line.key));
    }
    if answer.goes_on()
        && let Some(fill) = open.fills.iter().find(|fill| {
            !values
                .iter()
                .any(|(key, value)| *key == fill.key && !value.is_empty())
                && !links.iter().any(|link| link.field == fill.key)
        })
    {
        return Err(format!(
            "Type a value for {}, or choose {}.",
            fill.key,
            match open.offer {
                Offer::Program => "Don't allow",
                Offer::Vault { .. } => "Keep blocked",
                Offer::Fill { .. } => "Not now",
            }
        ));
    }
    if answer == RunAnswer::AllowVault && open.persona.is_empty() {
        return Err("purlis allowed nothing: this chat runs as no persona.".to_owned());
    }
    // The values, stored before anything is given: what the person typed is kept whatever the
    // rest comes to, and a value the provider refuses leaves the notice up with nothing given.
    let stores = match (answer, &open.offer) {
        (RunAnswer::Refuse, Offer::Program) => !open.not_its_vault,
        (RunAnswer::Refuse, _) => false,
        _ => true,
    };
    // Remember is checked before anything is stored, while the row can still say why.
    let remembers = stores && !remember.is_empty() && !open.persona.is_empty();
    if remembers {
        crate::proposals::need_writable(held.root(), &open.persona)?;
    }
    let mut stored = Vec::new();
    if stores && (!values.is_empty() || !links.is_empty()) {
        let ctx =
            purlis_core::secrets::Ctx::new(held.root(), purlis_core::secrets::Env::from_process());
        let links = links
            .into_iter()
            .map(|link| {
                (
                    link.field,
                    purlis_core::secrets::links::Target {
                        vault: link.vault,
                        key: link.key,
                    },
                )
            })
            .collect();
        let filled = held.secret_asks().fill_run_with(
            &ctx,
            id,
            values,
            links,
            crate::asking::the_window(),
        )?;
        for (chat, told) in &filled.nudge {
            told_each(held, &[*chat], told);
        }
        stored = filled.stored;
    }
    // Nothing is granted unrecorded. A Don't allow stands either way: it gives nothing. The
    // vault's own Allow is audited as a vault's, below, and a Fill grants nothing.
    let keys = open.keys();
    if let Some(audit) = Audited::granted(&open.bound, answer).map(|audit| audit.handing(&keys)) {
        let audited = held
            .hooks()
            .record_run_grant(held.root(), open.bound.chat, &audit);
        match (answer, audited) {
            (_, Ok(())) => {}
            (RunAnswer::Refuse, Err(why)) => {
                tracing::warn!("purlis: a run grant's Don't allow was not audited ({why})");
            }
            (_, Err(why)) => return Err(why),
        }
    }
    // Read again (#5617): Keep blocked may have been pressed while the audit waited on the session
    // host, and nothing slow is left before what is written or given.
    if open.not_its_vault && answer.goes_on() && kept_blocked_on(held, &open) {
        audit_taken_back(held, &open, answer, &keys, false);
        return Err(kept_blocked_said(&open.bound.vault));
    }
    // What this press wrote that outlasts it, for what is said if the asks refuse it (#5617).
    let mut line_written = false;
    let mut vault_given = false;
    // The vault's own Allow: the persona is given it, audited first, and every chat its
    // refusal held is answered by it (#5160).
    if answer == RunAnswer::AllowVault {
        let grant = purlis_core::sandbox::local::VaultGrant {
            vault: open.bound.vault.clone(),
            persona: open.persona.clone(),
            rest: Default::default(),
        };
        give_the_vault(held, network, open.bound.chat, &grant)?;
        vault_given = true;
        held.vault_refusals()
            .put_away_cured(&grant.persona, &grant.vault);
    }
    // Written before any grant: a write that fails says why, the ask stays open, and nothing is
    // given. Where the person had allowed all of the persona's list, the line written is allowed
    // with it, and no other.
    if answer == RunAnswer::Always {
        let written = match declare_the_tool(held, &open) {
            Ok(written) => {
                line_written = true;
                written
            }
            Err(why) => {
                let taken_back = Audited::revoked_always(&open.bound);
                if let Err(unrecorded) =
                    held.hooks()
                        .record_run_grant(held.root(), open.bound.chat, &taken_back)
                {
                    tracing::warn!("purlis: a failed Always allow was not audited ({unrecorded})");
                }
                return Err(format!(
                    "purlis could not declare the tool, so nothing was allowed: {why}"
                ));
            }
        };
        // Always allow alone gives the persona the vault, audited as any such Allow is. The line
        // is written by now, so a failure here leaves the usual refused vault's Notice to ask.
        if let Some(grant) = written.vault {
            match give_the_vault(held, network, open.bound.chat, &grant) {
                Ok(()) => vault_given = true,
                // Kept blocked while the vault's audit waited (#5617): the line written before
                // stays, and nothing more is given, the run's grant least of all.
                Err(_) if open.not_its_vault && kept_blocked_on(held, &open) => {
                    audit_taken_back(held, &open, answer, &keys, line_written);
                    return Err(kept_blocked_after(&open, line_written, vault_given));
                }
                Err(why) => {
                    tracing::warn!(
                        "purlis: Always allow did not give the persona the vault ({why})"
                    );
                }
            }
        }
        if let Some(shown) = written.allow
            && let Err(why) = crate::sandboxing::allow_shown(
                held.root(),
                &shown,
                &written.asked,
                &held.audit_then_record(network),
                crate::sandboxing::now_secs(),
            )
        {
            // The line is written and the chat runs on its Run grant; the usual Notice asks.
            tracing::warn!("purlis: the Allow did not move with the line ({why})");
        }
    }
    let answered = held
        .secret_asks()
        .answer_run(id, answer, crate::asking::the_window());
    held.chats().asks_may_have_moved();
    // Audited as given, and refused by the asks, which hold Keep blocked under their own lock
    // (#5617): audited as taken back.
    let answered = match answered {
        Ok(answered) => answered,
        Err(why) => {
            audit_taken_back(held, &open, answer, &keys, line_written);
            if open.not_its_vault && kept_blocked_on(held, &open) {
                return Err(kept_blocked_after(&open, line_written, vault_given));
            }
            return Err(why);
        }
    };
    match held_by.filter(|_| answer == RunAnswer::Refuse) {
        // One line a chat for the whole press, however many of its runs it answers (#5934).
        Some(kept) => {
            let outcome = crate::vaultroute::kept_but_held_outcome(&open.bound.vault, kept);
            let fresh: Vec<u32> = answered
                .nudge
                .iter()
                .copied()
                .filter(|chat| !told.contains(chat))
                .collect();
            told_each(held, &fresh, &outcome);
            told.extend(fresh);
        }
        None => told_each(held, &answered.nudge, &answered.told),
    }
    // The needs the person ticked Remember for, once their keys are stored (#5240): only for a
    // key stored here, and as a Secret ask's Fill writes them.
    if remembers {
        let mut unremembered = Vec::new();
        for line in remember.iter().filter(|line| stored.contains(&line.key)) {
            let one = purlis_core::secrets::ask::Answered {
                vault: open.bound.vault.clone(),
                key: line.key.clone(),
                filled: true,
                persona: open.persona.clone(),
                declared: open
                    .fills
                    .iter()
                    .any(|fill| fill.key == line.key && fill.declared.is_some()),
                // A run names its vault in its command: Remember writes no `vault:` line for it.
                names_no_vault: false,
                made_vault: false,
                asker: Some(open.bound.chat),
                nudge: Vec::new(),
                told: answered.told.clone(),
            };
            // The answer stands by now: a line that could not be written or held says so, and
            // that the rest was done.
            if let Err(why) = crate::proposals::fill_remembered(held, &one, Some(&line.purpose)) {
                unremembered.push(format!("{}: {why}", line.key));
            }
        }
        if !unremembered.is_empty() {
            return Err(format!(
                "Your answer went through, but these needs weren't remembered. {}",
                unremembered.join(" ")
            ));
        }
    }
    // Keep blocked on the vault's own line holds as a refused vault's does: the chat's later
    // tries raise nothing, and a Run grant's ask open on it is answered Don't allow.
    if answer == RunAnswer::Refuse && matches!(open.offer, Offer::Vault { .. }) {
        crate::vaultroute::vault_kept_blocked(
            held,
            network,
            open.bound.chat,
            &open.bound.vault,
            held_by,
            told,
        );
    }
    Ok(())
}

/// **Why `link`'s entry may not fill a field of `open`'s notice**, where it may not (#5080): one
/// a browser login, a secret-fill line or a `mint` line of any persona holds (`handed`, read
/// once for every key judged), one in a vault the persona may not use (`may_use`), the run's own
/// too, since the gate refuses a key that links there (#5744, D-5246-1), unless the notice's
/// Allow is the vault's own, which gives the persona the vault ([`allows_its_own_vault`]); and one
/// another persona of the run's vault may not use (`read_through`, #5745), which would read it
/// through the link.
fn picked_refused(
    handed: &purlis_core::secrets::brokered::NoProgram,
    may_use: &dyn Fn(&str) -> bool,
    read_through: &dyn Fn(&str) -> Option<String>,
    its_own_vault: bool,
    open: &purlis_core::secrets::ask::run::OpenRun,
    link: &RunLink,
) -> Option<String> {
    // Both ends of the link: the entry it reads, and the field's own key, which comes to read it.
    let refused = handed
        .refuses(&link.vault, &[link.key.as_str()])
        .or_else(|| {
            (!link.field.is_empty())
                .then(|| handed.refuses(&open.bound.vault, &[link.field.as_str()]))
                .flatten()
        });
    if let Some(why) = refused {
        let mut said = why.chars();
        let first = said.next().map(|c| c.to_uppercase().to_string());
        return Some(format!(
            "{}{}. Pick another entry, or type a value.",
            first.unwrap_or_default(),
            said.as_str()
        ));
    }
    // The broker's own rule, which fails closed: no persona, an unreadable registry or a vault
    // it can't read are none the persona may use.
    let its_own = link.vault == open.bound.vault && its_own_vault;
    if !its_own && !may_use(&link.vault) {
        return Some(format!(
            "{} can't use vault {}, so its entries can't fill this notice. Pick another \
             entry, or type a value.",
            open.persona, link.vault
        ));
    }
    read_through(&link.vault)
}

/// **Whether `open`'s notice may take an entry of its own vault where the persona may not use
/// it** (#5744's review): only where it offers the vault's own Allow, which gives the persona the
/// vault before the run reads it, and its other answer, Keep blocked, stores nothing there
/// (D-5242-3). That Allow is the window's while policy lets the person give a vault and the chat
/// runs as a persona; `no_allow` locks the program's Allow, not the vault's.
fn allows_its_own_vault(
    root: &std::path::Path,
    open: &purlis_core::secrets::ask::run::OpenRun,
) -> bool {
    matches!(
        open.offer,
        purlis_core::secrets::ask::run::Offer::Vault { .. }
    ) && !open.persona.is_empty()
        && !purlis_core::sandbox::policy::Locks::of(root).forbids_vault_grants()
}

/// **Writes the line Always allow showed to the persona's tools** (#5245).
fn declare_the_tool(
    held: &crate::planes::Held,
    open: &purlis_core::secrets::ask::run::OpenRun,
) -> Result<purlis_core::settings::always_allow::Written, String> {
    purlis_core::settings::always_allow::write(held.root(), &open.persona, &open.bound)
}

/// **Audits as taken back a Run grant audited as given** that was then refused (#5617), naming
/// the keys its grant named. Nothing for an answer that audits no grant. An Always allow whose
/// tool line is written (`line_written`) keeps the line, so only the chat's grant it carried is
/// taken back, at the chat's level.
fn audit_taken_back(
    held: &crate::planes::Held,
    open: &purlis_core::secrets::ask::run::OpenRun,
    answer: purlis_core::secrets::ask::run::RunAnswer,
    keys: &[String],
    line_written: bool,
) {
    use purlis_core::secrets::ask::run::{Audited, RunAnswer};
    let taken_back = match answer {
        RunAnswer::Once => Audited::revoked(&open.bound, true),
        RunAnswer::ForChat => Audited::revoked(&open.bound, false),
        RunAnswer::Always if line_written => Audited::revoked(&open.bound, false),
        RunAnswer::Always => Audited::revoked_always(&open.bound),
        RunAnswer::Refuse | RunAnswer::AllowVault | RunAnswer::Fill => return,
    };
    let taken_back = taken_back.handing(keys);
    if let Err(unrecorded) =
        held.hooks()
            .record_run_grant(held.root(), open.bound.chat, &taken_back)
    {
        tracing::warn!("purlis: an Allow given nothing was not audited as such ({unrecorded})");
    }
}

/// Whether the person kept `open`'s vault blocked for its chat (#5617).
fn kept_blocked_on(
    held: &crate::planes::Held,
    open: &purlis_core::secrets::ask::run::OpenRun,
) -> bool {
    held.vault_refusals()
        .kept_blocked(open.bound.chat, &open.bound.vault)
}

/// What a press the asks refused once Keep blocked was pressed is told (#5617): what it wrote
/// before stays, and how to take it back.
fn kept_blocked_after(
    open: &purlis_core::secrets::ask::run::OpenRun,
    line_written: bool,
    vault_given: bool,
) -> String {
    let (vault, persona) = (&open.bound.vault, &open.persona);
    if !line_written && !vault_given {
        return kept_blocked_said(vault);
    }
    let mut said =
        format!("You kept vault {vault} blocked for this chat, so its run was not allowed.");
    if line_written {
        said.push_str(&format!(
            " The tool line Always allow wrote for {persona} stays: remove it from {persona}'s \
             tools to take it back."
        ));
    }
    if vault_given {
        said.push_str(&format!(
            " {persona} keeps vault {vault}: remove it in the Allowed list to take it back."
        ));
    }
    said
}

/// What a press on a vault kept blocked for its chat is told (#5617).
fn kept_blocked_said(vault: &str) -> String {
    format!("You kept vault {vault} blocked for this chat, so nothing was allowed.")
}

/// **Gives the persona the vault Always allow named** (ADR 0112), audited first. Not where the
/// person kept it blocked for `chat` while the audit waited (#5617).
fn give_the_vault(
    held: &crate::planes::Held,
    network: Option<&purlis_core::sandboxblock::record::Record>,
    chat: u32,
    grant: &purlis_core::sandbox::local::VaultGrant,
) -> Result<(), String> {
    use purlis_core::sandbox::{grant::Audited, grant::Level, local};
    held.audit_then_record(network)(
        Some(chat),
        &Audited {
            granted: true,
            what: local::VAULT,
            target: &grant.target(),
            level: Level::You,
        },
    )?;
    if held.vault_refusals().kept_blocked(chat, &grant.vault) {
        let taken_back = held.audit_then_record(network)(
            Some(chat),
            &Audited {
                granted: false,
                what: local::VAULT,
                target: &grant.target(),
                level: Level::You,
            },
        );
        if let Err(unrecorded) = taken_back {
            tracing::warn!("purlis: a vault Keep blocked overtook was not audited ({unrecorded})");
        }
        return Err(kept_blocked_said(&grant.vault));
    }
    local::grant_vault(held.root(), &grant.vault, &grant.persona).map_err(|why| why.to_string())
}

/// **One vault's entries a Secret ask's picker offers** (#5073): the vault, the keys a link may
/// read in it, and why none could be listed, where that is so. Names only, never a value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct EntriesOf {
    pub vault: String,
    pub keys: Vec<String>,
    /// Why its keys could not be listed: the provider's own first line.
    #[specta(optional)]
    pub unlisted: Option<String>,
}

/// **The entries the person could fill Secret ask `id` with** (#5073), vault by vault: every
/// key of every vault that holds a value of its own, but the asked one. Names only.
#[tauri::command]
#[specta::specta]
pub async fn secret_ask_entries(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: u32,
) -> Result<Vec<EntriesOf>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "secret_ask_entries",
        "listing the entries a secret ask may link to",
        move || entries_for(&held, id),
    )
    .await
}

/// **The entries the person could fill a field of run ask `id` with** (#5080), vault by vault, as
/// a Secret ask's picker lists them: every key that holds a value of its own, but the run's own
/// fields. Names only. An entry no program may be handed is refused as the person presses.
#[tauri::command]
#[specta::specta]
pub async fn run_ask_entries(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: u32,
) -> Result<Vec<EntriesOf>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "run_ask_entries",
        "listing the entries a run's notice may link to",
        move || run_entries_for(&held, id),
    )
    .await
}

/// [`run_ask_entries`]'s work.
pub fn run_entries_for(held: &crate::planes::Held, id: u32) -> Result<Vec<EntriesOf>, String> {
    let open = held
        .secret_asks()
        .open_runs()
        .into_iter()
        .find(|open| open.id == id)
        .ok_or_else(|| "This ask has already been answered, or its chat has closed.".to_owned())?;
    let ctx = Ctx::new(held.root(), Env::from_process());
    let fields = |vault: &str, key: &str| {
        vault == open.bound.vault && open.fills.iter().any(|fill| fill.key == key)
    };
    let link = |vault: &str, key: &str| RunLink {
        field: String::new(),
        vault: vault.to_owned(),
        key: key.to_owned(),
    };
    // **Read once, however many keys are listed** (#5582): the vaults the persona is handed
    // (`vaults_of`: tagged for it, or allowed here where policy lets the person; none where the
    // registry can't be read or there is no persona), and what no program is handed. Each key
    // is then judged from those reads alone. `vaults_of` does not check a vault's own entry as
    // `authorise` does, so a tagged vault with a broken entry is listed, as one whose keys could
    // not be listed (`pickable` reads that entry); a press is held to `authorise`, read again.
    let usable = (!open.persona.is_empty())
        .then(|| purlis_core::secrets::brokered::vaults_of(&ctx, &open.persona).ok())
        .flatten()
        .unwrap_or_default();
    let may_use = |vault: &str| usable.iter().any(|one| one == vault);
    let handed = purlis_core::secrets::brokered::NoProgram::read(&ctx);
    // Judged once a vault, as listed: whether another persona of the run's vault would read its
    // entries through a link (#5745). A press reads it again.
    let read_through = |vault: &str| {
        purlis_core::secrets::brokered::read_through_by(&ctx, &open.bound.vault, vault)
    };
    let listed = |_: &str| -> Option<String> { None };
    let its_own_vault = allows_its_own_vault(held.root(), &open);
    Ok(links::pickable(&ctx, None)
        .map_err(|e| e.message.to_string())?
        .into_iter()
        // Only a vault the persona may use, the run's own too where it may not (#5744) but on the
        // vault's own Allow, and one every persona of the run's vault may use: what a pick is
        // held to.
        .filter(|one| {
            (may_use(&one.vault) || (one.vault == open.bound.vault && its_own_vault))
                && read_through(&one.vault).is_none()
        })
        .map(|one| match one.keys {
            Ok(keys) => EntriesOf {
                keys: keys
                    .into_iter()
                    .filter(|key| !fields(&one.vault, key))
                    .filter(|key| {
                        picked_refused(
                            &handed,
                            &may_use,
                            &listed,
                            its_own_vault,
                            &open,
                            &link(&one.vault, key),
                        )
                        .is_none()
                    })
                    .collect(),
                vault: one.vault,
                unlisted: None,
            },
            Err(why) => EntriesOf {
                vault: one.vault,
                keys: Vec::new(),
                unlisted: Some(why),
            },
        })
        .collect())
}

/// [`secret_ask_entries`]'s work: only entries of a vault the asking persona may use, and none no
/// program is handed (D-5246-1, the person's ruling amending D-5080-11), as a run's picker lists
/// them. The link a pick makes is read by every later run of the key, whose notice names only the
/// persona's vault. A press is judged again by the core, read afresh.
pub fn entries_for(held: &crate::planes::Held, id: u32) -> Result<Vec<EntriesOf>, String> {
    let (asked, persona) = held
        .secret_asks()
        .open()
        .into_iter()
        .find(|open| open.id == id)
        .map(|open| {
            (
                Target {
                    vault: open.vault,
                    key: open.key,
                },
                open.persona,
            )
        })
        .ok_or_else(|| format!("secret ask {id} is no longer open"))?;
    let ctx = Ctx::new(held.root(), Env::from_process());
    // Read once, however many keys are listed (#5582), and failing closed as `run_entries_for`'s
    // reads do: no persona, or a registry that can't be read, offers no vault.
    let usable = (!persona.is_empty())
        .then(|| purlis_core::secrets::brokered::vaults_of(&ctx, &persona).ok())
        .flatten()
        .unwrap_or_default();
    let handed = purlis_core::secrets::brokered::NoProgram::read(&ctx);
    Ok(links::pickable(&ctx, Some(&asked))
        .map_err(|e| e.message.to_string())?
        .into_iter()
        // And one every persona of the asked vault may use (#5745), as the press is held to.
        .filter(|one| {
            usable.contains(&one.vault)
                && purlis_core::secrets::brokered::read_through_by(&ctx, &asked.vault, &one.vault)
                    .is_none()
        })
        .map(|one| match one.keys {
            Ok(keys) => EntriesOf {
                keys: keys
                    .into_iter()
                    .filter(|key| handed.refuses(&one.vault, &[key.as_str()]).is_none())
                    .collect(),
                vault: one.vault,
                unlisted: None,
            },
            Err(why) => EntriesOf {
                vault: one.vault,
                keys: Vec::new(),
                unlisted: Some(why),
            },
        })
        .collect())
}

/// [`answer_secret_ask`]'s work.
pub fn secret_answered(
    held: &crate::planes::Held,
    id: u32,
    value: Option<Zeroizing<String>>,
    named: Named,
    remember: Option<&str>,
) -> Result<(), String> {
    answered_with(
        held,
        id,
        value.map_or(Answer::Decline, Answer::Fill),
        named,
        remember,
    )
}

/// The person's `answer` to Secret ask `id`, stored as `named`, given to the core as the
/// window's, and each chat that stopped waiting nudged. `remember` is the purpose of the line
/// the person ticked Remember for and read, written once the value is stored (#5240).
fn answered_with(
    held: &crate::planes::Held,
    id: u32,
    answer: Answer,
    named: Named,
    remember: Option<&str>,
) -> Result<(), String> {
    // Before anything is stored, while the row can still say why: after the Fill it is gone.
    if remember.is_some()
        && matches!(answer, Answer::Fill(_) | Answer::Link(_))
        && let Some(open) = held
            .secret_asks()
            .open()
            .into_iter()
            .find(|open| open.id == id)
    {
        crate::proposals::need_writable(held.root(), &open.persona)?;
    }
    let ctx = Ctx::new(held.root(), Env::from_process());
    let answered =
        held.secret_asks()
            .answer_as(&ctx, id, answer, named, crate::asking::the_window());
    held.chats().asks_may_have_moved();
    let answered = answered?;
    tracing::info!(
        "purlis: the person {} {}/{}",
        if answered.filled {
            "filled"
        } else {
            "declined"
        },
        answered.vault,
        answered.key,
    );
    nudge(held, &answered);
    crate::proposals::fill_remembered(held, &answered, remember)
}

/// Tells each chat [`Answered::nudge`] names [`Answered::told`]'s one line, as its board
/// allows: now, at its turn's end, or else at its next turn's start.
fn nudge(held: &crate::planes::Held, answered: &Answered) {
    told_each(held, &answered.nudge, &answered.told);
}

/// Tells each of `chats` `outcome`'s one line, as its board allows.
fn told_each(
    held: &crate::planes::Held,
    chats: &[u32],
    outcome: &purlis_core::askoutcome::Outcome,
) {
    for &chat in chats {
        let told = tell(
            held.vault_refusals(),
            chat,
            || {
                let glance = held.board().glance(chat);
                (glance.state, glance.asking)
            },
            outcome.line(),
            |chat, text| held.type_in_turn(chat, sent_as(text).as_bytes()),
        );
        if told == Told::NotSent {
            held.chats().tell_outcome(chat, outcome.clone());
        }
    }
}

/// **A chat's `secret_ask` line** (#5072, ADR 0109): `purlis secret ask` or the `secret_ask`
/// tool. The persona and the harness are this app's record of the chat whose token the line
/// carries; the rest is [`purlis_core::secrets::ask::raised`]'s. Answered once the person
/// answers, or pending at the chat's harness's timeout margin.
pub fn asked(
    held: &crate::planes::Held,
    asked: &purlis_core::secrets::ask::SecretAsk,
) -> purlis_core::hookwire::Answer {
    use purlis_core::hookwire::Answer;
    let Some(open) = held
        .chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == asked.chat)
    else {
        return Answer::No {
            why: format!("chat {} is not one this app has open", asked.chat),
        };
    };
    // Under the strictest `[policy]` of the chain that dispatched it, as its brokered reads are
    // (#7153): a vault check here answers what the read would.
    let chain = crate::vaultroute::chain_policy(held, asked.chat);
    let ctx = Ctx::new(held.root(), Env::from_process()).under_chain(chain.as_deref());
    // The chat as its brokered runs are served, so a program its ask names is judged as its run
    // would be (#5244).
    let asker = purlis_core::secrets::brokered::Asker {
        root: held.root().to_path_buf(),
        env: Env::from_process(),
        chat: asked.chat,
        id: held.chats().id_of(asked.chat),
        persona: open.persona.clone(),
        folder: open.cwd.clone(),
        confines: held.chats().confines_now(asked.chat),
        harness: open.harness,
        ends_seen: None,
        chat_id: held.chats().id_of(asked.chat),
        policy: chain,
    };
    // A chat on a pool's runner runs its commands there, where no Run grant reaches: a program
    // it names ahead is asked about as any Secret ask is (D-5244-4). Judged by the link the line
    // came over, else the router's record of the chat, as a brokered write and a dispatch are, so
    // either alone keeps the Allow off (#5246's review).
    let on_a_runner = crate::runnerdispatches::heard_from_a_pool(held, asked.chat).is_some();
    let chat = purlis_core::secrets::ask::Chat {
        chat: asked.chat,
        persona: open.persona.as_deref(),
        harness: open.harness,
        asker: (!on_a_runner).then_some(&asker),
    };
    match purlis_core::secrets::ask::raised(&ctx, held.secret_asks(), chat, asked, &|| {
        held.chats().asks_may_have_moved();
    }) {
        Ok(said) => Answer::Secret(crate::vaultroute::allow_asked(
            held.plane_id(),
            held.vault_refusals(),
            &asker,
            &**held.vault_refused_teller(),
            said,
        )),
        Err(why) => Answer::No { why },
    }
}
