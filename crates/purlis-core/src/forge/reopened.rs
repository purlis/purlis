// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge route of a chat that outlived its host, opened again by the next one** (#10465, ADR
//! 0068 as amended for #10269).
//!
//! Such a chat holds four things nobody can change for it: its sentinel, the path of `gh`'s socket,
//! the path of the certificate authority its git and `glab` trust, and its egress proxy's port. So
//! its route is opened again behind those. Its `CONNECT` door and the hand-off secret are its
//! proxy's alone to know, and are new.
//!
//! - **The kind of route it had, or none.** One of the host's own is never replaced by the
//!   desktop's, nor the other way round. One that cannot be opened again stays closed: its proxy
//!   still tunnels to no forge host, as its plan says.
//! - **Never wider.** The host's own serves the repos the chat had that its credential still names.
//!   With no credential left for them there is no route. What it serves then is what the host after
//!   it opens it by ([`Held::to_keep`]), so a repo or a protection is not back at one restart after
//!   it went at the one before, and a route that stayed closed stays so.
//! - **A new certificate authority for the host's own.** The last one's key was in that host's
//!   memory and nowhere else, and is not kept for this. The chat's copy of the certificate is
//!   written over, which a program it starts from then on reads.
//!
//! **Tier** (ADR 0069): nothing is stored. What the next host needs ([`Kept`]) holds the sentinel,
//! and is kept in memory alone, with the rest of the chat. The run's folders were made by the last
//! host, are marked as this one's ([`forgewire::note_held`]), and go with the chat. They are marked
//! as its program's too ([`note_used`]), which alone runs between a host's crash and the next one's
//! start.

use std::any::Any;
use std::io::{self, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use purlis_session_protocol::forge::{Forwarded, Opens};
use serde::{Deserialize, Serialize};

use super::hostroute::gate::HostGate;
use super::hostroute::route::{Had, HostRoute, Run, Was};
use super::proxy::listener::{PushGate, Wiring};
use crate::forgewire::{self, ExposeSecret as _, Inputs};
use crate::sandbox::egress::handoff::Secret;

/// **What the next host needs to open a chat's route again.** It holds the chat's sentinel, so it
/// is kept in memory alone and is in no `Debug` line.
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
    /// The purlis that wrote it: a restart is of one version, and another's is not read.
    by: String,
    /// The run's folder in the forge route's root.
    dir: PathBuf,
    /// `gh`'s socket, in it.
    socket: PathBuf,
    /// The chat's wire folder, where its copy of the certificate is.
    wire: Option<PathBuf>,
    route: Of,
    /// `wire` again, for what removes it with the chat ([`Self::wire_folder`]).
    #[serde(skip)]
    made: Arc<OnceLock<PathBuf>>,
}

/// **A chat's wire folder, removed when this is dropped**: held from its start beside its route,
/// before the folder is made.
pub struct WireFolder(Arc<OnceLock<PathBuf>>);

