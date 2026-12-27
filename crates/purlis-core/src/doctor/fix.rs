// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fix registry** (FX-1, V91d, V91p): the doctor findings charter can fix itself, each
//! under one **fix id**, and the one entry point that applies a fix by that id.
//!
//! A row that charter can fix carries its id ([`super::Row::fix`]). `charter doctor --fix
//! [<id>]` and the Doctor dialog's Fix button both call [`apply`], so a fix is written once and
//! the terminal and the window can never disagree about what it does.
//!
//! # What is never a fix
//!
//! **Removing a git index lock** (V91p). Charter's rule is that it never removes a lock: a lock
//! that looks crashed can belong to a git that is still writing, and deleting it is how an
//! index is corrupted. The `index lock` row says how to check and leaves the removal to the
//! operator, so it carries no id, and no id here could name it.
//!
//! # What a fix answers
//!
//! What it changed, line by line, or why it refused ([`Fixed`]). A refusal is decided before
//! anything is written: a fix on a project this charter may not write (FR-24), or where there
//! is no project, writes nothing and says why. `plugin-install`, `rename-local` and
//! `set-vouches-aside` are this machine's and no project's, so they run with no project too.
//!
//! # No fix removes or replaces your content
//!
//! Each id's doc below says exactly what it writes. A fix adds what is missing, or rewrites or
//! removes a file charter generates and owns; it never deletes a line or a file you wrote. The one fix
//! that takes a line out, `handoff-rule`, takes out a line `purlis init` wrote, by its exact
//! text, and names every line near it that it left because a person wrote it. `set-vouches-aside`
//! moves a file purlis wrote and can no longer read, and keeps it.

use std::path::Path;

use crate::scaffold::Say;

mod commit;
pub mod identity;
pub mod move_into_repos;
pub mod persona_agents;
pub mod project_skills;
pub mod rename_plane;
pub(super) mod vouches_aside;

