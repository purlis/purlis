// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0
//! **The profiles whose sign-in on a pool's runner ended** (#10438): its harness could not renew
//! it, so every chat there on that profile stops until the person signs in again. The window says
//! it once for each pool, in the Notice of `pools_sign_in_again`, whatever number of chats stopped.
//!
//! - **A chat's own harness says so**, by its own category of the error that ended its turn
//!   ([`purlis_core::state::Detail::sign_in_refused`]), never what it printed.
//! - **It goes with a sign-in or a sign-out purlis saw through, or once a chat there ends a turn**,
//!   which its harness does only signed in. The harness's own word on whether it is signed in is
//!   not taken: it reads the sign-in it keeps, and does not ask whether that still works.
//! - **A sign-out is no sign-in that ended**: after one, an open chat's refused turn says nothing
//!   until the profile is signed in again, or a turn that began since the sign-out ends.
//! - **Kept in memory alone**: after a relaunch the next refused turn says it again.
//! - A chat still on a runner that drains says nothing of the pool's own: another holds that one's
//!   sign-ins. Nor does a sign-in on the pool restart such a chat ([`may_drain`], #10687).
//! - **A refusal of a chat from before the last sign-in waits for the look at its pool** (#10688):
//!   it names nothing where the pool's runner says the profile is signed in ([`look`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use purlis_core::hookwire::Report;

use crate::chats::{Looked, SignInHeard};

/// By pool, its profiles.
static ENDED: Mutex<BTreeMap<String, BTreeSet<String>>> = Mutex::new(BTreeMap::new());

/// The profiles signed out of a pool, by pool and profile, each with the conversations a turn began
/// in since.
type SignedOut = BTreeMap<(String, String), BTreeSet<String>>;

/// How often each profile was found signed in again on a pool, by pool and profile: what tells a
/// [`Refusal`] that one came after it.
static SIGN_INS: Mutex<BTreeMap<(String, String), u64>> = Mutex::new(BTreeMap::new());

fn sign_ins() -> MutexGuard<'static, BTreeMap<(String, String), u64>> {
    SIGN_INS.lock().unwrap_or_else(PoisonError::into_inner)
}

static SIGNED_OUT: Mutex<SignedOut> = Mutex::new(BTreeMap::new());

fn signed_out_of() -> MutexGuard<'static, SignedOut> {
    SIGNED_OUT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ended() -> MutexGuard<'static, BTreeMap<String, BTreeSet<String>>> {
    ENDED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **Hears `report` of a chat of `chats`**, as [`crate::chats::Chats::heard_own_work`] does: its
/// harness was refused for its sign-in, or ended a turn. `reached` is the runner its link reached
/// ([`crate::hooks::reached_over_the_link`]).
///
/// Where the chat's pool is `to_be_asked` whether the profile is signed in there, as
/// [`crate::chats::Chats::heard_own_work`] answered, a refusal is not named yet: it is answered,
/// for [`look`] to name or drop.
#[must_use = "a refusal its pool is to be asked about is named by the look alone"]
pub fn heard(
    chats: &crate::chats::Chats,
    report: &Report,
    now: Option<&str>,
    reached: Option<&str>,
    to_be_asked: bool,
) -> Option<Refusal> {
    let said = crate::chats::sign_in_heard(report, now);
    let began = report.event == purlis_core::state::Event::UserPromptSubmit
        && report.agent.is_none()
        && !signed_out_of().is_empty();
    if said.is_none() && !began {
        return None;
    }
    let (pool, profile) = chats
        .pool_of(report.chat)
        .zip(chats.profile_of(report.chat))?;
    let Some(said) = said else {
        turn_began(&pool, &profile, now);
        return None;
    };
    // Most turns end with nothing named: those read no file.
    if said == SignInHeard::Works && !is_ended(&pool, &profile) && !is_signed_out(&pool, &profile) {
        return None;
    }
    if chats
        .pools_in()
        .is_some_and(|config| drains(&config, reached))
    {
        return None;
    }
    match said {
        SignInHeard::Refused if to_be_asked && !cfg!(test) => {
            return Some(Refusal::of(pool, profile));
        }
        SignInHeard::Refused => refused_on(&pool, &profile),
        SignInHeard::Works => works_on(&pool, &profile, now),
    }
    None
}

/// A profile's sign-in refused on a pool, not named yet: the pool is to be asked first ([`heard`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The pool, then the profile.
    of: (String, String),
    /// The sign-ins of it seen before the refusal ([`SIGN_INS`]).
    after: Option<u64>,
}

impl Refusal {
    fn of(pool: String, profile: String) -> Self {
        let of = (pool, profile);
        let after = sign_ins().get(&of).copied();
        Self { of, after }
    }

    /// Names it, as one its pool was not asked about is; not where the profile was signed in
    /// while the pool was asked, since it was refused on the sign-in before that one.
    pub fn name(&self) {
        if sign_ins().get(&self.of).copied() == self.after {
            refused_on(&self.of.0, &self.of.1);
        }
    }
}

