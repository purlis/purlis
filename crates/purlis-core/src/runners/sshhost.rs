// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Native SSH hosts in `runners.json`** (#10266, rulings 1, 2 and 7 on #7180): a pool that is a
//! machine reached over SSH, with purlis installed there and each chat a process of its own, and
//! no container.
//!
//! - **The pool** ([`HostPool`]): `{"name", "kind": "ssh-host", "route", "identity"?, "hostKey",
//!   "profiles"?}` and each limit the person set, by its key: the machine as
//!   `ssh://[user@]host[:port]`, and the one host key the person confirmed for it, which every
//!   connection is held to. Its limits are any pool's (#10847), but for those that shape a runner
//!   and the wait for a cluster to vouch.
//! - **Its runner** ([`HostKept`]): `{"name", "pool": "ssh-host", "version", "binary", "device",
//!   "key", "paired", "landlock"?, "landlockNow"?, "draining"?}`: the purlis installed there
//!   (`crate::runnerinstall`), what its pairing answered, the older Landlock version its host was
//!   told where its kernel had one (#10268), and the one that kernel had as a link was last made,
//!   where that is another, `null` where it could not be read (#10424). After an update a pool has
//!   several, one a version (#10269): the one that takes its new chats, and each older one
//!   `"draining": true` until its chats end. They are one machine, so they answer with **one
//!   device id and one key**, and only [`HostKept::runner_name`] tells them apart.
//!
//! Nothing here signs in: how is the person's own ssh, its agent and its settings. The key file
//! `identity` names is a path, never a key.

use std::path::Path;

use purlis_session_protocol::hostlink::Pinned;

use super::{Held, Locked, Refused, load, same_device, same_pin, usable_pool_name, write};
use crate::poollimits::{Chosen, PoolKind, RefusedValue};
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
    /// The limits the person set for it (#10847).
    pub(super) chosen: Box<Chosen>,
    /// Values in its row its limits can't be, each following purlis's default (#4381).
    pub(super) refused_limits: Vec<RefusedValue>,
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
            chosen: Box::default(),
            refused_limits: Vec::new(),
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
            chosen: self.chosen.clone(),
            refused_limits: self.refused_limits.clone(),
            ..HostPool::new(&self.name, route, host_key)?
        })
    }

    /// A digest of what defines it for a standing yes (#10267): its name, the machine and as whom,
    /// and the host key confirmed for it. Its profiles and its limits are no part of where a value
    /// goes.
    #[must_use]
    pub fn definition_digest(&self) -> String {
        use sha2::{Digest as _, Sha256};
        let defined = serde_json::json!([
            SSH_HOST,
            self.name,
            self.route.spelled(),
            self.route.identity().map(|file| file.display().to_string()),
            self.host_key.spelled(),
        ]);
        data_encoding::HEXLOWER.encode(&Sha256::digest(defined.to_string().as_bytes()))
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
    /// Its pool's name.
    pub name: String,
    pub version: String,
    /// `<config>/server/<version>/purlis` on that machine.
    pub binary: String,
    pub pinned: Pinned,
    /// When it was paired, in seconds since the epoch.
    pub paired: u64,
    /// What its host was told of an older kernel; `None` where its chats are held as every other's.
    pub landlock: Option<Landlock>,
}

/// **The Landlock versions of a machine whose host was told an older one** (#10268, #10424).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landlock {
    /// The one its host was told as it was put there, before [`purlis_linux_sandbox::MIN_ABI`]: it
    /// starts no chat below it, and holds each at its kernel's own.
    pub told: i32,
    /// The one its kernel had as a link was last made ([`keep_landlock`]), from `told` to
    /// [`purlis_linux_sandbox::MIN_ABI`], which is every later one too; `None` where it could not
    /// be read then.
    pub now: Option<i32>,
}

impl Landlock {
    /// A host's that was just told `version`, its kernel's.
    #[must_use]
    pub fn told(version: i32) -> Landlock {
        Landlock {
            told: version,
            now: Some(version),
        }
    }
}