/// A fix charter can make, by the id every surface names it with.
///
/// Declared in the order `charter doctor --fix` applies them, which is also their sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FixId {
    /// `purlis migrate` (RN-5, V93f): moves this machine's local state to the purlis names — the
    /// config home's folder and the session host's folder in it, the data home, the app's log
    /// folder, and in this project and each one this machine remembers, `charter.local.toml`
    /// and `.charter/`. It writes no committed file: git is made to ignore the new names through
    /// the repository's own `info/exclude`. Every move is journalled, and `purlis migrate --undo`
    /// puts each one back. A name that is there under both spellings is left as it is, never
    /// merged. It refuses, moving nothing, while a running charter has a project open. Applied
    /// only by name ([`FixId::by_name_only`]): it moves this machine's folders, not one project's.
    RenameLocal,
    /// `charter plugin install`: makes charter's plugin load in the chats started outside the
    /// app. It writes this machine's harness configuration and no project file. It copies the
    /// plugin into charter's own folder and enables it in Claude Code's user `settings.json`.
    /// It adds charter's guard hook to Codex's `config.toml` and writes opencode's
    /// `plugin/charter.ts`, replacing that file only when charter wrote it. It turns off the
    /// retired `charter@charter` where your user settings enable it. Offered by the
    /// `plugin install`, `plugin` and `plugin files` rows. It refuses, writing nothing, where
    /// charter cannot tell where this machine's harnesses keep their configuration.
    PluginInstall,
    /// `charter reinit`: adds what the project is missing and never removes or replaces your
    /// content. It creates missing baseline folders and appends missing `.gitignore` lines. It
    /// also rewrites charter's own managed block in `.gitattributes` and merges charter's
    /// entries into `.claude/settings.json`. Offered by the `schema` row when a baseline folder
    /// is missing.
    Reinit,
    /// Appends the one line `/charter.local.toml` to `.gitignore`, creating the file when there
    /// is none. Every line already there is kept. Offered by the `harness profiles` row when
    /// git would commit `charter.local.toml`. It refuses a file git already tracks: an ignore
    /// line does not untrack it, and charter never runs `git rm` for you.
    LocalIgnore,
    /// Repairs each memory index: appends one link line to `MEMORY.md` for each memory file it
    /// does not list, the index repair `charter persona|workspace optimize --apply` makes. Every
    /// line already in the index is kept, and no memory is moved, merged or edited. Collapsing
    /// exact duplicates stays with `optimize --apply`, which you run when you mean it. Offered
    /// by the `memory indexes` row when a memory is unindexed.
    MemoryOptimize,
    /// `charter discover`: asks each forge `charter.toml` declares which repos it lists. It
    /// adds them to `inventory/repos.json`, keeping every repo already there. It rewrites
    /// charter's generated `docs/topology.md`, and the span between charter's markers in
    /// `README.md` when there is one. Offered by the `inventory` row when the inventory is
    /// empty and the project declares a forge. Applied only by name ([`FixId::by_name_only`]):
    /// it goes over the network, so bare `charter doctor --fix` never runs it.
    Discover,
    /// The git identity a commit is made with (FX-3): `user.name` and `user.email`, written to
    /// git's global config, the scope the `git identity` row's hint names. Offered by that row
    /// when either is unset. **It takes input** ([`FixId::takes_input`]): a name and an email,
    /// from the window's form or `--name`/`--email`, applied through [`identity::apply`].
    GitIdentity,
    /// **`rename-plane`** (RN-7, V93g): the project's committed files under purlis's names, in
    /// ONE commit. It renames `charter.toml` to `purlis.toml` and adds `requires = [{ feature =
    /// "purlis-names" }]` to it, so a build without that feature opens the project read-only.
    /// It renames `.charter-scan-allow.toml`, the managed blocks' markers (`.gitattributes`,
    /// `.gitignore`, the personas block in `README.md`, each generated agent), a committed
    /// `workspace.json`'s digest key, `.claude/settings.json`'s `CHARTER_HARNESS`, and personas'
    /// `charter:` skill references. Each `charter …` ask or deny rule gets its `purlis …` twin
    /// and is kept, but for the retired handoff ask, which is kept and given none (#1444);
    /// hook commands keep `charter` for the window (D-RN7-11). It changes nothing
    /// else and removes none of your content. Applied only by name ([`FixId::by_name_only`]):
    /// it is a commit every teammate pulls. It refuses, writing nothing, from inside a chat, on
    /// a project with uncommitted changes, outside git, or with a file under both names
    /// ([`rename_plane`]).
    RenamePlane,
    /// **`persona-agents`** (#1451): takes the persona sub-agents purlis used to generate out
    /// of the project, now that a persona runs as its own chat. It removes each file under
    /// `.claude/agents/` that purlis generated, told by its marker where the generator wrote
    /// it; a hand-written file, or one somebody edited, is left and named. In each persona's
    /// own definition it rewrites `model:` to `profile:` where the project offers a profile
    /// of that name, and a `color:` that Claude Code spells otherwise than purlis (`cyan`,
    /// `magenta`) to purlis's name for it. It removes the keys nothing reads now and a
    /// `model:` that names no profile this machine offers or the project carries (#1460), and
    /// removes the in-flight records and agent map
    /// this machine kept for the sub-agents (#1460). It makes no commit, and running it twice
    /// changes nothing more. Offered by the
    /// `personas` row when a generated sub-agent file is still there. Applied only by name
    /// ([`FixId::by_name_only`]): it changes committed files every teammate pulls
    /// ([`persona_agents`]).
    PersonaAgents,
    /// `charter workspace reinit --all`: brings every workspace behind the current layout up to
    /// it (NO-6), never removing your content. It writes each workspace's missing baseline
    /// files and its structure stamp, refreshes the live block charter manages in the project's
    /// `.gitignore`, and rewires charter's harness layer in each workspace and in each clone and
    /// worktree under it, including the lines charter keeps in a clone's `.git/info/exclude`. It
    /// removes only layer files charter generated and the project no longer declares, as
    /// recorded in charter's own record; a file charter did not write is left untouched. Not
    /// [`FixId::Reinit`], which is the project root's baseline and never looks inside a
    /// workspace. Offered by the doctor's `workspace layout` row and the Inbox's `reinit`
    /// alert, which read the same workspaces (#1289).
    WorkspaceReinit,
    /// **`handoff-rule`** (#1444): removes the ask rule `purlis init` wrote for a handoff,
    /// now that a handoff is a dispatch and its consent is the dispatch grant. Exactly
    /// `Bash(charter handoff *)` and `Bash(purlis handoff *)` under `permissions.ask` in the
    /// project's `.claude/settings.json`, and `"charter handoff *": "ask"` and
    /// `"purlis handoff *": "ask"` under `permission.bash` in `opencode.json`. It removes
    /// nothing else. A rule about a handoff that is not that exact one (a `deny`, an `allow`,
    /// another spelling, anything in `.claude/settings.local.json`) is a person's: it is left,
    /// and named in what the fix says. Both files are read before either is written, so one
    /// it cannot read stops the whole fix. It commits nothing. Offered by the `handoff gate`
    /// row while the rule is there. Applied only by name ([`FixId::by_name_only`]): the files
    /// are committed ones every teammate pulls, and a purlis older than this one has no
    /// dispatch grant, so the rule is still what asks there.
    HandoffRule,
    /// **`project-skills`** (SK-21, #2784): the project's skills, moved out of `.claude/skills`
    /// into the Skill studio's `skills/` in ONE commit. Each skill folder moves with `git mv` and
    /// is granted to every workspace (`grant = "all"`, since every clone got a copy of it), each
    /// `charter:` skill reference in a persona's definition or a skill's `.md` files becomes
    /// `purlis:`, and the manifest requires `project-skills`, so a build without that feature
    /// opens the project read-only and clones get no copy of `.claude/skills` again. It says
    /// every change, each persona reference that names no skill a chat can get, and how to
    /// `git revert` it. Applied only by name ([`FixId::by_name_only`]): it is a commit every
    /// teammate pulls. It refuses, writing nothing, from inside a chat, on a project with
    /// uncommitted changes or outside git, and where the move would leave any chat without one
    /// of its skills ([`project_skills`]).
    ProjectSkills,
    /// **`live-skills`** (SK-28, #2875): adds to the project's `.gitignore` the skills lines an
    /// older one lacks, and nothing else. Inside the LIVE block, after each LIVE workspace's
    /// last line, the pair that publishes its `skills/` (SK-4); at the end, under a header, the
    /// `skills.local/` line of the project, of the workspaces and of the personas, by the one
    /// level rule. Every line already there is kept where it is; the block's other lines are
    /// `workspace-reinit`'s. It reads the file back as git reads it, and says any line still
    /// missing. It commits nothing. Offered by the `live skills` row. It refuses, writing
    /// nothing, where `.gitignore` is a symbolic link, which git does not read.
    LiveSkills,
    /// **`move-into-repos`** (#5374, ADR 0114 decision 4): **Move into repos/**. Each workspace's
    /// clones at its root are moved into its `repos/` folder, one workspace at a time and all or
    /// nothing for each: a workspace with a chat open in it is refused and nothing in it moves,
    /// and a failure partway puts back everything it had moved. After each move `git worktree
    /// repair` mends the links of every branch folder cut from the clone. It never touches a
    /// harness's own stores, and it says which chats started in a moved clone their harness can
    /// no longer resume ([`move_into_repos::plan`]); their session records still open. A folder
    /// beside the repo of its name in `repos/`, and an old clone named `repos`, are not moved.
    /// It commits nothing. Offered by the `repos outside repos/` row. Applied only by name
    /// ([`FixId::by_name_only`]): moving is the operator's choice, never automatic.
    MoveIntoRepos,
    /// **`set-vouches-aside`** (#10504): moves this machine's record of vouches to
    /// `vouches.jsonl.aside` beside it when it can't be read, never over an earlier one, so that
    /// chats can vouch again. Every vouch in it is dropped, a *not ready* included, and merges
    /// that need one are refused until a chat vouches again. A record that reads is left as it
    /// is. It writes no project file. Offered by the `vouches` row. Applied only by name
    /// ([`FixId::by_name_only`]). It refuses, moving nothing, from inside a chat.
    SetVouchesAside,
}

