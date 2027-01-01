// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The first run's two commands (FR-4, #603): what this machine has, and a repository opened
//! into the local plane, laid out from the project template the operator chose (FR-17).
//!
//! The rules are `purlis_core::firstrun`'s. This module is the window's door to them: it puts
//! the answers in the shape the window draws, keeps the slow parts off the thread that draws,
//! and opens the local plane through the same trust gate every other open goes through.

use std::path::{Path, PathBuf};

use purlis_core::firstrun;
use purlis_core::forge::{Forge, Kind};
use purlis_core::noharness;
use purlis_core::repoinstructions::{self, Standing};
use purlis_core::worktree::git::presence;

use crate::opener::Opened;
use crate::planes::{PlaneId, Planes};

/// One harness, as the first-run screen lists it.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct HarnessRow {
    /// The word the plane calls it by (`claude`, `codex`, `opencode`).
    pub name: String,
    /// What the screen calls it.
    pub title: String,
    /// Whether its program is installed where charter looks.
    pub installed: bool,
    /// Whether a sign-in was found. `false` is not a refusal: the harness asks for its own
    /// login when its chat starts.
    pub signed_in: bool,
    /// Its vendor's own installer, word for word, which the harness setup tab types into a
    /// shell tab when the operator presses Install (FR-29).
    pub installer: String,
    /// The vendor's install page the command is from.
    pub installer_page: String,
}

/// A local model server found answering on this machine (FR-29's local model fallback).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct LocalModelRow {
    /// What the screen calls it (`Ollama`, `LM Studio`).
    pub title: String,
    /// The base URL a harness is pointed at.
    pub base_url: String,
    /// The harness that can use it with no account (`opencode`).
    pub harness: String,
}

/// One forge's CLI, as the first-run screen lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ForgeRow {
    /// The program (`gh`, `glab`). Its own login is `<cli> auth login`.
    pub cli: String,
    /// The forge: what its sign-in names when it makes the project (#839).
    pub forge: ForgeWord,
    /// The forge it works with (`GitHub`, `GitLab`).
    pub title: String,
    pub installed: bool,
    /// Whether it is logged in to its default host.
    pub signed_in: bool,
}

/// One project template, as the first-run screen offers it (FR-17).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TemplateRow {
    /// What `open_repo` is asked for it by.
    pub id: String,
    /// What the screen calls it.
    pub title: String,
    /// One line on what it is for.
    pub summary: String,
}

/// What the first-run screen shows about this machine.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct FirstRunFound {
    pub harnesses: Vec<HarnessRow>,
    /// Every forge charter works with, GitHub first. The first run comes before any repo is
    /// chosen, so which forge the project will use is not known yet: both CLIs are checked.
    pub forges: Vec<ForgeRow>,
    /// The project templates this charter ships, in the order the screen lists them.
    pub templates: Vec<TemplateRow>,
    /// The local model servers answering on this machine: the fallback for somebody with no
    /// harness account (FR-29).
    pub local_models: Vec<LocalModelRow>,
}

/// One row per harness, as the first run and the harness setup tab list them.
fn harness_rows(found: &[firstrun::HarnessFound]) -> Vec<HarnessRow> {
    found
        .iter()
        .map(|found| {
            let installer = noharness::installer(found.harness);
            HarnessRow {
                name: found.harness.name().to_owned(),
                title: found.harness.title().to_owned(),
                installed: found.program.is_some(),
                signed_in: found.signed_in,
                installer: installer.command.to_owned(),
                installer_page: installer.page.to_owned(),
            }
        })
        .collect()
}

/// One row per local model server that answered.
fn local_model_rows(answered: &[noharness::LocalServer]) -> Vec<LocalModelRow> {
    answered
        .iter()
        .map(|server| LocalModelRow {
            title: server.title.to_owned(),
            base_url: server.base_url.to_owned(),
            harness: noharness::LOCAL_MODEL_HARNESS.name().to_owned(),
        })
        .collect()
}

/// Which project template the repo's project is laid out from: `purlis_core::firstrun::Choice`
/// on the wire, which the core keeps free of serde and specta.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TemplateChoice {
    /// The one that fits the repo, or none when none does. What the screen starts on.
    Fits,
    /// No template: the screen's *None*.
    NoTemplate,
    /// This one.
    Named { id: String },
}

impl From<TemplateChoice> for firstrun::Choice {
    fn from(choice: TemplateChoice) -> Self {
        match choice {
            TemplateChoice::Fits => Self::Fits,
            TemplateChoice::NoTemplate => Self::NoTemplate,
            TemplateChoice::Named { id } => Self::Named(id),
        }
    }
}

/// Every project template this charter ships.
fn templates() -> Vec<TemplateRow> {
    purlis_core::template::all()
        .iter()
        .map(|one| TemplateRow {
            id: one.id.clone(),
            title: one.title.clone(),
            summary: one.summary.clone(),
        })
        .collect()
}

/// The forges the first run checks, in the order it lists them.
const FIRST_RUN_FORGES: [Kind; 2] = [Kind::GitHub, Kind::GitLab];

/// One row per forge in [`FIRST_RUN_FORGES`]. `installed` says whether a forge's CLI is found;
/// `signed_in` is asked only of an installed one.
fn forge_rows(installed: &dyn Fn(Kind) -> bool, signed_in: &dyn Fn(Kind) -> bool) -> Vec<ForgeRow> {
    FIRST_RUN_FORGES
        .iter()
        .map(|&kind| {
            let installed = installed(kind);
            ForgeRow {
                cli: kind.cli().to_owned(),
                forge: kind.into(),
                title: kind.display().to_owned(),
                installed,
                signed_in: installed && signed_in(kind),
            }
        })
        .collect()
}

/// What opening a repo made: the plane, opened or asked about, and where the first chat
/// starts.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct OpenedRepo {
    /// The local plane: open, or the trust question to ask first.
    pub opened: Opened,
    /// The workspace, named after the repo.
    pub workspace: String,
    /// The repo's clone in it, where the first chat starts.
    pub cwd: String,
    /// The one harness installed and signed in on this machine, when exactly one is: the
    /// first chat starts on it without the picker (W10's interrupt budget). `null` when there
    /// is a choice to make.
    pub harness: Option<String>,
    /// Whether no harness is installed on this machine: the first chat is then the harness
    /// setup tab, with each one's official installer, instead of the picker (FR-29).
    pub none_installed: bool,
    /// How many of the repo's agent instruction files can be added to the workspace's memory
    /// (FR-18a): the window offers them in a tab beside the first chat when there are any.
    pub instructions: u32,
    /// The project template the project was laid out from, by id, when one was (FR-17).
    pub template: Option<String>,
    /// What taking the repo in did to the project's forges, where it did something to say
    /// (#1669): that the repo's forge was added, or why it was not. `null` where the project
    /// already tracks it or the remote names none.
    #[specta(optional)]
    pub forge_said: Option<String>,
    /// Why the Protection row's answer was not kept for the project it made (Q241), where it was
    /// not: the window says it on its line. Null when it was kept, or nothing was made.
    pub protection_said: Option<String>,
}