impl HostKept {
    /// **What the machine's older kernel leaves out of its chats' sandbox**, in a person's words
    /// (ruling 10 on #7180, #10268): `None` where it leaves out nothing. The window and the
    /// command line both say this.
    #[must_use]
    pub fn rules_off(&self) -> Option<String> {
        let Some(version) = self.landlock?.now else {
            return Some(
                "Some rules may be off: purlis could not read this machine's kernel as it last \
                 connected, and it was older than Linux 6.12 when purlis was put there. File \
                 rules still apply, and purlis itself still checks each connection and each signal."
                    .to_owned(),
            );
        };
        if version >= purlis_linux_sandbox::MIN_ABI {
            return None;
        }
        let mut said = if version < purlis_linux_sandbox::NETWORK_ABI {
            "Network rules are off: this machine's kernel is older than Linux 6.7. File rules \
             still apply, and purlis itself still checks each connection and each signal."
        } else {
            "Signal rules are off: this machine's kernel is older than Linux 6.12. File and \
             network rules still apply, and purlis itself still checks each signal."
        }
        .to_owned();
        if version == 1 {
            said.push_str(
                " Moving a file to another folder is refused, and most programs copy it instead.",
            );
        }
        Some(said)
    }

    /// **Its own name under its pool**: `<pool>-<8 hex digits of its version's SHA-256>`, as a
    /// Docker runner made after an update is called. It is the version's from the first chat to the
    /// last, so a link made to it before an update never reads as one to the version after it.
    #[must_use]
    pub fn runner_name(&self) -> String {
        let key = crate::hostsocket::version_key(&self.version);
        format!("{}-{}", self.name, key.trim_start_matches('v'))
    }

    /// **The name a link to it reports**, with the link key it was paired with, as a Docker
    /// runner's ([`super::Kept::reached`]). Its versions there share that key, so it is its own
    /// name that says which one a link reached.
    #[must_use]
    pub fn reached(&self) -> String {
        super::reached_name(&self.name, &self.runner_name(), &self.pinned)
    }
}

/// The native SSH hosts added under `config_root`, in the order they were added.
pub fn host_pools(config_root: &Path) -> Result<Vec<HostPool>, Refused> {
    Ok(load(config_root)?.hosts)
}

/// The runners of the native SSH hosts kept under `config_root`, each the one its pool's new chats
/// start on.
pub fn host_runners(config_root: &Path) -> Result<Vec<HostKept>, Refused> {
    Ok(load(config_root)?.host_runners)
}

/// **The native SSH hosts' older runners, each kept until its chats end** (#10269), in the order
/// they began to drain.
pub fn host_draining(config_root: &Path) -> Result<Vec<HostKept>, Refused> {
    Ok(load(config_root)?.draining_hosts)
}

/// How a native SSH host's runner stands ([`host_runner_stands`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    TakesChats,
    /// It keeps its chats until they end, and starts none.
    Draining,
    /// It is kept no more. Its machine is still the pool's, with the code and the conversations
    /// its chats left there, so nothing of theirs went with it.
    LetGoOf,
}

/// **How `runner` stands among the runners of the native SSH host `pool`**: `None` where no native
/// host is called `pool`, or the file cannot be read.
#[must_use]
pub fn host_runner_stands(config_root: &Path, pool: &str, runner: &str) -> Option<Stands> {
    let held = load(config_root).ok()?;
    held.hosts.iter().find(|kept| kept.name == pool)?;
    let among = |kept: &[HostKept]| {
        kept.iter()
            .any(|kept| kept.name == pool && kept.runner_name() == runner)
    };
    // What a pool's one runner was called before #10269: a link of that name was made before the
    // pool's first move, so it is to its older runner while one drains.
    if runner == pool {
        let drains = held.draining_hosts.iter().any(|kept| kept.name == pool);
        return Some(if drains {
            Stands::Draining
        } else {
            Stands::TakesChats
        });
    }
    Some(if among(&held.host_runners) {
        Stands::TakesChats
    } else if among(&held.draining_hosts) {
        Stands::Draining
    } else {
        Stands::LetGoOf
    })
}

