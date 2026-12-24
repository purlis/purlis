// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A native SSH host, added and removed from the window** (#10266): a machine reached over SSH
//! that runs chats without Docker. Every rule is the core's ([`purlis_core::poolsetup::native`],
//! [`purlis_core::driver::OnSshHost`]); this says what is kept and does what the person pressed.
//!
//! Adding one is two presses: the first shows the host key the machine presents, for the person to
//! check there, and the second adds the machine only where it still shows that key.

use std::path::Path;

use purlis_core::driver::{self, Asleep};
use purlis_core::poolsetup::native::{self, Native};
use purlis_core::runners::{self, HostPool};

use crate::dockerpools::{NativeHostAdding, NativeHostKey, NativeHostRow, PoolLink};
use crate::poolconnection::{PoolConnection, PoolMet};
use crate::runnerlinks::{ToARunner, here_in};

/// Whether `name` is a native SSH host on `config`.
pub fn is_one(config: &Path, name: &str) -> Result<bool, String> {
    Ok(runners::host_pools(config)
        .map_err(|why| why.to_string())?
        .iter()
        .any(|pool| pool.name() == name))
}

/// The native SSH hosts on `config`, as their rows draw them.
pub fn rows(config: &Path) -> Result<Vec<NativeHostRow>, String> {
    Ok(runners::host_pools(config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(row)
        .collect())
}

fn row(pool: &HostPool) -> NativeHostRow {
    NativeHostRow {
        name: pool.name().to_owned(),
        route: pool.route().spelled(),
        fingerprint: pool.host_key().fingerprint(),
    }
}

/// The host key the machine at `on` shows.
pub fn key_shown(on: &str) -> Result<NativeHostKey, String> {
    let key = native::key_shown(on, None).map_err(|why| why.to_string())?;
    Ok(NativeHostKey {
        fingerprint: key.fingerprint(),
        algorithm: key.algorithm().to_owned(),
    })
}

/// Adds the machine `adding` names to `config`, for this desktop.
pub fn add_on(config: &Path, adding: &NativeHostAdding) -> Result<NativeHostRow, String> {
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    let desktop = purlis_core::linkkey::desktop(config, &*keyring)?.pinned();
    let asked = Native {
        name: adding.name.trim().to_owned(),
        on: adding.on.clone(),
        identity: None,
        trust: Some(adding.trust.clone()),
    };
    native::create(config, &asked, &desktop, native::this_versions_asset())
        .map_err(|why| why.to_string())?;
    rows(config)?
        .into_iter()
        .find(|row| row.name == asked.name)
        .ok_or_else(|| format!("pool {} was removed as it was added", asked.name))
}

/// How the native SSH host `name` is reached, or nothing where no pool of the name is one.
pub fn connection(config: &Path, name: &str) -> Result<Option<PoolConnection>, String> {
    let pools = runners::host_pools(config).map_err(|why| why.to_string())?;
    Ok(pools
        .iter()
        .find(|pool| pool.name() == name)
        .map(|pool| PoolConnection {
            route: pool.route().spelled(),
            identity: pool
                .route()
                .identity()
                .map(|file| file.display().to_string()),
            ..PoolConnection::default()
        }))
}

/// The machine at `on` met for a pool that is there (#10265): the key it shows, and whether the
/// person's own ssh knows it.
pub fn met(on: &str, identity: Option<&str>) -> PoolMet {
    match native::meet(on, identity) {
        Ok(met) => PoolMet::from(&met),
        Err(why) => PoolMet::NotMet {
            why: why.to_string(),
        },
    }
}

/// **Reaches the native SSH host `name` at `on` from now on** (#10265), its machine held to
/// `fingerprint`, the one the person confirmed. A link is made that way first, held to the key
/// of the pool's own purlis: another machine never becomes this pool, whose purlis is not there.
pub fn reach_on(
    config: &Path,
    name: &str,
    on: &str,
    identity: Option<&str>,
    fingerprint: &str,
) -> Result<(), String> {
    let (pool, kept) = native::another_way(config, name, on, identity, fingerprint)
        .map_err(|why| why.to_string())?;
    let driver = driver::OnSshHost::of(here_in(config), name).reached_as(pool.clone());
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    let place = driver::Place::on_ssh_host(&kept);
    let to = ToARunner::at(&driver, &place, Asleep::Leave, config, &*keyring)?;
    let answers = crate::runnerlinks::link_state(&to)?;
    if let Some(why) = not_its_own(pool.route().host(), name, &answers) {
        return Err(why);
    }
    runners::sshhost::reach_at(config, &pool, &kept).map_err(|why| why.to_string())
}

/// Why the machine `host`, linked to as pool `name`'s, is not taken for it: nothing where the
/// pool's own purlis `answers` there.
fn not_its_own(host: &str, name: &str, answers: &PoolLink) -> Option<String> {
    let why = match answers {
        PoolLink::Linked => return None,
        PoolLink::Down { why } | PoolLink::Refused { why } | PoolLink::HostKeyChanged { why } => {
            format!(" {why}")
        }
        _ => String::new(),
    };
    Some(format!(
        "pool {name}'s own purlis did not answer on {host}. To run chats on another machine, add \
         it as a new pool.{why}"
    ))
}

/// A link's way to the host of the pool `name`, as it is kept now.
fn to(config: &Path, name: &str) -> Result<ToARunner, String> {
    let (driver, place) = driver::reach(&here_in(config), name)?;
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    ToARunner::at(&*driver, &place, Asleep::Leave, config, &*keyring)
}

/// **Whether the machine's host answers with the key pinned for it**: one link, made and let go of.
pub fn link_on(config: &Path, name: &str) -> Result<PoolLink, String> {
    crate::runnerlinks::link_state(&to(config, name)?)
}

/// **Removes the native SSH host `name`** on `config`: its host forgets this desktop, its service
/// and the chats on it stop, and the pool is forgotten here whatever the machine answers. What may
/// be left there is said.
pub fn remove_on(config: &Path, name: &str) -> Result<Option<String>, String> {
    let left = native::remove(config, name, &|_, _| {
        crate::runnerlinks::unpair(&to(config, name)?)
    });
    // The core may forget the pool and still fail: what was let for it ends either way.
    crate::runnerdispatches::pool_gone(name);
    let left = left.map_err(|why| crate::dockerpools::refused_said(&why.to_string()))?;
    crate::notheld::recheck(config);
    Ok(crate::dockerpools::left_said(left))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_is_the_pools_only_where_the_pools_own_purlis_answers() {
        assert_eq!(not_its_own("lab", "box", &PoolLink::Linked), None);
        let said = not_its_own("lab", "box", &PoolLink::KeyChanged).unwrap();
        assert!(said.contains("add it as a new pool"), "{said}");
        let down = PoolLink::Down {
            why: "no answer".to_owned(),
        };
        let said = not_its_own("lab", "box", &down).unwrap();
        assert!(said.ends_with("no answer"), "{said}");
    }

    #[test]
    fn only_a_native_host_has_a_connection_here() {
        let config = tempfile::tempdir().unwrap();
        assert_eq!(connection(config.path(), "box").unwrap(), None);
    }
}
