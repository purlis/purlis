// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A grant** (#1342, spec #1330): what a person allows a sandboxed chat past its project's
//! sandbox, from the Notice a block raised: a host to reach, or a folder to write.
//!
//! # What can be granted, and what never can
//!
//! - **A host** ([`Host`]): the project's own hosts' rules ([`super::hosts`]), so a grant never
//!   reaches this machine, a link-local or metadata address, or a name ending in a number.
//! - **A folder to write** ([`write`]), **only from an allowlist**, judged on the folder the
//!   kernel would write (D-1342-12: resolved first, so a link the chat made judges as where it
//!   points, and only that resolved folder is kept and compiled):
//!   - inside the project tree;
//!   - a folder you listed in Settings › Sandbox as one chats may be granted
//!     ([`super::local::grantable_folders`], this machine only), as it was resolved when you
//!     listed it: one that has since come to resolve elsewhere is no longer on it (R8).
//!
//!   No temp folder is on it (D-1342-14): no per-chat temp folder is known to grant, and a
//!   harness's sandboxed temp folder is shared by every session of its user. No cache folder is
//!   on it by default (D-1342-11): a cache is shared by every project, and many hold code
//!   another program later runs. On top of the allowlist, never `/`, the home
//!   folder, the project or a folder above it; never a folder on `PATH`, a harness's own home or
//!   temp folder ([`Ground::of`]); and never anything the sandbox denies by class (ADR 0067 §5).
//!   A class is refused with the way that does work ([`Refused::Never`]); anything else with why,
//!   and the Notice offers the person "Start without the sandbox" for that chat
//!   ([`Refused::Outside`]), so a block never dead-ends. On macOS every comparison is
//!   case-folded, as its volumes are. A granted folder that *holds* a denied path keeps the
//!   denial: every compiler writes its denials after its grants, and Claude Code's later-code
//!   names are denied again under each granted folder by absolute path.
//!
//! - **A service on this Mac** ([`What::Port`], [`super::localport`]): one loopback port, never
//!   a range, every port or one of purlis's own; this chat's or this project's on this machine.
//! - **A port to serve on** ([`What::Listen`], #2019): one port from 1024 that nothing on this
//!   Mac listens on, never a range or one of purlis's own; this chat's or this project's on this
//!   machine. The chat's server listens on a socket of its own behind purlis's door on the port
//!   ([`super::door`]), which its browser reaches as a named local port.
//!
//! **No read is granted.** A chat's sandbox denies reads only for the classes above, so a read
//! block is always one of those and is answered with the brokered route.
//!
//! # Levels
//!
//! - **This chat** ([`Level::Chat`]): held by the app for that one chat, never on disk, and handed
//!   to its starts alone ([`Grants`]); a chat's restart takes it with the conversation.
//! - **You** ([`Level::You`]): this machine only. A host is one of your own hosts (#1341); a
//!   folder is kept in `app/sandbox.json` ([`super::local::grant_write`]), which no sandboxed
//!   chat writes.
//! - **This machine, every project** ([`Level::Machine`]): a local socket or a system service
//!   only (the operator's ruling R2 of 2026-10-13, ADR 0093 as amended). Kept in this
//!   machine's one file for every project ([`super::local::everywhere_path`]), which no
//!   sandboxed chat writes and no repository brings.
//! - **The project** ([`Level::Project`]): a host only, as one of the project's own hosts in the
//!   committed file. A folder is a path on one machine, so it is never the project's.
//!
//! Every grant is audited (`trust.sandbox.grant`), and so is every revoke.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use super::hosts::Host;
use super::{Class, Denial};

/// What a grant lets a chat do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// Reach a host.
    Host(Host),
    /// Write a folder and everything in it.
    Write(PathBuf),
    /// Connect to a local socket, by the path the kernel names it by ([`super::services::socket`]).
    Socket(PathBuf),
    /// Look up a system service by its name: macOS's `mach-lookup`
    /// ([`super::services::service`]).
    Service(String),
    /// Connect to a service on this Mac: whatever listens on this one port of the loopback
    /// interface ([`super::localport::port`], qw384).
    Port(u16),
    /// Run a server on this one port (#2019): on a socket of the chat's own, behind purlis's door
    /// on the port, which the chat and its browser reach as a named local port.
    Listen(u16),
}

impl What {
    /// The word it is told and audited by: `host` or `write`.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Host(_) => "host",
            Self::Write(_) => "write",
            Self::Socket(_) => "socket",
            Self::Service(_) => "service",
            Self::Port(_) => "port",
            Self::Listen(_) => "listen",
        }
    }

    /// What it names, as the sandbox writes it: the host, the folder, the socket or the service.
    pub fn target(&self) -> String {
        match self {
            Self::Host(host) => host.to_string(),
            Self::Write(path) | Self::Socket(path) => path.display().to_string(),
            Self::Service(name) => name.clone(),
            Self::Port(port) | Self::Listen(port) => port.to_string(),
        }
    }

    /// Whether it may be allowed for every project on this machine ([`Level::Machine`], R2): a
    /// socket or a service, never a host or a folder.
    pub fn machine_wide(&self) -> bool {
        matches!(self, Self::Socket(_) | Self::Service(_))
    }

    /// Whether it is kept only on this machine: everything but a host. A socket or a service is
    /// this machine's alone, and a committed file that named one could grant itself to every
    /// chat of the project (D-sock-2).
    pub fn machine_only(&self) -> bool {
        !matches!(self, Self::Host(_))
    }
}

