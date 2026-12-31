// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Adding a native SSH host** (#10266, rulings 1 and 2 on #7180): the one way to it, from Pool
//! setup and from `purlis pool add --native`. The machine is met, its host key held to the
//! fingerprint the person confirmed, and its driver makes it ready
//! ([`crate::driver::OnSshHost`]). Nothing is trusted unseen and nothing signs in before that.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_session_protocol::hostlink::Pinned;

use crate::driver::{Asset, Driver as _, FindAsset, Here, OnSshHost};
use crate::forge::hostroute::credential::Ask;
use crate::profilestore::installs::OverHttps;
use crate::runnerinstall::release;
use crate::runners::{HostKept, HostPool, Refused, sshhost};
use crate::sshroute::connect::{self, Finding};
use crate::sshroute::{self, HostKey, Route};

/// A native SSH host to add, as the person asked for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Native {
    pub name: String,
    /// `ssh://[user@]host[:port]`.
    pub on: String,
    /// The key file to sign in with, where one was named; else the person's agent and settings.
    pub identity: Option<String>,
    /// The fingerprint of the machine's host key, as the person checked it.
    pub trust: Option<String>,
}

/// **The purlis of this desktop's own version**, a dev build's its own dev build, from its
/// release, for whichever platform a machine turns out to be.
pub fn this_versions_asset() -> FindAsset {
    Arc::new(|target| {
        let (verified, bytes) = release::asset(
            &OverHttps,
            release::PUBLIC_KEY,
            crate::adopt::release_version(),
            target,
        )?;
        Ok(Asset {
            verified,
            bytes: Arc::new(bytes),
        })
    })
}

/// **Adds the machine `asked` names**, for the desktop `desktop`: refused with the key it shows
/// where the person has confirmed none, or another.
pub fn create(
    config: &Path,
    asked: &Native,
    desktop: &Pinned,
    asset: FindAsset,
) -> Result<(), Refused> {
    sshhost::name_usable(config, asked.name.trim())?;
    let Met {
        ssh,
        settings_in,
        route,
        key,
    } = met(&asked.on, asked.identity.as_deref())?;
    confirmed(&route, &key, asked.trust.as_deref())?;
    let pool = HostPool::new(asked.name.trim(), route, key)?;
    OnSshHost::adding(Here::with_no_program(config), pool, asset)
        .through(ssh, settings_in)
        .prepare(desktop)
}

/// A machine met: the key it shows, and what met it.
struct Met {
    ssh: PathBuf,
    settings_in: PathBuf,
    route: Route,
    key: HostKey,
}

/// **The machine at `on`, met**: ssh reads the key it shows and signs in with nothing.
fn met(on: &str, identity: Option<&str>) -> Result<Met, Refused> {
    let found = |finding: Finding| Refused::Other(super::connect_said(&finding));
    let identity = identity.map(str::trim).filter(|named| !named.is_empty());
    let route = super::connecting::route_of(on.trim(), identity.map(Path::new)).map_err(found)?;
    let ssh = sshroute::ssh_here().map_err(Refused::Other)?;
    let (_, settings_in) = sshroute::pool::folders().map_err(found)?;
    let resolved = connect::resolve_native(&ssh, &route).map_err(found)?;
    connect::reachable(&route, &resolved).map_err(found)?;
    let key = connect::meet(&ssh, &route, &resolved, &settings_in).map_err(found)?;
    Ok(Met {
        ssh,
        settings_in,
        route,
        key,
    })
}

/// **The host key the machine at `on` shows**, for the person to check there before they confirm
/// it for a pool named `name`, which is refused before the machine is met where no pool may have it.
/// With the key, what is said of it by what the person's own ssh knows of the machine. Nothing is
/// kept.
pub fn key_shown(config: &Path, name: &str, on: &str) -> Result<(HostKey, String), Refused> {
    sshhost::name_usable(config, name.trim())?;
    let met = meet(on, None)?;
    let host = Route::parse(on).map_or_else(|_| on.to_owned(), |route| route.host().to_owned());
    let says = super::connecting::key_says(&met, &host);
    Ok((met.key, says))
}

/// **[`key_shown`], with the key the person's own ssh knows for the machine**: what a change of a
/// pool's connection shows (#10265).
pub fn meet(on: &str, identity: Option<&str>) -> Result<super::connecting::Met, Refused> {
    let met = met(on, identity)?;
    let home = crate::envvar::var_os("HOME").map(PathBuf::from);
    let known = connect::resolve_native(&met.ssh, &met.route)
        .ok()
        .map(|resolved| connect::known_to_the_person(&resolved, home.as_deref(), &met.key))
        .unwrap_or_default();
    Ok(super::connecting::Met {
        key: met.key,
        known: known.key,
        revoked: known.revoked,
        authority: known.authority,
    })
}

