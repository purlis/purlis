// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Charter's own compiled sandbox on macOS: the Seatbelt profile a whole harness runs inside
//! (ADR 0067 §2), and the one a profile's program answers `--version` inside (D-88k).
//!
//! One profile for every harness charter wraps (opencode and Codex): what a chat may write, the
//! denial classes after it, and what each harness keeps for itself ([`Own`]). Seatbelt takes
//! the last rule that matches, so every denial comes after every grant.
//!
//! **One sandbox per process.** Seatbelt refuses a second profile inside one charter applied
//! (measured on macOS 26.2: `sandbox_apply: Operation not permitted` under any profile that
//! denies anything), so a harness whose own sandbox is applied through Seatbelt cannot keep it
//! on inside this one.

use purlis_terminal::session::OWN_TERMINAL;
use std::path::{Path, PathBuf};

use super::{Access, Denial, PLANTED, Reach, real};

/// What the system starts a program with, and the refusal of a start longer than that: the
/// terminal's, which refuses a chat's start the same way (#1425, #1995).
pub use purlis_terminal::exec::{Exec, TOO_LONG, exec_size, fits_exec};

/// Why a profile could not be written: a path holding a control character, which a rule could
/// not state exactly.
pub const CONTROL: &str = "purlis cannot write a sandbox profile for a path holding a control \
                           character";

/// Why a profile could not be handed over: longer than [`MOST_PROFILE`].
pub const TOO_LARGE: &str = "purlis cannot hand the sandbox a profile this long: the project's \
                             configs name more paths than one chat's sandbox can hold";

/// What a person can do about a refusal `why` of [`profile`] or [`fits_exec`], where there is
/// something. `opt_out` is whether they may start the chat without the sandbox: where an
/// administrator's policy forbids it, the way out does not name it.
pub(crate) fn way_out(why: &str, opt_out: bool) -> Option<&'static str> {
    if why == TOO_LONG {
        // The sandbox is not what is too long, so leaving it off is no way on.
        return Some(purlis_terminal::exec::TOO_LONG_WAY_OUT);
    }
    if why == super::wrapper::NO_PURLIS {
        return Some("Restart purlis, then start the chat again.");
    }
    (why == TOO_LARGE).then_some(if opt_out {
        "Have the configs name fewer scripts, or start this chat without the sandbox from the \
         new-chat picker."
    } else {
        "Have the configs name fewer scripts."
    })
}

/// The refusal of a chat whose profile could not be written for `why`: after `lead`, what
/// happened, then the way out where there is one (#1418). `opt_out` is whether the person may
/// start the chat without the sandbox ([`super::At::no_opt_out`] says where policy forbids
/// it): where they may not, the refusal names no opt-out (#1423), and [`super::Applied::line`]
/// ends it with the policy and who set it.
pub fn not_started(lead: &str, why: &str, opt_out: bool) -> String {
    match way_out(why, opt_out) {
        Some(then) => format!("{lead} {why}, so nothing was started. {then}"),
        None => format!("{lead} {why}, so nothing was started."),
    }
}

/// The longest profile a wrap hands `sandbox-exec` (#1418). It goes in argv (`-p`), which
/// holds 1 MiB on macOS with the environment in it: one config at [`super::planted::MOST_NAMED`]
/// writes about 300 KB, so two fit, and a quarter is left for the environment and the
/// harness's own words. A longer one is refused by [`TOO_LARGE`], not left to fail the start
/// with `E2BIG`. The profile with the rest of the start, the first message and the whole
/// environment among it, is measured by [`fits_exec`] (#1425).
pub const MOST_PROFILE: usize = 768 * 1024;

/// What a harness charter wraps keeps for itself, beside the chat's own directory and temp
/// directory: each grant is only what a turn of that harness writes (rulings V73 and V73a).
#[derive(Debug, Clone, Default)]
pub struct Own {
    /// The harness's own directories. A chat whose directory holds one, or is inside one, is
    /// not wrapped: its directory's grant would be a grant on what a later harness loads.
    pub dirs: Vec<PathBuf>,
    /// Why such a chat is not wrapped, as one clause.
    pub overlap: &'static str,
    /// Filters, in the `file-write*` allow, for what a turn writes.
    pub allow: Vec<String>,
    /// Directories it writes into, which get the later-code names denied at any depth too.
    pub roots: Vec<PathBuf>,
    /// Folders in [`Self::roots`], or below one, where the later-code names may be written: where
    /// cargo and npm unpack ([`super::caches::UNPACKED`]).
    pub unpacked: Vec<PathBuf>,
    /// Whether the later-code names a package may ship ([`super::Planted::is_shipped`]) may be
    /// written in a `node_modules`, at any depth (#10344). On Linux alone, where the wrap keeps a
    /// folder from being moved out of one whole ([`packages_on`]).
    pub packages: bool,
    /// The projects whose own names are held whatever is above them: one that lies below a
    /// `node_modules` itself is no package in it.
    pub projects: Vec<PathBuf>,
    /// Whole rules, after every denial class.
    pub deny: Vec<String>,
    /// Whole rules last of all: a read given back inside a folder denied above.
    pub after: Vec<String>,
    /// At the floor, the held folders a person let this chat write ([`floor_planted_rules_but`]).
    pub lifted: Vec<PathBuf>,
    /// The sockets this chat serves on ([`served`]), each by its exact path: the one thing the
    /// held socket names ([`held_socket_names_unwritten`]) do not match, whatever order the rules
    /// come in.
    pub serving: Vec<PathBuf>,
}

/// `text` as an SBPL string, or [`CONTROL`].
pub fn string(text: &str) -> Result<String, &'static str> {
    if text.chars().any(char::is_control) {
        return Err(CONTROL);
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// `path` as the kernel names it, as an SBPL string.
pub fn quote(path: &Path) -> Result<String, &'static str> {
    string(&real(path).display().to_string())
}

/// `path` under every name the kernel may give it, each as an SBPL string: as it resolves, and
/// across a macOS firmlink (`/Users` and `/System/Volumes/Data/Users`), which resolving leaves
/// as spelled (#1356).
pub fn kernel_strings(path: &Path) -> Result<Vec<String>, &'static str> {
    super::kernel_names(path)
        .iter()
        .map(|name| string(&name.display().to_string()))
        .collect()
}

/// `path` itself under every name the kernel may give it ([`super::kernel_names_itself`]), each
/// as an SBPL string: a link by its own name, never by what it points at.
pub fn kernel_strings_itself(path: &Path) -> Result<Vec<String>, &'static str> {
    super::kernel_names_itself(path)
        .iter()
        .map(|name| string(&name.display().to_string()))
        .collect()
}

/// The names a rule on `path` is written under: as the kernel names it, and, where its last part
/// is a link, that link itself in the folder as the kernel names it. A rule on the target alone
/// would let the link be removed and a file made in its place (#1336).
pub fn held_names(path: &Path) -> Vec<PathBuf> {
    let resolved = real(path);
    let mut out = vec![resolved.clone()];
    if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
        let itself = real(folder).join(name);
        if itself != resolved {
            out.push(itself);
        }
    }
    out
}

/// **The links on the way to `path`, each by its own name, with every folder above each**: a folder
/// above it, or above what one of those points at, that is a link, and `path` itself where it is
/// one. A rule resolved through a link holds what it points at and not the link, which could be
/// replaced by one pointing elsewhere (measured), so that `path` no longer leads to what is denied;
/// and a folder above the link could be moved away whole, with another put in its place.
fn links_on_the_way(path: &Path) -> Vec<PathBuf> {
    let mut held: Vec<PathBuf> = Vec::new();
    for (link, _) in hops(path) {
        for name in link.ancestors().filter(|name| name.parent().is_some()) {
            if !held.iter().any(|one| one == name) {
                held.push(name.to_path_buf());
            }
        }
    }
    held
}

