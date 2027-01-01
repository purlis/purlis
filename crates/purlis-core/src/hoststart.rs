// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A start the session host composes itself** (#2171), and the one adapter from a start to the
//! program it runs that both binaries' hosts use (#2174).
//!
//! A start the window composed comes with its `launch`, and is run by its words
//! ([`crate::chatspec::from_launch`]). A start with no launch names only its persona, its
//! profile, its workspace, the conversation it resumes, its first message and whether the person
//! opted it out of the sandbox. The host composes the launch the window would have, with the
//! code the window runs: [`crate::start::ready`] decides the profile, the persona and the
//! sandbox, the harness is armed as the window arms it, and its line and environment are made
//! as the window makes them. Then it is run by the same adapter.
//!
//! **Only what the project's own files and this machine allow.** A peer names things; every
//! one of them is looked up here and checked by the gates the window's start passes: a profile
//! this machine declares and the person approved, a persona the project has, a workspace folder
//! inside the project reached through no link. The sandbox is the project's and this machine's,
//! with no grant of the window's: a start made here is [`crate::sandbox::Made::Unnamed`], so a
//! person's own level of `off` is never taken at it.
//!
//! **Fail closed where the window would ask or hear.** A profile that is handed a key or a
//! cloud's credentials is refused but at its project's home ([`Beside::is_its_home`], #10618):
//! credentials are read where the window starts its program or the home does, and never pass in a
//! launch. A confinement is started by the host as the program's own, and its
//! proxy asks nobody, unless the start named it to the window's link: then the window hears it
//! and answers its asks (#2407). A person's opt-out is written in the host's event
//! log under the start's own run before anything runs, or the start is refused. A first message
//! the harness takes on no line of its own is refused, never dropped.

use std::path::{Path, PathBuf};

use purlis_session_protocol::session::{self, Launch, ProgramKind, StartProgram};

use crate::engine::Size;
use crate::harness::{Harness, StateHooks};
use crate::session::Spec;

/// What purlis ships that a chat is armed with: the binary its hooks run, the plugin a Claude
/// Code chat loads, and the git hooks every harness chat commits through. Found by the binary
/// that hosts.
#[derive(Debug, Clone, Default)]
pub struct Kit {
    pub binary: Option<PathBuf>,
    pub plugin: Option<PathBuf>,
    pub git_hooks: Option<crate::githooks::GitHooks>,
    /// Where the folders of links a chat is handed the plane's skills by are laid out
    /// ([`crate::skills::lay_out`]): `<app data>/skill-sets`, where purlis has a data folder.
    pub skill_sets: Option<PathBuf>,
    /// Where a chat's settings too long for its command line are kept ([`settings_in_a_file`]):
    /// `<app data>/chat-settings`, where purlis has a data folder.
    pub chat_settings: Option<PathBuf>,
    /// Where sandboxed chats' read-here folders are made ([`read_here_folder`]):
    /// `<app data>/read-here`, where purlis has a data folder.
    pub read_here: Option<PathBuf>,
}

impl Kit {
    /// Where each part of this kit lies, as a sandbox holds them
    /// ([`crate::sandbox::Applied::hold_kit`]).
    pub fn armed_with(&self) -> crate::sandbox::ArmedWith<'_> {
        crate::sandbox::ArmedWith {
            binary: self.binary.as_deref(),
            plugin: self.plugin.as_deref(),
            git_hooks: self.git_hooks.as_ref().map(crate::githooks::GitHooks::dir),
            skill_sets: self.skill_sets.as_deref(),
        }
    }

    /// What a host on this machine arms a chat with: purlis's own `binary`, the bundled
    /// `plugin` where it was found, and the git hooks the window wrote in its data folder at
    /// its launch, where they are.
    pub fn found(binary: Option<PathBuf>, plugin: Option<PathBuf>) -> Kit {
        let git_hooks = dirs::data_dir()
            .map(|data| data.join(crate::names::BUNDLE_ID.write).join(GIT_HOOKS))
            .filter(|dir| dir.is_dir())
            .map(|dir| crate::githooks::GitHooks::at(&dir));
        Kit {
            binary,
            plugin,
            git_hooks,
            skill_sets: skill_sets_here(),
            chat_settings: chat_settings_here(),
            read_here: read_here_here(),
        }
    }

    /// **What a host with no window arms a chat with** (`purlis serve`, #2447): its own
    /// `binary`, the plugin installed beside it ([`crate::plugin_install::bundle_beside`]: where
    /// a package or the runner image puts it), and purlis's git hooks, written now in `data`,
    /// its data folder, to run `binary`, as the window writes them at its launch. Where none is
    /// installed beside it, the kit has no plugin, and a sandboxed Claude Code chat is refused
    /// as it is anywhere the plugin is missing. Git hooks that cannot be written leave a chat's
    /// commits unscanned, and say so in the host's log.
    pub fn installed_beside(binary: PathBuf, data: &Path) -> Kit {
        let plugin = crate::plugin_install::bundle_beside(&binary);
        let dir = data.join(crate::names::BUNDLE_ID.write).join(GIT_HOOKS);
        let hooks = crate::githooks::GitHooks::at(&dir);
        let git_hooks = match hooks.write(&binary) {
            Ok(()) => Some(hooks),
            Err(why) if why.kind() == std::io::ErrorKind::Unsupported => None,
            Err(why) => {
                tracing::warn!(
                    "purlis: no git hooks at {} ({why}); a chat's commits will not be scanned \
                     for secrets",
                    dir.display()
                );
                None
            }
        };
        Kit {
            binary: Some(binary),
            plugin,
            git_hooks,
            skill_sets: Some(skill_sets_in(data)),
            chat_settings: Some(chat_settings_in(data)),
            read_here: Some(read_here_in(data)),
        }
    }

    /// [`Kit::installed_beside`] for this process: this binary, and this user's data folder.
    /// With no binary to name, it arms nothing, and a sandboxed chat is refused.
    pub fn installed_beside_this_binary() -> Kit {
        match (std::env::current_exe(), dirs::data_dir()) {
            (Ok(binary), Some(data)) => Kit::installed_beside(binary, &data),
            (binary, _) => Kit {
                binary: binary.ok(),
                plugin: None,
                git_hooks: None,
                skill_sets: None,
                chat_settings: None,
                read_here: None,
            },
        }
    }
}

/// The folder of the app's data folder the window writes purlis's git hooks in at its launch.
pub const GIT_HOOKS: &str = "git-hooks";

/// The folder of the app's data folder a chat's folder of links to the plane's skills is laid
/// out in ([`crate::skills::lay_out`]).
pub const SKILL_SETS: &str = "skill-sets";

/// [`SKILL_SETS`] in this user's app data folder, beside the git hooks the window writes there.
pub fn skill_sets_here() -> Option<PathBuf> {
    dirs::data_dir().map(|data| skill_sets_in(&data))
}

/// [`SKILL_SETS`] in the app data folder of the data home `data`: the one spelling of its path.
pub fn skill_sets_in(data: &Path) -> PathBuf {
    data.join(crate::names::BUNDLE_ID.write).join(SKILL_SETS)
}

/// The folder of the app's data folder chats' settings files are kept in, one folder per plane
/// by its clone key ([`settings_in_a_file`]).
pub const CHAT_SETTINGS: &str = "chat-settings";

/// [`CHAT_SETTINGS`] in this user's app data folder.
pub fn chat_settings_here() -> Option<PathBuf> {
    dirs::data_dir().map(|data| chat_settings_in(&data))
}

/// [`CHAT_SETTINGS`] in the app data folder of the data home `data`.
pub fn chat_settings_in(data: &Path) -> PathBuf {
    data.join(crate::names::BUNDLE_ID.write).join(CHAT_SETTINGS)
}

/// The folder of the app's data folder every sandboxed chat's read-here folder is in, one folder
/// per project by its clone key ([`read_here_folder`]).
pub const READ_HERE: &str = "read-here";

/// [`READ_HERE`] in this user's app data folder.
pub fn read_here_here() -> Option<PathBuf> {
    dirs::data_dir().map(|data| read_here_in(&data))
}

/// [`READ_HERE`] in the app data folder of the data home `data`.
pub fn read_here_in(data: &Path) -> PathBuf {
    data.join(crate::names::BUNDLE_ID.write).join(READ_HERE)
}

/// **A sandboxed chat's own read-here folder** (#9961, `secrets::readherespool`), made before the
/// chat runs: where its read of a vault in its own process is kept while no app listens, and the
/// one folder of that spool its sandbox lets it write ([`crate::sandbox::At::read_here`]). **The
/// one place it is made**, for a start the window composes and one the host composes alike.
///
/// `chat` is the chat's lasting id and `key` the prompt key minted for this start; `spool` is
/// where the folders go ([`Kit::read_here`]) and `socket` where its hooks report. `None`, and the
/// chat starts without it and keeps no line, where it lacks one of them, where that socket is not
/// a project's own (the host keeps no key a line could be checked under), on a pool's runner
/// (whose own disk no app reads), and where the folder could not be made, which is logged.
///
/// `persona` is the one the chat runs as, kept beside the keys the host checks its lines under and
/// never in the folder the chat writes, with the key of this start, which its lines are checked under
/// (`readherespool::keep_started_as`). Where that could not be kept, which is logged, no line of the
/// chat's would count, so it starts without the folder. `number` is the chat's in the project, where it
/// is dealt already: a window's start keeps it once it is (`readherespool::numbered`).
#[cfg(unix)]
pub fn read_here_folder(
    spool: Option<&Path>,
    root: &Path,
    chat: Option<&str>,
    key: Option<&crate::skillspan::PromptSalt>,
    socket: Option<&Path>,
    persona: Option<&str>,
    number: Option<u32>,
) -> Option<PathBuf> {
    use crate::hookwire::spool as hooks;
    use crate::secrets::readherespool;
    let (spool, chat, key) = (spool?, chat?, key?);
    let keys = hooks::dir_for(socket?);
    if !hooks::covered(&keys) || crate::sandbox::Machine::this().is_a_runner() {
        return None;
    }
    let folder = readherespool::ready(spool, root, chat, key)
        .inspect_err(|why| {
            tracing::warn!(
                "purlis: chat {chat}'s read-here folder was not made ({why}); a vault read it \
                 makes in its own process while no app listens leaves no line"
            );
        })
        .ok()?;
    if let Err(why) = readherespool::keep_started_as(&keys, &folder, key, persona, number) {
        tracing::warn!(
            "purlis: chat {chat}'s start was not kept beside its spool key ({why}), so it has no \
             read-here folder; a vault read it makes in its own process while no app listens leaves \
             no line"
        );
        return None;
    }
    Some(folder)
}

/// Where there is no unix socket no chat keeps such a line.
#[cfg(not(unix))]
pub fn read_here_folder(
    _spool: Option<&Path>,
    _root: &Path,
    _chat: Option<&str>,
    _key: Option<&crate::skillspan::PromptSalt>,
    _socket: Option<&Path>,
    _persona: Option<&str>,
    _number: Option<u32>,
) -> Option<PathBuf> {
    None
}

/// **The folder of links a chat in `root` is handed its set's folder by**, laid out by the host
/// before the chat is armed where `kit` says where folders go
/// ([`crate::skills::lay_out_for_chat`]), each skill as `harness` reads it: the plane's skills
/// where the Skill studio's flag is `on`, and on a route that names the built-in skills their own
/// (opencode's, `purlis-<name>`) the built-in ones, flag or none. `None` otherwise, and for a set
/// with none of them.
pub fn plane_skills_laid_out(
    on: bool,
    root: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    kit: &Kit,
    harness: Harness,
) -> Option<PathBuf> {
    let at = on.then_some(crate::skills::PlaneSkills {
        plane: root,
        workspace,
        repo: &[],
        own: &[],
        routed: None,
    });
    laid_out_on(at, persona, kit, harness)
}

/// [`plane_skills_laid_out`] for a chat on `harness` whose plane skills come from `at`, with the
/// repo skills of the clone it works in (SK-6) and its router's answer (SK-15b): a plane skill a
/// narrower repo copy hides, or its router hid, is not laid out. `None` where they do not reach
/// it.
fn laid_out_on(
    at: Option<crate::skills::PlaneSkills<'_>>,
    persona: Option<&str>,
    kit: &Kit,
    harness: Harness,
) -> Option<PathBuf> {
    let at = at?;
    let sets = kit.skill_sets.as_deref()?;
    let built_in = kit.plugin.as_deref().and_then(crate::skills::in_bundle);
    crate::skills::lay_out_for_chat(at, persona, built_in.as_deref(), sets, harness)
}