impl Drop for WireFolder {
    fn drop(&mut self) {
        if let Some(folder) = self.0.get() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// Whose route it is.
#[derive(Clone, Serialize, Deserialize)]
enum Of {
    /// This machine's own (#10267).
    Host {
        sentinel: String,
        repos: Vec<Had>,
        /// The desktop's route for the run, where its start carried one: whom it asks.
        desktop: Option<Forwarded>,
    },
    /// The desktop's, carried over the link (#8734).
    Desktop(Forwarded),
}

impl Kept {
    /// This machine's own `route`, wired from `inputs`, whose start carried `desktop`.
    pub fn of_host(route: &HostRoute, inputs: &Inputs, desktop: Option<&Forwarded>) -> Self {
        let of = Of::Host {
            sentinel: inputs.sentinel.expose_secret().to_owned(),
            repos: route.repos().to_vec(),
            desktop: desktop.cloned(),
        };
        Self::of(inputs, of)
    }

    /// The desktop's route `forwarded`, wired from `inputs`.
    pub fn of_desktop(forwarded: &Forwarded, inputs: &Inputs) -> Self {
        Self::of(inputs, Of::Desktop(forwarded.clone()))
    }

    fn of(inputs: &Inputs, route: Of) -> Self {
        Self {
            by: env!("CARGO_PKG_VERSION").to_owned(),
            dir: inputs
                .gh_socket
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            socket: inputs.gh_socket.clone(),
            wire: None,
            route,
            made: Arc::default(),
        }
    }

    /// What removes the chat's wire folder with it, for its host to hold.
    pub fn wire_folder(&self) -> WireFolder {
        WireFolder(Arc::clone(&self.made))
    }

    /// With the wire folder the chat's environment `env` names, once its line is composed: one
    /// purlis made for a chat of the project at `root`, whatever else a variable there says.
    #[must_use]
    pub fn wired_by(mut self, env: &[(String, String)], root: &Path) -> Self {
        self.wire = env
            .iter()
            .filter(|(name, _)| name == forgewire::GLAB_CA_ENV)
            .filter_map(|(_, ca)| Path::new(ca).parent())
            .find_map(|folder| {
                // As `root` spells it: its sandbox may have the project by another name.
                let within = forgewire::wire_folder(root);
                let at = within.join(folder.file_name()?);
                let real = |at: &Path| std::fs::canonicalize(at).ok();
                let is_there = real(folder.parent()?)? == real(&within)?;
                (is_there && is_a_wire_folder_of(&at, root)).then_some(at)
            });
        if let Some(folder) = &self.wire {
            let _ = self.made.set(folder.clone());
        }
        self
    }

    /// This, for the host after the one that opened it for `repos`. The desktop's names none.
    fn now_for(mut self, repos: Vec<Had>) -> Self {
        if let Of::Host { repos: had, .. } = &mut self.route {
            *had = repos;
        }
        self
    }

    /// What [`Self::to_value`] wrote, by this version: **never told in serde's own words**, which
    /// quote what they could not read, and that may be the sentinel.
    fn read(kept: &serde_json::Value) -> Result<Self, &'static str> {
        // Its version first.
        if kept.get("by").and_then(|by| by.as_str()) != Some(env!("CARGO_PKG_VERSION")) {
            return Err("another version of purlis wrote what is kept of it");
        }
        Self::deserialize(kept).map_err(|_| "what is kept of it does not read back whole")
    }

    /// As its host keeps it, reading nothing in it.
    pub fn to_value(&self) -> Option<serde_json::Value> {
        serde_json::to_value(self).ok()
    }
}

/// Whether `folder` is, by its path, one purlis makes for a chat of the project at `root`.
fn is_a_wire_folder_of(folder: &Path, root: &Path) -> bool {
    folder.parent() == Some(forgewire::wire_folder(root).as_path())
        && folder
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(forgewire::is_a_wire_folder)
}

/// A chat whose route is opened again.
pub struct Again<'a> {
    /// This machine's config home, where its credentials are.
    pub config_root: Option<&'a Path>,
    /// The project's id, and where it is on this machine.
    pub project: &'a str,
    pub root: &'a Path,
    /// The chat's id, and the run its start began.
    pub chat: &'a str,
    pub run: &'a str,
    /// What opens streams to the window that started it, where one could come back for it.
    pub opens: Option<Opens>,
    /// This binary, git's credential helper.
    pub exe: PathBuf,
    /// The folder every run's route on this machine is made in.
    pub routes: &'a Path,
}

/// **A route opened again**: where the chat's egress proxy hands its forge connections now, and the
/// secret it proves itself with.
pub struct Reopened {
    pub door: SocketAddr,
    pub handoff: Secret,
}

/// What is held for as long as the chat's confinement: its route, where it was opened again, and
/// then its folders, which go once its route has closed.
pub struct Held {
    _route: Option<Box<dyn Any + Send + Sync>>,
    _folders: Folders,
    kept: Option<serde_json::Value>,
}

impl Held {
    /// Nothing held yet of the route `kept` opens again: until it opens, the host after this one
    /// is to give it no repo.
    fn closed(kept: &serde_json::Value) -> Self {
        let kept = Kept::read(kept).ok();
        Self {
            _route: None,
            _folders: Folders(Vec::new()),
            kept: kept.and_then(|kept| kept.now_for(Vec::new()).to_value()),
        }
    }

    /// **What the host after this one opens the route by** (#10603): the repos and the protected
    /// branches it has now, and none where one of the host's own stayed closed. `None` where what
    /// this one was given could not be used at all.
    pub fn to_keep(&self) -> Option<&serde_json::Value> {
        self.kept.as_ref()
    }
}

/// The run's folders, removed when dropped.
struct Folders(Vec<PathBuf>);