/// What opening a repo on the first run came to: opened, or a question about the forge.
///
/// Two nullable fields rather than a tagged union, as `Opened` is: exactly one is ever set.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct RepoAnswer {
    /// What was opened. Null when the forge has to be asked first.
    pub opened: Option<OpenedRepo>,
    /// Why the repo's remote does not say which forge the project's repos are on (#839):
    /// the window asks GitHub or GitLab and calls again with the answer. Nothing was made.
    pub asks_forge: Option<String>,
}

/// One agent instruction file in a workspace's clone, as the tab that offers it draws it
/// (FR-18a, `purlis_core::repoinstructions`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct InstructionFile {
    /// The clone's name in the workspace.
    pub repo: String,
    /// Its path inside the clone.
    pub file: String,
    /// Its whole text: the preview. Empty when it was left out before it was read.
    pub text: String,
    pub standing: InstructionStanding,
}

/// Whether a file can go into memory, as `repoinstructions::Standing` says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InstructionStanding {
    /// It can. `caution` is why its box starts unticked, when it does.
    Offered { caution: Option<String> },
    /// A memory already holds its text.
    InMemory,
    /// It cannot, and why.
    LeftOut { why: String },
}

/// One file the operator ticked, with the text the preview showed them: the wire's spelling of
/// `repoinstructions::Shown`, which the core keeps free of serde and specta.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct ChosenInstruction {
    pub repo: String,
    pub file: String,
    pub text: String,
}

/// What the harness setup tab shows (FR-29): the harnesses and the local model servers, and
/// not the forge CLIs, whose sign-in checks are subprocesses the tab has no use for.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct HarnessSetupFound {
    pub harnesses: Vec<HarnessRow>,
    pub local_models: Vec<LocalModelRow>,
}

/// Which harnesses are installed and signed in, and which local model servers answer: the
/// harness setup tab's look at the machine, and its Check again (FR-29). On a blocking thread,
/// for the local probes.
#[tauri::command]
#[specta::specta]
pub async fn harness_setup_found() -> Result<HarnessSetupFound, String> {
    tauri::async_runtime::spawn_blocking(|| HarnessSetupFound {
        harnesses: harness_rows(&firstrun::harnesses_to_start_on()),
        local_models: local_model_rows(&noharness::local_models_here()),
    })
    .await
    .map_err(|err| format!("purlis could not look at this machine: {err}"))
}

/// Types harness `harness`'s official installer into shell session `session`, and runs it
/// (FR-29, ruling V65).
///
/// **The window names the harness, never the command.** The line is charter's own,
/// compiled in (`purlis_core::noharness::installer`) and shown word for word on the tab
/// before the press, so no text from a project, a plane or the window can reach the shell
/// through here. A word that is not a harness charter starts is refused, and nothing is typed.
#[tauri::command]
#[specta::specta]
pub fn type_installer(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    harness: String,
) -> Result<(), String> {
    let line = installer_line(&harness)?;
    planes
        .held(&plane)?
        .operator_input(session, line.as_bytes())
}

/// The line [`type_installer`] types for `harness`: its installer and a newline.
fn installer_line(harness: &str) -> Result<String, String> {
    let Some(harness) = purlis_core::harness::Harness::of_kind(harness) else {
        return Err(format!(
            "{harness:?} is not a harness purlis starts, so there is no installer to type"
        ));
    };
    Ok(format!("{}\n", noharness::installer(harness).command))
}

/// Whether this machine has a git purlis can run (#1813): what the window's guided screen
/// draws when it has none.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GitPresence {
    Present,
    /// No git. `install` is how this machine gets one.
    Missing {
        install: GitInstall,
    },
}

/// How a missing git is installed, as `purlis_core::worktree::git::presence::Install` says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GitInstall {
    /// macOS: Apple's command line developer tools, which `install_developer_tools` opens
    /// Apple's own installer for.
    DeveloperTools,
    /// Linux: the distribution's package manager line, shown for the person to run (it needs
    /// `sudo`). Never run by purlis.
    Package { command: String },
    /// Anywhere else: the page git is downloaded from.
    Download { page: String },
}

impl From<presence::Presence> for GitPresence {
    fn from(found: presence::Presence) -> Self {
        match found {
            presence::Presence::Present => Self::Present,
            presence::Presence::Missing(install) => Self::Missing {
                install: match install {
                    presence::Install::DeveloperTools => GitInstall::DeveloperTools,
                    presence::Install::Package { command } => GitInstall::Package { command },
                    presence::Install::Download { page } => GitInstall::Download {
                        page: page.to_owned(),
                    },
                },
            },
        }
    }
}

/// Whether git is there, asked without running it (#1813): on macOS `xcode-select -p`, so
/// the system's own install dialog never opens behind the window's back. The window asks this
/// before an action that needs git, and again on Check again. On a blocking thread.
#[tauri::command]
#[specta::specta]
pub async fn git_presence() -> Result<GitPresence, String> {
    tauri::async_runtime::spawn_blocking(|| {
        if let Some(standing_in) = scenario_git(|name| std::env::var(name).ok()) {
            return standing_in;
        }
        GitPresence::from(presence::check())
    })
    .await
    .map_err(|err| format!("purlis could not look at this machine: {err}"))
}

/// The variable a scenario run sets to the file that has the window's next look for git find
/// none (#1817). Read only by the `e2e` build; `e2e/gitAnswer.ts` writes the file and the run's
/// environment (`e2e/harness.ts`) names it.
#[cfg(any(test, feature = "e2e"))]
const GIT_ANSWER: &str = "PURLIS_E2E_GIT_ANSWER";

/// **The e2e build's stand-in for a machine with no git** (#1817, #1813's guided screen): the
/// scenario run's machine has git, and no spec can take it away. In the `e2e` build only, a
/// file at [`GIT_ANSWER`] has the window's next look answer "missing", once: the file is removed
/// as it is read, so Check again asks the machine. It answers the **window's** look alone; the
/// runner's own gate (`presence::require`) still asks the machine, so nothing the e2e build
/// runs is let past a missing git. The install it names is this platform's, as `presence`
/// would say it.
///
/// **Every other build reads nothing**: the variable is never looked up.
#[cfg_attr(not(any(test, feature = "e2e")), allow(clippy::unnecessary_wraps))]
fn scenario_git(var: impl FnOnce(&str) -> Option<String>) -> Option<GitPresence> {
    #[cfg(any(test, feature = "e2e"))]
    {
        let file = std::path::PathBuf::from(var(GIT_ANSWER)?);
        std::fs::remove_file(&file).ok()?;
        let os = purlis_core::sandbox::Os::this();
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        Some(GitPresence::from(presence::check_with(&presence::Probe {
            os,
            xcode_select: std::path::Path::new("/nonexistent/xcode-select"),
            fixed: &[],
            path: None,
            os_release: &os_release,
        })))
    }
    #[cfg(not(any(test, feature = "e2e")))]
    {
        let _ = var;
        None
    }
}

