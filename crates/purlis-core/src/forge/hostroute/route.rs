// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One run's forge route from a native SSH host** (#10267): the proxy and the listener the window
//! has for a chat of its own, made on the host over the credential it holds for the chat's project.
//!
//! - **Made only where the host holds a credential for the project** ([`HostRoute::open`] answers
//!   none otherwise), and for the repos of that credential alone.
//! - **It asks the forge nothing to start**: what it must know of a repo came with the credential,
//!   and the default branch is read again at each push ([`super::gate`]). So a chat starts as fast
//!   with the forge slow, and needs the desktop's link for nothing but what the person decides.
//! - **What it does not decide it hands to the desktop** ([`super::desk`]): merges and the other
//!   held acts, whatever this machine's copy of the policy says, since which policy the person
//!   accepted is known on their desktop alone; and a branch this host has no record of the chat
//!   making, a dispatched chat's included.
//! - **What needs the person's accepted policy and is no ask is refused**: a workflow dispatch, and
//!   a self-hosted GitLab's own CI storage.
//!
//! **Tier** (ADR 0069): nothing of its own is stored but the run's private folder, which goes with
//! it. The branches it makes are recorded where the window records them, on this machine
//! ([`crate::forge::createdbranches`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_session_protocol::forge::{Forwarded, Opens};

use super::credential::{self, HostCredentials, Status};
use super::desk::{AsksOnTheDesktop, DesktopRoute};
use super::gate::HostGate;
use crate::enforcement::Family;
use crate::forge::Kind;
use crate::forge::confirmed::address_of;
use crate::forge::createdbranches::{self, Via};
use crate::forge::forwarding::{gone, private_run_dir};
use crate::forge::pin::{PolicyPin, pinned_forge};
use crate::forge::proxy::listener::{Desk, PushGate, RunRoute, Wiring};
use crate::forge::proxy::{AllowedRepo, ChatId, ForgeProxy, ForgeRepoId, Sentinel};
use crate::forge::runobjects::{ForgeLookup, RunObjects, Shared};
use crate::forge::runprotection::RunProtection;
use crate::forgewire::{self, Inputs, SecretString};
use crate::sandbox::egress::handoff::Secret;

/// The run a route is made for.
pub struct Run<'a> {
    /// This machine's config home, where its credentials are.
    pub config_root: &'a Path,
    /// The project's id, as its start names it.
    pub project: &'a str,
    /// Where the project is on this machine.
    pub root: &'a Path,
    /// The chat's id, which owns the branches it makes.
    pub chat: &'a str,
    /// The run's id.
    pub run: &'a str,
    /// The desktop's route for the run and what opens streams to it, where the start carried one.
    pub desktop: Option<(&'a Forwarded, Opens)>,
    /// This binary, git's credential helper.
    pub exe: PathBuf,
    /// The folder every run's route on this machine is made in.
    pub routes: &'a Path,
}

/// **A run's own forge route**, open until it is dropped.
pub struct HostRoute {
    /// Closed before the folder it is in goes.
    doors: Option<RunRoute>,
    proxy: Arc<ForgeProxy>,
    run: ChatId,
    dir: PathBuf,
    repos: Vec<Had>,
}

/// A repo a route serves: which one it is, and the branches no push of its chat may touch.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Had {
    host: String,
    port: u16,
    path: String,
    /// The forge's own id of it, so one made since at the same path is not taken for it.
    id: Option<u64>,
    github: bool,
    protected: Vec<String>,
}

impl Had {
    fn of(repo: &AllowedRepo) -> Self {
        Self {
            host: repo.host().to_owned(),
            port: repo.port(),
            path: repo.path().to_owned(),
            id: repo.forge_id(),
            github: repo.kind() == crate::forge::proxy::Kind::GitHub,
            protected: repo
                .protected_branches
                .iter()
                .chain([&repo.default_branch])
                .cloned()
                .collect(),
        }
    }

    /// `repo` as its chat may have it from here: only where it is this one, and then with the
    /// branches protected as its chat started protected still, besides those that are now.
    fn again(&self, repo: AllowedRepo) -> Option<AllowedRepo> {
        let now = Self::of(&repo);
        let is_this = self.id.is_some()
            && (&now.host, now.port, &now.path, now.id, now.github)
                == (&self.host, self.port, &self.path, self.id, self.github);
        let mut protected: Vec<&str> = now.protected.iter().map(String::as_str).collect();
        protected.extend(self.protected.iter().map(String::as_str));
        protected.sort_unstable();
        protected.dedup();
        is_this.then(|| repo.with_protected_branches(&protected))
    }
}

/// What a chat has of the route the host before this one opened for it (#10465).
pub struct Was {
    /// Its folder, this process's now, and `gh`'s socket in it.
    pub dir: PathBuf,
    pub socket: PathBuf,
    /// The sentinel in its environment.
    pub sentinel: String,
    pub repos: Vec<Had>,
}

