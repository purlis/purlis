// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The policy compiled for Claude Code: a `sandbox` object and `permissions.deny` rules, in
//! the `--settings` charter already hands each chat ([`crate::harness`]).
//!
//! Read out of Claude Code 2.1.285's settings schema, and measured live against it on macOS:
//!
//! - `sandbox` confines the commands its Bash tool runs. Its Read and Edit tools run in its
//!   own process, and a `permissions.deny` rule is what holds them. So the sandbox's lists name
//!   every denied path, and the tools have rules that hold the same ones: a rule for each path
//!   but one another rule holds already, and one glob for what each workspace has (#11065,
//!   [`each_held_once`], [`for_every_workspace`]).
//! - Its web tools run in its own process too, and are not held to the sandbox's allowed hosts
//!   (measured: a fetch of an unlisted host succeeded under `strictAllowlist`). No setting
//!   limits them to a list of hosts, and an allow cannot outrank a deny, so both are denied.
//! - `--settings` sits above project settings on each key it names. Whether a sandboxed chat
//!   loads its project's own settings files at all is decided at its start
//!   ([`crate::harness::claude::project`], ADR 0067 as amended 2026-10-15): only where they hold
//!   nothing beyond the narrowing and cosmetic keys it keeps. Otherwise the chat runs on the
//!   person's settings and these alone, and the person's own are never written by the chat.
//! - Where a class is held by a service no key in its settings can deny, and the service does not
//!   hold it either, the chat is refused ([`super::NotStarted::Uncompilable`]) rather than
//!   started without it. Its sandbox lets a command ask the keychain's service (its profile
//!   allows the lookup), so on macOS the vaults class rests on the keyring items' own access
//!   rule (ruling V90a): a command that reads one is refused or the person is asked.
//!
//! Measured live on 2.1.285 on macOS, a headless chat started with what [`settings`] writes: a
//! command could neither read nor write a denied directory, could write its own directory,
//! reached a listed host, and was refused an unlisted one; and with the web tools denied they
//! were not offered to the model at all, even when named in `--allowedTools`.
//!
//! **The later-code class** (ruling V73b). Measured on 2.1.288 on macOS, a headless turn against
//! a stand-in model server: Claude Code's own sandbox already kept a command from writing git's
//! config and hooks (in a nested clone too), `.mcp.json`, `.vscode`, `.idea`, `.claude`'s
//! settings, commands and agents, and shell startup files, and let it write `opencode.json`,
//! `.opencode`, `.codex`, `.envrc` and `charter.toml`. With each name added to `denyWrite` as
//! `**/<name>`, every one was refused at any depth, and an ordinary file was still written.
//! `.claude/skills`, `tui.json`, `tui.jsonc` and `.agents`, added later (#1057), are held by
//! the same `**/<name>` rule. The project's manifests are not (#1336): they are denied by path,
//! at the project root and in each folder from the chat's up to it ([`Settings::denying`]).
//! No glob can deny a `.git` itself without denying what git writes below it (#1065). The
//! `config` of each git folder was held by name already; now a repository's git folder that is
//! there when the chat starts is held as a whole too ([`super::Denied::git_folder_pins`]): its
//! `config` is denied by path as well, and Claude Code pins each folder above a denied path (as
//! below), so a `.git` directory, and every folder above it, stays where it is; a `.git` file is
//! denied itself. Measured on macOS (`tools/seatbelt-case.sh`).
//!
//! **The hook socket** (ADR 0067 §2, #1328). A `purlis` command a chat runs is part of the chat
//! and asks the app over the socket in `$PURLIS_HOOK_SOCKET`; Claude Code's sandbox refuses
//! every unix socket it is not told to allow. The socket is known only where the chat opens, so
//! [`Settings::reporting_on`] adds it then, as the one path in `network.allowUnixSockets`.
//! Read out of Claude Code 2.1.291's own settings schema: `allowUnixSockets` is a list of
//! paths, *"macOS only … Ignored on Linux (seccomp cannot filter by path)"*, merged across
//! settings sources, and its macOS profile allows each as a `subpath` for connect **and bind**.
//! The bind is harmless only while the chat cannot replace the socket, so the socket's folder is
//! denied to writes beside it: under the project's state folder that is denied already, and the
//! fallback folder in the temp directory is not. `allowAllUnixSockets` is set `false`, never
//! left out, so a user's `true` cannot merge in. On Linux a sandboxed chat reaches no socket.
//!
//! **Through purlis's proxy** (#1665). Read out of Claude Code 2.1.296's own sandbox, and in its
//! docs: from 2.1.285, `network.httpProxyPort` and `network.socksProxyPort` replace its own
//! proxy with the one listening there, and a port left out is still its own, so purlis names
//! both ([`Settings::through`]) or neither. Once they are set, the proxy decides every
//! connection, and Claude Code's allowed domains, its approval prompts and its check of local
//! addresses stop applying; purlis's proxy runs that check itself ([`super::reach`]). The
//! allowed domains are still written: Claude Code restricts a command's network only while
//! they are set. Its macOS profile then lets a command connect to those two loopback ports and
//! no other, **unless a settings source turns `allowLocalBinding` on**: that adds every loopback
//! port, every local service among them. So purlis names it `false`, never leaves it out,
//! which outranks a user's or a project's `true` (read in 2.1.296's settings merge: a `false`
//! in force wins; an administrator's settings still outrank purlis's). A Claude Code older
//! than 2.1.285 keeps its own proxy and the allowed domains, as before
//! ([`super::Applied::answered`]).
//!
//! **What a project's sandbox widens** (spec #1330, #1337). Read out of Claude Code 2.1.291's
//! own settings schema and its profile builder:
//! - `filesystem.allowWrite` is *"Additional paths to allow writing within the sandbox"*,
//!   absolute or `~`-expanded, a glob compiled to a regular expression. It carries the project's
//!   package caches ([`super::Widened::caches`]): each tool's folder and cargo's few files by
//!   path, and inside each of cargo's bare repositories by `<db>/*/**`, which never matches an
//!   entry itself. Each path by both names where a link stands in between; left out when there
//!   are none. Every `denyWrite` still wins inside them.
//! - Each folder purlis made is pinned: Claude Code denies `file-write-unlink` and
//!   `file-write-create` on every folder above a `denyWrite` entry, so a `.git` denied at each
//!   cache folder's top pins that folder, and a bare repository's `config` and `hooks` denied
//!   pin cargo's git database.
//! - `enableWeakerNetworkIsolation` is *"macOS only: Allow access to com.apple.trustd.agent in
//!   the sandbox. Needed for Go-based CLI tools (gh, gcloud, terraform, etc.) to verify TLS
//!   certificates"*; its profile adds exactly `(allow mach-lookup (global-name
//!   "com.apple.trustd.agent"))`. It is `true` only where the project's `certificate-checks` is
//!   (D-1337-7), and `false` otherwise, never left out, so a user's `true` does not merge in.
//!
//! **On a runner** this sandbox is switched off, and purlis wraps the whole chat instead
//! ([`super::claude_wrap`], #4083): its tools keep the deny rules compiled here.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Access, Compiled, Level, Os, Uncompilable};
use crate::harness::Harness;

/// `path` as written, and as the kernel names it where that differs.
fn both_names(path: &Path) -> Vec<std::path::PathBuf> {
    let resolved = super::real(path);
    if resolved == path {
        vec![path.to_path_buf()]
    } else {
        vec![path.to_path_buf(), resolved]
    }
}

/// **Claude Code's shared temp folder**, by both of its names on macOS: what its sandbox lets
/// every command write besides the folders its settings name, on every system (read in
/// 2.1.300's sandbox runtime, whose list of paths always written holds exactly these two). A
/// chat whose commands write only the temp folder it is handed is denied it
/// ([`super::Compiled::own_temp_only`], #4476). On Linux a path that is not there is left out
/// of what a command writes, so a chat there was refused it only while no Claude Code had made
/// it.
pub const SHARED_TEMP: [&str; 2] = ["/tmp/claude", "/private/tmp/claude"];

