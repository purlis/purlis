// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Adding a native SSH host** (#10266, rulings 1 and 2 on #7180): the one way to it, from Pool
//! setup and from `purlis pool add --native`. The machine is met, its host key held to the
//! fingerprint the person confirmed, and its driver makes it ready
//! ([`crate::driver::OnSshHost`]). Nothing is trusted unseen and nothing signs in before that.

use std::path::Path;
use std::sync::Arc;

use purlis_session_protocol::hostlink::Pinned;

use crate::driver::{Asset, Driver as _, FindAsset, Here, OnSshHost};
use crate::profilestore::installs::OverHttps;
use crate::runnerinstall::release;
use crate::runners::{HostPool, Refused, sshhost};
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
    let found = |finding: Finding| Refused::Other(super::connect_said(&finding));
    sshhost::name_free(config, asked.name.trim())?;
    let identity = asked.identity.as_deref().map(str::trim);
    let route = super::connecting::route_of(
        asked.on.trim(),
        identity.filter(|named| !named.is_empty()).map(Path::new),
    )
    .map_err(found)?;
    let ssh = sshroute::ssh_here().map_err(Refused::Other)?;
    let (_, settings_in) = sshroute::pool::folders().map_err(found)?;
    let resolved = connect::resolve(&ssh, &route).map_err(found)?;
    connect::reachable(&route, &resolved).map_err(found)?;
    let key = connect::meet(&ssh, &route, &resolved, &settings_in).map_err(found)?;
    confirmed(&route, &key, asked.trust.as_deref())?;
    let pool = HostPool::new(asked.name.trim(), route, key)?;
    OnSshHost::adding(Here::with_no_program(config), pool, asset)
        .through(ssh, settings_in)
        .prepare(desktop)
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
    use crate::runners::sshhost::tests::a_host_key;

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
