// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's skills, as purlis-core asks [`purlis_skills`] for them (ADR 0063, SK-1).
//!
//! How a chat's skill set is worked out is `purlis-skills`' alone: which skills a chat gets, by
//! which [`Route`] and from which [`Origin`], and why each left-out one is left out. This module
//! hands that crate what purlis-core knows about a chat, where the chat is armed
//! ([`for_chat`]) and where a briefed chat's `SessionStart` lists its skills ([`briefed`]), and
//! it holds the `skill-studio` flag ([`studio_on`]). A harness adapter asks [`for_chat`] and
//! turns the answer into its harness's argv, env and config; the route each harness takes is its
//! declaration's fact, [`crate::harness::Harness::skills`].

use std::path::{Path, PathBuf};

/// The line format's one parser, and its `str.strip` and `str.splitlines` (#3482).
pub use purlis_skills::change::{
    BuiltInTemplates, Offer, Problem, SkillTemplate, Template, TemplateId, check,
};
pub use purlis_skills::fence;
pub use purlis_skills::{
    Argument, At, BUILT_IN_PREFIXES, Budget, Chat, Clash, Compat, DIR_IN_BUNDLE, Declared,
    Effective, Field, Finding, Fit, FromHarness, Given, Grant, HarnessSkills, Honours, LOCAL_DIR,
    LeftOut, Lint, Machine, ManualOnly, Missing, NOT_KNOWN, Narrowing, OnMachine, Origin, Outcome,
    OutsideSkill, Over, Owner, POINTER, PROJECT_DIR, Reason, Reference, Refusal, Reload, Route,
    Severity, Shared, Skill, SkillSet, SkillsChanged, Spent, Stamp, Switch, Whose, beside, compat,
    declared, grant_file, grant_of, handed_text, in_bundle, leaf_name, level_dir, level_shown,
    listing, named, named_at, persona_dir, read, scan, set_grant, share,
};
pub use purlis_skills::{
    Hidden, HiddenWhy, INDEX, Index, RESERVED_PREFIX, Router, Routing, StillOver, name_reserved,
};
pub use purlis_skills::{SkillFiles, SkillLint};

/// A skill's grading (SK-16): its fixtures, the four messages and the built-in runner.
pub use purlis_skills::grade;
/// Skill runs: the span from the moment a skill starts to the end of the turn (SK-3).
pub use purlis_skills::runs;
/// The install review's summary and a source's tree (SK-10).
pub use purlis_skills::{review, tree};
pub mod source;
pub use purlis_skills::{About, Deprecated, Lifecycle, about_of};
pub mod budget_setting;
pub use budget_setting::budget_in;
pub use purlis_skills::budget::Set as BudgetSet;

// A skill's folder, for its page's Files tab (#5183).
pub mod first_open;
pub mod folder;
pub mod grades;
pub mod graph;
pub mod history;
pub mod lifecycle;
pub mod studio;
pub mod verbs;

use crate::harness::{Harness, Kit};

pub mod levels;
mod on_machine;
pub mod persona;
pub mod router;
mod routing;

pub use routing::{
    PinnedBy, PinsHeld, PinsRefused, PinsTogether, pinners_of, pins_file, pins_refused,
    pins_written,
};
pub(crate) use routing::{pin, pinners_of_a_chat, pins_or_none, pins_together};

pub use on_machine::on_machine;
pub(crate) use on_machine::{folders, skill_dirs};

/// **The Skill studio's records in this machine's state folder**, each written by the app or the
/// session host alone and read back as its own, so a chat's sandbox denies writing each, with
/// what is below it (`sandbox::kept_by_purlis`): the records of which levels a running chat could
/// have made and the folders not accepted yet (SK-9), the drafts and the tries and grades' arms
/// (SK-9, SK-16), the grades of local copies, the grades under way and their lock, and the chats
/// grades kept (SK-16, SK-59), and the opt-in to grade after each edit and its lock (SK-58).
pub(crate) const KEPT_IN_STATE: [&str; 9] = [
    levels::DIR,
    verbs::drafts::DRAFTS_DIR,
    verbs::drafts::TRIES_DIR,
    grades::LOCAL_DIR,
    grades::kept::DIR_NAME,
    grades::underway::DIR,
    grades::underway::CLAIM,
    grades::after_edit::FILE,
    grades::after_edit::LOCK,
];

/// The variable a chat whose harness cannot load its skills is started with: the directory of
/// the built-in skills its set holds ([`SkillSet::built_in_dir`]), whose skills its `SessionStart` briefing then
/// lists ([`briefed`]). Set by the app for such a chat alone, so a harness that loads the skills
/// itself is never briefed on them twice.
pub const LISTED_ENV: &str = "PURLIS_SKILLS_DIR";

/// The variable a briefed chat is started with when its set holds the plane's skills (ADR 0099):
/// the set's folder purlis laid out for it ([`lay_out`]), and its `SessionStart` briefing then
/// lists them with the built-in ones, each by the `SKILL.md` purlis wrote for it there (SK-8), so
/// a briefed chat reads what every other route hands. Set only where the `skill-studio` flag let
/// the plane's skills into the chat's set and their folder was laid out, so a briefing never reads
/// the plane where arming did not.
pub const PLANE_LISTED_ENV: &str = "PURLIS_SKILLS_PLANE";

/// **The variable a chat whose harness loads the plane's skills from a set's folder is started
/// with** (#4510): that folder ([`lay_out`]), the one its harness's own skill tool knows them from.
/// purlis's MCP server, which the harness starts with its environment, reads it so `skill_load`
/// never sends a chat to that tool for a skill the folder does not hold: one the router hid, or
/// one made since the chat started. Set by the adapter of a harness whose own start
/// `skill_load` sends a chat to ([`crate::harness::HarnessAdapter::narrowed_start`]), where its
/// set holds plane skills.
pub const HANDED_ENV: &str = "PURLIS_SKILLS_HANDED";

/// **Whether `folder`, a set's folder its harness was handed, holds the skill `name`** of the
/// plane: the `SKILL.md` purlis wrote for it there ([`lay_out`]).
pub fn handed_in(folder: &Path, name: &str) -> bool {
    plain_name(name)
        && folder
            .join(DIR_IN_BUNDLE)
            .join(name)
            .join(purlis_skills::FILE)
            .is_file()
}

/// The plane a chat's skills come from beside the built-in ones (ADR 0099), as a chat is armed.
#[derive(Debug, Clone, Copy)]
pub struct PlaneSkills<'a> {
    /// The plane's root.
    pub plane: &'a Path,
    /// The workspace the chat works in, or `None` for a chat at the plane root.
    pub workspace: Option<&'a str>,
    /// The repo skills of the clone the chat works in, for its harness, which the host read
    /// ([`repo_skills_of_chat`]): where one has a plane skill's name and purlis builds what the
    /// harness is handed, the narrower repo copy wins and the plane's is left out (SK-6, decision
    /// 51). Empty for a chat in no clone.
    pub repo: &'a [OutsideSkill],
    /// **The skills its harness finds itself** (#5736, #5737): the person's own and its
    /// plugins', as the chat's start read them with the plugins it has. A plane skill the same as
    /// one of them is left out ([`SkillSet::without_copies_of`]), and purlis's budget never counts
    /// them ([`SkillSet::routed`]). Claude Code's limit reads them from
    /// [`crate::harness::Kit::own`], which a chat the plane's skills do not reach has too
    /// (#5842). Empty where they were not read.
    pub own: &'a [OutsideSkill],
    /// What the chat's router extension answered at its start (SK-15b), which every routing of
    /// its set applies again: `None` for a chat routed by the built-in router.
    pub routed: Option<&'a router::Routed>,
}

/// **The budget of a chat whose plane skills are `at`**: the adapter's numbers where it has none,
/// so the numbers it is routed by and the numbers it is shown are one (#4610).
pub fn budget_at(at: Option<PlaneSkills<'_>>, harness: Harness) -> Budget {
    at.map_or_else(
        || harness.skill_budget(),
        |at| budget_in(at.plane, at.workspace, harness),
    )
}

/// The skill set of a chat on `harness` armed with `kit`, asked of [`purlis_skills::skill_set`].
///
/// The built-in skills come from the bundle in `kit`, and the plane's from `kit.skills`, where
/// the `skill-studio` flag let them in.
pub fn for_chat(kit: Kit<'_>, harness: Harness) -> SkillSet {
    let built_in = kit.plugin.and_then(in_bundle);
    routed(
        built_in.as_deref(),
        kit.skills,
        kit.persona.map(|persona| persona.persona),
        harness,
    )
}

/// **The harness's own skills a chat on `harness` armed with `kit` is handed as turned off**
/// (SK-6, #2769): each of `chosen`'s, except a built-in skill's name, which is never turned off
/// (a harness that switches by the name alone would reach purlis's own), and one the harness
/// cannot leave out on its own ([`crate::harness_plugin::Adapter::skill_named_alone`]). What
/// every adapter turns into its own switch.
pub fn skills_off_for(
    kit: Kit<'_>,
    harness: Harness,
    chosen: &crate::harness_plugin::Chosen,
) -> Vec<String> {
    let built_in = built_in_names(kit.plugin.and_then(in_bundle).as_deref());
    let adapter = harness.adapter().plugins();
    chosen
        .skills_off
        .iter()
        .filter(|name| !built_in.contains(*name) && name.as_str() != INDEX)
        .filter(|name| adapter.skill_named_alone(name).is_none())
        .cloned()
        .collect()
}

/// The names of the built-in skills of the bundle installed beside this binary
/// ([`built_in_here`]): what a save of `[harness_skills]` refuses to turn off.
pub fn built_in_names_here() -> Vec<String> {
    built_in_names(built_in_here().as_deref())
}

/// The names of the built-in skills in `dir`, the bundle's `skills/` ([`in_bundle`]): none where
/// there is no bundle. The one list a switch, a save and an adapter refuse to turn off.
pub fn built_in_names(dir: Option<&Path>) -> Vec<String> {
    dir.map(|dir| read(dir).into_iter().map(|skill| skill.name).collect())
        .unwrap_or_default()
}

/// **The most characters every built-in's description may come to together** (spec #5714's Q37;
/// ADR 0102, amended 2026-11-13). Why, and how a description fits it: the house style in
/// `docs/development.md`.
pub const BUILT_IN_DESCRIPTIONS_MOST: usize = 5_000;

/// **The least of Codex's listing the built-ins leave for the plane's own skills**, in
/// characters (spec #5714's Q38; ADR 0102, amended 2026-11-13): what Codex's 8,000 keep once
/// the built-ins take their [`BUILT_IN_DESCRIPTIONS_MOST`] and their names and paths.
pub const CODEX_LEFT_FOR_THE_PLANE: usize = 2_800;

/// **The skills purlis ships**, by name: the bundle's `plugin/skills/<name>/SKILL.md`, each
/// folder named as its skill (held to that folder by a test). Compiled in, for the doctor's check
/// of a project keeping its own copy of one.
pub const SHIPPED: &[&str] = &[
    "purlis-browser",
    "purlis-change",
    "purlis-curation-action",
    "purlis-explain-repo",
    "purlis-handoff",
    "purlis-permissions",
    "purlis-persona",
    "purlis-remember",
    "purlis-repo-work",
    "purlis-report",
    "purlis-safe-remove",
    "purlis-secrets",
    verbs::drafts::STUDIO_SKILL,
    "purlis-smart-close",
    "purlis-theme",
    "purlis-tidy-memory",
    "purlis-upgrade",
    "purlis-workspace",
];

/// **What a skill that would take a name of purlis's own is refused with** (spec #3679 S12, ADR
/// 0099 as amended 2026-11-01), by the window and `purlis skill` alike.
pub const NAME_RESERVED: &str = "A name starting with purlis- belongs to purlis; pick another.";

/// **A skill of the plane with a name of purlis's own** ([`name_reserved`], spec #3679 S12): one
/// made before the prefix was reserved, or written into the plane by hand. No chat gets it, and
/// it stays on disk; Needs you lists it as a clash to rename (#3689).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithAReservedName {
    pub name: String,
    pub level: verbs::Level,
    /// Its folder, relative to the plane, `/` between the parts.
    pub folder: String,
}

/// **Every skill of the plane at `plane` with a name of purlis's own** ([`name_reserved`]), at
/// every level ([`verbs::Level::every`]), in that order.
pub fn with_a_reserved_name(plane: &Path) -> Vec<WithAReservedName> {
    let mut out = Vec::new();
    for level in verbs::Level::every(plane) {
        let Some(dir) = level.dir(plane) else {
            continue;
        };
        for skill in read(&dir) {
            if name_reserved(&skill.name) {
                out.push(WithAReservedName {
                    folder: verbs::rel(plane, skill.path.parent().unwrap_or(&skill.path)),
                    name: skill.name,
                    level: level.clone(),
                });
            }
        }
    }
    out
}

/// The folder of links a harness on [`Route::Plugin`] or [`Route::Config`] is handed the plane's
/// skills of `set` by ([`SkillSet::from_the_plane`]): the one the host laid out
/// ([`Kit::laid_out`]), where the set holds such a skill. Nothing is read or written here: an
/// adapter only turns the set into argv, env and config (ADR 0063 as amended 2026-10-20).
pub fn linked<'a>(set: &SkillSet, kit: Kit<'a>) -> Option<&'a Path> {
    if set.from_the_plane().next().is_none() && set.index().is_none() {
        return None;
    }
    kit.laid_out
}

/// **The host's part of arming a chat with the plane's skills**: the folder of links for the set
/// of a chat whose plane skills come from `at` (its plane, its workspace or none, the repo skills
/// of its clone and its router's answer), running as `persona`, with the built-in skills in
/// `built_in`, laid out under `sets`. `None` where the set holds nothing the folder holds, or the
/// folder could not be laid out (said in the log). The set is the one [`for_chat`] works out for that chat on `harness`: a plane skill
/// a narrower repo copy hides is not laid out (SK-6), nor one its router hid (SK-15b). Each skill
/// is handed as `harness` reads it ([`crate::harness::Harness::skill_frontmatter`], SK-8).
pub fn lay_out_for_chat(
    at: PlaneSkills<'_>,
    persona: Option<&str>,
    built_in: Option<&Path>,
    sets: &Path,
    harness: Harness,
) -> Option<PathBuf> {
    let set = routed(built_in, Some(at), persona, harness);
    match lay_out(&set, sets, &harness.skill_frontmatter()) {
        Ok(folder) => folder,
        Err(why) => {
            tracing::warn!(
                "purlis: this chat's skills could not be laid out under {} ({why}); it has the \
                 built-in skills alone",
                sets.display(),
            );
            None
        }
    }
}

/// The name of the plugin a set's folder is, in Claude Code: its skills are `skills:<name>`.
pub const LINKED_PLUGIN: &str = "skills";

/// **The folder of the plane's skills of `set`** ([`SkillSet::from_the_plane`]), under `sets`, laid out if it is not there yet, for a harness that reads
/// `honours`, or `None` for a set with none of them (ADR 0063 as amended 2026-10-20 and
/// 2026-10-22; ADR 0099 as amended 2026-10-26).
///
/// `<sets>/<digest>/` holds `.claude-plugin/plugin.json`, naming the plugin [`LINKED_PLUGIN`],
/// and `skills/<name>`, a folder of each skill's own ([`handout`]): the `SKILL.md` purlis writes
/// for it, never with what would widen the chat, and a link to each plain file of the skill's
/// folder. So Claude Code loads it as a plugin, opencode scans its `skills/`, and a Codex
/// briefing names its files. A skill purlis refuses is left out, and its chat's tab says why
/// ([`not_here`]). `<digest>` is a SHA-256 over every name, folder, text and entry, so the folder
/// of one set is never another's, and it is complete before it takes that name: a running
/// chat's folder never changes. One found complete is used as it is; one that is not is made
/// again.
pub fn lay_out(
    set: &SkillSet,
    sets: &Path,
    honours: &purlis_skills::Honours,
) -> std::io::Result<Option<PathBuf>> {
    let mut handed: Vec<handout::Handed> = set
        .from_the_plane()
        .filter(|effective| plain_name(&effective.skill.name))
        .filter_map(|effective| handout::of(effective, honours).ok())
        .collect();
    // The index skill, in place of what a router hid (SK-15, ADR 0102 §2).
    handed.extend(
        set.index()
            .and_then(|index| handout::index(&index, honours).ok()),
    );
    if handed.is_empty() {
        return Ok(None);
    }
    let digest = {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        for one in &handed {
            handout::digested(one, &mut hash);
        }
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let folder = sets.join(&digest);
    std::fs::create_dir_all(sets)?;
    // The sets' folder, opened as a folder itself once: its lock and the removal of an
    // incomplete folder go through this handle, never back through the path.
    #[cfg(unix)]
    let sets_dir = at::folder(sets).map_err(|why| {
        if at::not_a_folder(&why) {
            std::io::Error::other(format!("{} is a link, not a folder", sets.display()))
        } else {
            why
        }
    })?;
    // Held against [`tidy`] while it is laid out and found: a folder this returns has just been
    // made or touched, so a tidy after it keeps it for [`TIDY_GRACE`].
    #[cfg(unix)]
    let _laying_out = lock_shared_in(&sets_dir)?;
    #[cfg(not(unix))]
    let _laying_out = lock_shared(sets)?;
    if laid_out(&folder, &handed) && touched(&folder) {
        return Ok(Some(folder));
    }
    let building = tempfile::Builder::new()
        .prefix(&format!(".{digest}."))
        .tempdir_in(sets)?;
    build(building.path(), &handed)?;
    if std::fs::symlink_metadata(&folder).is_ok() {
        // Not complete, so not a set's folder any chat was started with: made again.
        #[cfg(unix)]
        at::remove_tree_in(&sets_dir, &digest)?;
        #[cfg(not(unix))]
        std::fs::remove_dir_all(&folder)?;
    }
    let built = building.keep();
    match std::fs::rename(&built, &folder) {
        Ok(()) => Ok(Some(folder)),
        // Another chat's start laid the same set out first.
        Err(_) if laid_out(&folder, &handed) => {
            let _ = std::fs::remove_dir_all(&built);
            Ok(Some(folder))
        }
        Err(why) => {
            let _ = std::fs::remove_dir_all(&built);
            Err(why)
        }
    }
}

/// Builds a set's folder of `handed` in `building`, a folder of purlis's own that nothing else
/// knows of yet: through the handles of the folders made in it, where there are handles.
#[cfg(unix)]
fn build(building: &Path, handed: &[handout::Handed]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mode = rustix::fs::Mode::from_raw_mode(0o755);
    let root = at::folder(building)?;
    rustix::fs::mkdirat(&root, ".claude-plugin", mode)?;
    let manifest = at::folder_in(&root, ".claude-plugin")?;
    at::new_file_in(&manifest, "plugin.json")?.write_all(manifest_text().as_bytes())?;
    rustix::fs::mkdirat(&root, DIR_IN_BUNDLE, mode)?;
    let skills = at::folder_in(&root, DIR_IN_BUNDLE)?;
    for one in handed {
        handout::make_in(&skills, one)?;
    }
    Ok(())
}

/// [`build`] where there are no handles to open a folder by.
#[cfg(not(unix))]
fn build(building: &Path, handed: &[handout::Handed]) -> std::io::Result<()> {
    let manifest = building.join(".claude-plugin");
    std::fs::create_dir(&manifest)?;
    std::fs::write(manifest.join("plugin.json"), manifest_text())?;
    let skills = building.join(DIR_IN_BUNDLE);
    std::fs::create_dir(&skills)?;
    for one in handed {
        handout::make_at(&skills, one)?;
    }
    Ok(())
}

/// Marks `folder` as used now, by its modification time, which [`tidy`] keeps a folder for.
fn touched(folder: &Path) -> bool {
    std::fs::File::open(folder)
        .and_then(|dir| dir.set_modified(std::time::SystemTime::now()))
        .is_ok()
}

/// The variable a chat's start carries the folder of links it is handed by (SK-24): set by the
/// host as it arms the chat ([`crate::hoststart::armed`]), and taken out of the chat's
/// environment again by [`take_hold`] where its terminal is started, so its program never sees
/// it and the terminal notes, while the program runs, that it uses the folder.
pub const SET_ENV: &str = "PURLIS_SKILL_SET";

/// **The variable a chat whose router reads prompts is started with** (SK-15c): `1`, where
/// its start asked a router extension whose approval said it reads prompts and its list leaves
/// skills out ([`router::Routed::points`]). Only then does its prompt hook hand the prompt to
/// the app, which asks the router which of those skills suit it: no other chat's prompt leaves
/// its hook.
pub const PROMPT_ROUTER_ENV: &str = "PURLIS_PROMPT_ROUTER";

/// The folder of a set's folder's notes, beside the sets: `<sets>/.held/<digest>/<pid>`, one
/// file for each running program that was handed it ([`crate::session::Spec::holds`]).
pub(crate) const HELD: &str = ".held";

/// The file [`lay_out`] and [`tidy`] take turns on, in the folder of the sets.
const LOCK: &str = ".lock";

/// How long a set's folder is kept after it was last laid out or found, whether or not a
/// running program is noted as using it: the time between a host laying it out and the chat's
/// terminal noting it, with room to spare.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) const TIDY_GRACE: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// **Where a program handed the set's folder `linked` is noted as using it**: `<sets>/.held/
/// <digest>`, or `None` for a folder that is not a set's folder of links ([`lay_out`]'s
/// `<sets>/<digest>`, a real folder).
pub(crate) fn hold_of(linked: &Path) -> Option<PathBuf> {
    let digest = linked.file_name()?.to_str()?;
    let sets = linked.parent()?;
    (is_digest(digest)
        && sets.file_name() == Some(std::ffi::OsStr::new(crate::hoststart::SKILL_SETS))
        && crate::leftovers::is_plain_dir(linked))
    .then(|| sets.join(HELD).join(digest))
}

/// **Takes [`SET_ENV`] out of a chat's `env`**, and answers where its program is noted as using
/// the folder it names ([`hold_of`]), where it names a set's folder.
pub fn take_hold(env: &mut Vec<(std::ffi::OsString, std::ffi::OsString)>) -> Option<PathBuf> {
    // Under every name it goes by (V93k), as the chat's environment twins it.
    let names = crate::envvar::spellings(SET_ENV);
    let mut handed = None;
    env.retain(|(key, value)| {
        if !names.iter().any(|name| key == name.as_str()) {
            return true;
        }
        handed.get_or_insert_with(|| PathBuf::from(value));
        false
    });
    handed.as_deref().and_then(hold_of)
}

/// What one [`tidy`] did: the sets' folders it removed, by digest, and each it could not, with
/// why.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tidied {
    pub removed: Vec<String>,
    pub failed: Vec<(String, String)>,
    /// Nothing was looked at: a chat's start was laying its folder out, and a tidy never makes
    /// one wait. The next tidy looks.
    pub busy: bool,
}