impl Drop for Folders {
    fn drop(&mut self) {
        for folder in &self.0 {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// [`open`] on this machine, for chat `chat` of the project `project` at `root`, whose start began
/// `run`: what a host asks as it takes the chat back.
pub fn open_here(
    (project, root): (&str, &Path),
    (chat, run): (&str, &str),
    opens: Option<Opens>,
    kept: &serde_json::Value,
) -> (Held, Result<Reopened, String>) {
    let Some(routes) = forgewire::route_root(&crate::sandbox::Machine::this()) else {
        let why = "this machine has no forge route folder";
        return (Held::closed(kept), Err(why.into()));
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(why) => return (Held::closed(kept), Err(why.to_string())),
    };
    let config_root = crate::machine::config_root_a_start_may_change();
    let again = Again {
        config_root: config_root.as_deref(),
        project,
        root,
        chat,
        run,
        opens,
        exe,
        routes: &routes,
    };
    open(again, kept)
}

/// [`sweep`] on this machine, once a host has taken back the chats it could.
pub fn sweep_here(roots: &[&Path], ended: &[u32]) {
    let routes = forgewire::route_root(&crate::sandbox::Machine::this());
    sweep(routes.as_deref(), roots, ended);
}

/// **Opens the route `kept` says the chat had**, or says why it stays closed. What is held either
/// way removes its folders with the chat. Blocking.
pub fn open(again: Again<'_>, kept: &serde_json::Value) -> (Held, Result<Reopened, String>) {
    let gate = again.config_root.map(|config_root| {
        Arc::new(HostGate::new(
            config_root,
            again.project,
            again.root,
            again.chat,
            &again.exe,
        )) as Arc<dyn PushGate>
    });
    open_with(again, kept, gate, |wiring| wiring)
}

/// [`open`], with the push gate of a route of the host's own given and its wiring changed: a test's
/// forge.
pub fn open_with(
    again: Again<'_>,
    kept: &serde_json::Value,
    gate: Option<Arc<dyn PushGate>>,
    rewired: impl FnOnce(Wiring) -> Wiring,
) -> (Held, Result<Reopened, String>) {
    let mut held = Held::closed(kept);
    let opened = (|| -> Result<Reopened, String> {
        let kept = Kept::read(kept)?;
        // Held from here, whether its route opens or not.
        held._folders.0 = taken_over(&kept, &again)?;
        let was_kept = kept.clone();
        let (route, reopened) = match kept.route {
            Of::Desktop(forwarded) => over_the_link(&forwarded, again.opens, &kept.dir)?,
            Of::Host {
                sentinel,
                repos,
                desktop,
            } => {
                if repos.is_empty() {
                    return Err("it stayed closed at a restart before this one".to_owned());
                }
                let (Some(config_root), Some(gate)) = (again.config_root, gate) else {
                    return Err("this machine keeps no credentials".to_owned());
                };
                let wire = kept.wire.ok_or("where its certificate is was not kept")?;
                let run = Run {
                    config_root,
                    project: again.project,
                    root: again.root,
                    chat: again.chat,
                    run: again.run,
                    desktop: desktop.as_ref().zip(again.opens),
                    exe: again.exe,
                    routes: again.routes,
                };
                let was = Was {
                    dir: kept.dir,
                    socket: kept.socket,
                    sentinel,
                    repos,
                };
                let (route, inputs) = HostRoute::open_again_with(run, was, gate, rewired)?
                    .ok_or("this machine holds no credential for its repositories now")?;
                put_in_place(&inputs.ca_cert, &wire.join(forgewire::CA_COPY))
                    .map_err(|why| format!("its certificate was not replaced: {why}"))?;
                held.kept = was_kept.now_for(route.repos().to_vec()).to_value();
                let reopened = Reopened {
                    door: inputs.door,
                    handoff: inputs.handoff,
                };
                (Box::new(route) as Box<dyn Any + Send + Sync>, reopened)
            }
        };
        held._route = Some(route);
        Ok(reopened)
    })();
    (held, opened)
}

/// The desktop's route again: its doors, carrying each connection to its window as before.
fn over_the_link(
    forwarded: &Forwarded,
    opens: Option<Opens>,
    dir: &Path,
) -> Result<(Box<dyn Any + Send + Sync>, Reopened), String> {
    let opens = opens.ok_or("no window can come back for it")?;
    let doors = super::forwarding::doors_again(forwarded, opens, dir)
        .map_err(|why| format!("its doors did not open: {why}"))?;
    let reopened = Reopened {
        door: doors.door(),
        handoff: doors.handoff().clone(),
    };
    Ok((Box::new(doors), reopened))
}

fn not_its_own(at: &Path) -> String {
    format!("{} is not a folder of its route", at.display())
}

/// `at`, where it is a real folder and no link.
fn a_real_folder(at: &Path) -> Result<&Path, String> {
    let is_one = std::fs::symlink_metadata(at).is_ok_and(|found| found.is_dir());
    is_one.then_some(at).ok_or_else(|| not_its_own(at))
}

/// The run's folder `kept` names: one purlis made in `routes`, the one place it makes them, never a
/// link and never anywhere else, whatever `kept` says.
fn its_run_folder<'a>(kept: &'a Kept, routes: &Path) -> Result<&'a Path, String> {
    let is_a_run = kept
        .dir
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(forgewire::pid_of_route_folder);
    if kept.dir.parent() != Some(routes)
        || is_a_run.is_none()
        || kept.socket.parent() != Some(kept.dir.as_path())
    {
        return Err(not_its_own(&kept.dir));
    }
    a_real_folder(&kept.dir)
}

/// The same for the wire folder `kept` names, if any, of the project at `root`, with no link on the
/// way to it either.
fn its_wire_folder<'a>(kept: &'a Kept, root: &Path) -> Result<Option<&'a Path>, String> {
    let Some(wire) = &kept.wire else {
        return Ok(None);
    };
    if !is_a_wire_folder_of(wire, root) {
        return Err(not_its_own(wire));
    }
    crate::contain::no_link_on_the_way(root, wire).map_err(|why| why.to_string())?;
    a_real_folder(wire).map(Some)
}

