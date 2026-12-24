// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Native SSH hosts in `runners.json`** (#10266, rulings 1, 2 and 7 on #7180): a pool that is a
//! machine reached over SSH, with purlis installed there and each chat a process of its own, and
//! no container.
//!
//! - **The pool** ([`HostPool`]): `{"name", "kind": "ssh-host", "route", "identity"?, "hostKey",
//!   "profiles"?}`: the machine as `ssh://[user@]host[:port]`, and the one host key the person
//!   confirmed for it, which every connection is held to.
//! - **Its runner** ([`HostKept`]): `{"name", "pool": "ssh-host", "version", "binary", "device",
//!   "key", "paired"}`: the purlis installed there (`crate::runnerinstall`) and what its pairing
//!   answered.
//!
//! Nothing here signs in: how is the person's own ssh, its agent and its settings. The key file
//! `identity` names is a path, never a key.

use std::path::Path;

use purlis_session_protocol::hostlink::Pinned;

use super::{Held, Locked, Refused, load, same_device, same_pin, usable_pool_name, write};
use crate::sshroute::{HostKey, Route};

/// The kind of a native SSH host, in its pool's row and its runner's.
pub const SSH_HOST: &str = "ssh-host";

/// **A native SSH host on this machine's list of pools, as the person added it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPool {
    name: String,
    route: Route,
    host_key: HostKey,
    /// The profiles chosen for it, as a Docker pool's are; `None` where none were.
    pub(super) profiles: Option<Vec<String>>,
}

impl HostPool {
    /// The pool `name` on the machine at `route`, which must show `host_key`.
    pub fn new(name: &str, route: Route, host_key: HostKey) -> Result<HostPool, Refused> {
        usable_pool_name(name).map_err(Refused::Other)?;
        if let Some(socket) = route.socket() {
            return Err(Refused::Other(format!(
                "a machine that runs chats without Docker is named with no socket: leave out \
                 {socket}"
            )));
        }
        Ok(HostPool {
            name: name.to_owned(),
            route,
            host_key,
            profiles: None,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The machine, and as whom.
    #[must_use]
    pub fn route(&self) -> &Route {
        &self.route
    }

    /// The host key the person confirmed for it.
    #[must_use]
    pub fn host_key(&self) -> &HostKey {
        &self.host_key
    }

    /// The same pool on the machine at `route`, which must show `host_key` (#10265).
    pub fn reached_by(&self, route: Route, host_key: HostKey) -> Result<HostPool, Refused> {
        Ok(HostPool {
            profiles: self.profiles.clone(),
            ..HostPool::new(&self.name, route, host_key)?
        })
    }

    /// The profiles chosen for it, if any were.
    #[must_use]
    pub fn profiles(&self) -> Option<&[String]> {
        self.profiles.as_deref()
    }
}

/// **The purlis that runs a native SSH host's chats**: what was installed there and paired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKept {
    /// Its pool's name, which it is called by.
    pub name: String,
    pub version: String,
    /// `<config>/server/<version>/purlis` on that machine.
    pub binary: String,
    pub pinned: Pinned,
    /// When it was paired, in seconds since the epoch.
    pub paired: u64,
}

/// The native SSH hosts added under `config_root`, in the order they were added.
pub fn host_pools(config_root: &Path) -> Result<Vec<HostPool>, Refused> {
    Ok(load(config_root)?.hosts)
}

/// The runners of the native SSH hosts kept under `config_root`.
pub fn host_runners(config_root: &Path) -> Result<Vec<HostKept>, Refused> {
    Ok(load(config_root)?.host_runners)
}

/// The native SSH host `name` and its runner: `None` where no such pool is one, and refused where
/// one is but its runner is not kept.
pub fn host_runner_for(
    config_root: &Path,
    name: &str,
) -> Result<Option<(HostPool, HostKept)>, Refused> {
    let held = load(config_root)?;
    let Some(pool) = held.hosts.into_iter().find(|pool| pool.name == name) else {
        return Ok(None);
    };
    let kept = held
        .host_runners
        .into_iter()
        .find(|kept| kept.name == name)
        .ok_or_else(|| {
            Refused::Other(format!(
                "pool {name} has no purlis paired on its machine, so nothing was started; remove \
                 the pool and add it again"
            ))
        })?;
    Ok(Some((pool, kept)))
}

/// **Keeps the native SSH host `pool` and its runner `kept` together, once**, under `locked`,
/// for the desktop that is `ours`: refused where a pool or runner of the name is kept, and where
/// the runner answered with this desktop's own device id or key, or another kept runner's.
pub fn keep_host_locked(
    config_root: &Path,
    pool: &HostPool,
    kept: &HostKept,
    ours: &Pinned,
    locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let name = pool.name();
    if held.names(name) {
        return Err(taken(name));
    }
    let answered = &kept.pinned;
    if same_device(&answered.device, &ours.device) || answered.key == ours.key {
        return Err(Refused::Other(format!(
            "{} answered with this machine's own device id or link key, so purlis did not add it",
            pool.route().host()
        )));
    }
    if let Some(other) = held_at(&held, answered) {
        return Err(already(pool, &other));
    }
    if let Err(why) = crate::poolcode::forget_locked(config_root, name, locked) {
        tracing::warn!("purlis: an earlier pool {name}'s code settings are kept: {why}");
    }
    held.hosts.push(pool.clone());
    held.host_runners.push(kept.clone());
    write(config_root, &held)
}

/// **Has the native SSH host `pool` reached as it says from now on** (#10265): its route and host
/// key alone change. The caller has shown that the machine there answers as `kept`; refused, with
/// nothing changed, where the pool is gone or its runner is another by now.
pub fn reach_at(config_root: &Path, pool: &HostPool, kept: &HostKept) -> Result<(), Refused> {
    let _locked = super::lock(config_root);
    let mut held = load(config_root)?;
    let runs = held.host_runners.iter().any(|one| one == kept);
    let at = held.hosts.iter().position(|one| one.name == pool.name);
    let Some(at) = at.filter(|_| runs && kept.name == pool.name) else {
        return Err(Refused::Other(format!(
            "pool {} was removed or added again meanwhile, so nothing was changed",
            pool.name
        )));
    };
    held.hosts[at] = held.hosts[at].reached_by(pool.route.clone(), pool.host_key.clone())?;
    write(config_root, &held)
}

/// The pool or runner kept whose machine answers as `answered`, by its name.
pub fn pool_at(config_root: &Path, answered: &Pinned) -> Result<Option<String>, Refused> {
    Ok(held_at(&load(config_root)?, answered))
}

/// Whether the machine that answers as `answered` is a pool here already, said as the refusal to
/// add it as `pool`.
pub fn no_pool_yet(config_root: &Path, pool: &HostPool, answered: &Pinned) -> Result<(), Refused> {
    match pool_at(config_root, answered)? {
        Some(other) => Err(already(pool, &other)),
        None => Ok(()),
    }
}

fn held_at(held: &Held, answered: &Pinned) -> Option<String> {
    held.pins()
        .find(|(_, pinned)| {
            same_pin(pinned, answered)
                || same_device(&pinned.device, &answered.device)
                || pinned.key == answered.key
        })
        .map(|(name, _)| name.to_owned())
}

fn already(pool: &HostPool, other: &str) -> Refused {
    Refused::Other(format!(
        "{} is already pool {other}, so purlis did not add it again",
        pool.route().host()
    ))
}

/// Whether a pool or runner named `name` is kept, said as a refusal.
pub fn name_free(config_root: &Path, name: &str) -> Result<(), Refused> {
    if load(config_root)?.names(name) {
        Err(taken(name))
    } else {
        Ok(())
    }
}

fn taken(name: &str) -> Refused {
    Refused::Other(format!(
        "a pool or a runner named {name} is on this machine already; name the pool otherwise"
    ))
}

pub(super) fn pool_to_row(pool: &HostPool) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": pool.name,
        "kind": SSH_HOST,
        "route": pool.route.spelled(),
        "hostKey": pool.host_key.spelled(),
    });
    if let Some(identity) = pool.route.identity() {
        row["identity"] = identity.display().to_string().into();
    }
    if let Some(profiles) = &pool.profiles {
        row["profiles"] = profiles.clone().into();
    }
    row
}

