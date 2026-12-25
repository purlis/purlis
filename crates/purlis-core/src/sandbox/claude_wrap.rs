// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Claude Code chat on a runner, wrapped whole by purlis** (#4083, ruled by the operator
//! 2026-10-30, ADR 0067 as amended for it). A runner has neither bubblewrap nor socat, and a pod
//! or a default container gives no user namespace to make, so Claude Code's own sandbox cannot
//! start there. The chat runs inside purlis's Linux wrap as Codex and opencode do (#1040), and
//! its own sandbox is switched off (`"sandbox": {"enabled": false}` in its `--settings`).
//!
//! **And every sandboxed Claude Code chat on a person's own Linux machine** (ADR 0067 as amended
//! 2026-11-10), which starts only on a profile for sandboxed chats only (#2037), whose folder no
//! chat outside the wrap reads or writes ([`super::Machine::purlis_wraps`],
//! [`crate::start::profile_refusal`]).
//!
//! What being wrapped whole changes, from what [`super::claude`] says of a chat on its own:
//!
//! - **Its hooks, its MCP servers and its own process run inside.** So they reach the hook socket
//!   through the wrap, and nothing that waits for a chat is denied
//!   ([`super::Denied::and_what_waits_for_a_chat`]), as for Codex.
//! - **Its traffic goes through the proxy**, its model's among it, whichever version it is, so
//!   the project's hosts must list its model's (the `model-providers` preset does). What it
//!   would send on its own account past that list is off ([`QUIET_ENV`]).
//! - **Its sign-in is not kept from its commands**: the harness reads `.credentials.json`, and
//!   the commands it runs are held to the same wrap, as Codex's are. Its Read and Edit tools are
//!   still denied it, and its declaration says so.
//! - **Its Bash tool asks.** Its own sandbox's `autoAllowBashIfSandboxed`, on by default, is off
//!   with the sandbox, and every command would stop on a prompt; so `Bash` is allowed instead
//!   ([`super::claude::Settings::is_off`]). A deny or an ask still outranks it, and every hook
//!   runs as before.
//! - **Its config folder is written only where a turn writes** ([`HOME_DIRS`], [`HOME_FILES`]),
//!   and where renewing its sign-in writes ([`RENEWAL_NAMES`]), at the floor too; and its settings, hooks, skills, commands, agents, plugins and
//!   `.claude.json` never are. `.claude.json` is where user-scoped MCP servers and each folder's
//!   trust are kept, and a chat that wrote it would choose what a later chat on the profile
//!   runs, so it is held like Codex's config: only purlis writes it, before the wrap
//!   ([`prepare`]), and Claude Code's own saves of it are refused.
//! - **The residual** is Codex's (D-88s): every folder in [`HOME_DIRS`] is shared by the chats on
//!   one profile, so one chat can leave a transcript or a project memory a later chat on it loads.
//!   Only wrapped chats: on a runner a Claude Code chat never starts without the sandbox
//!   ([`crate::start::profile_refusal`], ruled 2026-10-30), and elsewhere it is wrapped only on a
//!   profile for sandboxed chats only, as a sandboxed Codex chat starts only on one (D-88q).
//! - **What only its own sandbox needed goes**: the pins that hold a git folder
//!   ([`super::Denied::git_folder_pins`]), which a wrap holds by its own rules; the home's empty
//!   `.gitconfig` (#4006), which only bubblewrap's handling of a missing path asked for; and
//!   `network.allowUnixSockets`, since the wrap's profile names each socket itself. Its ports
//!   (#2019) stay as they are: no door opens for a Claude Code chat.

use std::path::{Path, PathBuf};

use super::claude::Settings;
use super::seatbelt::{self, Own, quote, string, under};
use super::{Compiled, Denial, Os, Uncompilable, Unheld};
use crate::harness::Harness;

/// What a Claude Code chat is wrapped in, before the place it opens is known.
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
    /// Every path the chat is denied.
    pub denied: Vec<Denial>,
    /// What its presets widen past the hosts: the package caches and the certificate check.
    pub widened: Box<super::Widened>,
    /// The folders a person let this chat write besides its own (#1342).
    pub granted: Vec<PathBuf>,
    /// Claude Code's config folder for this chat, of which only what a turn writes is writable:
    /// its profile's ([`Self::on_profile`]). None until it is known, and a chat with none is not
    /// started.
    pub home: Option<PathBuf>,
    /// Claude Code's state file for this chat ([`STATE_FILE`]): in its config folder, or in the
    /// home on a profile whose environment names no config folder. Only purlis writes it.
    pub state: Option<PathBuf>,
    /// The folders of this machine's profiles (`<data>/profiles`), denied to a chat but its own
    /// profile's.
    pub profiles: Option<PathBuf>,
    /// The plane roots whose `workspaces` folder and each workspace's folder in it no chat
    /// makes, moves or removes (#2046).
    pub planes: Vec<PathBuf>,
    /// What its own tools are denied, as [`super::claude::settings`] compiles it: its Read and
    /// Edit tools and, at the full sandbox, its web tools still answer to these. Its `sandbox`
    /// object is never handed over ([`Self::settings`]).
    pub rules: Settings,
}