/// **The folders `kept` names, this process's from now on** ([`its_run_folder`],
/// [`its_wire_folder`]).
fn taken_over(kept: &Kept, again: &Again<'_>) -> Result<Vec<PathBuf>, String> {
    let run = its_run_folder(kept, again.routes)?;
    let mut folders = Vec::new();
    let mut take = |at: &Path| -> Result<(), String> {
        forgewire::note_held(at).map_err(|why| why.to_string())?;
        folders.push(at.to_path_buf());
        Ok(())
    };
    let taken = take(run)
        .and_then(|()| its_wire_folder(kept, again.root))
        .and_then(|wire| wire.map_or(Ok(()), &mut take));
    if let Err(why) = taken {
        // What was taken before it is this chat's own, and goes now: no route is opened in it.
        drop(Folders(folders));
        return Err(why);
    }
    Ok(folders)
}

/// **Notes that `process`, the chat's program, uses the route `kept` opens again** (#10603), in each
/// of its folders: the program outlives a crash of its host, so no sweep before the next one starts
/// takes them. `kept` is what this process composed for a chat of the project at `root`, and `routes`
/// is where every run's route is made. Nothing is written unless both are folders the next host
/// would take over: none is a link, or reached through one (#10781). Blocking.
pub fn note_used(
    routes: &Path,
    root: &Path,
    kept: &serde_json::Value,
    process: u32,
) -> io::Result<()> {
    let kept = Kept::read(kept).map_err(io::Error::other)?;
    let run = its_run_folder(&kept, routes).map_err(io::Error::other)?;
    let wire = its_wire_folder(&kept, root).map_err(io::Error::other)?;
    for folder in std::iter::once(run).chain(wire) {
        forgewire::note_used(folder, process)?;
    }
    Ok(())
}

/// [`note_used`] on this machine.
pub fn note_used_here(root: &Path, kept: &serde_json::Value, process: u32) -> io::Result<()> {
    let routes = forgewire::route_root(&crate::sandbox::Machine::this())
        .ok_or_else(|| io::Error::other("this machine has no forge route folder"))?;
    note_used(&routes, root, kept, process)
}

/// The certificate at `new` written over the one at `copy`, in the file a chat's sandbox was given
/// to read. Never through a link.
fn put_in_place(new: &Path, copy: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let pem = std::fs::read(new)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(copy)?;
    file.write_all(&pem)
}

/// **Removes what is left of the routes of chats that ended with a host before this one**: each
/// run's folder in `routes`, and each wire folder of the projects at `roots`, that a process gone
/// since made and none running holds or uses. `ended` are chats' programs this host has just ended,
/// which may not be gone yet: one uses nothing. What made or holds a folder is never one of them, so
/// that is asked of the machine alone.
pub fn sweep(routes: Option<&Path>, roots: &[&Path], ended: &[u32]) {
    if let Some(routes) = routes {
        forgewire::sweep_route_folders(routes, &crate::process::alive, ended);
    }
    for root in roots {
        crate::sandbox::tunnel::sweep_wiring_after(root, ended);
    }
}