/// What a grant says, as a sentence ends: "reaching api.example.com", "writing /opt/cache".
impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Host(host) => write!(f, "reaching {host}"),
            Self::Write(path) => write!(f, "writing {} and everything in it", path.display()),
            Self::Socket(path) => write!(f, "connecting to the local socket {}", path.display()),
            Self::Service(name) => write!(f, "reaching the system service {name}"),
            Self::Port(port) => write!(f, "connecting to the service on this Mac at port {port}"),
            Self::Listen(port) => write!(f, "running a server on port {port}"),
        }
    }
}

/// Who a grant is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// The one chat the block was in, for its next run alone: the restart that takes it, and no
    /// later one (D-sock-3). Offered for a socket or a service only: a host is asked about live,
    /// and a folder is written for longer than a run. **A host's once is its block's Allow next
    /// time** (T1-34, R-291): the chat's next attempt at it alone, held on the chat's board of
    /// live asks ([`super::asks::Asks::allow_next`]), never compiled into a start.
    Once,
    /// The one chat the block was in, for as long as the app holds it.
    Chat,
    /// Every chat of this project on this machine.
    You,
    /// Every chat of **every project** on this machine, those opened later too (R2,
    /// 2026-10-13). Offered for a socket or a service only: what a machine has (a container
    /// engine, an agent) is the same whichever project asks for it. Never a host or a folder,
    /// which stay a project's.
    Machine,
    /// Every chat of everyone who opens the project: committed.
    Project,
}

impl Level {
    /// The word it is told, audited and listed by.
    pub fn word(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Chat => "chat",
            Self::You => "you",
            Self::Machine => "machine",
            Self::Project => "project",
        }
    }

    /// **Whether it is for one chat alone** (#2629): "Allow once" and "Allow for this chat".
    /// A one-chat Allow reaches only its chat, wherever it is applied or taken back, and with
    /// no chat named it reaches none.
    pub fn one_chat(self) -> bool {
        matches!(self, Self::Once | Self::Chat)
    }

    /// The level `word` names.
    pub fn of_word(word: &str) -> Option<Self> {
        [
            Self::Once,
            Self::Chat,
            Self::You,
            Self::Machine,
            Self::Project,
        ]
        .into_iter()
        .find(|level| level.word() == word)
    }

    /// The level of a host at this level, as the project's hosts' locks ask it
    /// ([`super::hosts::Locks`]): this chat's and yours are this machine's.
    pub fn hosts_level(self) -> super::hosts::Level {
        match self {
            Self::Once | Self::Chat | Self::You | Self::Machine => super::hosts::Level::You,
            Self::Project => super::hosts::Level::Project,
        }
    }

    /// The level as the Notice says it, in the person's own words.
    pub fn said(self) -> &'static str {
        match self {
            Self::Once => "once, for this chat's next run",
            Self::Chat => "for this chat",
            Self::You => "for me on this machine",
            Self::Machine => "on this machine, for every project",
            Self::Project => "for everyone in this project",
        }
    }
}

/// **Where `host` is allowed already**, of `yours` (this project on this machine) and `project`
/// (everyone in it), as `locks` leave them in force: the level that holds it, or none. What a
/// Notice asks of a host before offering Allow, and an Allow before keeping one (#1666): a host
/// allowed already is not allowed twice.
pub fn already(
    host: &Host,
    yours: &[Host],
    project: &[Host],
    locks: &super::policy::Locks,
) -> Option<Level> {
    let held = |listed: &[Host], level: super::hosts::Level| {
        listed.iter().any(|one| {
            one.covers(host)
                && locks
                    .refuses(&super::hosts::Granted {
                        host: one.clone(),
                        level,
                    })
                    .is_none()
        })
    };
    if held(yours, super::hosts::Level::You) {
        return Some(Level::You);
    }
    held(project, super::hosts::Level::Project).then_some(Level::Project)
}

/// [`already`] for the project at `root` on this machine: your hosts and the project's, as they
/// are on disk now, under the policy in force.
pub fn allowed_already(root: &Path, host: &Host) -> Option<Level> {
    let locks = super::policy::Locks::of(root);
    let project = super::Plane::read(root)
        .in_force(&locks)
        .map(|policy| policy.hosts)
        .unwrap_or_default();
    // Allowed already only where it reaches a start (#1927): a host an Allow kept at a scope
    // policy now leaves out is held, not allowed.
    let made = super::local::made(root);
    already(
        host,
        &super::hosts_in_scope(&super::hosts::personal(root), Level::You, &locks, &made),
        &super::hosts_in_scope(&project, Level::Project, &locks, &made),
        &locks,
    )
}

