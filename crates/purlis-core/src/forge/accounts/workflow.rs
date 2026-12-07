// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The second token** (ADR 0128 D1.1 and D8.3): the one credential that may push a CI file, and
//! the one no chat's route ever carries.
//!
//! GitHub refuses a push that adds or changes a workflow file unless the token has the
//! **`workflow`** scope. The everyday sign-in never asks for it, so the CI-file protection holds
//! on GitHub even if the proxy had a bug. A held CI push (a person approving it in Asks) needs
//! it, so it is made **on that press, the first time it is needed**, by a second device flow that
//! asks for what the account holds and `workflow`, and it is kept as **its own keyring item**
//! beside the everyday one: the account field [`ITEM`] of the same service, where the everyday
//! token is the field `token`. [`super::token`] and everything that reads it for a chat's route
//! ([`crate::forge::credential`]) read the field `token` and never this one.
//!
//! **Who may read it.** [`for_ci_push`] takes a [`HostScope`], refused inside a chat's process
//! tree, and answers only the app's own code that performs an approved, held CI push. Nothing
//! else in this crate reads the item, and `tests/it/the_second_token_is_kept_apart_and_never_on_a_chat_route.rs` pins that.
//!
//! **GitHub may fold the scope into the first token** (a re-consent can widen the grant the
//! everyday token already belongs to; ADR 0128 Open item 3 is the live probe that settles it).
//! After the second sign-in the everyday token is read back, and **if it now says `workflow`
//! ([`Outcome::Folded`]) nothing is kept, the account's recorded scopes are corrected, and a CI-file
//! push is not offered** ([`Availability::NotOffered`]): the ask says to push it from the person's own
//! terminal, rather than the everyday token silently gaining `workflow`. **That token is then
//! never served to a chat's route** ([`super::everyday_holds_workflow`]: the credential source
//! refuses it, the window raises a Notice, and the way out is a press: revoke purlis on GitHub and
//! sign in again, [`needs_narrower_sign_in`]). **A read-back that says nothing about scopes** (no
//! `X-OAuth-Scopes`) **is a refusal, never "not folded"**: purlis cannot tell, so nothing is kept.
//!
//! **GitLab has no second token.** Its one scope, `api`, covers the API and git over HTTP, so the
//! protection there is the hold and its Ask (D8.3), not a scope. [`for_ci_push`] answers the
//! everyday token for a GitLab account, to the app alone.

use super::*;
use crate::forge::oauth::{Endpoint, Endpoints, Https};
use crate::forge::refresh::{AHEAD, REFRESH_LOCK, REFRESHING, Renewed, Trouble, renewed};
use crate::forge::registration;

/// What a person is told after a second sign-in has begun and ended without a kept token: [`begin`]
/// already recorded the account's scopes as not known, so "nothing changed" would be untrue.
pub const HELD_BACK: &str =
    "Your chats cannot use this account until you try again or sign in again.";

/// The scope GitHub requires to push a workflow file.
pub const SCOPE: &str = "workflow";

/// The keyring item's account field: the second token, beside the everyday one's `token`.
const ITEM: &str = "workflow";

/// Whether a CI-file push can be performed for an account, and what it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    /// The second token is kept (GitHub), or the account is GitLab's, whose one token serves.
    Ready,
    /// GitHub, and the person has not allowed `workflow` yet: the Ask for the push offers the
    /// press that makes the second token.
    NeedsPress,
    /// GitHub folded `workflow` into the everyday token, so the two cannot be kept apart: a
    /// CI-file push is not offered, and the person pushes it from their own terminal.
    NotOffered,
    /// The keychain could not be read now (it is locked, or it would ask the person with its
    /// dialogs off), so purlis cannot tell whether the second token is there, in the store's own
    /// words. **Never read as [`Availability::NeedsPress`]** (#8265): after a restart this
    /// process has nothing in memory and the first read asks the keychain itself, and a read
    /// that failed then was told to the chat and the person as a sign-in never made.
    Unreadable(String),
}

/// What a held CI push is to be performed with.
pub enum CiPushCredential {
    /// The token to push with, for the app's one call.
    Token(SecretString),
    /// GitHub, with no second token yet: ask the person's press first.
    NeedsPress,
    /// Not offered: [`Availability::NotOffered`].
    NotOffered,
    /// **The forge ended the second token just now** (its renewal was refused): it is deleted, and
    /// this says why and what the person does, for the ask to show (#8543).
    Ended(String),
}

impl std::fmt::Debug for CiPushCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CiPushCredential::Token(_) => f.write_str("Token(***)"),
            CiPushCredential::NeedsPress => f.write_str("NeedsPress"),
            CiPushCredential::NotOffered => f.write_str("NotOffered"),
            CiPushCredential::Ended(why) => write!(f, "Ended({why:?})"),
        }
    }
}

/// **Where a second token about to expire is renewed** (#8543), and the time it is read at.
///
/// GitHub's tokens on purlis's registration last eight hours and come with a refresh token (ADR
/// 0128 says the sign-in reads both whenever a reply carries them, and assumes neither). The
/// second sign-in's reply is GitHub's like the first's, so its token is renewed the same way,
/// with the same call ([`crate::forge::refresh`]), before a held push uses it.
pub struct Renewing {
    endpoint: Arc<dyn Endpoint>,
    /// A stand-in's endpoints, in a test build; `None` for the registration's own.
    at: Option<Endpoints>,
    now: u64,
}

