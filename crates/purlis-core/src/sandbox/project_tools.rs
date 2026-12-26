// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tools a project declares, on a native host** (#10270): a chat on a machine that runs
//! chats without a container finds the Node its repository's `mise.toml` or `.tool-versions`
//! names, installed by the machine's own mise the first time the chat runs it.
//!
//! **A stand-in for each declared tool, written by purlis** ([`ProjectTools`]). Each is a few lines
//! of shell named for the command (`node`, `npm`), in a folder of the project's cache home no chat
//! writes, on the chat's `PATH` before the machine's own folders. It runs the command through
//! `mise exec`, which installs what is missing first. So nothing is downloaded at the start, and
//! **the install runs inside the chat's own sandbox**: its proxy judges every host a download
//! asks for, and one the policy does not allow is refused and told as any other.
//!
//! **mise never runs outside the sandbox.** A `mise.toml` is code of the repository's. purlis reads
//! the names of the tools in it and nothing else, and a stand-in that finds it can write its own
//! file is outside the sandbox and runs the machine's own command instead ([`stand_in`]).
//!
//! **What mise installs is in the project's cache home** ([`DIR`]), as its package caches are: only
//! that project's sandboxed chats write it, and it is outside purlis's own installed version, so a
//! second chat and a newer purlis find it there.
//!
//! **Where the declared tools cannot be had, the chat is told and uses the machine's own**
//! ([`WhyNot`]): the stand-in says so once in a chat, then runs the machine's command. A tool the
//! project does not declare has no stand-in and is the machine's own.
//!
//! A tool whose commands purlis does not know ([`commands_of`]) is reached as `mise exec -- <name>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Machine;

/// mise's folder in the project's cache home: what it installs, its downloads and its state.
pub const DIR: &str = "mise";

/// purlis's own folder in the cache home, which no chat writes: the stand-ins, a folder for each
/// set of them, and [`CONFIG`].
pub const OURS: &str = "project-tools";

/// The empty folder, in [`OURS`], that mise reads its global config from: neither the person's nor
/// one a chat wrote.
pub const CONFIG: &str = "config";

/// The files that declare a project's tools, by the name mise reads each under.
pub const DECLARING: [&str; 3] = ["mise.toml", ".mise.toml", ".tool-versions"];