/// **One chat's grants**, as a start compiles them in beside the project's and this machine's
/// ([`super::Compiled::granted`]). Empty for every start but a chat the person allowed something
/// for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grants {
    pub hosts: Vec<Host>,
    pub writes: Vec<PathBuf>,
    /// Local sockets, each as the kernel names it (D-sock-1).
    pub sockets: Vec<PathBuf>,
    /// System services, by name (D-sock-1).
    pub services: Vec<String>,
    /// Services on this Mac, each by its one port (qw384).
    pub ports: Vec<u16>,
    /// Ports of this Mac's loopback the chat may listen on (#2019).
    pub listens: Vec<u16>,
    /// Which of them were allowed for the chat's next run alone ([`Level::Once`], D-sock-3):
    /// a scope of its own, so a start can judge each against the scopes policy leaves open.
    pub once: Vec<What>,
    /// **On a runner, what the start from its desktop says its person allowed of the chat's
    /// persona** (#4071, [`super::persona::tools_its_desktop_allowed`]), as its digest: for this
    /// start alone, set only for a start a link made, and it arms tools and grants nothing else.
    pub tools_allowed_by_desktop: Option<String>,
}

impl Grants {
    /// Whether it grants nothing.
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
            && self.writes.is_empty()
            && self.sockets.is_empty()
            && self.services.is_empty()
            && self.ports.is_empty()
            && self.listens.is_empty()
    }

    /// `what` added, once.
    pub fn add(&mut self, what: &What) {
        match what {
            What::Host(host) if !self.hosts.contains(host) => self.hosts.push(host.clone()),
            What::Write(path) if !self.writes.contains(path) => self.writes.push(path.clone()),
            What::Socket(path) if !self.sockets.contains(path) => self.sockets.push(path.clone()),
            What::Service(name) if !self.services.contains(name) => {
                self.services.push(name.clone());
            }
            What::Port(port) if !self.ports.contains(port) => self.ports.push(*port),
            What::Listen(port) if !self.listens.contains(port) => self.listens.push(*port),
            What::Host(_)
            | What::Write(_)
            | What::Socket(_)
            | What::Service(_)
            | What::Port(_)
            | What::Listen(_) => {}
        }
    }

    /// [`Self::add`], for the chat's next run alone ([`Level::Once`]).
    pub fn add_once(&mut self, what: &What) {
        self.add(what);
        if !self.once.contains(what) {
            self.once.push(what.clone());
        }
    }

    /// The level this chat holds `what` at: once, or for as long as the app holds it.
    pub fn level_of(&self, what: &What) -> Level {
        if self.once.contains(what) {
            Level::Once
        } else {
            Level::Chat
        }
    }
}

/// Where a write grant is judged: the project, the chat's own folder, the home folder, what the
/// chat is denied ([`super::Denied::of`], with the keychain files), the allowlist, the folders
/// refused on top of it, and whether names compare case-folded. [`Ground::of`] makes one.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub root: &'a Path,
    pub chat: &'a Path,
    pub home: Option<&'a Path>,
    pub denied: &'a [Denial],
    /// Folders a grant may be in or be: the ones you listed in Settings, each as it was
    /// resolved when listed, and compared as that spelling, never resolved again.
    pub allowed: &'a [PathBuf],
    /// Folders a grant may neither be in nor hold: those on `PATH`, and each harness's home and
    /// temp folders.
    pub refused: &'a [PathBuf],
    /// The names a harness's own temp root starts with in a system temp folder (`claude-`):
    /// refused too. [`Ground::of`] gives [`HARNESS_TEMP`]; a test of the rest names none.
    pub harness_temp: &'a [&'a str],
    /// Whether names compare case-folded: macOS's volumes do.
    pub folded: bool,
}

/// [`Place`]'s lists, owned: what this machine says for a project and a chat.
#[derive(Debug, Clone)]
pub struct Ground {
    pub root: PathBuf,
    pub chat: PathBuf,
    pub home: Option<PathBuf>,
    pub denied: Vec<Denial>,
    pub allowed: Vec<PathBuf>,
    pub refused: Vec<PathBuf>,
    pub harness_temp: &'static [&'static str],
    pub folded: bool,
    /// Whether the project is at the floor, where a person may lift a held folder ([`lift`]).
    pub floor: bool,
    /// What the floor holds on this machine ([`super::floor_held`]: the `PATH` folders and the
    /// packages they lead to), at any level: what [`unasked_write`] never answers.
    pub floor_held: Vec<PathBuf>,
}

/// The system temp folders, as the kernel names them: a harness's own temp roots in them are
/// refused, and nothing in them is on the allowlist (D-1342-14).
const SYSTEM_TEMP: [&str; 2] = ["/private/tmp", "/private/var/folders"];

/// The prefix of a harness's own temp root in a system temp folder (`claude-<uid>`).
pub const HARNESS_TEMP: [&str; 1] = ["claude-"];

/// The harness temp roots [`Ground::of`] refuses: [`HARNESS_TEMP`], always, outside this crate's
/// own tests.
#[cfg(not(test))]
fn harness_temp() -> &'static [&'static str] {
    &HARNESS_TEMP
}

