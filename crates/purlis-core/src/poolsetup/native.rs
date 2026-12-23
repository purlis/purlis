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

/// **The purlis of this desktop's own version**, from its release, for whichever platform a
/// machine turns out to be.
pub fn this_versions_asset() -> FindAsset {
    Arc::new(|target| {
        let (verified, bytes) = release::asset(
            &OverHttps,
            release::PUBLIC_KEY,
            env!("CARGO_PKG_VERSION"),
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
    sshhost::name_free(config, asked.name.trim())?;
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
    let resolved = connect::resolve(&ssh, &route).map_err(found)?;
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
/// it. Nothing is kept.
pub fn key_shown(on: &str, identity: Option<&str>) -> Result<HostKey, Refused> {
    met(on, identity).map(|met| met.key)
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
            if let Err(why) = unpair(pool, kept) {
                tracing::info!("purlis: pool {name}'s host was not unpaired: {why}");
            }
            OnSshHost::of(Here::with_no_program(config), name)
                .take_back()
                .err()
                .map(|why| left_there(pool, kept, &why))
        }
        _ => None,
    };
    crate::runners::forget_pool_locked(config, name, &crate::runners::lock(config))?;
    Ok(left)
}

/// What stays on a machine that did not take its host back, and the command that removes it there.
fn left_there(pool: &HostPool, kept: &HostKept, why: &Refused) -> String {
    format!(
        "purlis could not stop its service on {}, so it and its chats may still run there: {why}. \
         To remove it, run this there: {} serve --remove",
        pool.route().host(),
        kept.binary
    )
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
            "{host} shows the key {shows} ({}). Check it on {host}: ssh-keygen -lf \
             /etc/ssh/ssh_host_ed25519_key.pub prints it there. If it is the same, run this again \
             with --trust {shows}.",
            key.algorithm()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runners::sshhost::tests::{a_desktop, a_host_key, a_pool, a_runner};

    fn route() -> Route {
        Route::parse("ssh://ada@build-box").unwrap()
    }

    #[test]
    fn a_key_no_one_confirmed_is_shown_and_never_trusted() {
        let key = a_host_key();
        let why = confirmed(&route(), &key, None).unwrap_err().to_string();
        assert!(why.contains(&key.fingerprint()), "{why}");
        assert!(why.contains("build-box"), "{why}");
    }

    #[test]
    fn a_machine_that_did_not_take_its_host_back_is_said_with_what_removes_it() {
        let why = Refused::Other("no answer".to_owned());
        let said = left_there(&a_pool("box"), &a_runner("box"), &why);
        assert!(said.contains("build-box"), "{said}");
        assert!(
            said.ends_with("/server/1.2.3/purlis serve --remove"),
            "{said}"
        );
    }

    #[test]
    fn a_name_that_is_taken_is_refused_before_any_machine_is_met() {
        crate::unsteered!();
        let config = tempfile::tempdir().unwrap();
        let desktop = a_desktop();
        sshhost::keep_host_locked(
            config.path(),
            &a_pool("box"),
            &a_runner("box"),
            &desktop,
            &crate::runners::lock(config.path()),
        )
        .unwrap();
        let asked = Native {
            name: "box".into(),
            on: "ssh://nowhere.invalid".into(),
            ..Native::default()
        };
        let nothing: FindAsset = Arc::new(|_| Err("not asked".to_owned()));
        let why = create(config.path(), &asked, &desktop, nothing)
            .unwrap_err()
            .to_string();
        assert!(why.contains("on this machine already"), "{why}");
    }

    #[test]
    fn only_the_fingerprint_the_machine_shows_confirms_it() {
        let key = a_host_key();
        let shown = format!(" {} ", key.fingerprint());
        assert!(confirmed(&route(), &key, Some(&shown)).is_ok());
        let why = confirmed(&route(), &key, Some("SHA256:another"))
            .unwrap_err()
            .to_string();
        assert!(why.contains("SHA256:another"), "{why}");
    }
}