impl FixId {
    /// Every fix, in the order `charter doctor --fix` applies them.
    pub const ALL: [FixId; 15] = [
        FixId::RenameLocal,
        FixId::PluginInstall,
        FixId::Reinit,
        FixId::LocalIgnore,
        FixId::MemoryOptimize,
        FixId::Discover,
        FixId::GitIdentity,
        FixId::RenamePlane,
        FixId::PersonaAgents,
        FixId::WorkspaceReinit,
        FixId::HandoffRule,
        FixId::ProjectSkills,
        FixId::LiveSkills,
        FixId::MoveIntoRepos,
        FixId::SetVouchesAside,
    ];

    /// The id, as `charter doctor --fix <id>`, `--json` and the window spell it.
    pub const fn id(self) -> &'static str {
        match self {
            Self::RenameLocal => "rename-local",
            Self::PluginInstall => "plugin-install",
            Self::Reinit => "reinit",
            Self::LocalIgnore => "local-ignore",
            Self::MemoryOptimize => "memory-optimize",
            Self::Discover => "discover",
            Self::GitIdentity => "git-identity",
            Self::RenamePlane => "rename-plane",
            Self::PersonaAgents => "persona-agents",
            Self::WorkspaceReinit => "workspace-reinit",
            Self::HandoffRule => "handoff-rule",
            Self::ProjectSkills => "project-skills",
            Self::LiveSkills => "live-skills",
            Self::MoveIntoRepos => "move-into-repos",
            Self::SetVouchesAside => "set-vouches-aside",
        }
    }

    /// Whether this fix runs only when it is named — `charter doctor --fix <id>`, or its Fix
    /// button — and never from a bare `charter doctor --fix` (D-FX2-9). The fixes bare `--fix`
    /// applies are local and additive; `discover` asks a forge over the network and writes the
    /// inventory and the docs, so it waits to be asked. `rename-plane` makes a commit every
    /// teammate pulls, so it is never automatic (V93g). `rename-local` moves this machine's
    /// folders, not the project's, so it waits to be asked too (D-RN5-5). `persona-agents`
    /// removes and rewrites committed files, so it is the operator's to ask for (#1451).
    /// `handoff-rule` takes a rule out of committed files every teammate pulls, and a purlis
    /// older than this one still relies on that rule to ask, so it waits as well (#1444).
    /// `project-skills` moves committed skills in a commit every teammate pulls (#2784).
    /// `move-into-repos` moves clones, which is the operator's choice (ADR 0114, decision 4).
    /// `set-vouches-aside` drops every recorded vouch, a *not ready* included (#10504).
    pub const fn by_name_only(self) -> bool {
        matches!(
            self,
            Self::Discover
                | Self::RenamePlane
                | Self::RenameLocal
                | Self::PersonaAgents
                | Self::HandoffRule
                | Self::ProjectSkills
                | Self::MoveIntoRepos
                | Self::SetVouchesAside
        )
    }

    /// Whether this fix needs the operator's input before it can be applied (FX-3, D-FX3-1).
    /// Such a fix is applied through its own entry point with that input — the window draws a
    /// form for it, the CLI takes flags — and [`apply`] by its id alone refuses, saying what to
    /// give.
    pub const fn takes_input(self) -> bool {
        matches!(self, Self::GitIdentity)
    }

    /// The fix an id names, or `None` for an id that names no fix.
    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fix| fix.id() == id)
    }
}