#[cfg(test)]
thread_local! {
    /// A test's seam (round 4): a fixture project made in a temp folder may itself sit in a
    /// harness's temp root (`/private/tmp/claude-<uid>` under an agent), which the rule refuses
    /// as it must. A test of the rest names no root here; the rule has a test of its own.
    pub(crate) static TEST_HARNESS_TEMP: std::cell::Cell<&'static [&'static str]> =
        const { std::cell::Cell::new(&HARNESS_TEMP) };
}

#[cfg(test)]
fn harness_temp() -> &'static [&'static str] {
    TEST_HARNESS_TEMP.with(std::cell::Cell::get)
}

/// Every harness's own home and temp folders on `machine`, which a chat of that harness may
/// write: Codex's home and `homes.codex_project`, opencode's and Claude Code's folders under
/// each base directory and under the home, and `$CLAUDE_CODE_TMPDIR`. One list, asked by
/// [`Ground::of`] (no such folder is granted to a chat) and by the lookup of a provider's
/// program (no program is run from one, [`crate::secrets::program`]).
pub fn harness_homes(machine: &super::Machine, homes: &super::Homes) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = homes.codex.iter().cloned().collect();
    out.extend(homes.codex_project.iter().cloned());
    for base in [&homes.config, &homes.data, &homes.state, &homes.cache]
        .into_iter()
        .flatten()
    {
        out.push(base.join("opencode"));
        out.push(base.join("claude"));
    }
    if let Some(home) = &machine.home {
        out.push(home.join(".claude"));
        out.push(home.join("Library/Caches/opencode"));
        out.push(home.join("Library/Caches/claude"));
    }
    out.extend(
        machine
            .env
            .get("CLAUDE_CODE_TMPDIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.parent().is_some()),
    );
    out
}

impl Ground {
    /// The ground for a chat in `chat` of the project at `root` on `machine`: its denials with
    /// the keychain files; the folders you listed for this project that still resolve to
    /// themselves as the allowlist; and the folders on `PATH`, every harness's own home and temp
    /// folders refused.
    pub fn of(root: &Path, chat: &Path, machine: &super::Machine) -> Self {
        let plane = super::Plane::read(root);
        Self::read_as(
            root,
            chat,
            machine,
            &plane,
            &super::policy::Locks::of_plane(&plane),
        )
    }

    /// [`Self::of`], with the project's manifest read as `plane` and its locks as `locks`
    /// (#7900).
    pub fn read_as(
        root: &Path,
        chat: &Path,
        machine: &super::Machine,
        plane: &super::Plane,
        locks: &super::policy::Locks,
    ) -> Self {
        let mut denied = super::Denied::of(root, machine).paths;
        denied.extend(super::seatbelt::keychains(machine.home.as_deref()));
        let homes = super::Homes::of(machine);
        let mut refused: Vec<PathBuf> = machine
            .env
            .get("PATH")
            .map(|path| {
                std::env::split_paths(&path)
                    .filter(|dir| dir.is_absolute() && dir.parent().is_some())
                    .collect()
            })
            .unwrap_or_default();
        let mut allowed: Vec<PathBuf> = super::local::grantable_folders(root)
            .into_iter()
            .filter(|listed| still_itself(listed))
            .collect();
        // At the floor (#2071, the operator's ruling SO-10) a folder the floor holds, the
        // person's `PATH` and the packages it leads to, is a block like any other, whose Allow
        // lets the chat write it: allowed here, and no longer refused for being on `PATH`.
        let floor = plane.in_force(locks).is_none();
        let floor_held = super::floor_held(root, machine, &[]);
        if floor {
            refused
                .retain(|dir| !floor_held.contains(&super::real(dir)) && !floor_held.contains(dir));
            allowed.extend(floor_held.iter().cloned());
        }
        refused.extend(harness_homes(machine, &homes));
        Self {
            root: root.to_path_buf(),
            chat: chat.to_path_buf(),
            home: machine.home.clone(),
            denied,
            allowed,
            refused,
            harness_temp: harness_temp(),
            folded: machine.os == super::Os::MacOs,
            floor,
            floor_held,
        }
    }

    /// As a [`Place`].
    pub fn place(&self) -> Place<'_> {
        Place {
            root: &self.root,
            chat: &self.chat,
            home: self.home.as_deref(),
            denied: &self.denied,
            allowed: &self.allowed,
            refused: &self.refused,
            harness_temp: self.harness_temp,
            folded: self.folded,
        }
    }
}

/// **Why a grant is refused.** None of the sentences names the folder: it is a path the chat
/// chose, and the window shows it apart from purlis's words.
/// - [`Refused::Never`]: a denial class, which no person can grant; it says the way that works.
/// - [`Refused::Outside`]: off the allowlist, or a folder on `PATH` or a harness's own; it says
///   why, and the Notice offers the person "Start without the sandbox" for that chat.
/// - [`Refused::Not`]: not a folder or host a grant can name at all, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Never(String),
    Outside(String),
    Not(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Never(why) | Self::Outside(why) | Self::Not(why) => write!(f, "{why}"),
        }
    }
}