/// The folders in Claude Code's config folder a turn writes into, each everything under it and
/// never itself: made by purlis before the wrap ([`prepare`]).
///
/// `plugins/data` is the one place under `plugins` it writes: Claude Code makes a plugin's data
/// folder there before it runs that plugin's hook, and a hook is not run where it cannot
/// (measured on the parity job). A plugin's code is never below it.
pub const HOME_DIRS: [&str; 16] = [
    "backups",
    "cache",
    "debug",
    "file-history",
    "logs",
    "paste-cache",
    "plans",
    "plugins/data",
    "projects",
    "session-env",
    "sessions",
    "shell-snapshots",
    "statsig",
    "tasks",
    "telemetry",
    "todos",
];

/// The files in Claude Code's config folder a turn writes: its history, its usage figures, and
/// its sign-in, which a renewal rewrites ([`RENEWAL_NAMES`]).
pub const HOME_FILES: [&str; 3] = [
    "history.jsonl",
    "stats-cache.json",
    super::signin::CLAUDE_CODE_CREDENTIALS,
];

/// **What Claude Code makes in its config folder to renew its sign-in** (#10438), as regular
/// expressions of whole names, as 2.1.357 was seen to: the renewal's lock, a folder; the file that
/// says whose it is, and the one it is moved from; the lock its sign-in is saved under, a folder;
/// and the renewed sign-in before it takes the old one's place. Refused any of them it sends no
/// request, and every chat on the profile stops at a sign-in prompt as its token ends. The lock is
/// what makes chats on one profile share one renewal. It also tries a lock beside the folder, for
/// older versions, and goes on where that is refused, so that one stays refused.
const RENEWAL_NAMES: [&str; 5] = [
    r"\.oauth_refresh\.lock",
    r"\.oauth_refresh\.lock\.owner",
    r"\.oauth_refresh\.lock\.owner\.tmp\.HEX",
    r"\.storage-write\.lock",
    r"\.credentials\.json\.tmp\.HEX",
];

/// `HEX` in [`RENEWAL_NAMES`]: eight hexadecimal digits, each written out, since Seatbelt's
/// expressions are not known to count.
fn eight_hex_digits() -> String {
    "[0-9a-f]".repeat(8)
}

/// The names of a renewed sign-in before it takes the old one's place, as a tool's rule has them.
pub(super) const RENEWED_SIGN_INS: &str = ".credentials.json.tmp.*";

/// The file Claude Code keeps its account, its user-scoped MCP servers and each folder's trust
/// in: in its config folder where `CLAUDE_CONFIG_DIR` names one, else in the home.
pub const STATE_FILE: &str = ".claude.json";

/// The variable that moves Claude Code's own temporary files. Left alone it writes them under
/// `/tmp/claude-<uid>`, which a wrapped chat may not.
pub const TMP_ENV: &str = "CLAUDE_CODE_TMPDIR";

/// The longest `<CLAUDE_CODE_TMPDIR>/claude-<uid>`, in bytes, that Claude Code roots its own
/// sandbox's `$TMPDIR` in. Past it, too long for the AF_UNIX sockets it keeps there, Claude Code
/// falls back to the `/tmp/claude-<uid>` every chat on the machine shares (#5675), and only
/// warns, and only when a command names `TMPDIR`. macOS's own temporary folder,
/// `/var/folders/…/T`, is always past it.
pub const ROOTED_TMP_MAX: usize = 44;

/// The folder a temporary folder of a Claude Code chat's own is made in (#5675): the system's
/// temporary folder where Claude Code would root its sandbox's `$TMPDIR` in a folder made there
/// (`<base>/charter-chat-XXXXXX/claude-<uid>` within [`ROOTED_TMP_MAX`]), else `/tmp`, where it
/// always does.
pub fn tmp_base(system: &Path, uid: u32) -> PathBuf {
    let rooted = system
        .join("charter-chat-XXXXXX")
        .join(format!("claude-{uid}"));
    if rooted.as_os_str().len() <= ROOTED_TMP_MAX {
        system.to_path_buf()
    } else {
        PathBuf::from("/tmp")
    }
}

/// A new temporary folder of a Claude Code chat's own, in [`tmp_base`], removed when dropped.
/// Where `/tmp` cannot be written, in the system's temporary folder: still the chat's own, though
/// Claude Code then roots its sandbox's `$TMPDIR` in the shared one.
pub fn own_tmp() -> std::io::Result<tempfile::TempDir> {
    let system = std::env::temp_dir();
    let base = tmp_base(&system, rustix::process::getuid().as_raw());
    let made = |at: &Path| {
        tempfile::Builder::new()
            .prefix("charter-chat-")
            .tempdir_in(at)
    };
    made(&base).or_else(|refused| {
        if base == system {
            Err(refused)
        } else {
            made(&system)
        }
    })
}

/// What keeps Claude Code's telemetry and error reports from asking a person about hosts they
/// never listed, through the proxy that now carries them.
pub const QUIET_ENV: &str = "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC";

