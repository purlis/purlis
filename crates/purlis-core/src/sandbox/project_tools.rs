// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tools a project declares, on a native host** (#10270): a chat on a machine that runs
//! chats without a container finds the Node its repository's `mise.toml` or `.tool-versions`
//! names, installed by the machine's own mise the first time the chat runs it.
//!
//! **A stand-in for each declared tool, written by purlis** ([`ProjectTools`]). Each is a few lines
//! of shell named for the command (`node`, `npm`), in a folder of the project's cache home no chat
//! writes, on the chat's `PATH` before the machine's own folders. It has mise
//! install the one tool it stands in for where that is missing, then runs the command through
//! `mise exec`. So nothing is downloaded at the start, a tool that cannot be had takes no other
//! with it, and
//! **the install runs inside the chat's own sandbox**: its proxy judges every host a download
//! asks for, and one the policy does not allow is refused and told as any other.
//!
//! **mise never runs outside the sandbox.** A `mise.toml` is code of the repository's. purlis reads
//! the names of the tools in it and nothing else, and a stand-in that finds it can write its own
//! file is outside the sandbox and runs the machine's own command instead ([`stand_in`]).
//!
//! **What mise installs is in the project's cache home** ([`DIR`]), in a folder per persona and
//! level, as its compile cache is ([`super::compile_cache::split_in`]): an installed tool is code
//! a later chat runs, so a chat of a narrow persona never writes one a chat of a wider persona
//! runs. It is outside purlis's own installed version, so a persona's next chat and a newer purlis
//! find it there.
//!
//! **What says which tools is no chat's to write either**: the files mise reads are later-code
//! names ([`super::PLANTED`]), and mise is told to read no others ([`DECLARING`]).
//!
//! **Where the declared tools cannot be had, the chat is told and uses the machine's own**
//! ([`WhyNot`]): the stand-in says so once in a chat, then runs the machine's command. A tool the
//! project does not declare has no stand-in and is the machine's own.
//!
//! A tool whose commands purlis does not know ([`commands_of`]) is reached as `mise exec -- <name>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Machine;
use super::compile_cache::{Holder, held_by, split_in};

/// mise's folder in the project's cache home, holding a folder per level, and in each a folder per
/// persona, with what mise installed for its chats, its downloads and its state.
pub const DIR: &str = "mise";

/// purlis's own folder in the cache home, which no chat writes: the stand-ins, a folder for each
/// set of them, and [`CONFIG`].
pub const OURS: &str = "project-tools";

/// The empty folder, in [`OURS`], that mise reads its global config from: neither the person's nor
/// one a chat wrote.
pub const CONFIG: &str = "config";

/// The files that declare a project's tools, by the name mise reads each under: these and no other
/// ([`ProjectTools::of`]), since a chat writes none of them ([`super::PLANTED`]). In the order
/// mise ranks its own, the last the strongest. mise's other names are held from a chat too
/// ([`super::MISE_CONFIGS`]), and a project that declares its tools in one is not read here.
pub const DECLARING: [&str; 4] = ["mise.toml", ".mise.toml", "mise.local.toml", TOOL_VERSIONS];

/// The one of [`DECLARING`] that is no TOML: asdf's, a tool and its version a line.
const TOOL_VERSIONS: &str = ".tool-versions";

/// What a repository's folders declare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The commands of the declared tools, each with the tools that have it. mise's own has none.
    pub commands: BTreeMap<String, Tools>,
}

/// Tools, by the name mise is asked for each by, with the folders whose files declare it.
pub type Tools = BTreeMap<String, BTreeSet<PathBuf>>;

/// Why a chat uses the machine's own tools though its project declares some.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyNot {
    /// The machine has no mise on its `PATH`.
    NoMise,
    /// The mise there is where a chat may write.
    InAChatsReach(PathBuf),
    /// The mise there, or its folder, may be written by another account than its owner.
    WrittenByOthers(PathBuf),
    /// The mise there, or its folder, is another account's, and not root's.
    AnothersAccount(PathBuf),
    /// The machine is a Mac, where purlis runs no mise (#10544).
    Mac,
    /// The chat's persona has a name no folder may have.
    NoFolder,
    /// A chat in the basic sandbox has no cache home (#10320).
    Floor,
    /// The project's sandbox does not have the package registries preset on.
    NoRegistries,
}

/// The stand-ins of one chat, and what points mise at the project's own folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTools {
    /// The folder of the stand-ins, which goes on the chat's `PATH`.
    pub bin: PathBuf,
    /// Each stand-in's name and text.
    pub stand_ins: Vec<(String, String)>,
    /// What each stand-in tells mise, to point it at the project's folders. Empty without mise.
    pub env: Vec<(String, String)>,
}

/// The most of a declaring file purlis reads, and the most entries of a folder it looks in for
/// clones: a repository's file is not one to run out of memory on.
const MOST_READ: u64 = 256 * 1024;
const MOST_CLONES: usize = 256;

/// The most stand-ins a chat is given.
const MOST_COMMANDS: usize = 256;

/// The name of mise's program.
const MISE: &str = "mise";

