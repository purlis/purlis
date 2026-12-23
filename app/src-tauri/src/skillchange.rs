// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Skill studio's changes** (SK-7, #2770): make a skill from a template, open and save it
//! in the light editor with its live lint, rename it, move it between levels, delete it after
//! saying who uses it, restore it, change a project skill's grant and turn one off or on in a
//! workspace. Each is `purlis_core::skills::verbs`' own, which `purlis skill` calls too, and each
//! is one commit. Behind the `skill-studio` flag until its finish line (#2786).

use serde::{Deserialize, Serialize};
use specta::Type;

use purlis_core::repocmd::Say;
use purlis_core::skills::source::policy::Audited;
use purlis_core::skills::studio::Templates;
use purlis_core::skills::verbs::{self, By, Level, Whose};
use purlis_core::skills::{Grant, SkillTemplate as Offers, Template, TemplateId};

/// A level of the project's, as the studio names one: the project's root, a workspace's or a
/// persona's (SK-32, #3003), shared or kept on this machine (`local`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "at", rename_all = "kebab-case")]
pub enum SkillLevel {
    Project { local: bool },
    Workspace { name: String, local: bool },
    Persona { name: String, local: bool },
}

/// Whose skills a level is, as the studio names it without saying shared or local: what Share
/// takes, as a share is always of a local skill into its own level's shared ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "at", rename_all = "kebab-case")]
pub enum SkillWhose {
    Project,
    Workspace { name: String },
    Persona { name: String },
}

impl From<&SkillWhose> for Whose {
    fn from(whose: &SkillWhose) -> Whose {
        match whose {
            SkillWhose::Project => Whose::Project,
            SkillWhose::Workspace { name } => Whose::Workspace(name.clone()),
            SkillWhose::Persona { name } => Whose::Persona(name.clone()),
        }
    }
}

impl From<&SkillLevel> for Level {
    fn from(level: &SkillLevel) -> Level {
        match level {
            SkillLevel::Project { local } => Level::project().local(*local),
            SkillLevel::Workspace { name, local } => Level::workspace(name).local(*local),
            SkillLevel::Persona { name, local } => Level::persona(name).local(*local),
        }
    }
}

impl From<&Level> for SkillLevel {
    fn from(level: &Level) -> SkillLevel {
        let local = level.local;
        match &level.at {
            Whose::Project => SkillLevel::Project { local },
            Whose::Workspace(name) => SkillLevel::Workspace {
                name: name.clone(),
                local,
            },
            Whose::Persona(name) => SkillLevel::Persona {
                name: name.clone(),
                local,
            },
        }
    }
}

/// Where a project skill reaches, as the studio sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "to", rename_all = "kebab-case")]
pub enum SkillGrant {
    /// Chats at the project's root alone.
    Root,
    /// Every workspace's chats too.
    All,
    /// The workspaces named.
    Only { workspaces: Vec<String> },
}

impl From<Grant> for SkillGrant {
    fn from(grant: Grant) -> SkillGrant {
        match grant {
            Grant::Root => SkillGrant::Root,
            Grant::All => SkillGrant::All,
            Grant::Only(workspaces) => SkillGrant::Only { workspaces },
        }
    }
}

impl From<SkillGrant> for Grant {
    fn from(grant: SkillGrant) -> Grant {
        match grant {
            SkillGrant::Root => Grant::Root,
            SkillGrant::All => Grant::All,
            SkillGrant::Only { workspaces } => Grant::Only(workspaces),
        }
    }
}

/// Which template a new skill starts from, as the window names it: one of purlis's own, or one
/// an extension offers, by its id and the template's (ADR 0101).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SkillTemplateId {
    Blank,
    Steps,
    Extension { extension: String, template: String },
}

impl From<SkillTemplateId> for TemplateId {
    fn from(id: SkillTemplateId) -> TemplateId {
        match id {
            SkillTemplateId::Blank => TemplateId::BuiltIn(Template::Blank),
            SkillTemplateId::Steps => TemplateId::BuiltIn(Template::Steps),
            SkillTemplateId::Extension {
                extension,
                template,
            } => TemplateId::Extension {
                extension,
                template,
            },
        }
    }
}

impl From<TemplateId> for SkillTemplateId {
    fn from(id: TemplateId) -> SkillTemplateId {
        match id {
            TemplateId::BuiltIn(Template::Blank) => SkillTemplateId::Blank,
            TemplateId::BuiltIn(Template::Steps) => SkillTemplateId::Steps,
            TemplateId::Extension {
                extension,
                template,
            } => SkillTemplateId::Extension {
                extension,
                template,
            },
        }
    }
}