/// The native SSH host `name` and its runner: `None` where no such pool is one, and refused where
/// one is but its runner is not kept. `<pool>/<runner>` names that runner of it, one that drains
/// too (#10269).
pub fn host_runner_for(
    config_root: &Path,
    name: &str,
) -> Result<Option<(HostPool, HostKept)>, Refused> {
    let held = load(config_root)?;
    let (name, runner) = match name.split_once('/') {
        // What a pool's one runner was called before #10269.
        Some((pool, runner)) if pool == runner => (pool, None),
        Some((pool, runner)) => (pool, Some(runner)),
        None => (name, None),
    };
    let Some(pool) = held.hosts.into_iter().find(|pool| pool.name == name) else {
        return Ok(None);
    };
    if let Some(runner) = runner {
        let kept = held
            .host_runners
            .into_iter()
            .chain(held.draining_hosts)
            .find(|kept| kept.name == name && kept.runner_name() == runner)
            .ok_or_else(|| {
                Refused::Other(format!(
                    "pool {name} has no runner {runner} on this machine, so nothing was reached"
                ))
            })?;
        return Ok(Some((pool, kept)));
    }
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

/// **Has `was`'s pool start its new chats on `now`**, another version on the same machine, and
/// `was` drain, under `_locked`. Refused, with nothing changed, where the pool's runner is no
/// longer `was`, or where `now` answered as another machine or is one of its runners already.
pub fn move_host_locked(
    config_root: &Path,
    was: &HostKept,
    now: &HostKept,
    _locked: &Locked,
) -> Result<(), Refused> {
    same_machine(was, &now.pinned)?;
    let mut held = load(config_root)?;
    let pool = &was.name;
    let drains_already = held
        .draining_hosts
        .iter()
        .any(|kept| kept.name == *pool && kept.version == now.version);
    let moves = now.name == *pool && now.version != was.version && !drains_already;
    let at = held
        .host_runners
        .iter()
        .position(|kept| same_runner(kept, was))
        .filter(|_| moves)
        .ok_or_else(|| {
            Refused::Other(format!(
                "pool {pool} moved to another runner meanwhile, so it stays as it is"
            ))
        })?;
    let drains = std::mem::replace(&mut held.host_runners[at], now.clone());
    held.draining_hosts.push(drains);
    write(config_root, &held)
}

/// **Keeps `now` as the Landlock version the machine of `was` has now** (#10424): nothing where the
/// pool runs another version by now, whose update read the kernel itself.
pub fn keep_landlock(config_root: &Path, was: &HostKept, now: Option<i32>) -> Result<(), Refused> {
    let _locked = super::lock(config_root);
    let mut held = load(config_root)?;
    let kept = held
        .host_runners
        .iter_mut()
        .find(|kept| same_runner(kept, was));
    let Some(landlock) = kept.and_then(|kept| kept.landlock.as_mut()) else {
        return Ok(());
    };
    let told = landlock.told;
    landlock.now = now.map(|now| now.clamp(told, purlis_linux_sandbox::MIN_ABI));
    write(config_root, &held)
}

/// Whether `kept` is the runner `was` is, whatever its kernel was last read to have, which a link
/// made meanwhile may have read again ([`keep_landlock`]).
pub fn same_runner(kept: &HostKept, was: &HostKept) -> bool {
    let read_as = HostKept {
        landlock: was.landlock,
        ..kept.clone()
    };
    read_as == *was
}

/// Refused where `answered` is not the machine `kept` was paired on.
pub fn same_machine(kept: &HostKept, answered: &Pinned) -> Result<(), Refused> {
    if same_pin(&kept.pinned, answered) {
        return Ok(());
    }
    Err(Refused::Other(format!(
        "pool {}'s machine answered as another one than purlis paired with, so the pool stays as \
         it was; remove the pool and add it again if the machine was set up anew",
        kept.name
    )))
}

/// **Forgets `kept`, an older runner whose chats have ended** (#10269): nothing where it does not
/// drain. Its service is taken back first (`OnSshHost::let_go`), and its machine's next install
/// prunes its version.
pub fn forget_drained_host(config_root: &Path, kept: &HostKept) -> Result<(), Refused> {
    let _locked = super::lock(config_root);
    let mut held = load(config_root)?;
    let before = held.draining_hosts.len();
    held.draining_hosts.retain(|one| one != kept);
    if held.draining_hosts.len() == before {
        return Ok(());
    }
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

/// **Whether the machine of `pool` is a pool here already, by what is known before anything is
/// installed there**: another pool pins the same host key, and is the `same` account of the same
/// machine by the person's SSH settings. The key alone doesn't say so, as machines made from one
/// image share it.
pub fn no_pool_of_its_key(
    config_root: &Path,
    pool: &HostPool,
    same: impl Fn(&HostPool) -> bool,
) -> Result<(), Refused> {
    let held = load(config_root)?;
    match held
        .hosts
        .iter()
        .find(|other| other.host_key() == pool.host_key() && same(other))
    {
        Some(other) => Err(already(pool, other.name())),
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

/// **Whether a new pool may be named `name`**: a name a pool can have, and free. Asked before a
/// machine is contacted for it, so nothing is trusted, downloaded or installed for a pool that
/// could never be made.
pub fn name_usable(config_root: &Path, name: &str) -> Result<(), Refused> {
    usable_pool_name(name).map_err(Refused::Other)?;
    name_free(config_root, name)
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
    pool.chosen.to_row(&mut row);
    for refused in &pool.refused_limits {
        refused.to_row(&mut row);
    }
    row
}

/// [`pool_to_row`]'s row read: exactly its keys, each as it writes them, but for a limit's value,
/// which costs that limit alone where it can't be one (#4381).
pub(super) fn pool_from_row(row: &serde_json::Value) -> Option<HostPool> {
    let fields = row.as_object()?;
    if fields.keys().any(|key| {
        !matches!(
            key.as_str(),
            "name" | "kind" | "route" | "identity" | "hostKey" | "profiles"
        ) && crate::poollimits::of_key(key).is_none_or(|limit| limit.shapes_runner())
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
    let (chosen, refused) = Chosen::read_row(fields, PoolKind::Host, &pool.name);
    (*pool.chosen, pool.refused_limits) = (chosen, refused);
    Some(pool)
}

/// [`runner_to_row`] of a runner that drains.
pub(super) fn draining_to_row(kept: &HostKept) -> serde_json::Value {
    let mut row = runner_to_row(kept);
    row["draining"] = true.into();
    row
}

/// Whether `row` is a runner's that drains: `None` where it says so in another way than
/// [`draining_to_row`].
pub(super) fn row_drains(row: &serde_json::Value) -> Option<bool> {
    match row.get("draining") {
        None => Some(false),
        Some(serde_json::Value::Bool(true)) => Some(true),
        Some(_) => None,
    }
}

pub(super) fn runner_to_row(kept: &HostKept) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": kept.name,
        "pool": SSH_HOST,
        "version": kept.version,
        "binary": kept.binary,
        "device": kept.pinned.device,
        "key": crate::runnerlink::hex_of(kept.pinned.key.as_bytes()),
        "paired": kept.paired,
    });
    if let Some(landlock) = kept.landlock {
        row["landlock"] = landlock.told.into();
        if landlock.now != Some(landlock.told) {
            row["landlockNow"] = landlock.now.into();
        }
    }
    row
}

/// [`runner_to_row`]'s row read, or [`draining_to_row`]'s: exactly its keys. Its binary is written
/// into the command a link runs, so it is held to the plain path an install makes.
pub(super) fn runner_from_row(row: &serde_json::Value) -> Option<HostKept> {
    let fields = row.as_object()?;
    let one_of = |mut versions: std::ops::Range<i32>, said: &serde_json::Value| {
        versions.find(|version| said.as_i64() == Some((*version).into()))
    };
    let least = purlis_linux_sandbox::MIN_ABI;
    let landlock = match (fields.get("landlock"), fields.get("landlockNow")) {
        (None, None) => None,
        (None, Some(_)) => return None,
        (Some(told), None) => Some(Landlock::told(one_of(1..least, told)?)),
        (Some(told), Some(now)) => {
            let told = one_of(1..least, told)?;
            let now = match now {
                serde_json::Value::Null => None,
                now => Some(one_of(told + 1..least + 1, now)?),
            };
            Some(Landlock { told, now })
        }
    };
    let of_its_kernel = landlock.map_or(0, |of| 1 + usize::from(of.now != Some(of.told)));
    if fields.len() != 7 + of_its_kernel + usize::from(row_drains(row)?) {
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
        landlock,
    })
}

#[cfg(test)]
pub(crate) mod tests;