impl std::fmt::Display for FixId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

/// What applying a fix came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fixed {
    /// The fix ran. `said` is what it changed, in the words its command prints, including
    /// "nothing to do" when nothing needed changing. `complete` is false when part of it could
    /// not be done; `said` names that part.
    Ran { said: Vec<String>, complete: bool },
    /// Refused before anything was written, and why.
    Refused(String),
}

impl Fixed {
    /// Whether the fix did everything it was asked to.
    pub fn complete(&self) -> bool {
        matches!(self, Self::Ran { complete: true, .. })
    }

    /// Every line, as a terminal prints it.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Self::Ran { said, .. } => said.clone(),
            Self::Refused(why) => vec![format!("✗ refused: {why}")],
        }
    }
}

/// Apply the fix `id` to the project at `root`.
///
/// The one entry point: the CLI and the window both call it. It refuses, writing nothing, where
/// there is no project and on a project this charter may not write. `plugin-install` installs
/// for this machine as this process finds it, naming this binary in the hooks: what
/// `charter plugin install` does. The window names its own `charter` with [`apply_for`].
pub fn apply(root: &Path, id: FixId) -> Fixed {
    if id == FixId::PluginInstall {
        return match this_machine(None) {
            Ok(machine) => apply_for(root, id, &machine),
            Err(why) => Fixed::Refused(why),
        };
    }
    if id == FixId::RenameLocal {
        // The harness plugin moves with the rest (RN-8): installed where this charter ships it,
        // and its registration kept pointing at the moved copy where it does not (D-RN8-13).
        let machine = this_machine(None).ok();
        return applied(root, id, machine.as_ref());
    }
    applied(root, id, None)
}