/// Commands no declared tool stands in for: purlis's own, which its hooks run by name; the shells
/// and `env`, which scripts start with; and git, ssh and the forges' programs, which purlis routes
/// itself. A chat still reaches a declared one through `mise exec`.
const NEVER: [&str; 16] = [
    "purlis", "charter", "sh", "bash", "dash", "zsh", "ksh", "fish", "env", "sudo", "git", "ssh",
    "scp", "sftp", "gh", "glab",
];

/// The commands of the tools whose commands are not their name alone.
const COMMANDS: [(&[&str], &[&str]); 16] = [
    (&["node", "nodejs"], &["node", "npm", "npx", "corepack"]),
    (&["python"], &["python", "python3", "pip", "pip3"]),
    (&["go", "golang"], &["go", "gofmt"]),
    // None: mise installs Rust with rustup, in cargo's own `bin`, which no chat writes. The
    // machine's rustup reads the project's `rust-toolchain.toml` itself.
    (&["rust"], &[]),
    (&["java"], &["java", "javac", "jar"]),
    (&["ruby"], &["ruby", "gem", "bundle", "bundler", "irb"]),
    (&["bun"], &["bun", "bunx"]),
    (&["pnpm"], &["pnpm", "pnpx"]),
    (&["yarn"], &["yarn", "yarnpkg"]),
    (&["uv"], &["uv", "uvx"]),
    (&["erlang"], &["erl", "erlc", "escript"]),
    (&["elixir"], &["elixir", "elixirc", "mix", "iex"]),
    (&["maven"], &["mvn"]),
    (&["awscli", "aws-cli"], &["aws"]),
    (&["ripgrep"], &["rg"]),
    (&["php"], &["php", "composer"]),
];

/// The commands of the declared tool `tool`, as a declaring file names it: its own commands where
/// purlis knows them, else the last word of its name (`npm:@scope/prettier` is `prettier`). None
/// for a name that is no plain command, or one in [`NEVER`]; nor for one that mise would read as
/// an option.
pub fn commands_of(tool: &str) -> Vec<String> {
    let plain = asked_as(tool);
    if !plain.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return Vec::new();
    }
    let plain = plain.split_once(':').map_or(plain, |(_, name)| name);
    let name = [plain.rsplit('/').next().unwrap_or_default()];
    let known = COMMANDS
        .iter()
        .find(|(tools, _)| tools.contains(&name[0]))
        .map(|(_, commands)| *commands);
    known
        .unwrap_or(&name)
        .iter()
        .filter(|command| {
            command.len() <= 64
                && command.starts_with(|c: char| c.is_ascii_alphanumeric())
                && command
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
                && !NEVER.contains(command)
        })
        .map(|command| (*command).to_owned())
        .collect()
}

/// The declared tool `tool` as mise is asked for it: its name without its options
/// (`github:o/r[bin=x]` is `github:o/r`), which mise reads in the declaring file.
fn asked_as(tool: &str) -> &str {
    tool.split('[').next().unwrap_or_default()
}

/// The names of the tools `text`, the declaring file `name`, declares: the keys of its `tools`
/// table, or each line's first word. None of one that cannot be read as what it is.
fn tools_in(name: &str, text: &str) -> Vec<String> {
    if name == TOOL_VERSIONS {
        return text
            .lines()
            .filter_map(|line| line.split('#').next()?.split_whitespace().next())
            .map(str::to_owned)
            .collect();
    }
    text.parse::<toml::Table>()
        .ok()
        .and_then(|table| Some(table.get("tools")?.as_table()?.keys().cloned().collect()))
        .unwrap_or_default()
}

/// The tools the declaring files right in `folder` name. A link is not followed: what it names is
/// not the repository's.
fn tools_of(folder: &Path) -> Vec<String> {
    DECLARING
        .iter()
        .filter_map(|name| {
            let path = folder.join(name);
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MOST_READ {
                return None;
            }
            Some(tools_in(name, &std::fs::read_to_string(&path).ok()?))
        })
        .flatten()
        .collect()
}

/// **What a chat in `cwd`, in the project at `root`, finds declared**: in its own folder and each
/// above it up to the project's, never above that; and in the folders right below it, since a chat
/// opens in its workspace's folder with the clones there. `None` where no tool is.
pub fn declared(root: &Path, cwd: &Path) -> Option<Declared> {
    let (root, cwd) = (super::real(root), super::real(cwd));
    let mut folders: Vec<PathBuf> = cwd
        .ancestors()
        .take_while(|folder| folder.starts_with(&root))
        .map(Path::to_path_buf)
        .collect();
    if folders.is_empty() {
        folders.push(cwd.clone());
    }
    if let Ok(below) = std::fs::read_dir(&cwd) {
        folders.extend(
            below
                .flatten()
                .take(MOST_CLONES)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path()),
        );
    }
    // Nor in a `node_modules`, where a package's own file, or a chat's, declares nothing.
    folders.retain(|folder| {
        let within = folder.strip_prefix(&root).unwrap_or(folder);
        !within
            .components()
            .any(|part| part.as_os_str() == "node_modules")
    });
    let mut commands: BTreeMap<String, Tools> = BTreeMap::new();
    for folder in &folders {
        for tool in tools_of(folder) {
            for command in commands_of(&tool) {
                if commands.len() < MOST_COMMANDS || commands.contains_key(&command) {
                    commands
                        .entry(command)
                        .or_default()
                        .entry(asked_as(&tool).to_owned())
                        .or_default()
                        .insert(folder.clone());
                }
            }
        }
    }
    if commands.is_empty() {
        return None;
    }
    commands.insert(MISE.to_owned(), Tools::new());
    Some(Declared { commands })
}