impl Renewing {
    /// Renewing at the forge the account's registration names, now.
    pub fn by_the_forge() -> Renewing {
        Renewing {
            endpoint: Https::shared(),
            at: None,
            now: now(),
        }
    }

    /// Renewing through a stand-in `endpoint` at `at`, at the time `now`. Only a test build has it.
    #[cfg(any(test, feature = "fenced"))]
    pub fn through(endpoint: Arc<dyn Endpoint>, at: Endpoints, now: u64) -> Renewing {
        Renewing {
            endpoint,
            at: Some(at),
            now,
        }
    }
}

/// How asking for the second token ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The second token is kept, and the everyday one still lacks `workflow`.
    Kept,
    /// The second token is kept, but an earlier code is still approvable, so the everyday token's
    /// scopes stay unknown (and it is served to no chat) until that code has lapsed.
    KeptAccountHeld,
    /// GitHub folded the scope into the everyday token. Nothing was kept; the account, with the
    /// scopes the forge now says it holds.
    Folded(ForgeAccount),
}

/// The scopes a second sign-in for `account` asks for: those it holds, then `workflow`.
pub fn scopes_to_ask(account: &ForgeAccount) -> Vec<String> {
    widened_scopes(account, &[SCOPE])
}

/// Whether a CI-file push can be performed for `account`.
pub fn availability(keyring: &dyn Store, account: &ForgeAccount) -> Availability {
    if account.kind != Kind::GitHub {
        return Availability::Ready;
    }
    if holds(account, &[SCOPE]) {
        return Availability::NotOffered;
    }
    let present = match keyring.exists(&service(account), ITEM) {
        Presence::Present => true,
        Presence::Absent => false,
        // The store could not say without the value: it is read, and a read that fails says it
        // failed, never that the person made no second sign-in (#8265).
        Presence::Unknown => match keyring.get(&service(account), ITEM) {
            Ok(found) => found.is_some(),
            Err(e) => return Availability::Unreadable(unreadable(account, &e)),
        },
    };
    if present {
        Availability::Ready
    } else {
        Availability::NeedsPress
    }
}

/// **The credential for a held CI-file push** the person approved: the second token on GitHub
/// (a `workflow`-scoped one, never the everyday token), GitLab's one token on GitLab. For the
/// app's own call, in the host's process: a [`HostScope`] is refused inside a chat's tree.
///
/// A second token with less than [`AHEAD`] left is renewed first ([`Renewing`], #8543). A renewal
/// the forge refuses ends it ([`CiPushCredential::Ended`]); one that cannot reach the forge ends
/// nothing, and the token serves while it lasts.
pub fn for_ci_push(
    host: &HostScope,
    config_root: &Path,
    keyring: &dyn Store,
    account: &ForgeAccount,
    renewing: &Renewing,
) -> Result<CiPushCredential, String> {
    if account.kind != Kind::GitHub {
        return Ok(match token(keyring, account)? {
            Some(token) => CiPushCredential::Token(token),
            None => CiPushCredential::NeedsPress,
        });
    }
    match availability(keyring, account) {
        Availability::NotOffered => return Ok(CiPushCredential::NotOffered),
        Availability::NeedsPress => return Ok(CiPushCredential::NeedsPress),
        Availability::Unreadable(why) => return Err(why),
        Availability::Ready => {}
    }
    let Some(kept) = kept_second(keyring, account)? else {
        return Ok(CiPushCredential::NeedsPress);
    };
    if !due(&kept, renewing.now) {
        return Ok(CiPushCredential::Token(kept.access));
    }
    renew(host, config_root, keyring, account, renewing, None)
}

/// Whether a second token is to be renewed before a push at `now`: it says when it expires, and
/// that is less than [`AHEAD`] away.
fn due(kept: &Kept, now: u64) -> bool {
    kept.expires_at
        .is_some_and(|at| at <= now.saturating_add(AHEAD.as_secs()))
}

/// The second token's item, read: the pair [`keep`] writes (#8543), or the bare token an item
/// written before it holds. Every value is kept out of the log.
///
/// **An item that starts with `{` is a pair or nothing** (#8576): one that does not parse as the
/// pair, or whose access token is empty (a newer purlis's item, or a damaged one, may hold a
/// refresh token), is an error and is never sent anywhere as a token. Only text without the `{`
/// is the bare token of an item written before the pair.
fn kept_second(keyring: &dyn Store, account: &ForgeAccount) -> Result<Option<Kept>, String> {
    let read = keyring
        .get(&service(account), ITEM)
        .map_err(|e| unreadable(account, &e))?;
    let Some(secret) = read else {
        return Ok(None);
    };
    let mut text = secret.into_inner();
    let trimmed = text.trim();
    let kept = if trimmed.starts_with('{') {
        match serde_json::from_str::<Pair>(trimmed) {
            Ok(pair) if !pair.access.is_empty() => Some(Kept {
                access: SecretString::from(pair.access.as_str()),
                refresh: pair.refresh.as_deref().map(SecretString::from),
                expires_at: pair.expires_at,
            }),
            _ => None,
        }
    } else {
        Some(Kept {
            access: SecretString::from(trimmed),
            refresh: None,
            expires_at: None,
        })
    };
    text.zeroize();
    let Some(kept) = kept else {
        return Err(format!(
            "purlis's permission to push CI files as {} on {} cannot be read from the keychain, \
             so nothing was pushed. Allow CI files again in Settings › You › Accounts, then press \
             again",
            account.login, account.host
        ));
    };
    crate::applog::keep_out(&kept.access);
    if let Some(refresh) = &kept.refresh {
        crate::applog::keep_out(refresh);
    }
    Ok(Some(kept))
}

