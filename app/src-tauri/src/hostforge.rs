// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge token a native SSH host holds for a project, given and revoked from Settings ›
//! Pools** (#10267): with one, that project's chats there reach the forge from the machine itself,
//! with this desktop's link down too.
//!
//! - **The token crosses once, inward**, as a pasted sign-in's does ([`ForgeToken`]): it is checked
//!   here with the forge, sent to the machine over its pinned ssh, and kept nowhere on this desktop.
//!   No answer holds it.
//! - **It goes only where a sign-in may** ([`Bound::of_a_native_host`]): a machine paired from here,
//!   its host key confirmed, where no chat ran without the sandbox. That is asked before the forge
//!   is, and again before anything is sent.
//! - **What a machine holds is asked of it each time**, and kept nowhere here.

use crate::forgeaccounts::ForgeToken;
use crate::planes::PlaneId;

/// One forge the project's repos are on, and what a machine holds for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HostForgeRow {
    /// `github` or `gitlab`.
    pub kind: String,
    /// The forge, as a sentence names it (`GitHub`, `GitLab`).
    pub title: String,
    pub host: String,
    /// The project's confirmed repos there: what a token is given for.
    pub repos: Vec<String>,
    /// The repos the machine holds a token for; none where it holds no token for this forge.
    pub held: Option<Vec<String>>,
    /// The forge's page that makes a token.
    pub create_at: String,
    /// The forge's page that lists the person's tokens, to delete one there.
    pub tokens_at: String,
}

/// A repo a token was not given for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HostForgeLeftOut {
    pub path: String,
    pub why: String,
}

/// What came of giving a machine a token.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HostForgeGiven {
    pub rows: Vec<HostForgeRow>,
    pub left_out: Vec<HostForgeLeftOut>,
}

#[cfg(not(all(unix, feature = "forge-wiring")))]
const NOT_HERE: &str = "purlis gives a machine a forge token on macOS and Linux only.";

/// **What the machine of pool `pool` holds for the open project `open`**, forge by forge: asked of
/// the machine now, so it fails while the machine cannot be reached.
#[tauri::command]
#[specta::specta]
pub async fn native_host_forge(
    planes: tauri::State<'_, crate::planes::Planes>,
    pool: String,
    plane: PlaneId,
) -> Result<Vec<HostForgeRow>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(all(unix, feature = "forge-wiring"))]
    {
        crate::answer(
            "native_host_forge",
            "asking a machine for its forge tokens",
            move || on::Project::at(root)?.held_on(&pool),
        )
        .await
    }
    #[cfg(not(all(unix, feature = "forge-wiring")))]
    {
        let _ = (root, pool);
        Err(NOT_HERE.to_owned())
    }
}

/// **Gives the machine of pool `pool` the pasted `token`** for the open project's confirmed repos on
/// the forge `kind` at `host`, checked with the forge first. It takes the place of the one the
/// machine held for them. The person's press alone.
///
/// Refused from a window that does not show the project: only its own window or one of its tab
/// windows changes what its chats reach (#10003).
#[tauri::command]
#[specta::specta]
pub async fn give_native_host_forge_token(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    pool: String,
    plane: PlaneId,
    kind: String,
    host: String,
    token: ForgeToken,
) -> Result<HostForgeGiven, String> {
    crate::settings::written_from(&window, &plane)?;
    let token = token.pasted();
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(all(unix, feature = "forge-wiring"))]
    {
        crate::answer(
            "give_native_host_forge_token",
            "giving a machine a forge token",
            move || on::Project::at(root)?.give(&pool, &kind, &host, token),
        )
        .await
    }
    #[cfg(not(all(unix, feature = "forge-wiring")))]
    {
        let _ = (root, pool, kind, host, token);
        Err(NOT_HERE.to_owned())
    }
}

/// **Has the machine of pool `pool` forget the token it holds** for the open project on the forge
/// host `host`: its chats' next request there finds none. It fails where the machine cannot be
/// reached, which then still holds it. The person's press alone.
///
/// Refused from a window that does not show the project: only its own window or one of its tab
/// windows changes what its chats reach (#10003).
#[tauri::command]
#[specta::specta]
pub async fn revoke_native_host_forge_token(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    pool: String,
    plane: PlaneId,
    host: String,
) -> Result<Vec<HostForgeRow>, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(all(unix, feature = "forge-wiring"))]
    {
        crate::answer(
            "revoke_native_host_forge_token",
            "revoking a machine's forge token",
            move || on::Project::at(root)?.revoke(&pool, host),
        )
        .await
    }
    #[cfg(not(all(unix, feature = "forge-wiring")))]
    {
        let _ = (root, pool, host);
        Err(NOT_HERE.to_owned())
    }
}

#[cfg(all(unix, feature = "forge-wiring"))]
mod on {
    use std::path::{Path, PathBuf};

    use purlis_core::driver::OnSshHost;
    use purlis_core::forge::Kind;
    use purlis_core::forge::accounts::{Pasted, Reach};
    use purlis_core::forge::confirmed::ConfirmedRepo;
    use purlis_core::forge::hostroute::credential::{Ask, Status};
    use purlis_core::forge::hostroute::give;
    use purlis_core::forge::route::HostScope;
    use purlis_core::poollogins::Bound;

    use super::{HostForgeGiven, HostForgeLeftOut, HostForgeRow};
    use crate::forgeroute::prod::ConfirmedRecorded;

    /// The open project, as a machine's tokens are held for it.
    pub(super) struct Project {
        pub(super) config: PathBuf,
        /// Its id, as a chat's start names it to the machine.
        pub(super) id: String,
        pub(super) confirmed: Vec<ConfirmedRepo>,
    }