/// One template, as the New skill form offers it: purlis's own, then each extension's that
/// declares `skill-template` (ADR 0101).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillTemplate {
    pub id: SkillTemplateId,
    pub label: String,
    pub about: String,
}

/// What a change had to say beyond being done: that it was left for the next save, or that a
/// place naming the skill was left as it was. Empty for a change that only did what was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct SkillChanged {
    pub notes: Vec<String>,
}

/// Who uses a skill, as Delete shows before it deletes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillUsers {
    /// Whether chats at the project's root get it.
    pub root: bool,
    pub workspaces: Vec<String>,
    /// The persona whose own skill it is: its chats get it in every workspace.
    pub persona: Option<String>,
    pub personas: Vec<String>,
    pub skills: Vec<String>,
    /// Every workspace and persona whose pins name it, the workspaces first: what a rename
    /// changes with it.
    pub pinned_by: Vec<SkillPinner>,
}

/// A deleted skill Restore can bring back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct DeletedSkill {
    /// What Restore is handed back: the core's own record of it, whole, which the window holds
    /// and never reads.
    pub id: String,
    pub name: String,
    pub level: SkillLevel,
    /// Its level as a person reads it: `project`, `local workspace ops`.
    pub label: String,
    /// How many days are left to bring it back (S9, #3691): at least 1, as one past its 30 days
    /// is not listed.
    pub days_left: u32,
    /// Whether the project's history keeps it (its delete was a commit), so it is still there
    /// after its days, for `purlis skill restore`; else this machine keeps it, and removes it then.
    pub in_history: bool,
    /// Whether its name belongs to purlis now (it starts with `purlis-`),
    /// so it comes back only under a new name (#3729).
    pub reserved: bool,
    /// The set it was deleted with (#5331): what the Deleted page groups it by.
    pub set: Option<DeletedSet>,
    /// Where its name belongs to purlis now (#5457): the new name offered, as an install offers
    /// one, and the names it cannot take. Bring back waits for the person to confirm a name.
    pub clash: Option<crate::skillsources::ReviewClash>,
}

/// A set of skills deleted as one change, as the Deleted page groups them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct DeletedSet {
    pub id: String,
    /// What it was deleted from, in words.
    pub from: Option<String>,
    /// When it was deleted, in seconds since the epoch.
    pub at: u32,
}

/// A level a skill can be moved to or made at, and its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct StudioLevel {
    pub level: SkillLevel,
    /// As a person reads it: `project`, `local workspace ops` (the core's `Level`).
    pub label: String,
}

/// Every level of the project at `root`, in the core's order, with its words.
pub(crate) fn levels(root: &std::path::Path) -> Vec<StudioLevel> {
    Level::every(root)
        .iter()
        .map(|level| StudioLevel {
            level: level.into(),
            label: level.to_string(),
        })
        .collect()
}