/// **Removes every set's folder under `sets` no running program uses** (SK-24): one no live
/// program is noted in ([`HELD`]) and that was not laid out or found within [`TIDY_GRACE`],
/// with its notes, and what a lay-out that never finished left. A tidy never makes a chat's
/// start wait: while one is laying a folder out ([`lay_out`]), it looks at nothing (`busy`).
///
/// **Only `sets`' own entries are removed, by the names purlis gives them**: a folder named by
/// a digest, a lay-out's leftover beside it, and the notes in [`HELD`] named by a process id.
/// **Nothing is read, removed or written through a link**, even one put in place after a check:
/// `sets`, [`HELD`], each folder of notes and each folder removed are opened as folders
/// themselves and worked through their handles (`skills::at`). A link at [`HELD`] or at a
/// folder of notes keeps the folders it may speak for. The links inside a set's folder are
/// removed as links. Off unix nothing is removed: whether a program still runs cannot be
/// asked there ([`crate::process::alive`]).
pub fn tidy(sets: &Path) -> std::io::Result<Tidied> {
    #[cfg(unix)]
    {
        tidy_through_handles(sets)
    }
    #[cfg(not(unix))]
    {
        let _ = sets;
        Ok(Tidied::default())
    }
}

/// What a folder of notes says of its set's folder.
#[cfg(unix)]
#[derive(PartialEq)]
enum Notes {
    /// None of a running program, or none at all.
    None,
    /// One of a running program, or notes that cannot be read for a link in their place.
    Kept,
}

#[cfg(unix)]
fn tidy_through_handles(sets: &Path) -> std::io::Result<Tidied> {
    use rustix::fs::FileType;
    let mut tidied = Tidied::default();
    let sets_dir = match at::folder(sets) {
        Ok(dir) => dir,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound || at::not_a_folder(&why) => {
            return Ok(tidied);
        }
        Err(why) => return Err(why),
    };
    let Some(_tidying) = try_lock_in(&sets_dir)? else {
        tidied.busy = true;
        return Ok(tidied);
    };
    let now = std::time::SystemTime::now();
    let fresh = |entry: &at::Entry| {
        entry.modified.is_some_and(|modified| {
            now.duration_since(modified)
                .is_ok_and(|age| age < TIDY_GRACE)
        })
    };
    // `None` where there are no notes at all; `Err` where something not a folder is in their
    // place, which keeps every set's folder.
    let held_dir = match at::folder_in(&sets_dir, HELD) {
        Ok(dir) => Ok(Some(dir)),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    };
    let notes_of = |digest: &str| match &held_dir {
        Err(_) => Notes::Kept,
        Ok(None) => Notes::None,
        Ok(Some(held)) => match at::folder_in(held, digest) {
            Ok(notes) => still_held(&notes),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Notes::None,
            Err(_) => Notes::Kept,
        },
    };
    for entry in at::entries(&sets_dir)? {
        let name = entry.name.clone();
        let digest = is_digest(&name);
        if entry.kind != FileType::Directory || !(digest || leftover(&name)) || fresh(&entry) {
            continue;
        }
        if digest && notes_of(&name) == Notes::Kept {
            continue;
        }
        match at::remove_tree_in(&sets_dir, &name) {
            Ok(()) => {
                if digest {
                    if let Ok(Some(held)) = &held_dir {
                        let _ = at::remove_empty_folder_in(held, &name);
                    }
                    tidied.removed.push(name);
                }
            }
            Err(why) => tidied.failed.push((name, why.to_string())),
        }
    }
    // Notes of a folder that has gone, of programs that have gone too.
    if let Ok(Some(held)) = &held_dir {
        for entry in at::entries(held)? {
            let gone = at::entry_in(&sets_dir, &entry.name)?.is_none();
            if entry.kind == FileType::Directory
                && is_digest(&entry.name)
                && gone
                && notes_of(&entry.name) == Notes::None
            {
                let _ = at::remove_empty_folder_in(held, &entry.name);
            }
        }
    }
    Ok(tidied)
}

/// **What the folder of notes `notes` (one set's folder in [`HELD`], opened as a folder itself)
/// says**: [`Notes::Kept`] where a file in it is named by the id of a process that runs and
/// that had started by the time the file was written ([`crate::process::could_be_recorded`]).
/// Every other file named by a process id is removed, through the folder's handle. Anything
/// not named by one is never removed, only said in the log. A process whose start cannot be
/// read is taken as the one noted.
#[cfg(unix)]
fn still_held(notes: &std::os::fd::OwnedFd) -> Notes {
    use rustix::fs::FileType;
    let Ok(entries) = at::entries(notes) else {
        return Notes::Kept;
    };
    let mut held = Notes::None;
    for entry in entries {
        let Ok(pid) = entry.name.parse::<u32>() else {
            tracing::warn!(
                "purlis: {:?} among a skills folder's notes is not one purlis wrote, so it was \
                 left as it is",
                entry.name
            );
            continue;
        };
        if entry.kind != FileType::RegularFile {
            continue;
        }
        let runs = crate::process::alive(pid)
            && match (started_at(pid), entry.modified) {
                (Some(started), Some(written)) => {
                    crate::process::could_be_recorded(started, written)
                }
                _ => true,
            };
        if runs {
            held = Notes::Kept;
        } else {
            let _ = at::remove_file_in(notes, &entry.name);
        }
    }
    held
}

#[cfg(unix)]
pub(crate) mod at;
mod handout;

#[cfg(unix)]
fn started_at(pid: u32) -> Option<std::time::SystemTime> {
    purlis_same_user::Parents::started_at(pid)
}

/// **[`tidy`] of this user's sets' folders, said in the log**, on a thread of its own after
/// `wait`, so nothing waits on it: what the app does as it starts and after a chat closes.
///
/// A fenced test build tidies nothing outside its fence, as it reads no store there
/// ([`studio_on_here`]).
pub fn tidy_here_later(wait: std::time::Duration) {
    if let Some(sets) = sets_here() {
        tidy_later(sets, wait);
    }
}

/// This user's sets' folder ([`crate::hoststart::skill_sets_here`]), or `None` where there is
/// none, or where a fenced test build would reach outside its fence.
fn sets_here() -> Option<PathBuf> {
    crate::hoststart::skill_sets_here()
        .filter(|sets| !crate::fence::FENCED || crate::fence::inside(sets, &crate::fence::fence()))
}

/// **[`tidy`] of `sets`, said in the log**, on a thread of its own after `wait`, so nothing
/// waits on it.
pub fn tidy_later(sets: PathBuf, wait: std::time::Duration) {
    let _ = std::thread::Builder::new()
        .name("purlis-skill-sets-tidy".into())
        .spawn(move || {
            std::thread::sleep(wait);
            said_in_the_log(&sets, tidy(&sets));
        });
}

/// **A host's event log that also tidies the sets' folders after each program ends** (SK-24
/// follow-up, #2879): what `purlis serve` keeps its programs' ends with. A host with no window
/// has no chat close to tidy after, so it tidies [`TIDY_AFTER_A_CLOSE`] after each end its host
/// hears, as the window does after a chat closes, the ends a host that crashed left included.
/// Ends that come together share one tidy: while one waits to run, another end asks for none.
/// Everything else is `record`'s own.
#[cfg(unix)]
pub struct TidiesAfterEachEnd<R> {
    record: R,
    sets: Option<PathBuf>,
    wait: std::time::Duration,
    /// A tidy waits to run.
    waiting: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(unix)]
impl<R> TidiesAfterEachEnd<R> {
    /// `record`, tidying this user's sets' folders, as [`tidy_here_later`] does.
    pub fn here(record: R) -> Self {
        Self::of(record, sets_here(), TIDY_AFTER_A_CLOSE)
    }

    /// `record`, tidying `sets` `wait` after each end; nothing where there are none.
    pub fn of(record: R, sets: Option<PathBuf>, wait: std::time::Duration) -> Self {
        Self {
            record,
            sets,
            wait,
            waiting: std::sync::Arc::default(),
        }
    }

    /// A tidy of the sets `wait` from now, unless one waits already.
    fn tidy_soon(&self) {
        use std::sync::atomic::Ordering;
        let Some(sets) = self.sets.clone() else {
            return;
        };
        if self.waiting.swap(true, Ordering::AcqRel) {
            return;
        }
        let (waiting, wait) = (self.waiting.clone(), self.wait);
        let spawned = std::thread::Builder::new()
            .name("purlis-skill-sets-tidy".into())
            .spawn(move || {
                std::thread::sleep(wait);
                // Cleared before the tidy reads, so an end heard while it runs is tidied after.
                waiting.store(false, Ordering::Release);
                said_in_the_log(&sets, tidy(&sets));
            });
        if spawned.is_err() {
            self.waiting.store(false, Ordering::Release);
        }
    }
}

#[cfg(unix)]
impl<R: purlis_host::Record> purlis_host::Record for TidiesAfterEachEnd<R> {
    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.record.record(entry)
    }

    fn ended(&self, ended: &purlis_host::Ended<'_>) {
        self.record.ended(ended);
        self.tidy_soon();
    }

    fn left_by_its_last_host(&self, left: &purlis_host::Started) {
        self.record.left_by_its_last_host(left);
        self.tidy_soon();
    }

    fn log_end(&self) -> Result<(String, u64), String> {
        self.record.log_end()
    }

    fn read_log(&self, after: u64) -> Result<Box<dyn purlis_host::ReadsLog>, String> {
        self.record.read_log(after)
    }

    fn audit_skill_change(
        &self,
        project_path: &std::path::Path,
        change: &purlis_session_protocol::session::SkillChangeAudit,
    ) -> Result<(), String> {
        self.record.audit_skill_change(project_path, change)
    }
}

/// How long after a chat closes its sets are tidied ([`tidy_here_later`]): time for its program
/// to be ended and its note to go, so the folder it used goes in the same tidy.
pub const TIDY_AFTER_A_CLOSE: std::time::Duration = std::time::Duration::from_secs(5);

/// What a [`tidy`] of `sets` did, in the log.
pub fn said_in_the_log(sets: &Path, tidied: std::io::Result<Tidied>) {
    match tidied {
        Ok(tidied) => {
            if tidied.busy {
                tracing::debug!(
                    "purlis: a chat was starting, so unused skills folders in {} are looked \
                     for after the next chat closes",
                    sets.display()
                );
            }
            for digest in &tidied.removed {
                tracing::info!(
                    "purlis: removed the skills folder {digest} in {}: no running chat uses it",
                    sets.display()
                );
            }
            for (digest, why) in &tidied.failed {
                tracing::warn!(
                    "purlis: the skills folder {digest} in {} could not be removed ({why}); \
                     it is tried again after the next chat closes",
                    sets.display()
                );
            }
        }
        Err(why) => tracing::warn!(
            "purlis: unused skills folders in {} could not be looked for ({why}); they are \
             looked for again after the next chat closes",
            sets.display()
        ),
    }
}

/// Whether `name` is a set's folder's: a SHA-256, in lowercase hex.
fn is_digest(name: &str) -> bool {
    crate::leftovers::is_lowercase_hex(name, 64)
}

/// Whether `name` is what a lay-out that never finished left: `.<digest>.<suffix>`.
#[cfg_attr(not(unix), allow(dead_code))]
fn leftover(name: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|rest| rest.split_once('.'))
        .is_some_and(|(digest, suffix)| {
            is_digest(digest)
                && !suffix.is_empty()
                && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// The sets' lock ([`LOCK`]) in the folder `sets`, opened through its handle and never through
/// a link, taken only where nothing holds it: `None` while a lay-out does.
#[cfg(unix)]
fn try_lock_in(sets: &std::os::fd::OwnedFd) -> std::io::Result<Option<std::fs::File>> {
    let file = at::file_in(sets, LOCK)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(why)) => Err(why),
    }
}

/// The sets' lock ([`LOCK`]) in the folder `sets`, opened through its handle and never through
/// a link, taken shared as a lay-out takes it, until the file is dropped: waiting for a tidy to
/// finish, which never takes long.
#[cfg(unix)]
fn lock_shared_in(sets: &std::os::fd::OwnedFd) -> std::io::Result<std::fs::File> {
    let file = at::file_in(sets, LOCK)?;
    file.lock_shared()?;
    Ok(file)
}

/// [`lock_shared_in`] where there are no handles to open a folder by.
#[cfg(not(unix))]
fn lock_shared(sets: &Path) -> std::io::Result<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(sets.join(LOCK))?;
    file.lock_shared()?;
    Ok(file)
}

/// The plugin manifest a set's folder holds.
fn manifest_text() -> String {
    serde_json::json!({
        "name": LINKED_PLUGIN,
        "description": "This project's skills, as purlis hands them to this chat",
    })
    .to_string()
}

/// Whether `folder` is the complete folder of `handed`: its manifest, and exactly the folder
/// of each skill as handed ([`handout::holds`]).
fn laid_out(folder: &Path, handed: &[handout::Handed]) -> bool {
    let manifest = std::fs::read_to_string(folder.join(".claude-plugin/plugin.json"));
    manifest.ok().as_deref() == Some(manifest_text().as_str())
        && handout::holds(&folder.join(DIR_IN_BUNDLE), handed)
}

/// Whether `name` can name a link in a set's folder: one plain path component.
fn plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) && !name.contains(['/', '\\'])
}

/// The briefing section that lists the skills of a chat started with [`LISTED_ENV`], or none
/// where it is unset or the set is empty.
///
/// The set is asked of [`purlis_skills::skill_set`] with what the chat was armed with — the
/// directory, the persona the chat runs as in the plane at `root`, and the briefing route,
/// the only one the variable is set for — so it lists what the chat's set holds, never every
/// folder in the directory.
pub fn briefed(
    root: &Path,
    workspace: Option<&str>,
    cwd: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let dir = env(LISTED_ENV).filter(|dir| !dir.is_empty())?;
    let persona = crate::envvar::lookup(crate::active::PERSONA_ENV, env).filter(|p| !p.is_empty());
    let handed = handed_folder(env);
    let plane = handed.is_some();
    // The repo skills of the clone the chat works in, as each briefed harness reads them: the
    // briefing lists one copy of a name, the narrower (SK-6, decision 51).
    let repo: Vec<OutsideSkill> = match (plane, workspace, cwd) {
        (true, Some(ws), Some(cwd)) => Harness::ALL
            .iter()
            .filter(|harness| harness.skills() == Route::Briefing)
            .flat_map(|harness| repo_skills_of_chat(*harness, root, ws, cwd))
            .collect(),
        _ => Vec::new(),
    };
    let set = ask(
        Some(Path::new(&dir)),
        plane.then_some(PlaneSkills {
            plane: root,
            workspace,
            repo: &repo,
            own: &[],
            routed: None,
        }),
        persona.as_deref(),
        Route::Briefing,
        None,
        // Routed where the folder was laid out: a skill hidden there is not in it.
        None,
    );
    // Only what purlis hands: the harness lists its own and the repo's itself. A plane skill is
    // named by the `SKILL.md` purlis wrote for it, and one it refused is not named at all.
    // **Built-in skills first** (#5736), and the index last: past 10,000 bytes Codex keeps
    // the first and last 5,000 of the hook's output and cuts the middle (0.147.0, measured;
    // ADR 0102 as amended 2026-11-09), so purlis's own and the index are the parts it keeps.
    let mut effective = set.effective;
    effective.sort_by_key(|e| e.origin != Origin::BuiltIn);
    let skills: Vec<Skill> = effective
        .into_iter()
        .filter(|e| e.route != Route::Own)
        .filter_map(|e| {
            if !e.origin.of_the_plane() {
                return Some(e.skill);
            }
            let handed = handed.as_ref()?;
            let path = handed
                .join(DIR_IN_BUNDLE)
                .join(&e.skill.name)
                .join(purlis_skills::FILE);
            purlis_skills::read_skill_md(handed, &path).ok()?;
            Some(Skill { path, ..e.skill })
        })
        .collect();
    // A skill a router hid was not laid out, so it is not named above; the index laid out in its
    // place is (SK-15, ADR 0102 §2).
    let mut skills = skills;
    if let Some(handed) = &handed {
        let path = handed
            .join(DIR_IN_BUNDLE)
            .join(INDEX)
            .join(purlis_skills::FILE);
        if purlis_skills::read_skill_md(handed, &path).is_ok() {
            skills.push(Skill {
                name: INDEX.to_owned(),
                description: purlis_skills::router::INDEX_DESCRIPTION.to_owned(),
                path,
            });
        }
    }
    listing(&skills)
}

/// The set's folder a briefed chat was handed its plane skills in ([`PLANE_LISTED_ENV`]), where
/// it names a folder.
fn handed_folder(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    env(PLANE_LISTED_ENV)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
}

/// **The skills a briefed chat may start by reading their `SKILL.md`** (SK-3): every skill in
/// the directory it was started with in [`LISTED_ENV`], and the plane's in the set's folder
/// [`PLANE_LISTED_ENV`] names, each by the name of its folder there, as the briefing names it.
/// Empty for a chat that was not briefed: a harness that loads its skills itself starts them by
/// its own tool.
pub fn readable_by_a_briefed_chat(env: &dyn Fn(&str) -> Option<String>) -> Vec<Skill> {
    let Some(dir) = env(LISTED_ENV).filter(|dir| !dir.is_empty()) else {
        return Vec::new();
    };
    let mut skills = read(Path::new(&dir));
    if let Some(handed) = handed_folder(env) {
        skills.extend(read(&handed.join(DIR_IN_BUNDLE)).into_iter().map(|skill| {
            Skill {
                name: skill
                    .path
                    .parent()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or(skill.name.clone()),
                ..skill
            }
        }));
    }
    skills
}