/// What a refused credential says (ADR 0067 §5 class 6, rulings Q321 and Q325), where no
/// socket can be allowed to a chat.
pub const CREDENTIALS_ROUTE: &str = "That is one of your own credentials. A chat never reads or \
     writes them at the full sandbox, or at the basic one where the project's policy says so, so \
     plain gh or git over https that relies on it stops working here. Give the chat a forge token \
     through purlis's vault (declare the tool with it, or set up Agent identity in Settings), or \
     push through the app.";

/// [`CREDENTIALS_ROUTE`], where a person can allow their own SSH agent to a chat: on macOS.
pub const CREDENTIALS_ROUTE_WITH_AGENT: &str = "That is one of your own credentials. A chat never \
     reads or writes them at the full sandbox, or at the basic one where the project's policy \
     says so, so plain gh or git over https that relies on it stops working here. Give the chat \
     a forge token through purlis's vault (declare the tool with it, or set up Agent identity in \
     Settings), push through the app, or allow your SSH agent for this chat.";

/// The way that works for something of `class`, which is never granted (ADR 0067 §5).
pub fn brokered_route(class: Class) -> &'static str {
    match class {
        Class::Vaults => {
            "A chat never reads a vault. Run one of your persona's declared tools by its plain \
             name: purlis runs it through `purlis secret exec`, which hands it the secret without \
             the chat seeing it. Any other command with a vault is refused, naming the tool to \
             declare."
        }
        Class::Integrity => {
            "purlis keeps its own state, and a chat never writes it, nor reads what is the \
             person's to answer, such as needs-you. Use purlis's own way for what lives there: \
             `purlis session record` for a session record, and purlis's memory and todo tools for \
             the rest."
        }
        Class::HumanPowers | Class::RunnerInternals => {
            "That holds what only a person approves, so it is never a chat's to write. Make the \
             change yourself, in the window or your own terminal."
        }
        // Allowing the person's agent is offered only where a socket's grant compiles: on
        // macOS (D-sock-7).
        Class::Credentials if cfg!(target_os = "macos") => CREDENTIALS_ROUTE_WITH_AGENT,
        Class::Credentials => CREDENTIALS_ROUTE,
        Class::LaterCode => {
            "A later program loads code or settings from that, outside any sandbox, so no chat \
             ever writes it. Make the change yourself, in your own editor or terminal."
        }
    }
}

/// What a Notice says of a refused write of a repository's git folder that was there as a
/// Claude Code chat started, or of a folder above one ([`keeps_git_folder`]): no grant lets it
/// through, so it says the way that works.
pub const GIT_FOLDER_KEPT: &str = "That holds a repository's git folder, which stays where it is \
     while the chat runs, so no grant would let this through. Make the change yourself, in your \
     own terminal; a branch folder is removed with `purlis worktree remove`.";

/// **Whether `path`, refused to a Claude Code chat of the plane at `root`, is held so a
/// repository's git folder stays where it is** ([`super::Denied::git_folder_pins`]): a path
/// that holds a git folder as a whole, or a folder above one, up to the folder it was found in
/// ([`super::git_folders_searched`]). Allowing the chat to write such a folder would not let
/// the refused write through, so its Notice offers no Allow. Compared as written and as the
/// kernel names it, case-folded where names are (`folded`).
pub fn keeps_git_folder(path: &Path, root: &Path, folded: bool) -> bool {
    let fold = |path: &Path| {
        if folded {
            PathBuf::from(path.to_string_lossy().to_lowercase())
        } else {
            path.to_path_buf()
        }
    };
    let asked = lexical(path);
    let asked = [fold(&asked), fold(&super::real(&asked))];
    super::planted::git_folders_kept(&super::git_folders_searched(root))
        .into_iter()
        .any(|(pin, searched)| {
            let searched = lexical(&searched);
            pin.ancestors()
                .take_while(|folder| folder.starts_with(&searched))
                .any(|held| {
                    [fold(held), fold(&super::real(held))]
                        .iter()
                        .any(|held| asked.contains(held))
                })
        })
}

/// `typed` as a host a grant names, or why not.
pub fn host(typed: &str) -> Result<Host, Refused> {
    Host::parse(typed).map_err(Refused::Not)
}