/// Claude Code's own tools that reach the network from its process rather than through its
/// sandbox, so the sandbox's allowed hosts do not hold them.
pub const WEB_TOOLS: [&str; 2] = ["WebFetch", "WebSearch"];

/// Claude Code's own browser tools, by the permission rule that names every tool of their
/// server: its Chrome integration, which drives the person's own Chrome. A chat purlis
/// sandboxes is offered none of them, at either level (#2013, spec #2008): the browser a chat
/// drives is purlis's, the one the person watches and whose reach purlis holds.
pub const BROWSER_TOOLS: [&str; 1] = ["mcp__claude-in-chrome"];

/// The most bytes the deny rules purlis compiles for a chat may come to in a large project
/// (#11065). Claude Code's auto mode checks no action where the permission rules of every settings
/// source pass about 1 MB together: purlis's take an eighth, a read-here folder's among them, which
/// leaves the rest for the person's own, the project's and the names macOS reaches a path by besides.
pub const MOST_DENY_TEXT: usize = 128 * 1024;

/// What a Claude Code chat's `--settings` carries for the sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The `sandbox` object.
    pub sandbox: Value,
    /// `permissions.deny` rules for its own tools.
    pub deny: Vec<String>,
    /// Folders made, empty, where there is none, before the chat starts ([`Self::make_empty`]):
    /// at the floor, each folder in the home above a name a person may lift
    /// ([`super::MAY_LIFT`]). Claude Code pins every folder above a held path, so neither a
    /// tool's first run nor a lift could make them in the chat.
    pub made_folders: Vec<PathBuf>,
    /// Whether a chat's builds go through the project's compile cache
    /// ([`super::compile_cache`]): on macOS, where Claude Code's sandbox grants a socket by path,
    /// for a project whose cache home has an sccache. The chat is then let bind and connect to
    /// its own server's socket, and no other ([`Self::serving_compile_cache`]).
    pub compile_cache: bool,
}

/// The folders above each name of [`super::MAY_LIFT`] in `home`, outermost first, `home` and the
/// names themselves left out ([`Settings::made_folders`]).
pub(super) fn above_what_may_be_lifted(home: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for name in super::MAY_LIFT {
        let mut at = home.to_path_buf();
        let parts: Vec<_> = Path::new(name).components().collect();
        for part in &parts[..parts.len().saturating_sub(1)] {
            at.push(part);
            if !out.contains(&at) {
                out.push(at.clone());
            }
        }
    }
    out
}

/// macOS's terminals, by a glob. Claude Code turns it into the regex `^/dev/ttys[^/]*(/.*)?$` in
/// its profile.
pub const TERMINALS: &str = "/dev/ttys*";

/// `compiled`, for Claude Code — or the class it cannot hold on this machine.
///
/// The credential store is held by the store on macOS (ruling V90a) and refused elsewhere:
/// Claude Code's settings have no key that denies it (`Compiled::holds_every_service`).
///
/// No denial reaching here covers `/`, the home directory, the project or a folder above it:
/// [`super::for_start`] refuses that chat, and [`super::Applied::line`] refuses one whose own
/// folder a denial covers ([`super::covering`], #1327).
pub fn settings(compiled: &Compiled) -> Result<Settings, Uncompilable> {
    compiled.holds_every_service(Harness::ClaudeCode)?;
    Ok(rules(compiled))
}