/// **A running chat, as Use skill… asks for its skills** (SK-12, #2775): where it works, as whom,
/// on which harness, and whether the `skill-studio` flag lets the plane's skills into its set.
#[derive(Debug, Clone, Copy)]
pub struct Running<'a> {
    /// The plane's root.
    pub plane: &'a Path,
    /// The workspace it works in, or `None` at the plane root.
    pub workspace: Option<&'a str>,
    /// The persona it was started as.
    pub persona: Option<&'a str>,
    pub harness: Harness,
    /// The built-in skills' directory, where the app found it.
    pub built_in: Option<&'a Path>,
    /// Whether its set holds the plane's skills: the flag, as at a chat's start.
    pub plane_skills: bool,
    /// Where its plane skills came from, as its start read them once
    /// ([`crate::hoststart::ChatSkills::read`]): its scope (a Try it's own, SK-9) and the repo
    /// skills of its clone, so its set is routed as the one it was handed, with nothing read
    /// again (#3245). `None`, or one that read none (`on` off), for the plane's root and no clone.
    pub start: Option<&'a crate::hoststart::ChatSkills>,
}

impl Running<'_> {
    /// **What its harness finds itself that it has, and the plugins it does not** (#4477): by
    /// what its start held, so a plugin installed since it started is said to be one it lacks. A
    /// chat whose start read no plugins has them as the record says.
    fn programs_own(
        &self,
        env: &crate::harness_plugin::Env<'_>,
    ) -> (Vec<OutsideSkill>, Vec<crate::harness_plugin::PluginOff>) {
        use crate::harness_plugin::{OffWhy, PluginOff, harness_skills_but};
        let adapter = self.harness.adapter().plugins();
        let choices = crate::harness_plugin::Choices::read_in(self.plane, self.workspace);
        let Some(held) = self.start.and_then(|start| start.plugins.as_ref()) else {
            return (harness_skills_but(adapter, env, &choices, &[]), Vec::new());
        };
        let mut off = held.off.clone();
        for plugin in adapter.installed(env).unwrap_or_default() {
            let known =
                held.on.contains(&plugin.name) || off.iter().any(|one| one.name == plugin.name);
            if !known && !crate::harness_plugin::purlis_s_own_named(adapter, &plugin.name) {
                off.push(PluginOff {
                    id: plugin.id,
                    name: plugin.name,
                    why: OffWhy::AfterStart,
                });
            }
        }
        let found = harness_skills_but(adapter, env, &choices, &off);
        (found, off)
    }

    /// Where its plane skills are read from, as its start read them.
    fn at(&self) -> Option<PlaneSkills<'_>> {
        // A start that read no plane skills (`on` off, or a runner's chat, whose host read
        // them) holds no scope of its own: the plane's root, and no clone.
        let start = self.start.filter(|start| start.on);
        let tried = start.is_some_and(|start| start.tried);
        self.plane_skills.then(|| PlaneSkills {
            plane: start.map_or(self.plane, |start| start.root.as_path()),
            workspace: self.workspace.filter(|_| !tried),
            repo: start.map_or(&[], |start| start.repo.as_slice()),
            own: start.map_or(&[], |start| start.own.as_slice()),
            routed: start.and_then(|start| start.routed.as_deref()),
        })
    }

    /// Its set, routed as its start routed it ([`lay_out_for_chat`]): from the same built-in
    /// skills, harness, scope, workspace, persona and repo skills (#3245).
    fn set(&self) -> SkillSet {
        routed(self.built_in, self.at(), self.persona_read(), self.harness)
    }

    /// The persona whose skills its set holds: none for a Try it's scratch chat.
    fn persona_read(&self) -> Option<&str> {
        let tried = self
            .start
            .filter(|start| start.on)
            .is_some_and(|start| start.tried);
        self.persona.filter(|_| !tried)
    }
}

/// One skill Use skill… offers a chat: one of its set, with what it declares and the name its
/// harness knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub effective: Effective,
    pub declared: Declared,
    /// Whether it asks for anything before it is typed: arguments it names, or a hint at what to
    /// pass. The one place this is decided; the window draws the boxes by it.
    pub takes_arguments: bool,
    /// The name the chat's harness knows it by, which a run of it records
    /// ([`Harness::skill_name`]).
    pub known_as: String,
    /// Why a router hid it from the chat's listing (SK-15), where it did: its harness was not
    /// handed it, so Use skill… asks the chat to load it with `skill_load` instead.
    pub hidden: Option<Hidden>,
    /// The label of the source it was installed from, where it was. For the person's list.
    pub source_label: Option<String>,
}

/// **What Use skill… offers a chat, and its skill budget** (SK-12): every skill of its set, the
/// manual-only ones among them, by name, and what the set spends of its harness's budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSkills {
    /// The chat's harness, which the skills are typed in the syntax of.
    pub harness: Harness,
    /// The workspace the chat works in, `None` at the plane root: where a run it starts is.
    pub workspace: Option<String>,
    pub offered: Vec<Offered>,
    pub spent: Spent,
    /// What is still over the budget once the router hid all it may (ADR 0102 §4): the pins, or
    /// what no pin decides. The budget then says which.
    pub still_over: Option<StillOver>,
    /// Which of the chat's workspace and persona pin a skill (SK-15d): where unpinning is done
    /// when the pins alone are past the budget.
    pub pinned_by: Vec<PinnedBy>,
    /// Where the chat reads none of its pins because its workspace's and its persona's together
    /// pass the most it reads (#3391): both pinners, and how many each holds.
    pub pins_together: Option<PinsTogether>,
    /// **The skills its harness finds itself and it has** (#4477): Use types them, and purlis's
    /// budget does not count them.
    pub program: Vec<Offered>,
    /// **The plugins on this machine it does not have**, with why.
    pub plugins_off: Vec<crate::harness_plugin::PluginOff>,
    /// What the [`Self::program`] skills hold, for the header.
    pub own: OwnCatalogue,
    /// **Whether its harness still drops descriptions from its listing** (#5736), and who
    /// takes the room: its Skills view says so.
    pub drops: Option<Drops>,
    /// **Copies of one name whose content differs, both listed to it** (#5737): its Skills view
    /// names each pair ([`twins_said`]). purlis never picks one.
    pub twins: Vec<purlis_skills::copies::Differ>,
}

/// **What a chat's Skills view says of `twins`**, copies of one name that differ and are both
/// listed (#5737), or `None` where there are none.
pub fn twins_said(twins: &[purlis_skills::copies::Differ]) -> Option<String> {
    if twins.is_empty() {
        return None;
    }
    let pairs: Vec<String> = twins
        .iter()
        .map(|pair| format!("{} ({} and {})", pair.name, pair.one, pair.other))
        .collect();
    Some(format!(
        "This chat lists two different skills under one name, and purlis does not choose between \
         them: {}. Remove or rename one copy of each so the chat knows which to use.",
        pairs.join(", ")
    ))
}

/// **The skills of chat `chat`, as Use skill… offers them** (SK-12): exactly its set, worked out
/// as its start worked it out (the plane's skills only where the flag let them in, as
/// [`of_a_chat`] works them out), each with what it declares, and the budget the set spends on
/// its harness.
pub fn for_use_skill(chat: &Running<'_>) -> ChatSkills {
    // Routed as its start routed it, so a skill its harness was not handed is marked.
    let set = chat.set();
    let still_over = set.routing.as_ref().and_then(|routing| routing.still_over);
    let hidden = |name: &str| set.hidden_by_router(name).cloned();
    let labels = SourceLabels::of(chat.plane, chat.workspace, chat.persona);
    let offered: Vec<Offered> = set
        .effective
        .iter()
        .cloned()
        .map(|effective| {
            let declared = declared(&effective.skill);
            Offered {
                hidden: hidden(&effective.skill.name),
                source_label: labels.of_effective(chat.plane, &effective),
                takes_arguments: !declared.arguments.is_empty() || declared.hint.is_some(),
                known_as: chat
                    .harness
                    .skill_name(&effective.skill.name, effective.origin),
                declared,
                effective,
            }
        })
        .collect();
    let spent = purlis_skills::budget::spent(
        offered
            .iter()
            .map(|one| (&one.effective.skill, &one.declared)),
        budget_at(chat.at(), chat.harness),
    );
    let held_env = chat
        .start
        .map(|start| start.plugins_env.as_slice())
        .unwrap_or_default();
    let (found, plugins_off) = chat.programs_own(&crate::harness_plugin::Env::of(held_env));
    let program = found
        .iter()
        .filter(|one| !one.off && one.unread.is_none())
        .filter(|one| !offered.iter().any(|had| had.effective.skill.name == one.id))
        // purlis's own plugin's skills are its built-in ones, which the set already offers.
        .filter(|one| the_persons(chat.harness, one))
        .map(|one| {
            let declared = declared(&one.skill);
            Offered {
                hidden: None,
                source_label: None,
                takes_arguments: !declared.arguments.is_empty() || declared.hint.is_some(),
                known_as: chat.harness.skill_name(&one.id, one.origin),
                declared,
                effective: Effective {
                    root: one.root.clone(),
                    skill: Skill {
                        name: one.id.clone(),
                        ..one.skill.clone()
                    },
                    route: Route::Own,
                    origin: one.origin,
                    local: false,
                    deprecated: None,
                },
            }
        })
        .collect();
    let own = own_catalogue(chat.harness, &found);
    // What its start measured, where it held them: what its limit was handed by.
    let at = chat.at();
    let found_persons: Vec<OutsideSkill> = found
        .iter()
        .filter(|one| the_persons(chat.harness, one))
        .cloned()
        .collect();
    let held_own = chat
        .start
        .map_or(found_persons.as_slice(), |start| start.own.as_slice());
    let budget = budget_at(at, chat.harness);
    let drops = chat.harness.listing_drops(
        budget.chars,
        set.spends(budget),
        &own_shares(chat.harness, held_own),
    );
    let twins = purlis_skills::copies::differing_copies(&set, held_own);
    ChatSkills {
        drops,
        twins,
        program,
        plugins_off,
        own,
        harness: chat.harness,
        workspace: chat.workspace.map(str::to_owned),
        offered,
        spent,
        still_over,
        pinned_by: if chat.plane_skills {
            pinners_of_a_chat(chat.plane, chat.workspace, chat.persona)
        } else {
            Vec::new()
        },
        pins_together: chat
            .plane_skills
            .then(|| pins_together(chat.plane, chat.workspace, chat.persona))
            .flatten(),
    }
}

/// **The set a chat's runner said it armed it with, as Use skill… offers it** (SK-15h, #4218):
/// each skill of `armed` by its name and level alone, in its order, on `harness`, a run of it in
/// `workspace`. Nothing else is known of them here (what they declare, their budget), so none
/// asks for arguments and the budget spends nothing. A level this build does not know is left
/// out. The runner's word gives the chat nothing: it is only what the window lists and types.
pub fn armed_by_its_runner(
    harness: Harness,
    workspace: Option<&str>,
    armed: &[purlis_session_protocol::session::ArmedSkill],
) -> ChatSkills {
    let offered = armed
        .iter()
        .filter_map(|one| {
            let origin = Origin::from_level(&one.level)?;
            Some(Offered {
                known_as: harness.skill_name(&one.name, origin),
                effective: Effective {
                    skill: Skill {
                        name: one.name.clone(),
                        description: String::new(),
                        path: PathBuf::new(),
                    },
                    root: PathBuf::new(),
                    route: if origin.handed() {
                        harness.skills()
                    } else {
                        Route::Own
                    },
                    origin,
                    local: false,
                    deprecated: None,
                },
                declared: Declared::default(),
                takes_arguments: false,
                hidden: None,
                source_label: None,
            })
        })
        .collect();
    ChatSkills {
        harness,
        workspace: workspace.map(str::to_owned),
        offered,
        spent: purlis_skills::budget::spent(std::iter::empty(), harness.skill_budget()),
        still_over: None,
        pinned_by: Vec::new(),
        pins_together: None,
        program: Vec::new(),
        plugins_off: Vec::new(),
        own: OwnCatalogue::default(),
        drops: None,
        twins: Vec::new(),
    }
}

/// What Use skill… types into a chat to start one of its skills ([`ChatSkills::typed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    /// The text, in the chat's harness's syntax, on one line.
    pub text: String,
    /// The run it starts once its prompt is sent, its id minted now: the name the harness knows
    /// the skill by, which copy it is, and how its start is confirmed
    /// ([`crate::skillspan::Typed`]), or that the load starts it.
    pub start: Start,
}

/// **How the run of a skill Use skill… typed starts.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// Once its prompt is sent: the run is held for it ([`crate::skillspan::Typed`]).
    Held(crate::skillspan::Typed),
    /// When the chat loads it with `skill_load`, which opens its run: a skill a router hid,
    /// whose harness was not handed it (SK-15).
    ByLoad,
}

impl ChatSkills {
    /// **The text that starts skill `name` of this chat's set**, with `values` for its arguments
    /// in the order it declares them ([`Given::of`]), and the run it starts, its text digested
    /// under the chat's `salt` ([`crate::skillspan::PromptSalt`]), or why there is none: a skill
    /// that is not in the chat's set is never typed.
    pub fn typed(
        &self,
        name: &str,
        values: &[String],
        salt: &crate::skillspan::PromptSalt,
    ) -> Result<Typing, String> {
        let offered = self
            .offered
            .iter()
            .chain(&self.program)
            .find(|one| one.effective.skill.name == name)
            .ok_or_else(|| {
                format!("{name} is not one of this chat's skills, so nothing was typed")
            })?;
        let given = Given::of(&offered.declared, values);
        if offered.hidden.is_some() {
            return Ok(Typing {
                text: load_text(&offered.effective.skill.name, &given),
                start: Start::ByLoad,
            });
        }
        let text = self
            .harness
            .skill_start_text(&crate::harness::SkillToStart {
                name: &offered.effective.skill.name,
                origin: offered.effective.origin,
                given: &given,
            });
        let held = Start::Held(crate::skillspan::Typed {
            skill: offered.known_as.clone(),
            run: ulid::Ulid::generate(),
            workspace: self.workspace.clone(),
            level: Some(runs::Level {
                origin: offered.effective.origin,
                local: offered.effective.local,
            }),
            text: crate::skillspan::PromptMarks::digest(&text, salt),
            confirmed: self.harness.typed_start(),
            started_by: runs::StartedBy::UseSkill,
            waits: false,
        });
        Ok(Typing { text, start: held })
    }
}

/// **What Use skill… types to start `name`, a skill a router hid** (SK-15, ADR 0102 §7): its
/// harness was not handed it, so the chat is asked, in words, to load it with purlis's
/// `skill_load` tool, with `given` in plain words. The same on every harness.
fn load_text(name: &str, given: &Given) -> String {
    match given.in_words() {
        None => format!("Load the skill {name} with skill_load, person_asked true, and follow it."),
        Some(words) => {
            format!(
                "Load the skill {name} with skill_load, person_asked true, and follow it, with \
                 {words}"
            )
        }
    }
}

/// **The stamp of the plane skills a running chat has now** (#2770). The window takes one as a chat
/// starts and again when the project's skills change; where they differ, the chat's harness does
/// not take the change in by itself ([`Harness::skills_reload`]) and its tab offers a restart.
/// An empty stamp where the plane's skills do not reach it (#3445): a chat they did not reach
/// at its start was handed none of them.
///
/// Routed as the chat's start routed it ([`Running`]), so what its router hides, and so its
/// index, is what the chat was handed: the built-in skills count against its budget (SK-15), and
/// so do the repo skills of its clone (#3245). Whether the plane's skills reach it is
/// [`Running::plane_skills`], the flag as read once at its start, never read again here.
pub fn stamp_now(chat: &Running<'_>) -> Stamp {
    if !chat.plane_skills {
        return Stamp::default();
    }
    stamp_of(chat)
}

/// [`stamp_now`] whatever the flag says: for a caller that asked the flag once for many chats.
pub fn stamp_of(chat: &Running<'_>) -> Stamp {
    Stamp::of(&chat.set(), chat.harness.skills_reload())
}

/// **[`stamp_of`] each of `chats`, as one read** (#8320): the plane's levels are read once for
/// every chat that reads them the same way (its scope, workspace, persona, route and built-in
/// skills), and each `SKILL.md`'s text once for every chat that stamps it. What is the chat's
/// own, its clone's repo skills, its harness's own skills, its router, pins and budget, is routed
/// for each chat as [`stamp_of`] routes it, so each stamp is the one [`stamp_of`] gives. The
/// stamps are in the order of `chats`.
///
/// A level written while this reads is read as one moment for the chats that share it, never
/// as two: the change that wrote it is told after, and the window asks again.
pub fn stamps_of(chats: &[Running<'_>]) -> Vec<Stamp> {
    let mut sets: std::collections::HashMap<Levels<'_>, SkillSet> =
        std::collections::HashMap::new();
    let mut texts: std::collections::HashMap<PathBuf, Vec<u8>> = std::collections::HashMap::new();
    chats
        .iter()
        .map(|chat| {
            let at = chat.at();
            let persona = chat.persona_read();
            let route = chat.harness.skills();
            let set = sets
                .entry(Levels::of(chat.built_in, at, persona, route))
                .or_insert_with_key(|levels| unrouted_set(levels, None))
                .clone();
            let set = routed_set(set, at, persona, route, Some(budget_at(at, chat.harness)));
            Stamp::of_reading(&set, chat.harness.skills_reload(), |path| {
                texts
                    .entry(path.to_path_buf())
                    .or_insert_with(|| std::fs::read(path).unwrap_or_default())
                    .clone()
            })
        })
        .collect()
}

/// **The set of a chat on `harness` as its listing is routed** (SK-15): one ask, from the
/// built-in skills in `built_in`, the plane's at `at` where they reach it, and its persona, by
/// its harness's route and within its budget. The one routing the folder a chat is handed
/// ([`lay_out_for_chat`]), what its adapter arms it with ([`for_chat`]), Use skill…
/// ([`for_use_skill`]) and its restart's stamp ([`stamp_of`]) are worked out by, so they agree
/// (#3245).
fn routed(
    built_in: Option<&Path>,
    at: Option<PlaneSkills<'_>>,
    persona: Option<&str>,
    harness: Harness,
) -> SkillSet {
    ask(
        built_in,
        at,
        persona,
        harness.skills(),
        None,
        Some(budget_at(at, harness)),
    )
}

/// **The set of a chat on `harness` before it is routed, and its pins** (SK-15b): what its
/// router extension is asked about at its start ([`router::at_start`]), from the same skills
/// [`routed`] routes.
pub(crate) fn unrouted(
    built_in: Option<&Path>,
    at: PlaneSkills<'_>,
    persona: Option<&str>,
    harness: Harness,
) -> (SkillSet, Vec<String>) {
    let set = ask(built_in, Some(at), persona, harness.skills(), None, None);
    (set, pins_or_none(at.plane, at.workspace, persona))
}

/// One ask of purlis-skills, from a directory of built-in skills, the plane with the workspace
/// the chat works in (where the plane's skills are let in), the persona a chat runs as (whose
/// `skills:` list is read where the plane's skills are let in), the chat's route, the harness
/// skills on this machine where they were looked for, and the chat's skill budget where its
/// listing is routed (SK-15): by the built-in router, with the pins of its workspace and its
/// persona ([`pins_or_none`]).
fn ask(
    built_in: Option<&Path>,
    plane: Option<PlaneSkills<'_>>,
    persona: Option<&str>,
    route: Route,
    harness: Option<&[OnMachine]>,
    budget: Option<Budget>,
) -> SkillSet {
    let set = unrouted_set(&Levels::of(built_in, plane, persona, route), harness);
    routed_set(set, plane, persona, route, budget)
}

/// **What [`unrouted_set`] reads a chat's levels from** (#8320): the built-in skills, the plane
/// and the workspace where its skills reach the chat, its persona and its route, and nothing
/// else. Two chats with the same `Levels` read the same set where no harness skills are looked
/// for, so [`stamps_of`], which looks for none, reads it once for them: a field added here is a
/// field its key holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Levels<'a> {
    built_in: Option<&'a Path>,
    plane: Option<&'a Path>,
    /// `None` wherever `plane` is.
    workspace: Option<&'a str>,
    persona: Option<&'a str>,
    route: Route,
}

