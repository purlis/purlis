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
use purlis_core::runners::{self, HostKept, HostPool};

use crate::dockerpools::{NativeHostAdding, NativeHostKey, NativeHostRow, PoolLink};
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
    let runners = runners::host_runners(config).map_err(|why| why.to_string())?;
    Ok(runners::host_pools(config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(|pool| row(pool, runners.iter().find(|kept| kept.name == pool.name())))
        .collect())
}

fn row(pool: &HostPool, kept: Option<&HostKept>) -> NativeHostRow {
    NativeHostRow {
        name: pool.name().to_owned(),
        route: pool.route().spelled(),
        fingerprint: pool.host_key().fingerprint(),
        rules_off: kept.and_then(HostKept::rules_off),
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

/// A link's way to the host of the pool `name`, as it is kept now.
pub(crate) fn to(config: &Path, name: &str) -> Result<ToARunner, String> {
    let (driver, place) = driver::reach(&here_in(config), name)?;
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    ToARunner::at(&*driver, &place, Asleep::Leave, config, &*keyring)
}

/// Signs the profile `profile` out on the machine of the pool `name`, by the purlis there.
pub(crate) fn sign_out(config: &Path, name: &str, profile: &str) -> Result<(), String> {
    driver::OnSshHost::of(here_in(config), name)
        .sign_out(profile)
        .map_err(|why| why.to_string())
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

/// Keeps the native SSH host `box` on `config`, paired with a desktop, as adding one does.
#[cfg(test)]
pub(crate) fn kept_for_a_test(config: &Path) -> runners::HostKept {
    use purlis_core::sshroute::{HostKey, Route};
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let pinned = |device: &str| Pinned {
        device: device.to_owned(),
        key: LinkKey::generate().unwrap().public(),
    };
    let pool = HostPool::new(
        "box",
        Route::parse("ssh://ada@build-box").unwrap(),
        HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap(),
    )
    .unwrap();
    let kept = runners::HostKept {
        name: "box".to_owned(),
        version: "1.2.3".to_owned(),
        binary: "/srv/ada/.config/purlis/server/1.2.3/purlis".to_owned(),
        pinned: pinned("01JB0RUNNER0000000000000000"),
        paired: 1,
        landlock: None,
    };
    let locked = runners::lock(config);
    runners::sshhost::keep_host_locked(
        config,
        &pool,
        &kept,
        &pinned("01JA0DESKT0P00000000000000"),
        &locked,
    )
    .unwrap();
    kept
}