/// **Where a chat's plane skills come from, read once at its start** (#3234): what arms it
/// ([`Arming::skills`]) and what its tab's Notice says it starts without ([`skills_not_here`])
/// are both worked out from this one value, so the two never disagree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatSkills {
    /// Whether the plane's skills reach the chat: the Skill studio's flag, once the project
    /// requires them (`skills::reach_chats`, #2784).
    pub on: bool,
    /// The project the plane's skills are read from: the chat's, or a Try it's own scope (SK-9).
    pub root: PathBuf,
    /// A Try it's scratch chat: the draft alone, with no workspace's, persona's or harness's.
    pub tried: bool,
    /// The workspace the chat works in, and the persona whose skills it gets; neither for a
    /// Try it's chat.
    pub workspace: Option<String>,
    pub persona: Option<String>,
    /// The repo skills of the clone the chat works in (SK-6), as its harness reads them:
    /// nothing where the plane's skills do not reach it, or it works in no clone.
    pub repo: Vec<crate::skills::OutsideSkill>,
    /// What its router extension made of its set at its start (SK-15b, [`Self::routed_by`]):
    /// `None` for a chat routed by the built-in router, which is asked nothing.
    pub routed: Option<std::sync::Arc<crate::skills::router::Routed>>,
    /// The router a router's grade's arm is routed by (SK-15e,
    /// [`crate::skills::verbs::drafts::arm_router`]): what a Try it's scratch chat of that arm is
    /// routed by in place of a workspace's or persona's choice. `None` for every other chat.
    pub arm_router: Option<String>,
    /// **What it has of its harness's plugins, read at its start and held** (#4477): a running
    /// chat keeps what it started with. `None` where nothing here can say: a runner's chat.
    pub plugins: Option<crate::harness_plugin::Plugins>,
    /// The variables of its environment that say where its harness keeps its config, where it
    /// was started with any: a profile may point it at another account's folder.
    pub plugins_env: Vec<(String, String)>,
    /// **The skills its harness finds itself, as it has them at its start** (#5736): the
    /// person's own and those of its plugins, read before it is routed ([`Self::own_read`]). Claude
    /// Code's listing limit is handed with them in it, and a plane skill the same as one of them
    /// is left out. Empty where nothing here can say.
    pub own: Vec<crate::skills::OutsideSkill>,
}

impl ChatSkills {
    /// **These skills, with what the chat has of its harness's plugins** ([`Self::plugins`]),
    /// in the environment `env` it starts with: `reads_project` is false where its start limits
    /// it to the person's settings (`--setting-sources user`).
    #[must_use]
    pub fn plugins_read(
        mut self,
        harness: Option<Harness>,
        cwd: Option<&Path>,
        reads_project: bool,
        env: &[(String, String)],
    ) -> Self {
        self.plugins_env = crate::harness_plugin::config_dirs_in(env);
        self.plugins = harness.and_then(|harness| {
            harness.adapter().plugins().plugins_here(
                &crate::harness_plugin::Env::of(env),
                &crate::harness_plugin::ChatFolder {
                    cwd: cwd.map(Path::to_path_buf),
                    reads_project,
                },
            )
        });
        self
    }

    /// **These skills, with the skills its harness finds itself** (#5736, #5737): the person's
    /// own and those of the plugins it would have in `cwd` with `env`, `reads_project` saying
    /// whether its folder's settings count, read before it is routed and armed, so its router,
    /// its listing limit and what is laid out for it see the same. purlis's own plugins are its
    /// built-in skills and the plane's it hands, never the person's, and a Try it's chat has
    /// every harness skill off, so neither is read. The plugins it holds are read apart
    /// ([`Self::plugins_read`]), once its arming has said whether its folder's settings load.
    #[must_use]
    pub fn own_read(
        mut self,
        harness: Option<Harness>,
        cwd: Option<&Path>,
        reads_project: bool,
        env: &[(String, String)],
    ) -> Self {
        let Some(harness) = harness.filter(|_| !self.tried) else {
            return self;
        };
        let adapter = harness.adapter().plugins();
        let env = crate::harness_plugin::Env::of(env);
        let Some(plugins) = adapter.plugins_here(
            &env,
            &crate::harness_plugin::ChatFolder {
                cwd: cwd.map(Path::to_path_buf),
                reads_project,
            },
        ) else {
            return self;
        };
        self.own = crate::harness_plugin::harness_skills_but(
            adapter,
            &env,
            &crate::harness_plugin::Choices::read_in(&self.root, self.workspace.as_deref()),
            &plugins.off,
        )
        .into_iter()
        .filter(|one| crate::skills::the_persons(harness, one))
        .collect();
        self
    }

    /// **The chat in the project at `root`, started in `cwd` on `harness` as `persona`**, with
    /// the plane's skills reaching it where `on` says so: its scope, its workspace and the repo
    /// skills of its clone, each read here once.
    pub fn read(
        on: bool,
        root: &Path,
        harness: Option<Harness>,
        cwd: Option<&Path>,
        persona: Option<&str>,
    ) -> Self {
        // A Try it's scratch chat (SK-9, #2772): its project skills are the one skill its try
        // laid out, at a root of its own, so it gets the built-in skills and the draft alone.
        let scope = crate::skills::verbs::drafts::scope_of(root, cwd.filter(|_| on));
        let (workspace, persona) = if scope.tried {
            (None, None)
        } else {
            (
                cwd.and_then(|cwd| crate::active::workspace_of_tree(root, cwd)),
                persona.map(str::to_owned),
            )
        };
        // The repo skills of the clone it works in, so a narrower repo copy of a plane skill is
        // the one its harness gets where purlis builds what it is handed (SK-6).
        let repo = match (on, harness, workspace.as_deref(), cwd) {
            (true, Some(harness), Some(ws), Some(cwd)) => {
                crate::skills::repo_skills_of_chat(harness, root, ws, cwd)
            }
            _ => Vec::new(),
        };
        // A router's grade's arm is routed by the router it grades (SK-15e).
        let arm_router = cwd
            .filter(|_| scope.tried)
            .and_then(|cwd| crate::skills::verbs::drafts::arm_router(root, cwd));
        ChatSkills {
            on,
            root: scope.root,
            tried: scope.tried,
            workspace,
            persona,
            repo,
            routed: None,
            arm_router,
            plugins: None,
            plugins_env: Vec::new(),
            own: Vec::new(),
        }
    }

    /// **These skills, routed by the router the chat's persona or workspace chose** (SK-15b,
    /// ADR 0102 §5, §6): where it is an extension's, `asker` asks it once, now, within
    /// [`crate::extension::studio::ROUTER_DEADLINE`], which of the set's skills to hide, and the
    /// answer or the built-in router's fallback is kept as [`Self::routed`], what every later
    /// routing of the chat's set applies. Nothing is asked where the plane's skills do not reach
    /// the chat, for a Try it's scratch chat, or where the built-in router is the one chosen. A
    /// router's grade's arm is routed by the router it grades ([`Self::arm_router`]).
    #[must_use]
    pub fn routed_by(
        self,
        built_in: Option<&Path>,
        harness: Option<Harness>,
        asker: Option<&std::sync::Arc<dyn crate::skills::router::AskRouter>>,
    ) -> Self {
        let Some(harness) =
            harness.filter(|_| self.on && (!self.tried || self.arm_router.is_some()))
        else {
            return self;
        };
        let chosen = match &self.arm_router {
            Some(id) => Ok(crate::skills::router::Chosen::Extension(id.clone())),
            None => crate::skills::router::chosen(
                &self.root,
                self.workspace.as_deref(),
                self.persona.as_deref(),
            ),
        };
        if chosen == Ok(crate::skills::router::Chosen::BuiltIn) {
            return self;
        }
        let (set, pins) = crate::skills::unrouted(
            built_in,
            crate::skills::PlaneSkills {
                plane: &self.root,
                workspace: self.workspace.as_deref(),
                repo: &self.repo,
                own: &self.own,
                routed: None,
            },
            self.persona.as_deref(),
            harness,
        );
        let routed = crate::skills::router::at_start(
            &set,
            chosen,
            crate::skills::budget_in(&self.root, self.workspace.as_deref(), harness),
            &pins,
            asker,
            crate::extension::studio::ROUTER_DEADLINE,
        );
        Self {
            routed: routed.map(std::sync::Arc::new),
            ..self
        }
    }

    /// **These skills, routed as the chat's start routed them** (SK-15f, #3578): for a chat
    /// reattached from the session host, whose harness still holds the listing that start handed
    /// it. Its router is not asked again; a chat the plane's skills do not reach, a Try it's, or
    /// one on no harness purlis knows, keeps routing nothing, as [`Self::routed_by`] would.
    #[must_use]
    pub fn routed_as(self, kept: crate::skills::router::Kept, harness: Option<Harness>) -> Self {
        if !self.on || self.tried || harness.is_none() {
            return self;
        }
        Self {
            routed: kept.routed().map(std::sync::Arc::new),
            ..self
        }
    }
}

/// **The skills a chat starts without** (SK-5, #2768; SK-8, #2771), where the plane's skills
/// reach it: the chat whose skills are `skills`, on `harness` with the environment `env`
/// ([`crate::skills::not_here_beside`]), beside the very repo skills it was armed with (#3234).
/// What its tab's Notice says. `None` otherwise, and where it has every one.
pub fn skills_not_here(
    skills: &ChatSkills,
    kit: &Kit,
    harness: Option<Harness>,
    env: &[(String, String)],
) -> Option<crate::skills::NotHere> {
    if !skills.on {
        return None;
    }
    let harness = harness?;
    let built_in = kit.plugin.as_deref().and_then(crate::skills::in_bundle);
    crate::skills::not_here_beside(
        &skills.root,
        skills.workspace.as_deref(),
        skills.persona.as_deref(),
        built_in.as_deref(),
        harness,
        &crate::harness_plugin::Env::of(env),
        &skills.repo,
    )
}

/// The host's [`Beside`], as two calls: what starts a confinement and what writes the log.
impl<C, R> Beside for (C, R)
where
    C: Fn(&session::ConfinePlan) -> Result<session::Confined, String>,
    R: Fn(serde_json::Value) -> Result<(), String>,
{
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        (self.0)(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        (self.1)(entry)
    }
}

/// The host's [`Beside`] as two calls and what asks a chat's router extension at its start
/// (SK-15b).
impl<C, R> Beside for (C, R, std::sync::Arc<dyn crate::skills::router::AskRouter>)
where
    C: Fn(&session::ConfinePlan) -> Result<session::Confined, String>,
    R: Fn(serde_json::Value) -> Result<(), String>,
{
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        (self.0)(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        (self.1)(entry)
    }

    fn router(&self) -> Option<std::sync::Arc<dyn crate::skills::router::AskRouter>> {
        Some(std::sync::Arc::clone(&self.2))
    }
}

/// The host's [`Beside`] as two calls, what asks a chat's router extension at its start
/// (SK-15b), and what reads a confinement it started as it is now (#3407).
impl<C, R, L> Beside
    for (
        C,
        R,
        std::sync::Arc<dyn crate::skills::router::AskRouter>,
        L,
    )
where
    C: Fn(&session::ConfinePlan) -> Result<session::Confined, String>,
    R: Fn(serde_json::Value) -> Result<(), String>,
    L: Fn(&str) -> Option<crate::hostedchats::Live>,
{
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        (self.0)(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        (self.1)(entry)
    }

    fn router(&self) -> Option<std::sync::Arc<dyn crate::skills::router::AskRouter>> {
        Some(std::sync::Arc::clone(&self.2))
    }

    fn reach_of(&self, confinement: &str) -> Option<crate::hostedchats::Live> {
        (self.3)(confinement)
    }
}

/// The host's [`Beside`] as two calls, what asks a chat's router extension at its start
/// (SK-15b), what reads a confinement it started as it is now (#3407), and what keeps the skills
/// the chat was armed with (#4218).
impl<C, R, L, A> Beside
    for (
        C,
        R,
        std::sync::Arc<dyn crate::skills::router::AskRouter>,
        L,
        A,
    )
where
    C: Fn(&session::ConfinePlan) -> Result<session::Confined, String>,
    R: Fn(serde_json::Value) -> Result<(), String>,
    L: Fn(&str) -> Option<crate::hostedchats::Live>,
    A: Fn(Vec<session::ArmedSkill>),
{
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        (self.0)(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        (self.1)(entry)
    }

    fn router(&self) -> Option<std::sync::Arc<dyn crate::skills::router::AskRouter>> {
        Some(std::sync::Arc::clone(&self.2))
    }

    fn reach_of(&self, confinement: &str) -> Option<crate::hostedchats::Live> {
        (self.3)(confinement)
    }

    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        (self.4)(skills);
    }
}

/// The host's [`Beside`] as two calls, what asks a chat's router extension at its start
/// (SK-15b), what reads a confinement it started as it is now (#3407), what keeps the skills the
/// chat was armed with (#4218), and what keeps the skills it starts without here (#2977).
impl<C, R, L, A, N> Beside
    for (
        C,
        R,
        std::sync::Arc<dyn crate::skills::router::AskRouter>,
        L,
        A,
        N,
    )
where
    C: Fn(&session::ConfinePlan) -> Result<session::Confined, String>,
    R: Fn(serde_json::Value) -> Result<(), String>,
    L: Fn(&str) -> Option<crate::hostedchats::Live>,
    A: Fn(Vec<session::ArmedSkill>),
    N: Fn(session::SkillsNotThere),
{
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        (self.0)(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        (self.1)(entry)
    }

    fn router(&self) -> Option<std::sync::Arc<dyn crate::skills::router::AskRouter>> {
        Some(std::sync::Arc::clone(&self.2))
    }

    fn reach_of(&self, confinement: &str) -> Option<crate::hostedchats::Live> {
        (self.3)(confinement)
    }

    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        (self.4)(skills);
    }

    fn not_there(&self, not: session::SkillsNotThere) {
        (self.5)(not);
    }
}