/// `path` with `.` and `..` taken out, without asking the file system.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `path` as it is compared at `place`: case-folded where names are.
fn key(path: &Path, place: &Place<'_>) -> PathBuf {
    if place.folded {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

/// Whether `resolved` (a kernel spelling) is `outer` or below it, in `outer`'s real spelling.
/// The project tree's test: only where the kernel would write counts.
fn inside_real(resolved: &Path, outer: &Path, place: &Place<'_>) -> bool {
    key(resolved, place).starts_with(key(&super::real(outer), place))
}

/// Whether `resolved` is `listed` or below it, as `listed` is spelled: a folder you listed is
/// kept resolved, and never resolved again, so a link put in its place later widens nothing
/// (R8).
fn inside_as_listed(resolved: &Path, listed: &Path, place: &Place<'_>) -> bool {
    key(resolved, place).starts_with(key(listed, place))
}

/// **Whether `listed` still resolves to itself**: a folder you listed, or a grant kept, that it
/// or a folder above it has not since been swapped for a link (D-1342-12, R8).
pub fn still_itself(listed: &Path) -> bool {
    super::real(listed) == listed
}

/// Whether `resolved` is `outer` or below it under either of `outer`'s spellings, as written or
/// as the kernel names it. A refusal's test: either spelling refuses.
fn inside_any(resolved: &Path, outer: &Path, place: &Place<'_>) -> bool {
    let resolved = key(resolved, place);
    resolved.starts_with(key(outer, place)) || resolved.starts_with(key(&super::real(outer), place))
}

/// Whether `denial` holds `folder`: the denied path and all below it, or, for an entry held alone
/// (the plane root's own, a later-code name), only that entry and nothing below it (#2752).
fn holds_the_folder(denial: &super::Denial, folder: &Path, place: &Place<'_>) -> bool {
    match denial.reach {
        super::Reach::AndBelow => inside_any(folder, &denial.path, place),
        super::Reach::Itself => folder == denial.path || folder == super::real(&denial.path),
    }
}

/// Whether `resolved` holds `inner`, under either of `inner`'s spellings.
fn holds_any(resolved: &Path, inner: &Path, place: &Place<'_>) -> bool {
    let resolved = key(resolved, place);
    key(inner, place).starts_with(&resolved)
        || key(&super::real(inner), place).starts_with(&resolved)
}

/// **`typed` as a folder a grant lets a chat write**, judged at `place`, or why not: the folder
/// the kernel would write ([`super::real`]), which is what is answered, kept and compiled
/// (D-1342-12).
pub fn write(typed: &str, place: &Place<'_>) -> Result<PathBuf, Refused> {
    let resolved = judged(typed, place)?;
    let allowed = inside_real(&resolved, place.root, place)
        || place
            .allowed
            .iter()
            .any(|dir| inside_as_listed(&resolved, dir, place));
    if !allowed {
        return Err(Refused::Outside(
            "purlis will not let a chat write that folder: a chat may be granted a folder in \
             this project, or in one you listed in Settings › Sandbox, because the rest is \
             shared with other programs, and much of it is loaded later outside any sandbox."
                .to_owned(),
        ));
    }
    Ok(resolved)
}

/// **`typed` as a folder a project's `[policy]` may let a chat write with nobody asked** (the
/// Q308 follow-up, item 3, and the review of #7105), or why not: [`write`]'s judgement, with the
/// allowlist cut to the project and the folders you listed in Settings. Never a held folder
/// ([`liftable`]), and never a folder the floor holds ([`super::floor_held`]: `PATH` and the
/// packages it leads to): a later program loads code from each outside any sandbox, so only
/// the person allows one, from its Notice, whatever the project's `[policy]` says.
pub fn unasked_write(typed: &str, ground: &Ground) -> Result<PathBuf, Refused> {
    let later_code = || Refused::Never(brokered_route(Class::LaterCode).to_owned());
    let place = ground.place();
    if liftable(Path::new(typed.trim()), &place).is_some() {
        return Err(later_code());
    }
    let listed: Vec<PathBuf> = super::local::grantable_folders(&ground.root)
        .into_iter()
        .filter(|listed| still_itself(listed))
        .collect();
    let resolved = write(
        typed,
        &Place {
            allowed: &listed,
            ..place
        },
    )?;
    // Inside a folder the floor holds, or holding one: a folder you listed may hold a `PATH`
    // folder or a package root (`~/.cargo` holds `~/.cargo/bin`), which only the person allows.
    let floor_held = ground
        .floor_held
        .iter()
        .any(|held| inside_any(&resolved, held, &place) || holds_any(&resolved, held, &place));
    if liftable(&resolved, &place).is_some() || floor_held {
        return Err(later_code());
    }
    Ok(resolved)
}

/// **`typed` as a folder you list in Settings as one chats may be granted** (D-1342-10): every
/// refusal [`write`] makes but the allowlist itself, which this adds to. Resolved, as a grant
/// is.
pub fn grantable(typed: &str, place: &Place<'_>) -> Result<PathBuf, Refused> {
    judged(typed, place)
}

/// What a folder you are about to list holds that later code is loaded from, outside any
/// sandbox, each named: what Settings warns of before it is listed. A folder that holds one is
/// still listed (the denials still hold inside it), but the person should know.
pub fn holds_later_code(folder: &Path, place: &Place<'_>) -> Vec<String> {
    let mut held: Vec<PathBuf> = place.refused.to_vec();
    if let Some(home) = place.home {
        for name in [
            "Library/LaunchAgents",
            ".ssh",
            ".config",
            "Library/Application Support",
        ] {
            held.push(home.join(name));
        }
    }
    held.into_iter()
        .filter(|inner| holds_any(folder, inner, place))
        .map(|inner| inner.display().to_string())
        .collect()
}

/// Every refusal of a write grant but the allowlist's, judged on the folder the kernel would
/// write; answers that folder.
fn judged(typed: &str, place: &Place<'_>) -> Result<PathBuf, Refused> {
    let typed = typed.trim();
    // A name is granted only where it reads as what it is: no character that draws as nothing
    // (a control, a format or a zero-width one, the house's one table of them), so a folder can
    // never be shown as another; and no backtick, which the sentences around it quote with.
    // Judged of what was typed and of the folder it resolves to, which is what is granted.
    let unreadable = |name: &str| name.chars().any(purlis_unicode::invisible) || name.contains('`');
    let unshowable = || {
        Refused::Not(
            "purlis will not grant a folder with a backtick, or a character that draws as \
             nothing, in its name."
                .to_owned(),
        )
    };
    if unreadable(typed) {
        return Err(unshowable());
    }
    let asked = Path::new(typed);
    if !asked.is_absolute() {
        return Err(Refused::Not(
            "purlis grants a folder by its whole path, from /.".to_owned(),
        ));
    }
    let resolved = super::real(&lexical(asked));
    if resolved.to_str().is_none_or(unreadable) {
        return Err(unshowable());
    }
    if resolved.parent().is_none() {
        return Err(Refused::Not(
            "purlis will not grant the whole machine. Name the one folder the chat needs."
                .to_owned(),
        ));
    }
    if place
        .home
        .is_some_and(|home| holds_any(&resolved, home, place))
    {
        return Err(Refused::Not(
            "purlis will not grant a folder that holds your whole home folder. Name the one \
             folder the chat needs."
                .to_owned(),
        ));
    }
    if holds_any(&resolved, place.root, place) || holds_any(&resolved, place.chat, place) {
        return Err(Refused::Not(
            "purlis will not grant a folder that holds this project: the chat's sandbox already \
             decides it."
                .to_owned(),
        ));
    }
    // A harness's own temp root in a system temp folder (`/private/tmp/claude-<uid>`).
    let harness_temp_root = |path: &Path| -> Option<PathBuf> {
        SYSTEM_TEMP.iter().find_map(|temp| {
            let temp = key(Path::new(temp), place);
            let first = key(path, place)
                .strip_prefix(&temp)
                .ok()?
                .components()
                .next()?
                .as_os_str()
                .to_string_lossy()
                .into_owned();
            place
                .harness_temp
                .iter()
                .any(|prefix| first.starts_with(prefix))
                .then(|| temp.join(first))
        })
    };
    // Never weakened, wherever the project is: a project under a refused folder has its own
    // folders refused with it, beyond the chat's own, which it writes already.
    if harness_temp_root(&resolved).is_some()
        || place
            .refused
            .iter()
            .any(|dir| inside_any(&resolved, dir, place) || holds_any(&resolved, dir, place))
    {
        return Err(Refused::Outside(
            "purlis will not let a chat write that folder: programs are run from it, or it is a \
             harness's own, outside any sandbox."
                .to_owned(),
        ));
    }
    // purlis's state folder, under either spelling, whether or not this project has one yet.
    if crate::names::STATE_DIR
        .spellings()
        .any(|name| inside_any(&resolved, &place.root.join(name), place))
    {
        return Err(Refused::Never(brokered_route(Class::Integrity).to_owned()));
    }
    if let Some(denial) = place
        .denied
        .iter()
        .find(|denial| holds_the_folder(denial, &resolved, place))
    {
        return Err(Refused::Never(brokered_route(denial.class).to_owned()));
    }
    // A project manifest too, wherever it is: a granted folder is written past what the chat's
    // own start compiled, so the manifests are held in it by name as the later-code names are
    // (D-T55-4), not only in the chat's own chain of folders (#1336).
    let planted = |path: &Path| {
        crate::sandboxblock::is_planted(path)
            || names_a_manifest(path)
            || (place.folded
                && (crate::sandboxblock::is_planted(&key(path, place))
                    || names_a_manifest(&key(path, place))))
    };
    if planted(&resolved) || planted(&lexical(asked)) {
        return Err(Refused::Never(brokered_route(Class::LaterCode).to_owned()));
    }
    Ok(resolved)
}

/// What a Notice or a question says of Allow on a held folder.
pub const LIFT_SAID: &str = "A later program loads code or settings from it, outside any \
     sandbox, so allow it only for a change you asked for. It lasts for this chat alone.";

/// [`LIFT_SAID`] for a chat in Claude Code's own sandbox, whose `denyWrite` globs can't be written
/// past one path: the Allow on `folder` drops the name's glob, so the chat may write that name
/// anywhere for its run (ADR 0067, amended 2026-11-02).
pub fn lift_said_by_name(folder: &Path) -> String {
    let name = super::MAY_LIFT
        .iter()
        .find(|name| folder.ends_with(name))
        .map_or_else(|| folder.display().to_string(), |name| (*name).to_owned());
    format!(
        "A later program loads code or settings from it, outside any sandbox, so allow it only \
         for a change you asked for. Claude Code's sandbox can't allow one folder alone, so for \
         its run this chat may write any {name}, in any folder. It can only be allowed for this \
         chat, never always."
    )
}

/// **The held folder of [`super::MAY_LIFT`] that `path` is, or is in**, below the home alone.
pub fn liftable(path: &Path, place: &Place<'_>) -> Option<PathBuf> {
    let home = place.home?;
    let path = key(&lexical(path), place);
    super::MAY_LIFT
        .iter()
        .map(|name| home.join(name))
        .find(|folder| path.starts_with(key(&lexical(folder), place)))
}

/// **`typed` as a held folder a person lets one chat write at the floor** (ADR 0067, amended
/// 2026-11-02), or why not: exactly a folder of [`super::MAY_LIFT`] below the home, reached by no
/// link, in a project at the floor. Never [`write`]'s allowlist: this chat alone holds it, and
/// each start judges it again ([`still_lifted`]).
pub fn lift(typed: &str, ground: &Ground) -> Result<PathBuf, Refused> {
    let never = || Refused::Never(brokered_route(Class::LaterCode).to_owned());
    let place = ground.place();
    let asked = Path::new(typed.trim());
    let folder = liftable(asked, &place).ok_or_else(never)?;
    if !ground.floor || key(&lexical(asked), &place) != key(&lexical(&folder), &place) {
        return Err(never());
    }
    // What a denial class holds stays held, whatever a list says: on a runner, a forge's sign-in.
    if let Some(denial) = place
        .denied
        .iter()
        .find(|denial| holds_the_folder(denial, &folder, &place))
    {
        return Err(Refused::Never(brokered_route(denial.class).to_owned()));
    }
    let resolved = super::real(&folder);
    let home = place.home.map(super::real).ok_or_else(never)?;
    let name = folder
        .strip_prefix(place.home.ok_or_else(never)?)
        .map_err(|_| never())?;
    if resolved != home.join(name) {
        return Err(Refused::Not(
            "purlis will not lift that folder: it, or a folder above it, is a link, so it is not \
             the folder it names."
                .to_owned(),
        ));
    }
    Ok(resolved)
}

/// The held folders `chat` holds at the floor of `ground`: each this chat's own, at a scope policy
/// leaves open, and still what it was ([`lift`]).
pub fn still_lifted(chat: &Grants, locks: &super::policy::Locks, ground: &Ground) -> Vec<PathBuf> {
    if locks.forbids_write_grants() {
        return Vec::new();
    }
    chat.writes
        .iter()
        .filter(|folder| {
            let level = chat.level_of(&What::Write((*folder).clone()));
            level == Level::Chat && locks.keeps_scope(level)
        })
        .filter_map(|folder| lift(&folder.display().to_string(), ground).ok())
        .collect()
}

/// Whether any part of `path` is a project manifest's name ([`super::MANIFESTS`]).
fn names_a_manifest(path: &Path) -> bool {
    path.components().any(|part| match part {
        std::path::Component::Normal(name) => name
            .to_str()
            .is_some_and(|name| super::MANIFESTS.contains(&name)),
        _ => false,
    })
}

/// `writes`, less each folder that is no longer one a grant may name at `place`, or that no
/// longer resolves to itself (it, or a folder above it, was swapped for a link): what a start
/// compiles in, judged again then (D-1342-12).
pub fn still_grantable(writes: &[PathBuf], place: &Place<'_>) -> Vec<PathBuf> {
    // `write` resolves; one that resolves elsewhere than it was kept is dropped below.
    writes
        .iter()
        .filter(|path| {
            write(&path.display().to_string(), place).is_ok_and(|resolved| resolved == **path)
        })
        .fold(Vec::new(), |mut out, path| {
            if !out.contains(path) {
                out.push(path.clone());
            }
            out
        })
}

/// **The folder a write block proposes**: the folder the refused `path` is in, or the path itself
/// where it is a folder already. What the Notice shows, whole, before anyone allows it.
pub fn proposed_folder(path: &Path) -> PathBuf {
    let path = lexical(path);
    if path.is_dir() {
        return path;
    }
    path.parent().map_or(path.clone(), Path::to_path_buf)
}

/// **A grant or a revoke, as the audit records it** (`trust.sandbox.grant`,
/// `trust.sandbox.revoke`; ADR 0075 §4): who (the person, by scope, never a login), the level,
/// and what it named. Which chat it came from, when and on which machine are the envelope's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Audited<'a> {
    /// A grant made, or one taken back.
    pub granted: bool,
    /// `host` or `write`.
    pub what: &'a str,
    /// The host or the folder.
    pub target: &'a str,
    pub level: Level,
}

impl Audited<'_> {
    /// The event's kind.
    pub fn kind(&self) -> &'static str {
        if self.granted {
            "trust.sandbox.grant"
        } else {
            "trust.sandbox.revoke"
        }
    }

    /// The event's body.
    pub fn body(&self) -> serde_json::Value {
        serde_json::json!({
            "actor_kind": "human",
            "actor": "operator",
            "scope": "local-ui",
            "level": self.level.word(),
            "what": self.what,
            "target": self.target,
        })
    }
}

/// **What the chat is told once a grant reaches it**: its first message when it restarts on the
/// same conversation, so it retries with nothing typed. The one line every Ask's answer is told
/// in ([`crate::askoutcome::Outcome::line`], #1987).
pub fn told(what: &What, level: Level) -> String {
    crate::askoutcome::Outcome::allowed(what, level).line()
}

#[cfg(test)]
#[path = "grant/tests.rs"]
mod tests;