/// [`kept_second`], read afresh past this process's memory (#8576): what a renewal reads under its
/// locks, so a pair another process renewed is the one used, and its spent refresh token is never
/// sent again.
fn kept_second_afresh(keyring: &dyn Store, account: &ForgeAccount) -> Result<Option<Kept>, String> {
    keyring.forget(&service(account), ITEM);
    kept_second(keyring, account)
}

/// **Renews the second token of `account`** with its refresh token, as the everyday sign-in is
/// renewed ([`crate::forge::refresh`]): one renewal at a time on the machine, the pair read afresh
/// once that is had, the client id the account signed in through, and the new pair kept before it
/// is used. A refusal ends it ([`ended`]); anything else ends nothing, and the token in hand serves
/// while it lasts.
///
/// `stale` is a token the forge answered 401 to ([`refused`]): while the item still holds it, it
/// is renewed whatever its expiry says, and never served again.
fn renew(
    host: &HostScope,
    config_root: &Path,
    keyring: &dyn Store,
    account: &ForgeAccount,
    renewing: &Renewing,
    stale: Option<&SecretString>,
) -> Result<CiPushCredential, String> {
    let now = renewing.now;
    let _one = REFRESHING.lock().unwrap_or_else(|e| e.into_inner());
    let across = crate::machine::Lock::named(config_root, REFRESH_LOCK);
    // Read afresh under the locks, past this process's memory: another process may have renewed
    // it, and its spent refresh token is never sent again (#8576).
    let Some(kept) = kept_second_afresh(keyring, account)? else {
        return Ok(CiPushCredential::NeedsPress);
    };
    let refused = stale.is_some_and(|stale| same(&kept.access, stale));
    if !refused && !due(&kept, now) {
        return Ok(CiPushCredential::Token(kept.access));
    }
    let expired = refused || kept.expires_at.is_some_and(|at| at <= now);
    let serve_while_it_lasts = |why: String| {
        if expired {
            Err(why)
        } else {
            Ok(CiPushCredential::Token(kept.access.clone()))
        }
    };
    let Some(spent) = kept.refresh.clone() else {
        // Nothing to renew it with: used while it lasts, and ended once it has expired or the
        // forge refused it.
        return if refused {
            ended(
                host,
                keyring,
                account,
                Why::NothingToRenew,
                revoked(account),
            )
        } else if expired {
            ended(
                host,
                keyring,
                account,
                Why::NothingToRenew,
                format!(
                    "The permission to push CI files as {} on {} expired, and GitHub gave purlis \
                     nothing to renew it with, so nothing was pushed. {AGAIN}",
                    account.login, account.host
                ),
            )
        } else {
            Ok(CiPushCredential::Token(kept.access))
        };
    };
    if cfg!(unix) && !across.held() {
        return serve_while_it_lasts(format!(
            "purlis could not take the lock that makes a renewal one act on this machine, so it \
             did not renew the CI permission for {} on {}. Try again.",
            account.login, account.host
        ));
    }
    let registration = match registration::resolve(config_root, account.kind, &account.host) {
        Ok(Some(found))
            if account.client_id.as_deref().map_or_else(
                || registration::on(account.kind, &account.host).is_some(),
                |pinned| pinned == found.client_id,
            ) =>
        {
            found
        }
        Ok(_) => {
            return serve_while_it_lasts(format!(
                "{} now uses a different application than the one you signed in through, so \
                 purlis cannot renew the CI permission for {}. Sign in again, then allow CI files \
                 again.",
                account.host, account.login
            ));
        }
        Err(why) => return serve_while_it_lasts(why),
    };
    let at = renewing
        .at
        .clone()
        .unwrap_or_else(|| Endpoints::of(registration));
    match renewed(
        renewing.endpoint.as_ref(),
        &at,
        registration.client_id,
        &spent,
    ) {
        Renewed::Granted(granted) => {
            crate::applog::keep_out(&granted.access);
            if let Some(refresh) = &granted.refresh {
                crate::applog::keep_out(refresh);
            }
            let item = pair_of(&granted, Some(&spent), now);
            if let Err(e) = keyring.set(&service(account), ITEM, &item) {
                // The forge has spent the old refresh token: this push is made with the new
                // token, and the next one past its lifetime asks for the press again.
                tracing::warn!(
                    account = %account.id,
                    "purlis: the renewed CI permission could not be kept: {}",
                    unechoed(e.message.to_string(), &granted.access)
                );
            }
            Ok(CiPushCredential::Token(granted.access))
        }
        Renewed::Refused => ended(
            host,
            keyring,
            account,
            Why::RenewalRefused,
            revoked(account),
        ),
        Renewed::Unreachable(why) => serve_while_it_lasts(format!(
            "purlis could not reach {} to renew the CI permission for {}: {why}. Try again.",
            account.host, account.login
        )),
    }
}

/// What the person does once the second token has ended.
const AGAIN: &str = "Allow CI files again on this ask, or in Settings › You › Accounts, then press \
                     again";

