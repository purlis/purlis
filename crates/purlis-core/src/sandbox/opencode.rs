// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The policy compiled for opencode: a Seatbelt profile charter writes, which the whole harness
//! runs inside (ADR 0067 §2). opencode has no sandbox of its own to hand the policy to.
//!
//! The profile is charter's own, generated here in Rust. Charter does not ship
//! `sandbox-runtime`. Measured against opencode 1.18.33 on macOS, with `sandbox-exec`, real
//! `opencode run` turns and its TUI, and a stand-in model server whose answer ran one shell
//! command through opencode's own tool:
//!
//! - **Closed by default.** The profile starts from `(deny default)` and allows what a harness
//!   and the commands it runs need: running programs, reading files, the terminal, the user
//!   lookups, preferences and file events the system libraries ask for. Asking another process
//!   to act, such as `launchctl submit`, `open` or an Apple event, was refused (measured), so a
//!   command cannot start a program outside the wrap.
//! - **Writes** (rulings V73 and V73a, ADR 0067 §2 as amended). The chat's directory and its
//!   own temp directory, and of opencode's own files only what a turn writes (measured on a
//!   fresh data directory): its sessions database and what is in its log and storage
//!   directories. Writing elsewhere was refused (measured). opencode's own directories are made
//!   by charter before the wrap ([`prepare`]), and the chat may neither make, move nor replace
//!   one: moving the data directory out, changing it and moving it back was measured to work
//!   while the directory itself was writable. Its state (locks it makes with `mkdir`, its last
//!   model) goes to a state directory of the chat's own ([`STATE_ENV`]), never opencode's.
//!   A chat whose directory holds opencode's directories, or is inside one, is not wrapped.
//! - **Nothing a later opencode loads.** opencode's config and cache hold plugins and
//!   packages, and its data directory holds its credentials (whose entries can name a remote
//!   config that starts MCP servers and plugins) and snapshot repositories that git is run in.
//!   So the config and cache are read-only, except the one `.gitignore` a first run writes and
//!   stops without; the credentials files are never written; and no snapshot repository is
//!   written, made or moved in. A path-by-path deny of a snapshot's `config` and `hooks` was
//!   measured not to be enough: a directory holding a `config` could still be moved into place
//!   whole, and opencode stops a turn when it cannot make a snapshot's directory. So a wrapped
//!   chat is started with opencode's snapshots off, which wins over every other config
//!   (measured), and its turns run without them (#1075). No link and no directory is made in
//!   the data directory, so none is moved in with links already in it, and no link is made in
//!   place of the `.gitignore`.
//! - **Each denial class** comes after the writes, because Seatbelt takes the last rule that
//!   matches. So a denied directory inside the chat's own is still denied. Reading a denied
//!   file was refused (measured). The later-code class ([`super::PLANTED`]) is denied at any
//!   depth of every directory the chat may write, by name, so a nested clone's `.git/config`
//!   is held, and so is a `.git` built in the temp directory to be moved in with its parent.
//!   Each name under every spelling, as Claude Code's own rules hold them. The git folders the
//!   app alone writes, the project root's and a branch folder's clone's, are denied whole, as
//!   for every harness ([`super::Applied::form_in`]).
//! - **The network.** Only charter's egress proxy, on its loopback port, and the socket the
//!   chat's hooks report on can be reached. opencode's own requests to its model provider go
//!   through the proxy (measured: a provider on a listed host answered through it), and so
//!   do `curl` and `git` (a listed host answered, an unlisted one was refused by the proxy). A
//!   direct connection was refused, a name could not be resolved, and the agent socket of
//!   `ssh-agent` was refused (measured). The proxy holds the egress presets
//!   ([`super::egress`]).
//! - **The credential store.** No lookup of the security service is allowed, and the
//!   keychain files are denied. Under the profile, `security find-generic-password` could not
//!   reach an item it read outside it (measured). So the wrap holds the vaults class where a
//!   plane has a keyring vault, which no harness's own sandbox can.
//! - **Paths** are written as the kernel names them. `/tmp` and `/var` are links into
//!   `/private`, and a rule on the link's name would match nothing.