/// **The mise a chat that may write `writable` is handed**: the first in `search`, as its real
/// file, itself named `mise`; or why there is none. Neither it nor its real file is in a folder
/// the chat writes, and neither the file nor its folder is writable by its group or by others, or
/// owned by another account than root and this one. It only ever runs inside a chat's sandbox, so
/// one its owner may write is taken, as mise's own installer leaves it.
pub fn mise_in(search: &[PathBuf], writable: &[PathBuf]) -> Result<PathBuf, WhyNot> {
    let found = crate::programs::find(MISE, search).ok_or(WhyNot::NoMise)?;
    let real = found.canonicalize().map_err(|_| WhyNot::NoMise)?;
    if real.file_name().is_none_or(|name| name != MISE) {
        return Err(WhyNot::NoMise);
    }
    let inside = |path: &Path| {
        writable
            .iter()
            .any(|dir| path.starts_with(dir) || path.starts_with(super::real(dir)))
    };
    if inside(&found) || inside(&real) {
        return Err(WhyNot::InAChatsReach(real));
    }
    let folder = real.parent().unwrap_or(&real);
    let holders = [&real, folder].map(held_by);
    if holders.contains(&Holder::AnotherAccount) {
        return Err(WhyNot::AnothersAccount(real));
    }
    if holders.contains(&Holder::Others) {
        return Err(WhyNot::WrittenByOthers(real));
    }
    Ok(real)
}

impl WhyNot {
    /// Why, as a stand-in says it, and what to do.
    fn said(&self) -> String {
        match self {
            Self::NoMise => {
                "this machine has no mise that purlis can use. Install mise on it and start the \
                 chat again"
            }
            Self::InAChatsReach(mise) => {
                return format!(
                    "this machine's mise, {}, is where a chat can write. Install mise outside \
                     the project and the temporary folders and start the chat again",
                    mise.display()
                );
            }
            Self::AnothersAccount(mise) => {
                return format!(
                    "this machine's mise, {}, or its folder, belongs to another account. Install \
                     mise as this account or as root and start the chat again",
                    mise.display()
                );
            }
            Self::Mac => {
                "purlis installs no project's tools on a Mac. Install them on this one \
                 yourself"
            }
            Self::NoFolder => {
                "this chat's persona has a name purlis can make no folder for. Rename it and start \
                 the chat again"
            }
            Self::WrittenByOthers(mise) => {
                let folder = mise.parent().unwrap_or(mise);
                return format!(
                    "another account can write this machine's mise, {mise}, or its folder. Make \
                     both yours alone (`chmod go-w {mise} {folder}`) and start the chat again",
                    mise = mise.display(),
                    folder = folder.display()
                );
            }
            Self::Floor => {
                "a chat in the basic sandbox has no folder to install them in. Turn on the full \
                 sandbox and start the chat again"
            }
            Self::NoRegistries => {
                "this project's sandbox has Package registries off. Turn it on and start the chat \
                 again"
            }
        }
        .to_owned()
    }
}

/// What the first word of an interpreter that runs the harness `program` is, as a shell's `case`
/// matches it: the program itself, as written and as the kernel names it, or, for one found on the
/// `PATH`, any file of its name.
fn harness_pattern(program: &str) -> String {
    let quoted = super::tunnel::sh_quoted;
    if !program.contains('/') {
        return format!("*/{}", quoted(program));
    }
    let real = super::real(Path::new(program)).display().to_string();
    if real == program {
        quoted(program)
    } else {
        format!("{}|{}", quoted(program), quoted(&real))
    }
}

/// The file, in the chat's own temporary folder, that says it was told already ([`WhyNot`]).
const TOLD: &str = "purlis-project-tools.told";

/// The variable that names, each between bars, the tools being installed ([`stand_in`]): one whose
/// install runs a command of its own must not wait on itself.
const INSTALLING: &str = "PURLIS_MISE_INSTALLING";

/// The variables that turn mise's own installing off, for what a stand-in asks of it.
const NO_INSTALLS: [&str; 3] = [
    "MISE_AUTO_INSTALL",
    "MISE_EXEC_AUTO_INSTALL",
    "MISE_NOT_FOUND_AUTO_INSTALL",
];

/// The folder, in a persona's mise cache, of the package caches its installs use.
const INSTALL_CACHES: &str = "installs";

/// The mise a chat's stand-ins run, and what they tell it.
struct Mise<'a> {
    /// Its program.
    program: &'a Path,
    /// The project's folder, as the kernel names it.
    root: PathBuf,
    /// The variables that point it at purlis's folders.
    env: &'a [(String, String)],
    /// The folder its installs keep their package caches in.
    caches: PathBuf,
}