/// Why a chat is not wrapped: its directory holds Claude Code's own files, or is inside them.
pub const OVERLAP: &str = "purlis cannot wrap a Claude Code chat whose directory holds Claude \
                           Code's own files, or is inside them";

/// `compiled`, for a Claude Code chat purlis wraps, or why it cannot be wrapped on this system.
pub fn wrap(compiled: &Compiled) -> Result<Wrap, Uncompilable> {
    if compiled.os != Os::Linux {
        return Err(Uncompilable {
            harness: Harness::ClaudeCode,
            unheld: Unheld::Wrap(compiled.os),
        });
    }
    Ok(Wrap {
        os: compiled.os,
        level: compiled.level,
        held: compiled.wrapped_held(),
        denied: compiled.denied.paths.clone(),
        widened: Box::new(compiled.widened.clone()),
        granted: compiled.writable.clone(),
        home: None,
        state: None,
        profiles: compiled.homes.profiles.clone(),
        planes: Vec::new(),
        rules: super::claude::rules(compiled),
    })
}

impl Wrap {
    /// This wrap for a chat whose config folder is `folders`' own: as the kernel names it, where
    /// it is this user's folder, or nothing there yet. Anything else leaves the chat with no
    /// config folder, and it is not started.
    pub fn on_profile(&mut self, folders: &super::signin::ProfileFolders) {
        self.home = folders.config.as_deref().and_then(held_folder);
        self.state = self.home.as_ref().map(|home| {
            folders
                .state
                .clone()
                .unwrap_or_else(|| home.join(STATE_FILE))
        });
    }

    /// `more` held at the floor besides what was compiled.
    pub fn hold(&mut self, more: Vec<PathBuf>) {
        self.rules = self.rules.holding(&more);
        self.held.extend(more);
    }

    /// `more` denied besides what was compiled.
    pub fn denying(&mut self, more: Vec<Denial>) {
        self.rules = self.rules.denying(&more);
        self.denied.extend(more);
    }

    /// What this chat's `--settings` carry for the sandbox: its own switched off, and its tools'
    /// rules as compiled.
    pub fn settings(&self) -> Settings {
        Settings {
            sandbox: serde_json::json!({ "enabled": false }),
            deny: self.rules.deny.clone(),
            made_folders: Vec::new(),
            compile_cache: false,
        }
    }

    /// Every path the chat is denied, as the profile is written: the folders of this machine's
    /// profiles left out where the chat's own is among them, since [`own`] denies them but that
    /// one.
    fn denied_here(&self) -> Vec<Denial> {
        let carved = self.carved();
        self.denied
            .iter()
            .filter(|denial| carved.is_none_or(|profiles| denial.path != profiles))
            .cloned()
            .collect()
    }

    /// The folder of this machine's profiles, where the chat's config folder is one of them.
    fn carved(&self) -> Option<&Path> {
        let (home, profiles) = (self.home.as_deref()?, self.profiles.as_deref()?);
        (home.starts_with(profiles) || home.starts_with(super::real(profiles))).then_some(profiles)
    }

    /// What the wrap lets a chat write in its config folder.
    pub fn writable(&self) -> Vec<PathBuf> {
        let Some(home) = &self.home else {
            return Vec::new();
        };
        HOME_DIRS
            .iter()
            .chain(HOME_FILES.iter())
            .map(|name| home.join(name))
            .collect()
    }
}

/// `path` as the kernel names it, where it may be a chat's config folder: an absolute path, this
/// user's own folder or nothing yet, and never a link.
pub(super) fn held_folder(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() && owned_here(&found) => Some(super::real(path)),
        Ok(_) => None,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Some(super::real(path)),
        Err(_) => None,
    }
}

#[cfg(unix)]
fn owned_here(found: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    found.uid() == rustix::process::geteuid().as_raw()
}

#[cfg(not(unix))]
fn owned_here(_found: &std::fs::Metadata) -> bool {
    false
}

/// The profile for a chat in `cwd`, with its own temp directory `tmp`, reaching the network
/// through its own proxy's `proxy_ports`, reporting on `hook_socket`, and writing its own
/// read-here folder `read_here` alone of the read-here spool (#9961,
/// [`seatbelt::spooling_reads_here`]).
pub fn profile(
    wrap: &Wrap,
    cwd: &Path,
    tmp: &Path,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
    read_here: Option<&Path>,
) -> Result<String, &'static str> {
    let mut own = own(wrap)?;
    // The chat's own read-here folder (#9961), given back after every denial.
    if let Some(folder) = read_here {
        seatbelt::spooling_reads_here(&mut own, folder)?;
    }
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