/// What the host does beside a start it composes: what [`compose`] asks of it.
pub trait Beside {
    /// The confinement `plan` plans, started by the host as the program's own.
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String>;
    /// Writes `entry` in the host's event log, durably, or says why not.
    fn record(&self, entry: serde_json::Value) -> Result<(), String>;
    /// What asks a chat's router extension at its start (SK-15b): `None` where this host asks
    /// none, so a chat whose workspace or persona chose one is routed by the built-in router,
    /// and its routing record says why.
    fn router(&self) -> Option<std::sync::Arc<dyn crate::skills::router::AskRouter>> {
        None
    }
    /// What reads confinement `confinement`, which this host started for the chat being
    /// composed, as it is now (#3407): the hosts allowed live for the chat since it started,
    /// which a run of its tool here is held to too. `None` where this host reads none, and the
    /// chat's runs are held to what its sandbox was compiled to.
    fn reach_of(&self, confinement: &str) -> Option<crate::hostedchats::Live> {
        let _ = confinement;
        None
    }
    /// **Told the skills the chat being composed was armed with** (1.77, SK-15h, #4218): each
    /// one's name and level alone, which the host answers its start and a window that takes it
    /// back with. A host that keeps none ignores it.
    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        let _ = skills;
    }
    /// **Told the skills its persona names that the chat being composed starts without here**
    /// (1.81, SK-5d, #2977; 1.83, #6078): all [`skills_not_here`] says, a skill by its name, a
    /// skill that could not be loaded with its level and why too, which the host answers its
    /// start and a window that takes it back with, so its window says them on the chat's tab.
    /// Not told where none is. A host that keeps none ignores it.
    fn not_there(&self, not: session::SkillsNotThere) {
        let _ = not;
    }
    /// **What opens forge streams for the chat being composed** (1.107, #8734): where its start
    /// carried its forge route on the desktop, each stream reaches the window that started it,
    /// under its run. `None` where this host opens none, and the chat's sandbox is wired to no
    /// route.
    #[cfg(unix)]
    fn forge_streams(&self) -> Option<purlis_session_protocol::forge::Opens> {
        None
    }
    /// **This machine, where it is a native host** (#10270): one that runs chats without a
    /// container, whose chats are given the tools their project declares
    /// ([`crate::sandbox::project_tools`]). `None` elsewhere: a container's image holds its tools.
    fn native_host(&self) -> Option<crate::sandbox::Machine> {
        None
    }
    /// **Whether this host is the home of the project the chat is in** (#10618, ADR 0134): only
    /// there is a key or a cloud's credentials its profile hands its program read where no window
    /// starts it, from this machine's own vaults. No other host reads any.
    fn is_its_home(&self) -> bool {
        false
    }
    /// **Keeps `held` for as long as the chat's confinement** (#8734): its doors on a runner.
    /// Held before its confinement is started; a host that keeps nothing lets it go at once.
    fn hold(&self, held: Box<dyn std::any::Any + Send + Sync>) {
        drop(held);
    }
    /// **Told what opens the chat's forge route again** (#10465, [`crate::forge::reopened`]), for a
    /// host whose chats outlive it to keep with the chat. It holds the chat's sentinel: it is kept
    /// in memory alone, and never logged. A host that keeps none ignores it.
    fn keeps_its_route(&self, kept: serde_json::Value) {
        let _ = kept;
    }
}

/// A start, as the host hands it to be composed.
pub struct Starting<'a> {
    /// Where the project it is in is on this machine.
    pub root: &'a Path,
    /// Its number in the project.
    pub number: u32,
    /// The start, as the client sent it.
    pub start: &'a StartProgram,
    /// Where its hooks report, and its token, as its project's channel issued them.
    pub reporting: Option<&'a session::Reporting>,
    /// The chat's prompt key, as the host minted it for a start it composes (#3369).
    pub prompt_key: Option<&'a session::PromptKey>,
    /// The scope of the link the start came on, by its word: what its run says started it.
    pub started_by: &'a str,
}

/// **The program a start runs, as the binary that hosts composes it** (#2174): the window's
/// launch by its words, or, with none, the launch [`compose`] makes, each against the
/// environment this process was started with.
pub fn spec(
    starting: &Starting<'_>,
    size: Size,
    kit: &Kit,
    beside: &dyn Beside,
) -> Result<Spec, String> {
    match &starting.start.launch {
        // A Probe is the runner's to compose (#8288), never started by another's words.
        Some(_) if starting.start.kind == ProgramKind::Probe => {
            Err(NO_PROBE_BY_ITS_WORDS.to_owned())
        }
        Some(launch) => {
            not_a_probe_with_a_clone(starting.start)?;
            if beside.is_its_home() {
                its_run_begins(starting);
            }
            // A launch by its words is in no sandbox of this host's making: a shell alone, then.
            if starting.start.kind != ProgramKind::Shell {
                // The nearer reason first: a pool that mints says so.
                refused_where_a_token_is_near(starting.start.kind)?;
                launch_by_words_refused(launch, crate::sandbox::Machine::this().is_a_runner())?;
            }
            let spec = crate::chatspec::from_launch_here(launch, starting.number, size)?;
            #[cfg(unix)]
            crate::forge::hostroute::credential::forgotten_unless_held(
                crate::machine::config_root_a_start_may_change().as_deref(),
                starting.start.kind,
                &surely_held(&spec, launch.confinement.is_some()),
            )?;
            Ok(spec)
        }
        None => spec_ready(starting, decided(starting)?, size, kit, beside),
    }
}

/// [`spec`] of a start with no launch, from what [`crate::start::ready`] decided for it: the
/// seam [`compose_ready`] is for its launch.
pub fn spec_ready(
    starting: &Starting<'_>,
    ready: crate::start::Ready,
    size: Size,
    kit: &Kit,
    beside: &dyn Beside,
) -> Result<Spec, String> {
    // A Probe is no chat, and is handed none.
    let home = beside.is_its_home() && starting.start.kind != ProgramKind::Probe;
    if hands_credentials(&ready) && !home {
        return Err(NOT_HANDED.into());
    }
    if home {
        its_run_begins(starting);
    }
    let (mut launch, handed) = composed(starting, ready, kit, beside)?;
    launch.reporting = starting.reporting.cloned();
    launch.prompt_key = starting.prompt_key.cloned();
    crate::chatspec::from_launch_here(&launch, starting.number, size)
        .map(|spec| crate::chatspec::with_handed(spec, &handed))
        .inspect_err(|_| {
            if !handed.is_empty() {
                did_not_start(starting.root, starting.number, starting.start);
            }
        })
}

/// **`start`, composed at its project's home as chat `number` of the project at `root`, did not
/// start** (#10618): what it was handed is forgotten, and nothing an earlier run was, which the
/// next start of the chat may draw again; and what a window handed with a launch of its own is that
/// window's to forget ([`crate::secrets::handedto::did_not_begin`]).
pub fn did_not_start(root: &Path, number: u32, start: &StartProgram) {
    if let Some(chat) = start.program.as_deref() {
        let failed = crate::secrets::handedto::Failed {
            its_own: start.launch.is_none(),
            // A launch says by itself whether it resumes, which is not read here.
            goes_on: start.resume.is_some() || start.launch.is_some(),
        };
        crate::secrets::handedto::did_not_begin(root, number, chat, start.run.as_deref(), failed);
    }
}

/// What is held for `starting`'s number is its run's from now on
/// ([`crate::secrets::handedto::begins`]): said at its home alone, before anything is read for it.
fn its_run_begins(starting: &Starting<'_>) {
    if let Some(chat) = starting.start.program.as_deref() {
        crate::secrets::handedto::begins(
            starting.root,
            starting.number,
            chat,
            starting.start.run.as_deref(),
        );
    }
}

/// **What the profile of the chat `starting` starts hands its program, read at its home**
/// (#10618), under the vault's own rules for the `persona` it runs as, as the window reads it
/// ([`crate::profilesignin::read_for_a_start`]). Asked once nothing else can refuse the start, and
/// each value is known to mask before it is answered, so before its program exists; one that
/// cannot be named is not handed.
///
/// Nobody is there to fill a missing one, so nothing is asked and the refusal says which it is.
/// A home on a server with no desktop session has no keyring to read, and its own sealed store is
/// #10608's: until then a key kept in a keyring is refused there, as any that cannot be read.
///
/// **Whether this is its home is asked again just before the read**: it may be a desktop's runner
/// since the start began, or be unable to tell, and then it reads none. Whoever asked for the start
/// is told what could not be read, and this machine's log why.
fn handed_at_home(
    starting: &Starting<'_>,
    beside: &dyn Beside,
    sign_in: Option<&crate::profilesignin::AtStart>,
    persona: Option<&str>,
) -> Result<crate::profilesignin::Handed, String> {
    use crate::{profilesignin, secrets};
    let Some(sign_in) = sign_in.filter(|sign_in| !sign_in.credentials.is_empty()) else {
        return Ok(profilesignin::Handed::default());
    };
    if !beside.is_its_home() {
        return Err(NOT_HANDED.into());
    }
    let (root, chat) = (starting.root, starting.start.program.as_deref());
    let handed = profilesignin::read_for_a_start(root, persona, &sign_in.credentials, None)
        .map_err(|why| {
            let profile =
                crate::shown::short(starting.start.profile.as_deref().unwrap_or_default());
            tracing::warn!("purlis: profile '{profile}' could not be signed in: {why}");
            let named: Vec<String> = sign_in
                .credentials
                .iter()
                .map(|(variable, reference)| {
                    format!(
                        "{variable} ('{}' in vault '{}')",
                        crate::shown::short(&reference.key),
                        crate::shown::short(&reference.vault)
                    )
                })
                .collect();
            format!(
                "profile '{profile}' could not be signed in on the machine that is this project's \
                 home, so nothing was started: it hands its program {}, and not all of it could \
                 be read there. That machine's log says why",
                named.join(", ")
            )
        })?;
    let run = starting.start.run.as_deref();
    let remembered = handed.named(root, chat, run).and_then(|named| {
        secrets::handedto::remember_known(root, starting.number, &named, handed.known())
    });
    remembered.map_err(|why| {
        did_not_start(root, starting.number, starting.start);
        secrets::brokered::not_named_said(&why)
    })?;
    Ok(handed)
}

/// **The launch the window would compose for `starting`**, which carries no launch of its own,
/// or why it is not started, in a sentence (module docs).
pub fn compose(starting: &Starting<'_>, kit: &Kit, beside: &dyn Beside) -> Result<Launch, String> {
    compose_ready(starting, decided(starting)?, kit, beside)
}

/// What the core's start decides for `starting`, which carries no launch of its own.
fn decided(starting: &Starting<'_>) -> Result<crate::start::Ready, String> {
    let (root, start) = (starting.root, starting.start);
    if !matches!(start.kind, ProgramKind::Harness | ProgramKind::Probe) {
        return Err(
            "this session host composes a chat's harness; a shell is started from the window's \
             own launch"
                .into(),
        );
    }
    not_a_probe_with_a_clone(start)?;
    let Some(profile) = start.profile.clone() else {
        return Err(
            "a start this session host composes names the profile it runs on; none was named"
                .into(),
        );
    };
    // A chat in a branch folder on the desktop stands in the same one here (#9608).
    let cwd = match (&start.workspace, &start.branch_folder) {
        (Some(workspace), Some(folder)) => crate::codelink::stand(root, workspace, folder)?,
        (Some(workspace), None) => {
            crate::dispatchplace::workspace_folder(root, workspace)
                .map_err(|refused| refused.in_window())?
                .1
        }
        (None, _) => root.to_path_buf(),
    };
    let resume = start
        .resume
        .as_deref()
        .map(crate::harness::SessionId::new)
        .transpose()
        .map_err(|why| format!("the conversation to resume is not one: {why}"))?;
    // One carried here is kept for its workspace's folder, and this chat runs in another (#9798).
    if let (Some(workspace), Some(_), Some(conversation)) =
        (&start.workspace, &start.branch_folder, &resume)
    {
        crate::conversationmove::OfAChat {
            root,
            workspace,
            profile: &profile,
            conversation: conversation.as_str(),
        }
        .stands_for(&cwd)
        .map_err(|why| why.to_string())?;
    }
    let ready = crate::start::ready(
        &crate::start::Start {
            profile: Some(profile),
            persona: start.persona.clone(),
            name: format!("chat {}", starting.number),
            cwd: Some(cwd.clone()),
            resume,
            show_footer: false,
            resuming: None,
            without_sandbox: start.without_sandbox.then(crate::sandbox::OptOut::default),
            held: None,
            grants: crate::sandbox::grant::Grants {
                tools_allowed_by_desktop: what_its_desktop_allowed(starting),
                ..Default::default()
            },
            made: crate::sandbox::Made::Unnamed,
        },
        root,
    )?;
    // A Probe with no sandbox is refused in its own words ([`compose_probe`]).
    if ready.sandbox.is_none() && start.kind != ProgramKind::Probe {
        refused_where_a_token_is_near(start.kind)?;
    }
    Ok(ready)
}

/// What a start with no sandbox is told on a runner told of the operator's mint port.
pub const NO_SANDBOX_WHERE_A_TOKEN_IS_NEAR: &str = "this runner's pool mints GitHub tokens in the \
     cluster, so a chat here runs only inside purlis's sandbox, and this one would not, so nothing \
     was started. Start it sandboxed.";

/// **Refuses a start outside the sandbox on a runner of a Pool naming an App's key, or told of a
/// mint port** (#4207, the person's ruling of 2026-10-31), a shell alone being allowed. What this runner keeps of the port and cannot
/// read refuses too.
#[cfg(unix)]
fn refused_where_a_token_is_near(kind: ProgramKind) -> Result<(), String> {
    if crate::envvar::var(crate::forge::mintport::MARK_VAR).is_some() {
        return no_sandbox_refused(kind, Ok(true));
    }
    // A fenced build keeps no store of this machine's, so it was told of nothing.
    let told = crate::forge::apptoken::record_root().map_or(Ok(false), |config| {
        crate::forge::mintport::told(&config).map(|told| told.is_some())
    });
    no_sandbox_refused(kind, told)
}