/// **`path` as spelled through each link on the way to it** ([`links_on_the_way`]): where a
/// folder above it is a link, `path` with that folder replaced by what it points at, and so on
/// for each link found on the way. A sandbox that holds every folder above a denied path, as
/// Claude Code's does, holds each link and the folder it is in only when the path is denied
/// under each of these too.
pub(crate) fn spelled_through_links(path: &Path) -> Vec<PathBuf> {
    hops(path).into_iter().map(|(_, spelled)| spelled).collect()
}

/// Each link on the way to `path` by its own name, with `path` spelled through what it points at.
fn hops(path: &Path) -> Vec<(PathBuf, PathBuf)> {
    /// More than the kernel follows, so a loop of links ends here too.
    const MOST: usize = 64;
    let joined = |to: &Path, rest: &Path| {
        if rest.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(rest)
        }
    };
    let mut hops: Vec<(PathBuf, PathBuf)> = Vec::new();
    // Each place to look at, with what is below it on the way to `path`.
    let mut looking = vec![(path.to_path_buf(), PathBuf::new())];
    while let Some((next, rest)) = looking.pop() {
        for above in next.ancestors() {
            if hops.len() >= MOST {
                return hops;
            }
            let (Some(folder), Ok(to)) = (above.parent(), std::fs::read_link(above)) else {
                continue;
            };
            if !hops.iter().any(|(link, _)| link == above) {
                let through = folder.join(to);
                let below = joined(next.strip_prefix(above).unwrap_or(Path::new("")), &rest);
                hops.push((above.to_path_buf(), joined(&through, &below)));
                looking.push((through, below));
            }
        }
    }
    hops
}

/// The rules that deny `denial`: under each name it is held by, as itself and as its target
/// (#1336), each also across a firmlink (#1356). Everything below the name, or the entry alone
/// for one held as itself, which is then never written as an entry: never created, renamed,
/// moved or removed (#2752). One held under every spelling is a regular expression with each
/// letter in either case, so a folder not there yet and made under another spelling of its name
/// is held too (#2752).
pub fn denial_rules(denial: &Denial) -> Result<Vec<String>, &'static str> {
    // And no second name made for what it holds ([`LINK`]).
    let what = match (denial.reach, denial.access) {
        (Reach::Itself, _) | (Reach::AndBelow, Access::Write) => "file-write* file-link",
        (Reach::AndBelow, Access::ReadWrite) => "file-read* file-write* file-link",
    };
    if let Some(rules) = pattern_rules(denial, what)? {
        return Ok(rules);
    }
    let mut rules = Vec::new();
    for name in names_held(&denial.path) {
        let spelled = name.display().to_string();
        let filter = match (denial.any_case, denial.reach) {
            (false, Reach::AndBelow) => format!("(subpath {})", string(&spelled)?),
            (false, Reach::Itself) => format!("(literal {})", string(&spelled)?),
            (true, reach) => {
                let tail = match reach {
                    Reach::AndBelow => "(/.*)?$",
                    Reach::Itself => "$",
                };
                let regex = format!("^{}{tail}", either_case(&escaped(&spelled)));
                format!("(regex {})", string(&regex)?)
            }
        };
        rules.push(format!("(deny {what} {filter})"));
    }
    // The SSH folder is denied whole, so a key made in it later by any name is held, and what in
    // it holds no secret is read again: `config`, `known_hosts*` and a public key (the review of
    // #7008). Read alone, never written, under each name the folder is held by.
    if super::is_the_ssh_folder(denial) {
        for name in names_held(&denial.path) {
            let spelled = name.display().to_string();
            for open in super::SSH_OPEN {
                rules.push(format!(
                    "(allow file-read* (literal {}))",
                    string(&format!("{spelled}/{open}"))?
                ));
            }
            rules.push(format!(
                "(allow file-read* (regex {}))",
                string(&format!(
                    "^{}/[^/]+{}$",
                    escaped(&spelled),
                    escaped(super::SSH_PUBLIC)
                ))?
            ));
        }
    }
    Ok(rules)
}

/// Every name `path` is held by: as written and as its target, each across a firmlink.
fn names_held(path: &Path) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = Vec::new();
    for held in held_names(path) {
        for name in super::both_firmlink_names(held) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The rules that deny `denial` where its path holds a [`super::ANY_NAME`] part (SK-9): what is
/// above the first such part as the kernel names it and across a firmlink, each such part one
/// name, and the rest as written. `None` for a path with no such part.
fn pattern_rules(denial: &Denial, what: &str) -> Result<Option<Vec<String>>, &'static str> {
    let parts: Vec<String> = denial
        .path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let Some(first) = parts.iter().position(|part| part == super::ANY_NAME) else {
        return Ok(None);
    };
    let above: PathBuf = parts[..first].iter().collect();
    let below = parts[first..]
        .iter()
        .map(|part| {
            if part == super::ANY_NAME {
                "[^/]+".to_owned()
            } else {
                escaped(part)
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    let tail = match denial.reach {
        Reach::AndBelow => "(/.*)?$",
        Reach::Itself => "$",
    };
    let mut rules: Vec<String> = Vec::new();
    for name in super::both_firmlink_names(real(&above)) {
        let prefix = escaped(&name.display().to_string());
        let rule = format!(
            "(deny {what} (regex {}))",
            string(&format!("^{prefix}/{below}{tail}"))?
        );
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    Ok(Some(rules))
}

/// `text` with every regular-expression character escaped.
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.^$|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A regular expression for `below` and its contents under `dir`, both as the kernel names them.
pub fn under(dir: &Path, below: &str) -> String {
    format!("^{}/{below}", escaped(&real(dir).display().to_string()))
}

/// The rules that keep every [`PLANTED`] name, at any depth below `root` and under every spelling,
/// from being written.
pub fn planted_rules(root: &Path) -> Result<Vec<String>, &'static str> {
    planted_rules_but(root, &[], false)
}

/// Whether a chat on `os` writes, in a `node_modules`, the later-code names a package ships
/// ([`Own::packages`]): only where the wrap judges a move by both its ends.
pub fn packages_on(os: super::Os) -> bool {
    os == super::Os::Linux
}

/// The projects of `own` that lie below a `node_modules`, where a wider rule frees the names a
/// package ships ([`Own::projects`]). None where nothing is freed.
fn below_packages(own: &Own) -> Vec<PathBuf> {
    own.projects
        .iter()
        .filter(|_| own.packages)
        .map(|project| real(project))
        .filter(|project| project.iter().any(|part| part == NODE_MODULES))
        .collect()
}

/// Every `node_modules` below `root`, itself a regular expression's start (`^/w/`), and what is in
/// each. The folder itself is inside, so it is not renamed to another name with its packages in it.
fn in_node_modules(root: &str) -> String {
    format!("{root}(.*/)?{NODE_MODULES}(/.*)?$")
}

/// The folder npm, pnpm and yarn put a project's packages in.
pub(crate) const NODE_MODULES: &str = "node_modules";

/// **What keeps a held folder held whatever is made in it** (#10344): the rule that a
/// `node_modules` below one of the names in [`PLANTED`] frees nothing there. Without it,
/// `.vscode/node_modules/p/tasks.json` would be in a `node_modules`, so written. `root` as for
/// [`in_node_modules`]. A name a person lifted has a rule of its own, which its folder in `lifted`
/// is past. `but` is the folders where nothing is held, as [`planted_rules_but`] writes them.
fn held_above_node_modules(
    root: &str,
    but: &str,
    lifted: &[PathBuf],
) -> Result<Vec<String>, &'static str> {
    let regex = |names: &str| string(&format!("{root}(.*/)?({names})/(.*/)?node_modules(/.*)?$"));
    let mut names = Vec::new();
    let mut rules = Vec::new();
    for planted in PLANTED
        .iter()
        .filter(|planted| planted.is_shipped() && planted.reach == Reach::AndBelow)
    {
        let name = either_case(&planted_body(planted));
        match lifted_at(planted, lifted) {
            Some(folder) => rules.push(format!(
                "(deny file-write* file-link (require-all (regex {}) (require-not (subpath {}))))",
                regex(&name)?,
                string(&folder.to_string_lossy())?
            )),
            None => names.push(name),
        }
    }
    let held = regex(&names.join("|"))?;
    rules.push(if but.is_empty() {
        format!("(deny file-write* file-link (regex {held}))")
    } else {
        format!("(deny file-write* file-link (require-all (regex {held}){but}))")
    });
    Ok(rules)
}

/// The folder in `lifted` that `planted` names, if a person lifted one.
fn lifted_at<'a>(planted: &super::Planted, lifted: &'a [PathBuf]) -> Option<&'a PathBuf> {
    lifted
        .iter()
        .find(|folder| folder.ends_with(planted.path) && !planted.path.contains("**"))
}