/// Why the second token of `account` ended when the forge refused it or its renewal.
fn revoked(account: &ForgeAccount) -> String {
    format!(
        "GitHub ended the permission to push CI files as {} on {} (purlis was revoked on GitHub, \
         or the permission went unused too long), so nothing was pushed. {AGAIN}",
        account.login, account.host
    )
}

/// Whether two tokens are the same token.
fn same(a: &SecretString, b: &SecretString) -> bool {
    a.expose_secret().as_bytes() == b.expose_secret().as_bytes()
}

/// Why a second token was deleted, as the app log says it: never a token, or the forge's words.
#[derive(Debug, Clone, Copy)]
enum Why {
    /// It expired or was refused, and no refresh token came with it.
    NothingToRenew,
    /// The forge refused to renew it.
    RenewalRefused,
    /// The forge answered 401 to the push sent once more.
    RefusedAgain,
}

impl Why {
    fn said(self) -> &'static str {
        match self {
            Why::NothingToRenew => "it expired or was refused, with nothing to renew it",
            Why::RenewalRefused => "the forge refused to renew it",
            Why::RefusedAgain => "the forge answered 401 to the push sent once more",
        }
    }
}

/// **The forge ended the second token of `account`** (`why`, said to the ask): it is deleted and
/// the window told ([`dropped`]), so the person knows the press it asks for is not a mistake of
/// theirs.
fn ended(
    host: &HostScope,
    keyring: &dyn Store,
    account: &ForgeAccount,
    logged: Why,
    why: String,
) -> Result<CiPushCredential, String> {
    dropped(host, keyring, account, logged)?;
    Ok(CiPushCredential::Ended(why))
}

/// Deletes the dead second token of `account`, so [`availability`] says
/// [`Availability::NeedsPress`] and Settings no longer shows CI files as allowed, and tells the
/// window ([`Trouble::SecondSignInRefused`]). The everyday token is untouched.
fn dropped(
    _host: &HostScope,
    keyring: &dyn Store,
    account: &ForgeAccount,
    why: Why,
) -> Result<(), String> {
    remove(keyring, account)?;
    tracing::warn!(
        account = %account.id,
        "purlis: removed the sign-in that allows CI files: {}",
        why.said()
    );
    // Told every time, not once per run: a second token made and refused again is new news.
    crate::forge::refresh::forget_raised_of(&account.id, &Trouble::SecondSignInRefused);
    crate::forge::refresh::raise_once(account, &Trouble::SecondSignInRefused);
    Ok(())
}

/// What a held push does after the forge answered 401 to the second token ([`refused`]).
pub enum AfterRefused {
    /// Another token is kept now (renewed just now, or by another process): the push may be sent
    /// **once more** with it.
    PushAgain(SecretString),
    /// This press ends with the forge's refusal. The refused token is deleted if the item still
    /// held it, and the person allows CI files again.
    Ended,
}

impl std::fmt::Debug for AfterRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AfterRefused::PushAgain(_) => f.write_str("PushAgain(***)"),
            AfterRefused::Ended => f.write_str("Ended"),
        }
    }
}

/// **The forge answered 401 to `token`, the second token of `account` a held push was made with**
/// (#8576). A 401 alone never deletes a pair that could still serve:
///
/// - the item is read afresh, and if it no longer holds `token` (another process renewed it), the
///   token it holds is pushed with, and nothing is deleted;
/// - if it still holds `token` and has a refresh token, and `renewing` is given, it is renewed
///   once now, whatever its expiry says, under the renewal's locks; only a renewal the forge
///   refuses deletes it;
/// - otherwise (no refresh token, or this is the 401 to the push sent once more, `renewing` is
///   `None`) the dead token is deleted and the window told.
///
/// A renewal that cannot reach the forge deletes nothing and is an error. Only the app's own
/// held-push code calls this.
pub fn refused(
    host: &HostScope,
    config_root: &Path,
    keyring: &dyn Store,
    account: &ForgeAccount,
    token: &SecretString,
    renewing: Option<&Renewing>,
) -> Result<AfterRefused, String> {
    match renewing {
        Some(renewing) => {
            match renew(host, config_root, keyring, account, renewing, Some(token))? {
                CiPushCredential::Token(again) => Ok(AfterRefused::PushAgain(again)),
                _ => Ok(AfterRefused::Ended),
            }
        }
        None => {
            let Some(kept) = kept_second_afresh(keyring, account)? else {
                return Ok(AfterRefused::Ended);
            };
            if !same(&kept.access, token) {
                // Not the token refused: nothing of it is deleted, and this push ends.
                return Ok(AfterRefused::Ended);
            }
            dropped(host, keyring, account, Why::RefusedAgain)?;
            Ok(AfterRefused::Ended)
        }
    }
}

/// Why the second token of `account` could not be read, in the store's own words, which name the
/// item and never a value.
fn unreadable(account: &ForgeAccount, e: &crate::secrets::VaultError) -> String {
    format!(
        "purlis could not read the CI permission for {} on {} from the keychain: {}",
        account.login,
        account.host,
        unechoed(e.message.to_string(), &SecretString::from(""))
    )
}

