// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The repository configuration a declared tool's run reads** (#3868): only the person's.
//!
//! A run starts in the chat's folder with an environment of its own (#3419), but git, and the
//! forge command lines through it, still read the repository that folder is in: its config, the
//! files that config includes, its hooks, and glab's own settings kept in its git folder. A
//! chat that could write any of them could have the run start its code beside the tool's value.
//! So a run goes ahead only where each of them is out of a chat's reach: outside every folder a
//! chat may write, or in the project, where class 5 holds them from every chat (ADR 0067 §5),
//! and never in a temporary folder, where nothing holds them. And git is then held to the
//! repository judged ([`Pin`]): a folder a chat swaps, or a `.git` it plants, after the
//! judgement is never the one git reads. Judged before any value is read, as a run's arguments
//! are ([`super::allows`]). Each is judged by the path git is given, by every link on the way to it
//! and by where the last one leads ([`as_the_kernel_reads`]), since that is what git reads.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// The deepest a config's includes are followed, as git's own limit.
const DEEPEST: usize = 10;

/// The most links followed on the way to one file, as the kernel's own limit.
const MOST_LINKS: usize = 40;

/// The files of a git folder git reads settings or code from, which class 5 holds.
const SETTINGS: &[&str] = &[
    "config",
    "config.worktree",
    "hooks",
    "commondir",
    "info/attributes",
    "objects/info/alternates",
];

/// **The repository a run's git is held to** ([`held`]): the git folder judged and its work
/// tree, or none where the run's folder is in no repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    git: Option<PathBuf>,
    work_tree: Option<PathBuf>,
}

impl Pin {
    /// **The variables the run starts with**, so git reads the repository judged and no other:
    /// `GIT_DIR` and `GIT_WORK_TREE` naming it; or `GIT_DIR` naming nothing where there is no
    /// repository, or where the run `clones` (git would make the new repository in the judged
    /// one's place), so git finds none.
    pub fn env(&self, clones: bool) -> Vec<(String, String)> {
        let nothing = if cfg!(windows) { "NUL" } else { "/dev/null" };
        match (&self.git, clones) {
            (Some(git), false) => {
                let mut env = vec![("GIT_DIR".to_owned(), git.display().to_string())];
                if let Some(top) = &self.work_tree {
                    env.push(("GIT_WORK_TREE".to_owned(), top.display().to_string()));
                }
                env
            }
            _ => vec![("GIT_DIR".to_owned(), nothing.to_owned())],
        }
    }
}

/// **Whether a run in `folder` reads only repository configuration the person controls**, for
/// a project at `root` whose chats may write `writable` (and the temporary folders): the
/// repository its git is then held to, or the sentence naming what a chat could have written.
/// `glab` says the run's program is glab, which also reads its own settings from the git
/// folder. The folder is judged as the kernel names it, its links followed.
pub fn held(folder: &Path, root: &Path, writable: &[PathBuf], glab: bool) -> Result<Pin, String> {
    let reach = Reach { root, writable };
    let folder = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    let Some(found) = repository_of(&folder)? else {
        return Ok(Pin {
            git: None,
            work_tree: None,
        });
    };
    let mut git_folders = vec![found.git.clone()];
    if let Some(common) = common_of(&found.git) {
        git_folders.push(common);
    }
    for git in &git_folders {
        reach.held(git, "its git folder", true)?;
        for file in SETTINGS {
            reach.held(&git.join(file), "the repository's settings", false)?;
        }
        reach.hooks(&git.join("hooks"))?;
        if glab && git.join("glab-cli").exists() {
            return Err(refused(
                &git.join("glab-cli"),
                "holds glab's own settings for the repository, which a chat can write; move \
                 them to the person's own glab settings",
            ));
        }
    }
    let common = git_folders.last().cloned().unwrap_or(found.git.clone());
    for config in [common.join("config"), found.git.join("config.worktree")] {
        reach.config(&config, &found.top, 0)?;
    }
    Ok(Pin {
        work_tree: (!found.bare).then(|| found.top.clone()),
        git: Some(found.git),
    })
}

/// The folders a chat may write, as a run judges a repository's files.
struct Reach<'a> {
    root: &'a Path,
    writable: &'a [PathBuf],
}