impl Drop for HostRoute {
    fn drop(&mut self) {
        self.proxy.retire(&self.run);
        self.doors.take();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl HostRoute {
    /// The route of `run`, and what its chat's sandbox is wired to it from. `None` where this host
    /// holds no credential for the project, or for no forge that policy lets it reach.
    pub fn open(run: Run<'_>) -> Result<Option<(Self, Inputs)>, String> {
        let gate = Arc::new(HostGate::new(
            run.config_root,
            run.project,
            run.root,
            run.chat,
            &run.exe,
        ));
        Self::open_with(run, gate, |wiring| wiring)
    }

    /// [`Self::open`], with the push gate given and its wiring changed: a test's forge.
    pub fn open_with(
        run: Run<'_>,
        gate: Arc<dyn PushGate>,
        rewired: impl FnOnce(Wiring) -> Wiring,
    ) -> Result<Option<(Self, Inputs)>, String> {
        Self::made(run, gate, rewired, None)
    }

    /// **The route of a run whose chat outlived the host that opened it** (#10465), open again
    /// where the chat has it: for the repos it had that the credential names now, and for none
    /// other. `None` where that is none.
    pub fn open_again_with(
        run: Run<'_>,
        was: Was,
        gate: Arc<dyn PushGate>,
        rewired: impl FnOnce(Wiring) -> Wiring,
    ) -> Result<Option<(Self, Inputs)>, String> {
        Self::made(run, gate, rewired, Some(was))
    }

    /// The repos it serves.
    pub fn repos(&self) -> &[Had] {
        &self.repos
    }

    fn made(
        mut run: Run<'_>,
        gate: Arc<dyn PushGate>,
        rewired: impl FnOnce(Wiring) -> Wiring,
        was: Option<Was>,
    ) -> Result<Option<(Self, Inputs)>, String> {
        let pin = Arc::new(PolicyPin::of(run.root));
        let held = credential::status_of(run.config_root, run.project)?;
        let mut repos = allowed(&held, run.root);
        if let Some(was) = &was {
            repos = repos
                .into_iter()
                .filter_map(|repo| was.repos.iter().find_map(|had| had.again(repo.clone())))
                .collect();
        }
        // No repo on a forge an administrator pinned, as on the desktop.
        repos.retain(|repo| pinned_forge(pin.as_ref(), repo.host(), repo.port()).is_none());
        if repos.is_empty() {
            return Ok(None);
        }
        let desk: Option<Arc<dyn Desk>> = match run.desktop.take() {
            Some((forwarded, opens)) => match DesktopRoute::new(forwarded, opens) {
                Ok(desk) => Some(Arc::new(desk)),
                Err(why) => {
                    // The chat is told its request waits, as with the link down.
                    tracing::warn!("purlis: a native host's chat cannot ask the desktop ({why})");
                    None
                }
            },
            None => None,
        };
        // Until a repo has been read once, every push to it is refused.
        gate.warm();
        let id = ChatId::new(run.run);
        let proxy = Arc::new(proxy(&run, &id, &repos).with_pin(pin));
        let sentinel = match &was {
            None => proxy.enrol(&id, repos.clone()),
            Some(was) => {
                let sentinel = Sentinel::held(&was.sentinel)
                    .ok_or("what the chat proves itself with was not kept whole")?;
                proxy.enrol_again(&id, repos.clone(), sentinel.clone());
                sentinel
            }
        };
        let handoff = Secret::random().map_err(|why| why.to_string())?;
        let mut wiring = Wiring::new(id.clone(), proxy.clone(), gate, handoff.clone());
        wiring.desk = desk;
        let failed = |why: std::io::Error| format!("the chat's forge route did not open: {why}");
        purlis_same_user::private_directory(run.routes).map_err(failed)?;
        let dir = match &was {
            None => private_run_dir(run.routes).map_err(failed)?,
            Some(was) => was.dir.clone(),
        };
        // From here its drop takes back all it made.
        let mut route = Self {
            doors: None,
            proxy,
            run: id,
            dir,
            repos: repos.iter().map(Had::of).collect(),
        };
        let doors = RunRoute::open(rewired(wiring), &route.dir).map_err(failed)?;
        let gh_socket = match was {
            None => doors.socket.clone(),
            // The chat's `gh` knows its socket by this path alone, so the new one has it too: a
            // second name for one socket, both in the run's private folder.
            Some(was) => {
                gone(&was.socket).map_err(failed)?;
                std::fs::hard_link(&doors.socket, &was.socket).map_err(failed)?;
                was.socket
            }
        };
        let inputs = Inputs {
            gh_socket,
            ca_cert: doors.ca_cert.clone(),
            sentinel: SecretString::from(sentinel.expose().to_owned()),
            helper_exe: run.exe,
            repos: repos.iter().filter_map(wired).collect(),
            door: doors.door,
            hosts: doors.hosts.clone(),
            handoff,
            root: run.routes.to_path_buf(),
        };
        route.doors = Some(doors);
        Ok(Some((route, inputs)))
    }
}

/// The repos of `held`, as the proxy admits them, each with the project's own protected branches.
fn allowed(held: &[Status], root: &Path) -> Vec<AllowedRepo> {
    let committed = crate::askrisk::committed_protected_branches(root);
    let committed: Vec<&str> = committed.iter().map(String::as_str).collect();
    held.iter()
        .filter_map(|held| Some((held, Kind::parse(&held.kind)?)))
        .flat_map(|(held, kind)| {
            let (host, port) = address_of(&held.host);
            let committed = &committed;
            held.repos.iter().filter_map(move |repo| {
                let mut allowed = AllowedRepo::new(
                    credential::proxy_kind(kind),
                    &host,
                    port,
                    &repo.path,
                    &repo.default_branch,
                )
                .ok()?
                // Read from the forge by the desktop, with this credential, as it was given.
                .with_forge_id(ForgeRepoId::from_forge_read(repo.repo_id))
                .with_protected_branches(committed);
                if let Some(node) = &repo.node_id {
                    allowed = allowed.with_node_id(node);
                }
                Some(allowed)
            })
        })
        .collect()
}

/// `repo` as a chat's wiring names it; one it cannot name is left to the proxy alone.
fn wired(repo: &AllowedRepo) -> Option<forgewire::Repo> {
    let (owner, name) = repo.path().rsplit_once('/')?;
    let kind = match repo.kind() {
        crate::forge::proxy::Kind::GitHub => forgewire::ForgeKind::GitHub,
        crate::forge::proxy::Kind::GitLab => forgewire::ForgeKind::GitLab,
    };
    forgewire::Repo::new(repo.host(), owner, name, kind).ok()
}

/// The proxy of `run`, reading the host's credential at every request.
fn proxy(run: &Run<'_>, id: &ChatId, repos: &[AllowedRepo]) -> ForgeProxy {
    let credentials = Arc::new(HostCredentials::new(run.config_root, run.project));
    let objects = RunObjects::new(
        id.clone(),
        repos.to_vec(),
        Arc::new(ForgeLookup::new(credentials.clone())),
    );
    let protection = RunProtection::new(
        id.clone(),
        repos.to_vec(),
        Arc::new(ForgeLookup::new(credentials.clone())),
    );
    let record = Arc::new(Record {
        config_root: run.config_root.to_path_buf(),
        project: run.project.to_owned(),
        chat: run.chat.to_owned(),
    });
    let (tips, listed, names, made, gone) = (
        record.clone(),
        record.clone(),
        record.clone(),
        record.clone(),
        record,
    );
    let counted_in = run.root.to_path_buf();
    // Every merge is a held act, and the desktop's, whatever the project's policy says (#10651).
    ForgeProxy::new(Box::new(Shared(credentials)), Box::new(objects))
        .with_merge_stance(Arc::new(crate::forge::mergestance::HoldAway))
        .with_refusals(Box::new(move |chat, refused| {
            crate::enforcement::write_line(
                &counted_in,
                chat.as_str(),
                Family::GuardsForge,
                refused.rule,
                Some(&refused.host),
            );
        }))
        .with_forge_rules(Arc::new(move |host, path, branch| {
            protection.protects(host, path, branch)
        }))
        .with_tips(Arc::new(move |host, repo_id, branch| {
            // A dispatched chat's branch is the desktop's to answer for: its records are there.
            createdbranches::owned_tip_for(
                &tips.config_root,
                &tips.project,
                &tips.chat,
                host,
                repo_id,
                branch,
                &|_| false,
            )
        }))
        .with_recorded(Arc::new(move |host, repo_id| {
            createdbranches::created_by(
                &listed.config_root,
                &listed.project,
                &listed.chat,
                host,
                repo_id,
            )
        }))
        .with_held_names(Arc::new(move |host, repo_id, branch| {
            createdbranches::name_hold(
                &names.config_root,
                &names.project,
                &names.chat,
                host,
                repo_id,
                branch,
                &|_| false,
            )
        }))
        .with_created(Box::new(move |created| {
            if let Err(why) = createdbranches::record_via(
                &made.config_root,
                &made.project,
                &made.chat,
                created,
                Some(Via::Route),
            ) {
                // Unrecorded, every later update to the branch is refused or asked about.
                tracing::warn!("purlis: a branch a chat created was not recorded ({why})");
            }
        }))
        .with_gone(Box::new(move |branches| {
            if let Err(why) =
                createdbranches::forget(&gone.config_root, &gone.project, &gone.chat, branches)
            {
                tracing::warn!("purlis: a branch gone from the forge was not forgotten ({why})");
            }
        }))
        .with_branch_ask(Box::new(AsksOnTheDesktop))
        .with_held(Box::new(AsksOnTheDesktop))
}

/// Whose branches this host's record is read and written for.
struct Record {
    config_root: PathBuf,
    project: String,
    chat: String,
}

#[cfg(test)]
mod tests;