impl<'a> Levels<'a> {
    fn of(
        built_in: Option<&'a Path>,
        plane: Option<PlaneSkills<'a>>,
        persona: Option<&'a str>,
        route: Route,
    ) -> Self {
        Self {
            built_in,
            plane: plane.map(|at| at.plane),
            workspace: plane.and_then(|at| at.workspace),
            persona,
            route,
        }
    }
}

/// [`ask`]'s read of the levels: the set of a chat reading `from`, with the harness skills on
/// this machine where they were looked for, before what is its own alone (its clone's repo
/// skills, its harness's own, its router and budget) is applied by [`routed_set`].
fn unrouted_set(from: &Levels<'_>, harness: Option<&[OnMachine]>) -> SkillSet {
    let &Levels {
        built_in,
        plane,
        workspace,
        persona,
        route,
    } = from;
    let kept = |folder: &Path| match plane {
        Some(plane) => crate::profiles::kept_local(plane, folder),
        None => Err("there is no plane to ask git about".to_owned()),
    };
    let off = plane
        .zip(workspace)
        .map(|(plane, workspace)| turned_off(plane, workspace))
        .unwrap_or_default();
    let names = plane
        .zip(persona)
        .map(|(plane, persona)| names_of(plane, persona))
        .unwrap_or_default();
    // A workspace or persona folder a running sandboxed chat could have made (SK-9).
    let made = plane.map(levels::made_since);
    purlis_skills::skill_set(
        plane,
        &Machine {
            built_in,
            kept_local: Some(&kept),
            harness,
            made_since: made
                .as_deref()
                .map(|made| made as &purlis_skills::MadeSince<'_>),
        },
        &Chat {
            workspace,
            persona,
            names: &names,
            turned_off: &off,
            harness: HarnessSkills { route },
        },
    )
}

/// [`ask`]'s routing of `set`, an [`unrouted_set`], for one chat: its harness's own skills taken
/// out, its clone's repo skills put beside it, and its listing routed within `budget`.
fn routed_set(
    set: SkillSet,
    plane: Option<PlaneSkills<'_>>,
    persona: Option<&str>,
    route: Route,
    budget: Option<Budget>,
) -> SkillSet {
    // One skill from two sources takes one slot where both are the same (#5737).
    let set = match plane {
        Some(at) => set.without_copies_of(at.own),
        None => set,
    };
    as_a_start_routes(
        set,
        route,
        plane.map(|at| at.repo).unwrap_or_default(),
        budget,
        || {
            plane
                .map(|at| pins_or_none(at.plane, at.workspace, persona))
                .unwrap_or_default()
        },
        plane.and_then(|at| at.routed),
    )
}

/// **A chat's set as its start routes it** (SK-15; #4192): the skills from outside the plane its
/// harness reads (`outside`) beside `set` on `route`, then, where its listing is routed, routed
/// within `budget` with the `pins` it reads, by the router its start chose (`routed`) or else the
/// built-in one. At a start `outside` is the repo skills of the clone it works in; the studio's
/// preview of a harness ([`harnesses_in_the_studio`]) holds the harness's own skills too, which
/// count against nothing ([`SkillSet::routed`], ADR 0102 as amended 2026-10-31), so they hide
/// none of what a chat's start lists. The one routing [`ask`] and the studio go through: the
/// studio routes as a chat at the workspace's root, in no clone, by the built-in router (#4215).
fn as_a_start_routes(
    set: SkillSet,
    route: Route,
    outside: &[OutsideSkill],
    budget: Option<Budget>,
    pins: impl FnOnce() -> Vec<String>,
    routed: Option<&router::Routed>,
) -> SkillSet {
    let set = set.with_outside(route, outside.iter().cloned());
    let Some(budget) = budget else {
        return set;
    };
    let pins = pins();
    match routed {
        Some(routed) => routed.apply(set, budget, &pins),
        None => set.routed(budget, &pins),
    }
}

/// **What the persona `persona`'s `skills:` list names** (SK-5, #2768), in the plane at `plane`:
/// each entry it writes, as a [`Reference`], in order. An entry that names nothing is dropped.
pub fn names_of(plane: &Path, persona: &str) -> Vec<Reference> {
    crate::personaverbs::declared_skills(plane, persona)
        .iter()
        .filter_map(|written| Reference::parse(written))
        .collect()
}

/// **The skills a chat starts without, as its tab's Notice says them** (SK-5, #2768; SK-8,
/// #2771, decision 41: never a silent drop): the ones its persona names that are not here, each
/// as the persona's `skills:` list writes it, and the ones that could not be loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotHere {
    /// A harness skill the chat's harness does not have on this machine.
    pub missing: Vec<String>,
    /// A built-in skill purlis has none of: a typo, or a name from another version of purlis.
    pub no_built_in: Vec<String>,
    /// Another workspace's skill its persona names (`workspaces/<ws>:<name>`, SK-5b, #6040),
    /// where the project has no workspace of that name ([`Reason::NoSuchWorkspace`]).
    pub no_workspace: Vec<String>,
    /// Another workspace's skill its persona names, where that workspace has no skill of that
    /// name ([`Reason::NotInItsWorkspace`]).
    pub not_in_its_workspace: Vec<String>,
    /// A plane skill the chat would have loaded that could not be: not a whole skill, or one
    /// of two folders at its level that name it.
    pub broken: Vec<Broken>,
    /// A plane skill the repo the chat works in leaves out (SK-53, #3213): a narrower copy
    /// there takes its name, or purlis could not read a skills folder of the clone whole
    /// ([`purlis_skills::SkillSet::left_out_by_a_repo`]).
    pub by_a_repo: Vec<Broken>,
    /// A skill of the repo the chat works in named like one of purlis's built-in skills (SK-37,
    /// #3027; [`purlis_skills::SkillSet::beside_a_built_in`]): the chat's harness loads it beside
    /// purlis's, and the chat may use either. By name, once each.
    pub beside_a_built_in: Vec<String>,
}

/// A skill a chat would have loaded that could not be loaded, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// Its name, or its folder's where it names none.
    pub name: String,
    /// Its level, and whether it is a local skill.
    pub origin: Origin,
    pub local: bool,
    pub why: BrokenWhy,
}

/// Why a skill a chat would have loaded could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrokenWhy {
    /// The set leaves it out: not a whole skill, or a twin at its level.
    LeftOut(Reason),
    /// purlis hands it to no chat ([`purlis_skills::Refusal`]).
    Refused(purlis_skills::Refusal),
    /// The repo the chat works in leaves it out ([`Reason::of_a_repo`], SK-53): said as the
    /// chat's own tab says it ([`Reason::to_its_chat`], #3234).
    ByARepo(Reason),
}

impl std::fmt::Display for BrokenWhy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LeftOut(reason) => write!(f, "{reason}"),
            Self::Refused(why) => write!(f, "purlis hands it to no chat: {why}"),
            Self::ByARepo(reason) => f.write_str(&reason.to_its_chat()),
        }
    }
}

/// **The skills a chat as `persona` (or on none) starts without** (SK-5, #2768; SK-8), in the
/// plane at `plane`, at its root or in `workspace`, started in `cwd`, on `harness` with the
/// chat's environment `env` and the built-in skills in `built_in`: [`not_here_beside`], with the
/// repo skills of the clone `cwd` is in read as a start reads them ([`repo_skills_of_chat`]).
/// The host, which has read them already to arm the chat, hands them on instead
/// ([`crate::hoststart::skills_not_here`], #3234).
pub fn not_here(
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    built_in: Option<&Path>,
    harness: crate::harness::Harness,
    env: &crate::harness_plugin::Env<'_>,
    cwd: Option<&Path>,
) -> Option<NotHere> {
    let repo = match (workspace, cwd) {
        (Some(ws), Some(cwd)) => repo_skills_of_chat(harness, plane, ws, cwd),
        _ => Vec::new(),
    };
    not_here_beside(plane, workspace, persona, built_in, harness, env, &repo)
}

/// [`not_here`], beside the repo skills `repo` of the clone the chat works in, as its start read
/// them. A broken plane skill is one only where the chat would have loaded it: a project skill
/// whose grant does not reach the chat's workspace is no loss. A plane skill that repo leaves
/// out is said too (SK-53), and a repo skill with a built-in skill's name (SK-37). `None` where it
/// has every one, or purlis could not tell.
pub fn not_here_beside(
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    built_in: Option<&Path>,
    harness: crate::harness::Harness,
    env: &crate::harness_plugin::Env<'_>,
    repo: &[OutsideSkill],
) -> Option<NotHere> {
    let here = on_machine(harness, env);
    let at = PlaneSkills {
        plane,
        workspace,
        repo,
        own: &[],
        routed: None,
    };
    let set = ask(
        built_in,
        Some(at),
        persona,
        harness.skills(),
        Some(&here),
        None,
    );
    let reaches = |left: &LeftOut| {
        left.origin != Origin::Project
            || workspace.is_none_or(|ws| grant_of(&left.folder).is_ok_and(|g| g.reaches(ws)))
    };
    let mut not = NotHere::default();
    let honours = harness.skill_frontmatter();
    for effective in set.from_the_plane() {
        if let Err(why) = handout::of(effective, &honours) {
            not.broken.push(Broken {
                name: effective.skill.name.clone(),
                origin: effective.origin,
                local: effective.local,
                why: BrokenWhy::Refused(why),
            });
        }
    }
    not.by_a_repo = set
        .left_out_by_a_repo()
        .map(|left| Broken {
            name: left.name.clone(),
            origin: left.origin,
            local: left.local,
            why: BrokenWhy::ByARepo(left.reason.clone()),
        })
        .collect();
    for clash in set.beside_a_built_in() {
        if !not.beside_a_built_in.contains(&clash.name) {
            not.beside_a_built_in.push(clash.name.clone());
        }
    }
    for left in set.left_out {
        match left.reason {
            Reason::NotOnThisMachine => {
                if !unmoved_skills_read_by(harness, plane).contains(&left.name) {
                    not.missing.push(left.name);
                }
            }
            Reason::NoSuchBuiltIn => not.no_built_in.push(left.name),
            Reason::NoSuchWorkspace => not.no_workspace.push(left.name),
            Reason::NotInItsWorkspace => not.not_in_its_workspace.push(left.name),
            Reason::NotASkill(_) | Reason::Twin { .. } if reaches(&left) => {
                not.broken.push(Broken {
                    name: left.name,
                    origin: left.origin,
                    local: left.local,
                    why: BrokenWhy::LeftOut(left.reason),
                });
            }
            _ => {}
        }
    }
    (not != NotHere::default()).then_some(not)
}

/// **The skills `harness` reads for itself from the folders of a project that has not moved them**
/// (#4344): a name there is no missing skill, whatever the machine holds. Nothing once the project
/// requires [`PROJECT_SKILLS_FEATURE`], whose skills come by the chat's route.
pub(crate) fn unmoved_skills_read_by(
    harness: crate::harness::Harness,
    plane: &Path,
) -> Vec<String> {
    if crate::compat::requires(plane, PROJECT_SKILLS_FEATURE) {
        return Vec::new();
    }
    let the_plane = crate::repos::Repo {
        name: String::new(),
        path: plane.to_path_buf(),
    };
    crate::harness_plugin::repo_skills(
        harness.adapter().plugins(),
        &crate::harness_plugin::Choices::read_in(plane, None),
        std::slice::from_ref(&the_plane),
    )
    .into_iter()
    .filter(|one| !one.off)
    .map(|one| one.id)
    .collect()
}

/// **The project skills the workspace `workspace` turned off** (#2767): `settings.skills.off`,
/// as the Workspace settings layer reads its `workspace.json`. Empty where it names none, or
/// holds something other than a list of names, which that layer's save refuses to write.
pub fn turned_off(plane: &Path, workspace: &str) -> Vec<String> {
    names_in_settings(plane, workspace, crate::settings::workspace::SKILLS_OFF)
}