impl Reach<'_> {
    /// Whether `path` is out of a chat's reach: outside every folder it may write, or in the
    /// project, out of the temporary folders, where class 5 holds it. A git folder (`folder`)
    /// in the project is held where it is held itself or its settings are ([`SETTINGS`], each
    /// judged in turn by the caller).
    ///
    /// And the same of each link the kernel follows on the way to it, and of where the last one
    /// leads: a held name that is a link to what a chat may write is no more held than that is.
    /// The links are judged first, so the refusal names both ends of one.
    fn held(&self, path: &Path, what: &str, folder: bool) -> Result<(), String> {
        let Some((links, end)) = as_the_kernel_reads(path) else {
            return Err(refused(path, "is a link that leads nowhere git can read"));
        };
        // Each where it lies, not what it leads to, in the letter case the disk keeps.
        let lies = |link: &Path| match (link.parent(), link.file_name()) {
            (Some(folder), Some(name)) => crate::sandbox::real(folder).join(name),
            _ => link.to_path_buf(),
        };
        if let Some(link) = links
            .iter()
            .find(|link| !self.out_of_reach(&lies(link), false))
        {
            return Err(refused(
                link,
                &format!("is {what}, or a link on the way to it, in a folder a chat may write"),
            ));
        }
        if !links.is_empty() && !self.out_of_reach(&crate::sandbox::real(&end), folder) {
            return Err(format!(
                "{} is {what} and links to {}, which a chat may write, so a run with a vault's \
                 value never starts here, where a chat could have it run code of its own beside \
                 the value. Put a copy of what it links to in place of the link, or run it in your \
                 own terminal, where purlis limits nothing.",
                lexical(path).display(),
                end.display()
            ));
        }
        self.held_as_written(path, what, folder)
    }

    /// Whether `path`, as the kernel names it, is out of a chat's reach by where it lies.
    fn out_of_reach(&self, path: &Path, folder: bool) -> bool {
        let root = crate::sandbox::real(self.root);
        let below = |dirs: &[PathBuf]| {
            dirs.iter()
                .any(|dir| path.starts_with(crate::sandbox::real(dir)))
        };
        let in_project = path.starts_with(&root);
        let in_temps = below(&super::temp_folders());
        if in_temps {
            return false;
        }
        if !in_project {
            return !below(self.writable);
        }
        held_by_class_5(&root, path) || (folder && held_by_class_5(&root, &path.join("config")))
    }

    /// Each hook in `folder` that is a link, held ([`Self::held`]): git runs what it leads to. And
    /// in the folder above one named `_`: that is husky's, whose hooks run the ones above it.
    fn hooks(&self, folder: &Path) -> Result<(), String> {
        self.linked_hooks(folder)?;
        match folder.parent() {
            Some(above) if folder.file_name().is_some_and(|name| name == "_") => {
                self.linked_hooks(above)
            }
            _ => Ok(()),
        }
    }

    /// [`Self::hooks`], of `folder` alone. A folder that is not there, or is a file
    /// (`/dev/null`, which turns hooks off), has none; one that cannot be read is refused.
    fn linked_hooks(&self, folder: &Path) -> Result<(), String> {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        let unread = |_| refused(folder, "is a hooks folder purlis cannot read");
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(why) if matches!(why.kind(), NotFound | NotADirectory) => return Ok(()),
            Err(why) => return Err(unread(why)),
        };
        for entry in entries {
            let entry = entry.map_err(unread)?;
            if entry.file_type().map_err(unread)?.is_symlink() {
                self.held(&entry.path(), "a hook of the repository's", false)?;
            }
        }
        Ok(())
    }

    /// [`Self::held`], of `path` as it is written.
    fn held_as_written(&self, path: &Path, what: &str, folder: bool) -> Result<(), String> {
        let path = lexical(path);
        let temps = super::temp_folders();
        let mut written: Vec<PathBuf> = vec![self.root.to_path_buf()];
        written.extend(self.writable.iter().cloned());
        written.extend(temps.iter().cloned());
        if !super::inside_any(&path, &written) {
            return Ok(());
        }
        let in_project = super::inside_any(&path, &[self.root.to_path_buf()])
            && !super::inside_any(&path, &temps);
        if in_project
            && (held_by_class_5(self.root, &path)
                || (folder && held_by_class_5(self.root, &path.join("config"))))
        {
            return Ok(());
        }
        Err(refused(
            &path,
            &format!("is {what}, in a folder a chat may write"),
        ))
    }

    /// Each file `config` includes, and the hooks folder it names, held ([`Self::held`]), and
    /// the files it includes judged in turn. `top` is the folder a relative hooks folder is
    /// read from.
    fn config(&self, config: &Path, top: &Path, depth: usize) -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(config) else {
            return Ok(());
        };
        if depth > DEEPEST {
            return Err(refused(
                config,
                "includes more configs in turn than git reads",
            ));
        }
        let beside = config.parent().unwrap_or(Path::new("/"));
        let mut section = String::new();
        for line in text.lines() {
            let mut line = line.trim();
            if let Some(header) = line.strip_prefix('[') {
                section = header
                    .split([']', ' ', '\t', '"', '.'])
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                // A key may follow its section's header on the same line.
                line = header.split_once(']').map_or("", |(_, rest)| rest.trim());
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = unquoted(value);
            if value.is_empty() {
                continue;
            }
            if names_a_program(&section, &key) {
                self.program(config, &section, &key, &value)?;
            // `~` is the run's own home, which holds nothing of the chat's.
            } else if value.starts_with('~') {
                continue;
            } else if (section == "include" || section == "includeif") && key == "path" {
                let included = beside.join(&value);
                self.held(&included, "a config the repository's includes", false)?;
                self.config(&included, top, depth + 1)?;
            } else if section == "core" && key == "hookspath" {
                let hooks = top.join(&value);
                self.held(&hooks, "the repository's hooks folder", false)?;
                self.hooks(&hooks)?;
            }
        }
        Ok(())
    }

    /// Each path in the program `section.key`'s `value` names, held ([`Self::held`]): a path
    /// from `/` must be out of a chat's reach, and one read against the folder git runs in (`./x`,
    /// `tools/x`, `$VAR/x`), which a chat can write, is refused. A word with no `/` is a name the
    /// run's own search path finds, which holds no folder a chat writes.
    fn program(&self, config: &Path, section: &str, key: &str, value: &str) -> Result<(), String> {
        let words = value
            .trim_start_matches('!')
            .split(|c: char| c.is_whitespace() || ";|&(){}<>'\"`=".contains(c))
            .filter(|word| word.contains('/'));
        for word in words {
            if word.starts_with('~') {
                continue;
            }
            if word.starts_with('/') {
                self.held(
                    Path::new(word),
                    &format!("a program the repository's config names ({section}.{key})"),
                    false,
                )?;
                continue;
            }
            return Err(refused(
                config,
                &format!(
                    "names {word:?} for git to run ({section}.{key}), a path read against the \
                     folder git runs in, which a chat may write"
                ),
            ));
        }
        Ok(())
    }
}

