// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a pool on another machine is reached, changed in the pool's own Settings** (#10265).
//!
//! The person changes the address, the key file or the TLS files, or changes nothing where the
//! machine shows another key than the one they trusted (#6270). Either way the machine is met
//! first ([`pool_connection_meet`]), they check what it shows, and only what they confirm is kept
//! ([`pool_connection_trust`]). A new pool's setup keeps a machine of its own, which none of this
//! reads or writes.

use crate::planes::{PlaneId, Planes};

/// **How a pool's machine is reached**, as it is kept or as the person typed it: an `ssh://` or
/// `tcp://` address, and what signs in there. A file's path and a vault entry's name alone, never
/// what they hold.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type,
)]
pub struct PoolConnection {
    pub route: String,
    /// Over SSH: the key file ssh signs in with, where one is named. Else the person's own agent.
    pub identity: Option<String>,
    /// Over TLS: the authority's file, the client certificate's, and its key's file.
    pub ca: Option<String>,
    pub cert: Option<String>,
    pub key: Option<String>,
    /// Over TLS: the vault entry that holds the key, in place of its file.
    pub key_vault: Option<String>,
    pub key_name: Option<String>,
    /// The Docker context the address was read from, where it was read from one.
    pub context: Option<String>,
}

/// **What the machine showed**, for the person to check before it is trusted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PoolMet {
    /// The key an SSH machine shows. `known` says whether the person's own ssh knows it for that
    /// machine: `None` where it knows none. `known_by_another_type` where all it knows is a key of
    /// another type, which is no mismatch. `revoked` where it marks this very key as revoked.
    Key {
        algorithm: String,
        fingerprint: String,
        known: Option<bool>,
        known_by_another_type: bool,
        revoked: bool,
    },
    /// The authority a TLS machine's certificate is signed by, and the file it was read from.
    Ca {
        fingerprint: String,
        subject: Option<String>,
        file: String,
    },
    /// It was not met, `why`.
    NotMet { why: String },
}

#[cfg(unix)]
impl From<&purlis_core::poolsetup::connecting::Met> for PoolMet {
    fn from(met: &purlis_core::poolsetup::connecting::Met) -> PoolMet {
        PoolMet::Key {
            known: met.known_by_this_key(),
            known_by_another_type: met.known_by_another_type(),
            revoked: met.revoked,
            algorithm: met.key.algorithm().to_owned(),
            fingerprint: met.key.fingerprint(),
        }
    }
}

#[cfg(unix)]
fn config_root() -> Result<std::path::PathBuf, String> {
    purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine to keep a pool in.".to_owned())
}

#[cfg(unix)]
fn docker_here() -> Result<purlis_core::dockerpool::Docker, String> {
    purlis_core::poolsetup::docker_here()
        .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())
}

/// Pool `name`'s connection, as `config` keeps it.
#[cfg(unix)]
fn kept(config: &std::path::Path, name: &str) -> Result<PoolConnection, String> {
    use purlis_core::runners::RemoteEngine;
    use purlis_core::tlsroute::KeyFrom;
    if let Some(native) = crate::nativehosts::connection(config, name)? {
        return Ok(native);
    }
    let pools = purlis_core::runners::pools(config).map_err(|why| why.to_string())?;
    let pool = pools
        .iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| {
            format!(
                "no pool named {} on this machine has a connection to change",
                purlis_core::shown::short(name)
            )
        })?;
    let context = pool.docker_context().map(str::to_owned);
    let path = |path: &std::path::Path| path.display().to_string();
    match pool.remote_engine() {
        None => Err(format!(
            "pool {name} runs on this machine's Docker, so it has no connection to change"
        )),
        Some(RemoteEngine::Ssh(remote)) => Ok(PoolConnection {
            route: remote.route.spelled(),
            identity: remote.route.identity().map(path),
            context,
            ..PoolConnection::default()
        }),
        Some(RemoteEngine::Tls(remote)) => {
            let (key, key_vault, key_name) = match &remote.files.key {
                KeyFrom::File(file) => (Some(path(file)), None, None),
                KeyFrom::Vault { vault, key, .. } => (None, Some(vault.clone()), Some(key.clone())),
            };
            Ok(PoolConnection {
                route: remote.route.spelled(),
                ca: Some(path(&remote.files.ca)),
                cert: Some(path(&remote.files.cert)),
                key,
                key_vault,
                key_name,
                context,
                ..PoolConnection::default()
            })
        }
    }
}