/// What a wrapped Claude Code keeps for itself.
fn own(wrap: &Wrap) -> Result<Own, &'static str> {
    let mut own = Own {
        overlap: OVERLAP,
        ..Own::default()
    };
    seatbelt::widen(&mut own, &wrap.widened)?;
    seatbelt::granted(&mut own, &wrap.granted)?;
    own.deny
        .extend(seatbelt::workspace_folder_rules(&wrap.planes)?);
    let Some(home) = &wrap.home else {
        return Ok(own);
    };
    own.dirs.push(home.clone());
    if let Some(profiles) = wrap.carved() {
        super::codex::carve(&mut own, profiles, home)?;
    }
    let written = written_in(home);
    own.allow.push(format!("(regex {})", string(&written)?));
    own.roots.extend(HOME_DIRS.iter().map(|dir| home.join(dir)));
    // At the floor too, where nothing else lists what is written: nothing else in the folder
    // is, no second name is made for anything in it, and neither it nor a folder above it moves.
    own.deny.push(format!(
        "(deny file-write* file-link (require-all (subpath {}) (require-not (regex {}))))",
        quote(home)?,
        string(&written)?
    ));
    for above in home.ancestors().filter(|above| above.parent().is_some()) {
        own.deny
            .push(format!("(deny file-write* (literal {}))", quote(above)?));
    }
    // The floor holds `.claude/plugins` by name wherever it is, which a home of that name is.
    if wrap.level == super::Level::Floor {
        let data = home.join("plugins/data");
        own.after.push(format!(
            "(allow file-write* (require-all (regex {}) (require-not (vnode-type SYMLINK))))",
            string(&under(home, "plugins/data/.+"))?
        ));
        // What the floor holds by name everywhere stays held below it: the allow gives back a
        // plugin's data, never a planted name, a project's state folder or a manifest there.
        own.after.extend(seatbelt::planted_rules(&data)?);
        own.after.extend(seatbelt::every_project_rules()?);
        // And still no link made there, after the allow that would let one through.
        own.after.push(format!(
            "(deny file-write-create (require-all (vnode-type SYMLINK) (subpath {})))",
            quote(home)?
        ));
    }
    // No link made where a later Claude Code writes, which it would write through.
    own.deny.push(format!(
        "(deny file-write-create (require-all (vnode-type SYMLINK) (subpath {})))",
        quote(home)?
    ));
    Ok(own)
}

/// The regular expression of what a turn writes in `home`.
fn written_in(home: &Path) -> String {
    let files: Vec<String> = HOME_FILES
        .iter()
        .map(|file| seatbelt::escaped(file))
        .chain(RENEWAL_NAMES.map(|name| name.replace("HEX", &eight_hex_digits())))
        .collect();
    under(
        home,
        &format!("(({})/.+|({})$)", HOME_DIRS.join("|"), files.join("|")),
    )
}

/// **Takes out of the config folder `home` a renewal's lock that no renewal made** (#10438), which
/// would keep every chat on the profile from renewing its sign-in for as long as it is there. A
/// chat may make the locks, so it may leave one that Claude Code can neither take nor clear: a
/// file, a folder with something in it, or one of a time yet to come. A lock as Claude Code makes
/// it, an empty folder of now or before, is left alone: a chat may be renewing under it, and Claude
/// Code clears an old one itself.
pub fn no_planted_locks(home: &Path) {
    for lock in [".oauth_refresh.lock", ".storage-write.lock"] {
        let lock = home.join(lock);
        let Ok(found) = std::fs::symlink_metadata(&lock) else {
            continue;
        };
        let empty = || std::fs::read_dir(&lock).is_ok_and(|mut held| held.next().is_none());
        let to_come = found.modified().is_ok_and(|made| {
            made.duration_since(std::time::SystemTime::now())
                .is_ok_and(|ahead| ahead > LOCK_AHEAD)
        });
        if !found.is_dir() || !empty() || to_come {
            taken_out(&lock, &found);
        }
    }
    // The file that says whose the lock is, which a folder of its name would keep from its place.
    let owner = home.join(".oauth_refresh.lock.owner");
    if let Ok(found) = std::fs::symlink_metadata(&owner)
        && !found.is_file()
    {
        taken_out(&owner, &found);
    }
}

/// How far ahead of this clock a lock's time may be, for a clock set back a little.
const LOCK_AHEAD: std::time::Duration = std::time::Duration::from_secs(60);

/// Removes `path`, found as `found`, with what is below it, following no link.
fn taken_out(path: &Path, found: &std::fs::Metadata) {
    let gone = if found.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    if let Err(why) = gone {
        tracing::warn!(
            "purlis: {} stays, and may keep Claude Code from renewing its sign-in: {why}",
            path.display()
        );
    }
}