/// Runs `change` with a context of the project at `root`, asked from the window, and answers
/// the lines worth showing: what was not done, or left. A `Done` line is the command line's.
pub(crate) fn heard<T>(
    root: &std::path::Path,
    change: impl FnOnce(&mut verbs::Ctx<'_>) -> Result<T, String>,
) -> Result<SkillChanged, String> {
    heard_with(root, None::<fn(&Audited) -> Result<(), String>>, change)
}

/// [`heard`] for an install, an update or a removal of the project `held` (SK-11, #2774):
/// where its shared settings hold `[skill_policy]`, the change is audited in this machine's
/// event log before it is made, and refused where the log is not open.
pub(crate) fn heard_audited<T>(
    held: &crate::planes::Held,
    change: impl FnOnce(&mut verbs::Ctx<'_>) -> Result<T, String>,
) -> Result<SkillChanged, String> {
    let root = held.root();
    let audit = |one: &Audited| held.hooks().record_skill_change(root, one);
    heard_with(root, Some(audit), change)
}

fn heard_with<T>(
    root: &std::path::Path,
    mut audit: Option<impl FnMut(&Audited) -> Result<(), String>>,
    change: impl FnOnce(&mut verbs::Ctx<'_>) -> Result<T, String>,
) -> Result<SkillChanged, String> {
    let mut notes = Vec::new();
    let mut say = |line: Say| match line {
        Say::Info(text) | Say::Warn(text) | Say::Fail(text) => notes.push(text.to_string()),
        Say::Done(_) | Say::Plain(_) | Say::Out(_) => {}
    };
    let built_in = built_in();
    change(&mut verbs::Ctx {
        plane: root,
        built_in: built_in.as_deref(),
        by: By::Window,
        say: &mut say,
        audit: audit
            .as_mut()
            .map(|audit| audit as &mut dyn FnMut(&Audited) -> Result<(), String>),
    })?;
    Ok(SkillChanged { notes })
}

/// Refused while the flag is off.
pub(crate) fn flag_on() -> Result<(), String> {
    if purlis_core::skills::studio_on_here() {
        Ok(())
    } else {
        Err("The Skill studio is not turned on on this machine.".to_owned())
    }
}

/// The built-in skills' directory of the plugin this app carries.
pub(crate) fn built_in() -> Option<std::path::PathBuf> {
    crate::bundled_plugin_here().and_then(|plugin| purlis_core::skills::in_bundle(&plugin))
}

/// The templates a new skill can start from in the project `plane`: purlis's own, then each
/// extension's (ADR 0101).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_templates(
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<Vec<SkillTemplate>, String> {
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer("skill_templates", "reading the templates", move || {
        Ok(purlis_core::skills::studio::with_studio(
            &executor,
            held.root(),
            |studio| templates(&Templates { studio }),
        ))
    })
    .await
}

/// [`skill_templates`]' list, for the window.
fn templates(templates: &dyn Offers) -> Vec<SkillTemplate> {
    templates
        .offered()
        .into_iter()
        .map(|offer| SkillTemplate {
            id: offer.id.into(),
            label: offer.label,
            about: offer.about,
        })
        .collect()
}

/// How much a lint's finding stops, as the editor draws it: the core's `Severity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum SkillLintLevel {
    /// The skill is not whole: Save waits until it is.
    Blocks,
    /// Worth knowing, and Save does not wait on it.
    Warns,
}

/// One line of the live lint (SK-8, #2771).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillLintFinding {
    pub level: SkillLintLevel,
    /// What it says, the core's sentence.
    pub says: String,
    /// The extension's lint that said it, by the title it is said under; `None` for purlis's
    /// own. The editor asks the extensions only as an edit opens (#3093) and keeps theirs apart.
    pub by: Option<String>,
}

/// **The live lint** of `text`, a `SKILL.md` being edited for the skill `name` at `level` of
/// `plane` (SK-7; SK-8, #2771): each line the editor shows, checked against the project's skills
/// and this machine's programs. Save waits only on one that blocks.
///
/// **The extensions' lints only where `extensions`** (#3093): each starts its extension's
/// program confined, its own proxy and folder with it, which took 345 to 449 ms a question on
/// macOS where the editor asks 200 ms after a keystroke. The editor asks them as an edit opens,
/// and purlis's own as it is typed; what an extension says only warns, so Save never waits on it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_lint(
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
    text: String,
    extensions: bool,
) -> Result<Vec<SkillLintFinding>, String> {
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer("skill_lint", "linting the skill", move || {
        // purlis's own lints, then each extension's that declares `skill-lint`, through the one
        // interface (ADR 0101).
        Ok(purlis_core::skills::studio::with_studio(
            &executor,
            held.root(),
            |studio| {
                let lints = studio
                    .filter(|_| extensions)
                    .map(|studio| studio.lints())
                    .unwrap_or_default();
                let more: Vec<&dyn purlis_core::skills::SkillLint> = lints
                    .iter()
                    .map(|lint| lint as &dyn purlis_core::skills::SkillLint)
                    .collect();
                findings(held.root(), &(&level).into(), &name, &text, &more)
            },
        ))
    })
    .await
}

/// [`skill_lint`]'s findings, for the window: purlis's own lints and `more`.
fn findings(
    root: &std::path::Path,
    level: &Level,
    name: &str,
    text: &str,
    more: &[&dyn purlis_core::skills::SkillLint],
) -> Vec<SkillLintFinding> {
    purlis_core::skills::lint_with(root, level, name, text, more)
        .into_iter()
        .map(|finding| SkillLintFinding {
            level: match finding.severity {
                purlis_core::skills::Severity::Blocks => SkillLintLevel::Blocks,
                purlis_core::skills::Severity::Warns => SkillLintLevel::Warns,
            },
            says: finding.to_string(),
            by: match &finding.lint {
                purlis_core::skills::Lint::Said { by, .. } => Some(by.clone()),
                _ => None,
            },
        })
        .collect()
}