/// Where pool `name`'s client key comes from now, where it is reached over TLS.
#[cfg(unix)]
fn key_kept(
    config: &std::path::Path,
    name: &str,
) -> Result<Option<purlis_core::tlsroute::KeyFrom>, String> {
    use purlis_core::runners::RemoteEngine;
    let pools = purlis_core::runners::pools(config).map_err(|why| why.to_string())?;
    Ok(pools
        .iter()
        .find(|pool| pool.name() == name)
        .and_then(|pool| match pool.remote_engine() {
            Some(RemoteEngine::Tls(remote)) => Some(remote.files.key.clone()),
            _ => None,
        }))
}

/// **`to`, as Connect reads a machine**, or why it can't be, before anything is contacted. A vault
/// entry is one of the project at `root`'s, but for the one the pool uses already, `was`: that
/// stays its own project's, whichever project is in front.
#[cfg(unix)]
fn chosen(
    to: &PoolConnection,
    root: &std::path::Path,
    was: Option<&purlis_core::tlsroute::KeyFrom>,
) -> Result<purlis_core::poolsetup::Chosen, String> {
    use purlis_core::tlsroute::{Files, KeyFrom, is_tcp};
    let filled = |text: &Option<String>| {
        text.as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    // A path typed from the home, as the fields suggest (`~/.docker/ca.pem`), is kept absolute.
    let env = purlis_core::secrets::Env::from_process();
    let path = |typed: &str| purlis_core::secrets::expanduser(typed, &env);
    let route = to.route.trim().to_owned();
    if route.is_empty() {
        return Err("Name the machine's address.".to_owned());
    }
    let tls = if is_tcp(&route) {
        let (Some(ca), Some(cert)) = (filled(&to.ca), filled(&to.cert)) else {
            return Err("Name the authority's file and your client certificate's.".to_owned());
        };
        let key = match (filled(&to.key), filled(&to.key_vault), filled(&to.key_name)) {
            (Some(key), None, None) => KeyFrom::File(path(&key)),
            (None, Some(vault), Some(key)) => match was {
                Some(
                    kept @ KeyFrom::Vault {
                        vault: same,
                        key: entry,
                        ..
                    },
                ) if *same == vault && *entry == key => kept.clone(),
                _ => KeyFrom::Vault {
                    plane: root.to_path_buf(),
                    vault,
                    key,
                },
            },
            _ => {
                return Err(
                    "Name your client certificate's key: its file, or the vault and key that hold it."
                        .to_owned(),
                );
            }
        };
        Some(Files::new(path(&ca), path(&cert), key)?)
    } else {
        None
    };
    Ok(purlis_core::poolsetup::Chosen {
        identity: filled(&to.identity)
            .filter(|_| tls.is_none())
            .map(|file| path(&file)),
        route,
        trusted: None,
        tls,
        trusted_tls: None,
        docker_context: None,
        owned: false,
    })
}

/// `to`'s address and key file, for the native SSH host it is a change of (#10266): over SSH
/// alone, as it has no Docker to reach over TLS.
#[cfg(unix)]
fn over_ssh(to: &purlis_core::poolsetup::Chosen) -> Result<(&str, Option<&str>), String> {
    if to.tls.is_some() {
        return Err(
            "This pool runs chats without Docker, so it is reached over SSH. Write an address that \
             starts with ssh://."
                .to_owned(),
        );
    }
    Ok((
        &to.route,
        to.identity.as_deref().and_then(|file| file.to_str()),
    ))
}

/// **How pool `pool` is reached now.** It contacts nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_connection(pool: String) -> Result<PoolConnection, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_connection",
            "reading how the pool is reached",
            move || kept(&config_root()?, &pool),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = pool;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **The machine at `to` met, for pool `pool`** (#10265, ADR 0123 §3): the key it shows or the CA
/// its certificate is signed by, with nothing signed in and nothing kept.
#[tauri::command]
#[specta::specta]
pub async fn pool_connection_meet(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
    to: PoolConnection,
) -> Result<PoolMet, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "pool_connection_meet",
            "contacting the machine",
            move || {
                use purlis_core::poolsetup::{self, Pressed};
                let config = config_root()?;
                // Refused where the pool is gone, or has no connection.
                kept(&config, &pool)?;
                let to = chosen(&to, &root, key_kept(&config, &pool)?.as_ref())?;
                if crate::nativehosts::is_one(&config, &pool)? {
                    let (on, identity) = over_ssh(&to)?;
                    return Ok(crate::nativehosts::met(on, identity));
                }
                Ok(
                    match poolsetup::connecting::meet_chosen(&config, &docker_here()?, &to) {
                        Pressed::Met(met) => PoolMet::from(&met),
                        Pressed::MetCa(met) => PoolMet::Ca {
                            fingerprint: met.fingerprint.shown(),
                            subject: met.subject,
                            file: met.file,
                        },
                        Pressed::Found(finding) => PoolMet::NotMet {
                            why: poolsetup::connect_said(&finding),
                        },
                    },
                )
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pool, to);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Trust the machine at `to`, and reach pool `pool` there from now on** (#10265): met again and
/// held to `fingerprint`, the one the person saw, its engine checked for the pool's image, and
/// only then kept. Answers what went wrong, with nothing kept, or nothing. Once it is kept the
/// pool's link is taken at once.
#[tauri::command]
#[specta::specta]
pub async fn pool_connection_trust(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
    to: PoolConnection,
    fingerprint: String,
) -> Result<Option<String>, String> {
    let held = planes.held(&plane)?;
    #[cfg(unix)]
    {
        crate::answer("pool_connection_trust", "checking the machine", move || {
            use purlis_core::poolsetup;
            let config = config_root()?;
            // A runner being made or replaced there is made where the pool is reached now.
            let _moving = match crate::poolchange::Moving::begin(&config, &pool) {
                Ok(moving) => moving,
                Err(why) => return Ok(Some(why)),
            };
            let to = chosen(&to, held.root(), key_kept(&config, &pool)?.as_ref())?;
            if crate::nativehosts::is_one(&config, &pool)? {
                let (on, identity) = over_ssh(&to)?;
                let reached =
                    crate::nativehosts::reach_on(&config, &pool, on, identity, &fingerprint);
                if reached.is_ok() {
                    held.chats().sessions().link_pool_now(&pool);
                }
                return Ok(reached.err());
            }
            let trusted = poolsetup::connecting::trust_pool_at(
                &config,
                &docker_here()?,
                &pool,
                &to,
                &fingerprint,
            )
            .map_err(|why| why.to_string())?;
            Ok(match trusted {
                Ok(()) => {
                    held.chats().sessions().link_pool_now(&pool);
                    None
                }
                Err(finding) => Some(poolsetup::connect_said(&finding)),
            })
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (held, pool, to, fingerprint);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use purlis_core::tlsroute::KeyFrom;

    fn over_tls(vault: &str, entry: &str) -> PoolConnection {
        PoolConnection {
            route: "tcp://lab:2376".to_owned(),
            ca: Some("/certs/ca.pem".to_owned()),
            cert: Some("/certs/cert.pem".to_owned()),
            key_vault: Some(vault.to_owned()),
            key_name: Some(entry.to_owned()),
            ..PoolConnection::default()
        }
    }

    /// **A pool's vault entry stays its own project's** (#10265): trusting its machine again from
    /// another project's window does not look the key up there.
    #[test]
    fn a_vault_entry_left_as_it_was_stays_the_project_it_was_picked_in() {
        let was = KeyFrom::Vault {
            plane: "/work/first".into(),
            vault: "infra".to_owned(),
            key: "docker".to_owned(),
        };
        let from = |to: &PoolConnection| {
            chosen(to, std::path::Path::new("/work/second"), Some(&was))
                .unwrap()
                .tls
                .unwrap()
                .key
        };
        assert_eq!(from(&over_tls("infra", "docker")), was);
        assert_eq!(
            from(&over_tls("infra", "another")),
            KeyFrom::Vault {
                plane: "/work/second".into(),
                vault: "infra".to_owned(),
                key: "another".to_owned(),
            },
            "one picked now is the project in front's"
        );
    }
}