/// [`apply`], installing `plugin-install` on `machine`: the window's way in, since the `charter`
/// its hooks run is the one beside the app and not the app itself.
pub fn apply_for(root: &Path, id: FixId, machine: &crate::plugin_install::Machine) -> Fixed {
    applied(root, id, Some(machine))
}

fn applied(root: &Path, id: FixId, machine: Option<&crate::plugin_install::Machine>) -> Fixed {
    // A fix that takes input has nothing to write without it, project or not: said first.
    if id.takes_input() {
        return needs_input(id);
    }
    if id == FixId::PluginInstall {
        return match machine {
            Some(machine) => plugin_install(machine),
            None => Fixed::Refused("purlis cannot tell this machine's harnesses".to_owned()),
        };
    }
    if id == FixId::RenameLocal {
        return rename_local(root, machine);
    }
    // This machine's record and no project's, so no project is asked for.
    if id == FixId::SetVouchesAside {
        return vouches_aside::apply();
    }
    if let Some(why) = refusal(root, id) {
        return Fixed::Refused(why);
    }
    match id {
        FixId::Reinit => ran(crate::scaffold::reinit(&crate::plane::Place {
            root: root.to_path_buf(),
            is_plane: true,
        })),
        FixId::LocalIgnore => local_ignore(root),
        FixId::MemoryOptimize => memory_optimize(root),
        FixId::Discover => discover(root, &crate::forge::Caller::command()),
        FixId::GitIdentity => needs_input(id),
        FixId::RenamePlane => rename_plane::apply(root),
        FixId::PersonaAgents => persona_agents::apply(root),
        FixId::WorkspaceReinit => workspace_reinit(root),
        FixId::HandoffRule => handoff_rule(root),
        FixId::ProjectSkills => project_skills::apply(root),
        FixId::LiveSkills => live_skills(root),
        FixId::MoveIntoRepos => {
            move_into_repos::apply(root, &move_into_repos::open_in_record, None)
        }
        FixId::PluginInstall | FixId::RenameLocal | FixId::SetVouchesAside => {
            unreachable!("answered above")
        }
    }
}

/// This machine as `charter plugin install` finds it: this binary, by its resolved path, and
/// the plugin `plugin_from` names, else the one shipped beside this binary. The CLI's
/// `plugin install` and this registry's `plugin-install` both build it here, so the two install
/// the same copy.
pub fn this_machine(plugin_from: Option<&Path>) -> Result<crate::plugin_install::Machine, String> {
    let binary = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| format!("cannot tell where this purlis is, so no hook could name it: {e}"))?;
    let bundle = match plugin_from {
        Some(dir) => Some(
            dir.canonicalize()
                .map_err(|e| format!("--plugin-from {}: {e}", dir.display()))?,
        ),
        None => crate::plugin_install::bundle_beside(&binary),
    };
    crate::plugin_install::Machine::from_env(binary, bundle)
}

fn plugin_install(machine: &crate::plugin_install::Machine) -> Fixed {
    use crate::plugin_install as install;
    let outcomes = install::run(machine, install::Verb::Install, &[], false);
    Fixed::Ran {
        said: install::render(&outcomes, false)
            .lines()
            .map(str::to_owned)
            .collect(),
        complete: !install::failed(&outcomes),
    }
}

/// `rename-local`: this machine's local state, with the project at `root` among the projects
/// moved when it is one. A project this charter may not write is left as it is by the move
/// itself, which asks each project.
fn rename_local(root: &Path, machine: Option<&crate::plugin_install::Machine>) -> Fixed {
    let here: Vec<std::path::PathBuf> = crate::names::has_manifest(root)
        .then(|| root.to_path_buf())
        .into_iter()
        .collect();
    let Some(mut local) = crate::renamelocal::Local::of_this_machine(&here) else {
        return Fixed::Refused(
            "purlis cannot tell where this machine's config home is, so there is nowhere to \
             journal a move; nothing was moved"
                .to_owned(),
        );
    };
    // The harness plugin moves with the rest (RN-8), installed from the charter the doctor
    // was handed, as its `plugin-install` fix installs it.
    if let Some(machine) = machine {
        local.plugin = Some(machine.clone());
    }
    moved(crate::renamelocal::run(
        &local,
        &crate::renamelocal::Seams::real(),
    ))
}