use std::path::{Path, PathBuf};

use super::seatbelt::{self, Own, quote, string, under};
use super::{Compiled, Denial, Os, Uncompilable, Unheld};
use crate::harness::Harness;

/// What an opencode chat is wrapped in, before the place it opens is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrap {
    /// The system it is applied on, whose mechanism applies it ([`super::wrapper`]).
    pub os: Os,
    /// How much it holds ([`super::Level`]): at the floor every folder is written and the
    /// network is open, but what [`Self::denied`] and [`Self::held`] name.
    pub level: super::Level,
    /// At the floor, the folders the chat may not write that no class names
    /// ([`super::Compiled::held`]).
    pub held: Vec<PathBuf>,
    /// Every path the chat is denied, with the keychain files among them.
    pub denied: Vec<Denial>,
    /// The hosts its proxy carries.
    pub hosts: Vec<String>,
    /// What its presets widen past the hosts: the package caches and the certificate check.
    pub widened: Box<super::Widened>,
    /// The folders a person let this chat write besides its own (#1342), each a root the
    /// later-code names are denied in, and each under every denial that follows it.
    pub granted: Vec<PathBuf>,
    /// opencode's data directory, of which only what a turn writes is writable.
    pub data: Option<PathBuf>,
    /// opencode's state directory, which a wrapped chat never writes: it is started with a
    /// state directory of its own, in its temp directory ([`STATE_ENV`]).
    pub state: Option<PathBuf>,
    /// opencode's config directory, of which only its `.gitignore` is writable.
    pub config: Option<PathBuf>,
    /// opencode's cache directory, which is read-only.
    pub cache: Option<PathBuf>,
    /// The plane roots whose `workspaces` folder and each workspace's folder in it no chat
    /// makes, moves or removes (#2046), set as the sandbox is compiled for a chat
    /// ([`super::Form::hold_workspace_folders`]).
    pub planes: Vec<PathBuf>,
    /// The projects whose own later-code names are held where they lie below a `node_modules`
    /// the chat writes ([`super::Form::hold_projects`], #10344).
    pub projects: Vec<PathBuf>,
    /// The folders of the profiles purlis made on this machine (`<data>/profiles`, #2034):
    /// denied to every chat, but the folder of a wrapped chat's own profile ([`Wrap::on_profile`]).
    pub profiles: Option<PathBuf>,
}

/// What a turn writes in opencode's data directory, below it, each and everything under it.
/// Not its snapshots: a sandboxed chat makes none ([`crate::opencode::session_config`]).
pub const DATA_WRITTEN: [&str; 2] = ["log", "storage"];

/// opencode's credentials files in its data directory, never written by a chat.
pub const CREDENTIALS: [&str; 2] = ["auth.json", "mcp-auth.json"];

/// `compiled`, for opencode, or why it cannot be wrapped on this system.
pub fn wrap(compiled: &Compiled) -> Result<Wrap, Uncompilable> {
    // macOS (Seatbelt) and Linux (purlis's own wrap, #1040) apply the same profile.
    if !matches!(compiled.os, Os::MacOs | Os::Linux) {
        return Err(Uncompilable {
            harness: Harness::Opencode,
            unheld: Unheld::Wrap(compiled.os),
        });
    }
    let mut denied = compiled.denied.paths.clone();
    if compiled.os == Os::MacOs {
        denied.extend(seatbelt::keychains(compiled.homes.home.as_deref()));
    }
    let own = |dir: &Option<PathBuf>| dir.as_ref().map(|dir| dir.join("opencode"));
    Ok(Wrap {
        os: compiled.os,
        level: compiled.level,
        held: compiled.wrapped_held(),
        denied,
        hosts: compiled.hosts.clone(),
        widened: Box::new(compiled.widened.clone()),
        granted: compiled.writable.clone(),
        data: own(&compiled.homes.data),
        state: own(&compiled.homes.state),
        config: own(&compiled.homes.config),
        cache: own(&compiled.homes.cache),
        planes: Vec::new(),
        projects: Vec::new(),
        profiles: compiled.homes.profiles.clone(),
    })
}