impl Mise<'_> {
    /// The lines that tell mise where its folders are. In the stand-in alone, never on the chat's
    /// own line: a program the project does not declare may be a stand-in of the machine's own
    /// mise, which would find none of the person's tools in purlis's folders.
    fn told(&self) -> String {
        let quoted = super::tunnel::sh_quoted;
        let set: String = self
            .env
            .iter()
            .map(|(name, value)| format!("{name}={}\n", quoted(value)))
            .collect();
        format!("{set}export {}\n", self.names().join(" "))
    }

    /// The names of those variables.
    fn names(&self) -> Vec<&str> {
        self.env.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// The lines that set `$top`, the folder mise is asked in: `$at`, or, in a `node_modules` of the
    /// project's, the folder that one is in. A package a person unpacked may have brought a `mise.toml`,
    /// and mise reads each it finds going up.
    fn above_packages(&self) -> String {
        format!(
            "top=${{at%/}}\n\
             root={}\n\
             case $at in \"$root\"/*)\n\
             top=/${{at#\"$root\"/}}\n\
             case $top in\n\
             */node_modules/*) top=$root${{top%%/node_modules/*}} ;;\n\
             *) top=${{at%/}} ;;\n\
             esac ;;\n\
             esac\n",
            super::tunnel::sh_quoted(&self.root.display().to_string())
        )
    }

    /// The lines that find a declaring file that is a link, in the folder `$top` or one above it in
    /// the project, and then run `then`. mise follows one, and the file it leads to has a name no
    /// rule holds, so a chat may write what another persona's tools are.
    fn unlinked(&self, then: &str) -> String {
        format!(
            "up=$top\n\
             while [ -n \"$up\" ]; do\n\
             for file in {}; do\n\
             if [ -L \"$up/$file\" ]; then\n\
             echo \"purlis: $up/$file is a link, so purlis does not let mise read it. Put the \
             file itself there.\" >&2\n\
             {then}\n\
             fi\n\
             done\n\
             [ \"$up\" != \"$root\" ] || break\n\
             up=${{up%/*}}\n\
             done\n",
            DECLARING.join(" "),
        )
    }

    /// The command that installs `tool`, with package caches of its own persona's: what a cache
    /// holds is built without being checked again, and every persona's chats write the project's
    /// shared ones ([`super::caches::TOOLS`]). Where crates come from is copied from the file
    /// purlis wrote in the shared cargo home, which no chat writes. mise's questions are answered
    /// here alone, where no one could: elsewhere a yes would trust a file outside the project.
    fn install(&self, tool: &str) -> String {
        let quoted = super::tunnel::sh_quoted;
        let at = |dir: &str| quoted(&self.caches.join(dir).display().to_string());
        let (mut set, mut names) = (String::new(), Vec::new());
        for cache in super::caches::TOOLS {
            for var in cache.vars {
                set += &format!("{var}={}\n", at(cache.dir));
                names.push(*var);
            }
        }
        format!(
            "(\n\
             {INSTALLING}=${{{INSTALLING}-|}}{}\n\
             mkdir -p {cargo}\n\
             cp \"${{CARGO_HOME-}}/config.toml\" {cargo}/config.toml 2>/dev/null\n\
             MISE_YES=1\n\
             {set}export MISE_YES {INSTALLING} {}\n\
             cd \"$top\" && exec {} install {}\n\
             ) </dev/null >&2\n",
            quoted(&format!("{tool}|")),
            names.join(" "),
            quoted(&self.program.display().to_string()),
            quoted(tool),
            cargo = at("cargo"),
        )
    }
}