/// A [`crate::renamelocal::Moved`] as a fix's answer.
pub fn moved(moved: crate::renamelocal::Moved) -> Fixed {
    match moved.refused {
        Some(why) => Fixed::Refused(why),
        None => Fixed::Ran {
            said: moved.said,
            complete: moved.complete,
        },
    }
}

fn local_ignore(root: &Path) -> Fixed {
    if crate::scaffold::gitignore_is_a_link(root) {
        return Fixed::Refused(crate::scaffold::GITIGNORE_IS_A_LINK.to_owned());
    }
    let check = crate::profiles::ignore_check(root);
    if check.passes() {
        return Fixed::Ran {
            said: vec![format!(
                "✓ git does not carry {} — nothing to do.",
                crate::names::LOCAL_SETTINGS.spelling_at(root, Path::is_file)
            )],
            complete: true,
        };
    }
    if !check.ignorable {
        // Tracked, or git could not say: an ignore line is no cure for either, and untracking
        // a file is the operator's step, never charter's.
        return Fixed::Refused(format!(
            "an ignore line does not cure this, so nothing was written. {}",
            check.reason
        ));
    }
    match ran(crate::scaffold::ignore_local_profiles(root)) {
        // Asked again: a later `!` line, or a rule elsewhere, can keep git carrying the file
        // whatever this line says.
        Fixed::Ran { mut said, complete } => {
            let still = crate::profiles::ignore_check(root);
            if !still.passes() {
                said.push(format!("✗ {}", still.reason));
            }
            Fixed::Ran {
                said,
                complete: complete && still.passes(),
            }
        }
        refused => refused,
    }
}

fn memory_optimize(root: &Path) -> Fixed {
    let bases = super::memory::unindexed_bases(root);
    if bases.is_empty() {
        return Fixed::Ran {
            said: vec!["✓ every memory is in its index — nothing to do.".to_owned()],
            complete: true,
        };
    }
    let mut said: Vec<String> = Vec::new();
    let mut read = true;
    for (label, dir) in &bases {
        match crate::curate::link_unindexed(root, dir) {
            // A line that says the index was not repaired is a failure, and is marked as one.
            Ok(actions) => said.extend(actions.iter().map(|a| {
                let mark = if a.starts_with("index NOT repaired") {
                    "✗"
                } else {
                    "✓"
                };
                format!("{mark} {label}: {a}")
            })),
            Err(unread) => {
                read = false;
                for (path, code) in &unread {
                    said.push(format!(
                        "✗ {}",
                        crate::memstore::cannot_check(root, path, *code)
                    ));
                }
            }
        }
    }
    // Complete only when nothing is left unindexed: an index that could not be written says so
    // in `said` without failing the call.
    Fixed::Ran {
        said,
        complete: read && super::memory::unindexed_bases(root).is_empty(),
    }
}

/// [`apply`], from the window's Doctor: `discover` asks the forges as the person in the window,
/// so a forge they signed in to through purlis needs no `gh` or `glab` (#1816). Every other fix
/// is [`apply`]'s.
pub fn apply_in_the_window(root: &Path, id: FixId) -> Fixed {
    if id != FixId::Discover {
        return apply(root, id);
    }
    if let Some(why) = refusal(root, id) {
        return Fixed::Refused(why);
    }
    discover(root, &crate::forge::Caller::window())
}

/// [`apply`] of `move-into-repos`, refused in each workspace over the chats `open` says are open
/// there, and where it is not as `shown`, what the confirmation showed: the window's way in,
/// since it knows its own chats ([`move_into_repos::apply`]). The terminal's [`apply`] reads
/// them from the app's record ([`move_into_repos::open_in_record`]) and shows nothing first.
pub fn apply_moving_into_repos(
    root: &Path,
    open: &dyn Fn(&Path, &str) -> Vec<String>,
    shown: Option<&[move_into_repos::Shown]>,
) -> Fixed {
    apply_moving_into_repos_with(root, open, shown, None)
}