#[cfg(not(unix))]
fn refused_where_a_token_is_near(_kind: ProgramKind) -> Result<(), String> {
    Ok(())
}

/// **What a launch by its words surely runs in**, for what it may be left near (#10267). Its words
/// are read as its host tells the desktop ([`crate::sandbox::ran::applied_to`]), but where that
/// takes a line that only looks sandboxed for one that is, this does not: purlis's own Linux wrap
/// counts only where this very binary makes it, and no other program's own sandbox does there.
#[cfg(unix)]
fn surely_held(spec: &Spec, confined: bool) -> session::RunSandbox {
    use session::RunSandbox;
    let os = crate::sandbox::Os::this();
    let this_binary = || {
        let real = |path: &Path| std::fs::canonicalize(path).ok();
        let me = std::env::current_exe().ok().and_then(|me| real(&me));
        me.is_some() && real(Path::new(&spec.program)) == me
    };
    match crate::sandbox::ran::applied_to(&spec.program, &spec.args, confined, os) {
        RunSandbox::By(word) if word == "landlock" && !this_binary() => RunSandbox::Off,
        RunSandbox::By(word) if word == "bubblewrap" => RunSandbox::Off,
        ran => ran,
    }
}

/// What a runner says to a harness's launch by its words, which no sandbox of its making holds.
pub const NO_HARNESS_BY_ITS_WORDS: &str = "this chat would start without the sandbox, and on a \
     runner every chat starts only inside purlis's sandbox, so nothing was started. Start it as a \
     chat on one of the pool's profiles, which the runner starts sandboxed.";

/// **Refuses a harness's launch by its words on a runner** (`on_a_runner`; ruled 2026-11-08): the
/// runner composes every chat it starts, sandboxed or not at all ([`crate::start::profile_refusal`]),
/// and a window's own launch that names a harness and no confinement is in no sandbox of this
/// host's making. A program that names no harness (a shell, a script the window runs) is the
/// window's to start, as is one in a confinement, and a person's own machine is unchanged.
pub fn launch_by_words_refused(launch: &Launch, on_a_runner: bool) -> Result<(), String> {
    if on_a_runner && launch.harness.is_some() && launch.confinement.is_none() {
        return Err(NO_HARNESS_BY_ITS_WORDS.to_owned());
    }
    Ok(())
}

/// [`refused_where_a_token_is_near`], from whether this runner was told of a port.
pub fn no_sandbox_refused(kind: ProgramKind, told: Result<bool, String>) -> Result<(), String> {
    match told {
        _ if kind == ProgramKind::Shell => Ok(()),
        Ok(false) => Ok(()),
        Ok(true) | Err(_) => Err(NO_SANDBOX_WHERE_A_TOKEN_IS_NEAR.to_owned()),
    }
}

/// **What a start from this runner's desktop says its person allowed of the chat's persona**
/// (#4071, #10140): a runner has nobody to allow it. Only a link's start says so: a start of
/// this machine's is held to this machine's Allow. The lines it names (1.122), and the whole
/// list's digest, which a desktop before 1.122 names alone.
fn what_its_desktop_allowed(
    starting: &Starting<'_>,
) -> Option<crate::sandbox::persona::DesktopAllowed> {
    (starting.started_by == purlis_session_protocol::auth::Scope::RemoteLink.word())
        .then(|| crate::sandbox::persona::DesktopAllowed {
            whole: starting.start.tools_allowed.clone(),
            lines: starting.start.tools_allowed_lines.clone(),
        })
        .filter(|said| !said.says_nothing())
}

/// **Whether the plane's skills reach a chat this host composes** (SK-20b, #3084): the Skill
/// studio's flag as the desktop that starts it on this runner read it, where its start says
/// (1.62); a runner has no person to turn the preview on. A start that does not say, and one of
/// this machine's, takes this machine's own reading ([`crate::skills::reach_chats_here`]). A
/// project that requires them is reached whatever its desktop said (#4344): its clones hold no
/// copy, so a desktop that has not pulled the move, or is older, would leave the chat without
/// them.
fn plane_skills_of(starting: &Starting<'_>) -> bool {
    let flag = its_desktop_said(starting).unwrap_or_else(crate::skills::studio_on_here);
    crate::skills::reach_chats(starting.root, flag)
}

/// The desktop's word on the Skill studio's flag, where a link's start says it (1.62, #3084).
fn its_desktop_said(starting: &Starting<'_>) -> Option<bool> {
    (starting.started_by == purlis_session_protocol::auth::Scope::RemoteLink.word())
        .then_some(starting.start.plane_skills)
        .flatten()
}

/// **The Skill studio's flag a chat this host composes is started with** (#3084): its desktop's
/// word, or on where the project requires its skills whatever that word was (#4344), as the
/// variable that decides the flag over this machine's store
/// ([`crate::skills::STUDIO_ENV`]), so what the chat runs here (purlis's MCP server, its hooks)
/// reads the word its arming took. Nothing where its desktop did not say.
fn studio_env_of(starting: &Starting<'_>) -> Option<(String, String)> {
    its_desktop_said(starting).map(|_| {
        (
            crate::skills::STUDIO_ENV.to_owned(),
            if plane_skills_of(starting) { "1" } else { "0" }.to_owned(),
        )
    })
}

/// **Where a sandboxed chat's `gh` and `glab` keep their settings on a runner** (#4354): in the
/// chat's own temporary folder, the one `wrapped` sets, which it writes at every level and which
/// goes with it. What they keep in the runner's home is held from it, and either program stops
/// without a settings folder. A declared tool's run takes neither variable
/// ([`crate::sandbox::tools::a_run_starts_from`]). A temporary folder of its own is made where
/// the wrap names none; where none can be made, the programs say why themselves.
///
/// **A folder the wrap already set stands** (#8288): a chat wired to its forge route has
/// `GH_CONFIG_DIR` pointed at the route's own folder, whose `http_unix_socket` is what carries
/// its `gh` to the desktop. A second pair of the same name would win or lose by how the two paths
/// sort.
fn forge_programs_settings_in(wrapped: &[(String, String)]) -> Vec<(String, String)> {
    let set = |var: &str| wrapped.iter().any(|(name, _)| name == var);
    let at = wrapped
        .iter()
        .find(|(var, _)| var == "TMPDIR")
        .map(|(_, tmp)| PathBuf::from(tmp))
        .or_else(|| {
            tempfile::Builder::new()
                .prefix("purlis-forge-")
                .tempdir()
                .ok()
                .map(tempfile::TempDir::keep)
        });
    at.map_or_else(Vec::new, |at| {
        [
            ("GH_CONFIG_DIR", "forge/gh"),
            ("GLAB_CONFIG_DIR", "forge/glab"),
        ]
        .into_iter()
        .filter(|(var, _)| !set(var))
        .map(|(var, below)| (var.to_owned(), at.join(below).display().to_string()))
        .collect()
    })
}

/// **The skills of `set` a chat was handed, by name and level alone** (#4218): none its router
/// hid, and within [`session::ArmedSkill::bounded`].
fn armed_skills(set: &crate::skills::ChatSkills) -> Vec<session::ArmedSkill> {
    session::ArmedSkill::bounded(
        set.offered
            .iter()
            .filter(|one| one.hidden.is_none())
            .map(|one| session::ArmedSkill {
                name: one.effective.skill.name.clone(),
                level: one.effective.origin.level().to_owned(),
            }),
    )
}

/// **What a chat starts without here, as its host says it** (#6078): each kind of
/// [`crate::skills::NotHere`], a skill that could not be loaded by its level's word and its why
/// in one sentence.
fn not_there_of(not: crate::skills::NotHere) -> session::SkillsNotThere {
    let not_loaded = |all: Vec<crate::skills::Broken>| {
        all.into_iter()
            .map(|one| session::SkillNotLoaded {
                why: one.why.to_string(),
                level: one.origin.level().to_owned(),
                local: one.local,
                name: one.name,
            })
            .collect()
    };
    session::SkillsNotThere {
        missing: not.missing,
        no_built_in: not.no_built_in,
        no_workspace: not.no_workspace,
        not_in_its_workspace: not.not_in_its_workspace,
        broken: not_loaded(not.broken),
        by_a_repo: not_loaded(not.by_a_repo),
        beside_a_built_in: not.beside_a_built_in,
    }
}

/// **The forge route a chat started on a runner is wired to**: this machine's own, where the
/// person gave it a credential for the project (a native SSH host, #10267), and otherwise the
/// desktop's, carried over the link ([`forwarded_route`]). Held by its host with the chat's
/// confinement.
#[cfg(unix)]
fn forge_route(
    starting: &Starting<'_>,
    sandboxed: bool,
    beside: &dyn Beside,
) -> Option<(crate::forgewire::Inputs, crate::forge::reopened::Kept)> {
    if sandboxed {
        // What a killed host's ended chats left here: the next one is not told of their projects.
        crate::sandbox::tunnel::sweep_wiring(starting.root);
        match own_route(starting, beside) {
            Ok(Some((route, inputs))) => {
                let desktop = starting.start.forge.as_ref();
                let kept = crate::forge::reopened::Kept::of_host(&route, &inputs, desktop);
                beside.hold(Box::new(route));
                beside.hold(Box::new(kept.wire_folder()));
                return Some((inputs, kept));
            }
            Ok(None) => {}
            // The desktop's route holds a chat to no less, so it is what the chat has instead.
            Err(why) => tracing::warn!(
                "purlis: a chat's forge route from this machine did not open ({why}); it goes \
                 over the link"
            ),
        }
    }
    forwarded_route(starting.start, sandboxed, beside)
}

/// This machine's own forge route for the start, where it holds a credential for its project.
#[cfg(unix)]
fn own_route(
    starting: &Starting<'_>,
    beside: &dyn Beside,
) -> Result<
    Option<(
        crate::forge::hostroute::route::HostRoute,
        crate::forgewire::Inputs,
    )>,
    String,
> {
    use crate::forge::hostroute::route::{HostRoute, Run};
    let start = starting.start;
    // A chat with no id owns no branch, and one with no run has no route to be told apart by.
    let (Some(chat), Some(run)) = (start.program.as_deref(), start.run.as_deref()) else {
        return Ok(None);
    };
    let Some(config_root) = crate::machine::config_root_a_start_may_change() else {
        return Ok(None);
    };
    let routes = crate::forgewire::route_root(&crate::sandbox::Machine::this())
        .ok_or("this machine has no forge route folder")?;
    HostRoute::open(Run {
        config_root: &config_root,
        project: &start.project,
        root: starting.root,
        chat,
        run,
        desktop: start.forge.as_ref().zip(beside.forge_streams()),
        exe: std::env::current_exe().map_err(|why| why.to_string())?,
        routes: &routes,
    })
}

/// **The forge route of a chat started on a runner** (#8734): its doors opened in this machine's
/// forge route root, held by its host, and what its sandbox is wired from; `None` where its start
/// carried none, it has no sandbox to wire, its host opens no forge streams, or its doors could
/// not open, and then it keeps the token connections it had.
#[cfg(unix)]
fn forwarded_route(
    start: &StartProgram,
    sandboxed: bool,
    beside: &dyn Beside,
) -> Option<(crate::forgewire::Inputs, crate::forge::reopened::Kept)> {
    let forwarded = start.forge.as_ref().filter(|_| sandboxed)?;
    let opens = beside.forge_streams()?;
    match opened_doors(forwarded, opens) {
        Ok((doors, inputs)) => {
            beside.hold(Box::new(doors));
            let kept = crate::forge::reopened::Kept::of_desktop(forwarded, &inputs);
            beside.hold(Box::new(kept.wire_folder()));
            Some((inputs, kept))
        }
        Err(why) => {
            tracing::warn!(
                "purlis: a runner chat's forge doors did not open ({why}); it keeps its token \
                 connections"
            );
            None
        }
    }
}

/// **A runner's doors for `forwarded`**, opened in this machine's forge route root, and what a
/// sandbox is wired to them from; or why they did not open (#8734).
#[cfg(unix)]
fn opened_doors(
    forwarded: &purlis_session_protocol::forge::Forwarded,
    opens: purlis_session_protocol::forge::Opens,
) -> std::io::Result<(
    crate::forge::forwarding::RunnerDoors,
    crate::forgewire::Inputs,
)> {
    let root = crate::forgewire::route_root(&crate::sandbox::Machine::this())
        .ok_or_else(|| std::io::Error::other("this machine has no forge route folder"))?;
    crate::forge::forwarding::route_for(forwarded, opens, &root, std::env::current_exe()?)
}

/// The variable a Probe's clone reaches its script in, never spliced into the script (#8288).
pub const PROBE_CLONE_ENV: &str = "PURLIS_PROBE_CLONE";

/// The variable the repository a Probe pushes to reaches its script in (#8288): the one its
/// route records, never the clone's own remote.
pub const PROBE_REMOTE_ENV: &str = "PURLIS_PROBE_REMOTE";