/// **What New skill… did** (#3091): its notes, and the draft it kept where an extension's
/// template made it, which the studio opens in Drafts; `null` where the skill was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillMade {
    pub notes: Vec<String>,
    pub draft: Option<String>,
}

/// **Makes a skill** from `template` at `level`: at once from one of purlis's own templates, as a
/// draft the person accepts from an extension's (#3091, ADR 0101 §1).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_new(
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
    description: String,
    template: SkillTemplateId,
) -> Result<SkillMade, String> {
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer("skill_new", "making the skill", move || {
        flag_on()?;
        purlis_core::skills::studio::with_studio(&executor, held.root(), |studio| {
            let mut drafted = None;
            let changed = heard(held.root(), |cx| {
                let made = verbs::new_skill(
                    cx,
                    &(&level).into(),
                    &name,
                    &description,
                    &Templates { studio },
                    &template.clone().into(),
                )?;
                if let verbs::NewSkill::Drafted(id) = made {
                    drafted = Some(id);
                }
                Ok(())
            })?;
            Ok(SkillMade {
                notes: changed.notes,
                draft: drafted,
            })
        })
    })
    .await
}

/// **Make my own copy** (#3686): the built-in skill `name` copied to `level` under the new name
/// `to` and its own `description` (#3777), which the person can edit. The built-in skill keeps
/// loading.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_copy(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    name: String,
    level: SkillLevel,
    to: String,
    description: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_copy", "copying the skill", move || {
        flag_on()?;
        heard(held.root(), |cx| {
            verbs::copy_built_in(cx, &name, &(&level).into(), &to, &description)
        })
    })
    .await
}

/// The text of a skill's `SKILL.md`, which the light editor opens.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_text(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_text", "reading the skill", move || {
        flag_on()?;
        verbs::text_of(held.root(), &(&level).into(), &name).map(|(_, text)| text)
    })
    .await
}

/// **Saves an edit**: `now` as the skill's `SKILL.md`, only while it is still `was`, the text the
/// editor opened.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_save(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
    was: String,
    now: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_save", "saving the skill", move || {
        flag_on()?;
        let level: Level = (&level).into();
        let changed = heard(held.root(), |cx| verbs::edit(cx, &level, &name, &was, &now))?;
        // The person's own save in their editor is the one edit that may grade the skill, where
        // they turned grading after each edit on for it (SK-58).
        crate::skillgrade::after_edit::saved(app, held, plane, level, name);
        Ok(changed)
    })
    .await
}

/// **Write skills:<name>** (#5874), on a hint's row of a skill's tab: every quote of the
/// skill's `SKILL.md` that names `hint` bare beside the word skill is written as a reference
/// (`purlis_skills::uses::written_as_reference`), saved as one edit of the text it holds now.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_hint_write(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
    hint: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_hint_write", "writing the reference", move || {
        flag_on()?;
        let level: Level = (&level).into();
        let (_, was) = verbs::text_of(held.root(), &level, &name)?;
        let now = purlis_core::skills::graph::written_as_reference(
            &was,
            &name,
            &hint,
            purlis_core::skills::LINKED_PLUGIN,
        );
        if now == was {
            return Err(format!(
                "{name} no longer names {hint} bare, so nothing was written"
            ));
        }
        heard(held.root(), |cx| verbs::edit(cx, &level, &name, &was, &now))
    })
    .await
}

/// **Write trigger tests** (#3925): starts the skill's trigger tests file from a template where
/// it has none, committed as one change ([`verbs::start_trigger_tests`]). The window then opens
/// the file to write in.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_trigger_tests_start(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "skill_trigger_tests_start",
        "starting the trigger tests",
        move || {
            flag_on()?;
            let level: Level = (&level).into();
            heard(held.root(), |cx| {
                verbs::start_trigger_tests(cx, &level, &name)
            })
        },
    )
    .await
}

/// **Renames a skill**, and every persona and skill that names it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_rename(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
    to: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_rename", "renaming the skill", move || {
        flag_on()?;
        heard(held.root(), |cx| {
            verbs::rename(cx, &(&level).into(), &name, &to)
        })
    })
    .await
}

/// Whether moving a skill from `from` to `to` asks for a grant: it becomes a project skill.
#[tauri::command]
#[specta::specta]
pub(crate) fn skill_move_needs_grant(from: SkillLevel, to: SkillLevel) -> bool {
    verbs::needs_grant(&(&from).into(), &(&to).into())
}