/// `planted`'s path as a regular expression, `**` as any number of directories and `*` as any part
/// of a name.
fn planted_body(planted: &super::Planted) -> String {
    let mut body = String::new();
    let parts: Vec<&str> = planted.path.split('/').collect();
    for (at, part) in parts.iter().enumerate() {
        if *part == "**" {
            body.push_str("(.*/)?");
            continue;
        }
        let around: Vec<String> = part.split('*').map(escaped).collect();
        body.push_str(&around.join("[^/]*"));
        if at + 1 < parts.len() {
            body.push('/');
        }
    }
    body
}

/// [`planted_rules`], but every name may be written in each of `unpacked` that is `root` or below
/// it. A rule names each one it leaves out, though it then hold nothing: the Linux wrap reads from
/// it where no folder may be moved across
/// ([`may_move`](purlis_linux_sandbox::profile::Profile::may_move)). Each by its own
/// name, never where a link there points: a chat may write beside `registry/src`, and one it
/// swapped for a link to its project would otherwise free every name in the project at the next
/// start. With `packages`, the names a package ships may be written in a `node_modules` below
/// `root` too ([`Own::packages`]), and a `root` that lies below one is an edge ([`edge_of`]).
pub fn planted_rules_but(
    root: &Path,
    unpacked: &[PathBuf],
    packages: bool,
) -> Result<Vec<String>, &'static str> {
    let root = real(root);
    let unpacked: Vec<PathBuf> = unpacked
        .iter()
        .flat_map(|folder| super::kernel_names_itself(folder))
        .collect();
    let mut but = String::new();
    for folder in unpacked.iter().filter(|folder| folder.starts_with(&root)) {
        let folder = string(&folder.display().to_string())?;
        but.push_str(&format!(" (require-not (subpath {folder}))"));
    }
    let edge = if packages && root.iter().any(|part| part == NODE_MODULES) {
        edge_of(&root)?
    } else {
        Vec::new()
    };
    let root = format!("^{}/", escaped(&root.display().to_string()));
    let modules = if packages {
        format!(
            " (require-not (regex {}))",
            string(&in_node_modules(&root))?
        )
    } else {
        String::new()
    };
    let mut rules = Vec::new();
    if packages {
        let (shipped, of_git): (Vec<_>, Vec<_>) =
            PLANTED.iter().partition(|planted| planted.is_shipped());
        let names = |of: Vec<&super::Planted>| of.into_iter().map(planted_name).collect::<Vec<_>>();
        rules.push(held_together(&root, &names(of_git), &but)?);
        rules.push(held_together(
            &root,
            &names(shipped),
            &format!("{but}{modules}"),
        )?);
        rules.extend(held_above_node_modules(&root, &but, &[])?);
    } else {
        for planted in &PLANTED {
            rules.push(held_together(&root, &[planted_name(planted)], &but)?);
        }
    }
    rules.extend(edge);
    Ok(rules)
}

/// One rule that holds every one of `names`, a regular expression each, below `root` (as for
/// [`in_node_modules`]), but in the folders `but` takes out (each ` (require-not …)`). A rule for
/// each name would say `but` again in each: a chat of many folders then had a profile past
/// [`MOST_PROFILE`], and a move read `but` once a name (#10344).
fn held_together(root: &str, names: &[String], but: &str) -> Result<String, &'static str> {
    let names = match names {
        [name] => name.clone(),
        names => format!("({})", names.join("|")),
    };
    let names = string(&format!("{root}(.*/)?{names}$"))?;
    Ok(if but.is_empty() {
        format!("(deny file-write* file-link (regex {names}))")
    } else {
        format!("(deny file-write* file-link (require-all{but} (regex {names})))")
    })
}

/// `planted` as a regular expression, with what is below it where that is held too. Each letter
/// either case, as Claude Code's own rules hold the names: on a disk that compares names
/// case-folded, a name spelled another way is the same file.
fn planted_name(planted: &super::Planted) -> String {
    let below = match planted.reach {
        Reach::Itself => "",
        Reach::AndBelow => "(/.*)?",
    };
    format!("{}{below}", either_case(&planted_body(planted)))
}

/// **What keeps a folder from being moved into `folder`, or out of it** (#10344), where `folder`
/// lies below a `node_modules`: around it the names may be written, by a wider rule than its own,
/// and a folder filled there would bring them in. The rule refuses no write, since nothing is both
/// below `folder` and not: the Linux wrap reads from it where nothing may be moved across. Each
/// folder above it is held as an entry, so `folder` is never moved aside with one of them, filled
/// where its own rules no longer name it, and moved back.
fn edge_of(folder: &Path) -> Result<Vec<String>, &'static str> {
    let below = string(&format!("^{}/", escaped(&folder.display().to_string())))?;
    let name = string(&folder.display().to_string())?;
    let mut rules = vec![format!(
        "(deny file-write* file-link (require-all (regex {below}) (require-not (subpath {name}))))"
    )];
    for above in folder.ancestors().skip(1) {
        if above.parent().is_some() {
            let above = string(&above.display().to_string())?;
            rules.push(format!("(deny file-write* (literal {above}))"));
        }
    }
    Ok(rules)
}

/// **A file's second name** (`link(2)`, a hard link), which Seatbelt judges as its own operation
/// rather than as a write. Every rule here that keeps a path from being read or written also
/// denies it, so a file held is never given a name in a folder a chat may read and write; and
/// the full sandbox makes one only for a file in what the chat may write, as the Linux sandbox
/// judges a link as a write of the file it names. A tool's own links inside its own folders
/// (git's objects, cargo's `target`, a package cache) are made as ever.
const LINK: &str = "file-link";

/// The one lookup the certificate check needs (#1337): Go programs on macOS, `gh` among them,
/// verify a host's certificate by asking the `trustd` agent, and fail every TLS connection
/// without it. The same rule Claude Code's `enableWeakerNetworkIsolation` adds to its profile.
/// The agent fetches the addresses a certificate names, past the egress proxy: a residual the
/// operator accepted (R1, 2026-10-13). On unless the project's `certificate-checks` is `false`
/// or policy locks it ([`super::CertificateChecks`]).
pub const TRUST: &str = "(allow mach-lookup (global-name \"com.apple.trustd.agent\"))";