/// [`settings`], whatever services hold here: a chat purlis wraps whole holds those itself
/// ([`super::claude_wrap`]), and answers to these rules with its Read, Edit and web tools.
pub(super) fn rules(compiled: &Compiled) -> Settings {
    let mut deny_read = Vec::new();
    let mut deny_write = Vec::new();
    let mut read_rules = Vec::new();
    let mut edit_rules = Vec::new();
    // The project's own folder of workspaces, under every name a rule on a path in it is written by.
    let workspaces = names_for(&compiled.project.join(super::WORKSPACES));
    for (denial, path) in names_of(&compiled.denied.paths) {
        // For the tools once, as written: a rule holds what is below it, in any case.
        let rule = for_every_workspace(&path, &workspaces);
        if denial.access == Access::ReadWrite {
            read_rules.push(format!("Read(/{rule})"));
        }
        edit_rules.push(format!("Edit(/{rule})"));
        for path in spelled(denial, &path) {
            if denial.access == Access::ReadWrite {
                deny_read.push(path.clone());
            }
            deny_write.push(path);
        }
    }
    // Inside the SSH folder, denied whole, what holds no secret is read again by commands
    // (`allowRead` wins over `denyRead`): `config`, `known_hosts*` and a public key (the review
    // of #7008). Claude Code's own Read tool is held from the whole folder, as a deny rule takes
    // nothing back.
    let mut allow_read: Vec<String> = Vec::new();
    for (_, path) in names_of(&compiled.denied.paths)
        .into_iter()
        .filter(|(denial, _)| super::is_the_ssh_folder(denial))
    {
        let path = path.display();
        for open in super::SSH_OPEN {
            allow_read.push(format!("{path}/{open}"));
        }
        allow_read.push(format!("{path}/*{}", super::SSH_PUBLIC));
    }
    // No project's vaults are read, at either level (#2071): under every spelling of a state
    // folder, anywhere. The chat's own project's are denied by path above.
    for state in crate::names::STATE_DIR.spellings() {
        for kept in [
            "vaults",
            crate::secrets::fingerprint::KEY_FILE,
            crate::secrets::links::FILE,
        ] {
            let name = format!("{state}/{kept}");
            read_rules.push(format!("Read(//**/{name})"));
            edit_rules.push(format!("Edit(//**/{name})"));
            for (plain, cased) in [
                (format!("/**/{name}"), format!("/**/{}", either_case(&name))),
                (
                    format!("/**/{name}/**"),
                    format!("/**/{}/**", either_case(&name)),
                ),
            ] {
                for rule in [plain, cased] {
                    deny_read.push(rule.clone());
                    deny_write.push(rule);
                }
            }
        }
    }
    // On macOS, a chat's commands keep to its own terminal, at either level. They are given none
    // of their own, and Claude Code and its hooks run outside the profile, so this holds only
    // what a command opens by name. The floor denies the writes too ([`TERMINALS`]). Claude Code
    // writes its pty rules after these, so its `allowPty`, were it ever set, would open them again.
    if compiled.os == Os::MacOs {
        deny_read.push(TERMINALS.to_owned());
        read_rules.push(format!("Read(/{TERMINALS})"));
        edit_rules.push(format!("Edit(/{TERMINALS})"));
    }
    // The later-code class (ruling V73b), by name at any depth: added to the names Claude
    // Code's own sandbox already keeps commands from writing, never in their place. What these
    // hold is a command's write of the name; one that arrives another way is told, not refused
    // ([`super::arrived`]). A name
    // that holds only itself (`.git`) is left out: a glob here denies what is below it too,
    // and git writes there. A glob can't be written past one path, so a name a person lifted for
    // this chat goes whole ([`super::grant::lift`]; its Notice says so).
    // So is a `mise` folder at the floor, where mise's own in the home are written
    // ([`super::Planted::at_the_floor`]); the configs in one are held by their own names.
    let held = |planted: &&super::Planted| {
        let reach = match compiled.level {
            Level::Floor => planted.at_the_floor().reach,
            _ => planted.reach,
        };
        reach == super::Reach::AndBelow
            && !compiled
                .widened
                .lifted
                .iter()
                .any(|folder| folder.ends_with(planted.path))
    };
    for planted in super::PLANTED.iter().filter(held) {
        let glob = format!("**/{}", planted.path);
        deny_write.extend(plain_and_cased("**/", planted.path));
        edit_rules.push(format!("Edit({glob})"));
    }
    // Under each granted folder (#1342), every later-code name again, by absolute path: a
    // relative `**/<name>` is read against the chat's folder, so it is not known to hold in a
    // folder outside it (D-1342-3). The folder is the kernel's spelling already (D-1342-12).
    for folder in &compiled.writable {
        for planted in super::PLANTED.iter().filter(held) {
            let glob = format!("{}/**/{}", folder.display(), planted.path);
            edit_rules.push(format!("Edit(/{glob})"));
            deny_write.extend(plain_and_cased(
                &format!("{}/**/", folder.display()),
                planted.path,
            ));
        }
        // And every project manifest under it (D-T55-4): #1336 holds them by path only in the
        // chat's own folders, which a granted folder is not.
        for name in super::MANIFESTS {
            let glob = format!("{}/**/{name}", folder.display());
            edit_rules.push(format!("Edit(/{glob})"));
            deny_write.extend(plain_and_cased(&format!("{}/**/", folder.display()), name));
        }
    }
    // Each repository's git folder that was there as the chat started, held as a whole: a path
    // in or at it is denied ([`super::Denied::git_folder_pins`]), and Claude Code pins every
    // folder above a denied path (see the caches below), so a `.git` directory stays where it is
    // while git writes the rest of it, and a `.git` file is held itself. Each as a plain path, by
    // every name a rule on it is written by: a glob gets no folder above it pinned.
    //
    // The Edit tool's rules need no pin, so the git folders below a project's workspaces are held
    // for it by a glob for all of them ([`for_every_workspace`]), in place of rules for each: a
    // project with hundreds of branch folders wrote thousands, and Claude Code's auto mode cannot
    // check a chat whose rules pass about 1 MB, so it asked before every command (#8532, #11065).
    for pin in &compiled.denied.git_folder_pins {
        for name in names_for(pin) {
            edit_rules.push(format!(
                "Edit(/{})",
                for_every_workspace(&name, &workspaces)
            ));
            deny_write.push(name.display().to_string());
        }
    }
    // The project's package caches (D-1337-6), each path as written and as the kernel names it.
    let mut allow_write: Vec<String> = Vec::new();
    if let Some(caches) = &compiled.widened.caches {
        let mut allow = |path: String| {
            if !allow_write.contains(&path) {
                allow_write.push(path);
            }
        };
        for path in caches.trees.iter().chain(&caches.files) {
            for name in both_names(path) {
                allow(name.display().to_string());
            }
        }
        // Inside each bare repository, never an entry itself: a glob is a regular expression
        // in Claude Code's profile, and `*/**` matches nothing at the first level.
        for bare in &caches.bare {
            for name in both_names(bare) {
                allow(format!("{}/*/**", name.display()));
            }
        }
        // Claude Code pins every folder above a denied path, so it is not removed, renamed or
        // made (measured in 2.1.291's profile builder: each ancestor of a `denyWrite` entry is
        // denied `file-write-unlink` and `file-write-create` as a literal). A repository's
        // `.git` at a tree's top is denied for that pin, and what a later git runs in each
        // bare repository (ADR 0067 §5) pins the database.
        let mut deny = |path: String| {
            deny_write.push(path.clone());
            edit_rules.push(format!("Edit(/{path})"));
        };
        for tree in &caches.trees {
            for name in both_names(tree) {
                deny(format!("{}/.git", name.display()));
            }
        }
        for bare in &caches.bare {
            for name in both_names(bare) {
                for run in super::caches::BARE_RUN {
                    deny(format!("{}/*/{run}", name.display()));
                }
            }
        }
    }
    // A person's grants (#1342), each exactly as judged: already the kernel's spelling
    // (D-1342-12), never resolved again here, so a folder swapped for a link since is not
    // followed to where it now points. Claude Code holds `denyWrite` over `allowWrite`, so a
    // class inside one still wins.
    for path in &compiled.writable {
        let path = path.display().to_string();
        if !allow_write.contains(&path) {
            allow_write.push(path);
        }
    }
    // The person's own Claude Code settings (ADR 0067 as amended 2026-10-15): a sandboxed chat
    // runs on them, so neither its commands nor its Edit tool write them. The floor holds them
    // below, with every later-code name in the home.
    if compiled.level != Level::Floor
        && let Some(home) = &compiled.homes.home
    {
        for file in [".claude/settings.json", ".claude/settings.local.json"] {
            for name in names_for(home) {
                edit_rules.push(format!("Edit(/{}/{file})", name.display()));
                deny_write.extend(plain_and_cased(&format!("{}/", name.display()), file));
            }
        }
    }
    // The floor (#2071): no folder limits, so every folder is written but what it holds.
    if compiled.level == Level::Floor {
        allow_write = vec!["/".to_owned()];
        // The terminals, which the full sandbox already leaves out of what a command writes.
        if compiled.os == Os::MacOs {
            deny_write.push(TERMINALS.to_owned());
        }
        // Every later-code name wherever it is, the home's among them: a relative `**/<name>`
        // is read against the chat's folder, and at the floor every folder is written.
        for planted in super::PLANTED.iter().filter(held) {
            let mut globs = vec![(
                format!("/**/{}", planted.path),
                format!("/**/{}", either_case(planted.path)),
            )];
            if let Some(home) = &compiled.homes.home
                && !planted.path.contains("**")
            {
                for name in names_for(home) {
                    let name = name.display();
                    globs.push((
                        format!("{name}/{}", planted.path),
                        format!("{name}/{}", either_case(planted.path)),
                    ));
                }
            }
            for (plain, cased) in globs {
                edit_rules.push(format!("Edit(/{plain})"));
                deny_write.extend([plain, cased]);
            }
        }
        // A name lifted for this chat leaves no entry under its folder above, which a held path's
        // entry pins: held by [`super::PIN`] beside it instead, so that folder is never moved
        // aside, or swapped for a link, while the chat writes the name. On macOS alone, where a
        // path that is not there is only held; Claude Code's sandbox on Linux puts something at it.
        if compiled.os == Os::MacOs
            && let Some(home) = &compiled.homes.home
        {
            for planted in super::PLANTED.iter().filter(|planted| {
                planted.reach == super::Reach::AndBelow
                    && !planted.path.contains("**")
                    && !held(planted)
            }) {
                let Some(above) = Path::new(planted.path)
                    .parent()
                    .filter(|above| !above.as_os_str().is_empty())
                else {
                    continue;
                };
                for name in names_for(home) {
                    let pin = name.join(above).join(super::PIN).display().to_string();
                    edit_rules.push(format!("Edit(/{pin})"));
                    deny_write.push(pin);
                }
            }
        }
        // Every project's state folder and manifests, wherever they are (#2071): the full sandbox
        // writes no project but the chat's own, and none of these in it. Claude Code's
        // `denyWrite` cannot be lifted inside, so its own project's nested manifests are held
        // too (D-391-8).
        let every: Vec<(String, String)> = crate::names::STATE_DIR
            .spellings()
            .flat_map(|state| {
                [
                    (
                        format!("/**/{state}"),
                        format!("/**/{}", either_case(state)),
                    ),
                    (
                        format!("/**/{state}/**"),
                        format!("/**/{}/**", either_case(state)),
                    ),
                ]
            })
            .chain(
                super::MANIFESTS
                    .iter()
                    .map(|name| (format!("/**/{name}"), format!("/**/{}", either_case(name)))),
            )
            // And every workspace's manifest (#2046).
            .chain([(
                format!("/**/{}/*/{}", super::WORKSPACES, super::WORKSPACE_MANIFEST),
                format!(
                    "/**/{}/*/{}",
                    either_case(super::WORKSPACES),
                    either_case(super::WORKSPACE_MANIFEST)
                ),
            )])
            .collect();
        for (plain, cased) in every {
            edit_rules.push(format!("Edit(/{plain})"));
            deny_write.extend([plain, cased]);
        }
        // The names of purlis's sockets and the folders holding them, at any depth, whatever
        // `ports` says (round 6 of #7105): no wrap covers a Claude Code chat on macOS, so a
        // `mv` or `ln` of a socket to a name nothing holds would be reached once `ports = "off"`
        // is pressed, or from a socket path the person allowed. The same set the wraps hold
        // by regex ([`super::seatbelt::held_socket_names_unwritten`]), each in both cases. A
        // Claude Code chat's own server never makes a socket here: it dials in through its hook
        // socket (#3316), so there is nothing to give back.
        let (socket_names, socket_folders) = super::seatbelt::held_socket_globs();
        for name in socket_names {
            edit_rules.push(format!("Edit(//**/{name})"));
            deny_write.extend(plain_and_cased("/**/", &name));
        }
        for name in socket_folders {
            edit_rules.push(format!("Edit(//**/{name})"));
            deny_write.extend([
                format!("/**/{name}"),
                format!("/**/{}", either_case(&name)),
                format!("/**/{name}/**"),
                format!("/**/{}/**", either_case(&name)),
            ]);
        }
        for path in &compiled.held {
            for name in names_for(path) {
                let name = name.display().to_string();
                edit_rules.push(format!("Edit(/{name})"));
                deny_write.push(name);
            }
        }
    }
    // An outcome eval's shell writes no temp folder but its own (#4476): Claude Code lets every
    // command write its shared one, whatever the settings say, so it is denied by name.
    if compiled.own_temp_only {
        for path in SHARED_TEMP {
            edit_rules.push(format!("Edit(/{path})"));
            deny_write.push(path.to_owned());
        }
    }
    // Every name held here by a glob again, under its spellings with a character past ASCII
    // (#10736): on macOS alone, whose disk folds case.
    if compiled.os == Os::MacOs {
        let (unread, unwritten) = past_ascii_rules(compiled, &held);
        for glob in unread {
            read_rules.push(format!("Read({glob})"));
            edit_rules.push(format!("Edit({glob})"));
        }
        edit_rules.extend(unwritten.iter().map(|glob| format!("Edit({glob})")));
        for (denial, path) in names_of(&compiled.denied.paths) {
            for glob in past_ascii_of(denial, &path) {
                if denial.access == Access::ReadWrite {
                    read_rules.push(format!("Read(/{glob})"));
                }
                edit_rules.push(format!("Edit(/{glob})"));
            }
        }
    }
    let read_rules = each_held_once(read_rules);
    let edit_rules = each_held_once(edit_rules);
    let mut filesystem = json!({
        "denyRead": deny_read,
        "denyWrite": deny_write,
    });
    if !allow_write.is_empty() {
        filesystem["allowWrite"] = json!(allow_write);
    }
    if !allow_read.is_empty() {
        filesystem["allowRead"] = json!(allow_read);
    }
    if compiled.level == Level::Floor {
        return floor(filesystem, read_rules, edit_rules, compiled);
    }
    let deny = WEB_TOOLS
        .iter()
        .chain(BROWSER_TOOLS.iter())
        .map(|tool| (*tool).to_owned())
        .chain(read_rules)
        .chain(edit_rules)
        .collect();
    let sandbox = json!({
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "enableWeakerNetworkIsolation": compiled.widened.trust,
            "network": {
                "allowedDomains": compiled.hosts,
                "strictAllowlist": true,
                "allowAllUnixSockets": false,
                "allowLocalBinding": false,
            },
            "filesystem": filesystem,
    });
    let mut sandbox = sandbox;
    // The sockets a person allowed this chat (D-sock-1), as the kernel names each: written only
    // where there is one, so a chat allowed none is compiled as it always was.
    if !compiled.widened.sockets.is_empty() {
        sandbox["network"]["allowUnixSockets"] = json!(
            compiled
                .widened
                .sockets
                .iter()
                .map(|socket| socket.display().to_string())
                .collect::<Vec<_>>()
        );
    }
    Settings {
        sandbox,
        deny,
        made_folders: Vec::new(),
        compile_cache: compile_cache(compiled),
    }
}