/// **Moves a skill** from `from` to `to`, with `grant` where it becomes a project skill.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_move(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    from: SkillLevel,
    name: String,
    to: SkillLevel,
    grant: Option<SkillGrant>,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_move", "moving the skill", move || {
        flag_on()?;
        let grant: Option<Grant> = grant.map(Into::into);
        heard(held.root(), |cx| {
            verbs::move_to(cx, &(&from).into(), &name, &(&to).into(), grant.as_ref())
        })
    })
    .await
}

/// **Who uses a skill**: what Delete shows first.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_users(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
) -> Result<SkillUsers, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_users", "reading who uses the skill", move || {
        flag_on()?;
        let users = verbs::users(held.root(), &(&level).into(), &name)?;
        Ok(SkillUsers {
            root: users.root,
            workspaces: users.workspaces,
            persona: users.persona,
            personas: users.personas,
            skills: users.skills,
            pinned_by: users.pinned_by.into_iter().map(SkillPinner::from).collect(),
        })
    })
    .await
}

/// **Deletes a skill**, so Restore can bring it back.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_delete(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    level: SkillLevel,
    name: String,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_delete", "deleting the skill", move || {
        flag_on()?;
        heard_audited(&held, |cx| verbs::delete(cx, &(&level).into(), &name))
    })
    .await
}

/// What became of the skill deletes a crash or a quit cut short, one line each (SK-35, #3013).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct DeletesCutShort {
    /// Finished, or put back.
    pub settled: Vec<String>,
    /// Neither finished nor put back: tried again the next time the studio opens.
    pub unsettled: Vec<String>,
}

/// **Finishes or undoes every skill delete a crash or a quit cut short** (SK-35, #3013), as the
/// studio opens, and answers one line for each.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_deletes_cut_short(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<DeletesCutShort, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "skill_deletes_cut_short",
        "finishing a skill delete",
        move || {
            flag_on()?;
            Ok(cut_short(held.root()))
        },
    )
    .await
}

/// [`skill_deletes_cut_short`] in the project at `root`: the core's lines, a warning being one
/// it could neither finish nor undo.
pub(crate) fn cut_short(root: &std::path::Path) -> DeletesCutShort {
    let mut ended = DeletesCutShort::default();
    let mut say = |line: Say| match line {
        Say::Warn(text) | Say::Fail(text) => ended.unsettled.push(text.to_string()),
        Say::Info(text) => ended.settled.push(text.to_string()),
        Say::Done(_) | Say::Plain(_) | Say::Out(_) => {}
    };
    let built_in = built_in();
    verbs::interrupted(&mut verbs::Ctx {
        plane: root,
        built_in: built_in.as_deref(),
        by: By::Window,
        say: &mut say,
        audit: None,
    });
    // The skills this machine kept deleted past their time (SK-33).
    verbs::expire_now(root);
    ended
}

/// **The deleted skills Bring back can bring back**, newest first: those deleted in the last 30
/// days, each with its days left (S9, #3691).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skills_deleted(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<Vec<DeletedSkill>, String> {
    let held = planes.held(&plane)?;
    crate::answer("skills_deleted", "reading the deleted skills", move || {
        flag_on()?;
        let now = std::time::SystemTime::now();
        verbs::deleted(held.root())
            .into_iter()
            .filter(|one| one.days_left(now) > 0)
            .map(|one| {
                Ok(DeletedSkill {
                    reserved: purlis_core::skills::name_reserved(&one.name),
                    clash: purlis_core::skills::source::review::deleted_clash(held.root(), &one)
                        .as_ref()
                        .map(crate::skillsources::ReviewClash::from),
                    days_left: u32::try_from(one.days_left(now)).unwrap_or(u32::MAX),
                    in_history: one.kept().in_git(),
                    id: serde_json::to_string(&one)
                        .map_err(|_| format!("{} could not be listed to restore", one.name))?,
                    label: one.level.to_string(),
                    level: (&one.level).into(),
                    set: one.set.map(|set| DeletedSet {
                        id: set.id,
                        from: set.from,
                        at: u32::try_from(one.at).unwrap_or(u32::MAX),
                    }),
                    name: one.name,
                })
            })
            .collect()
    })
    .await
}

/// **The last text of the deleted skill `id` names**: its `SKILL.md` as it was when it was
/// deleted, for its page on Deleted (S9, #3691). Refused for one the project does not list.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_deleted_text(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: String,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "skill_deleted_text",
        "reading the deleted skill",
        move || {
            flag_on()?;
            let deleted: verbs::Deleted = serde_json::from_str(&id)
                .map_err(|_| "That deleted skill is not one this project lists.".to_owned())?;
            verbs::deleted_text(held.root(), &deleted)
        },
    )
    .await
}