/// `own`, widened by what the project's sandbox widens ([`super::Widened`]): its package caches
/// (D-1337-6), each tool's folder written whole, inside each of cargo's bare repositories and
/// never an entry itself, and cargo's few files; each folder purlis made pinned as an entry, so
/// it is never removed, renamed or swapped for a link; the later-code names denied at any
/// depth of each, as in every folder a chat writes, but where cargo and npm unpack
/// ([`super::caches::UNPACKED`]), and a bare repository's `config` and
/// `hooks` never written. And the certificate check, unless the project or policy turned it off
/// (D-1337-7, R1).
pub fn widen(own: &mut Own, widened: &super::Widened) -> Result<(), &'static str> {
    own.lifted.extend(widened.lifted.iter().cloned());
    if let Some(caches) = &widened.caches {
        for tree in &caches.trees {
            own.allow.push(format!("(subpath {})", quote(tree)?));
            own.roots.push(tree.clone());
        }
        own.unpacked.extend(caches.unpacked.iter().cloned());
        for bare in &caches.bare {
            own.allow
                .push(format!("(regex {})", string(&under(bare, "[^/]+/.+$"))?));
            own.roots.push(bare.clone());
            own.deny.push(format!(
                "(deny file-write* file-link (regex {}))",
                string(&under(
                    bare,
                    &format!("[^/]+/({})(/.*)?$", super::caches::BARE_RUN.join("|"))
                ))?
            ));
        }
        for file in &caches.files {
            own.allow.push(format!("(literal {})", quote(file)?));
        }
        for folder in caches.folders() {
            own.deny
                .push(format!("(deny file-write* (literal {}))", quote(&folder)?));
        }
    }
    if widened.trust {
        own.after.push(TRUST.to_owned());
    }
    own.after
        .extend(own_terminal_only_rules(widened.own_terminal_only));
    // What a person allowed this chat (D-sock-1): each socket by the path the kernel names it
    // by, connect only, and each service by its whole name, never a prefix.
    for socket in &widened.sockets {
        own.after.push(format!(
            "(allow network-outbound (remote unix-socket (path-literal {})))",
            string(&socket.display().to_string())?
        ));
    }
    // This chat's forge route's one socket (ADR 0128 D3a), given back after the denial of the
    // folder every run's route is made in: read, written and connected to by its exact path, so
    // no other run's socket in that folder is.
    if let Some(socket) = &widened.forge_socket {
        for name in kernel_strings_itself(socket)? {
            own.after
                .push(format!("(allow file-read* file-write* (literal {name}))"));
            own.after.push(format!(
                "(allow network-outbound (remote unix-socket (path-literal {name})))"
            ));
        }
    }
    for service in &widened.services {
        own.after.push(format!(
            "(allow mach-lookup (global-name {}))",
            string(service)?
        ));
    }
    // Each service on this Mac a person allowed this chat (qw384): connect to that one loopback
    // port, which a Go client reaches directly, never through the proxy.
    // A port given for a listen grant alone is connected to only once its door opens
    // ([`served`]).
    for port in widened
        .ports
        .iter()
        .filter(|port| !widened.listen_only.contains(port))
    {
        own.after.push(super::localport::seatbelt_rule(*port));
    }
    // The `ports` family off (the Q308 follow-up, item 5): every local socket and every port of
    // this Mac's loopback, after the floor's and the full profile's holds of them, so it wins;
    // then purlis's own ports as the chat was compiled, held still.
    if let Some(own_ports) = &widened.every_local {
        own.after.extend(EVERY_LOCAL.lines().map(str::to_owned));
        own.after.extend(every_local_held());
        // …and the folder every run's forge route is made in (ADR 0128 D3a): every run's
        // `proxy.sock` is in it, and `EVERY_LOCAL` would reach them all. It is held after it, then
        // this chat's own socket is given back, so a chat with `ports` off reaches its own proxy
        // and no other run's.
        if let Some(root) = &widened.forge_root {
            for name in super::kernel_names_itself(root) {
                let regex: String = name
                    .display()
                    .to_string()
                    .chars()
                    .map(regex_escaped)
                    .collect();
                own.after.push(format!(
                    "(deny network-outbound (remote unix-socket (path-regex #\"^{regex}/\")))"
                ));
            }
            if let Some(socket) = &widened.forge_socket {
                for name in kernel_strings_itself(socket)? {
                    own.after.push(format!(
                        "(allow network-outbound (remote unix-socket (path-literal {name})))"
                    ));
                }
            }
        }
        for port in own_ports {
            own.after.push(format!(
                "(deny network-outbound (remote ip \"localhost:{port}\"))"
            ));
        }
    }
    Ok(())
}

/// What the `ports` family off lets a chat connect to ([`super::Widened::every_local`]): every
/// local socket and every port of this Mac's loopback, which [`FLOOR_HELD`] and the full
/// profile otherwise hold, but purlis's own ([`every_local_held`]).
pub const EVERY_LOCAL: &str = "(allow network-outbound (remote unix-socket))
(allow network-outbound (remote ip \"localhost:*\"))
";

/// **The local sockets the `ports` family off still holds** (the review of #7105): purlis's own,
/// each by where or what it is, in any case. Every project's state folder (`.purlis`, `.charter`:
/// its hook socket and what it keeps beside it, every plane's and every vault's), every hook
/// socket, the window's slots socket (`slots.sock`) and the session host's and its window's
/// (`purlisd*.sock`), the crash companion's (`purlis-crash-*.sock`) and the app's
/// single-instance socket (`/tmp/dev_purlis_app*_si.sock`, Tauri's), wherever they were made,
/// every chat's server sockets (`purlis-serve`) and the forwards to a pool's engine
/// (`engine-links`). Another program's socket, a container engine's among them (ruling Q328:
/// only under a `ports = "off"` the person pressed), is reached. The chat's own hook socket is
/// given back after them ([`hook_socket_again`]).
pub fn every_local_held() -> Vec<String> {
    let [state_folders, names, folders] = socket_name_regexes();
    [&state_folders, &names, &folders]
        .into_iter()
        .map(|regex| {
            format!("(deny network-outbound (remote unix-socket (path-regex #\"{regex}\")))")
        })
        .collect()
}

/// The regexes of the sockets purlis makes, by name or by folder: its projects' state folders,
/// its sockets' names and the folders holding them, in any case.
fn socket_name_regexes() -> [String; 3] {
    let state = crate::names::STATE_DIR
        .spellings()
        .map(|name| folded(name.trim_start_matches('.')))
        .collect::<Vec<_>>()
        .join("|");
    // Tauri's single-instance socket on macOS is `/tmp/<identifier>_si.sock` with every `.`
    // and `-` of the identifier made `_` (`dev_purlis_app_si.sock`); a scenario build's
    // (`dev_purlis_app_e2e_si.sock`) begins with the app's.
    let app = crate::names::BUNDLE_ID
        .spellings()
        .map(|id| folded(&crate::names::single_instance_stem(id)))
        .collect::<Vec<_>>()
        .join("|");
    [
        format!("/\\.({state})/"),
        format!(
            "/({}|{}|{}[^/]*|{}[^/]*|({app})[^/]*{})\\.{}$",
            folded("hooks"),
            folded(crate::hookwire::serve::SLOTS_SOCKET.trim_end_matches(".sock")),
            folded("purlisd"),
            folded("purlis-crash-"),
            folded("_si"),
            folded("sock")
        ),
        format!(
            "/({}|{})/",
            folded(super::door::FOLDER),
            folded(crate::sshroute::DIR)
        ),
    ]
}

/// **The names of purlis's sockets and the folders that hold them, never written or linked, at
/// every floor** (round 5 of #7105), whatever `ports` says: held by name, so never moved or hard
/// linked to a name nothing holds. The floor leaves `/tmp` and the session host's folder
/// writable, where a chat would `mv` or `ln` a socket while ports are enforced, and connect to
/// the new name once a person presses `ports = "off"`. Every project's state folder is held from
/// being written already ([`every_project_rules`]); a chat's own server socket is given back
/// after these ([`served`]). It also stops a chat creating any file named `hooks.sock`,
/// `slots.sock` or `purlisd*.sock` anywhere (`docs/policy.md`).
pub fn held_socket_names_unwritten() -> Vec<String> {
    held_socket_names_unwritten_but(&[]).unwrap_or_default()
}

/// [`held_socket_names_unwritten`] but for `serving`, a chat's own server sockets (round 7 of
/// #7105): each excluded from the deny by its exact literal path, so they are made whatever
/// order the rules come in. The folder itself and every other name stay held. An empty `serving`
/// gives the deny unchanged.
pub fn held_socket_names_unwritten_but(serving: &[PathBuf]) -> Result<Vec<String>, &'static str> {
    let [_, names, folders] = socket_name_regexes();
    // And each of those folders itself, so it is never moved whole with its sockets inside.
    let folders_and_themselves = format!("{}(/|$)", folders.trim_end_matches('/'));
    let mut except = String::new();
    for socket in serving {
        except.push_str(&format!(
            " (require-not (literal {}))",
            string(&socket.display().to_string())?
        ));
    }
    Ok([names, folders_and_themselves]
        .iter()
        .map(|regex| {
            if except.is_empty() {
                format!("(deny file-write* file-link (regex #\"{regex}\"))")
            } else {
                format!("(deny file-write* file-link (require-all (regex #\"{regex}\"){except}))")
            }
        })
        .collect())
}

/// **The same held names as globs, for a harness whose own sandbox holds paths by glob** (round
/// 6 of #7105: Claude Code, which no wrap covers on macOS): `(names, folders)`, as
/// [`held_socket_names_unwritten`] holds them by regex. A name is a glob of a file name, a
/// folder is a folder's name; the caller writes each at any depth and in either case.
pub fn held_socket_globs() -> (Vec<String>, Vec<String>) {
    let hooks = "hooks.sock".to_owned();
    let slots = crate::hookwire::serve::SLOTS_SOCKET.to_owned();
    let mut names = vec![
        hooks,
        slots,
        "purlisd*.sock".to_owned(),
        "purlis-crash-*.sock".to_owned(),
    ];
    for id in crate::names::BUNDLE_ID.spellings() {
        let glob = format!("{}*_si.sock", crate::names::single_instance_stem(id));
        if !names.contains(&glob) {
            names.push(glob);
        }
    }
    let folders = vec![
        super::door::FOLDER.to_owned(),
        crate::sshroute::DIR.to_owned(),
    ];
    (names, folders)
}

/// `word` as a regex that matches it in any case: macOS's volumes fold names, so the kernel may
/// name a socket by any case it was reached by.
fn folded(word: &str) -> String {
    word.chars()
        .map(|one| {
            let (lower, upper) = (one.to_ascii_lowercase(), one.to_ascii_uppercase());
            if lower == upper {
                regex_escaped(one)
            } else {
                format!("[{lower}{upper}]")
            }
        })
        .collect()
}

/// `one` escaped for a regex.
fn regex_escaped(one: char) -> String {
    if "\\.^$*+?()[]{}|".contains(one) {
        format!("\\{one}")
    } else {
        one.to_string()
    }
}

/// **The chat's own hook socket, given back after what `own` holds** ([`every_local_held`] holds
/// every hook socket, so a chat whose project turns `ports` off still reaches its own). Nothing
/// where `own` lifts no local socket.
fn hook_socket_again(own: &Own, hook_socket: Option<&Path>) -> Result<Vec<String>, &'static str> {
    let lifted = own
        .after
        .iter()
        .any(|rule| EVERY_LOCAL.lines().next() == Some(rule.as_str()));
    match hook_socket {
        Some(socket) if lifted => Ok(vec![format!(
            "(allow network-outbound (remote unix-socket (path-literal {})))",
            quote(socket)?
        )]),
        _ => Ok(Vec::new()),
    }
}