/// **The script a Probe runs** (#8288, ADR 0128 as amended 2026-12-05): `gh` reaches the forge,
/// then git pushes dry, to the repository [`PROBE_REMOTE_ENV`] names, the commit the clone
/// [`PROBE_CLONE_ENV`] names is at. Each failure exits with its own code
/// ([`purlis_session_protocol::probe`]), and nothing it prints is kept, as nothing reads it (ADR
/// 0076). The push is made from a bare repository of its own that borrows the clone's objects,
/// so the clone's hooks and remote settings play no part in it. **It ignores every git config but
/// its own.** A repository it cannot make is no
/// failed push: it exits [`purlis_session_protocol::probe::NOT_SET_UP`], and so does a clone it
/// cannot read (no folder, no objects, no commit), where the forge was never asked.
fn probe_script() -> String {
    use purlis_session_protocol::probe::{GH_FAILED, NOT_SET_UP, PASSED, PUSH_FAILED};
    format!(
        "export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1; \
         gh api user >/dev/null 2>&1 || exit {GH_FAILED}; \
         cd \"${PROBE_CLONE_ENV}\" 2>/dev/null || exit {NOT_SET_UP}; \
         common=$(git -c core.fsmonitor=false rev-parse --git-common-dir 2>/dev/null) \
         || exit {NOT_SET_UP}; \
         objects=$(cd \"$common/objects\" 2>/dev/null && pwd) || exit {NOT_SET_UP}; \
         head=$(git -c core.fsmonitor=false rev-parse --verify --quiet HEAD) || exit {NOT_SET_UP}; \
         bare=$(mktemp -d \"${{TMPDIR:-/tmp}}/purlis-probe.XXXXXX\") \
         || exit {NOT_SET_UP}; \
         trap 'rm -rf \"$bare\"' EXIT; \
         git init --quiet --bare --template= \"$bare\" >/dev/null 2>&1 || exit {NOT_SET_UP}; \
         echo \"$objects\" >\"$bare/objects/info/alternates\" || exit {NOT_SET_UP}; \
         git --git-dir=\"$bare\" -c core.hooksPath=/dev/null push --dry-run --no-verify \
         \"${PROBE_REMOTE_ENV}\" \"$head:refs/heads/purlis-try-it\" >/dev/null 2>&1 \
         || exit {PUSH_FAILED}; \
         exit {PASSED}"
    )
}

/// **Composes a Probe** (#8288): its fixed script, by `/bin/sh`, inside the sandbox of the
/// profile its start names, wired to doors of its own for the start's forge route and held with
/// its confinement, so they end with it. Nothing of a harness is armed: no hooks, no skills, no
/// first message, no settings. Refused, with nothing started, wherever it would not prove the
/// desktop's route ([`probe_refusal`]).
#[cfg(unix)]
fn compose_probe(
    starting: &Starting<'_>,
    ready: crate::start::Ready,
    kit: &Kit,
    beside: &dyn Beside,
) -> Result<Launch, String> {
    let (root, start) = (starting.root, starting.start);
    let clone = probe_clone(start)?;
    let Some(mut applied) = ready.sandbox else {
        return Err(PROBE_NOT_SANDBOXED.to_owned());
    };
    // Claude Code's own sandbox holds Claude Code alone: a shell under it would hold nothing.
    if matches!(applied.form(), crate::sandbox::Form::ClaudeCode(_)) {
        return Err(PROBE_NOT_WRAPPED.to_owned());
    }
    let Some(forwarded) = start.forge.as_ref() else {
        return Err(PROBE_NO_ROUTE.to_owned());
    };
    let Some(opens) = beside.forge_streams() else {
        return Err(PROBE_NO_STREAMS.to_owned());
    };
    let repo = probe_repo(forwarded)?;
    let cwd = ready.cwd.clone().unwrap_or_else(|| root.to_path_buf());
    let clone = probe_clone_in(&cwd, clone)?;
    applied
        .hold_kit(kit.armed_with(), &cwd, &[])
        .map_err(|refused| refused.to_string())?;
    // A Probe whose doors do not open is never started on what the runner has of its own: it
    // would prove the runner's forge connections, not the desktop's sign-in.
    let (doors, inputs) = opened_doors(forwarded, opens).map_err(|why| {
        format!(
            "{PROBE_DOORS_DID_NOT_OPEN}: {why}. Nothing was started, and the runner's own forge \
             connections were not tried. Start the check again."
        )
    })?;
    beside.hold(Box::new(doors));
    // Only so its wiring goes with it: a check is not taken back.
    let kept = crate::forge::reopened::Kept::of_desktop(forwarded, &inputs);
    beside.hold(Box::new(kept.wire_folder()));
    let applied = applied.with_forge_route(inputs);
    let plan = applied.plan().ok_or_else(|| PROBE_NOT_WRAPPED.to_owned())?;
    let (confinement, _) = confined(&plan, beside)?;
    // Each harness's wrap puts the program and its words inside it; a wrap that adds words of
    // its own (Codex's flags) puts them after the script, where the shell reads them as its
    // positional parameters, which the script never reads.
    let line = applied.line(
        crate::sandbox::Words {
            program: PROBE_SHELL.to_owned(),
            command: Vec::new(),
            armed: Vec::new(),
            charters: vec!["-c".to_owned(), probe_script()],
        },
        &crate::sandbox::At {
            cwd: Some(&cwd),
            hook_socket: None,
            read_here: None,
            confinement: Some(&confinement),
            no_opt_out: false,
            purlis: applied.wrap_program(),
        },
    )?;
    applied.ready_to_start(&cwd)?;
    // Its `gh` keeps its settings in its own temporary folder, never the runner's home, where
    // the runner's own sign-in may be.
    let mut wrapped = line.env;
    let _ = kept.wired_by(&wrapped, root);
    wrapped.extend(forge_programs_settings_in(&wrapped));
    wrapped.push((PROBE_CLONE_ENV.to_owned(), clone.display().to_string()));
    wrapped.push((PROBE_REMOTE_ENV.to_owned(), probe_remote(repo)));
    let env = finished_env(
        Vec::new(),
        Vec::new(),
        wrapped,
        &Watched {
            cwd: Some(&cwd),
            sandboxed: true,
            id: start.program.as_deref(),
            policy: Some(&crate::enforcement::at_start(root).spelled()),
        },
        kit.binary.as_deref(),
    );
    Ok(Launch {
        program: line.program,
        args: line.args,
        cwd: Some(cwd.display().to_string()),
        set: env,
        strip: declared_identity_vars(root),
        pass: Vec::new(),
        declared: Vec::new(),
        harness: None,
        git_hooks: None,
        reporting: None,
        confinement: confinement.held_as().map(str::to_owned),
        prompt_key: None,
        pools_held: None,
    })
}

#[cfg(not(unix))]
fn compose_probe(
    _starting: &Starting<'_>,
    _ready: crate::start::Ready,
    _kit: &Kit,
    _beside: &dyn Beside,
) -> Result<Launch, String> {
    Err(PROBE_NOT_ON_THIS_SYSTEM.to_owned())
}

/// The program a Probe's script runs in.
const PROBE_SHELL: &str = "/bin/sh";

/// **The clone a Probe's start names**, a folder below its workspace (#8288): refused where it
/// names none, or one that is absolute or climbs out of the workspace.
fn probe_clone(start: &StartProgram) -> Result<&Path, String> {
    let clone = start
        .probe_clone
        .as_deref()
        .ok_or_else(|| PROBE_NO_CLONE.to_owned())?;
    let path = Path::new(clone);
    let below = !clone.is_empty()
        && path
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
    if below {
        Ok(path)
    } else {
        Err(PROBE_CLONE_OUTSIDE.to_owned())
    }
}

/// **Where a Probe's clone is**, its links resolved (#8288): refused where it is not a folder
/// there, or resolves to the workspace itself or outside it, as through a link.
#[cfg(unix)]
fn probe_clone_in(workspace: &Path, clone: &Path) -> Result<std::path::PathBuf, String> {
    let there = |path: &Path| {
        path.canonicalize()
            .ok()
            .filter(|resolved| resolved.is_dir())
            .ok_or_else(|| PROBE_CLONE_NOT_THERE.to_owned())
    };
    let (workspace, clone) = (there(workspace)?, there(&workspace.join(clone))?);
    if clone.starts_with(&workspace) && clone != workspace {
        Ok(clone)
    } else {
        Err(PROBE_CLONE_OUTSIDE.to_owned())
    }
}

/// **The repository a Probe pushes to**: the one its route records, so a check names what it
/// proved (#8288).
#[cfg(unix)]
fn probe_repo(
    forwarded: &purlis_session_protocol::forge::Forwarded,
) -> Result<&purlis_session_protocol::forge::Repo, String> {
    match forwarded.repos.as_slice() {
        [repo] => Ok(repo),
        _ => Err(PROBE_NOT_ONE_REPO.to_owned()),
    }
}

/// The address of `repo` on its forge, which the route's doors take a Probe's push to.
#[cfg(unix)]
fn probe_remote(repo: &purlis_session_protocol::forge::Repo) -> String {
    format!("https://{}/{}/{}.git", repo.host, repo.owner, repo.name)
}

/// Why a Probe is not started where its profile's chat would run outside the sandbox.
pub const PROBE_NOT_SANDBOXED: &str = "a forge check runs only inside purlis's sandbox, wired to \
     the desktop's sign-in, and this profile's chats run without it here, so nothing was started. \
     Check with a profile that runs sandboxed.";

/// Why a Probe is not started where its profile's sandbox does not hold a program it starts.
pub const PROBE_NOT_WRAPPED: &str = "a forge check runs only in a sandbox that purlis wraps \
     around the program it starts, and this profile's sandbox is the harness's own, so nothing was \
     started. Check with a profile that purlis sandboxes on this runner.";

/// Why a Probe is not started where its start carried no forge route.
pub const PROBE_NO_ROUTE: &str = "a forge check proves the forge sign-in of the desktop that \
     starts it, and this start carried none, so nothing was started. Start it from the desktop's \
     Try it.";

/// Why a Probe is not started where its host opens no forge streams to the desktop.
pub const PROBE_NO_STREAMS: &str = "a forge check proves the desktop's forge sign-in, and this \
     runner has no way to carry a forge call to the desktop on this link, so nothing was started. \
     Start it from the desktop's Try it.";

/// **The lead of why a Probe is not started where its doors did not open**, the reason after it:
/// never on the runner's own forge connections instead.
pub const PROBE_DOORS_DID_NOT_OPEN: &str = "a forge check proves the desktop's forge sign-in, \
     and this runner could not open its route to the desktop";

/// Why a Probe is not started where its start names no clone.
pub const PROBE_NO_CLONE: &str = "a forge check pushes dry from one of the workspace's clones, \
     and this start named none, so nothing was started. Name a clone with a forge remote.";

/// Why a Probe is not started where the clone its start names is not a folder in its workspace.
pub const PROBE_CLONE_NOT_THERE: &str = "a forge check pushes dry from a clone in its \
     workspace, and the folder this start named is not there, so nothing was started. Name a \
     clone in the workspace.";

/// Why a Probe is not started where its route does not record exactly one repository.
pub const PROBE_NOT_ONE_REPO: &str = "a forge check pushes dry to the one repository its \
     route names, and this route named none or several, so nothing was started. Start it from \
     the desktop's Try it.";

/// Why a Probe is not started on a runner purlis cannot sandbox it on.
pub const PROBE_NOT_ON_THIS_SYSTEM: &str = "a forge check runs only on a Linux or macOS runner, \
     where purlis sandboxes it, and this runner is neither, so nothing was started.";

/// Why a Probe is not started where its clone is not below its workspace.
pub const PROBE_CLONE_OUTSIDE: &str = "a forge check pushes dry from a clone inside its \
     workspace, and this start named a folder outside it, so nothing was started. Name a clone \
     in the workspace.";

/// **Refuses a start that is not a Probe and names a Probe's clone** (#8288).
fn not_a_probe_with_a_clone(start: &StartProgram) -> Result<(), String> {
    if start.kind != ProgramKind::Probe && start.probe_clone.is_some() {
        return Err(NOT_A_PROBE_WITH_A_CLONE.to_owned());
    }
    Ok(())
}

/// Why a Probe is not started by a launch of the window's own words.
pub const NO_PROBE_BY_ITS_WORDS: &str = "a forge check is composed by the runner it runs on, \
     and this one came with a program of its own, so nothing was started. Start it from the \
     desktop's Try it.";

/// Why a start that is not a Probe is not started where it names a Probe's clone.
pub const NOT_A_PROBE_WITH_A_CLONE: &str = purlis_session_protocol::probe::NOT_A_PROBE_WITH_A_CLONE;

/// Whether the profile of the chat `ready` starts hands its program a key or a cloud's
/// credentials.
fn hands_credentials(ready: &crate::start::Ready) -> bool {
    ready
        .sign_in
        .as_ref()
        .is_some_and(|sign_in| !sign_in.credentials.is_empty())
}

/// [`compose`] from what [`crate::start::ready`] decided for it: the seam a test hands a sandbox
/// compiled for another machine through.
pub fn compose_ready(
    starting: &Starting<'_>,
    ready: crate::start::Ready,
    kit: &Kit,
    beside: &dyn Beside,
) -> Result<Launch, String> {
    // Credentials never pass in a launch.
    if hands_credentials(&ready) {
        return Err(NOT_HANDED.into());
    }
    composed(starting, ready, kit, beside).map(|(launch, _)| launch)
}

/// **A chat started with no window runs in the sandbox or is not started**, as one started from a phone
/// is ([`crate::sandbox::decide_granted`]): one its project's home starts itself, and one started over
/// any link but a window's, this machine's or its desktop's. Only who started it may choose otherwise.
fn with_no_window_in_the_sandbox(
    starting: &Starting<'_>,
    ready: &crate::start::Ready,
) -> Result<(), String> {
    use purlis_session_protocol::auth::Scope;
    let from_a_window = [Scope::LocalUi, Scope::RemoteLink]
        .iter()
        .any(|scope| scope.word() == starting.started_by);
    if from_a_window || ready.sandbox.is_some() || starting.start.without_sandbox {
        return Ok(());
    }
    let why =
        ready
            .floorless
            .as_deref()
            .map_or("purlis could not apply the sandbox here.", |why| {
                why.strip_prefix("This chat runs with no sandbox: ")
                    .unwrap_or(why)
            });
    Err(format!(
        "A chat started with no window runs only in the sandbox: {} Nothing was started.",
        why.trim_end()
    ))
}