/// **Starts the second sign-in's account out as not known to be free of `workflow`**, before any
/// step that can fail or be abandoned. The second grant may widen the one the everyday token
/// belongs to, and a flow can end in ways that never reach [`keep`] (cancelled, expired, a poll
/// that failed, the app quit): from here on the everyday token is served to no chat until a
/// successful read-back in [`keep`] records what it holds. If the record cannot be written this
/// fails and the flow must not start.
///
/// It also records a code **being asked for** ([`STARTING`]) until [`pending`] records the code
/// itself, so a [`read_back`] made while the forge is asked records nothing.
pub fn begin(host: &HostScope, config_root: &Path, account: &ForgeAccount) -> Result<(), String> {
    begun(host, config_root, account, || {})
}

/// [`begin`], running `between` between its two writes: a test's stand-in for a [`read_back`]
/// that lands there.
#[cfg(any(test, feature = "fenced"))]
pub fn begin_interrupted(
    host: &HostScope,
    config_root: &Path,
    account: &ForgeAccount,
    between: impl FnOnce(),
) -> Result<(), String> {
    begun(host, config_root, account, between)
}

fn begun(
    host: &HostScope,
    config_root: &Path,
    account: &ForgeAccount,
    between: impl FnOnce(),
) -> Result<(), String> {
    if account.kind != Kind::GitHub {
        return Ok(());
    }
    // The code being asked for is recorded first: a [`read_back`] in flight that writes after it
    // records nothing, and one that wrote before it is cleared below (#8676's review).
    let until = now().saturating_add(STARTING_LASTS.as_secs());
    edit_flows(config_root, account, STARTING, Some(until))
        .map_err(|why| format!("{why} Nothing was started."))?;
    between();
    // Should this fail, the entry is left to lapse: it fails closed, and another press may share it.
    unknown_from_now(host, config_root, account)
}

/// [`begin`]'s second half: the account's scopes recorded as not known, if they are recorded.
fn unknown_from_now(
    _host: &HostScope,
    config_root: &Path,
    account: &ForgeAccount,
) -> Result<(), String> {
    if !scopes_recorded(config_root, account)? {
        return Ok(());
    }
    mark_unknown(config_root, account).map_err(|why| format!("{why} Nothing was started."))
}

/// The record's entry for a code being asked of the forge, before [`pending`] names it.
const STARTING: &str = "starting";

/// How long a [`STARTING`] entry counts as a live code when no code follows it (the forge was
/// not reached, or the app quit): longer than asking the forge takes.
const STARTING_LASTS: std::time::Duration = std::time::Duration::from_secs(120);

/// The account field that records each second sign-in's code still approvable: an object of the
/// code the person typed (`user_code`, which names the flow and is no secret) to the time, in
/// seconds since the epoch, after which GitHub has surely let it lapse. **One entry per issued
/// code**: pressing again while an earlier code is live adds a second entry, and each ends only
/// its own.
const FLOW_FIELD: &str = "ci_flows";

/// A little past the code's own lifetime, for the time the forge and this machine disagree about.
const FLOW_SLACK: std::time::Duration = std::time::Duration::from_secs(60);

/// What the record says of codes that may still be approved.
enum Flows {
    /// None: every recorded code has lapsed or ended.
    None,
    /// At least one, the latest of which lapses at this time.
    Until(u64),
    /// The field is there and cannot be read (an entry that is no time, or no object at all). A
    /// code may be live and nothing says when it ends: **fails closed**, as pending.
    Unreadable,
}

fn flows_of(rest: &Map<String, Value>) -> Flows {
    let now = now();
    match rest.get(FLOW_FIELD) {
        None => Flows::None,
        Some(Value::Object(codes)) => {
            let mut latest = 0;
            for until in codes.values() {
                match until.as_u64() {
                    Some(until) => latest = latest.max(until),
                    None => return Flows::Unreadable,
                }
            }
            if latest > now {
                Flows::Until(latest)
            } else {
                Flows::None
            }
        }
        Some(_) => Flows::Unreadable,
    }
}

/// Whether an account's other fields (`rest` of the entry) say a CI-permission code may still be
/// approved on the forge: **any** code unexpired, or a record that cannot be read.
pub(super) fn flow_pending(rest: &Map<String, Value>) -> bool {
    !matches!(flows_of(rest), Flows::None)
}

/// What a person is told when `account`'s sign-in cannot be believed because a CI-permission code
/// may still be approved, or `None` when none can. It says how long to wait, from the record.
pub fn waiting_said(config_root: &Path, account: &ForgeAccount) -> Option<String> {
    let file = read(config_root).ok()?;
    let fields = file
        .accounts
        .iter()
        .find(|value| account_of(value).is_some_and(|a| a.id == account.id))
        .and_then(Value::as_object)?;
    // Once every code has lapsed the app reads the scopes back itself ([`read_back`]); a record
    // that cannot be read never lapses, so only a new sign-in (which rewrites it) ends that wait.
    let (how_long, then) = match flows_of(fields) {
        Flows::None => return None,
        Flows::Until(until) => {
            let minutes = until.saturating_sub(now()).div_ceil(60).max(1);
            let how_long = if minutes == 1 {
                "about a minute".to_string()
            } else {
                format!("about {minutes} minutes")
            };
            (how_long, "purlis then checks the sign-in again by itself")
        }
        Flows::Unreadable => (
            "up to about 15 minutes".to_string(),
            "then sign in again here",
        ),
    };
    Some(format!(
        "A code you started for CI files on {} can still be allowed for {how_long}, so purlis \
         cannot tell what a sign-in as {} may do and gives the account to no chat. Wait until \
         it expires; {then}.",
        account.host, account.login
    ))
}