impl Wrap {
    /// This wrap for a chat whose profile keeps opencode's files in `folders` (ruled 2026-11-08):
    /// opencode's data and config folders in them, as the kernel names each, where it is this
    /// user's folder or nothing yet ([`super::claude_wrap::held_folder`]). One that is not leaves
    /// the chat with none, and opencode stops at its first write there. Answers opencode's default
    /// data folder where the chat's own is another one: the chat is kept from it, since that
    /// folder holds the sign-in of opencode's default profile, which a pool's next runner may be
    /// given.
    pub fn on_profile(&mut self, folders: &super::signin::ProfileFolders) -> Option<PathBuf> {
        let own = |dir: &Option<PathBuf>| dir.as_ref().map(|dir| dir.join("opencode"));
        // Compared as the kernel names each, so one spelled through a link is the same folder.
        let same = |dir: &Path, current: &Option<PathBuf>| {
            current
                .as_deref()
                .is_some_and(|current| super::real(dir) == super::real(current))
        };
        if let Some(config) = own(&folders.config)
            && !same(&config, &self.config)
        {
            self.config = super::claude_wrap::held_folder(&config);
        }
        let data = own(&folders.data)?;
        if same(&data, &self.data) {
            return None;
        }
        let default = self.data.take();
        self.data = super::claude_wrap::held_folder(&data);
        default
    }

    /// Every path the chat is denied, as the profile is written: the folders of this machine's
    /// profiles left out where the chat's own is among them, since [`own`] denies them but that
    /// one.
    fn denied_here(&self) -> Vec<Denial> {
        let carved = self.carved();
        self.denied
            .iter()
            .filter(|denial| {
                carved
                    .as_ref()
                    .is_none_or(|(profiles, _)| denial.path != *profiles)
            })
            .cloned()
            .collect()
    }

    /// The folder of this machine's profiles and the folder of the chat's own profile in it,
    /// where opencode's data folder is in one of them.
    fn carved(&self) -> Option<(PathBuf, PathBuf)> {
        let (data, profiles) = (self.data.as_deref()?, self.profiles.as_deref()?);
        [profiles.to_path_buf(), super::real(profiles)]
            .into_iter()
            .find_map(|all| {
                let first = data.strip_prefix(&all).ok()?.components().next()?;
                let mine = all.join(first);
                (mine != *data).then_some((profiles.to_path_buf(), mine))
            })
    }
}

/// The directories opencode makes on a first run, made before the wrap: the wrap lets a chat
/// make none of them, nor move one, since a directory made could be one moved into place with
/// what a later opencode loads already in it (measured: a home without them stops opencode at
/// its first `mkdir`). Empty, and only where missing. One that cannot be made is left to
/// opencode, which then stops: the wrap is not widened for it.
pub fn prepare(wrap: &Wrap) {
    let dirs = [
        wrap.data.clone(),
        wrap.data.as_ref().map(|data| data.join("repos")),
        wrap.data.as_ref().map(|data| data.join("log")),
        wrap.data.as_ref().map(|data| data.join("storage")),
        wrap.config.clone(),
        wrap.cache.clone(),
        wrap.cache.as_ref().map(|cache| cache.join("bin")),
    ];
    for dir in dirs.into_iter().flatten() {
        let _ = std::fs::create_dir_all(dir);
    }
}