/// The launch of the chat `starting` starts, and, beside it, what its profile hands its program:
/// its caller has checked that this host may read any.
fn composed(
    starting: &Starting<'_>,
    ready: crate::start::Ready,
    kit: &Kit,
    beside: &dyn Beside,
) -> Result<(Launch, crate::profilesignin::Handed), String> {
    let (root, start) = (starting.root, starting.start);
    if start.kind == ProgramKind::Probe {
        return compose_probe(starting, ready, kit, beside)
            .map(|launch| (launch, crate::profilesignin::Handed::default()));
    }
    with_no_window_in_the_sandbox(starting, &ready)?;
    let cwd = ready.cwd.clone().unwrap_or_else(|| root.to_path_buf());
    let mut ready = told_first(ready, start.first_message.as_deref())?;
    ready.env.extend(studio_env_of(starting));
    // What it is armed with, never where it writes, and never written by it.
    if let Some(applied) = ready.sandbox.as_mut() {
        applied
            .hold_kit(kit.armed_with(), &cwd, &ready.env)
            .map_err(|refused| refused.to_string())?;
    }
    // **A chat started on a runner with its forge route on the desktop** (#8734): its doors here,
    // which carry each of its forge connections to the window, held with its confinement, and
    // its sandbox wired to them as a desktop chat's is to the desktop's. On a native SSH host with
    // a credential for the project, the route itself is here (#10267).
    #[cfg(unix)]
    let route_kept = match forge_route(starting, ready.sandbox.is_some(), beside) {
        Some((inputs, kept)) => {
            ready.sandbox = ready
                .sandbox
                .take()
                .map(|applied| applied.with_forge_route(inputs));
            Some(kept)
        }
        None => None,
    };
    // On a native host, the tools its project declares (#10270).
    if let Some(machine) = beside.native_host() {
        ready.sandbox = ready
            .sandbox
            .take()
            .map(|applied| applied.with_project_tools(&machine, &cwd, &ready.program));
    }
    let persona = persona_of(&ready.env, root);
    let sandbox = ready.sandbox.as_ref();
    // Whether the plane's skills reach it, read once: its desktop's word, where it says (SK-20b).
    let plane_skills = plane_skills_of(starting);
    // No app state, no record of the folders there at a sandboxed chat's start (#3718): such a
    // chat is not started, and nothing about its start is written.
    if sandbox.is_some()
        && plane_skills
        && start.program.is_some()
        && let Some(refused) = crate::skills::levels::refusal_for_a_sandboxed_start(root)
    {
        return Err(refused);
    }
    // A sandboxed chat could make a workspace or persona folder while it runs: the ones there
    // now are noted as not its own (SK-9), before it is armed, and before anything about its start is
    // written, so a start refused here records nothing.
    if sandbox.is_some()
        && plane_skills
        && let Some(id) = start.program.as_deref()
    {
        let name = start
            .number
            .map_or_else(|| id.to_owned(), |number| number.to_string());
        match crate::skills::levels::note_or_hold(root, id, &name) {
            Ok(None) => {}
            Ok(Some(why)) => tracing::warn!(
                "purlis: a sandboxed chat's start was not noted for its skills ({why}); every \
                 workspace and persona folder made since waits for the person's Accept"
            ),
            Err(refused) => return Err(refused),
        }
    }
    #[cfg(unix)]
    crate::forge::hostroute::credential::forgotten_unless_held(
        crate::machine::config_root_a_start_may_change().as_deref(),
        start.kind,
        &sandbox.map_or(session::RunSandbox::Off, |applied| {
            session::RunSandbox::By(applied.backend_word().unwrap_or("proxy").to_owned())
        }),
    )?;
    // What the start decided about the sandbox, written before anything runs (ADR 0067 §7).
    let (trust, counted) =
        crate::sandbox::at_start(ready.unsandboxed.as_ref(), sandbox.is_some(), false, true);
    if let Some(change) = &trust {
        recorded(change, start, ready.harness, persona.as_deref(), beside)?;
    }
    // Read once `armed` has checked the start is not refused (#3461), and routed by the router
    // its persona or workspace chose (SK-15b).
    let skills = std::cell::LazyCell::new(|| {
        let built_in = kit.plugin.as_deref().and_then(crate::skills::in_bundle);
        ChatSkills::read(
            plane_skills,
            root,
            ready.harness,
            Some(&cwd),
            persona.as_deref(),
        )
        .own_read(ready.harness, Some(&cwd), sandbox.is_none(), &ready.env)
        .plugins_read(ready.harness, Some(&cwd), sandbox.is_none(), &ready.env)
        .routed_by(built_in.as_deref(), ready.harness, beside.router().as_ref())
    });
    let armed = armed(&Arming {
        root,
        kit,
        harness: ready.harness,
        cwd: Some(&cwd),
        plugins: &ready.plugins,
        sandbox,
        persona: persona.as_deref(),
        env: &ready.env,
        // The host starts no grade's chat: a grade is the window's (SK-16).
        graded: false,
        skills: &skills,
    })?;
    let (hooks, armed_env) = armed;
    // What it was armed with, by name and level, for its host to answer its start and a window
    // that takes it back (#4218): as Use skill… works its set out, from what its start read.
    if let Some(harness) = ready.harness {
        let built_in = kit.plugin.as_deref().and_then(crate::skills::in_bundle);
        beside.armed(armed_skills(&crate::skills::for_use_skill(
            &crate::skills::Running {
                plane: root,
                workspace: skills.workspace.as_deref(),
                persona: skills.persona.as_deref(),
                harness,
                built_in: built_in.as_deref(),
                plane_skills,
                start: Some(&skills),
            },
        )));
    }
    // **What it starts without here** (SK-5d, #2977; #6078): read as the window reads a chat of
    // its own (SK-5), by its harness's own adapter and this machine's copy of the plane and the
    // repo, and told its host whole, so its window says on its tab what a chat of its own would.
    if let Some(said) = skills_not_here(&skills, kit, ready.harness, &ready.env)
        .and_then(|not| not_there_of(not).bounded())
    {
        beside.not_there(said);
    }
    // No watcher of the project's own settings runs here, so a sandboxed Claude Code chat is
    // started on the person's settings and purlis's, as the window starts one it cannot watch.
    let hooks = if sandbox.is_some() && ready.harness == Some(Harness::ClaudeCode) {
        let screened = crate::harness::claude::project::screen(Some(&cwd));
        crate::harness::claude::project::limited(hooks, &screened)?
    } else {
        hooks
    };
    let (confinement, live) = match sandbox.and_then(crate::sandbox::Applied::plan) {
        Some(plan) => {
            let (confinement, id) = confined(&plan, beside)?;
            (Some(confinement), beside.reach_of(&id))
        }
        None => (None, None),
    };
    let socket = starting
        .reporting
        .map(|reporting| PathBuf::from(&reporting.socket));
    // Its own read-here folder (#9961), as the window's own start makes one.
    let read_here = sandbox
        .filter(|applied| {
            applied.keeps_reads_here(
                kit.read_here.as_deref(),
                Some(&cwd),
                &hooks,
                start.program.as_deref(),
            )
        })
        .and_then(|_| {
            read_here_folder(
                kit.read_here.as_deref(),
                root,
                start.program.as_deref(),
                starting
                    .prompt_key
                    .and_then(crate::skillspan::PromptSalt::answered)
                    .as_ref(),
                socket.as_deref(),
                persona.as_deref(),
                Some(starting.number),
            )
        });
    let (program, args, wrapped) = match sandbox {
        Some(applied) => {
            let line = applied.line(
                crate::sandbox::Words {
                    program: ready.program.clone(),
                    command: ready.command.clone(),
                    armed: hooks,
                    charters: ready.args.clone(),
                },
                &crate::sandbox::At {
                    cwd: Some(&cwd),
                    hook_socket: socket.as_deref(),
                    read_here: read_here.as_deref(),
                    confinement: confinement.as_ref(),
                    no_opt_out: false,
                    // purlis's own program as the start checked it (#1040).
                    purlis: applied.wrap_program(),
                },
            )?;
            // What is in its folders as it starts, before its program can change them, as the
            // window records it for a chat of its own (#10542). A chat with no id can't be told of.
            if let Some(id) = start.program.as_deref() {
                crate::sandbox::arrived::looks::began(
                    root,
                    id,
                    None,
                    applied.arrived_watch(Some(&cwd), &crate::sandbox::Machine::this()),
                );
            }
            (line.program, line.args, line.env)
        }
        None => (ready.program.clone(), ready.command_line(hooks), Vec::new()),
    };
    // Its wire folder is made with its line, so what a next host opens its route by is whole now.
    #[cfg(unix)]
    if let Some(kept) = route_kept.and_then(|kept| kept.wired_by(&wrapped, root).to_value()) {
        beside.keeps_its_route(kept);
    }
    // Settings too long for one word of a command line go through a file of their own (SK-9).
    let args = match start.program.as_deref() {
        Some(id) => settings_in_a_file(kit.chat_settings.as_deref(), root, id, args)?,
        None => args,
    };
    // Past every refusal: what the sandbox readies outside it before the chat starts.
    if let Some(applied) = sandbox {
        applied.ready_to_start(&cwd)?;
    }
    // The same test as what holds their folders in the home (`kept_by_purlis`).
    let mut wrapped = wrapped;
    if sandbox.is_some() && crate::sandbox::Machine::this().is_a_runner() {
        wrapped.extend(forge_programs_settings_in(&wrapped));
    }
    let env = finished_env(
        ready.env.clone(),
        armed_env,
        wrapped,
        &Watched {
            cwd: Some(&cwd),
            sandboxed: sandbox.is_some(),
            id: start.program.as_deref(),
            policy: Some(&crate::enforcement::at_start(root).spelled()),
        },
        kit.binary.as_deref(),
    );
    let env = match sandbox.and_then(|applied| applied.ssh_route(confinement.as_ref())) {
        Some(route) => route.first_on_path(env),
        None => env,
    };
    // The last that can refuse it: nothing is read for a start that was not to be, and one its
    // key refuses leaves no run behind.
    let handed = handed_at_home(starting, beside, ready.sign_in.as_ref(), persona.as_deref())?;
    // The run this start begins, written before its program can send a line (ADR 0066), and the
    // new chat counted towards this machine's opt-out rate (ADR 0067 §7, ruling V78 d).
    if let Err(why) = begun(starting, &ready, persona.as_deref(), sandbox, beside) {
        tracing::warn!("purlis: a composed chat's run was not written ({why})");
    }
    // Its routing record, under the run just begun, where its arming asked a router extension
    // (SK-15b).
    if let Some(routed) =
        std::cell::LazyCell::get(&skills).and_then(|skills| skills.routed.as_ref())
        && let Err(why) = routed_recorded(starting, &routed.record, beside)
    {
        tracing::warn!("purlis: a composed chat's routing record was not written ({why})");
    }
    if let Some(counted) = counted
        && let Err(why) = crate::sandbox::local::count(root, counted)
    {
        tracing::warn!("purlis: a composed chat was not counted ({why})");
    }
    // What its sandbox armed here, for a `secret exec` its desktop sends the values of (#2047);
    // a chat started without one leaves no record of an earlier chat under its number.
    match sandbox {
        None => crate::hostedchats::forget(root, starting.number),
        Some(applied) => crate::hostedchats::record(
            root,
            starting.number,
            crate::hostedchats::Composed {
                persona: persona.clone(),
                folder: cwd.clone(),
                harness: ready.harness,
                confines: applied.confines().clone(),
                live: live.map(crate::hostedchats::Reached),
            },
        ),
    }
    // Where it works, by its id, which its turns are recorded under as its hooks are heard
    // (#5427): sandboxed or not.
    if let Some(id) = start.program.as_deref() {
        crate::hostedchats::record_place(root, starting.number, id, &cwd);
    }
    let launch = Launch {
        program,
        args,
        cwd: Some(cwd.display().to_string()),
        set: env,
        strip: declared_identity_vars(root),
        pass: crate::chatenv::read(root),
        declared: ready
            .declared
            .as_ref()
            .map(|declared| declared.env.clone())
            .unwrap_or_default(),
        harness: ready.harness.map(|harness| harness.name().to_owned()),
        git_hooks: ready
            .harness
            .and(kit.git_hooks.as_ref())
            .map(|hooks| hooks.dir().display().to_string()),
        reporting: None,
        confinement: confinement
            .as_ref()
            .and_then(crate::sandbox::Confinement::held_as)
            .map(str::to_owned),
        // Given with its token, by the host that starts it ([`spec`]).
        prompt_key: None,
        pools_held: None,
    };
    Ok((launch, handed))
}

/// Why a start on a profile that hands its program a key or a cloud's credentials is not
/// composed by a host that is not its project's home.
pub const NOT_HANDED: &str = "this chat's profile hands its program a key or a cloud's \
                              credentials, which purlis reads only where the window starts a \
                              chat or on the machine that is its project's home; start it from \
                              the window";