/// The list of names `settings.skills.<key>` of the workspace `workspace` holds, or none.
pub(super) fn names_in_settings(plane: &Path, workspace: &str, key: &str) -> Vec<String> {
    use crate::settings::workspace::SKILLS;
    crate::settings::workspace::read(plane, workspace)
        .and_then(|table| {
            let names = table.get(SKILLS)?.get(key)?.as_array()?;
            names
                .iter()
                .map(|name| name.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or_default()
}

/// The folder of the project skill named `name` in the plane at `plane`: in its `skills/`, else
/// in its `skills.local/`, or `None` where neither holds one.
pub fn project_folder(plane: &Path, name: &str) -> Option<PathBuf> {
    [false, true]
        .into_iter()
        .find_map(|local| named_at(plane, &Whose::Project, local, name))
}

/// **`purlis skill grant <name> <grant>`** (#2767): writes `grant` as where the project skill
/// `name` reaches, and says its folder. Refused, writing nothing, on a project purlis opens
/// read-only, for a name no project skill has, and for a workspace the plane does not have, so a
/// typo never grants a name nobody has.
pub fn grant(plane: &Path, name: &str, grant: &Grant) -> Result<PathBuf, String> {
    crate::settings::writable(plane)?;
    if let Grant::Only(names) = grant {
        let held = crate::workspaces::Plane::open(plane);
        for ws in names {
            if !held.workspace(ws).is_ok_and(|one| one.dir().is_dir()) {
                return Err(format!(
                    "this project has no workspace {ws:?}, so nothing was granted: \
                     `purlis workspace list` lists them"
                ));
            }
        }
    }
    let folder = project_folder(plane, name).ok_or_else(|| no_project_skill(name))?;
    set_grant(&folder, grant)?;
    Ok(folder)
}

/// **Turns the project skill `name` off (`on` false) or back on in `workspace`** (#2767): its
/// `settings.skills.off`, through the Workspace level's own save. A workspace can only take
/// away what a grant gave, so a skill whose grant does not reach `workspace` is refused either
/// way, saying the grant that would. `Ok(false)` where it already was so, and nothing is written.
pub fn switch(plane: &Path, workspace: &str, name: &str, on: bool) -> Result<bool, String> {
    let held = crate::workspaces::Plane::open(plane);
    if !held
        .workspace(workspace)
        .is_ok_and(|one| one.dir().is_dir())
    {
        return Err(format!(
            "this project has no workspace {workspace:?}: `purlis workspace list` lists them"
        ));
    }
    let folder = project_folder(plane, name).ok_or_else(|| no_project_skill(name))?;
    let grant = grant_of(&folder).unwrap_or(Grant::Root);
    if !grant.reaches(workspace) {
        return Err(not_granted(name, workspace, &grant, on));
    }
    let mut off = turned_off(plane, workspace);
    let was = off.iter().any(|one| one == name);
    if was != on {
        return Ok(false);
    }
    if on {
        off.retain(|one| one != name);
    } else {
        off.push(name.to_owned());
    }
    set_turned_off(plane, workspace, off)?;
    Ok(true)
}

/// **Why the project skill `name`, granted `grant`, cannot be turned on (`on`) or off in
/// `workspace`**, which the grant does not reach: the grant that would. What `purlis skill grant
/// --on` and the Skill studio's switch both say (#2767, #2770).
pub fn not_granted(name: &str, workspace: &str, grant: &Grant, on: bool) -> String {
    let what = if on {
        "cannot be turned on there: a workspace only turns off what the project granted it"
    } else {
        "has nothing to turn off there"
    };
    format!(
        "{name} is not granted to {workspace}, so it {what}. Its grant is {grant}: a grant to \
         {workspace}, or to all, would reach it"
    )
}

/// Writes `off` as the project skills `workspace` turned off, through the Workspace level's own
/// save: none removes the list.
pub(crate) fn set_turned_off(
    plane: &Path,
    workspace: &str,
    off: Vec<String>,
) -> Result<(), String> {
    set_names_in_settings(
        plane,
        workspace,
        crate::settings::workspace::SKILLS_OFF,
        off,
    )
}

/// Writes `names` as `settings.skills.<key>` of the workspace `workspace`, through the Workspace
/// level's own save, or takes the key out for none.
pub(super) fn set_names_in_settings(
    plane: &Path,
    workspace: &str,
    key: &str,
    names: Vec<String>,
) -> Result<(), String> {
    let value = (!names.is_empty()).then_some(crate::settings::Value::List(names));
    set_in_settings(plane, workspace, key, value)
}

/// The workspace `workspace`'s `settings.skills.<key>` set to `value`, or taken out for none,
/// through the Workspace level's own save.
fn set_in_settings(
    plane: &Path,
    workspace: &str,
    key: &str,
    value: Option<crate::settings::Value>,
) -> Result<(), String> {
    let read = crate::settings::workspace::read_file(plane, workspace)?;
    let base = read.exists.then_some(read.text.as_str());
    let path = vec![
        crate::settings::Step::Key(crate::settings::workspace::SKILLS.to_owned()),
        crate::settings::Step::Key(key.to_owned()),
    ];
    crate::settings::workspace::save(
        plane,
        workspace,
        base,
        &[crate::settings::Edit { path, value }],
    )
    .map(|_| ())
    .map_err(|why| why.join(" "))
}

/// **Writes the workspace `workspace`'s `settings.skills.<key>`** as the text `text`, or takes
/// the key out for none, through the Workspace level's own save (#3692).
pub(super) fn set_text_in_settings(
    plane: &Path,
    workspace: &str,
    key: &str,
    text: Option<String>,
) -> Result<(), String> {
    set_in_settings(
        plane,
        workspace,
        key,
        text.map(crate::settings::Value::Text),
    )
}

fn no_project_skill(name: &str) -> String {
    format!(
        "no project skill is named {name:?}: a project skill is a folder in skills/ or \
         skills.local/ at the project's root, and `purlis skill list` lists them"
    )
}

/// **Share** (#2767): moves the local skill `name` of the level `at` (the plane root's, a
/// workspace's or a persona's) into that level's shared `skills/`, so the plane's save commits
/// it. Refused on a project purlis opens read-only, whose committed files it does not write.
pub fn share_here(plane: &Path, at: &Whose, name: &str) -> Result<Shared, String> {
    crate::settings::writable(plane)?;
    share(plane, at, name)
}

/// The `requires` feature of a project whose skills the `project-skills` fix moved from
/// `.claude/skills` into `skills/` (#2784): a build that has it hands every chat the project's
/// skills by their route, and copies no `.claude/skills` into a clone
/// ([`crate::doctor::fix::project_skills`]).
pub const PROJECT_SKILLS_FEATURE: &str = "project-skills";

/// **Whether the project's skills reach the chats of the project at `plane`** (ADR 0099 as
/// amended 2026-10-22, the dispatcher's ruling on #2784): where `studio`, the Skill studio's
/// flag, is on, and on every machine once the project requires [`PROJECT_SKILLS_FEATURE`]. The
/// flag shows the studio; the manifest says where the project's skills live. A project whose
/// skills moved out of `.claude/skills` gets no copy of it in a clone, so a teammate with the
/// flag off would otherwise start every chat without them.
pub fn reach_chats(plane: &Path, studio: bool) -> bool {
    studio || crate::compat::requires(plane, PROJECT_SKILLS_FEATURE)
}

/// [`reach_chats`], with this machine's flag ([`studio_on_here`]).
pub fn reach_chats_here(plane: &Path) -> bool {
    reach_chats(plane, studio_on_here())
}

/// The flag the Skill studio's slices land behind until its finish line (#2762, SK-23), and is
/// then removed. It hides nothing yet.
pub const STUDIO_FLAG: &str = "skill-studio";

/// The variable that turns [`STUDIO_FLAG`] on (`1`) or off (`0`), over what this machine says.
/// Any other value is not read.
pub const STUDIO_ENV: &str = "PURLIS_SKILL_STUDIO";

/// Whether [`STUDIO_FLAG`] is on: what this machine's store says
/// ([`crate::machine::Flags::skill_studio`], off unless turned on, on every channel), and
/// [`STUDIO_ENV`] decides over it.
pub fn studio_on(flags: &crate::machine::Flags, env: &dyn Fn(&str) -> Option<String>) -> bool {
    match crate::envvar::lookup(STUDIO_ENV, env).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => flags.skill_studio,
    }
}

/// **What the Skill studio and `purlis skill list` show** (SK-2): the skill set of a chat in the
/// plane at `plane`, at its root (`workspace` `None`) or in `workspace`, as `persona` or on none
/// (SK-5), with the built-in skills from `built_in`. Every skill with its level, and every one
/// left out with its reason. Read as a Claude Code chat's: the route is not what they show. A
/// harness skill a persona names is looked for in every harness the project's profiles run
/// ([`harnesses_used`]): there where any has it, unchecked where none has it and one cannot list
/// its plugin's skills, and left out only where none has it.
pub fn in_the_studio(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
) -> SkillSet {
    in_the_studio_on(built_in, plane, workspace, persona, Route::Plugin)
}

/// [`in_the_studio`] on `route`.
fn in_the_studio_on(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    route: Route,
) -> SkillSet {
    let env = crate::harness_plugin::Env::of(&[]);
    studio_set(built_in, plane, workspace, persona, route, Some(&env))
}

/// [`in_the_studio_on`], with the harness skills looked for under `env`, or taken as there for
/// `None` (nowhere to look): what `persona lint` asks with the home it was given (#2934).
pub(crate) fn studio_set(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    route: Route,
    env: Option<&crate::harness_plugin::Env<'_>>,
) -> SkillSet {
    let at = PlaneSkills {
        plane,
        workspace,
        repo: &[],
        own: &[],
        routed: None,
    };
    let here = persona.zip(env).map(|(_, env)| {
        harnesses_used(plane)
            .into_iter()
            .flat_map(|harness| on_machine(harness, env))
            .collect::<Vec<_>>()
    });
    // Not routed here: each harness's own set is, by its own budget ([`studio_list`]).
    ask(built_in, Some(at), persona, route, here.as_deref(), None)
}

/// **Every harness the project's profiles run**, in the registry's order, or Claude Code alone
/// for a project that offers none on this machine: what the studio checks a persona's harness
/// skills against.
pub fn harnesses_used(plane: &Path) -> Vec<crate::harness::Harness> {
    let kinds: Vec<String> = crate::personaprofile::offers_shown(plane)
        .into_iter()
        .map(|offer| offer.kind)
        .collect();
    harnesses_of(&kinds)
}

/// The harnesses profiles of `kinds` run, in the registry's order, or Claude Code alone for none.
fn harnesses_of(kinds: &[String]) -> Vec<crate::harness::Harness> {
    let used: Vec<crate::harness::Harness> = crate::harness::Harness::ALL
        .iter()
        .copied()
        .filter(|harness| {
            kinds
                .iter()
                .any(|kind| crate::harness::Harness::of_kind(kind) == Some(*harness))
        })
        .collect();
    if used.is_empty() {
        vec![crate::harness::Harness::ClaudeCode]
    } else {
        used
    }
}

/// **The route a chat's skills take, by its harness** as the chat names it in
/// [`crate::hookwire::HARNESS_ENV`] (ADR 0063 as amended 2026-10-20): a harness purlis ships
/// takes its own ([`Harness::skills`], a chat that names none being Claude Code's,
/// [`Harness::of_chat`]); a harness of `declarations` whose declaration (ADR 0073) says it takes
/// MCP servers ([`crate::harness_declaration::MCP_SERVERS`]) and which purlis has no adapter
/// for, so no skill format purlis can hand skills by, takes [`Route::Mcp`]. Any other has none.
pub fn route_of(
    harness: Option<&str>,
    declarations: &crate::harness_declaration::Declarations,
) -> Option<Route> {
    if let Some(shipped) = Harness::of_chat(harness) {
        return Some(shipped.skills());
    }
    declarations
        .get(harness?)
        .filter(|declared| {
            declared
                .capability(crate::harness_declaration::MCP_SERVERS)
                .holds()
        })
        .map(|_| Route::Mcp)
}

/// **Which copy of the skill a chat started as `skill`, a name as its harness gave it, is of**,
/// and the workspace the chat works in (SK-13): what a run's start carries, so a chat is shown
/// the runs of its own copies alone. The copy is the one the chat's set holds by that name
/// ([`purlis_skills::by_name`]), with the built-in skills purlis ships beside this binary; `None` for a
/// name the set does not hold, such as a harness's own skill.
pub fn whose(
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    skill: &str,
) -> runs::Whose {
    whose_with(built_in_here().as_deref(), plane, workspace, persona, skill)
}

/// [`whose`], with the built-in skills in `built_in`.
fn whose_with(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    skill: &str,
) -> runs::Whose {
    // A skill started in purlis's own plugin (`purlis:purlis-secrets`) is the built-in copy, whether
    // or not this binary has the bundle beside it: a plane skill never takes a built-in name.
    let built_in_by_name = skill
        .split_once(':')
        .is_some_and(|(plugin, _)| crate::names::PLUGIN_NAME.recognises(plugin));
    let level = if built_in_by_name {
        Some(runs::Level {
            origin: Origin::BuiltIn,
            local: false,
        })
    } else {
        // A skill has one name on every route, so which route reads the set does not matter.
        let set = of_a_chat(built_in, plane, workspace, persona, Route::Plugin);
        purlis_skills::by_name(&set, skill).map(|effective| runs::Level {
            origin: effective.origin,
            local: effective.local,
        })
    };
    runs::Whose {
        workspace: workspace.map(str::to_owned),
        level,
    }
}

/// **The workspace whose copy a run of `skill` at `level` is of, where that is not the chat's
/// own** (SK-5c, #6041): a chat in the plane at `plane`, at its root or in `workspace`, as
/// `persona`, whose `skills:` list names `workspaces/<ws>:<skill>`, holds `<ws>`'s copy where its
/// set does, since the copy the persona named by its workspace wins over the chat's own
/// workspace's (ADR 0099 as amended 2026-11-10). Read off the chat's set as [`whose`] reads the
/// level, so a named copy the set leaves out (a local copy git does not keep, a folder made while
/// a chat ran) is never said: the run is then of the copy the set holds. `None` for every other
/// run, whose copy, at the workspace level, is the chat's own workspace's. What a run's row
/// records and reads its content from.
pub fn named_copy_of(
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    level: runs::Level,
    skill: &str,
) -> Option<String> {
    if level.origin != Origin::Workspace {
        return None;
    }
    // Only a skill the persona names by another workspace can be one: no set is read for the rest.
    let named = names_of(plane, persona?).into_iter().any(|reference| {
        matches!(&reference, Reference::Workspace { workspace: ws, name }
            if name == skill && workspace != Some(ws.as_str()))
    });
    if !named {
        return None;
    }
    let set = of_a_chat(None, plane, workspace, persona, Route::Plugin);
    let held = purlis_skills::by_name(&set, skill)?;
    (held.origin == level.origin && held.local == level.local)
        .then(|| copy_workspace_of(plane, workspace, held))
        .flatten()
}

/// **The workspace whose copy `effective`, of the set of a chat in the plane at `plane`, at its
/// root or in `workspace`, is, where that is not the chat's own** (SK-5c, #6041): a workspace
/// skill its persona names by its workspace (`workspaces/<ws>:<name>`), read by its folder. `None`
/// for any other copy.
pub fn copy_workspace_of(
    plane: &Path,
    workspace: Option<&str>,
    effective: &Effective,
) -> Option<String> {
    if effective.origin != Origin::Workspace {
        return None;
    }
    let level = effective.skill.path.parent()?.parent()?;
    let rel = level
        .strip_prefix(plane)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    match purlis_skills::level_of_rel(&rel)?.0 {
        purlis_skills::Whose::Workspace(ws) if workspace != Some(ws.as_str()) => Some(ws),
        _ => None,
    }
}

/// **The skill set of one chat, as purlis's MCP server's skill tools work it out** (SK-13): a
/// chat in the plane at `plane`, at its root (`workspace` `None`) or in `workspace`, running as
/// `persona`, its skills taking `route`, with the built-in skills from `built_in`. The plane's
/// skills are in it: the tools are there only while the `skill-studio` flag lets the plane's
/// skills into a chat ([`studio_on`]). Worked out at each call, as the chat's place is.
pub fn of_a_chat(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    route: Route,
) -> SkillSet {
    let at = PlaneSkills {
        plane,
        workspace,
        repo: &[],
        own: &[],
        routed: None,
    };
    // The harness's own installed skills are the harness's to hand over, never these tools'.
    // Not routed: a skill a router hides is the chat's all the same (ADR 0102 §7).
    ask(built_in, Some(at), persona, route, None, None)
}

/// **One harness in the Skill studio** (SK-6, #2769): the skills from outside the plane it finds
/// itself, beside the plane's. Its plugins are its own to turn on or off (#3467): a plugin's
/// skills are listed read-only, under the plugin's name ([`purlis_skills::Owner::Plugin`]).
pub struct HarnessInTheStudio {
    pub harness: Harness,
    /// What a chat on it gets: the plane's skills ([`in_the_studio`]) with the ones from outside
    /// the plane ([`SkillSet::with_outside`]), each clash settled as this harness's route lets
    /// purlis settle it, with every clone's repo skills: the set of no one chat, so it is not
    /// routed ([`Self::at_the_root`] is).
    pub set: SkillSet,
    /// **What the studio's hidden marks preview** (#4215; ADR 0102 as amended 2026-10-31): the
    /// set of a chat at the workspace's root on it, routed as that chat's start routes it, by
    /// the built-in router. That chat is in no clone, so it holds no repo skill, and what the
    /// harness finds itself is beside it and counts against nothing.
    pub at_the_root: SkillSet,
    /// **What a chat started in each clone would list** (#4227): for each clone that holds a
    /// repo skill on for this harness, in the workspace's order, the set of a chat started in
    /// that clone's own folder, routed as that chat's start routes it, by the built-in router:
    /// [`Self::at_the_root`] with that clone's repo skills counted too. Worked out from what the
    /// list already read, so it reads nothing more.
    pub in_clones: Vec<ACloneSet>,
    /// The skills from outside the plane, with whose each is and how it switches.
    pub outside: Vec<OutsideSkill>,
    /// The skills of its plugins a new chat here would lack, each with its plugin (#4477).
    pub off_rows: Vec<(OutsideSkill, crate::harness_plugin::PluginOff)>,
    /// Those plugins.
    pub plugins_off: Vec<crate::harness_plugin::PluginOff>,
    /// Their studio rows (`outside_rows`): what the window and the command line list under
    /// the harness (SK-34).
    pub rows: Vec<StudioRow>,
    /// The studio rows of the plane's skills a repo of the workspace leaves out of a chat on it
    /// in that clone, each with why ([`purlis_skills::SkillSet::left_out_by_a_repo`], SK-53):
    /// the plane's own rows are a chat's in no clone, so this is where the loss is said.
    pub repo_left_out: Vec<StudioRow>,
    /// **The studio rows of the plane's skills a chat on it starts without because the harness
    /// has the same copy itself** (#5843; [`purlis_skills::SkillSet::without_copies_of`]), each
    /// naming the copy kept, as the chat's own start leaves them out (#5737).
    pub same_left_out: Vec<StudioRow>,
    /// **Its own catalogue, measured** ([`own_catalogue`], #3324): `None` where the list was read
    /// only for a count of needs ([`Reading::Needs`]), which shows no figure.
    pub own: Option<OwnCatalogue>,
}

/// **A chat started in one clone, on one harness, as its start routes it** (#4227).
pub struct ACloneSet {
    /// The clone, by its name in the workspace.
    pub clone: String,
    /// The repo skills it holds on for this harness, by name.
    pub repo_skills: Vec<String>,
    pub set: SkillSet,
}

/// **A clone a chat can be previewed in** (#4227): one that holds a repo skill on for some
/// harness, so a chat started there counts more than a chat at the workspace's root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClonePlace {
    /// The clone, by its name in the workspace.
    pub clone: String,
    /// How many repo skills it holds on, by name, on any harness.
    pub repo_skills: usize,
}

/// **What a harness's own catalogue holds** (#3324; ADR 0102 as amended 2026-10-31): the skills
/// it finds itself in the person's own folders and in its plugins, which it lists to its model
/// against its own limit (Codex keeps about 2% of the context for them). purlis's skill budget
/// counts only what purlis hands a chat (its built-in skills, the plane's, and the repo skills of
/// the clone it works in), and purlis never trims what it does not own, so this is a figure of
/// its own beside that budget, and counts against nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwnCatalogue {
    /// The skills it lists: each turned on for the project's chats, and not manual-only.
    pub skills: usize,
    /// Characters of what it lists of them, measured as purlis measures a chat's set on this
    /// harness ([`purlis_skills::budget::spent`]).
    pub chars: usize,
    /// Its manual-only skills, which it keeps out of the listing, each as it reads manual-only:
    /// by the frontmatter key where it reads that ([`ManualOnly::Read`]), else by a file of its
    /// own beside the `SKILL.md` ([`kept_manual_beside`]).
    pub manual: usize,
}

impl OwnCatalogue {
    /// **What a chat's budget line says of it** on the harness the person calls `title`, beside
    /// purlis's own figure: `Codex's own, not counted: 2 skills, 1,310 characters, 1 manual-only
    /// skill`. The window and `purlis skill list` say it in these words. `None` for a harness
    /// that finds none of its own.
    pub fn said(&self, title: &str) -> Option<String> {
        use crate::counts::{counted, plural};
        let manual = (self.manual > 0)
            .then(|| counted(self.manual, "manual-only skill", "manual-only skills"));
        let listed = (self.skills > 0).then(|| {
            format!(
                "{}, {} {}",
                counted(self.skills, "skill", "skills"),
                grouped(self.chars),
                plural(self.chars, "character", "characters")
            )
        });
        let parts: Vec<String> = listed.into_iter().chain(manual).collect();
        (!parts.is_empty()).then(|| format!("{title}'s own, not counted: {}", parts.join(", ")))
    }
}

/// `n` with its thousands set apart by commas, as the window writes a count (`1,310`).
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// **`harness`'s own catalogue** ([`OwnCatalogue`]) of `outside`, the skills from outside the
/// plane it finds: the person's own and its plugins' ([`Origin::Harness`]), each one turned off
/// for the project's chats, each one purlis could not read, and each of a plugin of purlis's own
/// left out. A repo's skills are not
/// in it: purlis's budget counts those already, as the chat's set holds them.
fn own_catalogue(harness: Harness, outside: &[OutsideSkill]) -> OwnCatalogue {
    let listed = own_listed(harness, outside);
    // Listed by the harness itself, each with its whole path where it lists paths.
    let spent = purlis_skills::budget::spent_listed(
        listed
            .iter()
            .map(|(one, said)| (&one.skill, said, purlis_skills::budget::ListedBy::Harness)),
        harness.skill_budget(),
    );
    OwnCatalogue {
        skills: spent.skills,
        chars: spent.chars,
        manual: spent.manual,
    }
}

/// **Whether `one`, a skill `harness` finds itself, is the person's and not purlis's**: purlis's
/// own plugins hold its built-in skills and the plane's it hands, and a plugin it pins off is in
/// no chat, so neither is the harness's own (#3324, #5736, #5737).
pub(crate) fn the_persons(harness: Harness, one: &OutsideSkill) -> bool {
    match &one.owner {
        Owner::Plugin(name) => {
            !crate::harness_plugin::purlis_s_own_named(harness.adapter().plugins(), name)
        }
        Owner::You | Owner::Repo(_) => true,
    }
}

/// The skills of `outside` in `harness`'s own catalogue ([`own_catalogue`]), each with what it
/// declares, manual-only read as the harness reads it.
fn own_listed(harness: Harness, outside: &[OutsideSkill]) -> Vec<(&OutsideSkill, Declared)> {
    let reads_the_key = harness.skill_frontmatter().manual == ManualOnly::Read;
    outside
        .iter()
        .filter(|one| one.origin == Origin::Harness && !one.off && one.unread.is_none())
        .filter(|one| the_persons(harness, one))
        .map(|one| {
            let mut said = declared(&one.skill);
            said.manual = (reads_the_key && said.manual)
                || kept_manual_beside(harness, (&one.root, &one.skill.path), one.origin);
            (one, said)
        })
        .collect()
}

/// **Who brings what to a chat's listing** (#5736): one part of what a harness lists, by whose
/// it is, and the characters it takes, measured as purlis measures a chat's set there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub who: Brings,
    pub chars: usize,
}

/// **Whose a [`Share`] is.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Brings {
    /// purlis: its built-in skills, the plane's and the repo's it hands the chat.
    Purlis,
    /// The person's own skills, in their folders for the harness.
    You,
    /// A plugin of the harness, by its name.
    Plugin(String),
}

impl std::fmt::Display for Brings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Purlis => f.write_str("purlis's skills"),
            Self::You => f.write_str("your own skills"),
            Self::Plugin(name) => write!(f, "plugin {name}"),
        }
    }
}

/// **`harness`'s own catalogue of `outside`, by whose it is** (#5736): what each plugin, and the
/// person's own folders, add to what the harness lists, largest first, ties by name. The parts
/// of [`own_catalogue`]'s characters.
pub fn own_shares(harness: Harness, outside: &[OutsideSkill]) -> Vec<Share> {
    let budget = harness.skill_budget();
    let mut shares: Vec<Share> = Vec::new();
    for (one, said) in own_listed(harness, outside) {
        let chars =
            purlis_skills::budget::spent(std::iter::once((&one.skill, &said)), budget).chars;
        if chars == 0 {
            continue;
        }
        let who = match &one.owner {
            Owner::Plugin(name) => Brings::Plugin(name.clone()),
            Owner::You | Owner::Repo(_) => Brings::You,
        };
        match shares.iter_mut().find(|share| share.who == who) {
            Some(share) => share.chars += chars,
            None => shares.push(Share { who, chars }),
        }
    }
    largest_first(&mut shares);
    shares
}

/// **A chat's listing past what its harness holds** (#5736): what it needs, what the harness
/// holds, and the biggest of who takes the room, which the chat's Skills view names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drops {
    /// The harness, as the person calls it.
    pub harness: &'static str,
    /// Characters the listing needs.
    pub needs: usize,
    /// Characters purlis lets the harness list before it drops descriptions: the limit it hands.
    pub holds: usize,
    /// Who takes the room, largest first: at most [`Drops::NAMED`].
    pub biggest: Vec<Share>,
}

impl Drops {
    /// How many of who takes the room are named.
    pub const NAMED: usize = 3;

    /// The listing on `harness` that `needs` more than it `holds`, from every one of `shares`.
    pub fn of(harness: &'static str, needs: usize, holds: usize, mut shares: Vec<Share>) -> Self {
        shares.retain(|share| share.chars > 0);
        largest_first(&mut shares);
        shares.truncate(Self::NAMED);
        Self {
            harness,
            needs,
            holds,
            biggest: shares,
        }
    }

    /// **What the chat's Skills view says of it**: what is dropped, by how much, who takes the
    /// most, and what to do.
    pub fn said(&self) -> String {
        let biggest: Vec<String> = self
            .biggest
            .iter()
            .map(|share| format!("{} ({})", share.who, grouped(share.chars)))
            .collect();
        format!(
            "{} drops some skill descriptions in this chat: its skills need {} characters, past \
             the {} purlis lets it list, so the model sees bare names for some. The most room \
             goes to {}. Turn some of these skills or plugins off for this workspace's chats.",
            self.harness,
            grouped(self.needs),
            grouped(self.holds),
            biggest.join(", "),
        )
    }
}