/// Opens Apple's own installer for the command line developer tools, which brings git
/// (`xcode-select --install`, #1813). It returns once the system's dialog is up; the install
/// runs there, and `git_presence` says when it is done. macOS only. The window's alone: the
/// person's press, never a chat's or a link's.
#[tauri::command]
#[specta::specta]
pub async fn install_developer_tools() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(presence::start_install)
        .await
        .map_err(|err| format!("purlis could not start Apple's installer: {err}"))?
}

/// Which harnesses are installed and signed in, and whether `gh` and `glab` are logged in.
///
/// **On a blocking thread**: `gh auth status` and `glab auth status` are subprocesses with a
/// timeout, and the screen that asked is drawn while it runs. Nothing here signs anybody in.
#[tauri::command]
#[specta::specta]
pub async fn first_run_found() -> Result<FirstRunFound, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let harnesses = harness_rows(&firstrun::harnesses_here());
        let forges = forge_rows(
            &|kind| purlis_core::forge::find_cli(kind.cli()).is_some(),
            &|kind| Forge::default_of(kind).check_auth().is_ok(),
        );
        FirstRunFound {
            harnesses,
            forges,
            templates: templates(),
            local_models: local_model_rows(&noharness::local_models_here()),
        }
    })
    .await
    .map_err(|err| format!("purlis could not look at this machine: {err}"))
}

/// What the window says of what taking a repo in did to the project's forges (#1669), or
/// nothing where there is nothing to say: the project already tracked it, or the remote names
/// no forge purlis can tell.
fn forge_said(taken: &firstrun::ForgeTaken) -> Option<String> {
    match taken {
        firstrun::ForgeTaken::Added(from) => Some(format!(
            "{} was added to this project's forges.",
            from.kind.display()
        )),
        firstrun::ForgeTaken::NotAdded(why) => Some(format!(
            "purlis did not add this repo's forge to the project ({why}). Add it in Settings › \
             Project › Forges."
        )),
        firstrun::ForgeTaken::Unnamed | firstrun::ForgeTaken::Tracked => None,
    }
}

/// Opens `path`, a repo, into this machine's local plane: the plane is made when there is
/// none, laid out from the project template `template` names (FR-17), the repo is cloned into
/// a workspace named after it, and the plane is opened **through the trust gate**, exactly as
/// `create_project` opens a plane it has just made.
///
/// Nothing asks where the plane goes (W10). The repo is read and never written to.
///
/// The project's forge is read from the repo's `origin`, as `charter init` reads it (#839).
/// When the remote does not say, nothing is made and the answer asks for it; `forge` is the
/// operator's answer (`github`, `gitlab`) on the call after. A local project that is already
/// there asks nothing.
#[tauri::command]
#[specta::specta]
pub async fn open_repo(
    app: tauri::AppHandle,
    path: String,
    template: TemplateChoice,
    forge: Option<ForgeWord>,
    protection: Option<ProtectionWord>,
) -> Result<RepoAnswer, String> {
    let data = data_home()?;
    let forge = forge.map(Kind::from);
    let made = tauri::async_runtime::spawn_blocking(move || {
        let (root, taken, protection_said) =
            match taken_at_level(&data, Path::new(&path), &template.into(), forge, protection)? {
                (Taken::In(root, taken, _), said) => (root, taken, said),
                (Taken::AsksForge(why), _) => return Ok(Err(why)),
            };
        let here = firstrun::harnesses_to_start_on();
        let harness = firstrun::only_ready(&here);
        let none_installed = noharness::none_installed(&here);
        // Counted, not written: the tab that offers them is where the operator says yes.
        let instructions = offered(&root, &taken.workspace);
        Ok::<_, String>(Ok((
            root,
            taken,
            harness,
            none_installed,
            instructions,
            protection_said,
        )))
    })
    .await
    .map_err(|err| format!("purlis could not open the repo: {err}"))??;
    let (root, taken, harness, none_installed, instructions, protection_said) = match made {
        Ok(made) => made,
        Err(why) => {
            return Ok(RepoAnswer {
                opened: None,
                asks_forge: Some(why),
            });
        }
    };
    let opening = root.clone();
    let opened = crate::answer("open_repo", "opening the project", move || {
        opened_if_approved(&app, &opening)
    })
    .await?;
    Ok(RepoAnswer {
        opened: Some(OpenedRepo {
            opened,
            workspace: taken.workspace,
            cwd: taken.clone.display().to_string(),
            harness: harness.map(|one| one.name().to_owned()),
            none_installed,
            instructions,
            forge_said: forge_said(&taken.forge),
            protection_said,
            template: taken.template,
        }),
        asks_forge: None,
    })
}

/// The project template that fits the repo at `path`, by id, or `null` when none does or `path`
/// is not a full path to a directory: what the first run's "Fits the repo" says it will pick
/// (FR-17). It asks only whether files are there, and reads nothing.
#[tauri::command]
#[specta::specta]
pub async fn template_that_fits(path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || fits(&path))
        .await
        .map_err(|err| format!("purlis could not look at the repo: {err}"))
}

fn fits(path: &str) -> Option<String> {
    let repo = Path::new(path);
    if !repo.is_absolute() || !repo.is_dir() {
        return None;
    }
    purlis_core::template::detect(repo).map(|one| one.id.clone())
}

/// A forge on the wire: the window's spelling of `purlis_core::forge::Kind`, which the core
/// keeps free of serde and specta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ForgeWord {
    Github,
    Gitlab,
}

impl From<ForgeWord> for Kind {
    fn from(word: ForgeWord) -> Kind {
        match word {
            ForgeWord::Github => Kind::GitHub,
            ForgeWord::Gitlab => Kind::GitLab,
        }
    }
}

/// **The Protection row's answer** on the wire (T1-24, Q236): the level the person chose at setup, in
/// the words Settings writes it with. It is written as their own level for the project
/// ([`purlis_core::sandbox::personal::chosen_at_setup`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ProtectionWord {
    /// Full sandbox.
    On,
    /// Basic sandbox.
    Floor,
    /// No sandbox.
    Off,
}

impl From<ProtectionWord> for purlis_core::sandbox::personal::Choice {
    fn from(word: ProtectionWord) -> Self {
        match word {
            ProtectionWord::On => Self::On,
            ProtectionWord::Floor => Self::Floor,
            ProtectionWord::Off => Self::Off,
        }
    }
}