/// What a repository's folders declare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The commands of the declared tools, each with the names of the tools that have it, as mise
    /// is asked for them. mise's own has none.
    pub commands: BTreeMap<String, BTreeSet<String>>,
}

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
    /// A chat in the basic sandbox has no cache home on Linux (#10320).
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
    /// The variables that point mise at the project's folders. Empty where mise is not used.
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
/// for a name that is no plain command, or one in [`NEVER`].
pub fn commands_of(tool: &str) -> Vec<String> {
    let plain = tool.split('[').next().unwrap_or_default();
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

/// The names of the tools `text`, the declaring file `name`, declares: the keys of its `tools`
/// table, or each line's first word. None of one that cannot be read as what it is.
fn tools_in(name: &str, text: &str) -> Vec<String> {
    if name == ".tool-versions" {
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
    let mut commands: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for tool in folders.iter().flat_map(|folder| tools_of(folder)) {
        for command in commands_of(&tool) {
            if commands.len() < MOST_COMMANDS || commands.contains_key(&command) {
                commands.entry(command).or_default().insert(tool.clone());
            }
        }
    }
    if commands.is_empty() {
        return None;
    }
    commands.insert(MISE.to_owned(), BTreeSet::new());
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
    if !owned_here(&real) || !real.parent().is_some_and(owned_here) {
        return Err(WhyNot::WrittenByOthers(real));
    }
    Ok(real)
}

/// Whether `path` is root's or this account's, and nobody else may write it.
#[cfg(unix)]
fn owned_here(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let me = rustix::process::getuid().as_raw();
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.mode() & 0o022 == 0 && (meta.uid() == 0 || meta.uid() == me))
}

#[cfg(not(unix))]
fn owned_here(_path: &Path) -> bool {
    false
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
            Self::WrittenByOthers(mise) | Self::AnothersAccount(mise) => {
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

/// **The stand-in for `command`, in the folder `bin`**: with mise, `command` through `mise exec`,
/// what the folder it is run in declares installed first where it is missing; without, a word of
/// why the first time, and the machine's own.
///
/// Its own folder comes off the `PATH` first, so neither mise nor the machine's command finds the
/// stand-in again. **Then it asks whether it could write itself**: no chat can, so one that can is
/// outside the sandbox, where nothing of the repository's may run, and it runs the machine's own.
/// The file is opened to add to it and nothing is added.
///
/// **It is the machine's own for the harness itself** (`harness`, the program the chat is): one
/// installed through npm starts with `#!/usr/bin/env node`, and the Node a project declares is for
/// its code, not for the harness.
///
/// The install is asked for in words, not left to `mise exec`, which passes over a missing tool
/// where nobody is at a terminal. One that fails is said each time, with the machine's own run: a
/// chat never gets another version than the declared one unsaid.
fn stand_in(command: &str, bin: &Path, harness: &str, mise: Result<&Path, &WhyNot>) -> String {
    let quoted = |path: &Path| super::tunnel::sh_quoted(&path.display().to_string());
    let once = |why: &WhyNot| {
        format!(
            "told=\"${{TMPDIR:-/tmp}}/{TOLD}\"\n\
             if [ ! -e \"$told\" ]; then\n\
             (: >\"$told\") 2>/dev/null\n\
             echo {} >&2\n\
             fi\n\
             exec {command} \"$@\"\n",
            super::tunnel::sh_quoted(&format!(
                "purlis: this project declares its own tools, and {}. Until then this chat uses \
                 the machine's own {command}.",
                why.said()
            ))
        )
    };
    let runs = match mise {
        Ok(mise) => {
            let program = quoted(mise);
            // Gone while the chat runs, as a package manager's upgrade takes a version's folder.
            let gone = format!("if [ ! -x {program} ]; then\n{}fi\n", once(&WhyNot::NoMise));
            if command == MISE {
                format!("{gone}exec {program} \"$@\"\n")
            } else {
                format!(
                    "{gone}\
                     if ! {program} which {command} >/dev/null 2>&1; then\n\
                     if ! {program} install </dev/null >&2; then\n\
                     echo {} >&2\n\
                     exec {command} \"$@\"\n\
                     fi\n\
                     fi\n\
                     exec {program} exec -- {command} \"$@\"\n",
                    super::tunnel::sh_quoted(&format!(
                        "purlis: mise could not install what this project declares, so this is \
                         the machine's own {command}, which may be another version."
                    ))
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
         path=\n\
         while [ -n \"$rest\" ]; do\n\
         dir=${{rest%%:*}}\n\
         rest=${{rest#*:}}\n\
         [ \"$dir\" = \"$here\" ] || [ -z \"$dir\" ] || path=$path${{path:+:}}$dir\n\
         done\n\
         PATH=$path\n\
         export PATH\n\
         # Only outside the chat's sandbox could this file be written: nothing of the project's\n\
         # runs there.\n\
         if (: >>\"$here/{command}\") 2>/dev/null; then\n\
         exec {command} \"$@\"\n\
         fi\n\
         # The harness's own interpreter is the machine's.\n\
         case ${{1-}} in\n\
         {harness}) exec {command} \"$@\" ;;\n\
         esac\n\
         {runs}",
        here = quoted(bin),
    )
}

impl ProjectTools {
    /// The stand-ins for `declared` in the cache home `home` of the project at `root`, run through
    /// `mise` or, where there is none to run, saying why; for a chat of the harness `program`.
    fn of(
        home: &Path,
        root: &Path,
        declared: &Declared,
        program: &str,
        mise: Result<&Path, &WhyNot>,
    ) -> Self {
        let harness = harness_pattern(program);
        let ours = home.join(OURS);
        let texts = |bin: &Path| -> Vec<(String, String)> {
            declared
                .commands
                .iter()
                .map(|(name, _)| (name.clone(), stand_in(name, bin, &harness, mise)))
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
        let env = if mise.is_ok() {
            let dir = home.join(DIR);
            let root = super::real(root);
            let mut env: Vec<(&str, PathBuf)> = vec![
                ("MISE_DATA_DIR", dir.join("data")),
                ("MISE_CACHE_DIR", dir.join("cache")),
                ("MISE_STATE_DIR", dir.join("state")),
                ("MISE_CONFIG_DIR", ours.join(CONFIG)),
                // The project's own files are read without a question, which no chat could answer:
                // they run only inside its sandbox, as its other code does.
                ("MISE_TRUSTED_CONFIG_PATHS", root.clone()),
            ];
            // And none above the project is looked for.
            env.extend(
                root.parent()
                    .map(|above| ("MISE_CEILING_PATHS", above.to_path_buf())),
            );
            env.into_iter()
                .map(|(name, value)| (name.to_owned(), value.display().to_string()))
                .chain([
                    ("MISE_YES".to_owned(), "1".to_owned()),
                    // Versions are looked up where the tool itself is had, never at mise's own
                    // host, which nobody was told of.
                    ("MISE_USE_VERSIONS_HOST".to_owned(), "0".to_owned()),
                ])
                .collect()
        } else {
            Vec::new()
        };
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
        let ours = self.bin.parent().unwrap_or(&self.bin);
        for folder in [ours, &ours.join(CONFIG), &self.bin] {
            std::fs::create_dir_all(folder).map_err(|err| failed(folder, &err))?;
            if super::caches::is_linked(folder) {
                return Err(failed(folder, &"it is a link"));
            }
        }
        for (name, text) in &self.stand_ins {
            let path = self.bin.join(name);
            // Left as it is where it is right: another chat may be running it.
            if std::fs::read(&path).is_ok_and(|had| had == text.as_bytes()) {
                continue;
            }
            super::caches::write_beside(&path, text.as_bytes(), 0o755)
                .map_err(|err| failed(&path, &err))?;
        }
        Ok(())
    }

    /// Adds the stand-ins to a chat's line: mise's variables, and their folder on the `PATH` after
    /// what purlis already puts first there (the persona's tools and the forge route's).
    pub(super) fn arm(&self, env: &mut Vec<(String, String)>) {
        env.retain(|(key, _)| !self.env.iter().any(|(set, _)| set == key));
        env.extend(self.env.iter().cloned());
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
            .with_file_name(format!("{}.claude-env.sh", digest_of(&text)));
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

/// A short name for `text`.
fn digest_of(text: &str) -> String {
    crate::skills::source::review::sha256(text.as_bytes())
        .trim_start_matches("sha256:")
        .chars()
        .take(32)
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
        let mise = if self.level() == super::Level::Floor {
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
            mise_in(&search, &writes)
        };
        match &mise {
            Ok(_) => self.each_cache_home(|caches| {
                let dir = caches.root.join(DIR);
                // A tool's archive may ship any name a program run later loads, as a crate's may
                // ([`super::caches::CARGO_UNPACKED`]); and mise clones the builders of some tools
                // into its cache.
                caches.unpacked.push(dir.join("data"));
                caches.unpacked.push(dir.join("cache"));
                caches.trees.push(dir);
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
            mise.as_deref(),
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