/// [`apply_moving_into_repos`], keeping the record of clones; it trusts no clone purlis has no
/// record of, and says to trust them in the window ([`move_into_repos::apply_with`], Q260).
pub fn apply_moving_into_repos_with(
    root: &Path,
    open: &dyn Fn(&Path, &str) -> Vec<String>,
    shown: Option<&[move_into_repos::Shown]>,
    records: Option<&move_into_repos::Records<'_>>,
) -> Fixed {
    if let Some(why) = refusal(root, FixId::MoveIntoRepos) {
        return Fixed::Refused(why);
    }
    move_into_repos::apply_with(root, open, shown, records)
}

fn discover(root: &Path, caller: &crate::forge::Caller) -> Fixed {
    let mut said: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut sink = |line: crate::repocmd::Say| {
        use crate::repocmd::Say;
        if matches!(line, Say::Plain(_) | Say::Fail(_)) {
            failed.push(line.to_string());
        }
        said.push(line.to_string());
    };
    let code = crate::repocmd::discover::discover_as(
        root,
        crate::repocmd::discover::Options::default(),
        caller,
        &mut sink,
    );
    // Discover saves nothing until every forge has answered, so a failure wrote nothing.
    if code != 0 {
        return Fixed::Refused(failed.join(" "));
    }
    Fixed::Ran {
        said,
        complete: true,
    }
}

/// `live-skills`: the skills lines an older LIVE block lacks, added and said line by line.
fn live_skills(root: &Path) -> Fixed {
    if crate::scaffold::gitignore_is_a_link(root) {
        return Fixed::Refused(crate::scaffold::GITIGNORE_IS_A_LINK.to_owned());
    }
    let gitignore = super::fsx::path_field(&root.join(".gitignore"));
    let wanted = match crate::wscmd::add_skills_lines(root) {
        Ok(wanted) => wanted,
        Err(e) => return Fixed::Refused(format!("{gitignore}: {e}; nothing was written")),
    };
    let patterns = wanted.patterns.iter().map(|name| pattern_said(name));
    if wanted.is_empty() {
        let mut said =
            vec!["✓ .gitignore has every skills line it needs — nothing to do.".to_owned()];
        said.extend(patterns);
        return Fixed::Ran {
            said,
            complete: true,
        };
    }
    // What was added is what git reads now that it did not before: asked of the file read back,
    // never of what was meant to be written, so a "✓ added" is never said of a line that is not.
    let left = match crate::wscmd::skills_lines_missing(root) {
        Ok(left) => left,
        Err(e) => {
            return Fixed::Ran {
                said: vec![format!("✗ {gitignore} could not be read back: {e}")],
                complete: false,
            };
        }
    };
    let now_read = |line: &String, still: &[String]| !still.contains(line);
    let mut said: Vec<String> = Vec::new();
    for (name, lines) in &wanted.unpublished {
        let still = left.unpublished.get(name).map_or(&[][..], Vec::as_slice);
        let added: Vec<&str> = lines
            .iter()
            .filter(|line| now_read(line, still))
            .map(String::as_str)
            .collect();
        if !added.is_empty() {
            said.push(format!(
                "✓ .gitignore now publishes {name}'s skills: added {}",
                added.join(", ")
            ));
        }
    }
    let added: Vec<&str> = wanted
        .unignored
        .iter()
        .filter(|line| now_read(line, &left.unignored))
        .map(String::as_str)
        .collect();
    if !added.is_empty() {
        said.push(format!(
            "✓ .gitignore keeps local skills on this machine now: added {}",
            added.join(", ")
        ));
    }
    said.extend(patterns);
    let still: Vec<&str> = left
        .unpublished
        .values()
        .flatten()
        .chain(&left.unignored)
        .map(String::as_str)
        .collect();
    if !still.is_empty() {
        said.push(format!(
            "✗ {gitignore} still lacks {} as git reads it; fix those lines by hand.",
            still.join(", ")
        ));
    }
    said.push("• Nothing was committed.".to_owned());
    Fixed::Ran {
        said,
        complete: still.is_empty(),
    }
}

/// What the `live skills` row and its fix say of a name the LIVE block marks that git reads as
/// a pattern: no line is spelled from it.
pub(crate) fn pattern_said(name: &str) -> String {
    format!(
        "• the LIVE block names `{}`, which git reads as a pattern and not one workspace, so \
         no skills line is added for it",
        super::one_line(name, super::DISPLAY_LIMIT)
    )
}