// **A Claude Code chat's sandbox never opens every local socket or every loopback port**, even
// where the project's `[policy]` turns `ports` off ([`super::Widened::every_local`], the Q308
// follow-up, item 5; the review of #7105): `allowAllUnixSockets` and `allowLocalBinding` each
// open them all at once, and nothing after them can hold one back, so purlis's own (every hook
// socket, the session host's, another chat's proxy and doors) would be reached with them: a
// chat could leave through another's proxy, past its own network policy. A Claude Code chat
// reaches a local socket a person allowed by its path, and a service on this Mac by its one
// port, through its proxy ([`super::localport`]), as before. Only a wrapped chat's profile,
// which can hold purlis's own after the lift ([`super::seatbelt::every_local_held`]), lifts.

/// **The floor's settings** (#2071): Claude Code's sandbox on, holding `filesystem` (every
/// denial class, and the floor's held folders, with every other folder writable), and its
/// network through the chat's own proxy, whose reach carries every host
/// ([`super::reach::Reach::anything`]): the proxy's ports are added where the chat opens
/// ([`Settings::through`]), and no domain is listed, so Claude Code's own list and its prompts
/// decide nothing. Local binding stays off, so a command reaches no port of this machine but the
/// proxy's. Its web tools are allowed. Unix sockets stay as at the full sandbox: none but the ones
/// a person allowed (the operator's ruling Q1), and the hook socket the chat opens with.
fn floor(
    filesystem: Value,
    read_rules: Vec<String>,
    edit_rules: Vec<String>,
    compiled: &Compiled,
) -> Settings {
    let mut sandbox = json!({
        "enabled": true,
        "failIfUnavailable": true,
        "allowUnsandboxedCommands": false,
        "enableWeakerNetworkIsolation": compiled.widened.trust,
        "network": {
            "allowAllUnixSockets": false,
            "allowLocalBinding": false,
        },
        "filesystem": filesystem,
    });
    if !compiled.widened.sockets.is_empty() {
        sandbox["network"]["allowUnixSockets"] = json!(
            compiled
                .widened
                .sockets
                .iter()
                .map(|socket| socket.display().to_string())
                .collect::<Vec<_>>()
        );
    }
    Settings {
        sandbox,
        deny: BROWSER_TOOLS
            .iter()
            .map(|tool| (*tool).to_owned())
            .chain(read_rules)
            .chain(edit_rules)
            .collect(),
        made_folders: match &compiled.homes.home {
            Some(home) if compiled.level == Level::Floor => above_what_may_be_lifted(home),
            _ => Vec::new(),
        },
        compile_cache: compile_cache(compiled),
    }
}

/// Whether `compiled` puts a chat's builds through the project's compile cache
/// ([`Settings::compile_cache`]).
fn compile_cache(compiled: &Compiled) -> bool {
    compiled.os == Os::MacOs
        && compiled
            .widened
            .caches
            .as_ref()
            .is_some_and(|caches| caches.sccache.is_some())
}

#[cfg(test)]
impl Settings {
    /// Whether the deny rules keep `tool` (`Read` or `Edit`) from `path`, as Claude Code reads
    /// them: by gitignore's rules, in any case, a folder's rule holding what is below it.
    pub(crate) fn keeps(&self, tool: &str, path: impl AsRef<Path>) -> bool {
        self.not_kept(tool, [path]).is_empty()
    }

    /// The deny rules that keep `tool` from `path`, each by itself: what a test says where a path is
    /// held that should be open.
    pub(crate) fn keeping(&self, tool: &str, path: &Path) -> Vec<String> {
        let alone = |rule: &&String| {
            let deny = vec![(*rule).clone()];
            Settings {
                deny,
                ..self.clone()
            }
            .keeps(tool, path)
        };
        self.deny.iter().filter(alone).cloned().collect()
    }

    /// Those of `paths` the deny rules do not keep `tool` from ([`Self::keeps`]).
    pub(crate) fn not_kept<P: AsRef<Path>>(
        &self,
        tool: &str,
        paths: impl IntoIterator<Item = P>,
    ) -> Vec<PathBuf> {
        let mut rules = ignore::gitignore::GitignoreBuilder::new("/");
        rules.case_insensitive(true).expect("it folds case");
        let opens = format!("{tool}(/");
        for rule in &self.deny {
            if let Some(path) = rule
                .strip_prefix(&opens)
                .and_then(|rule| rule.strip_suffix(')'))
                .filter(|path| path.starts_with('/'))
            {
                rules.add_line(None, path).expect("a pattern");
            }
        }
        let rules = rules.build().expect("a matcher");
        paths
            .into_iter()
            .map(|path| path.as_ref().to_path_buf())
            .filter(|path| !rules.matched_path_or_any_parents(path, false).is_ignore())
            .collect()
    }
}