/// **What setup's Protection row shows** (Q241): the levels a new project may take on this
/// machine, and, where the local project is there already, its level, which Open repo keeps.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SetupProtection {
    /// The lowest level the row offers: an option below it is out of reach, with `why`.
    pub lowest: ProtectionWord,
    /// The level the row starts at.
    pub default: ProtectionWord,
    /// Why nothing below `lowest` may be chosen, where a policy holds it.
    pub why: Option<String>,
    /// The local project's level, where the project is there already: Open repo goes into it
    /// and writes none (shown read-only, "Your level: … · change it in Settings").
    pub yours: Option<ProtectionWord>,
}

/// What setup's Protection row shows, read from the core ([`SetupProtection`]). It reads the
/// local project's level from the disk, so off the window's thread (#1949).
#[tauri::command]
#[specta::specta]
pub async fn setup_protection() -> Result<SetupProtection, String> {
    let data = data_home()?;
    tauri::async_runtime::spawn_blocking(move || setup_protection_in(&data))
        .await
        .map_err(|err| format!("purlis could not read the protection level: {err}"))
}

fn setup_protection_in(data: &Path) -> SetupProtection {
    let bound = purlis_core::sandbox::team::allowed_levels_for_a_new_project();
    // The level a chat started in the window runs at there: the person's own as far as it is
    // confirmed, within the project's bound.
    let yours = firstrun::local_plane(data)
        .canonicalize()
        .ok()
        .filter(|root| purlis_core::names::has_manifest(root))
        .map(|root| purlis_core::sandbox::team::level_for(&root, None).into());
    SetupProtection {
        lowest: bound.lowest.into(),
        default: bound.default.into(),
        why: bound.why,
        yours,
    }
}

/// **What choosing No sandbox at setup would do** (T1-25; R-066, R-293, R-298), read from the
/// core ([`purlis_core::sandbox::personal::no_sandbox::report`]) before the press: the vaults
/// that move into the system keychain in the press that writes the level, the warning's key,
/// and the team's vault that refuses No sandbox, where there is one. Nothing is written.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NoSandboxAtSetup {
    /// This machine's plain-file vaults that move, by name.
    pub moves: Vec<String>,
    /// The key of the warning the row shows beside them.
    pub warning: String,
    /// The team's vault that refuses No sandbox here, where there is one.
    pub refused: Option<TeamVaultRefusal>,
}

/// A plain-file vault the team's committed file registers, which refuses No sandbox (R-298).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TeamVaultRefusal {
    /// The vault's name.
    pub vault: String,
    /// Who added it, as plain text: a name from git, or "your team".
    pub owner: String,
    /// The refusal, in the core's words.
    pub said: String,
}

/// What choosing No sandbox at setup would do for the project made at `folder`, or, for none,
/// for this machine's local project ([`NoSandboxAtSetup`]). The window's alone: it names vaults.
#[tauri::command]
#[specta::specta]
pub async fn no_sandbox_at_setup(folder: Option<String>) -> Result<NoSandboxAtSetup, String> {
    let root = match folder {
        Some(folder) => PathBuf::from(folder),
        None => firstrun::local_plane(&data_home()?),
    };
    tauri::async_runtime::spawn_blocking(move || no_sandbox_at(&root))
        .await
        .map_err(|err| format!("reading the vaults did not finish: {err}"))?
}

fn no_sandbox_at(root: &Path) -> Result<NoSandboxAtSetup, String> {
    use purlis_core::sandbox::personal::no_sandbox;
    use purlis_core::secrets::{Ctx, Env};
    let said = no_sandbox::report(&Ctx::new(root, Env::from_process()))?;
    Ok(NoSandboxAtSetup {
        moves: said.moves,
        warning: said.warning.to_owned(),
        refused: said.refused.map(|team| TeamVaultRefusal {
            said: team.said(),
            vault: team.vault,
            owner: team.owner,
        }),
    })
}

impl From<purlis_core::sandbox::personal::Choice> for ProtectionWord {
    fn from(choice: purlis_core::sandbox::personal::Choice) -> Self {
        use purlis_core::sandbox::personal::Choice;
        match choice {
            Choice::On => Self::On,
            Choice::Floor => Self::Floor,
            Choice::Off => Self::Off,
        }
    }
}

/// Keeps the Protection row's answer, where one was given, for the project at `root`, **only when
/// this call `made` it** (Q241): a project already there keeps its level, and any lowering goes
/// through Settings' change protocol (Q117, Q118). Answers the window's sentence when the answer
/// was not kept ([`purlis_core::sandbox::personal::chosen_at_setup`]), never an error: the
/// project is made by now, and setup finishes in one press (R-064).
pub(crate) fn protect(
    root: &Path,
    made: bool,
    protection: Option<ProtectionWord>,
) -> Option<String> {
    if !made {
        return None;
    }
    match purlis_core::sandbox::personal::chosen_at_setup(root, protection?.into()) {
        purlis_core::sandbox::personal::AtSetup::Kept => None,
        purlis_core::sandbox::personal::AtSetup::NotKept(said) => Some(said),
    }
}

impl From<Kind> for ForgeWord {
    fn from(kind: Kind) -> ForgeWord {
        match kind {
            Kind::GitHub => ForgeWord::Github,
            Kind::GitLab => ForgeWord::Gitlab,
        }
    }
}

/// How many of workspace `ws`'s instruction files can be added to its memory. A workspace
/// charter could not read offers none: the first chat still starts.
fn offered(root: &Path, ws: &str) -> u32 {
    repoinstructions::found(root, ws).map_or(0, |found| {
        let count = found
            .iter()
            .filter(|one| matches!(one.standing, Standing::Offered { .. }))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    })
}

/// The agent instruction files in workspace `workspace`'s clones, each with its whole text:
/// the preview the import tab draws (FR-18a). Reads, and writes nothing.
#[tauri::command]
#[specta::specta]
pub async fn repo_instructions(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<Vec<InstructionFile>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || instruction_files(&root, &workspace))
        .await
        .map_err(|err| format!("purlis could not read the repo's instructions: {err}"))?
}

/// Adds the files the operator ticked to workspace `workspace`'s memory — the preview's yes
/// (FR-18a). Each must still hold the text the preview showed, or nothing is written.
#[tauri::command]
#[specta::specta]
pub async fn import_instructions(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    chosen: Vec<ChosenInstruction>,
) -> Result<u32, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        imported(&root, &workspace, &chosen, jiff::Zoned::now().datetime())
    })
    .await
    .map_err(|err| format!("purlis could not add them to memory: {err}"))?
}

fn instruction_files(root: &Path, workspace: &str) -> Result<Vec<InstructionFile>, String> {
    Ok(repoinstructions::found(root, workspace)?
        .into_iter()
        .map(|one| InstructionFile {
            repo: one.shown.repo,
            file: one.shown.file,
            text: one.shown.text,
            standing: match one.standing {
                Standing::Offered { caution } => InstructionStanding::Offered { caution },
                Standing::InMemory => InstructionStanding::InMemory,
                Standing::LeftOut(why) => InstructionStanding::LeftOut { why },
            },
        })
        .collect())
}