/// The variable that gives a wrapped chat a state directory of its own, under its temp
/// directory: opencode's own is never written, so nothing a later opencode reads from it (its
/// locks among them) can be planted there.
pub const STATE_ENV: &str = "XDG_STATE_HOME";

/// Why a chat is not wrapped: its directory holds one of opencode's own, or is inside one, so
/// its directory's grant would be a grant on what a later opencode loads.
pub const OVERLAP: &str = "purlis cannot wrap an opencode chat whose directory holds opencode's \
                           own files, or is inside them";

/// The Seatbelt profile for a chat in `cwd`, with its own temp directory `tmp`, reaching the
/// network through its own proxy's `proxy_ports` and reporting on `hook_socket`.
pub fn profile(
    wrap: &Wrap,
    cwd: &Path,
    tmp: &Path,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
) -> Result<String, &'static str> {
    profile_serving(wrap, cwd, tmp, proxy_ports, hook_socket, None, None)
}

/// [`profile`], serving on each port of `served` on its socket in that folder (#2019,
/// [`seatbelt::served`]): the doors its confinement opened; and writing its own read-here
/// folder `read_here` alone of the read-here spool (#9961, [`seatbelt::spooling_reads_here`]).
pub fn profile_serving(
    wrap: &Wrap,
    cwd: &Path,
    tmp: &Path,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
    served: Option<(&Path, &[u16])>,
    read_here: Option<&Path>,
) -> Result<String, &'static str> {
    let mut own = own(wrap)?;
    if let Some((folder, ports)) = served {
        seatbelt::served(&mut own, folder, ports)?;
    }
    // The chat's own read-here folder (#9961), given back after every denial.
    if let Some(folder) = read_here {
        seatbelt::spooling_reads_here(&mut own, folder)?;
    }
    // At the floor too: its denials hold the folder the sockets are in, and every port of this
    // machine, so its own socket and its door are given back after them.
    if wrap.level == super::Level::Floor {
        return seatbelt::floor_profile(
            &wrap.denied_here(),
            &wrap.held,
            &own,
            proxy_ports,
            hook_socket,
        );
    }
    seatbelt::profile(
        &wrap.denied_here(),
        &own,
        cwd,
        tmp,
        proxy_ports,
        hook_socket,
    )
}

/// The floor's profile (#2071): every folder written and every host reached through the chat's
/// own proxy's `proxy_ports`, but what the wrap denies and holds, and what the harness keeps for
/// itself ([`seatbelt::floor_profile`]); reporting on `hook_socket`.
pub fn floor_profile(
    wrap: &Wrap,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
) -> Result<String, &'static str> {
    seatbelt::floor_profile(
        &wrap.denied_here(),
        &wrap.held,
        &own(wrap)?,
        proxy_ports,
        hook_socket,
    )
}

/// In the folder of the chat's own profile, `mine`, only what a turn writes is written, at the
/// floor too, where nothing else lists it: what is in its data folder's written folders and its
/// database, and its config folder's `.gitignore`. Nothing else there is written or linked, so no
/// plugin, setting or git config is left for a later run on that profile, which may be one
/// without the sandbox; and neither config folder nor a folder between it and `mine` moves.
fn held_in_its_profile(own: &mut Own, wrap: &Wrap, mine: &Path) -> Result<(), &'static str> {
    let Some(data) = &wrap.data else {
        return Ok(());
    };
    let mut written = vec![under(
        data,
        &format!(
            "(opencode\\.db(-wal|-shm|-journal)?|({})/.+)$",
            DATA_WRITTEN.join("|")
        ),
    )];
    let config = wrap
        .config
        .as_ref()
        .filter(|config| config.starts_with(mine));
    if let Some(config) = config {
        written.push(format!(
            "{}$",
            under(config, &super::seatbelt::escaped(".gitignore"))
        ));
    }
    let written = written.join("|");
    for name in seatbelt::kernel_strings(mine)? {
        own.deny.push(format!(
            "(deny file-write* file-link (require-all (subpath {name}) (require-not (regex {}))))",
            string(&written)?
        ));
    }
    if let Some(config) = config {
        for above in config
            .ancestors()
            .take_while(|above| above.starts_with(mine))
        {
            for name in seatbelt::kernel_strings(above)? {
                own.deny
                    .push(format!("(deny file-write* (literal {name}))"));
            }
        }
    }
    Ok(())
}