/// What a flow that ended without a kept token tells the person to do: the wait if a code is
/// still live ([`waiting_said`]), else [`HELD_BACK`].
pub fn held_back(config_root: &Path, account: &ForgeAccount) -> String {
    waiting_said(config_root, account).unwrap_or_else(|| HELD_BACK.to_string())
}

/// **Records that `account`'s CI-permission code `code` stays approvable for `lasts`** (it was
/// started by [`begin`]'s caller). Cancelling the wait or quitting purlis does not end the code at
/// GitHub: approving it later can still widen the everyday grant, and a sign-in made meanwhile
/// would read clean scopes. Until every code has lapsed ([`dead`] says earlier that one has) a
/// sign-in records the account's scopes as not known. A second code never shortens the first's
/// record. If this cannot be written the flow must not be shown.
pub fn pending(
    _host: &HostScope,
    config_root: &Path,
    account: &ForgeAccount,
    code: &str,
    lasts: std::time::Duration,
) -> Result<(), String> {
    if account.kind != Kind::GitHub {
        return Ok(());
    }
    let until = now().saturating_add((lasts + FLOW_SLACK).as_secs());
    edit_flows(config_root, account, code, Some(until))
}

/// **Records that `account`'s CI-permission code `code` is dead** (GitHub said it expired or that
/// the person refused it, or it was used): it alone can be approved no more. Another code may
/// still be live, and then a sign-in is still not believed. The account's scopes stay unknown
/// until a retry reads them back or a new sign-in records them.
pub fn dead(
    _host: &HostScope,
    config_root: &Path,
    account: &ForgeAccount,
    code: &str,
) -> Result<(), String> {
    if account.kind != Kind::GitHub {
        return Ok(());
    }
    edit_flows(config_root, account, code, None)
}

/// Adds `code` lapsing at `until` to the record of codes, or (`None`) retires it, under the one
/// writing lock: lapsed codes are dropped and an empty record is removed. A record that is not an
/// object is **replaced only by a code just issued**; a retirement leaves it, so it keeps
/// counting as pending.
fn edit_flows(
    config_root: &Path,
    account: &ForgeAccount,
    code: &str,
    until: Option<u64>,
) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let fields = file
        .accounts
        .iter_mut()
        .find(|value| account_of(value).is_some_and(|a| a.id == account.id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "That account is not on this machine any more.".to_string())?;
    let mut codes = match fields.get(FLOW_FIELD) {
        None => Map::new(),
        Some(Value::Object(codes)) => codes.clone(),
        Some(_) if until.is_none() => return Ok(()),
        Some(_) => Map::new(),
    };
    match until {
        Some(until) => {
            let kept = codes.get(code).and_then(Value::as_u64).unwrap_or(0);
            codes.insert(code.to_string(), Value::from(until.max(kept)));
            // The code asked for is named now: it stands in for its [`STARTING`] entry.
            if code != STARTING {
                codes.remove(STARTING);
            }
        }
        None => {
            codes.remove(code);
        }
    }
    let now = now();
    // An entry that is no time is kept: it cannot be shown to have lapsed.
    codes.retain(|_, until| until.as_u64().is_none_or(|until| until > now));
    if codes.is_empty() {
        fields.remove(FLOW_FIELD);
    } else {
        fields.insert(FLOW_FIELD.to_string(), Value::Object(codes));
    }
    write(config_root, file)
}

/// Whether the accounts file records scopes for `account` now (what a chat is served by).
fn scopes_recorded(config_root: &Path, account: &ForgeAccount) -> Result<bool, String> {
    let file = read(config_root)?;
    Ok(file
        .accounts
        .iter()
        .filter_map(account_of)
        .find(|a| a.id == account.id)
        .ok_or_else(|| "That account is not on this machine any more.".to_string())?
        .scopes
        .is_some())
}