impl Settings {
    /// Whether these switch Claude Code's own sandbox off: a chat purlis wraps whole
    /// ([`super::claude_wrap`]).
    pub fn is_off(&self) -> bool {
        self.sandbox.get("enabled") == Some(&Value::Bool(false))
    }

    /// Makes each of [`Self::made_folders`] outside the sandbox, empty, where nothing is there:
    /// what is already there keeps what it holds, and a link, even one to nothing, is neither
    /// followed nor replaced. One not made is left to the chat, whose tool then says why.
    pub fn make_empty(&self) {
        for folder in &self.made_folders {
            if std::fs::symlink_metadata(folder).is_ok() {
                continue;
            }
            // Never through a link: each folder above it that is made here must be a folder.
            let through_a_link = folder.parent().is_some_and(|parent| {
                self.made_folders.iter().any(|made| made == parent)
                    && !std::fs::symlink_metadata(parent).is_ok_and(|it| it.file_type().is_dir())
            });
            if through_a_link {
                tracing::warn!(
                    "purlis: {} was not made for the chat: a folder above it is not a folder",
                    folder.display()
                );
                continue;
            }
            if let Err(err) = std::fs::create_dir(folder) {
                tracing::warn!(
                    "purlis: {} was not made for the chat ({err})",
                    folder.display()
                );
            }
        }
    }

    /// These settings with `held` folders never written, at the floor (#2071): each under every
    /// name a rule on it is written by, to the sandbox and to the Edit tool.
    pub fn holding(&self, held: &[PathBuf]) -> Settings {
        let mut out = self.clone();
        for path in held {
            for name in names_for(path) {
                let name = name.display().to_string();
                if let Some(list) = out.sandbox["filesystem"]["denyWrite"].as_array_mut() {
                    list.push(json!(name));
                }
                out.deny.push(format!("Edit(/{name})"));
            }
        }
        out
    }

    /// These settings with the one socket of a chat's forge route reached (ADR 0128 D3a): its
    /// `gh` connects to `socket` (`allowUnixSockets`, which on macOS is the network rule that
    /// holds a socket, as `allowAllUnixSockets` stays off), and the socket is read again inside
    /// the route folder every chat is denied (`allowRead` wins over `denyRead`, which on Linux
    /// binds it back into the masked folder). Each under both of its names, and nothing else in
    /// the folder.
    pub fn reaching_socket(&self, socket: &Path) -> Settings {
        let mut out = self.clone();
        for name in both_names(socket) {
            let name = name.display().to_string();
            for (section, key) in [("network", "allowUnixSockets"), ("filesystem", "allowRead")] {
                let list = &mut out.sandbox[section][key];
                if !list.is_array() {
                    *list = json!([]);
                }
                if let Some(list) = list.as_array_mut()
                    && !list.contains(&json!(name))
                {
                    list.push(json!(name));
                }
            }
        }
        out
    }

    /// These settings for a chat whose commands reach the network through purlis's proxy
    /// (#1665): `ports`, its HTTP and then its SOCKS5 port, as `network.httpProxyPort` and
    /// `network.socksProxyPort`, and nothing else changed.
    ///
    /// **Both, always**, which a pair of ports holds by its type: with one left out, Claude Code
    /// starts its own proxy for that one, and a command reaches whatever it allows there. The
    /// allowed domains stay: Claude Code restricts a command's network only while they are set,
    /// and with the ports set it hands every connection to the proxy, which decides by the same
    /// hosts ([`super::reach`]).
    pub fn through(&self, ports: [u16; 2]) -> Settings {
        let mut out = self.clone();
        let [http, socks] = ports;
        out.sandbox["network"]["httpProxyPort"] = json!(http);
        out.sandbox["network"]["socksProxyPort"] = json!(socks);
        out
    }

    /// These settings for a chat whose sccache server listens on `socket`, in its own temp
    /// folder ([`super::compile_cache::socket_in`]): that one path added to
    /// `network.allowUnixSockets`, which lets the chat bind it and connect to it, and nothing
    /// else. As compiled where the chat's builds go through no compile cache.
    pub fn serving_compile_cache(&self, socket: &Path) -> Settings {
        let mut out = self.clone();
        if !self.compile_cache {
            return out;
        }
        let mut sockets: Vec<Value> = out.sandbox["network"]["allowUnixSockets"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for name in both_names(socket) {
            let name = json!(name.display().to_string());
            if !sockets.contains(&name) {
                sockets.push(name);
            }
        }
        out.sandbox["network"]["allowUnixSockets"] = json!(sockets);
        out
    }

    /// These settings for a chat whose hooks and `purlis` commands report on `socket`: as
    /// compiled, with that one socket, as the kernel names it, as the only path in
    /// `network.allowUnixSockets` (ADR 0067 §2: the chat may connect to that socket and
    /// nothing more), and its folder denied to writes, to the sandbox and to the Edit tool, so
    /// the bind Claude Code grants with it can never take the app's place. Without a socket it
    /// is the compiled settings, which allow none.
    pub fn reporting_on(&self, socket: Option<&Path>) -> Settings {
        let mut out = self.clone();
        let Some(socket) = socket else {
            return out;
        };
        // The hook socket first, then each a person allowed (D-sock-1).
        let hook = json!(super::real(socket).display().to_string());
        let mut sockets = vec![hook.clone()];
        if let Some(granted) = out.sandbox["network"]["allowUnixSockets"].as_array() {
            sockets.extend(granted.iter().filter(|one| **one != hook).cloned());
        }
        out.sandbox["network"]["allowUnixSockets"] = json!(sockets);
        // The folder under every name a rule on it is written by, as a denied path is
        // ([`names_for`]): through a link and across a firmlink too (#1418).
        if let Some(folder) = socket.parent() {
            for name in names_for(folder) {
                let folder = name.display().to_string();
                if let Some(denied) = out.sandbox["filesystem"]["denyWrite"].as_array_mut() {
                    denied.push(json!(folder));
                }
                out.deny.push(format!("Edit(/{folder})"));
            }
        }
        out
    }

    /// **These settings for a chat whose own read-here folder is `folder`**,
    /// `<spool>/<project>/<its own>` (#9961, [`crate::secrets::readherespool`]): its commands read
    /// and write that one folder, and nothing else of the spool. Without one, the settings as they
    /// are, which deny the whole spool.
    ///
    /// Claude Code holds `denyWrite` over `allowWrite`, so a folder cannot be given back inside one
    /// that is denied: the spool's own `denyWrite` entries go, and in their place every other
    /// name in the spool, and every other name in the project's folder, is denied
    /// ([`every_name_but`]). Nothing else leaves `denyWrite`. The chat's folder and each one above
    /// it stay where they are, pinned by [`super::PIN`] in it: Claude Code pins every folder above
    /// a denied path.
    ///
    /// **Those globs start at the spool's own two names, `/**/dev.purlis.app/read-here/`**, once for
    /// every spelling of the path to it, and hold any other folder of that name too. Claude Code
    /// hands its sandbox every denied path in one argument, and macOS holds a whole command line to
    /// 1 MiB: with the full path in each, once per spelling, the merge queue's run could start no
    /// command. Only a name the spool has through a link, which ends otherwise, is written in full.
    /// The project's folder is a `*` in the globs for the names in it, which costs one letter in place
    /// of its name: every other project's folder is held whole besides.
    ///
    /// **The spool's Edit rules are narrowed the same way**: Claude Code holds a sandboxed command to
    /// the paths of the Edit deny rules as to `denyWrite`, so the spool's own would shut the chat's
    /// folder again. One rule for each name, with none for what is below it: a rule holds that too,
    /// and the rules' size counts (#8532). So its Edit tool may write the chat's own folder, as its
    /// commands may. Reads need no such thing (`allowRead` wins over `denyRead`), so the spool stays
    /// in `denyRead`, and its Read rules stay, over the chat's own folder with the rest.
    ///
    /// **A path denied inside the chat's folder has its Edit rule again**: it was left out for the
    /// spool's own ([`each_held_once`]), which goes here, and `denyWrite` names it still.
    pub fn spooling_reads_here(&self, folder: Option<&Path>) -> Settings {
        let mut out = self.clone();
        let Some((folder, project, spool)) = folder.and_then(|folder| {
            let project = folder.parent()?;
            Some((folder, project, project.parent()?))
        }) else {
            return out;
        };
        let (Some(project_name), Some(own_name)) = (
            project.file_name().and_then(|name| name.to_str()),
            folder.file_name().and_then(|name| name.to_str()),
        ) else {
            return out;
        };
        let texts = |path: &Path| -> Vec<String> {
            names_for(path)
                .iter()
                .map(|name| name.display().to_string())
                .collect()
        };
        let whole: Vec<String> = texts(spool)
            .into_iter()
            .flat_map(|name| [either_case(&name), name])
            .collect();
        let tail = Path::new(crate::names::BUNDLE_ID.write).join(crate::hoststart::READ_HERE);
        let mut others = Vec::new();
        let mut globs: Vec<String> = names_for(spool)
            .iter()
            .map(|at| {
                if at.ends_with(&tail) {
                    format!("/**/{}", either_case(&tail.display().to_string()))
                } else {
                    either_case(&at.display().to_string())
                }
            })
            .collect();
        globs.sort();
        globs.dedup();
        for spool in globs {
            others.extend(every_name_but(&spool, project_name));
            // Any project's folder: every other one is held whole by the globs before these.
            others.extend(every_name_but(&format!("{spool}/*"), own_name));
        }
        out.deny
            .retain(|rule| !whole.iter().any(|it| *rule == format!("Edit(/{it})")));
        out.deny
            .extend(others.iter().map(|other| format!("Edit(/{other})")));
        let own = texts(folder);
        let within: Vec<String> = out.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|path| {
                let path = path.to_lowercase();
                own.iter()
                    .any(|own| Path::new(&path).starts_with(own.to_lowercase()))
            })
            .map(|path| format!("Edit(/{path})"))
            .collect();
        for rule in within {
            if !out.deny.contains(&rule) {
                out.deny.push(rule);
            }
        }
        others.extend(own.iter().map(|name| format!("{name}/{}", super::PIN)));
        let files = &mut out.sandbox["filesystem"];
        if let Some(denied) = files["denyWrite"].as_array_mut() {
            denied.retain(|one| {
                !one.as_str()
                    .is_some_and(|one| whole.iter().any(|it| it == one))
            });
        }
        for (key, names) in [
            ("denyWrite", others),
            ("allowRead", own.clone()),
            ("allowWrite", own),
        ] {
            let list = &mut files[key];
            if !list.is_array() {
                *list = json!([]);
            }
            if let Some(list) = list.as_array_mut() {
                for name in names {
                    let name = json!(name);
                    if !list.contains(&name) {
                        list.push(name);
                    }
                }
            }
        }
        out
    }