/// The chat's config folder, made ready before the wrap for a chat in `cwd`, which lets a chat
/// make none of it, and only once the chat's line is built:
/// - its folders, empty, where missing, and the folder itself readable by its owner alone;
/// - in its folders, every link taken out, so nothing moved in with one stays;
/// - a renewal's lock that no renewal made taken out ([`no_planted_locks`]);
/// - in [`STATE_FILE`], which the chat never writes, what a chat could not save itself: that
///   this profile is past its first run, and that `cwd` is trusted, a folder the person moved
///   here themselves, whose project settings are screened all the same
///   ([`crate::harness::claude::project`]). What else the file holds stays as it is, and a file
///   purlis cannot read is left alone, for Claude Code to say so. The mark is read only by the
///   wrapped chats on this profile: on a runner no Claude Code chat starts without the sandbox
///   ([`crate::start::profile_refusal`]), and elsewhere only a profile for sandboxed chats only
///   is wrapped, which starts none without it either. It reads and writes the file under Claude
///   Code's own lock on it ([`StateLock`], #7947), as a keep does, so neither undoes the other;
///   where that lock stays held past [`STATE_LOCK_WAIT`] the file is left as it is and the chat
///   is not started, in words: without the marks it would stop at Claude Code's first-run
///   questions.
pub fn prepare(wrap: &Wrap, cwd: &Path) -> Result<(), String> {
    prepare_within(wrap, cwd, STATE_LOCK_WAIT)
}

/// [`prepare`], waiting at most `wait` for Claude Code's lock on the state file.
pub(crate) fn prepare_within(
    wrap: &Wrap,
    cwd: &Path,
    wait: std::time::Duration,
) -> Result<(), String> {
    let Some(home) = &wrap.home else {
        return Ok(());
    };
    for dir in HOME_DIRS {
        let _ = std::fs::create_dir_all(home.join(dir));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700));
    }
    for dir in HOME_DIRS {
        no_links_below(&home.join(dir));
    }
    no_planted_locks(home);
    let state = wrap.state.clone().unwrap_or_else(|| home.join(STATE_FILE));
    let folder = super::real(cwd).display().to_string();
    rewritten_under_lock(&state, wait, |found| {
        let mut doc = match found {
            Found::Doc(doc) => doc,
            Found::Absent => serde_json::json!({}),
            Found::NotJson | Found::NotAFile => return None,
        };
        doc["hasCompletedOnboarding"] = true.into();
        if !doc["projects"].is_object() {
            doc["projects"] = serde_json::json!({});
        }
        if !doc["projects"][&folder].is_object() {
            doc["projects"][&folder] = serde_json::json!({});
        }
        doc["projects"][&folder]["hasTrustDialogAccepted"] = true.into();
        Some(doc)
    })
    .map_err(|not| {
        format!(
            "purlis did not start the chat: {}, so it could not mark the chat's folder trusted in \
             Claude Code's state file. {}.",
            not.why,
            not.remedy("start the chat")
        )
    })
}

/// **What a project's entry in Claude Code's state file says about MCP servers**, beside its own
/// servers: which it turned on or off (`enabledMcpServers`, `disabledMcpServers`, read for the
/// folder as a chat starts), and the older `.mcp.json` approvals, which Claude Code 2.1.332 moves
/// into the folder's `.claude/settings.local.json` as it starts. Each is absent by default. An
/// approval already moved is not loaded by a sandboxed chat, the only kind a runner starts: a
/// project's settings file holding it is screened out ([`crate::harness::claude::project::KEPT`]).
pub const PROJECT_MCP_CHOICES: [&str; 5] = [
    "enabledMcpServers",
    "disabledMcpServers",
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "disabledMcpjsonServers",
];

/// **What Claude Code's state file says, beside its projects, that a chat chose on the runner**:
/// the computer-use choice of each organisation and account (`computerUseChoices`, `"on"` or
/// `"off"`, saved as its first-use ask is answered, in Claude Code 2.1.332). It is absent by
/// default, and with none Claude Code asks again.
pub const ACCOUNT_CHOICES: [&str; 1] = ["computerUseChoices"];

/// **Whether [`keep_mcp_servers`] would leave the state file `state` loading what it would**
/// (#7863): its user-scope servers are `servers` where those are given, no project has servers
/// of its own, no project makes a choice of them ([`PROJECT_MCP_CHOICES`]), and no account has
/// made one of [`ACCOUNT_CHOICES`]. An empty list is no list, as it starts nothing, so a project's
/// `mcpServers: {}`, `enabledMcpjsonServers: []` or `enableAllProjectMcpServers: false`, which
/// Claude Code writes itself, is as kept, as is `computerUseChoices: {}`. A state file that is no
/// plain file of JSON is never as kept, as no keep can read it.
#[must_use]
pub fn mcp_servers_as_kept(state: &Path, servers: Option<&serde_json::Value>) -> bool {
    let doc = match std::fs::symlink_metadata(state) {
        Ok(found) if found.is_file() => match std::fs::read_to_string(state)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        {
            Some(doc) if doc.is_object() => doc,
            _ => return false,
        },
        Ok(_) => return false,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(_) => return false,
    };
    let loads = |list: Option<&serde_json::Value>| match list {
        None => None,
        Some(serde_json::Value::Object(map)) if map.is_empty() => None,
        Some(other) => Some(other.clone()),
    };
    let users_as_kept =
        servers.is_none_or(|servers| loads(doc.get("mcpServers")) == loads(Some(servers)));
    let no_projects_own = doc
        .get("projects")
        .and_then(serde_json::Value::as_object)
        .is_none_or(|projects| {
            projects.values().all(|project| {
                loads(project.get("mcpServers")).is_none()
                    && PROJECT_MCP_CHOICES
                        .iter()
                        .all(|key| match project.get(*key) {
                            None | Some(serde_json::Value::Bool(false)) => true,
                            Some(serde_json::Value::Array(list)) => list.is_empty(),
                            Some(_) => false,
                        })
            })
        });
    let no_account_choice = ACCOUNT_CHOICES
        .iter()
        .all(|key| loads(doc.get(*key)).is_none());
    users_as_kept && no_projects_own && no_account_choice
}