/// **Restores** the deleted skill `id` names: the core's record of it, as [`skills_deleted`]
/// handed it out. `under` a new name where one is given (#3729): one whose own name belongs to
/// a built-in skill now comes back only so.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_restore(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: String,
    under: Option<String>,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    crate::answer("skill_restore", "restoring the skill", move || {
        flag_on()?;
        let deleted: verbs::Deleted = serde_json::from_str(&id)
            .map_err(|_| "That deleted skill is not one this project lists.".to_owned())?;
        heard_audited(&held, |cx| verbs::restore(cx, &deleted, under.as_deref()))
    })
    .await
}

/// **Sets where the project skill `name` reaches.**
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes there (#10038).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_grant(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    name: String,
    grant: SkillGrant,
) -> Result<SkillChanged, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    crate::answer("skill_grant", "granting the skill", move || {
        flag_on()?;
        let grant: Grant = grant.into();
        heard(held.root(), |cx| verbs::grant(cx, &name, &grant))
    })
    .await
}

/// **Turns the project skill `name` off, or back on, in `workspace`.** A refused "on" names the
/// grant that would reach the workspace.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes there (#10087).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_turn(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
    name: String,
    on: bool,
) -> Result<SkillChanged, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    crate::answer("skill_turn", "turning the skill on or off", move || {
        flag_on()?;
        heard(held.root(), |cx| verbs::switch(cx, &workspace, &name, on))
    })
    .await
}

/// **Whose pins a pin is** (SK-15d, #3232): a workspace's or a persona's, by name. The core's
/// `PinnedBy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "at", rename_all = "kebab-case")]
pub enum SkillPinner {
    Workspace { name: String },
    Persona { name: String },
}

impl From<&SkillPinner> for purlis_core::skills::PinnedBy {
    fn from(by: &SkillPinner) -> purlis_core::skills::PinnedBy {
        match by {
            SkillPinner::Workspace { name } => {
                purlis_core::skills::PinnedBy::Workspace(name.clone())
            }
            SkillPinner::Persona { name } => purlis_core::skills::PinnedBy::Persona(name.clone()),
        }
    }
}

impl From<purlis_core::skills::PinnedBy> for SkillPinner {
    fn from(by: purlis_core::skills::PinnedBy) -> SkillPinner {
        match by {
            purlis_core::skills::PinnedBy::Workspace(name) => SkillPinner::Workspace { name },
            purlis_core::skills::PinnedBy::Persona(name) => SkillPinner::Persona { name },
        }
    }
}

/// **Why a chat reads none of a pinner's pins** (SK-15d): the core's `PinsRefused`, with whose
/// list it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillPinsRefused {
    pub by: SkillPinner,
    /// What is wrong, in a clause: `"Not A Name" is not a skill's name (…)`, `the list holds more
    /// than 64 pins`.
    pub why: String,
    /// The entry that is not a skill's name, which Unpin takes out; null for too many.
    pub bad: Option<String>,
    /// The file the list is written in, relative to the project.
    pub file: String,
}

/// **A chat whose workspace's and persona's pins pass the most it reads only together** (#3391):
/// the core's `PinsTogether`. Each list alone is accepted; the chat reads none of either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillPinsTogether {
    /// Each pinner, the workspace first, and how many skills it pins.
    pub held: Vec<SkillPinsHeld>,
    /// The most pins a chat reads.
    pub most: u32,
}

/// One pinner of a [`SkillPinsTogether`] and how many skills it pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillPinsHeld {
    pub by: SkillPinner,
    pub pins: u32,
}

impl From<&purlis_core::skills::PinsTogether> for SkillPinsTogether {
    fn from(together: &purlis_core::skills::PinsTogether) -> Self {
        let small = crate::useskill::small;
        SkillPinsTogether {
            held: together
                .held
                .iter()
                .map(|one| SkillPinsHeld {
                    by: one.by.clone().into(),
                    pins: small(one.pins),
                })
                .collect(),
            most: small(together.most),
        }
    }
}

/// Why a chat reads none of `by`'s pins in the project at `root`, or `None`.
pub(crate) fn pins_refused(
    root: &std::path::Path,
    by: &purlis_core::skills::PinnedBy,
) -> Option<SkillPinsRefused> {
    purlis_core::skills::pins_refused(root, by).map(|refused| SkillPinsRefused {
        by: by.clone().into(),
        why: refused.why,
        bad: refused.bad,
        file: refused.file,
    })
}