/// Lets a wrapped chat serve on each of `ports` (#2019): on its own socket for each in `folder`,
/// the folder purlis made for the chat, behind the door on that port
/// ([`super::localport::serve_rules`]). The chat reaches the door on each as a service on this
/// Mac: a port given for a listen grant alone is connected to here, where its door opened, and
/// never in [`widen`].
pub fn served(own: &mut Own, folder: &Path, ports: &[u16]) -> Result<(), &'static str> {
    for port in ports {
        let socket = super::localport::serve_socket(folder, *port);
        own.after.extend(super::localport::serve_rules(&socket)?);
        own.serving.push(socket);
        own.after.push(super::localport::seatbelt_rule(*port));
    }
    Ok(())
}

/// **Gives a chat back its own read-here folder `folder`** (#9961,
/// [`crate::secrets::readherespool`]), after every denial, the whole read-here spool's among them
/// (`sandbox::kept_by_purlis`): to read what is in it, make a plain file in it and write that
/// file, under each name the kernel may give it. Never a folder, a link or a pipe in it, and never
/// to remove, rename or change the mode of what is there, so a line once written stays for the
/// app to read; Seatbelt cannot tell an append from a write, so a chat may still rewrite a line of
/// its own, which only ever spoils its own claim. The one path this gives, and nothing else.
pub fn spooling_reads_here(own: &mut Own, folder: &Path) -> Result<(), &'static str> {
    for name in kernel_strings(folder)? {
        own.after.push(format!(
            "(allow file-read* file-write-data (subpath {name}))"
        ));
        own.after.push(format!(
            "(allow file-write-create (require-all (vnode-type REGULAR-FILE) (subpath {name})))"
        ));
    }
    Ok(())
}

/// Lets a wrapped chat write each of `folders`, a person's grants (#1342): each in the
/// `file-write*` allow, and each a root the later-code names are denied at any depth in. Every
/// denial class follows them in the profile, so a class still wins inside one.
pub fn granted(own: &mut Own, folders: &[PathBuf]) -> Result<(), &'static str> {
    for folder in folders {
        // As judged, already the kernel's spelling (D-1342-12): never resolved again, so a
        // folder swapped for a link since is not followed to where it now points.
        own.allow.push(format!(
            "(subpath {})",
            string(&folder.display().to_string())?
        ));
        own.roots.push(folder.clone());
        // And every project manifest at any depth of it (D-T55-4): #1336 holds them by path
        // only in the chat's own folders, which a granted folder is not.
        let names = super::MANIFESTS
            .iter()
            .map(|name| escaped(name))
            .collect::<Vec<_>>()
            .join("|");
        let regex = format!(
            "^{}/(.*/)?({names})$",
            escaped(&folder.display().to_string())
        );
        own.deny.push(format!(
            "(deny file-write* file-link (regex {}))",
            string(&regex)?
        ));
    }
    Ok(())
}

/// The keychain files of the home `home`, denied with the vaults class: no lookup of the
/// security service is allowed either, so a wrap holds a keyring vault ([`BASE`]).
pub fn keychains(home: Option<&Path>) -> Option<Denial> {
    home.map(|home| Denial {
        class: super::Class::Vaults,
        path: home.join("Library/Keychains"),
        access: Access::ReadWrite,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    })
}

