// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The policy in force, and the accepted floor** (M75 slice 14, #7023; spec §9.1, §6.2, §3.2).
//!
//! Every decision is made twice over: by the project as it is committed now (and the person's
//! local file), and by what the person accepted, and **the stricter result wins** (deny over ask
//! over allow). A tightening applies at once, and a loosening waits for the person's press, on
//! this machine only. Until the first acceptance the shipped default stands in for the accepted
//! side (Q309 point 2).
//!
//! **A [`Version`] is a project as it was held**: the project file, `policy.cedar`, the shared
//! `vaults.json` and the plane's workspaces as `HEAD` held them, and the local file's text. Each
//! is judged by [`levels::load_held`] on its own, with its own named sets and its own entity
//! attributes ([`world_of`]): the sets and `[tools.*]` are never merged across sides.
//!
//! **The accepted floor** is the conjunction of every version seen since the last press, each a
//! sealed entry of the answer store ([`answers::FLOOR`]), so moving `HEAD` back, committing a
//! broken file or deleting an entity a rule names drops no forbid without a press. A version is
//! sealed when the app sees it ([`seal`]): a committed one that is new, or one where the local
//! file tightens. **The cap** is `trust.accepted-floor-max-versions` (32 until slice 12 reads the
//! limit), counts committed versions only (the local file's sealed tightenings do not), and a
//! commit past it is recorded as [`answers::PAST_THE_CAP`]: the deny state until the press.
//!
//! The press itself (slice 15) is not here: it is [`answers::recommit`], which starts the floor
//! again.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::enforcement::{Committed, Resolved, committed_files_at};
use crate::secrets::answers::{self, Standing, State};

use super::decide::{Decision, Request, decide};
use super::levels::{self, Held, RULES_FILE, Sources};
use super::resolver;
use super::{KEEPS, TIMEDS, World};

/// The shared registry of vaults, at the plane root.
const VAULTS_FILE: &str = "vaults.json";

/// How long git may take to list the workspaces at `HEAD`.
const GIT_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// The layout a version is sealed in. A version sealed before `personas` was kept reads as `0`
/// and does not read at all ([`parse`]): the deny state until the person's press, since the folders
/// it was judged with are not known.
const FORMAT: u32 = 1;

/// **A project as one moment held it** (see the module's words).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    /// The layout this was sealed in ([`FORMAT`]); `0` where the entry predates the stamp.
    #[serde(default)]
    pub format: u32,
    /// The name the project file is committed by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_file: Option<String>,
    /// The project file's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
    /// `policy.cedar`'s text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    /// The shared `vaults.json`'s text: a Vault's tags and Persona come from it, and never from
    /// the local half.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vaults: Option<String>,
    /// The plane's workspaces at `HEAD`: a Path's owning workspace is one of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspaces: Vec<String>,
    /// The plane's personas at `HEAD`, as the workspaces are: a Persona table names one of them,
    /// and a working-tree rename of a folder never makes a side read as broken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub personas: Vec<String>,
    /// The You level's local file's text, which only tightens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<String>,
    /// **The shipped default this version was judged under** (spec §7.8): its text as the purlis
    /// that sealed it shipped it, so a later purlis that takes a forbid out of its default does not
    /// loosen what was accepted, and an earlier one does not drop what was sealed. None is the
    /// shipped default of the build that reads it (what `HEAD` is judged by, and a version sealed
    /// before this was kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shipped: Option<String>,
}

impl Default for Version {
    fn default() -> Self {
        Self {
            format: FORMAT,
            settings_file: None,
            settings: None,
            rules: None,
            vaults: None,
            workspaces: Vec::new(),
            personas: Vec::new(),
            local: None,
            shipped: None,
        }
    }
}

/// A sealed version's text, `Err` where it does not read or is of an older layout.
fn parse(text: &str) -> Result<Version, ()> {
    serde_json::from_str::<Version>(text)
        .map_err(|_| ())
        .and_then(|v| (v.format == FORMAT).then_some(v).ok_or(()))
}

/// **What `HEAD` gave** ([`Version::at_head`]).
#[derive(Debug)]
pub enum Head {
    /// The project as `HEAD` holds it, and the local file.
    Read(Version),
    /// A plane with no commit yet: no version to keep, the working files stand in.
    NoCommit,
    /// There is a commit but no stable read of it (git did not answer, or `HEAD` kept moving):
    /// the current side cannot be judged.
    Unread,
}

impl Version {
    /// What the plane root's `HEAD` holds now, and the local file.
    pub fn at_head(root: &Path) -> Head {
        // Everything is read from the one commit `HEAD` names first, by its sha: where `HEAD`
        // moves between the reads, again, and after three tries there is no read rather than one
        // of two commits mixed.
        for _ in 0..3 {
            let before = match head_commit(root) {
                Tip::Commit(sha) => sha,
                Tip::None => return Head::NoCommit,
                Tip::Unread => return Head::Unread,
            };
            let Some(version) = Self::read_head(root, &before) else {
                continue;
            };
            #[cfg(test)]
            seam::between_reads();
            if matches!(head_commit(root), Tip::Commit(now) if now == before) {
                return Head::Read(version);
            }
        }
        Head::Unread
    }

    /// **The commit `HEAD` names**, in full, where there is one: what a dry run says it was
    /// computed for.
    pub fn head_sha(root: &Path) -> Option<String> {
        match head_commit(root) {
            Tip::Commit(sha) => Some(sha),
            Tip::None | Tip::Unread => None,
        }
    }

    /// **The commit a branch, tag or commit name resolves to** (`policy why --policy <branch>`),
    /// in full: `Ok(None)` where the name is no commit of this project, and `Err` where git did
    /// not answer.
    pub fn resolve_rev(root: &Path, rev: &str) -> Result<Option<String>, String> {
        // A name that starts with a dash would be read by git as an option.
        if rev.is_empty() || rev.starts_with('-') {
            return Ok(None);
        }
        let spelled = format!("{rev}^{{commit}}");
        let run = crate::worktree::git::run_as_written(
            root,
            &["rev-parse", "--verify", "--quiet", &spelled],
            GIT_WAIT,
        )
        .map_err(|why| format!("git did not answer for `{rev}`: {why}"))?;
        Ok(run.ok().then(|| run.out.trim().to_owned()))
    }