/// **Pins `name` for `by`'s chats, or unpins it** (SK-15d, #3232): the core's `verbs::pin`,
/// which `purlis skill pin` calls too, one commit.
pub(crate) fn pin(
    root: &std::path::Path,
    by: &SkillPinner,
    name: &str,
    on: bool,
) -> Result<SkillChanged, String> {
    let by = by.into();
    heard(root, |cx| verbs::pin(cx, &by, name, on))
}

/// **Pins the skill `name` for a workspace's or a persona's chats, or unpins it**, so no router
/// hides it from them. One commit.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes there (#10038).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_pin(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    by: SkillPinner,
    name: String,
    on: bool,
) -> Result<SkillChanged, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    crate::answer("skill_pin", "pinning the skill", move || {
        flag_on()?;
        pin(held.root(), &by, &name, on)
    })
    .await
}

/// **A router the Skill studio's Change… offers** (SK-15b, #3692): an extension this machine
/// approved, the project has on, and that declares `skill-router`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkillRouterOffer {
    /// Its id, which a choice writes.
    pub id: String,
    /// Its name, as its manifest gives it.
    pub name: String,
    /// Whether its approval said it reads prompts, which only offers the person the switch.
    pub reads_prompts: bool,
    /// Whether the person turned that on for it on this machine (ADR 0102 as amended 2026-10-31).
    pub prompts_on: bool,
}