/// [`pool_to_row`]'s row read: exactly its keys, each as it writes them.
pub(super) fn pool_from_row(row: &serde_json::Value) -> Option<HostPool> {
    let fields = row.as_object()?;
    if fields.keys().any(|key| {
        !matches!(
            key.as_str(),
            "name" | "kind" | "route" | "identity" | "hostKey" | "profiles"
        )
    }) {
        return None;
    }
    let text = |key: &str| fields.get(key)?.as_str();
    let route = Route::parse(text("route")?).ok()?;
    let route = match fields.get("identity") {
        None => route,
        Some(identity) => route.with_identity(Path::new(identity.as_str()?)).ok()?,
    };
    let mut pool =
        HostPool::new(text("name")?, route, HostKey::parse(text("hostKey")?).ok()?).ok()?;
    if let Some(profiles) = fields.get("profiles") {
        pool.profiles = Some(super::profiles_from_row(profiles)?);
    }
    Some(pool)
}

pub(super) fn runner_to_row(kept: &HostKept) -> serde_json::Value {
    serde_json::json!({
        "name": kept.name,
        "pool": SSH_HOST,
        "version": kept.version,
        "binary": kept.binary,
        "device": kept.pinned.device,
        "key": crate::runnerlink::hex_of(kept.pinned.key.as_bytes()),
        "paired": kept.paired,
    })
}

/// [`runner_to_row`]'s row read: exactly its keys. Its binary is written into the command a link
/// runs, so it is held to the plain path an install makes.
pub(super) fn runner_from_row(row: &serde_json::Value) -> Option<HostKept> {
    let fields = row.as_object()?;
    if fields.len() != 7 {
        return None;
    }
    let text = |key: &str| fields.get(key)?.as_str();
    let (name, version, binary) = (text("name")?, text("version")?, text("binary")?);
    usable_pool_name(name).ok()?;
    text("pool").filter(|kind| *kind == SSH_HOST)?;
    let installed = format!(
        "/{}/{version}/{}",
        crate::runnerinstall::SERVER_DIR,
        crate::runnerinstall::BINARY
    );
    if !crate::runnerinstall::a_version(version)
        || !crate::runnerinstall::a_plain_path(binary)
        || !binary.ends_with(&installed)
    {
        return None;
    }
    let pinned = crate::runnerlink::from_line(
        &serde_json::json!({ "device": text("device")?, "key": text("key")? }).to_string(),
    )
    .ok()?;
    Some(HostKept {
        name: name.to_owned(),
        version: version.to_owned(),
        binary: binary.to_owned(),
        pinned,
        paired: fields.get("paired")?.as_u64()?,
    })
}

#[cfg(test)]
pub(crate) mod tests;