/// **Keeps the second token** a second sign-in `granted` for `account`, on the person's press.
///
/// Refused, with nothing kept, unless: the account is on GitHub, the grant is for the same login
/// on the same host (the forge says so), and the grant holds `workflow`. Then the everyday token
/// is read back: if it now holds `workflow` too, the forge folded the scopes together and
/// [`Outcome::Folded`] answers with nothing kept. Otherwise the token is written as its own
/// keyring item and [`Outcome::Kept`] answers.
pub fn keep(
    host: &HostScope,
    config_root: &Path,
    keyring: &dyn Store,
    reach: Reach<'_>,
    account: &ForgeAccount,
    code: &str,
    granted: Granted,
) -> Result<Outcome, String> {
    if account.kind != Kind::GitHub {
        return Err(format!(
            "{} has no separate permission for CI files: its one sign-in covers them, and purlis \
             asks you before it pushes one. Nothing was changed.",
            account.host
        ));
    }
    // Whatever the caller did, nothing below can leave the everyday token served on a path that
    // ends early: the account is not known to be clean until the read-back at the end says so.
    unknown_from_now(host, config_root, account)?;
    // The code was approved, so it can fold nothing more in: it alone is retired. Another code the
    // person started earlier may still be live ([`Outcome::KeptAccountHeld`]).
    dead(host, config_root, account, code)?;
    let held_back = held_back(config_root, account);
    let second = granted.access.clone();
    crate::applog::keep_out(&second);
    if let Some(refresh) = &granted.refresh {
        crate::applog::keep_out(refresh);
    }
    if second.expose_secret().is_empty() {
        return Err(format!(
            "{} gave no token, so purlis kept nothing. {held_back}",
            account.host
        ));
    }
    let forge = Forge {
        kind: account.kind,
        host: account.host.clone(),
    };
    let checked = reach(&forge, Arc::new(Checking(second.clone())))
        .map_err(|e| e.to_string())
        .and_then(|transport| check(transport.as_ref(), &forge, true))
        .map_err(|why| unechoed(why, &second))?;
    if checked.login != account.login {
        return Err(format!(
            "The code was confirmed as {} on {}, not as {}, so purlis kept nothing. {held_back} \
             Confirm the code while signed in to GitHub as {}.",
            checked.login, forge.host, account.login, account.login
        ));
    }
    let granted_scopes = granted
        .scopes
        .clone()
        .or(checked.scopes.clone())
        .unwrap_or_default();
    if !grants(Kind::GitHub, &granted_scopes, SCOPE) {
        return Err(format!(
            "{} did not allow {SCOPE}, so purlis kept nothing. {held_back} Allow it on the page GitHub shows.",
            forge.host
        ));
    }

    // Did GitHub keep the two tokens' scopes apart? Read the everyday token back.
    let everyday = token(keyring, account)?.ok_or_else(|| {
        format!(
            "The sign-in to {} as {} ended while GitHub's page was open, so purlis kept nothing. \
             Sign in again.",
            account.host, account.login
        )
    })?;
    let everyday_now = match reach(&forge, Arc::new(Checking(everyday.clone())))
        .map_err(|e| e.to_string())
        .and_then(|transport| check(transport.as_ref(), &forge, true))
    {
        Ok(now) => now,
        Err(why) => {
            // GitHub may have folded `workflow` into the everyday token, and it cannot be read:
            // the account is already recorded as not known ([`begin`]), so it is served to no
            // chat until a read-back succeeds.
            return Err(format!(
                "{} Purlis cannot tell whether the everyday sign-in as {} now allows CI files, so \
                 it gives that sign-in to no chat until it can. Nothing was kept. Try again later.",
                unechoed(why, &everyday),
                account.login
            ));
        }
    };
    // The second token is dropped here, in memory, on every path that does not write it below.
    let Some(scopes) = &everyday_now.scopes else {
        return Err(format!(
            "{} did not say what purlis's everyday sign-in as {} may do, so purlis cannot tell \
             whether it now allows CI files too. Nothing was kept, and a push that changes a CI \
             file stays held. Try again later.",
            forge.host, account.login
        ));
    };
    if grants(Kind::GitHub, scopes, SCOPE) {
        let account = set_scopes(config_root, account, scopes.clone())?;
        crate::forge::refresh::raise_once(&account, &Trouble::EverydayHoldsWorkflow);
        return Ok(Outcome::Folded(account));
    }

    // A clean read-back records what the everyday token holds again, so a retry after an unknown
    // outcome serves it once more, **unless another code is still live**: that one can fold
    // `workflow` in unseen, so the scopes stay unknown until it has lapsed.
    let recorded = write_scopes(config_root, account, Some(scopes.clone()), true)?;
    // Kept as the pair GitHub's reply gave, so it is renewed as the everyday token is: its tokens
    // on purlis's registration last eight hours (#8543).
    let item = pair_of(&granted, None, now());
    keyring
        .set(&service(account), ITEM, &item)
        .map_err(|e| unechoed(e.message.to_string(), &second))?;
    Ok(if recorded.is_some() {
        Outcome::Kept
    } else {
        Outcome::KeptAccountHeld
    })
}

/// What [`read_back`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadBack {
    /// A CI-permission code may still be approved: nothing was asked or recorded.
    Waiting,
    /// The forge said what the everyday token holds, without `workflow`: recorded, so it is
    /// served to chats again. The account as listed now.
    Recorded(ForgeAccount),
    /// The everyday token holds `workflow`: recorded, and it is served to no chat
    /// ([`super::everyday_holds_workflow`]). The account as listed now.
    Folded(ForgeAccount),
    /// The forge said nothing of what the token holds: still not known.
    Unsaid,
}

/// Whether `account`'s scopes are for [`read_back`] to find out: a browser sign-in on GitHub,
/// signed in, whose scopes are not known. A pasted token's are left alone: one that does not say
/// what it may do never will.
pub fn to_read_back(account: &ForgeAccount) -> bool {
    account.kind == Kind::GitHub
        && account.state == State::SignedIn
        && account.scopes.is_none()
        && matches!(account.method, Method::Device | Method::Pkce)
}

