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

use super::{Locked, Refused, load, same_device, same_pin, usable_pool_name, write};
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
            "{} answered with this computer's own device id or link key, so purlis did not add it",
            pool.route().host()
        )));
    }
    if let Some((other, _)) = held.pins().find(|(_, pinned)| {
        same_pin(pinned, answered)
            || same_device(&pinned.device, &answered.device)
            || pinned.key == answered.key
    }) {
        return Err(Refused::Other(format!(
            "{} is already pool {other}, so purlis did not add it again",
            pool.route().host()
        )));
    }
    if let Err(why) = crate::poolcode::forget_locked(config_root, name, locked) {
        tracing::warn!("purlis: an earlier pool {name}'s code settings are kept: {why}");
    }
    held.hosts.push(pool.clone());
    held.host_runners.push(kept.clone());
    write(config_root, &held)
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
pub(crate) mod tests {
    use purlis_session_protocol::hostlink::LinkKey;

    use super::super::{Reached, lock, pool_names, pool_runner_paired, runner_of};
    use super::*;

    pub(crate) fn a_host_key() -> HostKey {
        HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap()
    }

    pub(crate) fn a_pool(name: &str) -> HostPool {
        let route = Route::parse("ssh://ada@build-box:2222").unwrap();
        HostPool::new(name, route, a_host_key()).unwrap()
    }

    pub(crate) fn a_runner(name: &str) -> HostKept {
        HostKept {
            name: name.to_owned(),
            version: "1.2.3".into(),
            binary: "/home/ada/.config/purlis/server/1.2.3/purlis".into(),
            pinned: Pinned {
                device: ulid::Ulid::generate().to_string(),
                key: LinkKey::generate().unwrap().public(),
            },
            paired: 1_800_000_000,
        }
    }

    pub(crate) fn a_desktop() -> Pinned {
        Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap().public(),
        }
    }

    fn keep(config: &Path, pool: &HostPool, kept: &HostKept) -> Result<(), Refused> {
        keep_host_locked(config, pool, kept, &a_desktop(), &lock(config))
    }

    #[test]
    fn a_native_host_is_kept_and_its_name_reaches_its_runner() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        let (pool, kept) = (a_pool("box"), a_runner("box"));
        keep(config.path(), &pool, &kept).unwrap();
        assert_eq!(host_pools(config.path()).unwrap(), [pool.clone()]);
        assert_eq!(
            runner_of(config.path(), "box").unwrap(),
            Reached::Host(pool, kept)
        );
        assert_eq!(pool_names(config.path()).unwrap(), ["box"]);
        assert!(pool_runner_paired(config.path(), "box"));
    }

    #[test]
    fn a_key_file_and_chosen_profiles_are_read_back_as_they_were_kept() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        let route = Route::parse("ssh://build-box")
            .unwrap()
            .with_identity(Path::new("/home/ada/.ssh/box"))
            .unwrap();
        let mut pool = HostPool::new("box", route, a_host_key()).unwrap();
        pool.profiles = Some(vec!["work".into()]);
        keep(config.path(), &pool, &a_runner("box")).unwrap();
        assert_eq!(host_pools(config.path()).unwrap(), [pool]);
    }

    #[test]
    fn a_name_another_pool_has_is_refused_and_what_is_kept_stays() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        let first = a_runner("box");
        keep(config.path(), &a_pool("box"), &first).unwrap();
        assert!(keep(config.path(), &a_pool("box"), &a_runner("box")).is_err());
        assert!(name_free(config.path(), "box").is_err());
        assert_eq!(host_runners(config.path()).unwrap(), [first]);
    }

    #[test]
    fn a_machine_that_is_a_pool_already_is_not_added_under_a_second_name() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        let first = a_runner("box");
        keep(config.path(), &a_pool("box"), &first).unwrap();
        let again = HostKept {
            name: "again".into(),
            ..first
        };
        let why = keep(config.path(), &a_pool("again"), &again).unwrap_err();
        assert!(why.to_string().contains("already pool box"), "{why}");
    }

    #[test]
    fn a_removed_pool_takes_its_runner_with_it() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        keep(config.path(), &a_pool("box"), &a_runner("box")).unwrap();
        super::super::forget_pool_locked(config.path(), "box", &lock(config.path())).unwrap();
        assert!(host_pools(config.path()).unwrap().is_empty());
        assert!(host_runners(config.path()).unwrap().is_empty());
    }

    #[test]
    fn a_row_whose_binary_could_mean_more_to_a_shell_is_not_read() {
        let row = runner_to_row(&a_runner("box"));
        assert!(runner_from_row(&row).is_some());
        for binary in [
            "/home/ada/server/1.2.3/purlis;id",
            "/home/ada/$(id)/server/1.2.3/purlis",
            "/usr/bin/purlis",
            "server/1.2.3/purlis",
        ] {
            let mut row = row.clone();
            row["binary"] = binary.into();
            assert!(runner_from_row(&row).is_none(), "{binary}");
        }
    }

    #[test]
    fn a_route_that_names_a_docker_socket_is_no_native_host() {
        let route = Route::parse("ssh://build-box/var/run/docker.sock").unwrap();
        assert!(HostPool::new("box", route, a_host_key()).is_err());
    }
}