    /// How many bytes its deny rules and its sandbox's paths are: what Claude Code hands its sandbox
    /// in one argument, with about a tenth more around them (measured on 2.1.357).
    pub fn rule_text(&self) -> usize {
        let paths = ["allowRead", "allowWrite", "denyRead", "denyWrite"]
            .iter()
            .filter_map(|key| self.sandbox["filesystem"][*key].as_array())
            .flatten()
            .filter_map(Value::as_str);
        self.deny
            .iter()
            .map(String::as_str)
            .chain(paths)
            .map(str::len)
            .sum()
    }

    /// How many bytes the deny rules are that the `--settings` of `armed` carries after these ones: the
    /// project's own, its persona's and the operator's. None where it carries no list.
    pub fn rule_text_besides(&self, armed: &[String]) -> usize {
        armed
            .iter()
            .position(|word| word == "--settings")
            .and_then(|flag| armed.get(flag + 1))
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .and_then(|carried| {
                let deny = carried.pointer("/permissions/deny")?.as_array()?;
                let besides = deny.iter().skip(self.deny.len());
                Some(besides.filter_map(Value::as_str).map(str::len).sum())
            })
            .unwrap_or_default()
    }

    /// These settings with `denied` denied too, after the compiled rules: each path as written
    /// and as the kernel names it where that differs, to the sandbox in every case it is held in, and
    /// to the Read and Edit tools by one rule, which holds what is below it in any case. No rule is
    /// left out here for another that holds it, as [`settings`] leaves one out. The manifests between
    /// the project root and the chat's folder, which only the place the chat opens knows (#1336).
    pub fn denying(&self, denied: &[super::Denial]) -> Settings {
        let mut out = self.clone();
        for (denial, path) in names_of(denied) {
            let past_ascii = past_ascii_of(denial, &path);
            for path in std::iter::once(path.display().to_string()).chain(past_ascii.clone()) {
                if denial.access == Access::ReadWrite {
                    out.deny.push(format!("Read(/{path})"));
                }
                out.deny.push(format!("Edit(/{path})"));
            }
            for path in spelled(denial, &path).into_iter().chain(past_ascii) {
                let filesystem = &mut out.sandbox["filesystem"];
                if denial.access == Access::ReadWrite
                    && let Some(list) = filesystem["denyRead"].as_array_mut()
                {
                    list.push(json!(path));
                }
                if let Some(list) = filesystem["denyWrite"].as_array_mut() {
                    list.push(json!(path));
                }
            }
        }
        out
    }

    /// These settings with the files of `folder` that `names` matches, a pattern of one name,
    /// denied to the Read and Edit tools: `folder` as written, and as the kernel names it.
    pub(super) fn denying_the_tools(&self, folder: &Path, names: &str) -> Settings {
        let mut out = self.clone();
        for folder in names_for(folder) {
            for tool in ["Read", "Edit"] {
                out.deny
                    .push(format!("{tool}(/{}/{names})", folder.display()));
            }
        }
        out
    }
}

/// Each of `denied` under every name a rule on it is written by: as written, and as the kernel
/// names it where that differs, so a path through a link (a linked `~/.config`, `/tmp`, `/var`)
/// is denied by both names and a rule matches whichever name the sandbox or a tool compares
/// (FD-27); and, where its last part is a link, that link in its folder as the kernel names
/// it, so the link itself is held as well as its target ([`super::seatbelt::held_names`], #1336).
/// Each of those is also denied on the other side of a macOS firmlink (`/Users` and
/// `/System/Volumes/Data/Users`, #1356), which resolving leaves as it is spelled.
///
/// A denial of a folder alone is left out: a rule here holds what is below a path too, and
/// what is below such an entry is the chat's to write (#2752), as a later-code name that holds
/// only itself is left out. One of a file alone is kept, for nothing is below a file: a program
/// held by its own name (a cluster pool's plugin, #3292) is held here as the profile holds it.
fn names_of(denied: &[super::Denial]) -> Vec<(&super::Denial, std::path::PathBuf)> {
    denied
        .iter()
        .filter(|denial| denial.reach == super::Reach::AndBelow || not_a_folder(&denial.path))
        .flat_map(|denial| {
            names_for(&denial.path)
                .into_iter()
                .map(move |name| (denial, name))
        })
        .collect()
}

/// Whether `path`, followed through links, is there and is not a folder.
fn not_a_folder(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| !meta.is_dir())
}