/// The Seatbelt profile for a chat in `cwd`, with its own temp directory `tmp`, denied
/// `denied`, keeping `own` for its harness, reaching the network through its own proxy's
/// `proxy_ports` alone (#1664: HTTP and SOCKS5, so never another chat's) and reporting on
/// `hook_socket`.
pub fn profile(
    denied: &[Denial],
    own: &Own,
    cwd: &Path,
    tmp: &Path,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
) -> Result<String, &'static str> {
    let mut out = String::from(BASE);
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    for port in proxy_ports {
        line(format!(
            "(allow network-outbound (remote ip \"localhost:{port}\"))"
        ));
    }
    if let Some(socket) = hook_socket {
        line(format!(
            "(allow network-outbound (remote unix-socket (path-literal {})))",
            quote(socket)?
        ));
    }

    // The socket's folder is held unwritten, as Claude Code's settings hold it (#1408), and as
    // every denial is: by both names, across a firmlink, its folders above pinned.
    let mut held: Vec<Denial> = denied.to_vec();
    if let Some(folder) = hook_socket.and_then(Path::parent) {
        held.push(Denial {
            class: super::Class::Integrity,
            path: folder.to_path_buf(),
            access: Access::Write,
            named: None,
            reach: Reach::AndBelow,
            any_case: false,
        });
    }
    let denied = held.as_slice();

    let cwd_real = real(cwd);
    for dir in &own.dirs {
        let dir = real(dir);
        if dir.starts_with(&cwd_real) || cwd_real.starts_with(&dir) {
            return Err(own.overlap);
        }
    }

    // What the chat may write.
    let mut allow = vec![
        format!("(subpath {})", quote(cwd)?),
        format!("(subpath {})", quote(tmp)?),
    ];
    allow.extend(own.allow.iter().cloned());
    // A second name only for a file in what it may write ([`LINK`]).
    line(format!("(deny {LINK})"));
    line(format!("(allow {LINK}"));
    for rule in &allow {
        line(format!("  {rule}"));
    }
    line(")".to_owned());
    line("(allow file-write*".to_owned());
    for rule in &allow {
        line(format!("  {rule}"));
    }
    out.push_str(DEVICES);
    out.push_str(")\n");
    out.push_str(&terminal_rules());

    // What it may never write, after what it may: Seatbelt takes the last rule that matches.
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    // Each under every name the kernel may give it: as it resolves, and across a macOS
    // firmlink (`/Users` and `/System/Volumes/Data/Users`), which resolving leaves as spelled
    // (#1356).
    for denial in denied {
        for rule in denial_rules(denial)? {
            line(rule);
        }
    }
    // Each directory between the chat's own and a denied path, as an entry only, so it is never
    // moved away with the denied path in it, nor replaced (measured: a plane-root chat could
    // otherwise move `.charter` aside and write `.charter/app` under its new name).
    let mut pinned = std::collections::BTreeSet::new();
    let mut pin = |names: Vec<String>, line: &mut dyn FnMut(String)| -> Result<(), &'static str> {
        if pinned.insert(names.first().cloned()) {
            for name in names {
                line(format!("(deny file-write* (literal {name}))"));
            }
        }
        Ok(())
    };
    // The chat's own directory and its temp directory too, as entries: moved whole into the
    // other, every path rule under the one moved would no longer match (measured).
    for root in [&cwd_real, &real(tmp)] {
        pin(kernel_strings(root)?, &mut line)?;
    }
    // Between a name of a directory the chat may write (its own, and each folder granted to
    // it) and the same side's name of the denied path; and a granted folder holding a denied
    // path itself, which could otherwise be moved whole into the chat's own.
    let cwd_names = super::kernel_names(&cwd_real);
    let granted_names: Vec<PathBuf> = own
        .roots
        .iter()
        .flat_map(|root| super::kernel_names(root))
        .collect();
    for denial in denied {
        for link in links_on_the_way(&denial.path) {
            pin(kernel_strings_itself(&link)?, &mut line)?;
        }
        for path in super::kernel_names(&denial.path) {
            for cwd_name in &cwd_names {
                for ancestor in super::ancestors_within(&path, cwd_name) {
                    pin(kernel_strings(&ancestor)?, &mut line)?;
                }
            }
            for granted in &granted_names {
                if path != *granted && path.starts_with(granted) {
                    pin(kernel_strings(granted)?, &mut line)?;
                    for ancestor in super::ancestors_within(&path, granted) {
                        pin(kernel_strings(&ancestor)?, &mut line)?;
                    }
                }
            }
        }
    }
    // On every directory the chat may write, so a protected name made in one cannot be moved
    // into another with its parent. But where cargo and npm unpack what ships such names
    // (#10320, #10344): from there the Linux wrap moves no folder out.
    let mut roots = vec![cwd.to_path_buf(), tmp.to_path_buf()];
    roots.extend(own.roots.iter().cloned());
    // A project below a `node_modules` in one of these is no package in it (#10344).
    let written: Vec<PathBuf> = roots.iter().map(|root| real(root)).collect();
    for project in below_packages(own) {
        if !written.contains(&project) && written.iter().any(|root| project.starts_with(root)) {
            for rule in planted_rules_but(&project, &own.unpacked, own.packages)? {
                line(rule);
            }
        }
    }
    for root in &roots {
        for rule in planted_rules_but(root, &own.unpacked, own.packages)? {
            line(rule);
        }
        // No directory made under `.git/modules`, so a submodule's git directory, config and
        // hooks inside, is never moved in whole.
        line(format!(
            "(deny file-write-create (require-all (vnode-type DIRECTORY) (regex {})))",
            string(&format!(
                "^{}/(.*/)?\\.git/modules/.+",
                escaped(&real(root).display().to_string())
            ))?
        ));
    }
    // The names of purlis's sockets never written nor linked, at every floor (round 5 of #7105),
    // before `own`'s rules so a chat's own server socket, which `served` gives back there, is
    // still made.
    for rule in held_socket_names_unwritten_but(&own.serving)? {
        line(rule);
    }
    for rule in own.deny.iter().chain(&own.after) {
        line(rule.clone());
    }
    for rule in hook_socket_again(own, hook_socket)? {
        line(rule);
    }
    // Last, so nothing given back reaches them: no project's vaults are read (#2071).
    for rule in vaults_everywhere_rules()? {
        line(rule);
    }
    if out.len() > MOST_PROFILE {
        return Err(TOO_LARGE);
    }
    Ok(out)
}

/// **The floor's profile** (#2071): files and the network as with no sandbox, but the denial
/// classes and the floor's `held` folders, and what the harness keeps for itself (`own.deny`,
/// `own.after`). Seatbelt takes the last rule that matches, so each denial follows the
/// `(allow default)` it narrows. What else stays held ([`FLOOR_HELD`]):
///
/// - nothing is started outside the profile: no Apple Event is sent, nothing is opened through
///   Launch Services, and no program that hands a job to launchd, cron or at is run;
/// - no unix socket but the chat's hook socket and the ones a person allowed it (the operator's
///   ruling Q1), whose folder is never written, and no port of this machine but the chat's own
///   proxy's `proxy_ports`, through which every host is reached; on macOS, no IPv6 connection
///   but to those ports either ([`FLOOR_IPV6`]);
/// - every denied path held as the full profile holds it: under each name the kernel may give it
///   (#1336, #1356), and every folder above it pinned as an entry up to `/`, so it is never moved
///   aside with what it holds; every name a later program runs ([`PLANTED`]) never written at any
///   depth anywhere, and no directory made under a `.git/modules`.
pub fn floor_profile(
    denied: &[Denial],
    held: &[PathBuf],
    own: &Own,
    proxy_ports: &[u16],
    hook_socket: Option<&Path>,
) -> Result<String, &'static str> {
    let mut out = String::from(FLOOR_BASE);
    // Nothing started outside the profile, whatever the project's `[policy]` says: a program
    // launchd, Launch Services or cron runs is outside every wrap, where a chat could read the
    // vaults and write the project's settings (the review of #6992, B1). Part of the floor, not
    // of the `processes` family.
    out.push_str(FLOOR_PROCESSES);
    out.push_str(FLOOR_HELD);
    if cfg!(target_os = "macos") {
        out.push_str(FLOOR_IPV6);
    }
    out.push_str(&terminal_rules());
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    for port in proxy_ports {
        line(format!(
            "(allow network-outbound (remote ip \"localhost:{port}\"))"
        ));
    }
    let mut all: Vec<Denial> = denied.to_vec();
    if let Some(socket) = hook_socket {
        line(format!(
            "(allow network-outbound (remote unix-socket (path-literal {})))",
            quote(socket)?
        ));
        // Its folder is never written, so the socket is never replaced (#1408).
        if let Some(folder) = socket.parent() {
            all.push(Denial {
                class: super::Class::Integrity,
                path: folder.to_path_buf(),
                access: Access::Write,
                named: None,
                reach: Reach::AndBelow,
                any_case: false,
            });
        }
    }
    all.extend(held.iter().map(|path| Denial {
        class: super::Class::LaterCode,
        path: path.clone(),
        access: Access::Write,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    }));
    for denial in &all {
        for rule in denial_rules(denial)? {
            line(rule);
        }
    }
    // Every folder above a denied path, as an entry: never moved away with it, nor replaced.
    let mut pinned = std::collections::BTreeSet::new();
    for denial in &all {
        for link in links_on_the_way(&denial.path) {
            for name in kernel_strings_itself(&link)? {
                if pinned.insert(name.clone()) {
                    line(format!("(deny file-write* (literal {name}))"));
                }
            }
        }
        for path in super::kernel_names(&denial.path) {
            for ancestor in path.ancestors().skip(1) {
                if ancestor.parent().is_none() {
                    continue;
                }
                for name in kernel_strings(ancestor)? {
                    if pinned.insert(name.clone()) {
                        line(format!("(deny file-write* (literal {name}))"));
                    }
                }
            }
        }
    }
    for rule in floor_planted_rules_but(&own.lifted, own.packages)? {
        line(rule);
    }
    // A project below a `node_modules` is no package in it: its own names are held from its root
    // down, and nothing is moved out of a `node_modules` of its own (#10344).
    for project in below_packages(own) {
        for rule in planted_rules_but(&project, &[], own.packages)? {
            line(rule);
        }
    }
    line(
        "(deny file-write-create (require-all (vnode-type DIRECTORY) (regex #\"^/(.*/)?\\.git/modules/.+\")))"
            .to_owned(),
    );
    for rule in every_project_rules()? {
        line(rule);
    }
    // The names of purlis's sockets never written nor linked, at every floor (round 5 of #7105),
    // before `own`'s rules so a chat's own server socket, which `served` gives back there, is
    // still made.
    for rule in held_socket_names_unwritten_but(&own.serving)? {
        line(rule);
    }
    for rule in own.deny.iter().chain(&own.after) {
        line(rule.clone());
    }
    for rule in hook_socket_again(own, hook_socket)? {
        line(rule);
    }
    // Last, so nothing given back reaches them: no project's vaults are read (#2071).
    for rule in vaults_everywhere_rules()? {
        line(rule);
    }
    if out.len() > MOST_PROFILE {
        return Err(TOO_LARGE);
    }
    Ok(out)
}