/// **`servers` as the user-scope MCP servers in the state file `state`** (#3846), and no
/// project's own (ruled 2026-11-08), nor any project's [`PROJECT_MCP_CHOICES`], nor any of
/// [`ACCOUNT_CHOICES`] (ruled 2026-11-27), with what else it
/// holds as it is. A chat can add a server to its folder's entry, or turn one on or off there,
/// which every later chat in that folder would follow, so each keep takes them out, as it puts the
/// desktop's user-scope ones back: the desktop sends no choice for a runner's folders, so each is
/// Claude Code's default again. `None` sent leaves the user-scope ones as they are. No servers and
/// no file is left as it is, and a link, or a file purlis cannot read, is left alone, for Claude
/// Code to say so. It reads and writes the file under Claude Code's own lock on it ([`StateLock`],
/// #7947), and fails in words where that lock stays held past [`STATE_LOCK_WAIT`], with the file
/// as it was.
pub fn keep_mcp_servers(state: &Path, servers: Option<&serde_json::Value>) -> Result<(), String> {
    keep_mcp_servers_within(state, servers, STATE_LOCK_WAIT)
}

/// [`keep_mcp_servers`], waiting at most `wait` for Claude Code's lock on `state`.
pub(crate) fn keep_mcp_servers_within(
    state: &Path,
    servers: Option<&serde_json::Value>,
    wait: std::time::Duration,
) -> Result<(), String> {
    let empty =
        servers.is_none_or(|servers| servers.as_object().is_none_or(serde_json::Map::is_empty));
    if empty && std::fs::symlink_metadata(state).is_err() {
        // Nothing to write: no lock is needed.
        return Ok(());
    }
    rewritten_under_lock(state, wait, |found| {
        let mut doc = match found {
            Found::Doc(doc) => doc,
            Found::NotJson => {
                tracing::warn!(
                    "purlis: a runner's state file is not JSON, so its MCP servers stay"
                );
                return None;
            }
            Found::NotAFile => {
                tracing::warn!(
                    "purlis: a runner's state file is no plain file, so its MCP servers stay"
                );
                return None;
            }
            Found::Absent if empty => return None,
            Found::Absent => serde_json::json!({}),
        };
        let mut changed = false;
        if let Some(servers) = servers
            && doc.get("mcpServers") != Some(servers)
            && !(empty && doc.get("mcpServers").is_none())
        {
            doc["mcpServers"] = servers.clone();
            changed = true;
        }
        if let Some(doc) = doc.as_object_mut() {
            for key in ACCOUNT_CHOICES {
                changed |= doc.remove(key).is_some();
            }
        }
        if let Some(projects) = doc
            .get_mut("projects")
            .and_then(serde_json::Value::as_object_mut)
        {
            for project in projects.values_mut() {
                if let Some(project) = project.as_object_mut() {
                    for key in std::iter::once("mcpServers").chain(PROJECT_MCP_CHOICES) {
                        changed |= project.remove(key).is_some();
                    }
                }
            }
        }
        changed.then_some(doc)
    })
    .map_err(|not| {
        format!(
            "purlis kept the profile on this runner, but could not reset Claude Code's state \
             file there: {}. {}",
            not.why,
            not.remedy("keep the profile")
        )
    })
}

/// **What the state file held, read under its lock**: a JSON object, nothing, or what purlis
/// leaves alone, for Claude Code to say so.
enum Found {
    Doc(serde_json::Value),
    Absent,
    NotJson,
    NotAFile,
}

/// **The state file `state` read, and written again with what `edit` makes of it, under Claude
/// Code's lock on it** ([`StateLock`], #7947), waiting at most `wait` for the lock; or why the
/// lock was not taken, with the file as it was. `edit` giving nothing writes nothing, and nor
/// does a state file with no folder to be in.
fn rewritten_under_lock(
    state: &Path,
    wait: std::time::Duration,
    edit: impl FnOnce(Found) -> Option<serde_json::Value>,
) -> Result<(), NotTaken> {
    if state.parent().is_some_and(|folder| !folder.is_dir()) {
        return Ok(());
    }
    let _held = StateLock::take(state, wait)?;
    let found = match std::fs::symlink_metadata(state) {
        Ok(found) if found.is_file() => match std::fs::read_to_string(state)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        {
            Some(doc) if doc.is_object() => Found::Doc(doc),
            _ => Found::NotJson,
        },
        Ok(_) => Found::NotAFile,
        Err(_) => Found::Absent,
    };
    if let Some(doc) = edit(found) {
        super::codex::replace(state, doc.to_string().as_bytes(), 0o600);
    }
    Ok(())
}