/// **The names [`rules`] holds by a glob, each under its spellings with a character past ASCII that a
/// disk that folds case takes for it** ([`crate::casefold::as_globs`], #10736): what a chat neither
/// reads nor writes, and what it only does not write, each as a Read or Edit rule names it. `held` is
/// whether a later-code name is held for this chat.
///
/// **Each is a whole held name, in the same folders as its plain rule, and never a part of one.** On
/// macOS a chat is refused a plain name by a rule with `ſ` for its `s`: `/**/purliſ`, for a folder on the
/// way to a held file, shut every folder called `purlis`, the checkout a chat works in among them,
/// and the merge queue's run could start nothing there.
///
/// **As a tool's rule alone**, which Claude Code holds a sandboxed command to as well, so it is not in
/// the sandbox's own lists too: they reach its sandbox in one argument, and macOS holds a command
/// line to 1 MiB. For the same reason what is held by its whole path, or in a folder a person
/// granted, is not here, but for a path with letters past ASCII of its own ([`past_ascii_of`]).
fn past_ascii_rules(
    compiled: &Compiled,
    held: &dyn Fn(&&super::Planted) -> bool,
) -> (Vec<String>, Vec<String>) {
    let spelled = |under: &str, name: &str| -> Vec<String> {
        crate::casefold::as_globs(name)
            .into_iter()
            .map(|glob| format!("{under}{glob}"))
            .collect()
    };
    let anywhere = "//**/";
    // No project's vaults are read, at either level.
    let unread = crate::names::STATE_DIR
        .spellings()
        .flat_map(|state| {
            [
                "vaults",
                crate::secrets::fingerprint::KEY_FILE,
                crate::secrets::links::FILE,
            ]
            .map(|kept| format!("{state}/{kept}"))
        })
        .flat_map(|name| spelled(anywhere, &name))
        .collect();
    // As the plain rules are: read against the chat's folder, and at the floor in any.
    let floor = compiled.level == Level::Floor;
    let under = if floor { anywhere } else { "**/" };
    let mut unwritten: Vec<String> = super::PLANTED
        .iter()
        .filter(held)
        .flat_map(|planted| spelled(under, planted.path))
        .collect();
    if floor {
        let workspace = format!("{}/*/{}", super::WORKSPACES, super::WORKSPACE_MANIFEST);
        let (socket_names, socket_folders) = super::seatbelt::held_socket_globs();
        let mut names: Vec<&str> = crate::names::STATE_DIR.spellings().collect();
        names.extend(super::MANIFESTS);
        names.push(&workspace);
        names.extend(
            socket_names
                .iter()
                .chain(&socket_folders)
                .map(String::as_str),
        );
        unwritten.extend(names.iter().flat_map(|name| spelled(anywhere, name)));
    }
    (unread, unwritten)
}

/// `path`, which `denial` holds, under its spellings with a character past ASCII
/// ([`crate::casefold::as_globs`], #10736), where it is held under every spelling and the part of it that
/// is not there yet has letters past ASCII of its own. Only below the deepest folder of it that is
/// there: the sandbox compares a folder on disk by the name it has there, so a chat chooses the
/// spelling only of what it makes.
fn past_ascii_of(denial: &super::Denial, path: &Path) -> Vec<String> {
    if !denial.any_case {
        return Vec::new();
    }
    let Some(there) = path.ancestors().find(|above| above.exists()) else {
        return Vec::new();
    };
    let Ok(tail) = path.strip_prefix(there) else {
        return Vec::new();
    };
    let tail = tail.display().to_string();
    if tail.is_ascii() {
        return Vec::new();
    }
    let there = either_case(&there.display().to_string());
    crate::casefold::as_globs(&tail)
        .into_iter()
        .map(|tail| format!("{}/{tail}", there.trim_end_matches('/')))
        .collect()
}

/// The spellings the sandbox's own lists name `path` by for `denial`: as it is, and, for one held
/// under every spelling, with each letter in either case too (#2752). The Read and Edit tools match a
/// rule in any case, so theirs is written once, as it is (#11065).
fn spelled(denial: &super::Denial, path: &Path) -> Vec<String> {
    let plain = path.display().to_string();
    if denial.any_case {
        let cased = either_case(&plain);
        vec![plain, cased]
    } else {
        vec![plain]
    }
}

/// **`name`, a glob's tail, with each ASCII letter as a class of both its cases** (`a` as
/// `[aA]`, the letter as written first). A disk that compares names case-folded opens the same
/// file under any spelling, so a held name is written for every spelling of it. Each glob is
/// held as written too ([`plain_and_cased`]), so a rule never rests on the class alone. Claude
/// Code 2.1.300 keeps a `[...]` class when it turns a glob into its profile's regex (it escapes
/// `.^$+{}()|\` and no bracket), and reads a path holding one as a glob.
pub fn either_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() * 4);
    for c in name.chars() {
        if c.is_ascii_alphabetic() {
            // The letter as written first, so the glob still reads as the name.
            let other = if c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            out.push('[');
            out.push(c);
            out.push(other);
            out.push(']');
        } else {
            out.push(c);
        }
    }
    out
}

/// **Globs for the names in the folder `dir`, a glob itself, other than `name`**, which is in lower case:
/// for each letter of `name`, the name that stops before it and the names that differ from it
/// there first, and then the names that go on past its end. A glob can state no exception, so the
/// names around one are what is written. The last is for any name holding a character past `~`,
/// which `name`, a name purlis made, never does; one holding a control character is in none. `name` is
/// of digits, `.` and hex digits, and no character beside one of those is left out of every class
/// ([`any_but`]).
fn every_name_but(dir: &str, name: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(2 * name.len() + 2);
    let mut head = String::new();
    for c in name.chars() {
        if !head.is_empty() {
            out.push(format!("{dir}/{head}"));
        }
        out.push(format!("{dir}/{head}{}*", any_but(c)));
        head.push_str(&either_case(c.encode_utf8(&mut [0; 4])));
    }
    out.push(format!("{dir}/{head}{}*", any_but('/')));
    // macOS reads a class by bytes: this one is DEL and the bytes of any character past ASCII, and no
    // byte of a name purlis made.
    out.push(format!("{dir}/*[\u{7f}\u{80}-\u{ffff}]*"));
    out
}

/// A glob's class of the characters from a space to `~`, but `not`, a character in lower case, and `/`.
///
/// **No range ends on a capital.** macOS's profile compiler lowercases a regex, the ends of a range too,
/// and turns one that comes out backwards round: `C-a` is `a-c`, which holds the `b` it was to leave out,
/// and shut a chat's own folder. So a capital is left out of no class, and a matcher that folds a class
/// some other way may refuse the chat's folder too: the Edit tool's matches in any case (#11065). Claude Code
/// writes a backslash before each of `.^$+{}()|\` in a glob, in a class too, so none of those, and
/// no bracket, wildcard or hyphen, ever ends a range: a range that would end on one stops short of
/// it. `.` and `-` stand on their own.
fn any_but(not: char) -> String {
    let ends = |c: char| !".^$+{}()|\\[]*?-!\"".contains(c);
    let left_out = |c: char| c == '/' || c == not;
    let all: Vec<char> = (' '..='~').collect();
    let mut class = String::from("[");
    if !left_out('.') {
        class.push('.');
    }
    for run in all.split(|c| left_out(*c)) {
        let first = run.iter().find(|c| ends(**c));
        let last = run.iter().rev().find(|c| ends(**c));
        if let (Some(first), Some(last)) = (first, last) {
            class.push(*first);
            if first != last {
                class.push('-');
                class.push(*last);
            }
        }
    }
    if !left_out('-') {
        class.push('-');
    }
    class.push(']');
    class
}

/// `prefix` and the glob tail `name` as two globs: as written, and in either case
/// ([`either_case`]).
fn plain_and_cased(prefix: &str, name: &str) -> [String; 2] {
    [
        format!("{prefix}{name}"),
        format!("{prefix}{}", either_case(name)),
    ]
}