/// `shares` largest first, ties by what each is called.
pub(crate) fn largest_first(shares: &mut [Share]) {
    shares.sort_by(|a, b| {
        b.chars
            .cmp(&a.chars)
            .then_with(|| a.who.to_string().cmp(&b.who.to_string()))
    });
}

impl HarnessInTheStudio {
    /// **The clashes of a row this harness's chats in a repo start without**
    /// ([`Self::repo_left_out`], #3461): the repo's copy that took the plane copy's name. What
    /// `purlis skill list --json` and `show --json` put on that row, as they put each clash on
    /// the row of the copy purlis hands ([`StudioList::clashes_of`]), so a reader of either has
    /// whose copy won without reading the row's left-out line. None for a row left out because
    /// a clone could not be read whole.
    pub fn clashes_of_left_out<'a>(
        &'a self,
        row: &'a StudioRow,
    ) -> impl Iterator<Item = &'a Clash> + 'a {
        self.set.clashes.iter().filter(move |clash| {
            clash.outcome == Outcome::RepoWins
                && clash.name == row.name
                && clash.plane.origin == row.origin
                && clash.plane.local == row.local
        })
    }
}

/// **Every harness in the Skill studio** (SK-6, #2769), for a chat in the plane at `plane`, at
/// its root or in `workspace` (whose clones' own skills are listed), whose plane skills are
/// `set` ([`in_the_studio`]), or `set_on` a harness's own route where it names built-in skills
/// their own, for a persona whose `skills:` list says `names`, and with `env` read
/// for where each harness keeps its own: one per harness purlis knows, in the registry's order.
/// Read from the harnesses' own files, never written.
#[allow(clippy::too_many_arguments)]
fn harnesses_in_the_studio(
    set: &SkillSet,
    plane: &Path,
    workspace: Option<&str>,
    names: &[Reference],
    pins: &[String],
    env: &crate::harness_plugin::Env<'_>,
    known: &Known,
    reading: Reading,
) -> Vec<HarnessInTheStudio> {
    let choices = crate::harness_plugin::Choices::read_in(plane, workspace);
    let clones = workspace
        .and_then(|ws| crate::repos::clones(plane, ws).ok())
        .map(|clones| clones.repos)
        .unwrap_or_default();
    crate::harness_plugin::adapters()
        .filter_map(|adapter| {
            // Every adapter is a harness's ([`crate::harness_plugin::adapters`]).
            let harness = Harness::of_kind(adapter.harness())?;
            // What it finds itself, and what every clone holds for it.
            // What a new chat in this folder would have (#4477): a chat in front says its own.
            let folder = crate::harness_plugin::ChatFolder {
                cwd: Some(workspace.map_or_else(
                    || plane.to_path_buf(),
                    |ws| plane.join("workspaces").join(ws),
                )),
                reads_project: true,
            };
            let plugins_off = adapter.plugins_here(env, &folder).unwrap_or_default().off;
            let (own, off_rows) =
                crate::harness_plugin::harness_skills_split(adapter, env, &choices, &plugins_off);
            let repo = crate::harness_plugin::repo_skills(adapter, &choices, &clones);
            let route = harness.skills();
            let budget = budget_in(plane, workspace, harness);
            // Without each plane skill this harness has the same copy of, as a chat's start
            // leaves it out (#5737, #5843), so the preview lists the pair once.
            let persons: Vec<OutsideSkill> = own
                .iter()
                .filter(|one| the_persons(harness, one))
                .cloned()
                .collect();
            let set = set.clone().without_copies_of(&persons);
            let same = SkillSet {
                left_out: set
                    .left_out
                    .iter()
                    .filter(|left| matches!(left.reason, Reason::SameAs { .. }))
                    .cloned()
                    .collect(),
                ..SkillSet::default()
            };
            // A chat at the workspace's root, routed as its start routes it, by this harness's
            // own budget (SK-15; #4215): what the harness finds itself is beside the set and
            // counted in nothing, and the chat is in no clone, so no repo skill is in it.
            let at_the_root = as_a_start_routes(
                set.clone(),
                route,
                &own,
                Some(budget),
                || pins.to_vec(),
                None,
            );
            // A chat started in each clone that holds a repo skill on (#4227): the same, with
            // that clone's repo skills beside, as its start counts them.
            let in_clones = clones
                .iter()
                .filter_map(|clone| {
                    let mut here = own.clone();
                    let mut repo_skills = Vec::new();
                    for one in repo.iter().filter(
                        |one| matches!(&one.owner, Owner::Repo(name) if *name == clone.name),
                    ) {
                        if !one.off && !repo_skills.contains(&one.skill.name) {
                            repo_skills.push(one.skill.name.clone());
                        }
                        here.push(one.clone());
                    }
                    (!repo_skills.is_empty()).then(|| ACloneSet {
                        clone: clone.name.clone(),
                        repo_skills,
                        set: as_a_start_routes(
                            set.clone(),
                            route,
                            &here,
                            Some(budget),
                            || pins.to_vec(),
                            None,
                        ),
                    })
                })
                .collect();
            // Every clone's repo skills beside that, for their clashes, their rows and what a
            // repo leaves out: no one chat's set, so no routing.
            let set = SkillSet {
                routing: None,
                ..at_the_root
                    .clone()
                    .with_outside(route, repo.iter().cloned())
            };
            let mut outside = own;
            outside.extend(repo);
            let by_a_repo = SkillSet {
                left_out: set.left_out_by_a_repo().cloned().collect(),
                ..SkillSet::default()
            };
            let mut one = HarnessInTheStudio {
                harness,
                repo_left_out: rows_of(&by_a_repo, plane, names, reading),
                same_left_out: rows_of(&same, plane, names, reading),
                set,
                at_the_root,
                in_clones,
                own: (reading == Reading::Whole).then(|| own_catalogue(harness, &outside)),
                outside,
                off_rows,
                plugins_off,
                rows: Vec::new(),
            };
            one.rows = outside_rows(&one, plane, known, reading);
            // A repo skill is a chat's only in its own clone, so it is marked only there.
            for row in one.rows.iter_mut().filter(|row| row.left_out.is_none()) {
                if let Some(OutsideRow {
                    owner: Owner::Repo(repo),
                    ..
                }) = &row.outside
                {
                    let repo = repo.clone();
                    let own = one.in_clones.iter().filter(|clone| clone.clone == repo);
                    marked_in_clones(row, harness, own);
                }
            }
            Some(one)
        })
        .collect()
}

/// **The repo skills the harness of a chat started in `cwd` reads** (SK-6, #2769): those of the
/// checkout `cwd` is in ([`checkouts_of_chat`]), in `workspace` of the plane at `plane`, each
/// turned off where the project's choices say so. Nothing for a chat in no clone. The host's half:
/// it reads the checkout, and an adapter is handed the answer ([`PlaneSkills::repo`]).
pub fn repo_skills_of_chat(
    harness: Harness,
    plane: &Path,
    workspace: &str,
    cwd: &Path,
) -> Vec<OutsideSkill> {
    let mine = checkouts_of_chat(plane, workspace, cwd);
    if mine.is_empty() {
        return Vec::new();
    }
    let choices = crate::harness_plugin::Choices::read_in(plane, Some(workspace));
    crate::harness_plugin::repo_skills(harness.adapter().plugins(), &choices, &mine)
}

/// **The clones of `workspace` in the plane at `plane` a chat started in `cwd` works in**: each
/// whose own folder `cwd` is in, which the Skills view narrows a chat's repo skills to (#3462),
/// since its rows are read from those folders. None for a chat in no clone, and none for a chat in
/// a branch folder, whose skills are that branch's ([`checkouts_of_chat`]).
pub fn clones_of_chat(plane: &Path, workspace: &str, cwd: &Path) -> Vec<crate::repos::Repo> {
    let Ok(clones) = crate::repos::clones(plane, workspace) else {
        return Vec::new();
    };
    let here = resolved(cwd);
    clones
        .repos
        .into_iter()
        .filter(|repo| here.starts_with(resolved(&repo.path)))
        .collect()
}

/// **The checkouts a chat started in `cwd` has its harness read repo skills from**
/// ([`repo_skills_of_chat`]): each clone of `workspace` whose own folder `cwd` is in, or one of
/// whose branch folders it is in. A branch folder comes under its clone's name with its own path
/// (#4238): the harness reads the checkout it started in, whose skills are that branch's and not
/// the clone's.
pub fn checkouts_of_chat(plane: &Path, workspace: &str, cwd: &Path) -> Vec<crate::repos::Repo> {
    let Ok(clones) = crate::repos::clones(plane, workspace) else {
        return Vec::new();
    };
    let here = resolved(cwd);
    let branches = crate::worktree::root_of(&resolved(plane), workspace);
    clones
        .repos
        .into_iter()
        .filter_map(|repo| {
            let at = resolved(&repo.path);
            if here.starts_with(&at) {
                return Some(repo);
            }
            let path = branch_folder_of(&branches, &repo.name, &here)?;
            Some(crate::repos::Repo {
                name: repo.name,
                path,
            })
        })
        .collect()
}

/// **The Skills view's repo rows of a chat on `harness` started in `cwd`, where that is a branch
/// folder** (#4326): the skills its harness finds in that checkout, as [`outside_rows`] says them
/// and each under its clone's name. None for any other chat: the rows of one in a clone's own
/// folder are the studio's ([`studio_list`]), which reads that folder. Read only when the view
/// asks, never on a chat's open.
pub fn branch_folder_rows(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: &str,
    persona: Option<&str>,
    harness: Harness,
    cwd: &Path,
    env: &crate::harness_plugin::Env<'_>,
) -> Vec<StudioRow> {
    if !clones_of_chat(plane, workspace, cwd).is_empty() {
        return Vec::new();
    }
    let outside = repo_skills_of_chat(harness, plane, workspace, cwd);
    if outside.is_empty() {
        return Vec::new();
    }
    let route = harness.skills();
    let set = studio_set(built_in, plane, Some(workspace), persona, route, Some(env))
        .with_outside(route, outside.iter().cloned());
    let one = HarnessInTheStudio {
        harness,
        set,
        at_the_root: SkillSet::default(),
        in_clones: Vec::new(),
        outside,
        off_rows: Vec::new(),
        plugins_off: Vec::new(),
        rows: Vec::new(),
        repo_left_out: Vec::new(),
        same_left_out: Vec::new(),
        own: None,
    };
    // A checkout's path has its links resolved, so its folder is said from the resolved plane.
    outside_rows(
        &one,
        &resolved(plane),
        &Known::of(plane, built_in),
        Reading::Whole,
    )
}

/// `path` with its links resolved, or as it is where it cannot be.
fn resolved(path: &Path) -> std::path::PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// **The branch folder of the clone `name` that `here` is in**, under the workspace's
/// `branches` (`workspaces/<ws>/.worktrees`, wherever the clone is: ADR 0114 keeps them there),
/// as `<branches>/<repo>/<piece>`, or `None`. Both paths are resolved already, so a link anywhere
/// in the layout, `.worktrees` included, has `here` somewhere else and answers `None`. Worked out from the path and the one `.git` beside it, as [`crate::repos::clones`]
/// looks at each clone's: no git is asked, for this runs on a chat's open. A linked worktree's
/// `.git` is a file; a folder without one is not where a harness stops looking for its repo.
fn branch_folder_of(branches: &Path, name: &str, here: &Path) -> Option<std::path::PathBuf> {
    let pieces = branches.join(name);
    let piece = here.strip_prefix(&pieces).ok()?.components().next()?;
    let folder = pieces.join(piece);
    std::fs::symlink_metadata(folder.join(".git"))
        .is_ok_and(|git| git.is_file())
        .then_some(folder)
}

/// One skill as the Skill studio and `purlis skill list` and `show` show it: every copy of a name,
/// the one a chat gets and each left out with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioRow {
    /// Its name, or its folder's where it names none.
    pub name: String,
    /// The label of the source it was installed from, where it was: `mattpocock` (ADR 0100, amended
    /// 2026-11-01). For a person's lists, and never told to a chat.
    pub source_label: Option<String>,
    pub origin: Origin,
    /// Whether it is a local skill, kept on this machine in its level's `skills.local/` (#2767).
    pub local: bool,
    /// Where a project skill reaches (`root`, `all`, or the workspaces' names), or `None` for a
    /// skill of another level. A grant that cannot be read reaches the root alone, and says so
    /// in the left-out line of a workspace's chat.
    pub grant: Option<String>,
    /// Why a chat does not get it, in one line, or `None` where it does.
    pub left_out: Option<String>,
    /// What it does: its `description`, empty for a copy left out.
    pub description: String,
    /// Its folder, relative to the plane where it is inside it; empty for a harness skill.
    pub folder: String,
    /// How a persona's `skills:` list names it (SK-5): `purlis:<name>` for a built-in skill,
    /// `<plugin>:<name>` for a plugin's, `workspaces/<ws>:<name>` for another workspace's the
    /// persona names by its workspace (SK-5a, #2933), else its name.
    pub written: String,
    /// Whether the persona the set is a chat as names it in its `skills:` list.
    pub named: bool,
    /// A harness skill the persona names that purlis could not check this machine for: its
    /// plugin's skills cannot be listed.
    pub unchecked: bool,
    /// For a skill from outside the plane (SK-6, #2769): whose it is, and how its harness can
    /// leave it out. `None` for the plane's and the built-in skills.
    pub outside: Option<OutsideRow>,
    /// For a skill left out because a chat could have made its level's folder (SK-9): that
    /// folder, relative to the plane, which the person may accept ([`levels::accept`]).
    pub accept: Option<String>,
    /// Its compatibility badge on each harness that would load it (SK-8, #2771): every harness
    /// for a skill a chat gets from purlis, its own harness for one from outside the plane, and
    /// none for a skill left out.
    pub compat: Vec<HarnessCompat>,
    /// What the built-in lints say of a skill a chat gets, as anywhere but the editor says it
    /// (SK-8): that it widens the chat, a skill it names there is none of, a program it calls
    /// that this machine lacks, a script it names that its folder lacks. Filled for a skill from
    /// outside the plane, and by [`studio_list`] for the plane's own too (#3780). Empty for the
    /// built-in skills, which nobody here edits, and for a copy left out.
    pub lint: Vec<String>,
    /// Its lifecycle state (SK-19, #2782): in use, deprecated or archived. Always in use for a
    /// skill that is not the plane's, and for one whose file beside it cannot be read.
    pub lifecycle: Lifecycle,
    /// Who looks after it, informational (SK-19). Empty for a skill that is not the plane's.
    pub owners: Vec<String>,
    /// Each harness whose chat a router hid it from the listing of, and why (SK-15, ADR 0102
    /// §7), each by that harness's own budget: the chat still has it, and loads it with
    /// `skill_load`. Empty where every harness lists it.
    pub hidden: Vec<HiddenOn>,
    /// Whether the chat's workspace or persona pins it, so no router hides it (ADR 0102 §4).
    pub pinned: bool,
    /// **Each clone whose chat a router hid it from, on each harness** (#4227): what the studio
    /// marks once that clone is chosen as where the chat starts, routed as that chat's start
    /// routes it, with the clone's repo skills counted too ([`HarnessInTheStudio::in_clones`]).
    /// A repo skill is marked only in its own clone. Empty where every such chat lists it.
    pub hidden_in: Vec<HiddenIn>,
    /// **Each clone whose repo copy a chat there takes in place of this plane skill**, on each
    /// harness (#4227): what the studio says of it once that clone is chosen.
    pub replaced_in: Vec<InAClone>,
}

/// **A skill a router hid on one harness's chats** (SK-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenOn {
    pub harness: Harness,
    pub hidden: Hidden,
}

/// **A skill a router hid on one harness's chats started in one clone** (#4227).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenIn {
    /// The clone, by its name in the workspace.
    pub clone: String,
    pub harness: Harness,
    pub hidden: Hidden,
}

/// **One harness's chats started in one clone** (#4227).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InAClone {
    /// The clone, by its name in the workspace.
    pub clone: String,
    pub harness: Harness,
}

/// What a studio row says of a skill from outside the plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideRow {
    pub owner: Owner,
    pub switch: Switch,
}

/// **The studio's rows of the skills from outside the plane `harness` finds** (SK-6, #2769),
/// each by the name the harness knows it by, on or left out as its set says, with whose it is
/// and how it switches. In the order they were found.
fn outside_rows(
    harness: &HarnessInTheStudio,
    plane: &Path,
    known: &Known,
    reading: Reading,
) -> Vec<StudioRow> {
    let title = harness.harness.adapter().plugins().title();
    harness
        .outside
        .iter()
        .map(|found| (found, None))
        .chain(
            harness
                .off_rows
                .iter()
                .map(|(found, plugin)| (found, Some(plugin.said(title, false)))),
        )
        .map(|(found, plugin_off)| {
            let folder = found.skill.path.parent().unwrap_or(&found.skill.path);
            let left_out = plugin_off.or_else(|| {
                harness
                    .set
                    .left_out
                    .iter()
                    .find(|l| l.name == found.id && l.origin == found.origin && l.folder == folder)
                    .map(|l| l.reason.to_string())
            });
            // One purlis did not read is never linted or badged (SK-44): its description says why.
            let (compat, lint) = if left_out.is_none() && found.unread.is_none() {
                (
                    if reading == Reading::Whole {
                        badges(
                            (&found.root, &found.skill.path),
                            found.origin,
                            &[harness.harness],
                        )
                    } else {
                        Vec::new()
                    },
                    outside_lint(known, found),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            StudioRow {
                source_label: None,
                name: found.id.clone(),
                origin: found.origin,
                local: false,
                grant: None,
                left_out,
                description: found.skill.description.clone(),
                folder: folder
                    .strip_prefix(plane)
                    .unwrap_or(folder)
                    .to_string_lossy()
                    .into_owned(),
                written: found.id.clone(),
                named: false,
                unchecked: false,
                outside: Some(OutsideRow {
                    owner: found.owner.clone(),
                    switch: found.switch.clone(),
                }),
                accept: None,
                compat,
                lint,
                lifecycle: Lifecycle::Active,
                owners: Vec::new(),
                hidden: Vec::new(),
                pinned: false,
                hidden_in: Vec::new(),
                replaced_in: Vec::new(),
            }
        })
        .collect()
}

/// **What the built-in lints check a skill against** (SK-44, #3133): the names of the plane's
/// skills, every level's, and of the built-in ones. Read once per list, never once per skill
/// linted: a clone's skills cost one read of the plane, whatever their number. And what is left
/// of the bytes the list reads of skills' files for its lints (#3459).
struct Known {
    plane: std::collections::HashSet<String>,
    built_in: std::collections::HashSet<String>,
    /// The bytes of skills' other files the list may still read for its lints, of
    /// [`purlis_skills::MOST_LIST_BYTES`], once for the skills from outside the plane and once
    /// for the plane's own: each lint reads at most
    /// [`purlis_skills::MOST_LINT_BYTES`] of them, and spends them here.
    reads: std::cell::Cell<u64>,
}

impl Known {
    /// What the plane at `plane` and the built-in skills in `built_in`, the bundle's `skills/`,
    /// have: the same built-in skills the set beside it is worked out with.
    fn of(plane: &Path, built_in: Option<&Path>) -> Self {
        // Every level, each persona's among them (SK-32).
        Self {
            plane: verbs::Level::every(plane)
                .iter()
                .filter_map(|level| level.dir(plane))
                .flat_map(|dir| read(&dir))
                .map(|skill| skill.name)
                .collect(),
            built_in: built_in_names(built_in).into_iter().collect(),
            reads: std::cell::Cell::new(purlis_skills::MOST_LIST_BYTES),
        }
    }
}

/// **The live lint of the skill `name` at `level` of the plane at `plane`, as its `SKILL.md`
/// would say `text`** (SK-8, #2771): every finding of the built-in lints
/// ([`purlis_skills::BuiltInLints`]), checked against the plane's skills, the built-in ones and
/// this machine's programs, with the skill's other files read where it is already there. The one
/// lint the editor and the command line show; a save waits only on a finding that
/// [`LintLevel::Blocks`].
pub fn lint(plane: &Path, level: &verbs::Level, name: &str, text: &str) -> Vec<Finding> {
    lint_with(plane, level, name, text, &[])
}

/// [`lint`], and then what each of `more` finds: the lints of the extensions that declare
/// `skill-lint` ([`studio::Studio::lints`]), asked through the interface purlis's own answers by
/// (ADR 0101 §1). Theirs follow purlis's, and only warn.
pub fn lint_with(
    plane: &Path,
    level: &verbs::Level,
    name: &str,
    text: &str,
    more: &[&dyn purlis_skills::SkillLint],
) -> Vec<Finding> {
    let path = verbs::text_of(plane, level, name)
        .ok()
        .map(|(path, _)| path);
    let known = Known::of(plane, built_in_here().as_deref());
    linted(
        &known,
        path.as_deref().map(|path| (plane, path)),
        name,
        text,
        level.origin(),
        None,
        more,
    )
}

/// **What the built-in lints say of a skill from outside the plane** (SK-8): a harness or repo
/// skill, read where it lies by the one reader that follows no link, each finding as anywhere
/// but the editor says it ([`Finding::shown`]). What its studio row shows.
fn outside_lint(known: &Known, skill: &OutsideSkill) -> Vec<String> {
    let findings =
        match purlis_skills::read_skill_md_of(&skill.root, &skill.skill.path, skill.origin) {
            Ok(text) => linted(
                known,
                Some((&skill.root, &skill.skill.path)),
                &skill.skill.name,
                &text,
                skill.origin,
                match &skill.owner {
                    Owner::Plugin(plugin) => Some(plugin.as_str()),
                    Owner::You | Owner::Repo(_) => None,
                },
                &[],
            ),
            Err(why) => vec![Finding {
                severity: purlis_skills::Severity::Warns,
                lint: purlis_skills::Lint::Refused(why),
            }],
        };
    findings.iter().filter_map(Finding::shown).collect()
}

/// The built-in lints of the skill `name` from `origin`, whose `SKILL.md` says `text` and, where
/// it is already there, lies at `skill_md`: checked against the `known` skills and this
/// machine's programs, with its other files read as far as the budgets go ([`read_within`]),
/// and a finding where any were left unread for them. `skill_md` is the root its folder is held
/// from, and the path. `plugin` is the plugin a
/// harness skill comes in ([`purlis_skills::SkillFiles::plugin`]).
#[allow(clippy::too_many_arguments)]
fn linted(
    known: &Known,
    skill_md: Option<(&Path, &Path)>,
    name: &str,
    text: &str,
    origin: Origin,
    plugin: Option<&str>,
    more: &[&dyn purlis_skills::SkillLint],
) -> Vec<Finding> {
    let mut one = built_in_linted(
        known,
        skill_md,
        name,
        std::borrow::Cow::Borrowed(text),
        origin,
        plugin,
    );
    let theirs: Vec<Finding> = more
        .iter()
        .flat_map(|lint| lint.findings(&one.files()))
        .collect();
    one.findings.extend(theirs);
    one.findings
}

/// **A skill's files as a lint reads them, and what the built-in lints found in them**
/// ([`built_in_linted`]): held so that a list hands every skill's files to each extension's lint
/// in one go ([`purlis_skills::SkillLint::findings_of_each`], #4195).
struct BuiltInLinted<'a> {
    name: &'a str,
    text: std::borrow::Cow<'a, str>,
    others: Vec<(String, String)>,
    listed: Option<Vec<String>>,
    origin: Origin,
    plugin: Option<&'a str>,
    findings: Vec<Finding>,
}

impl BuiltInLinted<'_> {
    fn files(&self) -> purlis_skills::SkillFiles<'_> {
        purlis_skills::SkillFiles {
            name: self.name,
            text: &self.text,
            others: &self.others,
            origin: self.origin,
            plugin: self.plugin,
            listed: self.listed.as_deref(),
        }
    }
}