/// **The look at the pool of chat `session` of `chats`, refused for its sign-in at its first turn
/// since one was made** ([`crate::chats::Chats::carry_on_where_signed_in`]): `refusal` is named
/// only where `signed_in` does not say that the profile is signed in there (#10688).
pub fn look(
    chats: &crate::chats::Chats,
    session: u32,
    refusal: Option<&Refusal>,
    signed_in: impl FnOnce(&str, &str) -> bool,
) -> Looked {
    let looked = chats.carry_on_where_signed_in(session, signed_in);
    if looked == Looked::NotSignedIn
        && let Some(refusal) = refusal
    {
        refusal.name();
    }
    looked
}

/// A turn began in `conversation` on `profile`, on pool `pool`: noted where the profile was signed
/// out, since only a turn that began after that shows it signed in again.
fn turn_began(pool: &str, profile: &str, conversation: Option<&str>) {
    let mut out = signed_out_of();
    if let Some((began, conversation)) = out
        .get_mut(&(pool.to_owned(), profile.to_owned()))
        .zip(conversation)
    {
        began.insert(conversation.to_owned());
    }
}

fn is_signed_out(pool: &str, profile: &str) -> bool {
    signed_out_of().contains_key(&(pool.to_owned(), profile.to_owned()))
}

/// A turn of `conversation` ended on `profile`, on pool `pool`, as only one signed in does: one
/// already under way at a sign-out had its answer before it.
fn works_on(pool: &str, profile: &str, conversation: Option<&str>) {
    let under_way_at_a_sign_out = signed_out_of()
        .get(&(pool.to_owned(), profile.to_owned()))
        .is_some_and(|began| conversation.is_none_or(|said| !began.contains(said)));
    if !under_way_at_a_sign_out {
        signed_in(pool, profile);
    }
}

/// Whether the runner a link reached is one kept draining, a native SSH host's too. A cluster
/// pool's one runner never drains.
fn drains(config: &Path, reached: Option<&str>) -> bool {
    reached.is_some_and(|reached| {
        kept_draining(config).is_ok_and(|kept| kept.iter().any(|(_, one)| one == reached))
    })
}

/// **Whether a chat of pool `pool` may be on a runner kept draining** (#10687), as [`drains`]
/// tells one by the runner its link `reached`. Every doubt is a yes, since what asks would end the
/// chat's run: a link that is down or does not say, while the pool has a runner draining, and a
/// file that could not be read.
pub(crate) fn may_drain(config: &Path, pool: &str, reached: Option<&str>) -> bool {
    !cfg!(test)
        && kept_draining(config).map_or(true, |kept| {
            kept.iter().any(|(of, one)| match reached {
                Some(reached) => one == reached,
                None => of == pool,
            })
        })
}

/// Each runner kept draining, a native SSH host's older versions too: its pool, and what a link to
/// it reaches.
fn kept_draining(config: &Path) -> Result<Vec<(String, String)>, purlis_core::runners::Refused> {
    use purlis_core::runners;
    let docker = runners::draining(config)?;
    let hosts = runners::host_draining(config)?;
    Ok(docker
        .iter()
        .map(|one| (one.pool().to_owned(), one.reached()))
        .chain(hosts.iter().map(|one| (one.name.clone(), one.reached())))
        .collect())
}

fn is_ended(pool: &str, profile: &str) -> bool {
    ended()
        .get(pool)
        .is_some_and(|names| names.contains(profile))
}

/// `profile`'s sign-in on pool `pool` was refused: the window is told where that is new, and not
/// where the person signed it out.
fn refused_on(pool: &str, profile: &str) {
    if is_signed_out(pool, profile) {
        return;
    }
    let new = ended()
        .entry(pool.to_owned())
        .or_default()
        .insert(profile.to_owned());
    if new {
        purlis_core::runners::tell_of_sign_ins();
    }
}

/// **`profile` is signed in again on pool `pool`**: named no more, until it is refused again.
pub fn signed_in(pool: &str, profile: &str) {
    *sign_ins()
        .entry((pool.to_owned(), profile.to_owned()))
        .or_default() += 1;
    signed_out_of().remove(&(pool.to_owned(), profile.to_owned()));
    named_no_more(pool, profile);
}

/// **The person signed `profile` out of pool `pool`**: named no more, and not by the turns its open
/// chats are refused from now on.
pub fn signed_out(pool: &str, profile: &str) {
    signed_out_of().insert((pool.to_owned(), profile.to_owned()), BTreeSet::new());
    named_no_more(pool, profile);
}

fn named_no_more(pool: &str, profile: &str) {
    let named = {
        let mut held = ended();
        let named = held
            .get_mut(pool)
            .is_some_and(|names| names.remove(profile));
        held.retain(|_, names| !names.is_empty());
        named
    };
    if named {
        purlis_core::runners::tell_of_sign_ins();
    }
}

/// **The profiles whose sign-in ended, by pool**, of the pools `kept` on this machine, each with the
/// profiles chosen for it where some were: a profile taken off its pool since is left out.
pub fn on<'a>(
    kept: impl IntoIterator<Item = (&'a str, Option<&'a [String]>)>,
) -> BTreeMap<String, Vec<String>> {
    let held = ended();
    kept.into_iter()
        .filter_map(|(pool, chosen)| {
            let names: Vec<String> = held
                .get(pool)?
                .iter()
                .filter(|name| chosen.is_none_or(|chosen| chosen.contains(name)))
                .cloned()
                .collect();
            (!names.is_empty()).then(|| (pool.to_owned(), names))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