/// **Whether `section.key` names a program git runs** (or a file it hands one), from git's own
/// documented keys: a filter's, a diff's and a merge driver's programs, a credential helper, the
/// file system monitor, the ssh, editor, pager, askpass and proxy programs, a signer, an alias
/// (which runs a shell with `!`, or git with options that may name one), a trailer's command, a
/// remote's other end, and the tools `difftool`, `mergetool`, `help` and `send-email` start.
/// `key` and `section` as [`Reach::config`] reads them, lowercased.
fn names_a_program(section: &str, key: &str) -> bool {
    matches!(
        (section, key),
        ("filter", "clean" | "smudge" | "process")
            | ("diff", "textconv" | "command" | "external")
            | ("merge", "driver")
            | ("credential", "helper")
            | (
                "core",
                "fsmonitor"
                    | "sshcommand"
                    | "editor"
                    | "pager"
                    | "askpass"
                    | "gitproxy"
                    | "alternaterefscommand"
            )
            | ("sequence", "editor")
            | ("pager" | "alias", _)
            | ("gpg", "program" | "defaultkeycommand")
            | ("trailer", "cmd" | "command")
            | ("remote", "uploadpack" | "receivepack" | "vcs")
            | ("interactive", "difffilter")
            | ("web", "browser")
            | ("browser" | "difftool" | "mergetool" | "man", "cmd" | "path")
            | ("sendemail", "sendmailcmd" | "smtpserver")
            | ("gc", "recentobjectshook")
    )
}