/// **The stand-in for `command`, in the folder `bin`**: with mise, the program mise names for
/// `command`, through `mise exec`, installed first where it is missing; without, a word of why the
/// first time, and the machine's own.
///
/// **The machine's own is the first on the `PATH` outside `bin`**, run by its path, so the stand-in
/// is never found again. The `PATH` is left as it is: what a command starts by name finds the
/// project's tools too. But one that is a version manager's stand-in itself (in a folder `shims`)
/// looks on the `PATH` where it has no version, so it is given one without `bin`.
///
/// **What mise is told is told to mise alone** ([`Mise::told`]): neither the program that is run nor
/// the machine's own sees it. `mise exec` puts the tools of this folder first on the `PATH`, and
/// what was first to the end of `bin` is put before them again, so a command started in another
/// folder is that folder's.
///
/// **It asks whether it could write itself**: no chat can, so one that can is outside the sandbox,
/// where nothing of the repository's may run, and it runs the machine's own. The file is opened to
/// add to it and nothing is added.
///
/// **It is the machine's own for the harness itself** (`harness`, the program the chat is): one
/// installed through npm starts with `#!/usr/bin/env node`, and the Node a project declares is for
/// its code, not for the harness.
///
/// **mise is asked only in a folder that declares the tool, or below one** (`tools`, as purlis read
/// the files at the chat's start), by the folder's real path: a chat may write a `mise.toml` where
/// cargo and mise unpack, and put a link to it in place of a folder of the project's. Nor is it
/// asked where a declaring file is a link ([`Mise::unlinked`]), nor inside a `node_modules`: there it
/// is asked in the folder above, and the program starts where the command was run
/// ([`Mise::above_packages`]). Nor does `mise` itself take a folder to go to (`-C`, `--cd`, up to a
/// `--`, and `MISE_CD`): the folder looked at is the one it is run in.
///
/// **Only the tool that has `command` is installed**: a bare `mise install` stops at the first
/// declared tool that cannot be had, and `mise exec` would try that one again before every command,
/// so its own installing is off. Another declared tool its install runs is had through that one's
/// stand-in; its own commands, run by its own install ([`INSTALLING`]), are the machine's. Whether it
/// worked is asked of `mise which`, not of the install. One that did not is said each time, with the
/// machine's own run.
fn stand_in(
    command: &str,
    tools: &Tools,
    bin: &Path,
    harness: &str,
    mise: Result<&Mise<'_>, &WhyNot>,
) -> String {
    let quoted = |path: &Path| super::tunnel::sh_quoted(&path.display().to_string());
    let once = |why: &WhyNot| {
        format!(
            "told=\"${{TMPDIR:-/tmp}}/{TOLD}\"\n\
             if [ ! -e \"$told\" ]; then\n\
             (: >\"$told\") 2>/dev/null\n\
             echo {} >&2\n\
             fi\n\
             machines \"$@\"\n",
            super::tunnel::sh_quoted(&format!(
                "purlis: this project declares its own tools, and {}. Until then this chat uses \
                 the machine's own {command}.",
                why.said()
            ))
        )
    };
    // Unset where a stand-in that ran this one set them.
    let untold = mise.map_or_else(
        |_| String::new(),
        |mise| {
            let data = mise.env.iter().find(|(name, _)| name == "MISE_DATA_DIR");
            data.map_or_else(String::new, |(name, value)| {
                format!(
                    "[ \"${{{name}-}}\" != {} ] || unset {} {}\n",
                    super::tunnel::sh_quoted(value),
                    mise.names().join(" "),
                    NO_INSTALLS.join(" ")
                )
            })
        },
    );
    let runs = match mise {
        Ok(mise) => {
            let program = quoted(mise.program);
            let told = mise.told();
            // Gone while the chat runs, as a package manager's upgrade takes a version's folder.
            let gone = format!("if [ ! -x {program} ]; then\n{}fi\n", once(&WhyNot::NoMise));
            if command == MISE {
                format!(
                    "at=$(pwd -P)/\n\
                     {gone}\
                     {above}\
                     case $at in \"$root\"/*) ;; *)\n\
                     echo 'purlis: mise is run only in the project, where no chat writes what it \
                     reads.' >&2\n\
                     exit 1 ;;\n\
                     esac\n\
                     if [ \"$top\" != \"${{at%/}}\" ]; then\n\
                     echo 'purlis: a package may bring a mise.toml of its own, so mise is not run \
                     in a node_modules. Run it in the folder above.' >&2\n\
                     exit 1\n\
                     fi\n\
                     for word; do\n\
                     case $word in\n\
                     --) break ;;\n\
                     --cd*|-[!-]*C*|-C*)\n\
                     echo 'purlis: mise is not run in another folder than the one you are in: go \
                     there first. Put what is a program'\\''s own after --.' >&2\n\
                     exit 1 ;;\n\
                     esac\n\
                     done\n\
                     {unlinked}\
                     {told}\
                     exec {program} \"$@\"\n",
                    above = mise.above_packages(),
                    unlinked = mise.unlinked("exit 1"),
                )
            } else {
                // As a `case` matches `$at`, which ends in a slash: a folder and all below it.
                let below = |folders: &BTreeSet<PathBuf>| {
                    let patterns: Vec<String> = folders
                        .iter()
                        .map(|folder| format!("{}/*", quoted(folder)))
                        .collect();
                    patterns.join("|")
                };
                let anywhere = below(&tools.values().flatten().cloned().collect());
                let installs: String = tools
                    .iter()
                    .map(|(tool, folders)| {
                        format!(
                            "case $at in {})\n{};;\nesac\n",
                            below(folders),
                            mise.install(tool)
                        )
                    })
                    .collect();
                let installing: Vec<String> = tools
                    .keys()
                    .map(|tool| format!("*{}*", super::tunnel::sh_quoted(&format!("|{tool}|"))))
                    .collect();
                let installing = installing.join("|");
                // Run by a shell of its own, after mise set the `PATH` and before the program, which
                // starts in the folder the command was run in.
                let last = super::tunnel::sh_quoted(&format!(
                    "PATH=$0:$PATH; export PATH; unset {} {}; cd \"$1\" || exit; shift; \
                     exec \"$@\"",
                    mise.names().join(" "),
                    NO_INSTALLS.join(" ")
                ));
                format!(
                    "at=$(pwd -P)/\n\
                     case $at in {anywhere}) ;; *) machines \"$@\" ;; esac\n\
                     case ${{{INSTALLING}-}} in {installing}) machines \"$@\" ;; esac\n\
                     {gone}\
                     {above}\
                     {unlinked}\
                     {told}\
                     {}=0\n\
                     export {}\n\
                     found=$(cd \"$top\" && {program} which {command} 2>/dev/null) || found=\n\
                     if [ -z \"$found\" ]; then\n\
                     {installs}\
                     found=$(cd \"$top\" && {program} which {command} 2>/dev/null) || found=\n\
                     fi\n\
                     if [ -z \"$found\" ]; then\n\
                     echo {} >&2\n\
                     machines \"$@\"\n\
                     fi\n\
                     first=$here\n\
                     case :$PATH: in *\":$here:\"*) first=${{PATH%%\"$here\"*}}$here ;; esac\n\
                     was=$PWD\n\
                     cd \"$top\" || exit\n\
                     exec {program} exec -- /bin/sh -c {last} \"$first\" \"$was\" \"$found\" \
                     \"$@\"\n",
                    NO_INSTALLS.join("=0 "),
                    NO_INSTALLS.join(" "),
                    super::tunnel::sh_quoted(&format!(
                        "purlis: mise could not install the {command} this project declares, so \
                         this is the machine's own, which may be another version."
                    )),
                    above = mise.above_packages(),
                    unlinked = mise.unlinked("machines \"$@\""),
                )
            }
        }
        Err(why) => once(why),
    };
    format!(
        "#!/bin/sh\n\
         # Written by purlis as a chat starts (#10270): the {command} this project declares.\n\
         # Edits here are overwritten.\n\
         here={here}\n\
         rest=$PATH:\n\
         own=\n\
         while [ -z \"$own\" ] && [ -n \"$rest\" ]; do\n\
         dir=${{rest%%:*}}\n\
         rest=${{rest#*:}}\n\
         [ -z \"$dir\" ] || [ \"$dir\" -ef \"$here\" ] || [ ! -f \"$dir/{command}\" ] ||\n\
         [ ! -x \"$dir/{command}\" ] || own=$dir/{command}\n\
         done\n\
         machines() {{\n\
         {untold}\
         case $own in */shims/*)\n\
         rest=$PATH:\n\
         PATH=\n\
         while [ -n \"$rest\" ]; do\n\
         dir=${{rest%%:*}}\n\
         rest=${{rest#*:}}\n\
         [ -z \"$dir\" ] || [ \"$dir\" -ef \"$here\" ] || PATH=${{PATH:+$PATH:}}$dir\n\
         done\n\
         export PATH ;;\n\
         esac\n\
         [ -z \"$own\" ] || exec \"$own\" \"$@\"\n\
         echo '{command}: not found' >&2\n\
         exit 127\n\
         }}\n\
         # Only outside the chat's sandbox could this file be written: nothing of the project's\n\
         # runs there.\n\
         if (: >>\"$here/{command}\") 2>/dev/null; then\n\
         machines \"$@\"\n\
         fi\n\
         # It names a folder for mise to go to, which nothing here has looked at.\n\
         unset MISE_CD\n\
         # The harness's own interpreter is the machine's.\n\
         case ${{1-}} in\n\
         {harness}) machines \"$@\" ;;\n\
         esac\n\
         {runs}",
        here = quoted(bin),
    )
}