fn workspace_reinit(root: &Path) -> Fixed {
    use crate::wscmd::reinit::{Scope, reinit};
    let mut said: Vec<String> = Vec::new();
    let mut sink = |line: crate::repocmd::Say| said.push(line.to_string());
    let code = reinit(root, Scope::All, jiff::Timestamp::now(), &mut sink);
    // It writes workspace by workspace, so a failure part way is a fix that half-ran, said in
    // `said`, and never a refusal: the workspaces before it were brought up.
    Fixed::Ran {
        said,
        complete: code == 0,
    }
}

/// `handoff-rule`: the ask rule `purlis init` wrote for a handoff, removed, and what was
/// left because a person wrote it ([`crate::scaffold::settings::retire_handoff_rule`]).
fn handoff_rule(root: &Path) -> Fixed {
    let found = match crate::scaffold::settings::retire_handoff_rule(root, false) {
        Ok(found) => found,
        Err(why) => return Fixed::Refused(why),
    };
    Fixed::Ran {
        said: handoff_rule_said(&found),
        complete: true,
    }
}

/// What the `handoff-rule` fix says of what it found: each rule it removed and from which
/// file, each rule it left and why, and what is still the person's to do.
pub(crate) fn handoff_rule_said(found: &crate::scaffold::settings::RetiredIn) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for (file, rules) in &found.removed {
        said.push(format!(
            "✓ {file}: removed {} — the ask rule `purlis init` wrote for a handoff.",
            rules.join(", ")
        ));
    }
    if found.removed.is_empty() {
        said.push(
            "✓ no handoff ask rule that `purlis init` wrote is in this project — nothing to \
             do."
            .to_owned(),
        );
    }
    for (file, rules) in &found.left {
        said.push(format!(
            "• {file}: left {} — not the rule `purlis init` wrote, so it is yours and it \
             stays. Your harness still decides a handoff by it.",
            rules.join(", ")
        ));
    }
    if !found.removed.is_empty() {
        said.push(
            "• Consent to a handoff is the dispatch grant now: you are asked once for a \
             pair of personas, and a chat handing off to its own persona asks nothing."
                .to_owned(),
        );
        said.push(
            "• Nothing was committed. A workspace's generated settings drop the rule when \
             a chat next starts there, or now with `purlis workspace reinit --all`. A \
             teammate on an older purlis is still asked by this rule and by nothing else, \
             so commit the change once they have updated."
                .to_owned(),
        );
    }
    said
}

/// The refusal of a fix that [takes input](FixId::takes_input), asked for by its id alone.
fn needs_input(id: FixId) -> Fixed {
    Fixed::Refused(match id {
        FixId::GitIdentity => identity::NEEDS_INPUT.to_owned(),
        other => format!("{other} needs input this caller did not give"),
    })
}

/// Why the fix `id` may not write at `root`, or `None` when it may.
fn refusal(root: &Path, id: FixId) -> Option<String> {
    // A `charter.toml` that is a link out of the project is somebody else's file, and charter
    // writes nothing at all there. `reinit` meets its own containment gate, which refuses with
    // the same words; every other fix is refused here, before it writes anything.
    if let Some(why) = crate::scaffold::escaping_manifest(root) {
        return (id != FixId::Reinit).then_some(why);
    }
    if !crate::names::has_manifest(root) {
        return Some(format!(
            "no project at {} (it has no charter.toml), so there is nothing to fix",
            super::fsx::path_field(root)
        ));
    }
    match crate::compat::read(root) {
        crate::compat::Compat::Writable => None,
        crate::compat::Compat::ReadOnly(why) => Some(why.to_string()),
    }
}

fn ran(outcome: crate::scaffold::Outcome) -> Fixed {
    // A command that wrote nothing and only said why is a refusal, whatever it was named.
    let refused = outcome.code != 0 && outcome.said.iter().all(|s| matches!(s, Say::Err(_)));
    if refused {
        let why: Vec<&str> = outcome
            .said
            .iter()
            .filter_map(|s| match s {
                Say::Err(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        return Fixed::Refused(why.join(" "));
    }
    Fixed::Ran {
        said: outcome.said.iter().map(Say::marked).collect(),
        complete: outcome.code == 0,
    }
}