/// `ready` with `told` as its first message, by the route its harness takes one
/// ([`crate::handoff::first_message_argv`]), last on its line, and held to what a handoff's
/// first message is held to ([`crate::handoff::bad_message`]). A harness with no such route is
/// refused here, never started without it.
pub fn told_first(
    ready: crate::start::Ready,
    told: Option<&str>,
) -> Result<crate::start::Ready, String> {
    let Some(told) = told else { return Ok(ready) };
    // Refused as a handoff's is: a message the harness would read as its own flag or
    // subcommand, an empty one, or one no command line can carry.
    if let Some(bad) = crate::handoff::bad_message(told) {
        return Err(bad.say());
    }
    ready.told(told).map_err(|_| {
        "this chat's harness takes no first message on its command line, so it was not \
         started with one; start it without, then type it"
            .to_owned()
    })
}

/// The persona the chat runs as: the one its environment names, which the core's start put
/// there, or the project's default for a new chat.
fn persona_of(env: &[(String, String)], root: &Path) -> Option<String> {
    env.iter()
        .find(|(name, _)| name == crate::active::PERSONA_ENV)
        .map(|(_, persona)| persona.clone())
        .or_else(|| crate::start::persona_for_a_new_chat(root))
}

/// Writes chat `starting`'s routing `record` in the host's event log (SK-15b), after its run's
/// `run.started`.
fn routed_recorded(
    starting: &Starting<'_>,
    record: &crate::skills::router::Record,
    beside: &dyn Beside,
) -> Result<(), String> {
    let entry = crate::eventlog::Entry::SkillRouted {
        plane: starting.root.to_path_buf(),
        number: starting.number,
        record: record.clone(),
    };
    serde_json::to_value(entry)
        .map_err(|why| why.to_string())
        .and_then(|entry| beside.record(entry))
}

/// **Writes the run `starting` begins** in the host's event log, as the window writes a run of
/// its own: under the start's chat and run, with what the start decided, and who started it.
/// A run that is not written is said in the host's log, as the window says one, and the chat
/// still starts.
fn begun(
    starting: &Starting<'_>,
    ready: &crate::start::Ready,
    persona: Option<&str>,
    sandbox: Option<&crate::sandbox::Applied>,
    beside: &dyn Beside,
) -> Result<(), String> {
    use crate::eventlog::{Attributes, Began, Entry, NONE};
    let start = starting.start;
    let (Some(chat), Some(run)) = (start.program.as_deref(), start.run.as_deref()) else {
        return Err("the start names no chat and run for its run to begin under".to_owned());
    };
    let none = || Some(NONE.to_owned());
    let attributes = Attributes {
        persona: persona.map(str::to_owned).or_else(none),
        harness: ready
            .harness
            .map_or_else(none, |harness| Some(harness.name().to_owned())),
        profile: start.profile.clone(),
        model_source: ready
            .sign_in
            .as_ref()
            .map(|sign_in| sign_in.kind.word().to_owned()),
        provider: None,
        model: None,
        sandbox: sandbox.map_or_else(none, |applied| applied.backend_word().map(str::to_owned)),
        conversation: ready.session.as_ref().map(ToString::to_string),
        started_by: Some(starting.started_by.to_owned()),
        // What the start resolved (R-227), as it was made here: by no grant of the window's.
        protection: Some(crate::sandbox::protection::at_start(
            starting.root,
            persona,
            &crate::sandbox::Made::Unnamed,
            sandbox,
            ready.unsandboxed.as_ref(),
        )),
    };
    let cause = if start.resume.is_some() {
        Began::Reopen
    } else {
        Began::Start
    };
    let entry = Entry::Begin {
        plane: starting.root.to_path_buf(),
        number: starting.number,
        chat: chat.to_owned(),
        run: run.to_owned(),
        cause,
        attributes,
        held: false,
        trust: None,
    };
    serde_json::to_value(entry)
        .map_err(|why| why.to_string())
        .and_then(|entry| beside.record(entry))
}

/// Writes the trust event `change` under the start's own chat and run, or refuses the start
/// where it is a person's opt-out that cannot be written (ADR 0067 §7).
fn recorded(
    change: &crate::sandbox::Change,
    start: &StartProgram,
    harness: Option<Harness>,
    persona: Option<&str>,
    beside: &dyn Beside,
) -> Result<(), String> {
    use crate::sandbox::{By, Change, Lifted};
    let written = match (start.program.as_deref(), start.run.as_deref()) {
        (Some(chat), Some(run)) => serde_json::to_value(crate::eventlog::Entry::Trust {
            chat: chat.to_owned(),
            run: run.to_owned(),
            kind: change.kind().to_owned(),
            body: change.body(harness, persona),
        })
        .map_err(|why| why.to_string())
        .and_then(|entry| beside.record(entry)),
        _ => Err("the start names no chat and run to write it under".to_owned()),
    };
    match (written, change) {
        (Ok(()), _) => Ok(()),
        (
            Err(why),
            Change::Off(Lifted {
                by: By::Person | By::YourLevel(_),
                ..
            }),
        ) => Err(format!(
            "purlis could not record that this chat would run without the sandbox ({why}), so \
             it was not started. An opt-out is always recorded."
        )),
        (Err(why), _) => {
            tracing::warn!("purlis: a composed chat's sandbox was not recorded ({why})");
            Ok(())
        }
    }
}

/// The longest `--settings` JSON a chat's command line carries as it is (SK-9, #2772): under the
/// one word Linux starts a program with (`MAX_ARG_STRLEN`, 128 KiB), with room for the rest. A
/// longer one, such as a Claude Code chat's in a project with many workspaces and personas, each
/// level of which it is denied writing, goes through a file.
pub const SETTINGS_IN_A_WORD: usize = 120 * 1024;

/// The folder of the plane's state chats' settings files were kept in by earlier builds
/// (`<state>/chat-settings`): never read now, swept ([`sweep_settings`]), and held as an
/// integrity path.
pub const SETTINGS_DIR: &str = "chat-settings";

/// **`args` with a `--settings` JSON longer than [`SETTINGS_IN_A_WORD`] put in a file**, the
/// chat `id`'s in `folder`, the app data folder's [`CHAT_SETTINGS`], under the clone key of the
/// project at `root` (`<app data>/chat-settings/<clone key>/<id>.<digest>.json`, private,
/// written through folder handles with no link followed), and its path in the JSON's place:
/// Claude Code reads `--settings` as JSON or as a file. The app data folder is outside every
/// plane, so the file sits apart from what a chat works in. Its name carries the digest of what
/// purlis wrote ([`settings_digest`]), so what it is read back as is only ever what was written
/// ([`settings_from_its_file`]). Words with a shorter one, or none, are as they were. Refused for
/// an id that is no chat's, and where purlis has no data folder.
pub fn settings_in_a_file(
    folder: Option<&Path>,
    root: &Path,
    id: &str,
    mut args: Vec<String>,
) -> Result<Vec<String>, String> {
    let Some(at) = args
        .iter()
        .position(|word| word == "--settings")
        .map(|flag| flag + 1)
        .filter(|&at| at < args.len())
    else {
        return Ok(args);
    };
    if args[at].len() <= SETTINGS_IN_A_WORD || !args[at].starts_with('{') {
        return Ok(args);
    }
    if crate::reopen::a_ulid(id).is_none() {
        return Err(
            "a chat with no id of its own was not started: its settings are too long \
                    for its command line"
                .to_owned(),
        );
    }
    let Some(folder) = folder else {
        return Err(
            "a chat whose settings are too long for its command line was not started: purlis \
             has no data folder to keep them in"
                .to_owned(),
        );
    };
    std::fs::create_dir_all(folder).map_err(|why| why.to_string())?;
    crate::profiletrust::private_dir(folder).map_err(|why| why.to_string())?;
    let key = crate::plane::CloneKey::of(root);
    let rel = std::path::PathBuf::from(key.as_str()).join(format!(
        "{id}.{}.json",
        settings_digest(args[at].as_bytes())
    ));
    // Chats start side by side (a record put back at launch starts them all): another start may
    // make the clone key's folder, or write this very file, between a read and a write. Its name
    // carries the digest of what it holds, so a file already holding these settings is written,
    // whoever wrote it, and one write that lost such a race is tried once more.
    let write = || -> Result<(), String> {
        let was = crate::proposed::read_pinned(folder, &rel)
            .map_err(|_| "a chat's settings file is not a plain file, so it was not started")?;
        if was.as_deref() == Some(args[at].as_bytes()) {
            return Ok(());
        }
        let base = was
            .as_deref()
            .and_then(|bytes| crate::proposed::base_of(Some(bytes)));
        crate::proposed::write_pinned_making(folder, &rel, base.as_deref(), &args[at], &|_, _| true)
            .map_err(|_| {
                "a chat's settings could not be written to its file, so it was not started"
                    .to_owned()
            })
    };
    write().or_else(|_| write())?;
    args[at] = folder.join(&rel).display().to_string();
    Ok(args)
}

/// The digest a chat's settings file is named by: the first 32 hex digits of the SHA-256 of what
/// it holds.
fn settings_digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The chat id and the digest a chat's settings file `name` is named by, where it is one:
/// `<chat id>.<digest>.json`.
fn settings_file_name(name: &str) -> Option<(String, &str)> {
    let (id, digest) = name.strip_suffix(".json")?.split_once('.')?;
    let id = crate::reopen::a_ulid(id)?;
    (digest.len() == 32 && digest.bytes().all(|b| b.is_ascii_hexdigit())).then_some((id, digest))
}

/// The parts of `path` a chat's settings file purlis writes is named by: the [`CHAT_SETTINGS`]
/// folder, the plane's clone key, and the file's name with its digest.
fn settings_file_parts(path: &Path) -> Option<(&Path, &str, &str, &str)> {
    let name = path.file_name()?.to_str()?;
    let (_, digest) = settings_file_name(name)?;
    let plane = path.parent()?;
    let key = plane.file_name()?.to_str()?;
    crate::plane::CloneKey::parse(key)?;
    let folder = plane.parent()?;
    (folder.file_name()? == CHAT_SETTINGS).then_some((folder, key, name, digest))
}

/// **Whether `path` is named as a chat's settings file purlis writes**
/// (`<app data>/chat-settings/<clone key>/<chat id>.<digest>.json`), whatever it holds now.
pub fn names_a_settings_file(path: &Path) -> bool {
    settings_file_parts(path).is_some()
}

/// **The settings in `path`, where it is a chat's settings file purlis wrote**
/// ([`settings_in_a_file`]): `<app data>/chat-settings/<clone key>/<chat id>.<digest>.json`,
/// read without following a link, and only while what it holds is what its name's digest says
/// was written. `None` for any other path, a file in the plane's state among them, and for a
/// file that holds anything else.
pub fn settings_from_its_file(path: &Path) -> Option<serde_json::Value> {
    let (folder, key, name, digest) = settings_file_parts(path)?;
    let bytes = crate::proposed::read_pinned(folder, &Path::new(key).join(name)).ok()??;
    if settings_digest(&bytes) != digest {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// **Removes every settings file of the project at `root` whose chat is not among `open`**,
/// older than a couple of minutes (the time between a start writing it and the chat being on
/// the app's record), in `folder`, the app data folder's [`CHAT_SETTINGS`]; and every file an
/// earlier build kept in the plane's state ([`SETTINGS_DIR`]) past that time, whatever its chat,
/// as none is read now. The app's, each time it writes that record. Only names this module makes,
/// through each folder's handle.
pub fn sweep_settings(folder: Option<&Path>, root: &Path, open: &[String]) {
    if let Some(folder) = folder {
        let key = crate::plane::CloneKey::of(root);
        sweep_in(&folder.join(key.as_str()), |name| {
            settings_file_name(name).is_some_and(|(id, _)| !open.contains(&id))
        });
    }
    sweep_in(&crate::plane::state_dir(root).join(SETTINGS_DIR), |name| {
        settings_file_name(name).is_some()
            || name
                .strip_suffix(".json")
                .and_then(crate::reopen::a_ulid)
                .is_some()
    });
}

/// Removes each file of `dir` that `goes` takes by its name, once it is older than the sweep's
/// grace, through the folder's handle with no link followed.
fn sweep_in(dir: &Path, goes: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !goes(name) {
            continue;
        }
        let young = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age < crate::skills::verbs::drafts::SWEEP_GRACE);
        if young {
            continue;
        }
        #[cfg(unix)]
        if let Ok(at) = rustix::fs::openat(
            rustix::fs::CWD,
            dir,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::DIRECTORY
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        ) {
            let _ = rustix::fs::unlinkat(&at, name, rustix::fs::AtFlags::empty());
        }
    }
}

/// What arms a chat's harness: the arguments its adapter adds, and the variables.
pub type Armed = (Vec<String>, Vec<(String, String)>);

/// What [`armed`] arms a chat from, as one value.
#[derive(Clone, Copy)]
pub struct Arming<'a> {
    pub root: &'a Path,
    pub kit: &'a Kit,
    pub harness: Option<Harness>,
    pub cwd: Option<&'a Path>,
    pub plugins: &'a crate::harness_plugin::Chosen,
    pub sandbox: Option<&'a crate::sandbox::Applied>,
    pub persona: Option<&'a str>,
    /// The chat's own variables, as its profile sets them: where its harness keeps its own
    /// config (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`), which a Try it's turn-offs are read from.
    pub env: &'a [(String, String)],
    /// **Whether it is a grade's chat** (SK-16): the start's own word, the record's `graded`,
    /// which decides its MCP limits. A start that says so in a folder that is no grade's arm,
    /// or one in a grade's arm that does not, is refused: the two never disagree in a chat that
    /// starts (the review of #3229).
    pub graded: bool,
    /// Where its plane skills come from, read once at its start ([`ChatSkills::read`], #3234):
    /// what its tab's Notice is worked out from too. Read the first time it is looked at, which
    /// [`armed`] does only once the checks that need nothing of it have passed (#3461): a start
    /// they refuse (a sandbox for another harness, a grade's mismatch, no binary for a sandbox)
    /// reads none of the chat's skill folders, its clone's included. The one refusal after it,
    /// a sandboxed chat whose harness cannot carry the arming, needs the arming built from it. A
    /// [`std::cell::LazyCell`] over the read is what a start passes.
    pub skills: &'a dyn std::ops::Deref<Target = ChatSkills>,
}