/// The variables that point mise at `dir`, the folder of a chat's persona, and at purlis's empty
/// config in `ours`, for the project at `root`.
fn told(ours: &Path, root: &Path, dir: &Path) -> Vec<(String, String)> {
    let root = super::real(root);
    let mut env: Vec<(&str, PathBuf)> = vec![
        ("MISE_DATA_DIR", dir.join("data")),
        ("MISE_CACHE_DIR", dir.join("cache")),
        ("MISE_STATE_DIR", dir.join("state")),
        ("MISE_CONFIG_DIR", ours.join(CONFIG)),
        // The project's own files are read without a question, which no chat could answer: they run
        // only inside its sandbox, as its other code does.
        ("MISE_TRUSTED_CONFIG_PATHS", root.clone()),
    ];
    // And none above the project is looked for. The folder a ceiling names is not searched itself,
    // as with git's `GIT_CEILING_DIRECTORIES` (<https://mise.jdx.dev/configuration/settings.html>,
    // `ceiling_paths`), so it is the one above: the project's own files are read (#10543).
    env.extend(
        root.parent()
            .map(|above| ("MISE_CEILING_PATHS", above.to_path_buf())),
    );
    let configs = DECLARING.iter().filter(|name| **name != TOOL_VERSIONS);
    env.into_iter()
        .map(|(name, value)| (name.to_owned(), value.display().to_string()))
        .chain([
            // Nor a version file of another tool's (`.nvmrc`, `package.json`), which a chat may write:
            // by the setting that names the tools whose files are read, and the older ones for all.
            (
                "MISE_IDIOMATIC_VERSION_FILE_ENABLE_TOOLS".to_owned(),
                String::new(),
            ),
            ("MISE_IDIOMATIC_VERSION_FILE".to_owned(), "0".to_owned()),
            ("MISE_LEGACY_VERSION_FILE".to_owned(), "0".to_owned()),
            // Versions are looked up where the tool itself is had, never at mise's own host, which
            // nobody was told of.
            ("MISE_USE_VERSIONS_HOST".to_owned(), "0".to_owned()),
            // No config but what a chat cannot write, under whatever other name mise knows one; nor
            // a lock file, which says where a tool is downloaded from.
            (
                "MISE_OVERRIDE_CONFIG_FILENAMES".to_owned(),
                configs.copied().collect::<Vec<_>>().join(":"),
            ),
            (
                "MISE_OVERRIDE_TOOL_VERSIONS_FILENAMES".to_owned(),
                TOOL_VERSIONS.to_owned(),
            ),
            ("MISE_LOCKFILE".to_owned(), "0".to_owned()),
            // Nor an environment's own config, `mise.<env>.toml`, nor the one of the system it runs
            // on, which mise can be told to take for an environment.
            ("MISE_ENV".to_owned(), String::new()),
            ("MISE_AUTO_ENV".to_owned(), "0".to_owned()),
        ])
        .collect()
}