    /// **The project as the commit `sha` holds it**, with the local file as it is now: `None`
    /// where git could not read it stably.
    pub fn at_sha(root: &Path, sha: &str) -> Option<Self> {
        Self::read_head(root, sha)
    }

    /// This version with `rules` as its `policy.cedar`: the project as it would be with that file.
    pub fn with_rules(&self, rules: String) -> Self {
        Self {
            rules: Some(rules),
            ..self.clone()
        }
    }

    fn read_head(root: &Path, sha: &str) -> Option<Self> {
        let names: Vec<&'static str> = crate::names::PLANE_MANIFEST.spellings().collect();
        let mut read = committed_files_at(root, sha, &[&names, &[RULES_FILE], &[VAULTS_FILE]]);
        let vaults = text_of(read.pop()?)?;
        let rules = text_of(read.pop()?)?;
        let settings = text_of(read.pop()?)?;
        let local = match crate::settings::layer_text(root, crate::settings::Which::Local) {
            crate::settings::LayerText::Text(text)
            | crate::settings::LayerText::LeftOut { text, .. } => Some(text),
            crate::settings::LayerText::Nothing => None,
        };
        Some(Self {
            format: FORMAT,
            settings_file: settings.as_ref().map(|(file, _)| (*file).to_owned()),
            settings: settings.map(|(_, text)| text),
            rules: rules.map(|(_, text)| text),
            vaults: vaults.map(|(_, text)| text),
            workspaces: folders_at(root, sha, "workspaces")?,
            personas: folders_at(root, sha, "personas")?,
            local,
            shipped: None,
        })
    }

    /// This version without the local file: what a commit made of it.
    pub(super) fn committed(&self) -> Self {
        Self {
            local: None,
            ..self.clone()
        }
    }

    /// This version as it is sealed: judged under the shipped default of this build for good.
    pub(super) fn pinned(&self) -> Self {
        Self {
            shipped: Some(
                self.shipped
                    .clone()
                    .unwrap_or_else(|| super::DEFAULT.to_owned()),
            ),
            ..self.clone()
        }
    }

    /// This version judged under the shipped default of the build that reads it again: what the
    /// project alone says, the shipped default's own changes left out.
    pub(super) fn unpinned(&self) -> Self {
        Self {
            shipped: None,
            ..self.clone()
        }
    }

    /// Whether the shipped default this version was judged under reads. None is this build's,
    /// which does; a sealed text that does not is an unread side, never this build's in its place.
    pub(super) fn reads(&self) -> bool {
        self.shipped.as_deref().is_none_or(super::shipped_reads)
    }

    fn held(&self) -> Held<'_> {
        Held {
            shipped: self.shipped.as_deref(),
            settings: self
                .settings
                .as_deref()
                .map(|text| (self.settings_file.as_deref().unwrap_or("purlis.toml"), text)),
            rules: self.rules.as_deref(),
            local: self.local.as_deref(),
        }
    }
}

/// A file's text as committed, `None` where `HEAD` cannot say.
#[allow(clippy::option_option, reason = "absent is an answer; unread is none")]
fn text_of(committed: Committed) -> Option<Option<(&'static str, String)>> {
    match committed {
        Committed::Text { file, text } => Some(Some((file, text))),
        Committed::Absent => Some(None),
        Committed::NoHead { .. } | Committed::Unread { .. } => None,
    }
}

/// What `HEAD` names now.
enum Tip {
    Commit(String),
    /// No commit yet: `--verify --quiet` exits 1 and says nothing.
    None,
    /// Git did not say.
    Unread,
}

/// The commit `HEAD` names at the plane root now, or none (no commit, or one that does not read).
pub(super) fn head_sha(root: &Path) -> Option<String> {
    match head_commit(root) {
        Tip::Commit(sha) => Some(sha),
        Tip::None | Tip::Unread => None,
    }
}

fn head_commit(root: &Path) -> Tip {
    // In this process where gitoxide opens the repository as git would read it, owned by this
    // user (#8068), as the committed files are read: a host's decision reads it twice at every ask.
    // Only the plane's own repository is read in this process (#8635); git is held to it below.
    if let Some(head) = crate::worktree::git::head::open_own(root) {
        return Tip::Commit(head.commit().to_hex().to_string());
    }
    // Held to the repository purlis found, as [`crate::enforcement::committed_files`] reads it.
    let Ok(held) = crate::enforcement::held_repository(root) else {
        return Tip::Unread;
    };
    // No `.git` at or above the plane: git is not asked, so it never finds one put there since
    // (#8761).
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("git");
    // Only where the plane's folder is there: one that is gone is unread, as git's answer was.
    if held.is_none() {
        return if crate::enforcement::folder_is_there(root) {
            Tip::None
        } else {
            Tip::Unread
        };
    }
    let git_dir = held
        .as_ref()
        .map(|(_, git_dir)| format!("--git-dir={}", git_dir.display()));
    let mut args: Vec<&str> = git_dir.iter().map(String::as_str).collect();
    args.extend(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]);
    let run = crate::worktree::git::run_as_written(root, &args, GIT_WAIT);
    match run {
        Ok(run) if run.ok() => Tip::Commit(run.out.trim().to_owned()),
        // "No commit" only where the git directory's own files say so (#8634): a configuration
        // git believes first makes it say the same of a branch with commits.
        Ok(run)
            if run.code == Some(1)
                && run.err.trim().is_empty()
                && crate::enforcement::unborn_as_written(held.as_ref()) =>
        {
            Tip::None
        }
        // A folder that is no repository (a plane never put under git, a test's) has no commit,
        // as [`crate::enforcement::committed_files`] reads it. A `.git` that is there but does
        // not read stays unread.
        Ok(run)
            if run.code == Some(128)
                && run.err.contains("not a git repository")
                && held.is_none() =>
        {
            Tip::None
        }
        _ => Tip::Unread,
    }
}

/// A test's seam between the reads of `HEAD`.
#[cfg(test)]
pub(super) mod seam {
    use std::cell::RefCell;

    type Hook = Box<dyn FnMut()>;