fn imported(
    root: &Path,
    workspace: &str,
    chosen: &[ChosenInstruction],
    stamp: jiff::civil::DateTime,
) -> Result<u32, String> {
    let chosen: Vec<repoinstructions::Shown> = chosen
        .iter()
        .map(|one| repoinstructions::Shown {
            repo: one.repo.clone(),
            file: one.file.clone(),
            text: one.text.clone(),
        })
        .collect();
    let written = repoinstructions::import(root, workspace, &chosen, stamp)?;
    Ok(u32::try_from(written).unwrap_or(u32::MAX))
}

/// Opens this machine's local project with no repo in it, made first when there is none, and
/// through the trust gate: what "Sign in to GitHub" or "Sign in to GitLab" on the first run
/// opens, so the sign-in has a shell tab to run in (W10).
///
/// `forge` is the forge whose sign-in was pressed (`github`, `gitlab`). With no repo to read,
/// that press is the operator's answer to which forge a new project tracks (#839).
#[tauri::command]
#[specta::specta]
pub async fn open_local_project(app: tauri::AppHandle, forge: ForgeWord) -> Result<Opened, String> {
    let data = data_home()?;
    let kind = Kind::from(forge);
    let root = tauri::async_runtime::spawn_blocking(move || {
        firstrun::ensure_local_plane(&data, firstrun::ForgeFrom::Named(kind))
            .map_err(|why| why.to_string())
    })
    .await
    .map_err(|err| format!("purlis could not open its project: {err}"))??;
    crate::answer("open_local_project", "opening the project", move || {
        opened_if_approved(&app, &root)
    })
    .await
}

/// [`Planes::open_if_approved`], for a command to run through the door (#1949): an open sweeps
/// the project's old files and may wait for a close of it still letting go, which is no work
/// for one of the async runtime's few threads.
fn opened_if_approved(app: &tauri::AppHandle, root: &Path) -> Result<Opened, String> {
    use tauri::Manager as _;
    app.state::<Planes>()
        .open_if_approved(root)
        .map(Opened::from)
}

/// Where the local project goes: purlis's data home, never the config home a chat's sandbox
/// denies (#1670); or why this machine has nowhere to keep it.
fn data_home() -> Result<PathBuf, String> {
    purlis_core::datahome::root().ok_or_else(|| {
        "purlis has nowhere to keep a project on this machine. Open a project, or make one \
         under New project → Advanced."
            .to_owned()
    })
}

/// The local project moved out of the config home at the app's launch, where an older purlis
/// made it (`purlis_core::localproject`), and what came of it said once, in the app's log. A
/// project left where it is is said again by the doctor's `local project` row when it opens.
pub fn move_the_local_project() {
    match purlis_core::localproject::at_launch() {
        None => {}
        Some(moved @ purlis_core::localproject::Moved::Moved { .. }) => {
            tracing::info!("purlis: {moved}");
        }
        Some(moved) => tracing::warn!("purlis: {moved}"),
    }
}

/// What [`taken_in`] came to.
#[derive(Debug)]
enum Taken {
    /// The local plane, with the repo in it, and whether this call made the plane.
    In(PathBuf, firstrun::TakenIn, bool),
    /// The forge has to be asked first, and why. Nothing was made.
    AsksForge(String),
}

/// The local plane in the data home `data`, made if it is not there, with `repo` taken in and the
/// project laid out from the template `choice` names. A plane that is made takes its forge
/// from `forge`, the operator's answer, else from `repo`'s remote; a plane that is there adds
/// the forge of a self-managed remote by that answer (#1669).
fn taken_in(
    data: &Path,
    repo: &Path,
    choice: &firstrun::Choice,
    forge: Option<Kind>,
) -> Result<Taken, String> {
    if !repo.is_absolute() {
        return Err(format!(
            "'{}' is not a full path, so purlis cannot tell which directory it means. Pick a \
             folder, or type the whole path.",
            repo.display()
        ));
    }
    // An answer was asked for by this repo's remote: its host is carried over with it (#881).
    let from = forge.map_or(firstrun::ForgeFrom::Repo(repo), |kind| {
        firstrun::ForgeFrom::Answered { kind, repo }
    });
    let (root, made) = match firstrun::local_plane_ensured(data, from) {
        Ok(ensured) => (ensured.root, ensured.made),
        Err(firstrun::NotMade::AsksForForge(why)) => return Ok(Taken::AsksForge(why)),
        Err(firstrun::NotMade::Refused(why)) => return Err(why),
    };
    // A project that is there asks the same question of a self-managed repo (#1669), before
    // anything is copied; the answer adds the forge on the remote's host.
    if forge.is_none()
        && let Some(why) = firstrun::forge_question(&root, repo)
    {
        return Ok(Taken::AsksForge(why));
    }
    let taken = firstrun::take_in_as(&root, repo, choice, forge)?;
    // The repo is in whatever came of its forge; a forge that could not be added is the
    // operator's to add in Settings › Project › Forges, which `forge_said` tells the window.
    if let firstrun::ForgeTaken::NotAdded(why) = &taken.forge {
        tracing::warn!(
            "purlis: the forge of {} was not added ({why})",
            repo.display()
        );
    }
    Ok(Taken::In(root, taken, made))
}