impl ProjectTools {
    /// The stand-ins for `declared` in the cache home `home` of the project at `root`, run through
    /// `mise`, a program and the folder it installs in for the chat, or, where there is none to run,
    /// saying why; for a chat of the harness `program`.
    fn of(
        home: &Path,
        root: &Path,
        declared: &Declared,
        program: &str,
        mise: Result<(&Path, &Path), &WhyNot>,
    ) -> Self {
        let harness = harness_pattern(program);
        let ours = home.join(OURS);
        let env = mise.map_or_else(|_| Vec::new(), |(_, dir)| told(&ours, root, dir));
        let mise = mise.map(|(program, dir)| Mise {
            program,
            root: super::real(root),
            env: &env,
            caches: dir.join("cache").join(INSTALL_CACHES),
        });
        let texts = |bin: &Path| -> Vec<(String, String)> {
            declared
                .commands
                .iter()
                .map(|(name, tools)| {
                    (
                        name.clone(),
                        stand_in(
                            name,
                            tools,
                            bin,
                            &harness,
                            mise.as_ref().map_err(|why| *why),
                        ),
                    )
                })
                .collect()
        };
        // A folder for each set of stand-ins, named for what they say, so chats whose repositories
        // declare different tools never see each other's, and a start never changes a running one's.
        let said = texts(Path::new(""))
            .into_iter()
            .fold(String::new(), |all, (name, text)| {
                all + &name + "\n" + &text
            });
        let bin = ours.join(digest_of(&said));
        Self {
            stand_ins: texts(&bin),
            bin,
            env,
        }
    }

    /// Writes the stand-ins and makes mise's empty config folder, outside the sandbox, before the
    /// chat starts; or the one sentence why the chat does not start. No chat writes there, so a
    /// link there is not one purlis follows.
    pub fn write(&self) -> Result<(), String> {
        let failed = |path: &Path, err: &dyn std::fmt::Display| {
            format!(
                "purlis could not write {} for the tools this project declares ({err}), so \
                 nothing was started.",
                path.display()
            )
        };
        static WROTE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
        {
            let mut wrote = WROTE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if wrote.contains(&self.bin) {
                return Ok(());
            }
            wrote.push(self.bin.clone());
        }
        let ours = self.bin.parent().unwrap_or(&self.bin);
        for folder in [ours, &ours.join(CONFIG), &self.bin] {
            std::fs::create_dir_all(folder).map_err(|err| failed(folder, &err))?;
            if super::caches::is_linked(folder) {
                return Err(failed(folder, &"it is a link"));
            }
        }
        // In use from now, so no other start takes it away as unused.
        mark_used(&self.bin);
        for (name, text) in &self.stand_ins {
            let path = self.bin.join(name);
            // Left as it is where it is right: another chat may be running it.
            if std::fs::read(&path).is_ok_and(|had| had == text.as_bytes()) {
                continue;
            }
            super::caches::write_beside(&path, text.as_bytes(), 0o755)
                .map_err(|err| failed(&path, &err))?;
        }
        remove_unused(ours, &self.bin, std::time::SystemTime::now());
        Ok(())
    }

    /// Adds the stand-ins to a chat's line: their folder, on the `PATH` after
    /// what purlis already puts first there (the persona's tools and the forge route's).
    pub(super) fn arm(&self, env: &mut Vec<(String, String)>) {
        let first = super::tools::FIRST_ON_PATH;
        let bin = self.bin.display().to_string();
        match env.iter_mut().find(|(key, _)| key == first) {
            Some((_, dirs)) => *dirs = format!("{dirs}:{bin}"),
            None => env.push((first.to_owned(), bin)),
        }
    }

    /// **Points a Claude Code chat at a file that puts `env`'s first folders first again before
    /// each command**, after the shell's own start files, which may put a version manager's
    /// folder before them. In place of the persona's file, whose folder is among them. In the
    /// cache home, where no chat writes, and named for what it says.
    pub(super) fn before_each_command(
        &self,
        env: &mut Vec<(String, String)>,
    ) -> Result<(), String> {
        let Some(folders) = env
            .iter()
            .find(|(key, _)| key == super::tools::FIRST_ON_PATH)
            .map(|(_, folders)| folders.clone())
        else {
            return Ok(());
        };
        let text = format!(
            "# Written by purlis as a chat starts (#10270). Claude Code reads this before each\n\
             # command (CLAUDE_ENV_FILE): the chat's own tools go first, after the shell's start\n\
             # files. Edits here are overwritten.\n\
             PATH={}:\"$PATH\"\nexport PATH\n",
            super::tunnel::sh_quoted(&folders)
        );
        let file = self
            .bin
            .with_file_name(format!("{}{CLAUDE_ENV}", digest_of(&text)));
        super::caches::write_beside(&file, text.as_bytes(), 0o644).map_err(|err| {
            format!(
                "purlis could not write {} for the tools this project declares ({err}), so \
                 nothing was started.",
                file.display()
            )
        })?;
        env.retain(|(key, _)| key != super::tools::CLAUDE_ENV_FILE);
        env.push((
            super::tools::CLAUDE_ENV_FILE.to_owned(),
            file.display().to_string(),
        ));
        Ok(())
    }
}

/// The ending of the file a Claude Code chat reads before each command, after its digest.
const CLAUDE_ENV: &str = ".claude-env.sh";