    thread_local! {
        static BETWEEN: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Runs `hook` after each read of the files at `HEAD`, before the check that it did not move.
    pub fn set(hook: Option<Hook>) {
        BETWEEN.with(|b| *b.borrow_mut() = hook);
    }

    pub fn between_reads() {
        BETWEEN.with(|b| {
            if let Some(hook) = b.borrow_mut().as_mut() {
                hook();
            }
        });
    }
}

/// The folders of `<parent>/` at the commit `sha`, as git wrote them: not the working tree's,
/// which an uncommitted edit changes. `None` where git did not answer, so a version with empty
/// lists is never judged or sealed.
fn folders_at(root: &Path, sha: &str, parent: &str) -> Option<Vec<String>> {
    folders_in_process(root, sha, parent).or_else(|| folders_by_git(root, sha, parent))
}

/// [`folders_at`], as `git ls-tree` lists them.
fn folders_by_git(root: &Path, sha: &str, parent: &str) -> Option<Vec<String>> {
    let tree = format!("{parent}/");
    // Held to the plane's own repository, as checked when found (#8761).
    let (top, git_dir) = crate::enforcement::held_repository(root).ok()??;
    let git_dir = format!("--git-dir={}", git_dir.display());
    let work_tree = format!("--work-tree={}", top.display());
    let run = crate::worktree::git::run_as_written(
        root,
        &[
            &git_dir,
            &work_tree,
            "ls-tree",
            "-d",
            "--name-only",
            sha,
            &tree,
        ],
        GIT_WAIT,
    )
    .ok()?;
    if !run.ok() {
        return None;
    }
    let mut names: Vec<String> = run
        .out
        .lines()
        .filter_map(|line| line.strip_prefix(tree.as_str()))
        .filter(|name| !name.starts_with('.') && !name.contains('/'))
        .map(str::to_owned)
        .collect();
    names.sort();
    Some(names)
}

/// **[`folders_at`], read in this process** where the plane's own repository opens as git would
/// read it ([`crate::worktree::git::head::open_own`], #8068) and `HEAD` is still `sha`, as
/// [`head_commit`] and the committed files are read: a decision read `HEAD` twice by running
/// `git ls-tree`, most of a commit claim's time. The folders are `parent`'s tree entries that
/// are trees or gitlinks (a submodule, mode 160000), as `ls-tree -d` lists both. None where git
/// is to answer: a repository read elsewhere, a `HEAD` that moved, a `parent` that is no tree,
/// one that does not read, and a name git would quote rather than write out (`core.quotePath`),
/// which its listing then leaves out.
fn folders_in_process(root: &Path, sha: &str, parent: &str) -> Option<Vec<String>> {
    use gix::bstr::ByteSlice;
    let head = crate::worktree::git::head::open_own(root)?;
    if head.commit().to_hex().to_string().as_str() != sha {
        return None;
    }
    let at = head.path_of(&root.join(parent))?;
    let tree = match head.entry(&at)? {
        None => return Some(Vec::new()),
        Some(entry) if entry.mode().is_tree() => head.repo().find_tree(entry.object_id()).ok()?,
        Some(_) => return None,
    };
    let mut names = Vec::new();
    for entry in tree.iter() {
        let entry = entry.ok()?;
        if !entry.mode().is_tree() && !entry.mode().is_commit() {
            continue;
        }
        let name = entry.filename();
        if name
            .iter()
            .any(|b| *b < 0x20 || *b >= 0x7f || *b == b'"' || *b == b'\\')
        {
            return None;
        }
        let name = name.to_str().ok()?;
        if !name.starts_with('.') {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Some(names)
}

// ---- the world a side decides over ------------------------------------------------------------

/// The set type each kind of resource can be a member of.
fn set_type(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Host" => "HostSet",
        "Branch" => "BranchSet",
        "Path" => "PathSet",
        "Skill" => "SkillSet",
        "Tool" => "ToolSet",
        "Persona" => "PersonaSet",
        _ => return None,
    })
}

/// Whether the set member `member` names the `kind` resource `id`: a branch by its id or its name,
/// anything else by its id. (A path's sets are read by [`resolver::resolve`], with its folders.)
fn names(kind: &str, member: &str, id: &str) -> bool {
    match kind {
        "Branch" => id == member || id.rsplit('#').next() == Some(member),
        _ => id == member,
    }
}

/// The plane's layout this version holds, for [`resolver::resolve`]: the root and the workspaces
/// at `HEAD`. A version records no clones, so a path is in a `Repo` here only as a branch folder
/// of `.worktrees/<repo>`.
fn layout_of(version: &Version, root: &Path) -> Option<resolver::Layout> {
    Some(resolver::Layout {
        root: root.to_str()?.to_owned(),
        workspaces: version.workspaces.clone(),
        clones: Vec::new(),
    })
}

/// **A `Path` request's resource as the one resolver spells it** (a relative one is the plane's
/// root's), or none where it cannot be read: the side is then undecidable, a deny.
fn resolved_path(
    loaded: &levels::Loaded,
    version: &Version,
    root: &Path,
    id: &str,
) -> Option<resolver::Resolved> {
    let layout = layout_of(version, root)?;
    let absolute = if id.starts_with('/') {
        id.to_owned()
    } else {
        format!("{}/{id}", layout.root.trim_end_matches('/'))
    };
    resolver::resolve(&layout, &loaded.sets, &absolute)
}

/// **The world one side decides over**: the request's resource, in the named sets *this side's*
/// policy holds it in, with the attributes *this side's* version read at `HEAD` (spec §3.2): a
/// Vault's tags and Persona from the committed `vaults.json`, a Path's owning workspace. Nothing a
/// working file says reaches it. `Err` where the world does not fit the schema: an empty world
/// would stop every set-scoped forbid matching, so the side is refused instead ([`undecidable`]).
fn world_of(
    loaded: &levels::Loaded,
    version: &Version,
    root: &Path,
    request: &Request<'_>,
) -> Result<World, ()> {
    let (kind, id) = request.resource;
    let id = if kind == "Host" {
        crate::sandbox::hosts::Host::parse(id).map_or_else(|_| id.to_owned(), |h| h.to_string())
    } else {
        id.to_owned()
    };
    let mut parents: Vec<serde_json::Value> = Vec::new();
    // A path's world is the resolver's: its folders, workspace, repo, branch folder and sets,
    // the one the sandbox compile reads too.
    let mut entity = match kind {
        "Path" => resolved_path(loaded, version, root, &id)
            .ok_or(())?
            .entity_json(),
        _ => {
            if let Some(set) = set_type(kind) {
                for (name, members) in &loaded.sets {
                    if members.iter().any(|member| names(kind, member, &id)) {
                        parents.push(serde_json::json!({"type": set, "id": name}));
                    }
                }
            }
            serde_json::json!({"uid": {"type": kind, "id": id}, "attrs": {}})
        }
    };
    if kind == "Vault" {
        let (tags, persona) = vault_in(version, &id);
        entity["tags"] = tags;
        if let Some(persona) = persona {
            parents.push(serde_json::json!({"type": "Persona", "id": persona}));
        }
    }
    if kind != "Path" {
        entity["parents"] = parents.into();
    }
    let mut entities = vec![entity];
    // The asking chat, in its workspace and persona, where the host knows both: a rule that reads
    // `principal.workspace` or `principal.persona` finds them, and a `dispatch.locked` pair names
    // a chat that is there. A chat that has no workspace or no persona cannot fit the schema,
    // which asks for both, so it is left out and such a rule errs, which is a deny.
    if let (Some(workspace), Some(persona)) = (request.of.workspace, request.of.persona) {
        entities.push(serde_json::json!({
            "uid": {"type": "Chat", "id": request.chat},
            "attrs": {
                "workspace": {"__entity": {"type": "Workspace", "id": workspace}},
                "persona": {"__entity": {"type": "Persona", "id": persona}},
            },
            "parents": [
                {"type": "Workspace", "id": workspace},
                {"type": "Persona", "id": persona},
                {"type": "Plane", "id": "plane"},
            ],
        }));
    }
    World::from_json(serde_json::Value::Array(entities)).map_err(|_| ())
}

/// **What a side that cannot be judged decides** (spec §9.4): the deny state's refusal, for a
/// `start` too. A start is judged under the shipped strict policy only where nothing at all was
/// verified ([`judge`]); a side that is there and cannot be read never lets it through.
fn undecidable(request: &Request<'_>, what: &str) -> Decision {
    super::deny_state::unreadable(request.action, what)
}

/// Whether the start `request` runs where the harness has known gaps, or does not say.
fn has_gaps(request: &Request<'_>) -> bool {
    request.action == "start"
        && request
            .context
            .get("gaps")
            .and_then(|g| g.as_array())
            .is_none_or(|gaps| !gaps.is_empty())
}

/// Whether the start `request` runs with the sandbox off.
fn sandbox_is_off(request: &Request<'_>) -> bool {
    request.action == "start"
        && request.context.get("sandbox").and_then(|s| s.as_str()) == Some("off")
}

/// A vault's tags (its string fields but its config) and its Persona, from the version's shared
/// registry. A vault it does not list has none.
fn vault_in(version: &Version, name: &str) -> (serde_json::Value, Option<String>) {
    let entry = version
        .vaults
        .as_deref()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|doc| doc.get("vaults")?.get(name).cloned());
    let Some(serde_json::Value::Object(entry)) = entry else {
        return (serde_json::json!({}), None);
    };
    let tags: serde_json::Map<String, serde_json::Value> = entry
        .iter()
        .filter(|(key, value)| *key != "config" && value.is_string())
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let persona = entry
        .get("persona")
        .and_then(|p| p.as_str())
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    (tags.into(), persona)
}