/// **Every router extension the project at `root` can choose** (#3692), in id order: what
/// [`purlis_core::skills::studio::Studio::declaring`] finds that declares `skill-router`.
fn routers_in(
    executor: &purlis_core::executor::Executor,
    root: &std::path::Path,
) -> Vec<SkillRouterOffer> {
    purlis_core::skills::studio::with_studio(executor, root, |studio| {
        studio
            .map(|studio| {
                let on = studio.reading_prompts();
                studio
                    .declaring(purlis_core::extension::capability::Capability::SkillRouter)
                    .into_iter()
                    .map(|asked| SkillRouterOffer {
                        prompts_on: on.contains(&asked.id),
                        reads_prompts: asked
                            .declared
                            .router
                            .as_ref()
                            .is_some_and(|router| router.reads_prompts),
                        id: asked.id,
                        name: asked.name,
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// **The router extensions the Skill studio's Change… offers**, beside the built-in router
/// (#3692): each approved here, on in the project, and declaring `skill-router`. Read when the
/// dialog opens, never with the studio, so opening a chat or the studio asks no extension's
/// manifest.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_routers(
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<Vec<SkillRouterOffer>, String> {
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer(
        "skill_routers",
        "reading the router extensions",
        move || {
            flag_on()?;
            Ok(routers_in(&executor, held.root()))
        },
    )
    .await
}

/// **Chooses `router` for `by`'s chats** (#3692): `built-in`, an id among `offered` (read only
/// for an id), or `None`
/// to take the choice out (a persona's chats then take their workspace's router). An id that is
/// not offered here is refused, writing nothing: a router not approved or not on would never be
/// asked, and every chat would fall back. The core's `verbs::route`, one commit.
pub(crate) fn route(
    root: &std::path::Path,
    by: &SkillPinner,
    router: Option<&str>,
    offered: impl FnOnce() -> Vec<SkillRouterOffer>,
) -> Result<SkillChanged, String> {
    use purlis_core::skills::router::{BUILT_IN, Chosen};
    let chosen = match router {
        None => None,
        Some(BUILT_IN) => Some(Chosen::BuiltIn),
        Some(id) if offered().iter().any(|one| one.id == id) => {
            Some(Chosen::Extension(id.to_owned()))
        }
        Some(id) => {
            return Err(format!(
                "No router extension '{}' is approved on this machine and on in this project, so \
                 nothing was changed.",
                purlis_core::shown::readable(id, 64)
            ));
        }
    };
    let by = by.into();
    heard(root, |cx| verbs::route(cx, &by, chosen.as_ref()))
}

/// **Chooses the router a workspace's or a persona's chats are routed by**, or takes the choice
/// out (`router` null), from the Skill studio's Routing page (#3692). One commit; chats started
/// after it are routed by it.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes there (#10038).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_router_choose(
    window: tauri::Window,
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    by: SkillPinner,
    router: Option<String>,
) -> Result<SkillChanged, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer("skill_router_choose", "choosing the router", move || {
        flag_on()?;
        route(held.root(), &by, router.as_deref(), || {
            routers_in(&executor, held.root())
        })
    })
    .await
}

/// The harness a change names by `program`, its word in the file.
fn program_named(program: &str) -> Result<purlis_core::harness::Harness, String> {
    purlis_core::harness::Harness::of_kind(program).ok_or_else(|| {
        format!(
            "purlis has no program called {}, so nothing was changed.",
            purlis_core::shown::readable(program, 64)
        )
    })
}

/// **Writes one program's skill budget** at the level of `workspace`, or the project's where it
/// is none, from Change… or Reset to default (#5353; ADR 0102 as amended 2026-11-05). Each number
/// is a number, or none for the one below it. New chats get it; an open chat keeps what it was
/// handed, and its skills' stamp moves, so its restart offer comes as for any change of skills.
/// `true` where it changed anything.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes there (#10038).
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_budget_set(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: Option<String>,
    program: String,
    skills: Option<u32>,
    chars: Option<u32>,
) -> Result<bool, String> {
    crate::settings::written_from(&window, &plane)?;
    use purlis_core::skills::budget_setting::{Level, write};
    let held = planes.held(&plane)?;
    crate::answer("skill_budget_set", "changing the skill budget", move || {
        flag_on()?;
        write(
            held.root(),
            Level::of(workspace.as_deref()),
            program_named(&program)?,
            budget_set_of(skills, chars),
        )
    })
    .await
}

/// The numbers a window sent, as the core reads them.
fn budget_set_of(skills: Option<u32>, chars: Option<u32>) -> purlis_core::skills::BudgetSet {
    let wide = |number: u32| usize::try_from(number).unwrap_or(usize::MAX);
    purlis_core::skills::BudgetSet {
        skills: skills.map(wide),
        chars: chars.map(wide),
    }
}

/// **What the numbers typed in Change… would do to new chats** (#5353): nothing is written.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_budget_preview(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: Option<String>,
    persona: Option<String>,
    program: String,
    skills: Option<u32>,
    chars: Option<u32>,
) -> Result<crate::skillstudio::SkillBudgetPreview, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "skill_budget_preview",
        "working out a skill budget",
        move || {
            flag_on()?;
            let built_in =
                crate::bundled_plugin_here().and_then(|one| purlis_core::skills::in_bundle(&one));
            Ok(purlis_core::skills::budget_setting::preview(
                built_in.as_deref(),
                held.root(),
                workspace.as_deref(),
                persona.as_deref(),
                program_named(&program)?,
                budget_set_of(skills, chars),
            )
            .into())
        },
    )
    .await
}

/// **Turns `router`'s reading of prompts on or off** in the record at `config` (ADR 0102 as amended
/// 2026-10-31). On only for a router `offered` here that says it reads them; off for any.
pub(crate) fn reading_prompts(
    config: &std::path::Path,
    router: &str,
    on: bool,
    offered: impl FnOnce() -> Vec<SkillRouterOffer>,
) -> Result<(), String> {
    if on
        && !offered()
            .iter()
            .any(|one| one.id == router && one.reads_prompts)
    {
        return Err(format!(
            "No router extension '{}' that reads prompts is approved on this machine and on in \
             this project, so nothing was changed.",
            purlis_core::shown::readable(router, 64)
        ));
    }
    purlis_core::extension::set_reads_prompts(config, router, on).map_err(|why| why.to_string())
}

/// **Lets a router read every prompt of the chats it routes, or stops it**, from the Routing page
/// (ADR 0102 as amended 2026-10-31): this machine's record, and the person's own press in their
/// window. Nothing else turns it on.
#[tauri::command]
#[specta::specta]
pub(crate) async fn skill_router_reads_prompts(
    views: tauri::State<'_, crate::views::Views>,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    router: String,
    on: bool,
) -> Result<SkillChanged, String> {
    let held = planes.held(&plane)?;
    let executor = views.executor();
    crate::answer(
        "skill_router_reads_prompts",
        "changing what the router reads",
        move || {
            flag_on()?;
            let config = purlis_core::machine::config_root()
                .ok_or("This machine has no config home to keep the choice in.")?;
            reading_prompts(&config, &router, on, || routers_in(&executor, held.root()))?;
            Ok(SkillChanged { notes: Vec::new() })
        },
    )
    .await
}

/// **Shares** a local skill: commits it to the project at its level (#2767), one commit.
pub(crate) fn share(root: &std::path::Path, at: &Whose, name: &str) -> Result<(), String> {
    heard(root, |cx| verbs::share(cx, at, name)).map(|_| ())
}

#[cfg(test)]
mod tests;