/// Sets the time of the stand-ins' folder `bin` to now, which says when a chat last started with
/// them ([`remove_unused`]). Best effort: one that keeps its old time is written again when missed.
fn mark_used(bin: &Path) {
    let now = std::time::SystemTime::now();
    let _ = std::fs::File::open(bin).and_then(|folder| folder.set_modified(now));
}

/// **Takes away the stand-ins and files in `ours` no chat has started with for as long as a gone
/// project's homes are kept** ([`crate::leftovers::HOME_IDLE`]): each change of what a project
/// declares, and each new mise, makes a folder of its own. Never `bin`, nor anything that is not
/// named for a digest. Best effort: what cannot be removed is tried at the next start.
fn remove_unused(ours: &Path, bin: &Path, now: std::time::SystemTime) {
    for entry in std::fs::read_dir(ours).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        let digest = name.strip_suffix(CLAUDE_ENV).unwrap_or(&name);
        let Ok(meta) = entry.metadata() else { continue };
        let idle = meta
            .modified()
            .ok()
            .and_then(|then| now.duration_since(then).ok())
            .is_some_and(|idle| idle > crate::leftovers::HOME_IDLE);
        if !idle
            || path == bin
            || digest.len() != DIGEST
            || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            continue;
        }
        let _ = if meta.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

/// How long a name [`digest_of`] gives is.
const DIGEST: usize = 32;

/// A short name for `text`.
fn digest_of(text: &str) -> String {
    crate::skills::source::review::sha256(text.as_bytes())
        .trim_start_matches("sha256:")
        .chars()
        .take(DIGEST)
        .collect()
}

/// **The folder of the stand-ins of the project at `root` on `machine`**: what a run that is
/// handed a vault's value takes no program from ([`crate::secrets::brokered`]). A stand-in runs
/// what the project's own files say, which its chats write.
pub fn folder_of(machine: &Machine, root: &Path) -> Option<PathBuf> {
    Some(super::caches::root_of(machine, root)?.join(OURS))
}

impl super::Applied {
    /// **This sandbox for a chat of the harness `program` in `cwd` on `machine`, a native host,
    /// with the tools its project declares** ([`self`]). As it was where the project declares none,
    /// or there is no data home to write a stand-in in.
    #[must_use]
    pub fn with_project_tools(mut self, machine: &Machine, cwd: &Path, program: &str) -> Self {
        let Some(declared) = declared(&self.root, cwd) else {
            return self;
        };
        let Some(home) = super::caches::root_of(machine, &self.root) else {
            return self;
        };
        let folder = split_in(&home.join(DIR), self.level(), self.persona.as_deref());
        let mise = if machine.os == super::Os::MacOs {
            Err(WhyNot::Mac)
        } else if self.level() == super::Level::Floor {
            Err(WhyNot::Floor)
        } else if self.caches.is_none() {
            Err(WhyNot::NoRegistries)
        } else {
            let search = crate::programs::search_dirs_from(
                machine.env.get("PATH").as_deref().map(std::ffi::OsStr::new),
                machine.home.as_deref(),
            );
            let writes = self.chat_writes(&super::At {
                cwd: Some(cwd),
                ..super::At::default()
            });
            mise_in(&search, &writes).and_then(|mise| Ok((mise, folder.ok_or(WhyNot::NoFolder)?)))
        };
        match &mise {
            Ok((_, (dir, above))) => self.each_cache_home(|caches| {
                // A tool's archive may ship any name a program run later loads, as a crate's may
                // ([`super::caches::UNPACKED`]); and mise clones the builders of some tools
                // into its cache.
                caches.unpacked.push(dir.join("data"));
                caches.unpacked.push(dir.join("cache"));
                caches.above.extend(above.iter().cloned());
                caches.trees.push(dir.clone());
            }),
            Err(why) => tracing::warn!(
                "purlis: a chat's project declares its own tools, and {}; it uses the machine's own",
                why.said()
            ),
        }
        self.project_tools = Some(Box::new(ProjectTools::of(
            &home,
            &self.root,
            &declared,
            program,
            mise.as_ref()
                .map(|(mise, (dir, _))| (mise.as_path(), dir.as_path())),
        )));
        self
    }

    /// Changes the project's cache home everywhere this sandbox names it: what is made before the
    /// chat starts, what its wrap lets it write, and what a command run for it is held to.
    fn each_cache_home(&mut self, change: impl Fn(&mut super::caches::CacheHome)) {
        let wrapped = match &mut *self.form {
            super::Form::ClaudeWrapped(wrap) => wrap.widened.caches.as_mut(),
            super::Form::Codex(wrap) => wrap.widened.caches.as_mut(),
            super::Form::Opencode(wrap) => wrap.widened.caches.as_mut(),
            super::Form::ClaudeCode(_) => None,
        };
        for caches in wrapped
            .into_iter()
            .chain(self.caches.as_deref_mut())
            .chain(self.confines.widened.caches.as_mut())
        {
            change(caches);
        }
    }

    /// The stand-ins this chat is given ([`Self::with_project_tools`]).
    pub fn project_tools(&self) -> Option<&ProjectTools> {
        self.project_tools.as_deref()
    }
}

#[cfg(all(test, unix))]
mod tests;