/// **`run`, run holding Claude Code's lock on the state file `state`** (#8057), waited for at
/// most `wait`, and told whether it holds it: what purlis runs that may save the file itself, so that a Claude Code that would
/// save it under a lock of its own and exit before it lets go makes none. Where the lock is not
/// taken in time, or the file has no folder to be in, `run` is run all the same, without it.
pub(crate) fn holding_state_lock<T>(
    state: &Path,
    wait: std::time::Duration,
    run: impl FnOnce(bool) -> T,
) -> T {
    if state.parent().is_some_and(|folder| !folder.is_dir()) {
        return run(false);
    }
    let held = StateLock::take(state, wait)
        .inspect_err(|not| {
            tracing::info!(
                "purlis: a check runs without the state file's lock: {}",
                not.why
            );
        })
        .ok();
    let answer = run(held.is_some());
    drop(held);
    answer
}

/// **How long purlis waits for Claude Code's lock on the state file** (#7947): past the
/// [`STATE_LOCK_STALE`] mark, so that a lock a holder left as it stopped is always taken over
/// within one wait, and only a holder still touching its lock outlasts it, for the keep to fail
/// in words. Claude Code 2.1.332 leaves one now and then: a run that saves the file can exit with
/// its `.claude.json.lock` still there. purlis's own `claude auth status` check is run holding the
/// lock, so it leaves none ([`holding_state_lock`], #8057); any other run of Claude Code on the
/// profile still may.
pub(crate) const STATE_LOCK_WAIT: std::time::Duration =
    STATE_LOCK_STALE.saturating_add(std::time::Duration::from_secs(2));

/// **When a lock on the state file is stale**: not touched for this long. It is the default of the
/// `proper-lockfile` package Claude Code 2.1.332 locks the file with, whose holder touches the lock
/// every half of it; a holder that stops touching it has stopped, and its lock is taken over.
pub(crate) const STATE_LOCK_STALE: std::time::Duration = std::time::Duration::from_secs(10);

// A sign-in check holding the lock is ended at its patience (#8057), with more than a second to
// spare before the stale mark, so no one takes purlis's lock over while the check still runs.
const _: () = assert!(
    crate::profilestore::sign_in::PATIENCE_UNDER_LOCK.as_millis() + 1000
        < STATE_LOCK_STALE.as_millis()
);

/// How often a keep looks again at a lock that is held.
const STATE_LOCK_POLL: std::time::Duration = std::time::Duration::from_millis(20);

/// **Why the lock on the state file was not taken** ([`StateLock::take`]), in words that follow
/// a colon, and what lets the next try take it.
#[derive(Debug)]
pub(super) struct NotTaken {
    pub(super) why: String,
    remedy: Remedy,
}

/// What lets the next try take the lock.
#[derive(Debug)]
enum Remedy {
    /// Its holder lets go: try again in a few seconds.
    Wait,
    /// What stands where the lock goes stays there until it is removed.
    Remove(PathBuf),
    /// The folder the lock goes in does not let purlis write it.
    Write(PathBuf),
}

impl NotTaken {
    fn held(why: String) -> Self {
        Self {
            why,
            remedy: Remedy::Wait,
        }
    }

    fn in_the_way(why: String, path: PathBuf) -> Self {
        Self {
            why,
            remedy: Remedy::Remove(path),
        }
    }

    /// What to do before `doing` again, as a sentence with no final stop: "Keep the profile
    /// again in a few seconds", "Remove <path>, then keep the profile again".
    pub(super) fn remedy(&self, doing: &str) -> String {
        match &self.remedy {
            Remedy::Wait => {
                let mut chars = doing.chars();
                let first = chars.next().map(|c| c.to_uppercase().to_string());
                format!(
                    "{}{} again in a few seconds",
                    first.unwrap_or_default(),
                    chars.as_str()
                )
            }
            Remedy::Remove(path) => format!("Remove {}, then {doing} again", path.display()),
            Remedy::Write(folder) => {
                format!(
                    "Let purlis write to {}, then {doing} again",
                    folder.display()
                )
            }
        }
    }
}

/// **Claude Code's own lock on its state file, held by purlis** (#7947): the folder
/// `<state>.lock`, made with `mkdir`, which Claude Code 2.1.332 makes the same way before each
/// save of the file and reads the file again under. Made, the lock is purlis's until it is
/// dropped, when the folder goes, if it is still the one purlis made. A held lock is waited for,
/// up to the wait given; one not touched for [`STATE_LOCK_STALE`] is taken over. Purlis holds it
/// for less than that, so it never touches it: for one read and one write, or for one sign-in
/// check ([`holding_state_lock`]), which is ended at
/// [`PATIENCE_UNDER_LOCK`](crate::profilestore::sign_in::PATIENCE_UNDER_LOCK), short of the stale
/// mark.
///
/// No crate speaks this protocol, which is `proper-lockfile`'s, so it is written here: a folder
/// made, looked at, and taken out again. Before it purlis takes its own lock, an exclusive
/// `flock` on `<state>.purlis-lock` ([`purlis_lock_of`]), taken as the crate's other lock files
/// are ([`crate::filelock::beside_as`]), so that no two takers in purlis, in one process or two,
/// find the folder stale at once and take each other's.
///
/// A panic in purlis aborts the process, so a lock held then is not let go: it is stale, and
/// taken over, [`STATE_LOCK_STALE`] later.
pub(super) struct StateLock {
    path: PathBuf,
    /// The folder as purlis made it, its inode and when it was touched.
    made: Option<(u64, std::time::SystemTime)>,
    _ours: crate::filelock::Held,
}