/// [`taken_in`], with the Protection row's answer kept for the plane (T1-24), and the sentence
/// the window says when it was not kept.
fn taken_at_level(
    data: &Path,
    repo: &Path,
    choice: &firstrun::Choice,
    forge: Option<Kind>,
    protection: Option<ProtectionWord>,
) -> Result<(Taken, Option<String>), String> {
    let taken = taken_in(data, repo, choice, forge)?;
    let said = match &taken {
        Taken::In(root, _, made) => protect(root, *made, protection),
        Taken::AsksForge(_) => None,
    };
    Ok((taken, said))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB: Option<Kind> = Some(Kind::GitHub);

    #[test]
    fn a_scenarios_git_answer_finds_git_missing_once_and_is_used_up() {
        // #1817: the e2e build's stand-in for a machine with no git answers the window's next
        // look, once; with no file there is no answer and the machine is asked.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("git-answer");
        let named = |name: &str| (name == GIT_ANSWER).then(|| file.display().to_string());
        assert_eq!(scenario_git(named), None);
        std::fs::write(&file, "missing").unwrap();
        assert!(matches!(
            scenario_git(named),
            Some(GitPresence::Missing { .. })
        ));
        assert!(!file.exists(), "the answer is used up");
        assert_eq!(scenario_git(named), None);
        assert_eq!(scenario_git(|_| None), None);
    }

    #[test]
    fn the_window_is_told_git_is_there_or_how_to_install_it() {
        // #1813: the guided screen draws from this shape; its JSON is what the hook reads.
        let said = |found| serde_json::to_value(GitPresence::from(found)).expect("serializes");
        assert_eq!(
            said(presence::Presence::Present),
            serde_json::json!({ "kind": "present" })
        );
        assert_eq!(
            said(presence::Presence::Missing(
                presence::Install::DeveloperTools
            )),
            serde_json::json!({ "kind": "missing", "install": { "kind": "developer-tools" } })
        );
        assert_eq!(
            said(presence::Presence::Missing(presence::Install::Package {
                command: "sudo apt install git".into()
            })),
            serde_json::json!({
                "kind": "missing",
                "install": { "kind": "package", "command": "sudo apt install git" }
            })
        );
        assert_eq!(
            said(presence::Presence::Missing(presence::Install::Download {
                page: presence::DOWNLOAD_PAGE
            })),
            serde_json::json!({
                "kind": "missing",
                "install": { "kind": "download", "page": "https://git-scm.com/downloads" }
            })
        );
    }

    #[test]
    fn the_window_is_told_a_forge_was_added_or_why_it_was_not_and_nothing_else() {
        // #1669: `ForgeTaken::NotAdded` was a log line the person never saw.
        let added = firstrun::ForgeTaken::Added(purlis_core::scaffold::fromremote::FromRemote {
            kind: Kind::GitLab,
            owner: "acme".to_owned(),
        });
        assert_eq!(
            forge_said(&added).as_deref(),
            Some("GitLab was added to this project's forges.")
        );
        let refused = firstrun::ForgeTaken::NotAdded("charter.toml is not valid TOML".to_owned());
        assert_eq!(
            forge_said(&refused).as_deref(),
            Some(
                "purlis did not add this repo's forge to the project (charter.toml is not valid \
                 TOML). Add it in Settings › Project › Forges."
            )
        );
        assert_eq!(forge_said(&firstrun::ForgeTaken::Tracked), None);
        assert_eq!(forge_said(&firstrun::ForgeTaken::Unnamed), None);
    }

    /// The plane and the repo taken in, from a run that was not asked a question.
    fn taken(answer: Taken) -> (PathBuf, firstrun::TakenIn) {
        match answer {
            Taken::In(root, taken, _) => (root, taken),
            Taken::AsksForge(why) => panic!("asked for the forge: {why}"),
        }
    }

    /// #839: a repo whose remote does not say asks for the forge, makes nothing, and the
    /// answer makes the project; a repo on github.com or gitlab.com is never asked about.
    #[test]
    fn a_repo_whose_remote_does_not_say_asks_for_the_forge_before_anything_is_made() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));

        let asked = taken_in(&data, &repo, &firstrun::Choice::Fits, None).expect("answered");

        assert!(
            matches!(&asked, Taken::AsksForge(why) if why.ends_with("has no `origin` remote")),
            "{asked:?}"
        );
        assert!(!firstrun::local_plane(&data).exists());
        let (root, _) = taken(
            taken_in(&data, &repo, &firstrun::Choice::Fits, Some(Kind::GitLab)).expect("answered"),
        );
        let manifest = std::fs::read_to_string(root.join("charter.toml")).expect("made");
        assert!(manifest.contains("kind = \"gitlab\""), "{manifest}");
    }

    #[test]
    fn a_repo_on_github_names_the_projects_forge_and_owner_without_asking() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));
        with_origin(&repo, "https://github.com/acme/widget.git");

        let (root, _) =
            taken(taken_in(&data, &repo, &firstrun::Choice::Fits, None).expect("answered"));

        let manifest = std::fs::read_to_string(root.join("charter.toml")).expect("made");
        assert!(manifest.contains("kind = \"github\""), "{manifest}");
        assert!(manifest.contains("owner = \"acme\""), "{manifest}");
        assert!(
            !manifest.contains("host ="),
            "github.com wrote a host: {manifest}"
        );
    }

    /// Points the repo at `repo`'s `origin` at `url`.
    fn with_origin(repo: &Path, url: &str) {
        let added = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["remote", "add", "origin", url]),
        )
        .expect("git runs in a test");
        assert!(added.status.success(), "git remote add origin {url}");
    }

    /// #881: a self-managed remote asks for the forge's kind, and the answer's project keeps
    /// the remote's host, and the owner its path names, without either being typed.
    #[test]
    fn a_self_managed_remote_named_gitlab_makes_a_project_on_its_host() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));
        with_origin(&repo, "git@git.example.com:platform/widget.git");

        let asked = taken_in(&data, &repo, &firstrun::Choice::Fits, None).expect("answered");
        assert!(matches!(asked, Taken::AsksForge(_)), "{asked:?}");
        let (root, _) = taken(
            taken_in(&data, &repo, &firstrun::Choice::Fits, Some(Kind::GitLab)).expect("answered"),
        );

        let cfg = purlis_core::forge::load_config(&root).expect("charter.toml reads");
        let forges = purlis_core::forge::to_query(&cfg).expect("the forges read");
        assert_eq!(forges.len(), 1, "{forges:?}");
        let (forge, owner, _) = &forges[0];
        assert_eq!(forge.kind, Kind::GitLab);
        assert_eq!(forge.host, "git.example.com");
        assert_eq!(owner, "platform");
    }

    /// #1669: a self-managed repo opened into the first-run project that is already there asks
    /// for its forge's kind, copies nothing until it is answered, and the answer adds a block on
    /// the remote's host.
    #[test]
    fn a_self_managed_repo_opened_into_the_project_that_is_there_asks_first() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let site = a_repo(&dir.path().join("site"));
        with_origin(&site, "https://github.com/acme/site.git");
        let (root, _) =
            taken(taken_in(&data, &site, &firstrun::Choice::NoTemplate, None).expect("answered"));
        let repo = a_repo(&dir.path().join("widget"));
        with_origin(&repo, "git@git.example.com:platform/widget.git");

        let asked = taken_in(&data, &repo, &firstrun::Choice::NoTemplate, None).expect("answered");
        assert!(
            matches!(&asked, Taken::AsksForge(why) if why.contains("git.example.com")),
            "{asked:?}"
        );
        assert!(
            !root.join("workspaces").join("widget").exists(),
            "asking copied the repo"
        );

        let (_, taken_in_after) = taken(
            taken_in(
                &data,
                &repo,
                &firstrun::Choice::NoTemplate,
                Some(Kind::GitLab),
            )
            .expect("answered"),
        );
        assert!(
            matches!(&taken_in_after.forge, firstrun::ForgeTaken::Added(found) if found.kind == Kind::GitLab),
            "{:?}",
            taken_in_after.forge
        );
        let cfg = purlis_core::forge::load_config(&root).expect("charter.toml reads");
        let hosts: Vec<String> = purlis_core::forge::to_query(&cfg)
            .expect("the forges read")
            .into_iter()
            .map(|(forge, _, _)| forge.host)
            .collect();
        assert!(hosts.contains(&"git.example.com".to_owned()), "{hosts:?}");
        assert_eq!(taken_in_after.workspace, "widget");
        assert!(
            root.join("workspaces").join("widget").exists(),
            "answered, it is copied"
        );
    }

    /// #880: the first run's one project tracks the forge of every repo taken into it, so the
    /// repo picker and `discover` (which both read `forge::to_query`) see both forges, and a
    /// second repo on a forge already tracked adds nothing.
    #[test]
    fn a_repo_on_a_second_forge_adds_that_forge_to_the_first_run_project_once() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let on = |name: &str, url: &str| {
            let repo = a_repo(&dir.path().join(name));
            with_origin(&repo, url);
            repo
        };
        let take = |repo: &Path| {
            taken(taken_in(&data, repo, &firstrun::Choice::NoTemplate, None).expect("answered"))
        };

        let (root, first) = take(&on("site", "https://github.com/acme/site.git"));
        let (_, second) = take(&on("api", "git@gitlab.com:platform/api.git"));
        let (_, third) = take(&on("web", "https://gitlab.com/platform/web.git"));

        assert_eq!(first.forge, firstrun::ForgeTaken::Tracked);
        assert!(
            matches!(&second.forge, firstrun::ForgeTaken::Added(found) if found.kind == Kind::GitLab),
            "{:?}",
            second.forge
        );
        assert_eq!(third.forge, firstrun::ForgeTaken::Tracked);
        let cfg = purlis_core::forge::load_config(&root).expect("charter.toml reads");
        let seen: Vec<(Kind, String)> = purlis_core::forge::to_query(&cfg)
            .expect("the forges read")
            .into_iter()
            .map(|(forge, owner, _)| (forge.kind, owner))
            .collect();
        assert_eq!(
            seen,
            [
                (Kind::GitHub, "acme".to_owned()),
                (Kind::GitLab, "platform".to_owned())
            ]
        );
    }

    #[test]
    fn the_first_run_checks_both_forge_clis_and_asks_only_an_installed_one_for_its_login() {
        let asked = std::cell::RefCell::new(Vec::new());
        let rows = forge_rows(&|kind| kind == Kind::GitLab, &|kind| {
            asked.borrow_mut().push(kind);
            true
        });

        let row = |cli: &str, title: &str, installed, signed_in| ForgeRow {
            cli: cli.to_owned(),
            forge: if cli == "gh" {
                ForgeWord::Github
            } else {
                ForgeWord::Gitlab
            },
            title: title.to_owned(),
            installed,
            signed_in,
        };
        assert_eq!(
            rows,
            [
                row("gh", "GitHub", false, false),
                row("glab", "GitLab", true, true),
            ]
        );
        assert_eq!(
            *asked.borrow(),
            [Kind::GitLab],
            "gh is not installed, so not asked"
        );
    }

    /// FR-29: a harness that is not installed is listed with its vendor's own installer, so
    /// the setup tab can type it into a shell tab.
    #[test]
    fn every_harness_row_carries_its_vendors_installer() {
        let found = [firstrun::HarnessFound {
            harness: purlis_core::harness::Harness::Opencode,
            program: None,
            signed_in: false,
        }];

        let rows = harness_rows(&found);

        assert_eq!(
            rows[0].installer,
            "curl -fsSL https://opencode.ai/install | bash"
        );
        assert_eq!(rows[0].installer_page, "https://opencode.ai/docs/");
        assert!(!rows[0].installed);
    }

    /// FR-29's local model fallback: a server that answered is named with the harness that
    /// can use it with no account.
    #[test]
    fn a_local_model_server_that_answered_is_offered_to_opencode() {
        let rows = local_model_rows(&[noharness::LOCAL_SERVERS[0]]);

        assert_eq!(
            rows,
            [LocalModelRow {
                title: "Ollama".to_owned(),
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                harness: "opencode".to_owned(),
            }]
        );
    }

    /// V65: the line typed is the compiled-in installer of the harness named, and nothing
    /// else is ever typed.
    #[test]
    fn the_installer_typed_is_the_compiled_in_one_for_the_harness_named() {
        assert_eq!(
            installer_line("codex").as_deref(),
            Ok("curl -fsSL https://chatgpt.com/codex/install.sh | sh\n")
        );
        assert_eq!(
            installer_line("claude").as_deref(),
            Ok("curl -fsSL https://claude.ai/install.sh | bash\n")
        );
        let refused = installer_line("rm -rf ~").expect_err("not a harness");
        assert!(refused.contains("not a harness"), "{refused}");
    }

    /// A repo with one commit, made from purlis-core's git template so it never asks the
    /// developer's signer (charter-app#191) — `testgit`'s rule, which `extensions.rs`'s
    /// `test_plane` follows the same way from this crate.
    fn a_repo(at: &Path) -> PathBuf {
        let template = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/purlis-core/tests/support/git-template"
        );
        std::fs::create_dir_all(at).expect("the repo's directory");
        for argv in [
            vec![
                "init".to_owned(),
                "-q".to_owned(),
                "-b".to_owned(),
                "main".to_owned(),
                format!("--template={template}"),
                ".".to_owned(),
            ],
            vec!["config".into(), "user.email".into(), "t@e.invalid".into()],
            vec!["config".into(), "user.name".into(), "t".into()],
            vec![
                "commit".into(),
                "-q".into(),
                "--allow-empty".into(),
                "-m".into(),
                "first".into(),
            ],
        ] {
            let done = purlis_core::forklock::output(
                std::process::Command::new("git")
                    .arg("-C")
                    .arg(at)
                    .args(&argv),
            )
            .expect("git runs in a test");
            assert!(done.status.success(), "git {argv:?}");
        }
        at.to_path_buf()
    }

    #[test]
    fn the_window_names_a_template_by_its_kind_and_id() {
        let said = |json: &str| {
            firstrun::Choice::from(
                serde_json::from_str::<TemplateChoice>(json).expect("the window's spelling"),
            )
        };

        assert_eq!(said(r#"{"kind":"fits"}"#), firstrun::Choice::Fits);
        assert_eq!(
            said(r#"{"kind":"no-template"}"#),
            firstrun::Choice::NoTemplate
        );
        assert_eq!(
            said(r#"{"kind":"named","id":"rust"}"#),
            firstrun::Choice::Named("rust".to_owned())
        );
    }

    #[test]
    fn the_first_run_names_the_template_that_fits_a_typed_path() {
        let dir = tempfile::tempdir().expect("a directory");
        std::fs::write(dir.path().join("go.mod"), "").expect("a marker");

        assert_eq!(
            fits(&dir.path().display().to_string()).as_deref(),
            Some("go")
        );
        assert_eq!(
            fits("widget"),
            None,
            "a path that is not a full one names nothing"
        );
        assert_eq!(fits(&dir.path().join("gone").display().to_string()), None);
    }

    #[test]
    fn the_first_run_offers_every_template_charter_ships() {
        let offered: Vec<String> = templates().into_iter().map(|row| row.id).collect();

        assert_eq!(
            offered,
            ["docs", "go", "monorepo", "python", "rust", "typescript"].map(str::to_owned)
        );
    }

    #[test]
    fn a_repo_opened_on_the_first_run_is_laid_out_from_the_template_it_was_given() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));

        let (root, taken) = taken_in(
            &data,
            &repo,
            &firstrun::Choice::Named("go".to_owned()),
            GITHUB,
        )
        .map(taken)
        .expect("opened");

        assert_eq!(taken.template.as_deref(), Some("go"));
        assert!(root.join("personas/go-reviewer/refs/REVIEW.md").is_file());
    }

    #[test]
    fn a_new_machine_gets_a_local_plane_with_the_repository_as_a_workspace_of_its_name() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));

        let (root, taken) = taken_in(&data, &repo, &firstrun::Choice::Fits, GITHUB)
            .map(taken)
            .expect("the repository is opened");

        assert_eq!(
            root,
            firstrun::local_plane(&data).canonicalize().expect("made")
        );
        assert_eq!(taken.workspace, "widget");
        assert_eq!(taken.clone, root.join("workspaces/widget/repos/widget"));
    }

    /// Q241 (T1-24's review, 1): **setup writes a level only for a project it made.** A repo
    /// opened into the local project already there, at the row's preselected Basic sandbox, keeps
    /// the project's level as it was: a full sandbox kept at an earlier setup, and a level the
    /// person set in Settings. Setup never lowers a level; Settings' change protocol does.
    #[test]
    fn a_repo_opened_into_the_local_project_already_there_keeps_its_level() {
        use purlis_core::sandbox::personal::{self, Choice};
        for earlier in [Choice::On, Choice::Off] {
            let dir = tempfile::tempdir().expect("a directory");
            let data = dir.path().join("data");
            let (made, said) = taken_at_level(
                &data,
                &a_repo(&dir.path().join("one")),
                &firstrun::Choice::NoTemplate,
                GITHUB,
                Some(ProtectionWord::from(earlier)),
            )
            .expect("the first repository");
            assert_eq!(said, None);
            let (root, _) = taken(made);
            assert_eq!(personal::of(&root).level, Some(earlier));

            let (again, said) = taken_at_level(
                &data,
                &a_repo(&dir.path().join("two")),
                &firstrun::Choice::NoTemplate,
                GITHUB,
                Some(ProtectionWord::Floor),
            )
            .expect("the second repository");

            assert_eq!(said, None);
            assert_eq!(taken(again).0, root);
            assert_eq!(personal::of(&root).level, Some(earlier), "{earlier:?}");
            assert_eq!(personal::in_force(&root).level, Some(earlier));
        }
    }

    /// Q241: **the row reads the local project's level once it is there**, so Open repo shows it
    /// read-only, and offers the machine's bound for a project not made yet.
    #[test]
    fn the_setup_row_shows_the_local_project_s_level_once_it_is_there() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let fresh = setup_protection_in(&data);
        assert_eq!(
            (fresh.lowest, fresh.default, fresh.yours),
            (ProtectionWord::Off, ProtectionWord::Floor, None)
        );

        taken_at_level(
            &data,
            &a_repo(&dir.path().join("one")),
            &firstrun::Choice::NoTemplate,
            GITHUB,
            Some(ProtectionWord::On),
        )
        .expect("the first repository");

        assert_eq!(setup_protection_in(&data).yours, Some(ProtectionWord::On));
    }

    #[test]
    fn a_second_repository_goes_into_the_same_local_plane() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let (first, _) = taken_in(
            &data,
            &a_repo(&dir.path().join("one")),
            &firstrun::Choice::Fits,
            GITHUB,
        )
        .map(taken)
        .expect("the first repository");

        let (second, taken) = taken_in(
            &data,
            &a_repo(&dir.path().join("two")),
            &firstrun::Choice::Fits,
            GITHUB,
        )
        .map(taken)
        .expect("the second repository");

        assert_eq!(first, second);
        assert_eq!(taken.workspace, "two");
        assert!(first.join("workspaces/one/repos/one/.git").exists());
    }

    #[test]
    fn a_path_that_is_not_a_full_one_is_refused_before_anything_is_made() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");

        let refused = taken_in(&data, Path::new("widget"), &firstrun::Choice::Fits, GITHUB)
            .expect_err("refused");

        assert!(refused.contains("is not a full path"), "{refused}");
        assert!(!firstrun::local_plane(&data).exists());
    }

    #[test]
    fn a_repo_opened_on_the_first_run_counts_its_instructions_and_adds_them_only_when_asked() {
        let dir = tempfile::tempdir().expect("a directory");
        let data = dir.path().join("data");
        let repo = a_repo(&dir.path().join("widget"));
        std::fs::write(repo.join("AGENTS.md"), "Run make check.\n").expect("instructions");
        for argv in [
            ["add", "AGENTS.md"].as_slice(),
            &["commit", "-q", "-m", "agents"],
        ] {
            let done = purlis_core::forklock::output(
                std::process::Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(argv),
            )
            .expect("git runs in a test");
            assert!(done.status.success(), "git {argv:?}");
        }
        let (root, taken) = taken_in(&data, &repo, &firstrun::Choice::Fits, GITHUB)
            .map(taken)
            .expect("opened");

        assert_eq!(offered(&root, &taken.workspace), 1);
        let files = instruction_files(&root, &taken.workspace).expect("read");
        assert_eq!(
            files,
            vec![InstructionFile {
                repo: "widget".into(),
                file: "AGENTS.md".into(),
                text: "Run make check.\n".into(),
                standing: InstructionStanding::Offered { caution: None },
            }]
        );
        let workspace = purlis_core::workspaces::Plane::open(&root)
            .workspace("widget")
            .expect("the workspace");
        assert!(workspace.memories().unwrap_or_default().is_empty());

        let chosen = [ChosenInstruction {
            repo: "widget".into(),
            file: "AGENTS.md".into(),
            text: "Run make check.\n".into(),
        }];
        let stamp = purlis_core::wallclock::day(2026, 10, 1)
            .map(|d| d.at(9, 0, 0, 0))
            .expect("a time");
        assert_eq!(imported(&root, "widget", &chosen, stamp), Ok(1));

        assert_eq!(workspace.memories().expect("read").len(), 1);
        assert_eq!(offered(&root, &taken.workspace), 0);
        assert_eq!(
            instruction_files(&root, "widget").expect("read")[0].standing,
            InstructionStanding::InMemory
        );
    }
}