/// **The native SSH host `name`, reached at `on` instead** (#10265), met there and held to
/// `trust`, the fingerprint the person confirmed; and its runner. Nothing is kept: the caller
/// links to that runner there ([`OnSshHost::reached_as`]), so another machine is never taken for
/// the pool's, and then keeps it ([`sshhost::reach_at`]).
pub fn another_way(
    config: &Path,
    name: &str,
    on: &str,
    identity: Option<&str>,
    trust: &str,
) -> Result<(HostPool, HostKept), Refused> {
    let (pool, kept) = crate::runners::host_runner_for(config, name)?.ok_or_else(|| {
        Refused::Other(format!(
            "no pool named {} is a machine reached over SSH here",
            crate::shown::short(name)
        ))
    })?;
    let met = met(on, identity)?;
    confirmed(&met.route, &met.key, Some(trust))?;
    Ok((pool.reached_by(met.route, met.key)?, kept))
}

/// **Removes the native SSH host `name`**: `unpair` has its host forget this desktop, its
/// machine's service manager stops the host and every chat on it, and the pool is forgotten here
/// whatever the machine answers. What may be left there is said, with what removes it.
pub fn remove(
    config: &Path,
    name: &str,
    unpair: &dyn Fn(&HostPool, &HostKept) -> Result<(), String>,
) -> Result<Option<String>, Refused> {
    let kept = crate::runners::host_runner_for(config, name);
    let left = match &kept {
        Ok(Some((pool, kept))) => {
            let driver = OnSshHost::of(Here::with_no_program(config), name);
            // First: whatever else the machine then refuses, it can reach no forge by itself.
            let forgot = driver.forge_credential(&Ask::RevokeAll);
            let unpaired = unpair(pool, kept);
            let taken = driver.take_back();
            let left = left_there(pool, kept, taken, unpaired);
            match forgot {
                Ok(_) => left,
                Err(why) => Some(token_left(pool, &why, left)),
            }
        }
        _ => None,
    };
    crate::runners::forget_pool_locked(config, name, &crate::runners::lock(config))?;
    Ok(left)
}

/// What is said where the machine did not say it forgot its forge credentials: the token is the
/// person's to end on the forge.
fn token_left(pool: &HostPool, why: &Refused, left: Option<String>) -> String {
    let host = pool.route().host();
    let token = format!(
        "If you gave {host} a forge token, it may still be there: {why}. Revoke the token on the \
         forge."
    );
    match left {
        Some(left) => format!("{left} {token}"),
        None => token,
    }
}

/// What stays on the machine, and what removes it: its service where it was not `taken` back, else
/// this desktop among its peers where the host was not `unpaired`.
fn left_there(
    pool: &HostPool,
    kept: &HostKept,
    taken: Result<(), Refused>,
    unpaired: Result<(), String>,
) -> Option<String> {
    let host = pool.route().host();
    if let Err(why) = taken {
        return Some(format!(
            "purlis could not stop its service on {host}, so it and its chats may still run \
             there: {why}. To remove it, run this there: {} serve --remove",
            kept.binary
        ));
    }
    let why = unpaired.err()?;
    Some(format!(
        "purlis stopped its service on {host}, but {host} still keeps this machine as one it was \
         paired with: {why}. To clear that, add {host} again and then remove it."
    ))
}

/// Whether `trust` is the fingerprint of `key`, which the machine shows: refused, saying the key
/// to check, where none was given, and naming both where another was.
fn confirmed(route: &Route, key: &HostKey, trust: Option<&str>) -> Result<(), Refused> {
    let (host, shows) = (route.host(), key.fingerprint());
    match trust.map(str::trim) {
        Some(trust) if trust == shows => Ok(()),
        Some(trust) => Err(Refused::Other(format!(
            "{host} shows the key {shows}, not {}, which you confirmed. Check the key it shows \
             now before you add it.",
            crate::shown::short(trust)
        ))),
        None => Err(Refused::Other(format!(
            "{host} shows the key {shows} ({}). Check it on {host}: ssh-keygen -lf {} prints it \
             there. If it is the same, run this again with --trust {shows}.",
            key.algorithm(),
            key.file_there()
        ))),
    }
}

#[cfg(test)]
mod tests;