/// **What the floor keeps from being written in every project on this machine** (#2071): its
/// state folder, under every spelling, and its manifests, under every name, wherever they are
/// and however a name is spelled. The full sandbox writes no project but the chat's own, and
/// none of these in it; at the floor every folder is written, so each is held by name.
pub fn every_project_rules() -> Result<Vec<String>, &'static str> {
    let mut rules = Vec::new();
    for state in crate::names::STATE_DIR.spellings() {
        let regex = format!("^/(.*/)?{}(/.*)?$", either_case(&escaped(state)));
        rules.push(format!(
            "(deny file-write* file-link (regex {}))",
            string(&regex)?
        ));
    }
    for manifest in super::MANIFESTS {
        let regex = format!("^/(.*/)?{}$", either_case(&escaped(manifest)));
        rules.push(format!(
            "(deny file-write* file-link (regex {}))",
            string(&regex)?
        ));
    }
    // And every workspace's manifest (#2046), in any case.
    rules.push(format!(
        "(deny file-write* file-link (regex {}))",
        string(&workspace_manifests_regex())?
    ));
    Ok(rules)
}

/// The pattern every project's workspace manifests match, `…/workspaces/<workspace>/workspace.json`,
/// in any case (#2046).
pub fn workspace_manifests_regex() -> String {
    format!(
        "^/(.*/)?{}/[^/]+/{}$",
        either_case(&escaped(super::WORKSPACES)),
        either_case(&escaped(super::WORKSPACE_MANIFEST))
    )
}

/// The pattern plane `root`'s `workspaces` folder and each workspace's folder in it match, the
/// entries alone, in any case (#2046): `<root>/workspaces` and `<root>/workspaces/<workspace>`,
/// under each name the kernel gives the root.
pub fn workspace_folders_regexes(root: &Path) -> Vec<String> {
    super::kernel_names(root)
        .iter()
        .map(|name| {
            format!(
                "^{}/{}(/[^/]+)?$",
                either_case(&escaped(&name.display().to_string())),
                either_case(&escaped(super::WORKSPACES))
            )
        })
        .collect()
}

/// **No workspace's folder of `planes` is made, moved or removed by a chat** (#2046): a
/// workspace's manifest is held by its path, and a folder moved aside would take it out of that
/// path to be written and back. Directories alone, and their entries alone: what is in a
/// workspace is written as ever, and a folder called `workspaces` anywhere else is any folder.
pub fn workspace_folder_rules(planes: &[PathBuf]) -> Result<Vec<String>, &'static str> {
    let mut rules = Vec::new();
    for plane in planes {
        for regex in workspace_folders_regexes(plane) {
            let rule = format!(
                "(deny file-write* (require-all (vnode-type DIRECTORY) (regex {})))",
                string(&regex)?
            );
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
    Ok(rules)
}

/// **No project's vaults are read, at either level** (#2071): the vaults and the fingerprint key
/// under every spelling of a state folder, wherever it is and however it is spelled. The
/// chat's own project's are denied by path besides ([`super::Denied::of`]).
pub fn vaults_everywhere_rules() -> Result<Vec<String>, &'static str> {
    vault_rules("file-read* file-write* file-link")
}

/// **Nothing is started from a project's vault folder or fingerprint key, at any depth**: the
/// same paths as [`vaults_everywhere_rules`], for a profile that gives process starts by folder.
pub fn vaults_start_nothing_rules() -> Result<Vec<String>, &'static str> {
    vault_rules("process-exec")
}

/// **Whether `path` is a project's vault folder or fingerprint key**, in any case: what
/// [`vaults_everywhere_rules`] names, for a rule that can only name what is beneath a folder.
pub fn is_a_vault(path: &Path) -> bool {
    let named = |part: Option<&std::ffi::OsStr>, name: &str| {
        part.and_then(std::ffi::OsStr::to_str)
            .is_some_and(|part| part.eq_ignore_ascii_case(name))
    };
    let folder = path.parent().and_then(Path::file_name);
    VAULT_TAILS
        .iter()
        .any(|(kept, _)| named(path.file_name(), kept))
        && crate::names::STATE_DIR
            .spellings()
            .any(|state| named(folder, state))
}

/// What a project keeps in its state folder that no program reads, each with the end of a regex
/// on its path.
const VAULT_TAILS: [(&str, &str); 3] = [
    ("vaults", "(/.*)?$"),
    (crate::secrets::fingerprint::KEY_FILE, "$"),
    (crate::secrets::links::FILE, "$"),
];

/// A `deny` of `ops` on every project's vault folder and fingerprint key.
fn vault_rules(ops: &str) -> Result<Vec<String>, &'static str> {
    let mut rules = Vec::new();
    for state in crate::names::STATE_DIR.spellings() {
        for (kept, tail) in VAULT_TAILS {
            let regex = format!(
                "^/(.*/)?{}{tail}",
                either_case(&format!("{}/{}", escaped(state), escaped(kept)))
            );
            rules.push(format!("(deny {ops} (regex {}))", string(&regex)?));
        }
    }
    Ok(rules)
}