/// Whether `path` is where class 5 holds it from every chat in the project at `root`
/// ([`crate::sandbox::PLANTED`], by name: a `.git` folder's settings, `.husky`, `.githooks`,
/// a `.gitconfig`…), which on Linux it does not for a package's in a `node_modules` (#10344); or,
/// for a submodule's git folder at any depth under `.git/modules`, one of
/// its [`SETTINGS`] or below its hooks.
fn held_by_class_5(root: &Path, path: &Path) -> bool {
    let packages = crate::sandbox::seatbelt::packages_on(crate::sandbox::Os::this());
    if crate::sandboxblock::is_held_by_name(root, path, packages) {
        return true;
    }
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let Some(at) = parts
        .windows(2)
        .position(|pair| pair == [".git", "modules"])
    else {
        return false;
    };
    let below = &parts[at + 2..];
    let joined = below.join("/");
    below.len() > 1
        && (SETTINGS
            .iter()
            .any(|file| joined.ends_with(&format!("/{file}")))
            || below.contains(&"hooks"))
}

/// A repository found from a folder: its git folder, the folder a relative hooks folder is
/// read from (its work tree's top, or the git folder of a bare one), and whether it is bare.
struct Found {
    git: PathBuf,
    top: PathBuf,
    bare: bool,
}

/// **The repository `folder` is in, as git finds it**: the nearest folder at or above it that
/// holds a `.git` folder, or a `.git` file naming one (read as git reads it: `gitdir: ` and the
/// rest, its line end aside), or that is a git folder itself (a bare repository, or inside a
/// `.git`), whatever git's `safe.bareRepository` says.
fn repository_of(folder: &Path) -> Result<Option<Found>, String> {
    for at in folder.ancestors() {
        let dot = at.join(".git");
        if std::fs::symlink_metadata(&dot).is_ok() {
            if dot.is_dir() {
                return Ok(Some(Found {
                    git: dot.canonicalize().unwrap_or(dot),
                    top: at.to_path_buf(),
                    bare: false,
                }));
            }
            let text = std::fs::read_to_string(&dot)
                .map_err(|_| refused(&dot, "is a `.git` that purlis cannot read"))?;
            let named = text
                .strip_prefix("gitdir: ")
                .map(|rest| rest.trim_end_matches(['\n', '\r']))
                .filter(|named| !named.is_empty() && !named.contains(['\n', '\r']));
            let Some(named) = named else {
                return Err(refused(&dot, "is a `.git` file that names no git folder"));
            };
            return Ok(Some(Found {
                git: lexical(&at.join(named)),
                top: at.to_path_buf(),
                bare: false,
            }));
        }
        if is_git_folder(at) {
            return Ok(Some(Found {
                git: at.to_path_buf(),
                top: at.to_path_buf(),
                bare: true,
            }));
        }
    }
    Ok(None)
}

/// Whether `folder` is a git folder: it holds `HEAD`, `objects` and `refs`.
fn is_git_folder(folder: &Path) -> bool {
    folder.join("HEAD").is_file() && folder.join("objects").is_dir() && folder.join("refs").is_dir()
}

/// The common git folder a branch folder's git folder `git` names in its `commondir`.
fn common_of(git: &Path) -> Option<PathBuf> {
    let named = std::fs::read_to_string(git.join("commondir")).ok()?;
    Some(lexical(&git.join(named.trim_end_matches(['\n', '\r']))))
}