/// **Reads back what `account`'s everyday token holds, once no CI-permission code can be approved
/// any more, and records it** (ADR 0128, amendment 2026-12-02). A second sign-in, cancelled or
/// kept while another code was live, leaves the account's scopes not known, and the everyday
/// token is served to no chat. Once every code has lapsed or ended nothing can fold `workflow`
/// in unseen, so the forge's own word on the token is what `keep` would have recorded: the person
/// never has to sign in again for their chats to be served.
pub fn read_back(
    _host: &HostScope,
    config_root: &Path,
    keyring: &dyn Store,
    reach: Reach<'_>,
    account: &ForgeAccount,
) -> Result<ReadBack, String> {
    if waiting_said(config_root, account).is_some() {
        return Ok(ReadBack::Waiting);
    }
    let Some(everyday) = token(keyring, account)? else {
        return Err(format!(
            "the sign-in to {} as {} has no token in the keychain",
            account.host, account.login
        ));
    };
    let forge = Forge {
        kind: account.kind,
        host: account.host.clone(),
    };
    let checked = reach(&forge, Arc::new(Checking(everyday.clone())))
        .map_err(|e| e.to_string())
        .and_then(|transport| check(transport.as_ref(), &forge, true))
        .map_err(|why| unechoed(why, &everyday))?;
    if checked.login != account.login {
        return Err(format!(
            "the sign-in to {} as {} now answers as {}",
            account.host, account.login, checked.login
        ));
    }
    let Some(scopes) = checked.scopes else {
        return Ok(ReadBack::Unsaid);
    };
    if grants(Kind::GitHub, &scopes, SCOPE) {
        let account = set_scopes(config_root, account, scopes)?;
        crate::forge::refresh::raise_once(&account, &Trouble::EverydayHoldsWorkflow);
        return Ok(ReadBack::Folded(account));
    }
    // Under the one writing lock: a code asked for since the check above keeps it unknown.
    Ok(
        match write_scopes(config_root, account, Some(scopes), true)? {
            Some(account) => ReadBack::Recorded(account),
            None => ReadBack::Waiting,
        },
    )
}

/// What a sign-in's `account` is told when its scopes are not known.
pub fn scopes_unknown_said(config_root: &Path, account: &ForgeAccount) -> String {
    // A code still approvable is the cause, and signing in again records unknown again: say wait.
    if let Some(wait) = waiting_said(config_root, account) {
        return wait;
    }
    if matches!(account.method, Method::Pat | Method::Import) {
        // A pasted token (a fine-grained one never says) has no sign-in to repeat.
        return format!(
            "purlis cannot check what the token for {} on {} may do, so it may allow CI files \
             ({SCOPE}) and purlis does not give it to your chats. Use a token or a sign-in that \
             says what it may do.",
            account.login, account.host
        );
    }
    format!(
        "{} did not say what purlis's sign-in as {} may do, so it may allow CI files ({SCOPE}) and \
         purlis does not give it to your chats. Sign in again here to check it.",
        account.host, account.login
    )
}

/// Marks `account`'s scopes as not known, so it is served to no chat until a read-back says what
/// it holds, and says so in a Notice.
fn mark_unknown(config_root: &Path, account: &ForgeAccount) -> Result<(), String> {
    let account = clear_scopes(config_root, account)?;
    crate::forge::refresh::raise_once(&account, &Trouble::ScopesUnknown);
    Ok(())
}

/// What the person does when `account`'s everyday token holds `workflow` and purlis therefore
/// serves it to no chat ([`super::everyday_holds_workflow`]).
pub fn needs_narrower_sign_in(account: &ForgeAccount) -> String {
    format!(
        "GitHub added permission to push CI files ({SCOPE}) to purlis's sign-in to {} as {}, so \
         purlis does not give it to your chats. Revoke purlis under Settings › Applications › \
         Authorized OAuth Apps on {}, then sign in again here without allowing CI files.",
        account.host, account.login, account.host
    )
}

/// Deletes the second token of `account`, if there is one. Called wherever the everyday token's
/// item is deleted, so a signed-out account leaves nothing behind.
pub(super) fn remove(keyring: &dyn Store, account: &ForgeAccount) -> Result<(), String> {
    keyring
        .delete(&service(account), ITEM)
        .map(|_| ())
        .map_err(|e| {
            format!(
                "purlis could not delete the CI permission from the keychain: {}",
                e.message
            )
        })
}

/// `account` with `scopes` recorded as what the forge says it holds.
fn set_scopes(
    config_root: &Path,
    account: &ForgeAccount,
    scopes: Vec<String>,
) -> Result<ForgeAccount, String> {
    write_scopes(config_root, account, Some(scopes), false)?
        .ok_or_else(|| "That account is not on this machine any more.".to_string())
}

/// `account` with its scopes recorded as not known.
pub(super) fn clear_scopes(
    config_root: &Path,
    account: &ForgeAccount,
) -> Result<ForgeAccount, String> {
    write_scopes(config_root, account, None, false)?
        .ok_or_else(|| "That account is not on this machine any more.".to_string())
}

fn write_scopes(
    config_root: &Path,
    account: &ForgeAccount,
    scopes: Option<Vec<String>>,
    unless_pending: bool,
) -> Result<Option<ForgeAccount>, String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let at = file
        .accounts
        .iter()
        .position(|value| account_of(value).is_some_and(|a| a.id == account.id))
        .ok_or_else(|| "That account is not on this machine any more.".to_string())?;
    let Some(Value::Object(fields)) = file.accounts.get_mut(at) else {
        return Err("That account is not on this machine any more.".to_string());
    };
    if unless_pending && flow_pending(fields) {
        return Ok(None);
    }
    match scopes {
        Some(scopes) => {
            fields.insert(
                "scopes".to_string(),
                serde_json::to_value(&scopes).unwrap_or(Value::Null),
            );
        }
        None => {
            fields.remove("scopes");
        }
    }
    let updated = account_of(&file.accounts[at])
        .ok_or_else(|| "That account is not on this machine any more.".to_string())?;
    write(config_root, file)?;
    // What it was told of this account was about the scopes before: told afresh if it holds again.
    crate::forge::refresh::forget_raised(&account.id);
    Ok(Some(updated))
}