// ---- the two evaluations ----------------------------------------------------------------------

/// The accepted copy the store holds, if any: `Err` where it does not read, which counts as the
/// strictest policy there is, never as none.
pub(super) fn accepted_in(entries: &[answers::Entry]) -> Result<Option<Version>, ()> {
    entries
        .iter()
        .find(|e| e.kind == answers::ACCEPTED)
        .map(|e| parse(&e.text))
        .transpose()
}

/// Every version of the accepted floor the store holds; `Err` for one that does not read.
pub(super) fn floor_in(entries: &[answers::Entry]) -> Vec<Result<Version, ()>> {
    entries
        .iter()
        .filter(|e| e.kind == answers::FLOOR)
        .map(|e| parse(&e.text))
        .collect()
}

/// What a held version loads as: its own files over the workspaces and personas of the plane now
/// and of that version, so a table naming one deleted or renamed since still reads, whatever the
/// working tree holds (spec §4.7: a side is never looser for an edit not yet committed).
pub(super) fn loaded_for(sources: &Sources<'_>, version: &Version) -> levels::Loaded {
    let mut workspaces: Vec<&str> = sources.workspaces.to_vec();
    workspaces.extend(version.workspaces.iter().map(String::as_str));
    let mut personas: Vec<&str> = sources.personas.to_vec();
    personas.extend(version.personas.iter().map(String::as_str));
    let held = Sources {
        root: sources.root,
        workspaces: &workspaces,
        personas: &personas,
        organisation: sources.organisation,
        accepted: None,
    };
    levels::load_held(&held, &version.held())
}

/// One loaded policy decided over its version's world, held to the floor where there is one.
fn decided(
    loaded: &levels::Loaded,
    version: &Version,
    root: &Path,
    request: &Request<'_>,
    floor: Option<&Resolved>,
) -> Decision {
    // A path is asked about as the resolver spells it, so the world's entity is the one asked.
    let (spelling, spelt);
    let request = match request.resource {
        ("Path", id) => match resolved_path(loaded, version, root, id) {
            Some(resolved) => {
                spelling = resolved.path;
                spelt = Request {
                    resource: ("Path", &spelling),
                    ..request.clone()
                };
                &spelt
            }
            None => {
                return held(
                    undecidable(request, "the path is not one the plane's layout can read"),
                    floor,
                );
            }
        },
        _ => request,
    };
    let decision = match world_of(loaded, version, root, request) {
        Ok(world) => decide(loaded, request, &world),
        Err(()) => undecidable(request, "a policy version's world does not fit the schema"),
    };
    held(decision, floor)
}

/// Each side is held to the floor before the stricter is chosen, so a mode that lifts a deny on
/// one side cannot beat the ask another side stands on.
fn held(decision: Decision, floor: Option<&Resolved>) -> Decision {
    match floor {
        Some(floor) => decision.held_to(floor),
        None => decision,
    }
}