/// `path` with its `.` and `..` resolved by name, as git reads a path it is given.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// **How the kernel reads `path`**: each link it follows on the way, by where that link lies, and
/// the path it ends at. What is not there is kept as written, so a link to nothing yet still says
/// where it leads. None past [`MOST_LINKS`].
fn as_the_kernel_reads(path: &Path) -> Option<(Vec<PathBuf>, PathBuf)> {
    let parts = |path: &Path| -> Vec<OsString> {
        path.components()
            .map(|part| part.as_os_str().to_owned())
            .collect()
    };
    let mut left: VecDeque<OsString> = parts(path).into();
    let (mut at, mut links) = (PathBuf::new(), Vec::new());
    while let Some(part) = left.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        let Ok(target) = std::fs::read_link(&next) else {
            at = next;
            continue;
        };
        links.push(next);
        if links.len() > MOST_LINKS {
            return None;
        }
        // A target from the root starts there again: joining a root leaves nothing before it.
        for part in parts(&target).into_iter().rev() {
            left.push_front(part);
        }
    }
    Some((links, at))
}

/// A config value without its quotes and any comment after it.
fn unquoted(value: &str) -> String {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('"') {
        return inner.split('"').next().unwrap_or_default().to_owned();
    }
    value
        .split([';', '#'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// git's own options, before its command, with which it reads a config, a git folder or a
/// work tree other than the repository judged, or runs a program the run names.
const GIT_ELSEWHERE: &[&str] = &[
    "-c",
    "-C",
    "--config-env",
    "--git-dir",
    "--work-tree",
    "--exec-path",
    "--namespace",
    "--super-prefix",
];

/// A command's long options that name a program git runs (`--upload-pack`, `--exec`…), a
/// template or a config for a new repository, wherever they stand. Short forms that mean
/// something else in another command (`-u`, `-x`, `-O`) are the person's `args` to allow.
const GIT_RUNS: &[&str] = &[
    "--upload-pack",
    "--receive-pack",
    "--exec",
    "--extcmd",
    "--template",
    "--config",
    "--open-files-in-pager",
];

/// The commands that carry on from state kept in the git folder (`rebase-merge/`,
/// `rebase-apply/`, `sequencer/`), whose todo can hold `exec` lines, and the words that carry on.
const SEQUENCER: &[&str] = &["rebase", "cherry-pick", "revert"];
const CARRIES_ON: &[&str] = &["--continue", "--skip", "--edit-todo"];

/// **Why a run of a declared git with `args` never runs with a vault's value**, if it does
/// not: one of [`GIT_ELSEWHERE`] before its command (alone, or joined to its value:
/// `-ckey=value`, `--git-dir=x`), one of [`GIT_RUNS`] anywhere, or a [`SEQUENCER`] command that
/// carries on ([`CARRIES_ON`]) from what its git folder holds, which a chat may have written.
pub fn refused_git(args: &[String]) -> Option<String> {
    let joined = |arg: &str, option: &str| {
        arg == option
            || arg.starts_with(&format!("{option}="))
            || (option.len() == 2 && arg.starts_with(option))
    };
    // git's own options stand before its command, the first argument that is not an option.
    let command = args
        .iter()
        .position(|arg| !arg.starts_with('-'))
        .unwrap_or(args.len());
    if args
        .get(command)
        .is_some_and(|word| SEQUENCER.contains(&word.as_str()))
        && let Some(word) = args[command..]
            .iter()
            .find(|arg| CARRIES_ON.contains(&arg.as_str()))
    {
        return Some(format!(
            "git runs with a vault's value only on what the person chose, and {word:?} carries \
             on from steps kept in the repository's git folder, which a chat may have written, \
             so nothing ran; run it in your own terminal, where purlis limits nothing."
        ));
    }
    let odd = args.iter().enumerate().find(|(at, arg)| {
        (*at < command && GIT_ELSEWHERE.iter().any(|option| joined(arg, option)))
            || GIT_RUNS.iter().any(|option| joined(arg, option))
    })?;
    Some(format!(
        "git runs with a vault's value only in the repository purlis judged, and {:?} names a \
         config, a git folder or a program of its own, so nothing ran; run it in your own \
         terminal, where purlis limits nothing.",
        odd.1
    ))
}

/// The sentence a refused run is answered with.
fn refused(path: &Path, why: &str) -> String {
    format!(
        "{} {why}, so a run with a vault's value never starts here, where a chat could have \
         it run code of its own beside the value. Run it in the project's own clone, in a folder \
         outside any repository, or in your own terminal, where purlis limits nothing.",
        path.display()
    )
}