/// What the floor holds of programs ([`floor_profile`]): nothing started outside the profile,
/// whatever the project's `[policy]` says, since a program started there runs outside the wrap.
pub const FLOOR_PROCESSES: &str = "(deny appleevent-send)
(deny lsopen)
(deny job-creation)
(deny mach-lookup
  (global-name \"com.apple.coreservices.launchservicesd\")
  (global-name \"com.apple.coreservices.appleevents\"))
(deny process-exec
  (literal \"/bin/launchctl\")
  (literal \"/usr/bin/osascript\")
  (literal \"/usr/bin/open\")
  (literal \"/usr/bin/crontab\")
  (literal \"/usr/bin/at\")
  (literal \"/usr/bin/batch\"))
";

/// What the floor holds besides files and programs ([`floor_profile`]): no unix socket and no
/// port of this machine. The hook socket, the proxy's ports and what a person allowed are given
/// back after it.
pub const FLOOR_HELD: &str = "(deny network-outbound (remote unix-socket))
(deny network-outbound (remote ip \"localhost:*\"))
";

/// What the floor holds of IPv6 on macOS: every direct connection. An IPv6 host is reached through
/// the chat's proxy, and each port the chat is given is given back after it. On Linux the
/// supervisor judges each address itself, so this is not written there.
///
/// Written with `socket-domain` (measured).
pub const FLOOR_IPV6: &str =
    "(deny network-outbound (require-all (socket-domain AF_INET6) (remote ip \"*:*\")))
";

/// The rules that keep every [`PLANTED`] name from being written, at any depth anywhere: the
/// floor lets a chat write every folder, so each name is held wherever it is.
pub fn floor_planted_rules() -> Result<Vec<String>, &'static str> {
    floor_planted_rules_but(&[], false)
}

/// [`floor_planted_rules`], with each of `lifted` written past its own name's rule alone: that
/// folder and no other copy of the name, and every other name still held inside it. With
/// `packages`, as [`planted_rules_but`] has it: a chat at the full sandbox may have written such a
/// name in a `node_modules`, so one at the floor moves nothing out of it either.
pub fn floor_planted_rules_but(
    lifted: &[PathBuf],
    packages: bool,
) -> Result<Vec<String>, &'static str> {
    let modules = if packages {
        format!(" (require-not (regex {}))", string(&in_node_modules("^/"))?)
    } else {
        String::new()
    };
    let (mut rules, mut shipped) = (Vec::new(), Vec::new());
    for planted in PLANTED.map(super::Planted::at_the_floor) {
        let planted = &planted;
        let name = planted_name(planted);
        let modules = if planted.is_shipped() { &*modules } else { "" };
        match lifted_at(planted, lifted) {
            Some(folder) => {
                let folder = string(&folder.to_string_lossy())?;
                let but = format!(" (require-not (subpath {folder})){modules}");
                rules.push(held_together("^/", &[name], &but)?);
            }
            None if modules.is_empty() => rules.push(held_together("^/", &[name], "")?),
            None => shipped.push(name),
        }
    }
    if packages {
        rules.push(held_together("^/", &shipped, &modules)?);
        rules.extend(held_above_node_modules("^/", "", lifted)?);
    }
    Ok(rules)
}

/// `pattern` with each ASCII letter as a class of both its cases (`a` as `[aA]`), so a name
/// matches however it is spelled on a disk that compares names case-folded.
pub fn either_case(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() * 4);
    let mut escaped = false;
    for c in pattern.chars() {
        if escaped {
            out.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => {
                out.push(c);
                escaped = true;
            }
            c if c.is_ascii_alphabetic() => {
                out.push('[');
                out.push(c.to_ascii_lowercase());
                out.push(c.to_ascii_uppercase());
                out.push(']');
            }
            c => out.push(c),
        }
    }
    out
}

/// What the floor's profile starts from (#2071): everything a process may do, as with no
/// sandbox, narrowed after it by [`floor_profile`].
const FLOOR_BASE: &str = "(version 1)
(allow default)
";

/// The profile a program answers `--version` inside, before a sandboxed chat starts on it
/// (D-88k): no network at all, and nothing written but `tmp`, the probe's own temp directory,
/// and `/dev/null`. Stricter than any chat's, so a program that loads a file a chat wrote
/// gets nothing out of the probe.
pub fn probe_profile(tmp: &Path) -> Result<String, &'static str> {
    Ok(format!(
        "{BASE}(allow file-write* (subpath {}) (literal \"/dev/null\"))\n{}",
        quote(tmp)?,
        terminal_rules()
    ))
}

/// What every wrapped chat is allowed, whatever its plane: each line was needed by a harness
/// or by a command it ran (measured), and nothing here reaches the network or writes a file.
const BASE: &str = "(version 1)
(deny default)
(allow process-exec)
(allow process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow sysctl-read)
(allow file-read*)
(allow file-ioctl (literal \"/dev/ptmx\") (literal \"/dev/tty\") (regex #\"^/dev/ttys[0-9]+$\"))
(allow pseudo-tty)
(allow ipc-posix-shm-read* (ipc-posix-name-prefix \"apple.cfprefs.\"))
(allow ipc-posix-sem)
(allow user-preference-read)
(allow mach-lookup
  (global-name \"com.apple.system.opendirectoryd.libinfo\")
  (global-name \"com.apple.cfprefsd.daemon\")
  (global-name \"com.apple.cfprefsd.agent\")
  (global-name \"com.apple.logd\")
  (global-name \"com.apple.FSEvents\"))
(allow system-socket)
";

/// The devices a terminal program writes, inside the `file-write*` allow.
const DEVICES: &str = "  (literal \"/dev/null\")
  (literal \"/dev/tty\")
  (literal \"/dev/ptmx\")
  (regex #\"^/dev/ttys[0-9]+$\")";

/// **A chat's own terminal.** The terminal a session opens for a chat is its owner's alone
/// ([`purlis_terminal::session`]), and a terminal a program makes is group-writable, so a chat
/// keeps to the first of those that is its own, named as the session opens it
/// ([`OWN_TERMINAL`]), and to every terminal it makes. Metadata stays readable: `ttyname` and
/// `stat` look through them all. Seatbelt's rule only: Linux's supervisor judges terminals itself.
fn terminal_rules() -> String {
    if !cfg!(target_os = "macos") {
        return String::new();
    }
    let others = "(require-all (regex #\"^/dev/ttys[0-9]+$\") (require-not (file-mode #o020)))";
    let own = format!("(literal {OWN_TERMINAL:?})");
    format!(
        "(deny file-read-data file-write* {others})\n\
         (deny file-ioctl {others})\n\
         (allow file-read-data file-write* {own})\n\
         (allow file-ioctl {own})\n"
    )
}

/// **The stricter terminal rule** a project turns on with `own-terminal-only`
/// ([`super::OWN_TERMINAL_ONLY`]): every terminal of this Mac denied, whatever its mode, and the
/// chat's own ([`OWN_TERMINAL`]) given back. Among the last rules of a profile, so no allow of a
/// terminal before it (the [`DEVICES`] a chat writes, the terminals [`terminal_rules`] leaves it)
/// opens one again. A chat then makes no terminal of its own: `/dev/ptmx` still opens, but the
/// terminal it hands out does not. Seatbelt's rule only, as [`terminal_rules`] is.
fn own_terminal_only_rules(on: bool) -> Vec<String> {
    if !on || !cfg!(target_os = "macos") {
        return Vec::new();
    }
    vec![
        "(deny file-read-data file-write* file-ioctl (regex #\"^/dev/ttys[0-9]+$\"))".to_owned(),
        format!("(allow file-read-data file-write* file-ioctl (literal {OWN_TERMINAL:?}))"),
    ]
}

/// The variables that point a wrapped chat's traffic at charter's egress proxy. Both cases,
/// because programs disagree on which they read.
pub const PROXY_ENV: [&str; 6] = [
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "https_proxy",
    "http_proxy",
    "all_proxy",
];

/// The variables that would send a host past the proxy, emptied. The profile refuses such a
/// connection anyway, and this way it is refused by the proxy, which says why.
pub const NO_PROXY_ENV: [&str; 2] = ["NO_PROXY", "no_proxy"];

/// What tools read in place of `TMPDIR`, each pointed into a wrapped chat's own temp directory
/// (#1120, measured on macOS 26.2): `TMP` and `TEMP`, and `xcrun`'s cache and clang's module
/// cache by the name below it, which otherwise go to the system's per-user temp and cache
/// folders (`/var/folders/…/T` and `…/C`). No chat may write those, so clang and Swift fail
/// on the module cache without this. Fresh each start: no chat loads a module another built.
pub const TEMP_ENV: [(&str, &str); 4] = [
    ("TMP", ""),
    ("TEMP", ""),
    ("xcrun_db", "xcrun_db"),
    ("CLANG_MODULE_CACHE_PATH", "clang-module-cache"),
];

/// What a wrapped chat's environment gains: its traffic pointed at the proxy at `proxy`, the
/// way past it emptied, and its own temp directory `tmp`, under every name in [`TEMP_ENV`] too.
/// `mktemp` and Foundation's `NSTemporaryDirectory` read no variable at all, and are refused:
/// a block sorted as `sandboxblock::Kind::SystemTemp`, whose notice gives `$TMPDIR` as the way round.
pub fn env(proxy: &str, tmp: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = PROXY_ENV
        .iter()
        .map(|key| ((*key).to_owned(), proxy.to_owned()))
        .collect();
    env.extend(
        NO_PROXY_ENV
            .iter()
            .map(|key| ((*key).to_owned(), String::new())),
    );
    env.push(("TMPDIR".to_owned(), tmp.display().to_string()));
    env.extend(TEMP_ENV.iter().map(|(key, below)| {
        let at = if below.is_empty() {
            tmp.to_path_buf()
        } else {
            tmp.join(below)
        };
        ((*key).to_owned(), at.display().to_string())
    }));
    env
}

#[cfg(test)]
#[path = "seatbelt/tests.rs"]
mod tests;