/// **What arms a chat's harness** for this session alone: the arguments and the variables its
/// adapter adds, as the window arms it. **Fail closed**: a sandbox compiled for another harness,
/// or one the harness cannot be armed to carry here, refuses the chat.
pub fn armed(arming: &Arming<'_>) -> Result<Armed, String> {
    let Arming {
        root,
        kit,
        harness,
        cwd,
        plugins,
        sandbox,
        persona,
        env,
        graded,
        skills,
    } = *arming;
    let not_carried = |then: &str| {
        crate::sandbox::under_policy(
            &crate::sandbox::policy::Locks::of(root),
            format!(
                "{}, and this app cannot hand the sandbox to this chat's harness, so nothing \
                 was started{then}",
                crate::sandbox::LEAD
            ),
        )
    };
    if let Some(applied) = sandbox
        && harness != Some(applied.harness())
    {
        return Err(not_carried("."));
    }
    // A grade's chat (SK-16): its MCP servers and tools held to purlis's read tools, as its
    // start says, and only where its folder is a grade's arm and its harness can be held so.
    let in_an_arm = cwd.is_some_and(|cwd| crate::skills::verbs::drafts::graded_piece(root, cwd));
    if graded != in_an_arm {
        return Err(if graded {
            "A grade's chat starts only in the folder a grade laid out for it, so nothing was \
             started."
        } else {
            "This folder is a grade's, and only a grade's chat starts in it, so nothing was \
             started."
        }
        .to_owned());
    }
    if graded && (harness != Some(Harness::ClaudeCode) || kit.binary.is_none()) {
        return Err(
            "A grade's chat starts on Claude Code alone, as only there can purlis hold it to a \
             grade's limits, so nothing was started."
                .to_owned(),
        );
    }
    let (Some(harness), Some(binary)) = (harness, kit.binary.as_deref()) else {
        return match sandbox {
            Some(_) => Err(not_carried(": purlis's own binary was not found.")),
            None => Ok((Vec::new(), Vec::new())),
        };
    };
    // Every check that needs nothing of the chat's skills has passed: they are read from here
    // on (#3461), as the arming below is built from them.
    let skills: &ChatSkills = skills;
    // Read for this very chat: its persona, unless a Try it's, which has none (#3234).
    debug_assert!(
        skills.tried || skills.persona.as_deref() == persona,
        "a chat is armed with the skills read for it"
    );
    // The plane's skills, where they reach the project's chats: while the Skill studio's flag is
    // on, and once the project requires them (`skills::reach_chats`, #2784): their
    // folder of links laid out here, by the host, as the git hooks are, so the adapter only
    // turns the set into words (ADR 0063 as amended 2026-10-20). Its scope, workspace and repo
    // skills were read once at its start (`ChatSkills::read`).
    let on = skills.on;
    let skills_root = skills.root.as_path();
    let workspace = skills.workspace.as_deref();
    // A Try it's scratch chat: every harness skill and plugin off, so the draft is tried alone.
    let alone;
    let plugins = if skills.tried {
        alone =
            crate::skills::verbs::drafts::alone_on(harness, &crate::harness_plugin::Env::of(env));
        &alone
    } else {
        plugins
    };
    let points = skills
        .routed
        .as_deref()
        .is_some_and(crate::skills::router::Routed::points);
    let at = on.then_some(crate::skills::PlaneSkills {
        plane: skills_root,
        workspace,
        repo: &skills.repo,
        own: &skills.own,
        routed: skills.routed.as_deref(),
    });
    let linked = laid_out_on(at, skills.persona.as_deref(), kit, harness);
    // The harness's own skills, read whether or not the plane's reach the chat (#5842).
    let own = skills.own.as_slice();
    let skills = at;
    let armed = crate::harness::Kit {
        binary,
        plugin: kit.plugin.as_deref(),
        persona: persona.map(|persona| crate::harness::As { root, persona }),
        skills,
        graded,
        // Only a grade's chat is a judge's, and only in a piece laid out as one.
        judging: graded
            && cwd.is_some_and(|cwd| crate::skills::verbs::drafts::judge_piece(root, cwd)),
        writes_its_piece: graded
            && cwd.is_some_and(|cwd| crate::skills::verbs::drafts::outcome_piece(root, cwd)),
        // And of those, one whose skill asked for a shell, held to its piece (#4476).
        runs_a_shell: graded
            && cwd.is_some_and(|cwd| crate::skills::verbs::drafts::shell_piece(root, cwd)),
        own,
        laid_out: linked.as_deref(),
    };
    // Which folder the chat is handed, for its terminal to note while it runs (SK-24).
    let held = linked.as_ref().map(|folder| {
        (
            crate::skills::SET_ENV.to_owned(),
            folder.display().to_string(),
        )
    });
    // Whether its prompt hook hands its prompts to the app for its router (SK-15c): only where
    // a router that reads prompts was chosen for it, and its list leaves skills out.
    let prompt_router =
        points.then(|| (crate::skills::PROMPT_ROUTER_ENV.to_owned(), "1".to_owned()));
    // An outcome eval's shell has a temp folder of its own (#4476), its program's and Claude
    // Code's, which its sandbox lets its commands write and which goes with its piece.
    let temp = graded
        .then(|| cwd.and_then(|cwd| crate::skills::verbs::drafts::temp_of(root, cwd)))
        .flatten()
        .map(|temp| temp.display().to_string());
    let temp = temp.into_iter().flat_map(|temp| {
        [
            ("TMPDIR".to_owned(), temp.clone()),
            (crate::sandbox::claude_wrap::TMP_ENV.to_owned(), temp),
        ]
    });
    // The chat's profile's own variables, before the arming's `env` below shadows them.
    let profile_env = env;
    match harness.state_hooks(armed, cwd, plugins, sandbox) {
        StateHooks::ThisSessionOnly { args, mut env, .. } => {
            // Its guards fail as the project's policy runs them (#7067): armed failing closed,
            // and loosened here to what its start resolves, the same its hooks are handed.
            let args = if harness == Harness::ClaudeCode {
                crate::harness::claude::under_policy(
                    args,
                    &crate::enforcement::at_start(root),
                    persons_rules_name_a_program(root, cwd, profile_env),
                )
            } else {
                args
            };
            env.extend(held);
            env.extend(prompt_router);
            env.retain(|(key, _)| key != "TMPDIR" && key != crate::sandbox::claude_wrap::TMP_ENV);
            env.extend(temp);
            Ok((args, env))
        }
        // A grade's chat is never started without its limits.
        StateHooks::None if sandbox.is_some() || graded => Err(not_carried(
            ": purlis's plugin, which carries it, was not found.",
        )),
        StateHooks::None => Ok((Vec::new(), Vec::new())),
    }
}

/// **Whether the person's ask and deny rules name a program, as the chat's live Bash guard
/// will read them** (#7155): the project's files and the layer of the chat's start folder (the
/// gate's first anchor, `session_dir`), and the person's own settings in the `CLAUDE_CONFIG_DIR`
/// the chat's profile sets (`env`), not the starting process's.
///
/// Read once, at the start: a rule added later arms the block from the next start (the accepted
/// window, `docs/policy.md`), and a layer reached only through a later `cwd` is not counted.
pub(crate) fn persons_rules_name_a_program(
    root: &Path,
    cwd: Option<&Path>,
    env: &[(String, String)],
) -> bool {
    crate::rulespelling::Rules::in_force_for_chat(root, &[cwd.unwrap_or(root)], env)
        .names_a_program()
}

/// **What arms a chat, then what its sandbox's wrap sets over both**, onto `env`: the wrap's
/// value wins over a profile's or the arming's of the same name (its proxy, its temp
/// directory), but for Claude Code's temp folder where the wrap sets no `TMPDIR` of its own.
/// There the line names the chat's own temp folder (#5675) and the arming may name a narrower
/// one, an outcome eval shell's (#4476), which its sandbox holds it to; that one stands.
/// Sorting cannot decide it, since the session applies the pairs in order and two of one name
/// would leave the later one standing.
pub fn wrapped_over(
    env: &mut Vec<(String, String)>,
    armed: Vec<(String, String)>,
    mut wrapped: Vec<(String, String)>,
) {
    let temp = crate::sandbox::claude_wrap::TMP_ENV;
    if armed.iter().any(|(key, _)| key == temp) && !wrapped.iter().any(|(key, _)| key == "TMPDIR") {
        wrapped.retain(|(key, _)| key != temp);
    }
    env.extend(armed);
    env.retain(|(key, _)| !wrapped.iter().any(|(set, _)| set == key));
    env.extend(wrapped);
}

/// **A chat's environment, finished** as every chat's is where it opens: what arms it after
/// its own, what its sandbox's wrap sets over both, what its hooks read about it, sorted, and
/// the `PATH` that finds purlis's own `binary` first.
pub fn finished_env(
    mut env: Vec<(String, String)>,
    armed: Vec<(String, String)>,
    wrapped: Vec<(String, String)>,
    watched: &Watched<'_>,
    binary: Option<&Path>,
) -> Vec<(String, String)> {
    wrapped_over(&mut env, armed, wrapped);
    what_its_hooks_read(&mut env, watched);
    env.sort();
    crate::start::with_chat_path(env, binary)
}

/// What a chat's hooks are told about it where it opens.
#[derive(Debug, Clone, Copy, Default)]
pub struct Watched<'a> {
    /// The folder it was started in.
    pub cwd: Option<&'a Path>,
    /// Whether a sandbox was applied to it.
    pub sandboxed: bool,
    /// Its own id (ADR 0066).
    pub id: Option<&'a str>,
    /// How each family of purlis's refusals runs for it, as its start resolved it (Q308a,
    /// [`crate::enforcement::at_start`], [`crate::enforcement::Resolved::spelled`]).
    pub policy: Option<&'a str>,
}

/// What a chat's hooks read about it (#1338, #1345, #1457), put in its `env`: the folder it was
/// started in, whether a sandbox was applied to it, its own id, and how its start resolved the
/// project's `[policy]` (Q308a). Whatever a profile or the
/// arming said under either name is replaced.
pub fn what_its_hooks_read(env: &mut Vec<(String, String)>, watched: &Watched<'_>) {
    let ours = [
        crate::hookwire::SANDBOXED_ENV,
        crate::sandboxblock::CHAT_DIR_ENV,
        crate::hookwire::CHAT_ID_ENV,
        crate::enforcement::ENV,
    ];
    env.retain(|(key, _)| !ours.iter().any(|one| crate::envvar::same(one, key)));
    if let Some(cwd) = watched.cwd {
        env.push((ours[1].to_owned(), cwd.display().to_string()));
    }
    if watched.sandboxed {
        env.push((ours[0].to_owned(), "1".to_owned()));
    }
    if let Some(id) = watched.id {
        env.push((ours[2].to_owned(), id.to_owned()));
    }
    if let Some(policy) = watched.policy {
        env.push((ours[3].to_owned(), policy.to_owned()));
    }
}

/// Every identity variable a vault of the project at `root` declares, both halves of each
/// binding, so a chat is started without any of them (#271 review, U6). A registry that cannot
/// be read yields none: the chat still loses every `OP_*` by prefix. Skipped in a fenced build,
/// whose vault reads would leave the fixture fence.
pub fn declared_identity_vars(root: &Path) -> Vec<String> {
    if crate::fence::FENCED {
        return Vec::new();
    }
    let ctx = crate::secrets::Ctx::new(root, crate::secrets::Env::from_process());
    let Ok(doc) = crate::secrets::registry::load_registry(&ctx) else {
        return Vec::new();
    };
    let mut names: Vec<String> = crate::secrets::registry::identity_vars(&doc)
        .into_iter()
        .flat_map(|(_, vars)| vars)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The confinement `plan` plans, started by the host, as the chat is named one, and the id the
/// host holds it by.
fn confined(
    plan: &crate::sandbox::plan::Plan,
    beside: &dyn Beside,
) -> Result<(crate::sandbox::Confinement, String), String> {
    let confined = beside.confine(&plan.wired())?;
    let id = confined.confinement.clone();
    crate::sandbox::Confinement::held_elsewhere(
        crate::sandbox::Placed::of_wire(&confined),
        Box::new(HeldByThisHost(confined.confinement)),
    )
    .map(|confinement| (confinement, id))
    .map_err(|why| why.to_string())
}

/// A confinement this host holds as its program's own: it ends with the program, so dropping
/// this ends nothing.
#[derive(Debug)]
struct HeldByThisHost(String);

impl crate::sandbox::HeldElsewhere for HeldByThisHost {
    fn id(&self) -> &str {
        &self.0
    }

    fn withdraw_port(&self, port: u16) -> Result<(), String> {
        Err(format!(
            "port {port} is withdrawn from a chat this session host composed only by its start"
        ))
    }

    fn board(&self) -> Option<std::sync::Arc<dyn crate::sandbox::Board>> {
        None
    }
}

#[cfg(test)]
mod tests;