/// One side's decision: `version` judged by its own policy and its own world.
pub(super) fn side(
    sources: &Sources<'_>,
    version: &Version,
    root: &Path,
    request: &Request<'_>,
    floor: Option<&Resolved>,
) -> Decision {
    if !version.reads() {
        return unread(request, floor);
    }
    decided(&loaded_for(sources, version), version, root, request, floor)
}

/// The shipped strict policy's decision.
fn undecidable_strict(request: &Request<'_>) -> Decision {
    let strict = levels::Loaded::shipped_strict();
    let empty = World::from_json(serde_json::json!([])).expect("an empty world fits any schema");
    decide(&strict, request, &empty)
}

/// A side that does not read: the deny state's refusal.
fn unread(request: &Request<'_>, floor: Option<&Resolved>) -> Decision {
    held(
        undecidable(request, "a sealed answer of this project does not read"),
        floor,
    )
}

/// The narrower of two `@keep` scopes.
pub(super) fn narrower_keep(a: Option<String>, b: Option<String>) -> Option<String> {
    let at = |w: &String| KEEPS.iter().position(|k| k == w).unwrap_or(0);
    match (a, b) {
        (Some(a), Some(b)) => Some(if at(&a) <= at(&b) { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// The stricter of two `@timed` scopes: `off`, then the shorter.
pub(super) fn stricter_timed(a: Option<String>, b: Option<String>) -> Option<String> {
    let rank = |w: &String| match TIMEDS.iter().position(|t| t == w).unwrap_or(0) {
        2 => 0,
        0 => 1,
        _ => 2,
    };
    match (a, b) {
        (Some(a), Some(b)) => Some(if rank(&a) <= rank(&b) { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// **The stricter of the decisions** (deny over ask over allow, by what is enforced): the first of
/// the strictest, so the project's own side names the rules where it ties. The grant scopes it
/// offers are the narrowest any side that decided as strictly gives.
fn stricter(decisions: Vec<Decision>) -> Decision {
    let top = decisions
        .iter()
        .map(|d| d.after_mode)
        .max()
        .expect("a side to decide");
    let mut keep = None;
    let mut timed = None;
    let mut chosen: Option<Decision> = None;
    // Where the top is an ask, every side that asks as strictly stands on its own rules, and a
    // grant must cover each of them: the first side names the decision, the others' deciding
    // asks join it (M75-20 review round 2, F1).
    let mut also: Vec<super::decide::Deciding> = Vec::new();
    for decision in decisions.into_iter().filter(|d| d.after_mode == top) {
        keep = narrower_keep(keep, decision.keep.clone());
        timed = stricter_timed(timed, decision.timed.clone());
        match chosen.as_ref() {
            None => chosen = Some(decision),
            Some(first) if top == super::decide::Outcome::Ask => {
                also.extend(
                    decision
                        .deciding
                        .into_iter()
                        .filter(|rule| !first.deciding.iter().any(|one| one.id == rule.id)),
                );
            }
            Some(_) => {}
        }
    }
    let mut chosen = chosen.expect("a side that decided at the top");
    for rule in also {
        if !chosen.deciding.iter().any(|one| one.id == rule.id) {
            chosen.deciding.push(rule);
        }
    }
    chosen.keep = keep;
    chosen.timed = timed;
    chosen
}

/// **One decision by the policy in force, with what the app saw sealed on the way** ([`judge`],
/// then [`seal`]): what the session host asks for every request of a chat.
pub fn in_force(
    root: &Path,
    sources: &Sources<'_>,
    standing: &Standing,
    request: &Request<'_>,
    floor: Option<&Resolved>,
) -> (Decision, Vec<super::grants::Ended>) {
    let (decision, seen) = judge(root, sources, standing, request, floor);
    if let Some(seen) = seen {
        seal(root, &seen);
    }
    let retired = retire_lost_grants(root, sources, standing, floor);
    (decision, retired)
}

/// **Takes out of the store every grant whose rule is in no side in force** (M75-20, spec §8.7: a
/// grant is lost when its rule is removed). The sides are the ones a decision is judged by: the
/// project as committed now, the accepted copy and every floor version, so a rule one of them
/// still holds still decides, and its grants stay. A rule written again after every side lost it
/// then finds no grant to revive. Only a store that holds is touched, and only where it holds a
/// grant (so a plane with none pays nothing); a side that does not read stops it, since a rule
/// it holds cannot be told from one it lost. Best effort: a store that cannot be written changes
/// nothing, and the grant then serves only where its rule still decides.
///
/// A shipped rule that no side holds still decides where `floor` enforces its family (the merge
/// hold where every side has it off, [`super::decide::for_chat`]), so its grants stay (review round
/// 3, N5).
///
/// **A timed grant that was lost is not taken out here but handed back** (its `Ended`, `how`
/// [`super::grants::Ending::RuleRemoved`]): its end is one line in the Journal, which only the
/// app writes, and the line is written before the entry goes so that a failed write loses
/// neither. Until the caller ends it the grant serves nothing, as its rule decides nothing.
#[must_use = "a lost timed grant is ended with its Journal line by the caller"]
pub fn retire_lost_grants(
    root: &Path,
    sources: &Sources<'_>,
    standing: &Standing,
    floor: Option<&Resolved>,
) -> Vec<super::grants::Ended> {
    if !matches!(standing.state, State::Holds)
        || !standing.entries.iter().any(|e| e.kind == answers::GRANT)
    {
        return Vec::new();
    }
    let mut known = BTreeSet::new();
    for side in decided_sides(sources, standing) {
        match side {
            LimitSide::Read(loaded) => known.extend(loaded.policy.rules()),
            LimitSide::Unread => return Vec::new(),
        }
    }
    if let Some(floor) = floor {
        known.extend(shipped_rules_held_by(floor));
    }
    let gone = super::grants::lost(&standing.entries, &known);
    if gone.is_empty() {
        return Vec::new();
    }
    let timed: Vec<super::grants::Ended> = gone
        .iter()
        .filter_map(|entry| super::grants::Ended::of(entry, super::grants::Ending::RuleRemoved))
        .collect();
    let taken = answers::commit(root, |draft| {
        for entry in gone
            .iter()
            .filter(|entry| !timed.iter().any(|one| one.entry == **entry))
        {
            draft.remove_narrowing(answers::GRANT, &entry.text);
        }
    });
    if let Err(why) = taken {
        tracing::debug!("purlis: a grant of a removed rule was not taken out ({why})");
    }
    timed
}

/// **The shipped default's rules that a `floor` keeps in force** whatever the project says: those
/// that name an action of a family the floor enforces.
fn shipped_rules_held_by(floor: &Resolved) -> Vec<String> {
    static SHIPPED: OnceLock<levels::Loaded> = OnceLock::new();
    let shipped = SHIPPED.get_or_init(levels::Loaded::shipped_strict);
    shipped
        .policy
        .rules()
        .into_iter()
        .filter(|id| {
            shipped.policy.rule(id).is_some_and(|rule| {
                rule.actions().iter().any(|action| {
                    super::family_of(action)
                        .is_some_and(|family| super::decide::floor_enforces(floor, family))
                })
            })
        })
        .collect()
}

/// **One decision by the policy in force, and the version the app saw that it should seal**
/// ([`seal`]): the project as committed now and the local file, the accepted copy (the shipped
/// default until there is one), and every version of the accepted floor, the stricter winning.
pub fn judge(
    root: &Path,
    sources: &Sources<'_>,
    standing: &Standing,
    request: &Request<'_>,
    floor: Option<&Resolved>,
) -> (Decision, Option<Seen>) {
    // HEAD is read once, and the current side is built from that one read.
    judge_at(
        root,
        sources,
        standing,
        request,
        floor,
        Version::at_head(root),
    )
}

/// **[`judge`] with the current side read from `head`**, which the caller chose: what `policy why
/// --policy <branch>` asks, and nothing else. Nothing is sealed here either: [`in_force`] does it.
pub fn judge_at(
    root: &Path,
    sources: &Sources<'_>,
    standing: &Standing,
    request: &Request<'_>,
    floor: Option<&Resolved>,
    head: Head,
) -> (Decision, Option<Seen>) {
    let none = Version::default();
    let (here, current, first) = match head {
        Head::Read(version) => {
            let loaded = loaded_for(sources, &version);
            let first = decided(&loaded, &version, root, request, floor);
            (Some(version), loaded, first)
        }
        // No commit at all: the working files are all there is.
        Head::NoCommit => {
            let loaded = levels::load(sources);
            let first = decided(&loaded, &none, root, request, floor);
            (None, loaded, first)
        }
        // A commit that was not read stably: the current side cannot be judged, and a world
        // without the workspaces and vaults must not stand in for it.
        Head::Unread => (
            None,
            levels::load(sources),
            held(
                undecidable(request, "the project's last commit could not be read"),
                floor,
            ),
        ),
    };
    let mut decisions = vec![first];

    // What the store verified: the answers that count, or, where a commit went past the cap, the
    // ones it held, which still judge a start.
    let denied = standing.is_deny();
    let entries: &[answers::Entry] = if denied {
        &standing.kept
    } else {
        &standing.entries
    };
    // Nothing verified (a deny state of any other cause): a start, which the deny state does not
    // refuse, is judged by the shipped strict policy, and is refused where the harness has known
    // gaps (the caller counts a gap of every family, enforced or not) or the sandbox is off, since
    // no accepted copy can say either is fine. The chat that does start runs under the deny-state
    // sandbox ([`crate::sandbox::for_start_in_deny_state`]), whatever its own level.
    // A deny state only the person's keyring can cause is no reason to refuse: a chat cannot reach
    // it, so such a plane is judged as one with no store (#7305 round 5).
    let verified = !standing.is_unverified_by_a_reachable_cause();
    if !verified {
        decisions.push(held(undecidable_strict(request), floor));
        if has_gaps(request) || sandbox_is_off(request) {
            decisions.push(held(
                undecidable(
                    request,
                    "no sealed answer can say a known gap, or no sandbox, is accepted",
                ),
                floor,
            ));
        }
    }
    let accepted = accepted_in(entries);
    if verified {
        match &accepted {
            Ok(version) => decisions.push(side(
                sources,
                version.as_ref().unwrap_or(&none),
                root,
                request,
                floor,
            )),
            Err(()) => decisions.push(unread(request, floor)),
        }
    }
    // Every version the floor holds decides, the one `HEAD` holds too: no version is skipped for
    // being equal to a read, only a repeat of one already judged.
    let mut seen: Vec<Version> = Vec::new();
    for held in floor_in(entries) {
        match held {
            Ok(version) if seen.contains(&version) => {}
            Ok(version) => {
                decisions.push(side(sources, &version, root, request, floor));
                seen.push(version);
            }
            Err(()) => decisions.push(unread(request, floor)),
        }
    }

    // A local file that does not tighten is no part of what is sealed: it cannot change a decision,
    // and an edit of it (a comment, say) must not make a version or burn a slot of the cap.
    let local_tightens = !current.tightenings.is_empty();
    let to_seal = here
        .map(|version| {
            if local_tightens {
                version
            } else {
                version.committed()
            }
            .pinned()
        })
        .filter(|version| {
            sealable(standing)
                && current.sandbox_at_least.is_none()
                && is_new(version, &standing.entries, &accepted, local_tightens)
        });
    (
        stricter(decisions),
        to_seal.map(|version| Seen {
            version,
            local_tightens,
        }),
    )
}

/// **The shipped rules an earlier purlis shipped, that this one no longer does, which the project
/// now holds a rule of the same `@id` for** (spec §7.8, Q316.10): the project's replacement stays
/// as a plain rule of its own, and the window says so. Found in the shipped defaults the accepted
/// copy and the floor were judged under.
pub fn orphaned_replacements(sources: &Sources<'_>, standing: &Standing) -> Vec<String> {
    let entries: &[answers::Entry] = if standing.is_deny() {
        &standing.kept
    } else {
        &standing.entries
    };
    let shipped_now = super::shipped_ids(super::DEFAULT);
    let held = accepted_in(entries)
        .ok()
        .flatten()
        .into_iter()
        .chain(floor_in(entries).into_iter().flatten());
    // The ids an earlier default shipped and this one does not: most planes have none, and then
    // the project is not loaded at all.
    let mut dropped = BTreeSet::new();
    for version in held {
        let Some(text) = version.shipped.as_deref() else {
            continue;
        };
        dropped.extend(
            super::shipped_ids(text)
                .into_iter()
                .filter(|id| !shipped_now.contains(id)),
        );
    }
    if dropped.is_empty() {
        return Vec::new();
    }
    let loaded = levels::load(sources);
    let found: BTreeSet<String> = dropped
        .into_iter()
        .filter(|id| {
            loaded
                .policy
                .rule(id)
                .is_some_and(|rule| rule.file != super::File::shipped_default().name)
        })
        .collect();
    found.into_iter().collect()
}

/// One side that holds a limit: a version's own policy, or one that did not read.
pub(super) enum LimitSide {
    Read(Box<levels::Loaded>),
    Unread,
}

/// Every side that holds a limit, as [`judge`] counts its sides: the project as committed now and
/// the local file, the accepted copy (the shipped policy until there is one, or where no answer
/// verifies), and every version of the accepted floor. In the deny state past the cap the entries
/// the store kept stand in for the ones it verified, as in [`judge`]. A side that does not read is
/// [`LimitSide::Unread`], never silent.
fn limit_sides(sources: &Sources<'_>, standing: &Standing) -> Vec<LimitSide> {
    let mut sides = vec![LimitSide::Read(Box::new(levels::load(sources)))];
    sides.extend(held_sides(sources, standing));
    sides
}

/// The sides a decision reads, as [`limit_sides`] counts them, but with the current one read as
/// [`judge`] reads it: the project at the one `HEAD` read ([`Version::at_head`]), never the
/// working tree's own reading (review round 2, F8). A `HEAD` that was not read stably is an
/// unread side, so nothing is purged on a guess.
pub(super) fn decided_sides(sources: &Sources<'_>, standing: &Standing) -> Vec<LimitSide> {
    let first = match Version::at_head(sources.root) {
        Head::Read(version) => LimitSide::Read(Box::new(loaded_for(sources, &version))),
        Head::NoCommit => LimitSide::Read(Box::new(levels::load(sources))),
        Head::Unread => LimitSide::Unread,
    };
    let mut sides = vec![first];
    sides.extend(held_sides(sources, standing));
    sides
}

/// **What one side's sandbox rules hold, as places** (M75-23): what its `read` and `write`
/// permits let through and what its forbids hold, each resolved against the plane's layout and
/// the side's own named sets ([`super::sandbox_rules::ActionRules::allowed`] and `forbidden`).
/// Compared by what the terms resolve to, never by their text: a `PathSet`, `Repo::` or `Branch::`
/// term keeps its text while its reach changes.
pub(super) struct SidePlaces {
    pub read: ActionPlaces,
    pub write: ActionPlaces,
}

/// One action's places for one side.
pub(super) struct ActionPlaces {
    pub permits: Vec<super::sandbox_rules::Reach>,
    pub forbids: Vec<super::sandbox_rules::Reach>,
}

impl ActionPlaces {
    /// What a side that cannot be compiled stands for: it allows nothing and forbids everything,
    /// so the policy reading later is never a tightening that was missed.
    fn closed() -> Self {
        Self {
            permits: Vec::new(),
            forbids: vec![super::sandbox_rules::Reach::Everything],
        }
    }
}

/// **The places every side in force holds for `chat`** (M75-23): each side as [`judge`] reads it
/// ([`decided_sides`]), compiled ([`super::sandbox_rules::compile`]) and resolved over `layout`.
/// **Fails closed:** a side that does not read, and one the compile refuses, stand for no permit
/// and every forbid. A rule that errs makes its action forbid everything
/// ([`super::sandbox_rules::ActionRules::forbidden`]). The places live in memory only and hold
/// paths, so they are never recorded.
pub(super) fn compiled_places(
    sides: &[LimitSide],
    layout: &super::resolver::Layout,
    chat: &super::sandbox_rules::Chat<'_>,
) -> Vec<SidePlaces> {
    sides
        .iter()
        .map(|side| {
            let compiled = match side {
                LimitSide::Read(loaded) => super::sandbox_rules::compile(&loaded.policy, chat)
                    .ok()
                    .map(|compiled| (compiled, &loaded.sets)),
                LimitSide::Unread => None,
            };
            match compiled {
                Some((compiled, sets)) => {
                    let of = |rules: &super::sandbox_rules::ActionRules| ActionPlaces {
                        permits: rules.allowed(layout, sets),
                        forbids: rules.forbidden(layout, sets),
                    };
                    SidePlaces {
                        read: of(&compiled.read),
                        write: of(&compiled.write),
                    }
                }
                None => SidePlaces {
                    read: ActionPlaces::closed(),
                    write: ActionPlaces::closed(),
                },
            }
        })
        .collect()
}

/// The accepted copy and every floor version, as sides.
fn held_sides(sources: &Sources<'_>, standing: &Standing) -> Vec<LimitSide> {
    let entries: &[answers::Entry] = if standing.is_deny() {
        &standing.kept
    } else {
        &standing.entries
    };
    let none = Version::default();
    let mut sides = Vec::new();
    if standing.is_unverified_by_a_reachable_cause() {
        sides.push(LimitSide::Read(Box::new(loaded_for(sources, &none))));
    } else {
        sides.push(match accepted_in(entries) {
            Ok(Some(version)) if !version.reads() => LimitSide::Unread,
            Ok(version) => LimitSide::Read(Box::new(loaded_for(
                sources,
                version.as_ref().unwrap_or(&none),
            ))),
            Err(()) => LimitSide::Unread,
        });
    }
    sides.extend(floor_in(entries).into_iter().map(|held| match held {
        Ok(version) if !version.reads() => LimitSide::Unread,
        Ok(version) => LimitSide::Read(Box::new(loaded_for(sources, &version))),
        Err(()) => LimitSide::Unread,
    }));
    sides
}

/// What one side says for `spec`: its Organisation's number and its own, as committed and in the
/// local file, the stricter, the shipped value where it is silent. A side that does not read says
/// the strictest number there is.
fn side_limit(side: &LimitSide, spec: &super::limits::Spec) -> Option<i64> {
    match side {
        LimitSide::Read(loaded) => super::limits::in_force(
            spec,
            loaded.organisation_limits.get(&spec.key).copied(),
            // Your own file is a side only where it says a number: its silence is no shipped
            // value to hold the project's raise down.
            [loaded.project_limits.get(&spec.key).copied()]
                .into_iter()
                .chain(loaded.local_limits.get(&spec.key).copied().map(Some)),
        ),
        LimitSide::Unread => Some(super::limits::strictest(spec)),
    }
}

/// **The value in force for the limit `key`** (spec §5.1; slice 12): the stricter, in the key's
/// declared direction, of the Organisation's number, the project as committed now, the local
/// file, the accepted copy (the shipped value until there is one) and every version of the
/// accepted floor. A raised cap or a lowered retention therefore waits for the press, and moving
/// `HEAD` back drops no tightening. A version that does not read says the strictest number there
/// is. `None` is no cap, or a key the limits table doesn't name.
pub fn limit(sources: &Sources<'_>, standing: &Standing, key: &str) -> Option<i64> {
    let spec = super::limits::spec(key)?;
    let numbers: Vec<Option<i64>> = limit_sides(sources, standing)
        .iter()
        .map(|side| side_limit(side, spec))
        .collect();
    super::limits::in_force(spec, None, numbers)
}

/// **What `used` does against the cap `key`** for `chat`, side by side: each side (as [`limit`]
/// counts them) with its own `limits` mode and its own number, the strictest verdict standing. A
/// committed `[policy] limits = "log"` or `"off"` therefore loosens nothing until it is accepted,
/// and a side that does not read refuses. A key the limits table doesn't name is never met.
pub fn limit_verdict(
    sources: &Sources<'_>,
    standing: &Standing,
    chat: levels::Chat<'_>,
    key: &str,
    used: i64,
) -> super::limits::Verdict {
    use super::limits::Verdict;
    let Some(spec) = super::limits::spec(key) else {
        return Verdict::Within;
    };
    limit_sides(sources, standing)
        .iter()
        .map(|side| match side {
            LimitSide::Read(loaded) => super::limits::verdict(
                loaded.mode_for("limits", chat),
                side_limit(side, spec),
                used,
            ),
            LimitSide::Unread => Verdict::Refuse,
        })
        .fold(Verdict::Within, Verdict::stricter)
}

/// **A version the app saw, to seal** ([`seal`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// The project as committed now and the local file.
    pub version: Version,
    /// Whether the local file tightens something in it.
    local_tightens: bool,
}

/// Whether the plane's answers are in a state that takes a floor: a fresh install or a store that
/// holds. Never one in the deny state, which refuses every write, nor a process that cannot seal.
fn sealable(standing: &Standing) -> bool {
    matches!(standing.state, State::Fresh | State::Holds)
}

/// Whether `version` is one to add to the floor: not the accepted copy nor one held already, and
/// either a committed version none holds, or the local file tightens.
fn is_new(
    version: &Version,
    entries: &[answers::Entry],
    accepted: &Result<Option<Version>, ()>,
    local_tightens: bool,
) -> bool {
    let base = accepted
        .as_ref()
        .ok()
        .cloned()
        .flatten()
        .unwrap_or_default();
    let floor: Vec<Version> = floor_in(entries).into_iter().flatten().collect();
    if floor.contains(version) || *version == base {
        return false;
    }
    let committed = version.committed();
    let committed_is_new =
        committed != base.committed() && !floor.iter().any(|v| v.committed() == committed);
    committed_is_new || local_tightens
}

/// **The accepted floor's cap**: `trust.accepted-floor-max-versions`'s shipped value, from the
/// limits key table, until slice 12 reads the limit from the policy.
pub fn cap() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        let doc = super::LIMITS
            .parse::<toml_edit::DocumentMut>()
            .expect("the limits key table is TOML");
        doc["limit"]
            .as_array_of_tables()
            .into_iter()
            .flat_map(|tables| tables.iter())
            .find(|t| {
                t.get("key").and_then(|k| k.as_str()) == Some("trust.accepted-floor-max-versions")
            })
            .and_then(|t| t.get("shipped")?.as_integer())
            .and_then(|n| usize::try_from(n).ok())
            .expect("the cap has a shipped value")
    })
}

/// How many committed versions the floor holds, **not** counting the accepted copy's own nor the
/// local file's sealed tightenings (review round 8), which [`seal`] bounds apart.
fn counted(entries: &[answers::Entry], accepted: &Result<Option<Version>, ()>) -> BTreeSet<String> {
    let base = accepted
        .as_ref()
        .ok()
        .cloned()
        .flatten()
        .unwrap_or_default();
    floor_in(entries)
        .into_iter()
        .flatten()
        .map(|v| v.committed())
        .filter(|v| *v != base.committed())
        .map(|v| serde_json::to_string(&v).expect("a version is JSON"))
        .collect()
}

/// **Seals a version the app saw into the accepted floor**, with no press, since it only narrows;
/// or, where it would be one committed version past the cap, records that instead, which is the
/// deny state until the person's press. Best effort: a store that cannot be written (no keyring,
/// not the app) changes nothing, and what was seen is judged all the same.
pub fn seal(root: &Path, seen: &Seen) {
    // What the store holds now, read again: the caller's standing may be older, or no read of the
    // store at all (a `start` is judged with none).
    let standing = &answers::standing(root);
    let version = &seen.version;
    let accepted = accepted_in(&standing.entries);
    if !sealable(standing) || !is_new(version, &standing.entries, &accepted, seen.local_tightens) {
        return;
    }
    let mut committed = counted(&standing.entries, &accepted);
    let base = accepted
        .as_ref()
        .ok()
        .cloned()
        .flatten()
        .unwrap_or_default();
    let past = {
        let own = version.committed();
        if own != base.committed() {
            committed.insert(serde_json::to_string(&own).expect("a version is JSON"));
        }
        // The local file's sealed versions are bounded too, apart from the committed ones.
        let locals = floor_in(&standing.entries)
            .into_iter()
            .flatten()
            .filter(|v| v.local.is_some())
            .count();
        committed.len() > cap() || (version.local.is_some() && locals + 1 > cap())
    };
    let text = serde_json::to_string(version).expect("a version is JSON");
    let sealed = answers::commit(root, |draft| {
        if past {
            draft.add_narrowing(
                answers::PAST_THE_CAP,
                "a commit went past the accepted floor's cap",
            );
        } else {
            draft.add_narrowing(answers::FLOOR, &text);
        }
    });
    if let Err(why) = sealed {
        tracing::debug!("purlis: a policy version was not sealed into the accepted floor ({why})");
    }
}

#[cfg(test)]
#[path = "force_tests.rs"]
pub(super) mod tests;