/// What a wrapped opencode keeps for itself.
fn own(wrap: &Wrap) -> Result<Own, &'static str> {
    let mut own = Own {
        dirs: [&wrap.data, &wrap.state, &wrap.config, &wrap.cache]
            .into_iter()
            .flatten()
            .cloned()
            .collect(),
        overlap: OVERLAP,
        packages: seatbelt::packages_on(wrap.os),
        projects: wrap.projects.clone(),
        ..Own::default()
    };
    seatbelt::widen(&mut own, &wrap.widened)?;
    seatbelt::granted(&mut own, &wrap.granted)?;
    own.deny
        .extend(seatbelt::workspace_folder_rules(&wrap.planes)?);
    // No other profile's folder is read or written, and the chat's own is reached through the
    // folders above it, looked up and never listed.
    if let Some((profiles, mine)) = wrap.carved() {
        super::codex::carve(&mut own, &profiles, &mine)?;
        held_in_its_profile(&mut own, wrap, &mine)?;
    }
    if let Some(data) = &wrap.data {
        own.allow.push(format!(
            "(regex {})",
            string(&under(data, "opencode\\.db(-wal|-shm|-journal)?$"))?
        ));
        // What is in each, never the directory itself, which charter made ([`prepare`]): so
        // none is moved out, replaced or moved in whole.
        for written in DATA_WRITTEN {
            own.allow.push(format!(
                "(regex {})",
                string(&under(data, &format!("{written}/.+")))?
            ));
        }
        own.roots
            .extend(DATA_WRITTEN.iter().map(|written| data.join(written)));
    }
    if let Some(config) = &wrap.config {
        own.allow
            .push(format!("(literal {})", quote(&config.join(".gitignore"))?));
        // Given back after the later-code names, which at the floor hold opencode's config
        // folder wherever it is (#2071): the one file a turn writes there.
        own.after.push(format!(
            "(allow file-write* (literal {}))",
            quote(&config.join(".gitignore"))?
        ));
    }
    if let Some(data) = &wrap.data {
        // Under every name the kernel may give each, across a firmlink too (#1356).
        for file in CREDENTIALS {
            for name in seatbelt::kernel_strings(&data.join(file))? {
                own.deny
                    .push(format!("(deny file-write* file-link (literal {name}))"));
            }
        }
        // Nor is the folder they are in, or one above it, moved away, written under its new
        // name and moved back: their rules name their paths alone.
        for above in data.ancestors().filter(|above| above.parent().is_some()) {
            for name in seatbelt::kernel_strings(above)? {
                own.deny
                    .push(format!("(deny file-write* (literal {name}))"));
            }
        }
        // Every snapshot repository, its config and hooks among them, which git reads and runs
        // when opencode later runs it there: none is written, moved in or made.
        own.deny.push(format!(
            "(deny file-write* file-link (subpath {}))",
            quote(&data.join("snapshot"))?
        ));
        // No link where a later opencode writes, which it would write through, and no
        // directory, which could be one moved in with links already in it.
        for kind in ["SYMLINK", "DIRECTORY"] {
            own.deny.push(format!(
                "(deny file-write-create (require-all (vnode-type {kind}) (subpath {})))",
                quote(data)?
            ));
        }
    }
    if let Some(config) = &wrap.config {
        own.deny.push(format!(
            "(deny file-write-create (require-all (vnode-type SYMLINK) (literal {})))",
            quote(&config.join(".gitignore"))?
        ));
    }
    Ok(own)
}