    impl Project {
        pub(super) fn at(root: PathBuf) -> Result<Self, String> {
            let config = purlis_core::machine::config_root()
                .ok_or("purlis found no home directory to read this machine's pools from")?;
            let id = purlis_core::scaffold::planefile::id_to_hold_by(&root)
                .map_err(|why| why.to_string())?;
            // The repos an account of the person's serves here: a token serves no other there.
            let confirmed = ConfirmedRecorded::new(config.clone())
                .confirmed_with_serving(&root)
                .into_iter()
                .filter(|(_, _, serving)| serving.is_ok())
                .map(|(repo, _, _)| repo)
                .collect();
            Ok(Self {
                config,
                id,
                confirmed,
            })
        }

        pub(super) fn held_on(&self, pool: &str) -> Result<Vec<HostForgeRow>, String> {
            let ask = Ask::Status {
                project: self.id.clone(),
            };
            Ok(self.rows(&asked(&self.config, pool, &ask)?))
        }

        /// Asked of the machine whatever ran there: a token is always taken back.
        pub(super) fn revoke(&self, pool: &str, host: String) -> Result<Vec<HostForgeRow>, String> {
            let ask = Ask::Revoke {
                project: self.id.clone(),
                host: Some(host),
            };
            Ok(self.rows(&asked(&self.config, pool, &ask)?))
        }

        pub(super) fn give(
            &self,
            pool: &str,
            kind: &str,
            host: &str,
            token: Pasted,
        ) -> Result<HostForgeGiven, String> {
            self.give_with(
                &crate::forgeaccounts::host_scope()?,
                pool,
                (crate::forgeaccounts::kind_of(kind)?, host),
                token,
                &crate::forgeaccounts::token_check,
                &|ask| asked(&self.config, pool, ask),
            )
        }

        /// [`Self::give`], with the forge reached by `reach` and the machine asked by `ask`.
        pub(super) fn give_with(
            &self,
            scope: &HostScope,
            pool: &str,
            (kind, host): (Kind, &str),
            token: Pasted,
            reach: Reach<'_>,
            ask: &dyn Fn(&Ask) -> Result<Vec<Status>, String>,
        ) -> Result<HostForgeGiven, String> {
            may_hold(&self.config, pool)?;
            let checked =
                give::checked(scope, &self.id, kind, host, token, &self.confirmed, reach)?;
            // The forge may have taken a while: a chat could have started there meanwhile.
            may_hold(&self.config, pool)?;
            let held = ask(&Ask::Set {
                given: checked.given,
            })?;
            Ok(HostForgeGiven {
                rows: self.rows(&held),
                left_out: checked
                    .left_out
                    .into_iter()
                    .map(|one| HostForgeLeftOut {
                        path: one.path,
                        why: one.why,
                    })
                    .collect(),
            })
        }

        /// A row for each forge host the project has a confirmed repo on, and for each the machine
        /// holds a token for: one held for repos no longer confirmed can still be revoked.
        pub(super) fn rows(&self, held: &[Status]) -> Vec<HostForgeRow> {
            let mut forges: Vec<(Kind, &str)> = Vec::new();
            let kept = held
                .iter()
                .filter_map(|one| Some((Kind::parse(&one.kind)?, one.host.as_str())));
            for forge in self
                .confirmed
                .iter()
                .map(|repo| (repo.kind, repo.host.as_str()))
                .chain(kept)
            {
                if !forges.contains(&forge) {
                    forges.push(forge);
                }
            }
            forges.sort_by_key(|(kind, host)| (kind.word(), *host));
            forges
                .into_iter()
                .map(|(kind, host)| {
                    let mut repos: Vec<String> = self
                        .confirmed
                        .iter()
                        .filter(|repo| repo.kind == kind && repo.host == host)
                        .map(|repo| repo.path.clone())
                        .collect();
                    repos.sort();
                    repos.dedup();
                    let (create_at, tokens_at) = pages(kind, host, repos.first());
                    HostForgeRow {
                        kind: kind.word().to_owned(),
                        title: kind.display().to_owned(),
                        host: host.to_owned(),
                        held: held
                            .iter()
                            .find(|one| one.kind == kind.word() && one.host == host)
                            .map(|one| one.repos.iter().map(|repo| repo.path.clone()).collect()),
                        repos,
                        create_at,
                        tokens_at,
                    }
                })
                .collect()
        }
    }

    /// The pages of the forge that make such a token and that list them. A GitLab project's tokens
    /// are on its own page, so it is `repo`'s.
    fn pages(kind: Kind, host: &str, repo: Option<&String>) -> (String, String) {
        match kind {
            Kind::GitHub => (
                format!("https://{host}/settings/personal-access-tokens/new"),
                format!("https://{host}/settings/personal-access-tokens"),
            ),
            Kind::GitLab => {
                let page = match repo {
                    Some(repo) => format!("https://{host}/{repo}/-/settings/access_tokens"),
                    None => format!("https://{host}"),
                };
                (page.clone(), page)
            }
        }
    }

    /// Refused unless pool `pool` is a native SSH host that may be sent a credential now.
    fn may_hold(config: &Path, pool: &str) -> Result<(), String> {
        match Bound::of_a_native_host(config, pool, None)? {
            Some(_) => Ok(()),
            None => Err(format!(
                "pool {pool} is not a machine that runs chats without Docker, so it holds no forge \
                 token of its own"
            )),
        }
    }

    fn asked(config: &Path, pool: &str, ask: &Ask) -> Result<Vec<Status>, String> {
        OnSshHost::of(crate::runnerlinks::here_in(config), pool)
            .forge_credential(ask)
            .map_err(|why| why.to_string())
    }
}

#[cfg(all(test, unix, feature = "forge-wiring"))]
mod tests;
