// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **After an update of this app, each native SSH host runs its version too** (#10269, ruling 7 on
//! #7180), looked at when Docker pools are ([`crate::poolfollow`]):
//!
//! - **each machine on an older version gets this one beside it**
//!   ([`purlis_core::driver::OnSshHost`]'s update): new chats start on it, and the old one keeps
//!   its chats until they end. It moves at every version, where a Docker pool moves only where its
//!   runner must (#10066): nothing is lost by it here, as both versions share the machine's
//!   sign-ins, code and conversations;
//! - **each older version with no chat left is let go of**: this machine stops linking to it, so
//!   its service is taken back there, and the machine's next install prunes it. Nothing is fetched
//!   first and nobody is unpaired, unlike a Docker runner: its chats' work stays on the machine,
//!   which the pool still reaches, and the version after it is the same peer.
//!
//! What fails is said in the app's log and tried again at the next look.

use std::path::Path;

use purlis_core::driver::{Asleep, Driver, FindAsset, Here, OnSshHost, Place, Release};
use purlis_core::runners;
use tauri::Runtime;

use crate::dockerpools::NativeOlder;
use crate::runnerlinks::{ToARunner, chats_on, here_in};

/// Moves each native host on `config` to this app's version, then lets the drained ones go.
pub async fn look<R: Runtime>(app: &tauri::AppHandle<R>, config: &Path) {
    if runners::host_pools(config).is_ok_and(|pools| pools.is_empty()) {
        return;
    }
    let here = here_in(config);
    let before = older(config);
    let looked = crate::off_the_window_background(
        "native_hosts_moved_to_this_version",
        "moving machines without Docker",
        move || {
            let version = crate::runnerlinks::desktop_version();
            let mut said = follow(
                &here,
                version,
                &purlis_core::poolsetup::native::this_versions_asset(),
            );
            said.extend(let_go_of_drained(&here));
            Ok(said)
        },
    )
    .await;
    done(app, config, looked, &before);
}

/// Each older version with no chat left goes; nothing else is looked at.
pub async fn drained<R: Runtime>(app: &tauri::AppHandle<R>, config: &Path) {
    if runners::host_draining(config).is_ok_and(|draining| draining.is_empty()) {
        return;
    }
    let here = here_in(config);
    let before = older(config);
    let looked = crate::off_the_window_background(
        "drained_native_hosts_let_go",
        "letting go of older versions on machines without Docker",
        move || Ok(let_go_of_drained(&here)),
    )
    .await;
    done(app, config, looked, &before);
}

/// How many chats an older version was last found to keep, by its config home, its pool and its
/// version (#10451).
type Waiting = std::collections::BTreeMap<(std::path::PathBuf, String, String), u32>;

fn waiting() -> std::sync::MutexGuard<'static, Waiting> {
    static WAITING: std::sync::Mutex<Waiting> = std::sync::Mutex::new(Waiting::new());
    WAITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **The older versions the native hosts on `config` still run** (#10451), each by its pool, with
/// how many chats the last look found it waits for.
pub(crate) fn older(config: &Path) -> Result<Vec<(String, NativeOlder)>, String> {
    let draining = runners::host_draining(config).map_err(|why| why.to_string())?;
    let waiting = waiting();
    Ok(draining
        .into_iter()
        .map(|kept| {
            let at = (config.to_path_buf(), kept.name, kept.version);
            let chats = waiting.get(&at).copied();
            let (_, pool, version) = at;
            (pool, NativeOlder { version, chats })
        })
        .collect())
}

/// What a look said in the log, the window's links to what it let go ended, and the pools read
/// again by an open Settings › Pools where their older versions are not as they were `before`.
fn done<R: Runtime>(
    app: &tauri::AppHandle<R>,
    config: &Path,
    looked: Result<Vec<String>, String>,
    before: &Result<Vec<(String, NativeOlder)>, String>,
) {
    if older(config) != *before {
        let _ = tauri::Emitter::emit(app, crate::poolsetuptab::POOL_TRIED, ());
    }
    match looked {
        Ok(said) => {
            for line in said {
                tracing::warn!("purlis: {line}");
            }
        }
        Err(why) => tracing::warn!("purlis: the native SSH hosts were not looked at: {why}"),
    }
    if let Some(host) = tauri::Manager::try_state::<crate::sessionhost::SessionHost>(app) {
        host.connection().links_to_let_go_hosts_end(config);
    }
}

/// **Moves each native host to `version`**, which `asset` finds: what was done and what failed, a
/// line each.
fn follow(here: &Here, version: &str, asset: &FindAsset) -> Vec<String> {
    let desktop = {
        let keyring = purlis_core::linkkey::this_builds_keyring(&here.config);
        purlis_core::linkkey::kept(&here.config, &*keyring).map(|desktop| desktop.pinned())
    };
    let mut said = Vec::new();
    for pool in runners::host_pools(&here.config).unwrap_or_default() {
        let name = pool.name();
        let moved = desktop.clone().and_then(|desktop| {
            OnSshHost::of(here.clone(), name)
                .update(&Release::Purlis { version, asset }, &desktop)
                .map_err(|why| why.to_string())
        });
        match moved {
            Ok(None) => {}
            Ok(Some(_)) => said.push(format!(
                "pool {name} starts its new chats on version {version}; the version before it \
                 keeps its chats until they end"
            )),
            Err(why) => said.push(format!("pool {name} stays on its version: {why}")),
        }
    }
    said
}

/// **Lets go of each older version its machine says has stopped, or that lists no chat.** One that
/// can't be asked is not known to be idle, so it stays.
fn let_go_of_drained(here: &Here) -> Vec<String> {
    let mut said = Vec::new();
    for kept in runners::host_draining(&here.config).unwrap_or_default() {
        let (pool, version) = (&kept.name, &kept.version);
        let driver = OnSshHost::of(here.clone(), pool);
        let at = (here.config.clone(), pool.clone(), version.clone());
        let gone = driver.let_go(&kept, |place| {
            let keyring = purlis_core::linkkey::this_builds_keyring(&here.config);
            let chats = chats_on(&ToARunner::at(
                &driver as &dyn Driver,
                place,
                Asleep::Leave,
                &here.config,
                &*keyring,
            )?)?;
            waiting().insert(at.clone(), chats);
            Ok(chats)
        });
        match gone {
            Ok(true) => {
                waiting().remove(&at);
                said.push(format!(
                    "pool {pool}'s version {version} has no chat left and is let go of"
                ));
            }
            Ok(false) => {}
            Err(why) => said.push(format!(
                "pool {pool}'s version {version} is kept until the next look: {why}"
            )),
        }
    }
    said
}

/// **The older versions of the native host `pool` a window's restart asks for the chats it left**,
/// each as `<pool>/<runner>`: only one that runs, and why for one its machine did not say of.
pub(crate) fn draining_to_ask(here: &Here, pool: &str) -> Vec<Result<String, String>> {
    let draining = match runners::host_draining(&here.config) {
        Ok(draining) => draining,
        Err(why) => return vec![Err(why.to_string())],
    };
    draining
        .iter()
        .filter(|kept| kept.name == pool)
        .filter_map(|kept| {
            let place = Place::on_ssh_host(kept);
            match OnSshHost::of(here.clone(), pool).stopped(&place) {
                Ok(true) => None,
                Ok(false) => Some(Ok(place.name())),
                Err(why) => Some(Err(why.to_string())),
            }
        })
        .collect()
}