/// [`linted`]'s built-in lints alone, with the files they read kept for the lints after them.
fn built_in_linted<'a>(
    known: &Known,
    skill_md: Option<(&Path, &Path)>,
    name: &'a str,
    text: std::borrow::Cow<'a, str>,
    origin: Origin,
    plugin: Option<&'a str>,
) -> BuiltInLinted<'a> {
    use purlis_skills::SkillLint;
    // Read through the skill's folder held from its root, never through a link (SK-36).
    let folder =
        skill_md.and_then(|(root, path)| purlis_skills::SkillFolder::open(root, path).ok());
    // Every file of it by its path inside it, `/` between its parts, text or not (#3780).
    let listed: Option<Vec<(std::path::PathBuf, String)>> = folder.as_ref().map(|folder| {
        folder
            .entries()
            .into_iter()
            .filter_map(|entry| match entry {
                purlis_skills::Entry::File(rel) => {
                    let said = rel
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/");
                    Some((rel, said))
                }
                purlis_skills::Entry::Folder(_) => None,
            })
            .collect()
    });
    let (others, unread) = folder
        .as_ref()
        .zip(listed.as_ref())
        .map(|(folder, listed)| read_within(known, folder, listed, origin))
        .unwrap_or_default();
    // Only the plane's own skill is checked for the scripts it names: a chat is handed its folder,
    // so its `scripts/` is that folder's. A repo's or a harness's skill may mean the repo's own.
    let listed: Option<Vec<String>> = listed
        .filter(|_| origin.of_the_plane())
        .map(|listed| listed.into_iter().map(|(_, said)| said).collect());
    let mut one = BuiltInLinted {
        name,
        text,
        others,
        listed,
        origin,
        plugin,
        findings: Vec::new(),
    };
    let mut findings = purlis_skills::BuiltInLints {
        namespace: LINKED_PLUGIN,
        plane: &known.plane,
        built_in: &known.built_in,
        has: &crate::programs::on_path,
    }
    .findings(&one.files());
    // The listing stops at a link and at its depth and number of files: a script past them that
    // is there after all is no finding.
    if let Some(dir) =
        skill_md.and_then(|(root, path)| root.join(path).parent().map(Path::to_owned))
    {
        findings.retain(|one| match &one.lint {
            purlis_skills::Lint::NoSuchScript(said) => dir.join(said).symlink_metadata().is_err(),
            _ => true,
        });
    }
    findings.extend(unread);
    one.findings = findings;
    one
}

/// **The text of each of `listed`, the files of a skill from `origin` in `folder`, as far as
/// the budgets go** (#3459): each of at most [`purlis_skills::MOST_BYTES`], read with a hard
/// link where its `SKILL.md` is ([`purlis_skills::held::HardLinks::of`]), and all of them at
/// most [`purlis_skills::MOST_LINT_BYTES`] and what is left of the list's ([`Known::reads`]),
/// which they spend. A file that is not text costs what was read of it too. The finding that
/// says how many were left unread for a budget, where any were.
fn read_within(
    known: &Known,
    folder: &purlis_skills::SkillFolder,
    listed: &[(PathBuf, String)],
    origin: Origin,
) -> (Vec<(String, String)>, Option<Finding>) {
    use purlis_skills::{MOST_LINT_BYTES, ReadBudget, held::NotRead};
    let hard_links = purlis_skills::held::HardLinks::of(origin);
    let had = known.reads.get();
    let past = if MOST_LINT_BYTES <= had {
        ReadBudget::Lint
    } else {
        ReadBudget::List
    };
    let mut left = MOST_LINT_BYTES.min(had);
    let mut others = Vec::new();
    let mut unread = 0;
    for (rel, said) in listed {
        if left == 0 {
            unread += 1;
            continue;
        }
        let most = purlis_skills::MOST_BYTES.min(left);
        let read = folder.read_counted(rel, most, hard_links);
        left = left.saturating_sub(read.read);
        match read.text {
            Ok(text) => others.push((said.clone(), text)),
            // Larger than what is left: left for the budget, or one too large to read anyway,
            // which the lint does not tell apart without reading it.
            Err(NotRead::TooLarge) if most < purlis_skills::MOST_BYTES => unread += 1,
            Err(_) => {}
        }
    }
    known
        .reads
        .set(had.saturating_sub(MOST_LINT_BYTES.min(had) - left));
    let said = (unread > 0).then_some(Finding {
        severity: purlis_skills::Severity::Warns,
        lint: purlis_skills::Lint::FilesUnread {
            files: unread,
            past,
        },
    });
    (others, said)
}

/// **A skill's compatibility badge on one harness** (SK-8, #2771): what the studio draws for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessCompat {
    pub harness: Harness,
    pub compat: Compat,
}

/// **A file a harness reads beside a `SKILL.md` to keep a skill it finds itself out of its
/// model's choice** (SK-39), as its adapter says ([`Harness::manual_beside`]).
#[derive(Debug, Clone, Copy)]
pub struct ManualBeside {
    /// Its path inside the skill's folder.
    pub file: &'static str,
    /// Whether a text of it says the skill is manual-only, failing closed: `false` for anything
    /// the harness might not read so.
    pub says: fn(&str) -> bool,
}

/// The badges of the skill from `origin` whose `SKILL.md` is at `path` on each of `harnesses`
/// ([`purlis_skills::compat`]), read by the one reader that follows no link: one that cannot be
/// read is refused, or, from outside the plane, may widen the chat. A skill the harness finds
/// itself is manual-only where the file its harness reads beside it says so
/// ([`kept_manual_beside`]).
fn badges(
    (root, path): (&Path, &Path),
    origin: Origin,
    harnesses: &[Harness],
) -> Vec<HarnessCompat> {
    let text = purlis_skills::read_skill_md_of(root, path, origin);
    harnesses
        .iter()
        .map(|harness| HarnessCompat {
            harness: *harness,
            compat: match &text {
                Ok(text) => {
                    let badge = compat(text, origin, &harness.skill_frontmatter());
                    let badge = if kept_manual_beside(*harness, (root, path), origin) {
                        badge.kept_manual()
                    } else {
                        badge
                    };
                    // A plane skill a router may leave out of a chat's list is pointed at
                    // only through a prompt hook (SK-15c).
                    if origin.of_the_plane() && !harness.prompt_hook() {
                        badge.without_a_pointer()
                    } else {
                        badge
                    }
                }
                Err(why) => Compat::refused(why.clone(), origin),
            },
        })
        .collect()
}

/// **Whether `harness` keeps the skill from `origin` whose `SKILL.md` is at `path` under `root`
/// out of its model's choice by a file of its own beside it** (SK-39): only a skill it finds
/// itself, never one purlis hands it, which it does not read so. The file is read through the
/// skill's folder held from its root, never through a link, with a hard link where its
/// `SKILL.md` is read so (#3459), and at most [`purlis_skills::MOST_BYTES`] of it: one that
/// cannot be read so says nothing.
fn kept_manual_beside(harness: Harness, (root, path): (&Path, &Path), origin: Origin) -> bool {
    let Some(beside) = harness.manual_beside() else {
        return false;
    };
    if origin.handed() {
        return false;
    }
    purlis_skills::SkillFolder::open(root, path)
        .ok()
        .and_then(|folder| {
            folder.read_of(Path::new(beside.file), purlis_skills::MOST_BYTES, origin)
        })
        .is_some_and(|text| (beside.says)(&text))
}

/// **Each studio row of a harness skill a persona names, with its badge and lint on every
/// harness that finds it** (SK-8): the rows [`studio_rows`] draws from a persona's `skills:`
/// list carry no file of their own, so the skill each harness found by that name gives them one.
fn with_harness_badges(rows: &mut [StudioRow], harnesses: &[HarnessInTheStudio], known: &Known) {
    let found: Vec<(Harness, &[OutsideSkill])> = harnesses
        .iter()
        .map(|one| (one.harness, one.outside.as_slice()))
        .collect();
    badge_named(rows, &found, known);
}

/// [`with_harness_badges`], with what each harness found.
fn badge_named(rows: &mut [StudioRow], found: &[(Harness, &[OutsideSkill])], known: &Known) {
    for row in rows
        .iter_mut()
        .filter(|row| row.origin == Origin::Harness && row.outside.is_none())
    {
        for (harness, outside) in found {
            if let Some(skill) = outside
                .iter()
                .find(|skill| skill.id == row.name && skill.unread.is_none())
            {
                row.compat.extend(badges(
                    (&skill.root, &skill.skill.path),
                    skill.origin,
                    &[*harness],
                ));
                if row.lint.is_empty() {
                    row.lint = outside_lint(known, skill);
                }
            }
        }
    }
}

/// **Everything the Skill studio lists for one chat** (SK-34, #3008): the rows of the plane's
/// and the built-in skills (`studio_rows`, each badged on the harnesses that find a copy of
/// it), and each harness with the skills it finds itself and their rows
/// (`harnesses_in_the_studio`). What the window and `purlis skill list` both list, so the two
/// never disagree (spec #2762 decision 26).
pub struct StudioList {
    pub rows: Vec<StudioRow>,
    pub harnesses: Vec<HarnessInTheStudio>,
    /// The harnesses the project or this machine declares that take no skills at all (SK-30),
    /// each with its one line ([`not_supported`]).
    pub not_supported: Vec<NotSupported>,
}

/// **A declared harness skills are not supported on** (SK-30, #2985; decision 18: nothing is
/// silently half-applied): one purlis ships no adapter for, so it has no skill format purlis can
/// hand skills by, and whose declaration says it takes no MCP servers, so the fallback route
/// ([`Route::Mcp`]) cannot reach it either. Its chats get no skills, and the studio, its badge
/// and the chat say so in [`Self::said`]'s words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotSupported {
    /// The word a profile's `kind` names it by.
    pub name: String,
    /// What the person calls it.
    pub title: String,
    /// The one line: why its chats get no skills.
    pub said: String,
}

/// [`NotSupported`] of `declared`, or `None` where its chats can get skills: a harness purlis
/// ships, or one that takes MCP servers, which the fallback route reaches, as [`route_of`] says.
pub fn not_supported_on(
    declared: &crate::harness_declaration::Declaration,
) -> Option<NotSupported> {
    if Harness::of_kind(&declared.name).is_some() || declared.replaces().is_some() {
        return None;
    }
    if declared
        .capability(crate::harness_declaration::MCP_SERVERS)
        .holds()
    {
        return None;
    }
    Some(NotSupported {
        name: declared.name.clone(),
        title: declared.title.clone(),
        said: format!(
            "Skills are not supported on {}: it has no skill format purlis can hand skills \
             by, and its declaration does not say it takes MCP servers, so its chats get no \
             skills.",
            declared.title
        ),
    })
}

/// **Every declared harness skills are not supported on** ([`not_supported_on`]), in the order
/// they are declared.
pub fn not_supported(declarations: &crate::harness_declaration::Declarations) -> Vec<NotSupported> {
    declarations.added().filter_map(not_supported_on).collect()
}

impl StudioList {
    /// **The clashes of a plane or built-in row** (SK-46, #3149; decision 51): each skill from
    /// outside the plane with its name, harness by harness, as the studio marks the row of the
    /// copy purlis hands. What `purlis skill list` and the window both say of it, each in
    /// [`clash_said`]'s words. A row left out (a twin at the same level) is no copy purlis hands,
    /// so it has none.
    pub fn clashes_of<'a>(
        &'a self,
        row: &'a StudioRow,
    ) -> impl Iterator<Item = (Harness, &'a Clash)> + 'a {
        let handed = row.left_out.is_none();
        self.harnesses
            .iter()
            .filter(move |_| handed)
            .flat_map(move |one| {
                one.set
                    .clashes
                    .iter()
                    .filter(move |clash| {
                        clash.name == row.name
                            && clash.plane.origin == row.origin
                            && clash.plane.local == row.local
                    })
                    .map(move |clash| (one.harness, clash))
            })
    }
}

/// **The clones a chat can be previewed in** (#4227), of `harnesses`: each that holds a repo
/// skill on for some harness, in the workspace's order, with how many it holds by name. A clone
/// that holds none is no place of its own: a chat there lists what a chat at the root lists.
pub fn clones_with_repo_skills(harnesses: &[HarnessInTheStudio]) -> Vec<ClonePlace> {
    let mut places: Vec<(String, Vec<&str>)> = Vec::new();
    for clone in harnesses.iter().flat_map(|one| one.in_clones.iter()) {
        let at = match places.iter().position(|(name, _)| *name == clone.clone) {
            Some(at) => at,
            None => {
                places.push((clone.clone.clone(), Vec::new()));
                places.len() - 1
            }
        };
        for name in &clone.repo_skills {
            if !places[at].1.contains(&name.as_str()) {
                places[at].1.push(name);
            }
        }
    }
    places
        .into_iter()
        .map(|(clone, names)| ClonePlace {
            clone,
            repo_skills: names.len(),
        })
        .collect()
}

/// **A clash as the studio and `purlis skill list` say it** (SK-46, #3149; ADR 0099 §3): whose
/// the other copy is, and what a chat on `harness` there gets. One sentence, said on the row of
/// purlis's copy, so the window and the command line never disagree.
pub fn clash_said(harness: Harness, clash: &Clash) -> String {
    let title = harness.title();
    let whose = match &clash.owner {
        Owner::Repo(repo) => format!("the repo {repo}"),
        Owner::You => format!("your own {title} skills"),
        Owner::Plugin(plugin) => format!("{plugin} in {title}"),
    };
    match clash.outcome {
        Outcome::RepoWins => format!(
            "{whose} has a skill of this name too, and {title} chats there get the repo's copy \
             alone"
        ),
        Outcome::EitherOne => format!(
            "{whose} has a skill of this name too, and {title} chats there get both under one \
             name and may use either: rename that one"
        ),
        Outcome::BothLoad => {
            format!("{whose} has a skill of this name too, and a chat there gets both")
        }
    }
}

/// **The studio's list for a chat in the plane at `plane`** (SK-34): at its root or in
/// `workspace`, as `persona` or on none, with the built-in skills in `built_in` and `env` read
/// for where each harness keeps its own. Read only.
pub fn studio_list(
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    env: &crate::harness_plugin::Env<'_>,
) -> StudioList {
    studio_list_for(
        Reading::Whole,
        built_in,
        plane,
        workspace,
        persona,
        env,
        &[],
    )
}

/// **The sources of the skills a chat's place sees installed** (ADR 0100, amended 2026-11-01):
/// what a person's lists label a skill with.
pub struct SourceLabels {
    locked: Vec<source::Locked>,
    workspace: Option<String>,
    persona: Option<String>,
}

impl SourceLabels {
    /// Those of the plane at `plane`, for a chat's `workspace` and `persona`. A lockfile that
    /// cannot be read labels nothing, and its own reader says why.
    pub fn of(plane: &Path, workspace: Option<&str>, persona: Option<&str>) -> SourceLabels {
        SourceLabels {
            locked: source::lock::every(plane)
                .0
                .into_iter()
                .map(|(_, one)| one)
                .collect(),
            workspace: workspace.map(str::to_owned),
            persona: persona.map(str::to_owned),
        }
    }

    /// The label of the skill `name` of `origin`, if it was installed from a source.
    pub fn of_skill(&self, name: &str, origin: Origin, local: bool) -> Option<String> {
        self.of_copy(name, origin, local, None)
    }

    /// The label of the studio's row `row`: of the copy it is, another workspace's that its
    /// persona names by its workspace included (SK-5c, #6041).
    pub fn of_row(&self, row: &StudioRow) -> Option<String> {
        self.of_copy(
            &row.name,
            row.origin,
            row.local,
            row.copy_workspace().as_deref(),
        )
    }

    /// The label of the skill a chat's set holds as `effective`, in the plane at `plane`: of
    /// the copy it is, another workspace's that its persona names by its workspace included
    /// ([`copy_workspace_of`], SK-5c, #6041).
    pub fn of_effective(&self, plane: &Path, effective: &Effective) -> Option<String> {
        let of = copy_workspace_of(plane, self.workspace.as_deref(), effective);
        self.of_copy(
            &effective.skill.name,
            effective.origin,
            effective.local,
            of.as_deref(),
        )
    }