/// **The folder that is the lock on the state file `state`**: `<state>.lock`, beside it, where
/// Claude Code 2.1.332 makes its own.
pub(crate) fn state_lock_of(state: &Path) -> PathBuf {
    beside(state, ".lock")
}

/// **The file purlis's own takers of the lock on `state` lock first**: `<state>.purlis-lock`,
/// beside it, empty.
pub(crate) fn purlis_lock_of(state: &Path) -> PathBuf {
    beside(state, ".purlis-lock")
}

fn beside(state: &Path, suffix: &str) -> PathBuf {
    let mut path = state.as_os_str().to_owned();
    path.push(suffix);
    PathBuf::from(path)
}

/// What `path` is now, to tell the folder purlis made from one made in its place.
fn identity(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let found = std::fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    let inode = std::os::unix::fs::MetadataExt::ino(&found);
    #[cfg(not(unix))]
    let inode = 0;
    Some((inode, found.modified().ok()?))
}

impl StateLock {
    /// The lock on `state`, made within `wait`, or why not.
    pub(super) fn take(state: &Path, wait: std::time::Duration) -> Result<StateLock, NotTaken> {
        let until = std::time::Instant::now() + wait;
        let held_for = || {
            format!(
                "{} stayed locked for {} s",
                state.display(),
                wait.as_secs_f32()
            )
        };
        let ours = crate::filelock::beside_as(
            state,
            ".purlis-lock",
            wait,
            "purlis's lock on Claude Code's state file",
        )
        .map_err(|error| {
            let ours = purlis_lock_of(state);
            if error.kind() == std::io::ErrorKind::TimedOut {
                NotTaken::held(held_for())
            } else {
                NotTaken::in_the_way(
                    format!("{} could not be locked: {error}", ours.display()),
                    ours,
                )
            }
        })?;
        let path = state_lock_of(state);
        loop {
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(StateLock {
                        made: identity(&path),
                        path,
                        _ours: ours,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(NotTaken {
                        why: format!("{} could not be made: {error}", path.display()),
                        remedy: Remedy::Write(
                            state.parent().map(Path::to_path_buf).unwrap_or_default(),
                        ),
                    });
                }
            }
            let stale = std::fs::symlink_metadata(&path)
                .and_then(|lock| lock.modified())
                .ok()
                .and_then(|touched| touched.elapsed().ok())
                .is_some_and(|since| since > STATE_LOCK_STALE);
            let mut not_taken_out = None;
            if stale {
                // As proper-lockfile does: the stale folder goes, and the lock is made again. No
                // other purlis taker is here (its own lock), but a Claude Code that found it stale
                // at once can take out a lock purlis has just made; proper-lockfile leaves the
                // same window, and one past the stale mark is already a holder that stopped.
                match std::fs::remove_dir(&path) {
                    Ok(()) => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => not_taken_out = Some(error),
                }
            }
            if std::time::Instant::now() >= until {
                return Err(match not_taken_out {
                    Some(error) => NotTaken::in_the_way(
                        format!(
                            "{} was left long ago and could not be taken out: {error}",
                            path.display()
                        ),
                        path,
                    ),
                    None => NotTaken::held(held_for()),
                });
            }
            std::thread::sleep(STATE_LOCK_POLL);
        }
    }
}

/// The folder goes only while it is still the one purlis made. Between that look and the
/// `rmdir` another holder could take it over and make its own, but only once purlis's own lock
/// has already turned stale, past [`STATE_LOCK_STALE`], which neither one read and one write nor
/// a sign-in check, ended short of it, ever reach.
impl Drop for StateLock {
    fn drop(&mut self) {
        if self.made.is_some() && identity(&self.path) == self.made {
            let _ = std::fs::remove_dir(&self.path);
        }
    }
}

/// Below `dir`, without following a link: every link taken out. It runs in the session host
/// while another chat on the profile may move folders under it, so it walks by descriptor
/// ([`super::walk`]): a folder swapped for one holding a link leads nowhere.
#[cfg(unix)]
pub(super) fn no_links_below(dir: &Path) {
    if let Some(at) = super::walk::open(dir, Path::new("")) {
        super::walk::no_links_below(&at);
    }
}

/// Nothing is swept where there is no descriptor-relative walk to do it safely; no Claude Code
/// chat is wrapped there either.
#[cfg(not(unix))]
pub(super) fn no_links_below(_dir: &Path) {}

#[cfg(all(test, unix))]
pub(crate) mod tests;