/// `glob` with each class [`either_case`] made written back as the letter it was made from:
/// what a test compares a held name with.
#[cfg(test)]
pub(crate) fn uncased(glob: &str) -> String {
    let chars: Vec<char> = glob.chars().collect();
    let mut out = String::with_capacity(glob.len());
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == '['
            && at + 3 < chars.len()
            && chars[at + 3] == ']'
            && chars[at + 1].is_ascii_alphabetic()
            && chars[at + 1] != chars[at + 2]
            && chars[at + 2].eq_ignore_ascii_case(&chars[at + 1])
        {
            out.push(chars[at + 1]);
            at += 4;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

/// **The rule that holds `path` from the Read and Edit tools**, without the `/` a rule on a whole path
/// starts with: `path` itself, but for what each of a project's workspaces has, which one glob holds in
/// all of them, so the rules do not grow with the project (#11065): a workspace's manifest, a branch
/// folder's `.git`, and a clone's git `config`, its submodules' too. The sandbox's own lists name each
/// path still, as Claude Code pins only the folders above a plain one.
///
/// `workspaces` is the project's own folder of workspaces, under each of its names. No other folder
/// called that is taken for it: a project may be kept in one, with projects beside it that are none of
/// this chat's.
fn for_every_workspace(path: &Path, workspaces: &[PathBuf]) -> String {
    let whole = || path.display().to_string();
    if let Some((folder, git)) = worktrees_folder_of(path) {
        return match folder.parent().and_then(Path::parent) {
            Some(all) if workspaces.iter().any(|own| own == all) => {
                format!(
                    "{}/*/{}/*/*/{git}",
                    all.display(),
                    crate::worktree::DIR_NAME
                )
            }
            _ => format!("{}/*/*/{git}", folder.display()),
        };
    }
    let Some((all, below)) = workspaces
        .iter()
        .find_map(|own| Some((own, path.strip_prefix(own).ok()?)))
    else {
        return whole();
    };
    let all = all.display();
    if below.components().count() == 2 && below.ends_with(super::WORKSPACE_MANIFEST) {
        return format!("{all}/*/{}", super::WORKSPACE_MANIFEST);
    }
    if below.ends_with(".git/config") {
        return format!("{all}/**/.git/config");
    }
    let in_modules = below
        .ancestors()
        .any(|at| at.ends_with(".git/modules") && at != below);
    if in_modules && below.ends_with("config") {
        return format!("{all}/**/.git/modules/**/config");
    }
    whole()
}

/// **`rules`, of one tool, without each that another of them holds already** (#11065): one written
/// twice, one on a path below another's, and one on a path that a glob among them matches or
/// matches a folder above. Read as Claude Code reads them, by gitignore's rules and in any case
/// (measured on 2.1.358: `its_tools_read_a_rule_as_purlis_counts_on` has it answer for the version
/// purlis supports). Only a rule on a whole path is ever left out for another, and only a glob of
/// `*` alone is counted on, so a path with a pattern character of its own stands by itself.
pub(super) fn each_held_once(rules: Vec<String>) -> Vec<String> {
    use std::collections::HashSet;
    // The path from the root a rule names, where it names one.
    let path_of = |rule: &str| -> Option<String> {
        let path = rule.split_once("(/")?.1.strip_suffix(')')?;
        path.starts_with('/').then(|| path.to_lowercase())
    };
    let special = |c: char| "?[]{}\\!".contains(c);
    let mut globs = ignore::gitignore::GitignoreBuilder::new("/");
    // It answers for every rule there is, or for none: the default has it mind case.
    let folds = globs.case_insensitive(true).is_ok();
    let mut paths: HashSet<String> = HashSet::new();
    for path in rules.iter().filter_map(|rule| path_of(rule)) {
        if path.contains(special) {
            continue;
        }
        if !path.contains('*') {
            paths.insert(path);
        } else if folds {
            // One it cannot read holds nothing here, so nothing is left out for it.
            let _ = globs.add_line(None, &path);
        }
    }
    let globs = globs.build().ok();
    let held_by_another = |path: &str| {
        let path = Path::new(path);
        path.ancestors()
            .skip(1)
            .any(|above| above.to_str().is_some_and(|above| paths.contains(above)))
            || globs
                .as_ref()
                .is_some_and(|it| it.matched_path_or_any_parents(path, false).is_ignore())
    };
    let mut written: HashSet<String> = HashSet::new();
    rules
        .into_iter()
        .filter(|rule| {
            let whole = path_of(rule).filter(|path| !path.contains('*') && !path.contains(special));
            written.insert(rule.clone()) && !whole.is_some_and(|path| held_by_another(&path))
        })
        .collect()
}

/// For a branch folder's git folder, `<…>/.worktrees/<repo>/<piece>/.git` as one of
/// [`names_for`]'s spellings, its `.worktrees` folder and the name `.git` is spelled by there;
/// `None` for any other path. A spelling that matches either case (`.[gG][iI][tT]`) is read as
/// the name it matches; [`names_for`] writes none today, and a pin spelled with a pattern
/// character refuses the chat's start before this runs.
fn worktrees_folder_of(name: &Path) -> Option<(std::path::PathBuf, String)> {
    let plain = |part: &std::ffi::OsStr| -> Option<String> {
        let part = part.to_str()?;
        let mut out = String::new();
        let mut chars = part.chars();
        while let Some(c) = chars.next() {
            if c == '[' {
                let either: String = chars.by_ref().take_while(|&c| c != ']').collect();
                out.push(either.chars().next()?.to_ascii_lowercase());
            } else {
                out.push(c);
            }
        }
        Some(out)
    };
    let git = name.file_name()?;
    if plain(git)? != ".git" {
        return None;
    }
    let folder = name.parent()?.parent()?.parent()?;
    (plain(folder.file_name()?)? == ".worktrees")
        .then(|| (folder.to_path_buf(), git.to_str().map(str::to_owned)))
        .and_then(|(folder, git)| Some((folder, git?)))
}

/// The names [`names_of`] writes a rule on `path` under: as written, as the kernel names it,
/// the link itself where its last part is one, and as spelled through each link on the way to
/// it. Claude Code pins every folder above a denied path as it is spelled, so the spellings
/// through each link are what keep each link above it, and the folder that link is in, where
/// they are: replaced by a link pointing elsewhere, the path would no longer lead to what is
/// denied.
fn names_for(path: &Path) -> Vec<std::path::PathBuf> {
    let mut names = vec![path.to_path_buf()];
    for name in super::seatbelt::held_names(path)
        .into_iter()
        .chain(super::seatbelt::spelled_through_links(path))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let twins: Vec<_> = names
        .iter()
        .filter_map(|it| super::firmlink_twin(it))
        .collect();
    for twin in twins {
        if !names.contains(&twin) {
            names.push(twin);
        }
    }
    names
}

/// **Whether an administrator's Claude Code settings turn local binding on** (#1699): with
/// `sandbox.network.allowLocalBinding` on, a Claude Code chat's commands may connect to every
/// loopback port, every local service among them, and purlis's `false` does not outrank an
/// administrator's settings. Said in doctor, never changed: the setting is theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalBinding {
    /// No managed file turns it on, or one turns it off.
    Off,
    /// This managed file turns it on.
    On(PathBuf),
    /// This managed file is there and could not be read, so purlis cannot tell.
    Unread { file: PathBuf, why: String },
}

/// [`LocalBinding`] in this machine's managed Claude Code settings: the policy file and its
/// drop-ins, read as the status line's claim reads them ([`crate::footerclaim`]).
pub fn administrators_local_binding() -> LocalBinding {
    local_binding_in(&crate::footerclaim::managed())
}

/// How big a managed settings file may be before purlis stops reading it.
const MANAGED_AT_MOST: u64 = 1_048_576;

/// [`LocalBinding`] in `files`, in the order Claude Code combines them. A `false` in force wins,
/// as in Claude Code's merge; a file that is not there says nothing.
pub fn local_binding_in(files: &[PathBuf]) -> LocalBinding {
    let mut on = None;
    for file in files {
        match managed_local_binding(file) {
            Ok(None) => {}
            Ok(Some(false)) => return LocalBinding::Off,
            Ok(Some(true)) => {
                on.get_or_insert_with(|| file.clone());
            }
            Err(why) => {
                return LocalBinding::Unread {
                    file: file.clone(),
                    why,
                };
            }
        }
    }
    on.map_or(LocalBinding::Off, LocalBinding::On)
}

/// What `file` sets `allowLocalBinding` to, if anything, or why it could not be read.
fn managed_local_binding(file: &Path) -> Result<Option<bool>, String> {
    let found = match std::fs::metadata(file) {
        Ok(found) => found,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !found.is_file() {
        return Err("it is not a file".to_owned());
    }
    if found.len() > MANAGED_AT_MOST {
        return Err(format!(
            "it is {} bytes, which purlis will not read",
            found.len()
        ));
    }
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let doc: Value =
        serde_json::from_str(&text).map_err(|e| format!("it is not JSON purlis can read: {e}"))?;
    Ok(doc
        .pointer("/sandbox/network/allowLocalBinding")
        .and_then(Value::as_bool))
}