    /// The label of the skill `name` of `origin`, at the workspace level `of`'s copy where it
    /// is not the chat's own.
    fn of_copy(&self, name: &str, origin: Origin, local: bool, of: Option<&str>) -> Option<String> {
        let level = match origin {
            Origin::Project => verbs::Level::project(),
            Origin::Workspace => verbs::Level::workspace(of.or(self.workspace.as_deref())?),
            Origin::Persona => verbs::Level::persona(self.persona.as_deref()?),
            _ => return None,
        }
        .local(local);
        self.locked
            .iter()
            .find(|one| one.is(&level, name))
            .map(|one| one.source.label())
    }
}

/// **What a studio list is read for** (#3781).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Everything the studio draws.
    Whole,
    /// Only what Needs you's items are worked out from, for a count of them: every row, with
    /// what is left out and why, and the lints and clashes the items read; no badge, no
    /// router's word and no lint of a harness skill a persona names, which no item reads. Its
    /// items are the whole list's.
    Needs,
}

/// [`studio_list`], read for `reading`, with the plane's own skills linted by `more` too: the
/// extensions' lints as a list asks them ([`studio::Studio::list_lints`], #3940).
pub fn studio_list_for(
    reading: Reading,
    built_in: Option<&Path>,
    plane: &Path,
    workspace: Option<&str>,
    persona: Option<&str>,
    env: &crate::harness_plugin::Env<'_>,
    more: &[&dyn purlis_skills::SkillLint],
) -> StudioList {
    let set = in_the_studio(built_in, plane, workspace, persona);
    let names = persona
        .map(|persona| names_of(plane, persona))
        .unwrap_or_default();
    let known = Known::of(plane, built_in);
    let pins = pins_or_none(plane, workspace, persona);
    let harnesses =
        harnesses_in_the_studio(&set, plane, workspace, &names, &pins, env, &known, reading);
    let mut rows = rows_of(&set, plane, &names, reading);
    let labels = SourceLabels::of(plane, workspace, persona);
    for row in &mut rows {
        row.source_label = labels.of_row(row);
    }
    // The plane's own skills have a list's budget of their own (#3459): what the clones and the
    // person's own folders hold never leaves them unread, and Needs you's problems in a skill are
    // theirs.
    known.reads.set(purlis_skills::MOST_LIST_BYTES);
    with_plane_lint(&mut rows, &set, &known, more);
    if reading == Reading::Whole {
        with_harness_badges(&mut rows, &harnesses, &known);
        with_routing(&mut rows, &harnesses);
    }
    StudioList {
        rows,
        harnesses,
        not_supported: not_supported(&crate::harness_declaration::read(plane)),
    }
}

/// **What the built-in lints say of each of the plane's own skills a chat gets** (#3780), as
/// anywhere but the editor says it: the problems in a skill Needs you holds. Linted once per
/// list, against the [`Known`] the list already made, and never on a chat's open path. Then by
/// each of `more` (#3940), handed every skill at once (#4195).
fn with_plane_lint(
    rows: &mut [StudioRow],
    set: &SkillSet,
    known: &Known,
    more: &[&dyn purlis_skills::SkillLint],
) {
    let mut linted: Vec<(usize, BuiltInLinted<'_>)> = Vec::new();
    for got in set.effective.iter().filter(|got| got.origin.of_the_plane()) {
        let Some(at) = rows.iter().position(|row| {
            row.left_out.is_none()
                && row.origin == got.origin
                && row.local == got.local
                && row.name == got.skill.name
        }) else {
            continue;
        };
        // One that cannot be read is refused, which its badge already says.
        let Ok(text) = purlis_skills::read_skill_md_of(&got.root, &got.skill.path, got.origin)
        else {
            continue;
        };
        linted.push((
            at,
            built_in_linted(
                known,
                Some((&got.root, &got.skill.path)),
                &got.skill.name,
                std::borrow::Cow::Owned(text),
                got.origin,
                None,
            ),
        ));
    }
    // Each of `more` is handed every skill at once, so an extension's lint is asked one question
    // for the whole list rather than one per skill (#4195).
    let files: Vec<purlis_skills::SkillFiles<'_>> =
        linted.iter().map(|(_, one)| one.files()).collect();
    let mut theirs: Vec<Vec<Finding>> = vec![Vec::new(); files.len()];
    for lint in more {
        for (each, found) in theirs.iter_mut().zip(lint.findings_of_each(&files)) {
            each.extend(found);
        }
    }
    drop(files);
    for ((at, one), theirs) in linted.into_iter().zip(theirs) {
        // A skill purlis refuses to hand is in no chat, whatever the set read of it (#4352).
        rows[at].left_out = one
            .findings
            .iter()
            .find(|found| {
                found.severity == purlis_skills::Severity::Blocks
                    && matches!(found.lint, purlis_skills::Lint::Refused(_))
            })
            .and_then(Finding::shown);
        rows[at].lint = one
            .findings
            .iter()
            .chain(&theirs)
            .filter_map(Finding::shown)
            .collect();
    }
}

/// **One persona's own skills, as the Skills view lists them** (#3266, #3462): the rows of its
/// own level, as a chat as it gets them in any workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonaRows {
    pub persona: String,
    pub rows: Vec<StudioRow>,
}

/// **Each persona's own skills** (#3266, the Skills view): the plane's personas that have a
/// folder of their own, in [`verbs::Level::every`]'s order, each with the rows of its own level
/// only. A persona's levels are the narrowest, read before any wider one, so no workspace changes
/// them: each is read alone ([`purlis_skills::persona_set`], #3462), without the project's or a
/// workspace's folders or git's word on their local skills, and without the harnesses' listing
/// [`studio_list`] adds, which the view does not draw for a persona.
pub fn persona_rows(built_in: Option<&Path>, plane: &Path) -> Vec<PersonaRows> {
    persona_rows_with(built_in, plane, &|folder| {
        crate::profiles::kept_local(plane, folder)
    })
}

/// [`persona_rows`], asking `kept` whether git keeps a local skill on this machine.
fn persona_rows_with(
    built_in: Option<&Path>,
    plane: &Path,
    kept: &purlis_skills::KeptLocal<'_>,
) -> Vec<PersonaRows> {
    let mut personas: Vec<String> = Vec::new();
    for level in verbs::Level::every(plane) {
        if let purlis_skills::Whose::Persona(name) = level.at
            && !personas.contains(&name)
        {
            personas.push(name);
        }
    }
    // A persona folder a running sandboxed chat could have made (SK-9), asked once for them all.
    let made = levels::made_since(plane);
    let machine = Machine {
        built_in,
        kept_local: Some(kept),
        harness: None,
        made_since: Some(&*made as &purlis_skills::MadeSince<'_>),
    };
    personas
        .into_iter()
        .map(|persona| {
            let set = purlis_skills::persona_set(plane, &machine, &persona, Route::Plugin);
            let names = names_of(plane, &persona);
            let labels = SourceLabels::of(plane, None, Some(&persona));
            let rows = studio_rows(&set, plane, &names)
                .into_iter()
                .filter(|row| row.origin == Origin::Persona)
                .map(|mut row| {
                    row.source_label = labels.of_row(&row);
                    row
                })
                .collect();
            PersonaRows { persona, rows }
        })
        .collect()
}

/// **What each harness's router made of the rows' skills** (SK-15): on a row the chat gets,
/// every harness whose chat at the workspace's root ([`HarnessInTheStudio::at_the_root`]),
/// routed by its own budget, hides it, and whether a pin keeps it.
fn with_routing(rows: &mut [StudioRow], harnesses: &[HarnessInTheStudio]) {
    for row in rows.iter_mut().filter(|row| row.left_out.is_none()) {
        row.hidden = harnesses
            .iter()
            .filter_map(|one| {
                one.at_the_root
                    .hidden_by_router(&row.name)
                    .map(|hidden| HiddenOn {
                        harness: one.harness,
                        hidden: hidden.clone(),
                    })
            })
            .collect();
        row.pinned = harnesses
            .iter()
            .any(|one| one.at_the_root.is_pinned(&row.name));
    }
    for row in rows.iter_mut().filter(|row| row.left_out.is_none()) {
        for one in harnesses {
            marked_in_clones(row, one.harness, &one.in_clones);
        }
    }
}

/// **What `harness`'s router made of `row` in each of `clones`** (#4227), where a chat there
/// gets it with the origin it has: each clone whose chat on `harness` a router hid it from,
/// and, for a plane skill, each whose repo copy that chat takes in its place.
fn marked_in_clones<'a>(
    row: &mut StudioRow,
    harness: Harness,
    clones: impl IntoIterator<Item = &'a ACloneSet>,
) {
    for clone in clones {
        let named = || {
            clone
                .set
                .effective
                .iter()
                .filter(|got| got.skill.name == row.name)
        };
        // Where the harness loads both copies of a name, each is a row of its own.
        if !named().any(|got| got.origin == row.origin) {
            if row.origin.of_the_plane() && named().any(|got| got.origin == Origin::Repo) {
                row.replaced_in.push(InAClone {
                    clone: clone.clone.clone(),
                    harness,
                });
            }
        } else if let Some(hidden) = clone.set.hidden_by_router(&row.name) {
            row.hidden_in.push(HiddenIn {
                clone: clone.clone.clone(),
                harness,
                hidden: hidden.clone(),
            });
        }
    }
}

/// What is said of a harness skill a persona names that purlis could not check this machine for
/// ([`StudioRow::unchecked`]): its plugin is installed, and its skills cannot be listed.
pub const UNCHECKED: &str =
    "purlis can't check whether this machine has it: its plugin's skills can't be listed";

impl StudioRow {
    /// **The workspace whose copy it is, where that is not the chat's own** (SK-5c, #6041): for
    /// another workspace's skill the persona names by its workspace (`workspaces/<ws>:<name>`),
    /// that workspace, which its label, its source and the studio's changes are of. `None` for
    /// any other row, whose workspace, at the workspace level, is the chat's.
    pub fn copy_workspace(&self) -> Option<String> {
        match Reference::parse(&self.written) {
            Some(Reference::Workspace { workspace, .. }) if self.origin == Origin::Workspace => {
                Some(workspace)
            }
            _ => None,
        }
    }

    /// **Its level as a person reads it** ([`level_shown`]): `project`, `local workspace`, and,
    /// for another workspace's skill the persona names by its workspace (SK-5a, #2933), that
    /// workspace's name after it (`workspace ops`), since it is not the chat's own.
    pub fn level_label(&self) -> String {
        let level = level_shown(self.origin, self.local);
        match self.copy_workspace() {
            Some(workspace) => format!("{level} {workspace}"),
            None => level,
        }
    }
}

/// **The studio's rows of `set`**, a set of a chat in the plane at `plane` as a persona whose
/// `skills:` list says `names` (empty for a chat on no persona): every skill it gets, every one
/// its harness loads for the persona, and every one left out, by name, each folder relative to
/// the plane. Of the copies of one name, the one the chat gets comes first, then each copy left
/// out from the widest level to the narrowest, as the set lists them (#2767). The one list the
/// window and the command line draw.
pub(crate) fn studio_rows(set: &SkillSet, plane: &Path, names: &[Reference]) -> Vec<StudioRow> {
    rows_of(set, plane, names, Reading::Whole)
}

/// [`studio_rows`], read for `reading`: badged only for the whole list.
fn rows_of(set: &SkillSet, plane: &Path, names: &[Reference], reading: Reading) -> Vec<StudioRow> {
    let relative = |path: &Path| {
        path.strip_prefix(plane)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    };
    let grant = |origin: Origin, folder: &Path| {
        (origin == Origin::Project).then(|| grant_of(folder).unwrap_or(Grant::Root).to_string())
    };
    // A workspace's copy the persona names by its workspace is written so (SK-5a, #2933).
    let by_its_workspace = |name: &str, folder: &Path| {
        let rel = relative(folder.parent()?).replace('\\', "/");
        let ws = purlis_skills::level_of_rel(&rel)?.0.workspace()?.to_owned();
        let reference = Reference::Workspace {
            workspace: ws,
            name: name.to_owned(),
        };
        names.contains(&reference).then(|| reference.to_string())
    };
    let written = |origin: Origin, name: &str, folder: &Path| match origin {
        Origin::BuiltIn => Reference::BuiltIn(name.to_owned()).to_string(),
        Origin::Workspace => by_its_workspace(name, folder).unwrap_or_else(|| name.to_owned()),
        _ => name.to_owned(),
    };
    let named = |said: &str| names.iter().any(|one| one.to_string() == said);
    let mut rows: Vec<StudioRow> = set
        .effective
        .iter()
        .map(|e| {
            let folder = e.skill.path.parent().unwrap_or(&e.skill.path);
            let written = written(e.origin, &e.skill.name, folder);
            StudioRow {
                source_label: None,
                name: e.skill.name.clone(),
                origin: e.origin,
                local: e.local,
                grant: grant(e.origin, folder),
                left_out: None,
                description: e.skill.description.clone(),
                folder: relative(folder),
                named: named(&written),
                written,
                unchecked: false,
                outside: None,
                accept: None,
                compat: if reading == Reading::Whole {
                    badges((&e.root, &e.skill.path), e.origin, &Harness::ALL)
                } else {
                    Vec::new()
                },
                lint: Vec::new(),
                lifecycle: e
                    .deprecated
                    .clone()
                    .map_or(Lifecycle::Active, Lifecycle::Deprecated),
                owners: owners(e.origin, folder),
                // Each harness's router, by its own budget ([`with_routing`]).
                hidden: Vec::new(),
                pinned: false,
                hidden_in: Vec::new(),
                replaced_in: Vec::new(),
            }
        })
        .chain(set.from_the_harness.iter().map(|h| {
            let written = h.reference.to_string();
            StudioRow {
                source_label: None,
                name: written.clone(),
                origin: Origin::Harness,
                local: false,
                grant: None,
                left_out: None,
                description: String::new(),
                folder: String::new(),
                named: true,
                written,
                unchecked: !h.checked,
                outside: None,
                accept: None,
                compat: Vec::new(),
                lint: Vec::new(),
                lifecycle: Lifecycle::Active,
                owners: Vec::new(),
                hidden: Vec::new(),
                pinned: false,
                hidden_in: Vec::new(),
                replaced_in: Vec::new(),
            }
        }))
        .chain(set.left_out.iter().map(|l| {
            // A left-out copy a persona names is the reference itself (`purlis:<name>` for a
            // built-in one there is none of, `workspaces/<ws>:<name>` for another workspace's
            // that is not there); every other copy is named by its own name.
            let written = if l.reason.named_and_not_there() {
                l.name.clone()
            } else {
                written(l.origin, &l.name, &l.folder)
            };
            StudioRow {
                source_label: None,
                name: l.name.clone(),
                origin: l.origin,
                local: l.local,
                grant: grant(l.origin, &l.folder),
                left_out: Some(l.reason.to_string()),
                description: String::new(),
                folder: relative(&l.folder),
                named: named(&written),
                written,
                unchecked: false,
                outside: None,
                accept: matches!(l.reason, Reason::MadeWhileAChatRan(_))
                    .then(|| levels::to_accept(plane, &l.folder))
                    .flatten(),
                compat: Vec::new(),
                lint: Vec::new(),
                lifecycle: if matches!(l.reason, Reason::Archived) {
                    Lifecycle::Archived
                } else if l.origin.of_the_plane() {
                    about_of(&l.folder)
                        .map(|about| about.lifecycle)
                        .unwrap_or_default()
                } else {
                    Lifecycle::Active
                },
                owners: owners(l.origin, &l.folder),
                hidden: Vec::new(),
                pinned: false,
                hidden_in: Vec::new(),
                replaced_in: Vec::new(),
            }
        }))
        .collect();
    // A deprecated skill is shown after the rest (decision 62), with every copy of its name.
    let deprecated: std::collections::HashSet<String> = rows
        .iter()
        .filter(|row| row.left_out.is_none() && matches!(row.lifecycle, Lifecycle::Deprecated(_)))
        .map(|row| row.name.clone())
        .collect();
    // Stable: the set already lists each name's left-out copies widest first.
    rows.sort_by(|a, b| {
        deprecated
            .contains(&a.name)
            .cmp(&deprecated.contains(&b.name))
            .then(a.name.cmp(&b.name))
            .then(a.left_out.is_some().cmp(&b.left_out.is_some()))
    });
    rows
}

/// The owners the plane's skill of `origin` in `folder` names, or none for a skill of another
/// level or a file beside it that cannot be read.
fn owners(origin: Origin, folder: &Path) -> Vec<String> {
    if origin.of_the_plane() {
        about_of(folder)
            .map(|about| about.owners)
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// One skill run as the studio lists it: the run, and the skill runs it nests in and holds
/// (SK-19): a skill a chat started while another's run was open is a child span of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StudioRun {
    #[serde(flatten)]
    pub run: crate::skilluse::Run,
    /// The skill whose run this one started inside, where it is a child.
    pub inside: Option<String>,
    /// The skills whose runs started inside this one, each once, in the order they started.
    pub ran: Vec<String>,
}

/// **The studio's runs** (SK-3): every run the plane at `plane`'s skill log holds, newest first,
/// of skill `skill` where one is named (by its name, with or without the namespace a harness
/// used it by), at most `limit`, each with the run it nests in and the runs it holds (SK-19). The
/// one list a skill's Runs panel and `purlis skill runs` draw.
pub fn studio_runs(plane: &Path, skill: Option<&str>, limit: usize) -> Vec<StudioRun> {
    let runs = crate::skilluse::runs(plane);
    let mut skill_of: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    let mut children: std::collections::HashMap<&str, Vec<&str>> = std::collections::HashMap::new();
    for run in &runs {
        if let Some(id) = &run.id {
            skill_of.insert(id, &run.skill);
        }
    }
    // Oldest first, so a parent's children are in the order they started.
    for run in runs.iter().rev() {
        if let Some(parent) = run.end.as_ref().and_then(|end| end.parent.as_deref()) {
            let held = children.entry(parent).or_default();
            if !held.contains(&run.skill.as_str()) {
                held.push(&run.skill);
            }
        }
    }
    runs.iter()
        .filter(|run| skill.is_none_or(|name| run.is_of(name)))
        .take(limit)
        .map(|run| StudioRun {
            inside: run
                .end
                .as_ref()
                .and_then(|end| end.parent.as_deref())
                .and_then(|parent| skill_of.get(parent))
                .map(|skill| (*skill).to_owned()),
            ran: run
                .id
                .as_deref()
                .and_then(|id| children.get(id))
                .map(|held| held.iter().map(|skill| (*skill).to_owned()).collect())
                .unwrap_or_default(),
            run: run.clone(),
        })
        .collect()
}

/// The built-in skills' directory of the plugin installed beside this binary, where there is one
/// ([`crate::plugin_install::bundle_beside`]): what the Skill studio and `purlis skill` list,
/// found the one way in the window and on the command line.
pub fn built_in_here() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    crate::plugin_install::bundle_beside(&exe).and_then(|plugin| in_bundle(&plugin))
}

/// **Turns the Skill studio's flag on or off on this machine** (`flags.skill-studio` in
/// `machine.json`), as Settings › You › Previews does. [`STUDIO_ENV`] still decides over it
/// where it is set.
pub fn set_studio_on(config_root: &Path, on: bool) -> Result<(), String> {
    crate::machine::update(config_root, |store| store.flags.skill_studio = on)
        .map(|_| ())
        .map_err(|why| format!("purlis could not keep it, so nothing was changed: {why}"))
}

/// [`studio_on`] for this process: this machine's store, and this process's environment. Asked
/// at every chat's start, so it never holds the fence: a fenced test build reads a store outside
/// its fence as holding no flag, as [`crate::profilestore::listed_here`] does.
pub fn studio_on_here() -> bool {
    let flags = crate::machine::config_root_unheld()
        .filter(|config| {
            !crate::fence::FENCED || crate::fence::inside(config, &crate::fence::fence())
        })
        .map(|config| crate::machine::read(&config).store.flags)
        .unwrap_or_default();
    studio_on(&flags, &|name| std::env::var(name).ok())
}

#[cfg(test)]
mod tests;
