// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The Settings tab's wire (charter-app#252): a plane's `charter.toml` and
//! `charter.local.toml`, read and written through [`purlis_core::settings`].
//!
//! Thin by design, as `doctor.rs` is. Every refusal is the core's sentence — the same one the
//! next read of the file would say — and every write goes through the core's `toml_edit`
//! writer. What this adds is the shape the window reads a file in: its text for Edit as TOML,
//! and every value in it by path for the forms, so the window needs no TOML parser of its own
//! and a key the forms do not know yet (#253's `[extensions]`) is already on the wire.

use purlis_core::settings::{self, Edit, Found, Step, Value, Which};

use crate::planes::{PlaneId, Planes};

/// Which file: the committed one or this machine's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SettingsWhich {
    /// `charter.toml` — committed; the team sees it.
    Shared,
    /// `charter.local.toml` — gitignored; this machine only.
    Local,
}

impl From<SettingsWhich> for Which {
    fn from(which: SettingsWhich) -> Self {
        match which {
            SettingsWhich::Shared => Self::Shared,
            SettingsWhich::Local => Self::Local,
        }
    }
}

/// One step of the way to a key: a table's key, or a block's place in `[[forge]]`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SettingsStep {
    Key(String),
    Index(u32),
}

/// A value, as a form reads and writes it. `other` is one no form writes — a float, a date, a
/// list that is not all text — shown as TOML and changed only under Edit as TOML.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum SettingsValue {
    Text(String),
    /// Whole numbers only; TOML's range is `i64` and a form writes no more than a JS number
    /// carries exactly, so it travels as one.
    Integer(f64),
    Bool(bool),
    List(Vec<String>),
    Other(String),
}

/// One value in a file, and where it is.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SettingsField {
    pub path: Vec<SettingsStep>,
    pub value: SettingsValue,
}

/// One file, as the tab draws it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SettingsFile {
    pub which: SettingsWhich,
    /// `charter.toml` or `charter.local.toml`.
    pub file: String,
    /// Whether it is there. A Local file that is not is created by the first save.
    pub exists: bool,
    /// Its text, for Edit as TOML — and what a save is checked against, so an edit made
    /// elsewhere since is never written over.
    pub text: String,
    /// What charter refuses in it as it stands, in the core's words, each with the key it is
    /// about (#1292).
    pub refusals: Vec<SettingsRefusal>,
    /// Whether it is TOML. When it is not, `fields` is empty and only Edit as TOML can mend it.
    pub parsed: bool,
    /// Every value in it, in file order.
    pub fields: Vec<SettingsField>,
    /// The entries of each collection the file is the home of (ST-3): the Shared file's
    /// `[[forge]]` blocks, and the Local file's `[harness.<name>]` profiles (ST-4). `null` when
    /// it holds none, and left out by a caller that lists none.
    #[specta(optional)]
    pub entries: Option<Vec<SettingsEntry>>,
}

/// **One thing charter does not take from a settings file as it stands** (#1292): the core's
/// sentence, and the key it is about (`purlis_core::settings::Refusal`), so the window links it to
/// the setting that mends it without reading the sentence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SettingsRefusal {
    /// The reader's sentence, word for word.
    pub why: String,
    /// The key it is about, one step per table or key (an extension id with dots in it is one
    /// step); for a workspace's file, the key under `settings`. `null` when it is about the
    /// whole file, or about no key a setting is at.
    pub key: Option<Vec<String>>,
}

impl From<settings::Refusal> for SettingsRefusal {
    fn from(one: settings::Refusal) -> Self {
        Self {
            why: one.why,
            key: one.key,
        }
    }
}

/// One entry of a collection, as the core lists it (`purlis_core::settings::collection::Listed`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SettingsEntry {
    /// Which collection: `forges` or `hosts` (the project's sandbox hosts) in the Shared file,
    /// `profiles` or `myHosts` (yours) in the Local one.
    pub collection: String,
    /// Opaque: what a remove is sent by. A different one once the entry moved or changed.
    pub id: String,
    pub label: String,
    /// The path every key of the entry is under.
    pub keys: Vec<SettingsStep>,
    /// The Add form's values that would write it again, by the entry's key.
    pub values: Vec<EntryValue>,
    /// Why a profile's icon fell back to its monogram (#3137), a sentence purlis wrote, never
    /// anything from the file. Optional in the window's type, as only a profile has one.
    #[specta(optional)]
    pub icon_fell_back: Option<String>,
}

/// One field of a collection entry, as the Add form holds it: a list is one entry per line.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct EntryValue {
    pub field: String,
    pub value: String,
}

/// Both files.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct ProjectSettings {
    pub shared: SettingsFile,
    pub local: SettingsFile,
}

/// What a save is: Edit as TOML's whole text, or a form's changes to the text it was read as.
#[derive(Debug, Clone, PartialEq, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SettingsChange {
    Raw { text: String },
    Edits { edits: Vec<SettingsEdit> },
}

/// Set the key at `path` to `value`, or remove it when `value` is `null`.
#[derive(Debug, Clone, PartialEq, serde::Deserialize, specta::Type)]
pub struct SettingsEdit {
    pub path: Vec<SettingsStep>,
    pub value: Option<SettingsValue>,
}

/// What a save answered: the file as it now stands, or every reason nothing was written.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SettingsSaved {
    Saved { file: SettingsFile },
    Refused { reasons: Vec<String> },
}

/// **The window check on a Project or Workspace settings write** (#10003, spec #9987 story 70):
/// refused unless `window`, the window that asked, is one of `plane`'s window set, the window
/// holding it or one of its tab windows ([`crate::planes::Showing::settings_written_from`]).
/// Every command its tests' `WINDOW_CHECKED_WRITES` table names asks it before it writes
/// anything.
pub(crate) fn written_from<R: tauri::Runtime>(
    window: &tauri::Window<R>,
    plane: &PlaneId,
) -> Result<(), String> {
    use tauri::Manager as _;
    window
        .state::<crate::planes::Showing>()
        .settings_written_from(window.label(), plane)
}

/// Both of this plane's settings files, and what charter says about each.
///
/// On a blocking thread: the Local file's check asks git whether it is ignored.
#[tauri::command]
#[specta::specta]
pub async fn project_settings(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<ProjectSettings, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        Ok(ProjectSettings {
            shared: file_of(&root, SettingsWhich::Shared)?,
            local: file_of(&root, SettingsWhich::Local)?,
        })
    })
    .await
    .map_err(|err| format!("reading the settings did not finish: {err}"))?
}

/// Write one file: checked with the core's rules, written with its `toml_edit` writer.
///
/// `base` is the text the window read (`null`: the file was not there), so a file changed on
/// disk since is refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn save_project_settings(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    which: SettingsWhich,
    base: Option<String>,
    change: SettingsChange,
) -> Result<SettingsSaved, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let saved =
        tauri::async_runtime::spawn_blocking(move || save(&root, which, base.as_deref(), change))
            .await
            .map_err(|err| format!("saving the settings did not finish: {err}"))??;
    // This machine's file may hold `[chats] hibernate_after`: the gate reads it again at once.
    if which == SettingsWhich::Local && matches!(saved, SettingsSaved::Saved { .. }) {
        held.local_settings_written();
    }
    Ok(saved)
}

/// The command above, without a runtime.
pub(crate) fn save(
    root: &std::path::Path,
    which: SettingsWhich,
    base: Option<&str>,
    change: SettingsChange,
) -> Result<SettingsSaved, String> {
    // Your own levels this window's edits set (#2071): confirmed as set once the file is
    // written. A raw save confirms none: its text may hold a level something else wrote.
    let levels = match (&which, &change) {
        (SettingsWhich::Local, SettingsChange::Edits { edits }) => levels_set(edits),
        _ => Vec::new(),
    };
    let text = match change {
        SettingsChange::Raw { text } => text,
        SettingsChange::Edits { edits } => {
            let edits: Vec<Edit> = edits.into_iter().map(edit_of).collect::<Result<_, _>>()?;
            let text = match settings::edited(base.unwrap_or_default(), &edits) {
                Ok(text) => text,
                Err(why) => return Ok(SettingsSaved::Refused { reasons: vec![why] }),
            };
            // A per-key row of a `[[forge]]` block is held to the forges collection's own
            // rule, one host is one forge, as its Add is (#1241).
            let reasons = match which {
                SettingsWhich::Shared => settings::forges::edited(base.unwrap_or_default(), &text),
                SettingsWhich::Local => Vec::new(),
            };
            if !reasons.is_empty() {
                return Ok(SettingsSaved::Refused { reasons });
            }
            text
        }
    };
    // A preset turned on or off here, by you, is one this machine has seen (#1385), unless
    // another change was already waiting to be told: recorded as written (#1550).
    let shared = matches!(which, SettingsWhich::Shared);
    let pending = shared.then(|| Pending::now(root));
    match settings::save(root, which.into(), base, &text) {
        Ok(()) if shared => {
            if let Some(pending) = pending {
                pending.seen_by_you(root, &text);
            }
            Ok(SettingsSaved::Saved {
                file: file_of(root, which)?,
            })
        }
        Ok(()) => {
            for (persona, level) in &levels {
                purlis_core::sandbox::personal::set_by_you(root, persona.as_deref(), *level)?;
            }
            Ok(SettingsSaved::Saved {
                file: file_of(root, which)?,
            })
        }
        Err(reasons) => Ok(SettingsSaved::Refused { reasons }),
    }
}

/// Each level slot `edits` set or took out: `[sandbox] level` (`None`, the project's) and
/// `[sandbox.personas] <persona>`. A value that is not a level is left for the save to refuse.
fn levels_set(
    edits: &[SettingsEdit],
) -> Vec<(
    Option<String>,
    Option<purlis_core::sandbox::personal::Choice>,
)> {
    use purlis_core::sandbox::personal::{self, Choice};
    edits
        .iter()
        .filter_map(|edit| {
            let keys: Vec<&str> = edit
                .path
                .iter()
                .map(|step| match step {
                    SettingsStep::Key(key) => Some(key.as_str()),
                    SettingsStep::Index(_) => None,
                })
                .collect::<Option<_>>()?;
            let slot = match keys.as_slice() {
                [table, personal::LEVEL] if *table == purlis_core::sandbox::TABLE => None,
                [table, personal::PERSONAS, name] if *table == purlis_core::sandbox::TABLE => {
                    Some((*name).to_owned())
                }
                _ => return None,
            };
            let level = match &edit.value {
                None => None,
                Some(SettingsValue::Text(word)) => Some(Choice::of_word(word)?),
                Some(_) => return None,
            };
            Some((slot, level))
        })
        .collect()
}

/// Whether a change to the project's presets, and to its hosts, was waiting to be told before
/// this window wrote the shared file: one that was is told with the window's own, and the
/// window's own is not recorded as seen.
#[derive(Debug, Clone, Copy)]
struct Pending {
    presets: bool,
    hosts: bool,
}

impl Pending {
    fn now(root: &std::path::Path) -> Self {
        Self {
            presets: purlis_core::sandbox::local::presets_changed(root).is_some(),
            hosts: purlis_core::sandbox::local::hosts_changed(root).is_some(),
        }
    }

    /// Records the presets and the hosts `written`, the shared file as this window wrote it,
    /// as seen by the person who wrote it.
    fn seen_by_you(self, root: &std::path::Path, written: &str) {
        purlis_core::sandbox::local::presets_seen_by_you(root, self.presets, written);
        purlis_core::sandbox::local::hosts_seen_by_you(root, self.hosts, written);
    }
}

/// What a move answered: both files as they now stand, or every reason neither was written.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SettingsMoved {
    /// Boxed: both files are far larger than a refusal.
    Moved {
        settings: Box<ProjectSettings>,
    },
    Refused {
        reasons: Vec<String>,
    },
}

/// Move the values at `paths` into `to`, out of the other file: the Settings tab's "Shared /
/// Only on this machine" choice (SE-18). Both files are written or neither is
/// (`purlis_core::settings::move_keys`).
///
/// `shared_base` and `local_base` are the texts the window read (`null`: not there), so a file
/// changed on disk since is refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn move_project_settings(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    to: SettingsWhich,
    shared_base: Option<String>,
    local_base: Option<String>,
    paths: Vec<Vec<SettingsStep>>,
) -> Result<SettingsMoved, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        move_keys(
            &root,
            to,
            shared_base.as_deref(),
            local_base.as_deref(),
            paths,
        )
    })
    .await
    .map_err(|err| format!("moving the setting did not finish: {err}"))?
}

/// [`move_project_settings`], without a runtime.
pub(crate) fn move_keys(
    root: &std::path::Path,
    to: SettingsWhich,
    shared_base: Option<&str>,
    local_base: Option<&str>,
    paths: Vec<Vec<SettingsStep>>,
) -> Result<SettingsMoved, String> {
    let paths: Vec<Vec<Step>> = paths
        .into_iter()
        .map(|path| path.into_iter().map(core_step).collect())
        .collect();
    let (from_base, to_base) = match to {
        SettingsWhich::Shared => (local_base, shared_base),
        SettingsWhich::Local => (shared_base, local_base),
    };
    // A move always writes the shared file, from or to: a preset or a host it changes there is
    // yours, as a save's is (#1385, #1550), unless another change was already waiting.
    let pending = Pending::now(root);
    match settings::move_keys(root, to.into(), from_base, to_base, &paths) {
        Ok(shared) => {
            pending.seen_by_you(root, &shared);
            Ok(SettingsMoved::Moved {
                settings: Box::new(ProjectSettings {
                    shared: file_of(root, SettingsWhich::Shared)?,
                    local: file_of(root, SettingsWhich::Local)?,
                }),
            })
        }
        Err(reasons) => Ok(SettingsMoved::Refused { reasons }),
    }
}

// ---------------------------------------------------------------------------------------
// Settings collections: adding and removing an entry (ST-3, #1227)
// ---------------------------------------------------------------------------------------

/// One field of an entry the core refused, and why: the field is the entry's own key.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct EntryFieldRefusal {
    pub field: String,
    pub why: String,
}

/// Something that uses an entry, which stops its removal. `group` is the Settings group it is
/// changed in (`project.saving`) when it is a setting; `follows`, whether a rename everywhere
/// (#1380) changes it too, in the one write that renames the entry. `level` and `target` say
/// where it is changed when that is not the entry's own level (#1241): a persona's tab, a
/// workspace's settings. Both null for one changed at the entry's own level.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct EntryReferrer {
    pub what: String,
    pub group: Option<String>,
    pub follows: bool,
    /// Optional on the wire, so a referrer written before #1241 still reads as one changed
    /// at the entry's own level.
    #[specta(optional)]
    pub level: Option<ReferrerLevel>,
    /// The workspace or the persona, by name, at those levels.
    #[specta(optional)]
    pub target: Option<String>,
}

/// The level a referrer is changed at, when it is not the entry's own
/// (`purlis_core::settings::collection::Elsewhere`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ReferrerLevel {
    Project,
    Workspace,
    Persona,
    You,
}

impl From<settings::collection::Referrer> for EntryReferrer {
    fn from(one: settings::collection::Referrer) -> Self {
        use settings::collection::Elsewhere;
        let (level, target) = match one.elsewhere {
            None => (None, None),
            Some(Elsewhere::Project) => (Some(ReferrerLevel::Project), None),
            Some(Elsewhere::You) => (Some(ReferrerLevel::You), None),
            Some(Elsewhere::Workspace(name)) => (Some(ReferrerLevel::Workspace), Some(name)),
            Some(Elsewhere::Persona(name)) => (Some(ReferrerLevel::Persona), Some(name)),
        };
        Self {
            what: one.what,
            group: one.group.map(|group| group.id().to_owned()),
            follows: one.follows,
            level,
            target,
        }
    }
}

/// What adding or removing a collection entry answered: the file as it now stands, or every
/// reason nothing was written — by field, by what uses the entry, and for the whole write
/// (`purlis_core::settings::collection::Refusal`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EntryWritten {
    /// Written. `added` is the entry's identity after an add or a rename (ST-4); `removed` the
    /// entry a remove took, as the Add form would write it again: what each one's Undo is made
    /// of (D-ST3-i).
    Saved {
        file: SettingsFile,
        added: Option<String>,
        removed: Option<Vec<EntryValue>>,
    },
    Refused {
        fields: Vec<EntryFieldRefusal>,
        referrers: Vec<EntryReferrer>,
        reasons: Vec<String>,
    },
}

/// A `[[forge]]` block as the Add form sends it, each field as typed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct ForgeEntry {
    pub kind: String,
    pub owner: String,
    pub host: String,
    pub exclude: Vec<String>,
}

/// Add a `[[forge]]` block to `charter.toml`, checked whole by the core
/// (`purlis_core::settings::forges::add`).
///
/// `base` is the text the window read (`null`: not there), so a file changed on disk since is
/// refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn add_project_forge(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    entry: ForgeEntry,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || add_forge(&root, base.as_deref(), entry))
        .await
        .map_err(|err| format!("adding the forge did not finish: {err}"))?
}

/// [`add_project_forge`], without a runtime.
pub(crate) fn add_forge(
    root: &std::path::Path,
    base: Option<&str>,
    entry: ForgeEntry,
) -> Result<EntryWritten, String> {
    let entry = settings::forges::Entry {
        kind: entry.kind,
        owner: entry.owner,
        host: entry.host,
        exclude: entry.exclude,
    };
    match settings::forges::add(root, base, &entry) {
        Ok(id) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Shared)?,
            added: Some(id),
            removed: None,
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Remove the `[[forge]]` block called `id` (as `charter.toml`'s `entries` list it) — refused,
/// naming them, while a repo or a setting uses it (`purlis_core::settings::forges::remove`).
///
/// `base` is the text the entries were drawn from, so an entry that moved or changed since is
/// refused rather than another removed.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn remove_project_forge(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    id: String,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || remove_forge(&root, base.as_deref(), &id))
        .await
        .map_err(|err| format!("removing the forge did not finish: {err}"))?
}

/// [`remove_project_forge`], without a runtime.
pub(crate) fn remove_forge(
    root: &std::path::Path,
    base: Option<&str>,
    id: &str,
) -> Result<EntryWritten, String> {
    match settings::forges::remove(root, base, id) {
        Ok(took) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Shared)?,
            added: None,
            removed: Some(values_on_the_wire(vec![
                ("kind", took.kind),
                ("owner", took.owner),
                ("host", took.host),
                ("exclude", took.exclude.join("\n")),
            ])),
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// A harness profile as the Add form sends it, each field as typed: the command one argument
/// per entry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct ProfileEntry {
    pub name: String,
    pub kind: String,
    pub command: Vec<String>,
}

/// Add a `[harness.<name>]` profile to the project's local settings file, checked whole by the
/// core's profile rules (`purlis_core::settings::harness_profiles::add`). Its first run still
/// asks for approval.
///
/// `base` is the text the window read (`null`: not there), so a file changed on disk since is
/// refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn add_project_profile(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    entry: ProfileEntry,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || add_profile(&root, base.as_deref(), entry))
        .await
        .map_err(|err| format!("adding the profile did not finish: {err}"))?
}

/// [`add_project_profile`], without a runtime.
pub(crate) fn add_profile(
    root: &std::path::Path,
    base: Option<&str>,
    entry: ProfileEntry,
) -> Result<EntryWritten, String> {
    let entry = settings::harness_profiles::Entry {
        name: entry.name,
        kind: entry.kind,
        command: entry.command,
    };
    match settings::harness_profiles::add(root, base, &entry) {
        Ok(id) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Local)?,
            added: Some(id),
            removed: None,
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Remove the profile called `id` (as the local file's `entries` list it) — refused, naming
/// them, while a `[harness] default` uses it
/// (`purlis_core::settings::harness_profiles::remove`).
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn remove_project_profile(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    id: String,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || remove_profile(&root, base.as_deref(), &id))
        .await
        .map_err(|err| format!("removing the profile did not finish: {err}"))?
}

/// [`remove_project_profile`], without a runtime.
pub(crate) fn remove_profile(
    root: &std::path::Path,
    base: Option<&str>,
    id: &str,
) -> Result<EntryWritten, String> {
    match settings::harness_profiles::remove(root, base, id) {
        Ok(took) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Local)?,
            added: None,
            removed: Some(values_on_the_wire(vec![
                ("name", took.name),
                ("kind", took.kind),
                ("command", took.command.join("\n")),
            ])),
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Rename the profile called `id` to `to`. Plainly, only while nothing uses it — refused,
/// naming them, otherwise, each saying whether it `follows` a rename everywhere: that refusal is
/// what the window shows before anything changes. `everywhere` renames it and every user that
/// follows in one write, and is refused the same way while one does not (#1380;
/// `purlis_core::settings::harness_profiles::rename_everywhere`). Answers the renamed entry's
/// identity as `added`: what its Undo renames back, the same way.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn rename_project_profile(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    id: String,
    to: String,
    everywhere: bool,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        rename_profile(&root, base.as_deref(), &id, &to, everywhere)
    })
    .await
    .map_err(|err| format!("renaming the profile did not finish: {err}"))?
}

/// [`rename_project_profile`], without a runtime.
pub(crate) fn rename_profile(
    root: &std::path::Path,
    base: Option<&str>,
    id: &str,
    to: &str,
    everywhere: bool,
) -> Result<EntryWritten, String> {
    let renamed = if everywhere {
        settings::harness_profiles::rename_everywhere(root, base, id, to)
    } else {
        settings::harness_profiles::rename(root, base, id, to)
    };
    match renamed {
        Ok(id) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Local)?,
            added: Some(id),
            removed: None,
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Add a host to the sandbox's Internet access (#1341): `shared` is the project's, in
/// `charter.toml`, which every teammate follows; `local` is yours, in `charter.local.toml`, on
/// this machine only. The core checks it and says why it refuses one
/// (`purlis_core::settings::hosts::add`).
///
/// `base` is the text the window read (`null`: not there), so a file changed on disk since is
/// refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn add_sandbox_host(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    which: SettingsWhich,
    base: Option<String>,
    host: String,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    let network = planes.network().cloned();
    tauri::async_runtime::spawn_blocking(move || {
        let written = add_host(&root, which, base.as_deref(), &host)?;
        crate::network::record_settings_host(network.as_ref(), &root, &written, true, which);
        Ok(written)
    })
    .await
    .map_err(|err| format!("adding the host did not finish: {err}"))?
}

/// **The host field, checked as it is typed** (#1405): why `host` is not a host the sandbox
/// takes, or `null` when it is one. The core's own parser
/// (`purlis_core::sandbox::hosts::Host::parse`), so the field and Add refuse the same text with
/// the same sentence; reads nothing and writes nothing. Add still asks the core again, which
/// also checks the file and an administrator's policy.
#[tauri::command]
#[specta::specta]
pub fn check_sandbox_host(host: String) -> Option<String> {
    purlis_core::sandbox::hosts::Host::parse(&host).err()
}

/// [`add_sandbox_host`], without a runtime.
pub(crate) fn add_host(
    root: &std::path::Path,
    which: SettingsWhich,
    base: Option<&str>,
    host: &str,
) -> Result<EntryWritten, String> {
    match settings::hosts::add(root, which.into(), base, host) {
        Ok(id) => Ok(EntryWritten::Saved {
            file: file_of(root, which)?,
            added: Some(id),
            removed: None,
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Remove the host called `id` (as the file's `entries` list it) from the sandbox's Internet
/// access at `which`'s level (`purlis_core::settings::hosts::remove`).
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn remove_sandbox_host(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    which: SettingsWhich,
    base: Option<String>,
    id: String,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    let network = planes.network().cloned();
    tauri::async_runtime::spawn_blocking(move || {
        let written = remove_host(&root, which, base.as_deref(), &id)?;
        crate::network::record_settings_host(network.as_ref(), &root, &written, false, which);
        Ok(written)
    })
    .await
    .map_err(|err| format!("removing the host did not finish: {err}"))?
}

/// [`remove_sandbox_host`], without a runtime.
pub(crate) fn remove_host(
    root: &std::path::Path,
    which: SettingsWhich,
    base: Option<&str>,
    id: &str,
) -> Result<EntryWritten, String> {
    match settings::hosts::remove(root, which.into(), base, id) {
        Ok(took) => Ok(EntryWritten::Saved {
            file: file_of(root, which)?,
            added: None,
            removed: Some(values_on_the_wire(vec![("host", took)])),
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// Confirm your own host called `id` in `charter.local.toml` (#1341): one Settings did not add
/// on this machine (a chat's edit, or a file from elsewhere) reaches nothing until it is
/// confirmed here (`purlis_core::settings::hosts::confirm`).
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn confirm_sandbox_host(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    base: Option<String>,
    id: String,
) -> Result<EntryWritten, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    let network = planes.network().cloned();
    tauri::async_runtime::spawn_blocking(move || {
        let written = confirm_host(&root, base.as_deref(), &id)?;
        crate::network::record_settings_host(
            network.as_ref(),
            &root,
            &written,
            true,
            SettingsWhich::Local,
        );
        Ok(written)
    })
    .await
    .map_err(|err| format!("confirming the host did not finish: {err}"))?
}

/// [`confirm_sandbox_host`], without a runtime.
pub(crate) fn confirm_host(
    root: &std::path::Path,
    base: Option<&str>,
    id: &str,
) -> Result<EntryWritten, String> {
    match settings::hosts::confirm(root, base, id) {
        Ok(id) => Ok(EntryWritten::Saved {
            file: file_of(root, SettingsWhich::Local)?,
            added: Some(id),
            removed: None,
        }),
        Err(refusal) => Ok(refused(refusal)),
    }
}

/// A collection write's refusal, for the wire.
fn refused(refusal: settings::collection::Refusal) -> EntryWritten {
    EntryWritten::Refused {
        fields: refusal
            .fields
            .into_iter()
            .map(|one| EntryFieldRefusal {
                field: one.field.to_owned(),
                why: one.why,
            })
            .collect(),
        referrers: refusal
            .referrers
            .into_iter()
            .map(EntryReferrer::from)
            .collect(),
        reasons: refusal.file,
    }
}

pub(crate) fn file_of(
    root: &std::path::Path,
    which: SettingsWhich,
) -> Result<SettingsFile, String> {
    let read = settings::read(root, which.into())?;
    if matches!(which, SettingsWhich::Local) {
        // Your own hosts the file no longer lists leave this machine's record of them (#1405),
        // whenever Settings reads or saves the file, so a host taken out by hand grants nothing
        // when it is written back until it is confirmed again. Best effort: a record left as it
        // was grants nothing more while the file does not list the host.
        let _ = purlis_core::sandbox::local::forget_hosts_not_in(
            root,
            read.exists.then_some(read.text.as_str()),
        );
        // Your levels too (#2071): one taken out by hand is not confirmed when written back.
        purlis_core::sandbox::personal::forget_not_in(
            root,
            read.exists.then_some(read.text.as_str()),
        );
    }
    let fields = settings::fields(&read.text);
    Ok(SettingsFile {
        which,
        file: read.file.to_owned(),
        exists: read.exists,
        refusals: read.refusals.into_iter().map(Into::into).collect(),
        parsed: fields.is_some(),
        fields: fields_on_the_wire(fields.unwrap_or_default()),
        entries: entries_of(root, which, &read.text),
        text: read.text,
    })
}

/// The collections `which` is the home of, listed by the core: the Shared file's forges and
/// the project's sandbox hosts, and the Local file's harness profiles (ST-4) and your own
/// sandbox hosts (#1341).
fn entries_of(
    root: &std::path::Path,
    which: SettingsWhich,
    text: &str,
) -> Option<Vec<SettingsEntry>> {
    let core: Which = which.into();
    let own = match which {
        SettingsWhich::Shared => ("forges", settings::forges::listed(text)),
        SettingsWhich::Local => ("profiles", settings::harness_profiles::listed(text)),
    };
    let hosts = (
        settings::hosts::collection(core),
        settings::hosts::listed_at(root, core, text),
    );
    // The icons the Local file's profiles name, and the config home only once one does.
    let icons = match which {
        SettingsWhich::Shared => Default::default(),
        SettingsWhich::Local => settings::harness_profiles::icons(text),
    };
    let config_root = if icons.is_empty() {
        None
    } else {
        purlis_core::machine::config_root_if_there()
    };
    let fell_back = |collection: &str, values: &[(&'static str, String)]| {
        if collection != "profiles" {
            return None;
        }
        let (_, name) = values.iter().find(|(field, _)| *field == "name")?;
        let icon = icons.get(name)?;
        purlis_core::harness_icon::fell_back(Some(icon), config_root.as_deref()).map(str::to_owned)
    };
    let entries: Vec<SettingsEntry> = [own, hosts]
        .into_iter()
        .flat_map(|(collection, listed)| {
            let fell_back = &fell_back;
            listed.into_iter().map(move |one| SettingsEntry {
                collection: collection.to_owned(),
                id: one.id,
                label: one.label,
                keys: one.keys.into_iter().map(step_of).collect(),
                icon_fell_back: fell_back(collection, &one.values),
                values: values_on_the_wire(one.values),
            })
        })
        .collect();
    (!entries.is_empty()).then_some(entries)
}

fn values_on_the_wire(values: Vec<(&'static str, String)>) -> Vec<EntryValue> {
    values
        .into_iter()
        .map(|(field, value)| EntryValue {
            field: field.to_owned(),
            value,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// How far a save goes, as the two files decide it (charter-app#300, ADR 0051)
// ---------------------------------------------------------------------------------------

/// One save setting as the project has it: its value, and the file that decided it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct InForce {
    /// As the files write it — a mode's word, a branch, `on` or `off`, a quiet period as `30s`
    /// or `2m` — or `null` where no value is the answer: a mode the Saving view asks for, a
    /// branch the plane or repo already has.
    pub value: Option<String>,
    /// `default`, `shared` or `local`.
    pub source: String,
}

/// `[plane]`, as `planesave::Settings` resolves it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PlaneInForce {
    pub mode: InForce,
    /// Whether the mode is `charter.toml`'s `[memory] share`, the deprecated alias.
    pub from_share: bool,
    pub branch: InForce,
    pub save_branch: InForce,
    pub sign: InForce,
    pub autosave: InForce,
    pub autosave_after: InForce,
}

/// `[repos.<name>]` for one repo, as `planesave::Settings::repo` resolves it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RepoInForce {
    /// Its name in `inventory/repos.json`, or in a file's `[repos]`.
    pub name: String,
    pub mode: InForce,
    pub branch: InForce,
    pub sign: InForce,
    pub autosave: InForce,
    pub autosave_after: InForce,
}

/// How far a save of the plane and of each repo goes in this project, and which file decided
/// each key: what the Settings tab's Saving group says beside each control.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SavingInForce {
    pub plane: PlaneInForce,
    /// One per repo `inventory/repos.json` catalogues, in its order, then one per repo only a
    /// file's `[repos]` names.
    pub repos: Vec<RepoInForce>,
    /// Why `charter.local.toml` had no say in `[plane]`, when git would carry it and it set a
    /// save key there (charter-app#319): what the Plane group says.
    pub plane_left_out: Option<String>,
    /// The same for `[repos]`: what the Repos group says.
    pub repos_left_out: Option<String>,
}

/// The plane's and each repo's save settings in force — `planesave::Settings`, the one
/// resolver every save asks, shaped for the wire.
///
/// On a blocking thread: the Local file's check asks git whether it is ignored.
#[tauri::command]
#[specta::specta]
pub async fn project_saving_in_force(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<SavingInForce, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || saving_in_force(&root))
        .await
        .map_err(|err| format!("reading how this project saves did not finish: {err}"))
}

/// [`project_saving_in_force`], without a runtime.
pub(crate) fn saving_in_force(root: &std::path::Path) -> SavingInForce {
    use purlis_core::planesave::{Mode, Resolved, Settings};

    fn said<T>(resolved: &Resolved<T>, value: Option<String>) -> InForce {
        InForce {
            value,
            source: resolved.source.as_str().to_owned(),
        }
    }
    let mode = |r: &Resolved<Mode>| said(r, Some(r.value.as_str().to_owned()));
    let branch = |r: &Resolved<Option<String>>| said(r, r.value.clone());
    let on = |r: &Resolved<bool>| said(r, Some(if r.value { "on" } else { "off" }.to_owned()));
    let quiet = |r: &Resolved<std::time::Duration>| said(r, Some(quiet_period(r.value)));

    let settings = Settings::read(root);
    let plane = &settings.plane;
    SavingInForce {
        plane: PlaneInForce {
            mode: said(&plane.mode, plane.mode.value.map(|m| m.as_str().to_owned())),
            from_share: plane.from_share,
            branch: branch(&plane.branch),
            save_branch: branch(&plane.save_branch),
            sign: on(&plane.sign),
            autosave: on(&plane.autosave),
            autosave_after: quiet(&plane.autosave_after),
        },
        repos: settings
            .repo_names(root)
            .into_iter()
            .map(|name| {
                let repo = settings.repo(&name);
                RepoInForce {
                    mode: mode(&repo.mode),
                    branch: branch(&repo.branch),
                    sign: on(&repo.sign),
                    autosave: on(&repo.autosave),
                    autosave_after: quiet(&repo.autosave_after),
                    name,
                }
            })
            .collect(),
        plane_left_out: settings.plane_left_out.clone(),
        repos_left_out: settings.repos_left_out.clone(),
    }
}

/// A quiet period as the files write it: whole minutes as `2m`, anything else as seconds.
fn quiet_period(period: std::time::Duration) -> String {
    let secs = period.as_secs();
    if secs > 0 && secs.is_multiple_of(60) {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}

// ---------------------------------------------------------------------------------------
// A workspace's settings (charter-app#280)
// ---------------------------------------------------------------------------------------

/// A workspace's settings — the `settings` of its `workspace.json` — as Settings draws them at
/// the Workspace level. The same shape as a [`SettingsFile`]; its whole text is edited under Edit
/// as JSON (NO-7, #1232), as a project's files are under Edit as TOML.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct WorkspaceSettings {
    pub workspace: String,
    /// `workspaces/<ws>/workspace.json`.
    pub file: String,
    /// Whether it is there. One that is not is created by the first save.
    pub exists: bool,
    /// Its text: what a save is checked against, so an edit made elsewhere since is never
    /// written over.
    pub text: String,
    /// What charter does not take from its settings as they stand, in the core's words, each
    /// with its key under `settings` (#1292).
    pub refusals: Vec<SettingsRefusal>,
    /// Whether a form can change it: a JSON object, or no file yet.
    pub parsed: bool,
    /// Every value in its settings, by its path under `settings`.
    pub fields: Vec<SettingsField>,
    /// Whether the workspace is LIVE, so the file is committed and the team sees it.
    pub live: bool,
}

/// What a workspace settings save answered.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkspaceSettingsSaved {
    Saved { settings: WorkspaceSettings },
    Refused { reasons: Vec<String> },
}

/// One workspace's settings, and what charter says about them.
#[tauri::command]
#[specta::specta]
pub async fn workspace_settings(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<WorkspaceSettings, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || workspace_of(&root, &workspace))
        .await
        .map_err(|err| format!("reading the workspace's settings did not finish: {err}"))?
}

/// Change one workspace's `workspace.json`: a form's changes to its settings, written with every
/// other key kept, or Edit as JSON's whole text (NO-7, #1232) — each checked by the readers of
/// the project's files (`purlis_core::settings::workspace`).
///
/// `base` is the text the window read (`null`: the file was not there), so a file changed on
/// disk since is refused rather than overwritten.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn save_workspace_settings(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    base: Option<String>,
    change: SettingsChange,
) -> Result<WorkspaceSettingsSaved, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        save_workspace(&root, &workspace, base.as_deref(), change)
    })
    .await
    .map_err(|err| format!("saving the workspace's settings did not finish: {err}"))?
}

/// [`save_workspace_settings`], without a runtime.
pub(crate) fn save_workspace(
    root: &std::path::Path,
    workspace: &str,
    base: Option<&str>,
    change: SettingsChange,
) -> Result<WorkspaceSettingsSaved, String> {
    let saved = match change {
        SettingsChange::Raw { text } => {
            settings::workspace::save_text(root, workspace, base, &text)
        }
        SettingsChange::Edits { edits } => {
            let edits: Vec<Edit> = edits.into_iter().map(edit_of).collect::<Result<_, _>>()?;
            settings::workspace::save(root, workspace, base, &edits)
        }
    };
    match saved {
        Ok(()) => Ok(WorkspaceSettingsSaved::Saved {
            settings: workspace_of(root, workspace)?,
        }),
        Err(reasons) => Ok(WorkspaceSettingsSaved::Refused { reasons }),
    }
}

pub(crate) fn workspace_of(
    root: &std::path::Path,
    workspace: &str,
) -> Result<WorkspaceSettings, String> {
    let read = settings::workspace::read_file(root, workspace)?;
    Ok(WorkspaceSettings {
        workspace: workspace.to_owned(),
        file: read.file,
        exists: read.exists,
        text: read.text,
        refusals: read.refusals.into_iter().map(Into::into).collect(),
        parsed: read.parsed,
        fields: fields_on_the_wire(read.fields),
        live: read.live,
    })
}

fn fields_on_the_wire(fields: Vec<(Vec<Step>, Found)>) -> Vec<SettingsField> {
    fields
        .into_iter()
        .map(|(path, value)| SettingsField {
            path: path.into_iter().map(step_of).collect(),
            value: value_of(value),
        })
        .collect()
}

fn step_of(step: Step) -> SettingsStep {
    match step {
        Step::Key(key) => SettingsStep::Key(key),
        Step::Index(at) => SettingsStep::Index(u32::try_from(at).unwrap_or(u32::MAX)),
    }
}

/// Exact up to 2^53, which is every number a form writes; beyond it Edit as TOML shows the
/// digits and the form does not offer to change them.
const MOST_EXACT: u64 = 1 << 53;

fn value_of(found: Found) -> SettingsValue {
    match found {
        Found::Value(Value::Text(text)) => SettingsValue::Text(text),
        Found::Value(Value::Integer(n)) if n.unsigned_abs() <= MOST_EXACT => {
            SettingsValue::Integer(n as f64)
        }
        Found::Value(Value::Integer(n)) => SettingsValue::Other(n.to_string()),
        Found::Value(Value::Bool(b)) => SettingsValue::Bool(b),
        Found::Value(Value::List(items)) => SettingsValue::List(items),
        Found::Other(toml) => SettingsValue::Other(toml),
    }
}

fn edit_of(edit: SettingsEdit) -> Result<Edit, String> {
    Ok(Edit {
        path: edit.path.into_iter().map(core_step).collect(),
        value: edit.value.map(value_to_core).transpose()?,
    })
}

fn core_step(step: SettingsStep) -> Step {
    match step {
        SettingsStep::Key(key) => Step::Key(key),
        SettingsStep::Index(at) => Step::Index(at as usize),
    }
}

fn value_to_core(value: SettingsValue) -> Result<Value, String> {
    Ok(match value {
        SettingsValue::Text(text) => Value::Text(text),
        SettingsValue::Integer(n) if n.fract() == 0.0 && n.abs() <= MOST_EXACT as f64 => {
            Value::Integer(n as i64)
        }
        SettingsValue::Integer(n) => {
            return Err(format!("{n} is not a whole number a form can write"));
        }
        SettingsValue::Bool(b) => Value::Bool(b),
        SettingsValue::List(items) => Value::List(items),
        SettingsValue::Other(_) => {
            return Err("that value is only changed under Edit as TOML".to_owned());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Every command that writes a Project or Workspace setting** (#10003), with the source file
    /// it is defined in: each takes the calling window and asks [`written_from`] first, and none is
    /// served over the session link (`purlis_session_protocol::ui::window_only`). The tests below
    /// fail when one of them lacks the check, and when a command of the app that names a project
    /// is neither here nor in [`NOT_SETTINGS_WRITES`].
    const WINDOW_CHECKED_WRITES: &[(&str, &str)] = &[
        ("settings.rs", "save_project_settings"),
        ("settings.rs", "move_project_settings"),
        ("settings.rs", "add_project_forge"),
        ("settings.rs", "remove_project_forge"),
        ("settings.rs", "add_project_profile"),
        ("settings.rs", "remove_project_profile"),
        ("settings.rs", "rename_project_profile"),
        ("settings.rs", "add_sandbox_host"),
        ("settings.rs", "remove_sandbox_host"),
        ("settings.rs", "confirm_sandbox_host"),
        ("settings.rs", "save_workspace_settings"),
        ("sandboxing.rs", "revoke_sandbox_grant"),
        ("personas.rs", "persona_set_profile"),
        ("extensions.rs", "theme_choose"),
        ("extensions.rs", "theme_levels_adopt"),
        ("themegallery.rs", "theme_choose_option"),
        ("dockerpools.rs", "set_project_chats_run_on"),
        ("dockerpools.rs", "set_chats_run_on"),
        ("dockerpools.rs", "follow_project_chats_run_on"),
        ("dockerpools.rs", "set_send_leaves_out"),
        ("dockerpools.rs", "set_send_from_forge"),
        ("saving.rs", "choose_plane_mode"),
        ("hibernation.rs", "set_hibernate_after"),
        ("chatcard.rs", "set_task_screens"),
        ("sandboxing.rs", "list_grantable_folder"),
        ("sandboxing.rs", "unlist_grantable_folder"),
        ("yoursandbox.rs", "confirm_sandbox_level"),
    ];

    /// The source of a file [`WINDOW_CHECKED_WRITES`] names.
    fn source_of(file: &str) -> &'static str {
        match file {
            "settings.rs" => include_str!("settings.rs"),
            "sandboxing.rs" => include_str!("sandboxing.rs"),
            "personas.rs" => include_str!("personas.rs"),
            "extensions.rs" => include_str!("extensions.rs"),
            "themegallery.rs" => include_str!("themegallery.rs"),
            "dockerpools.rs" => include_str!("dockerpools.rs"),
            "saving.rs" => include_str!("saving.rs"),
            "hibernation.rs" => include_str!("hibernation.rs"),
            "chatcard.rs" => include_str!("chatcard.rs"),
            "yoursandbox.rs" => include_str!("yoursandbox.rs"),
            other => panic!("the table names {other}, which this test does not read"),
        }
    }

    /// The text of command `name` in `source`, from its `fn` line to its closing brace.
    fn command_text<'a>(source: &'a str, name: &str) -> &'a str {
        let start = source
            .find(&format!("pub async fn {name}("))
            .or_else(|| source.find(&format!("pub fn {name}(")))
            .or_else(|| source.find(&format!("pub(crate) async fn {name}(")))
            .unwrap_or_else(|| panic!("no command {name} found"));
        let rest = &source[start..];
        let end = rest.find("\n}\n").unwrap_or(rest.len());
        &rest[..end]
    }

    /// Every command declared in `source`, by name, with its parameter list.
    fn commands_in(source: &str) -> Vec<(&str, &str)> {
        source
            // Spelled in two halves, so this line is no marker of its own.
            .split(concat!("#[tauri::", "command]"))
            .skip(1)
            .filter_map(|after| {
                let at = after.find("fn ")? + 3;
                let rest = &after[at..];
                let name = &rest[..rest.find('(')?];
                let params = &rest[..rest.find(") ->").or_else(|| rest.find(")\n"))?];
                Some((name, params))
            })
            .collect()
    }

    /// #10003: a Project or Workspace settings write that does not take the calling window, or
    /// takes it and never asks the window check, is caught here.
    #[test]
    fn every_project_and_workspace_settings_write_takes_the_calling_window_and_checks_it() {
        let unchecked: Vec<&str> = WINDOW_CHECKED_WRITES
            .iter()
            .filter(|(file, name)| {
                let text = command_text(source_of(file), name);
                !(text.contains("window: tauri::Window")
                    && text.contains("settings::written_from(&window, "))
            })
            .map(|(_, name)| *name)
            .collect();
        assert!(
            unchecked.is_empty(),
            "these settings writes skip the window check: {unchecked:?}"
        );
    }

    /// #10003: none of them is served over the session link either.
    #[test]
    fn every_project_and_workspace_settings_write_is_refused_over_the_session_link() {
        let served: Vec<&str> = WINDOW_CHECKED_WRITES
            .iter()
            .map(|(_, name)| *name)
            .filter(|name| !purlis_session_protocol::ui::window_only(name))
            .collect();
        assert!(
            served.is_empty(),
            "these settings writes are served over the session link: {served:?}"
        );
    }

    /// **Every app command that names a project and is no Project or Workspace settings write**
    /// (#10003), by the source file it is in (from `src/`), with why. With
    /// [`WINDOW_CHECKED_WRITES`] it accounts for every command here that takes a `PlaneId`, so a
    /// new one is either checked or named here with its reason.
    const NOT_SETTINGS_WRITES: &[(&str, &str, &[&str])] = &[
        (
            "activity.rs",
            "reads, and writes nothing",
            &["activity", "activity_chat"],
        ),
        (
            "agentidentity.rs",
            "an agent identity on this machine, not a setting",
            &["agent_identities", "agent_identity_remove"],
        ),
        (
            "alerts.rs",
            "puts away a Notice",
            &["put_away_left_messages", "put_away_arrived_files"],
        ),
        (
            "artifact_search.rs",
            "a workspace's artifacts",
            &["artifact_search"],
        ),
        (
            "artifactdiscuss.rs",
            "a workspace's artifacts",
            &["artifact_discuss"],
        ),
        (
            "artifacts.rs",
            "a workspace's artifacts and their pins",
            &[
                "artifact_pins",
                "artifact_about",
                "artifact_repin",
                "artifact_unpin",
                "artifact_open",
                "artifact_pin_ask",
                "artifact_pin",
                "artifact_reorder",
                "artifact_preview_open",
            ],
        ),
        (
            "asking.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "pending_asks",
                "asks_waiting",
                "answer_ask",
                "forget_sandbox_block",
                "persona_allow_not_now",
            ],
        ),
        ("asknotify.rs", "the window's own state", &["inbox_shown"]),
        ("askplaces.rs", "reads, and writes nothing", &["ask_places"]),
        (
            "askrules.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["ask_answered", "rule_made", "end_cool_off"],
        ),
        (
            "autosave.rs",
            "fetches the project's remote",
            &["plane_fetch"],
        ),
        (
            "awayrunners.rs",
            "reads, and writes nothing",
            &["runners_away"],
        ),
        ("blockedsave.rs", "opens a file", &["open_blocked_file"]),
        ("blockways.rs", "tells a chat", &["tell_chat_blocked"]),
        (
            "browserproof.rs",
            "a chat's browser",
            &[
                "browser_proof_requests",
                "show_browser_proof",
                "attach_browser_proof",
            ],
        ),
        (
            "browsers.rs",
            "a chat's browser",
            &["open_browser", "go_browser", "hand_browser_to_chat"],
        ),
        (
            "buildslots.rs",
            "reads, and writes nothing",
            &["build_slots"],
        ),
        (
            "changes.rs",
            "a cross-repo change's forge acts",
            &[
                "change_push_question",
                "change_push",
                "change_land_question",
                "change_land",
            ],
        ),
        (
            "chatbrowsers.rs",
            "a chat's browser and its site asks",
            &[
                "chat_browser_timeline",
                "chat_browser_timeline_shot",
                "chat_browsers",
                "browser_viewed",
                "browsers_taken_back",
                "allow_chat_browser",
                "keep_chat_browser_off",
                "answer_pool_login",
                "allow_browser_sites",
                "allow_person_browser_sites",
                "keep_browser_sites_blocked",
                "browsers_at_quit",
                "put_away_browsers_at_quit",
                "pin_chat_browser",
            ],
        ),
        (
            "chatcard.rs",
            "reads, and writes nothing",
            &[
                "closed_chats",
                "chat_by_number",
                "chat_by_id",
                "chat_screen",
                "task_screens",
            ],
        ),
        (
            "chatlog.rs",
            "reads, and writes nothing",
            &["chat_log", "chat_blocks"],
        ),
        (
            "chatpush.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["allow_chat_push", "keep_chat_push_blocked"],
        ),
        (
            "clonevouch.rs",
            "trusts a clone",
            &["clones_to_vouch", "vouch_clone"],
        ),
        ("clusterpools.rs", "a pool's runners", &["runner_stage"]),
        (
            "createproject.rs",
            "makes or publishes a project",
            &["project_lives_here", "publish_project"],
        ),
        (
            "curation.rs",
            "curates a chat",
            &["curation_offers", "curate"],
        ),
        (
            "dispatchaway.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "dispatch_away",
                "allow_dispatch_away",
                "never_dispatch_away",
                "dismiss_dispatch_away",
            ],
        ),
        (
            "dispatched.rs",
            "a dispatched task",
            &[
                "task_question",
                "task_question_answered",
                "answer_task_question",
            ],
        ),
        (
            "dispatches.rs",
            "a dispatched task",
            &[
                "dispatches",
                "dispatch_worktree_loss",
                "dispatch_worktree_discard",
            ],
        ),
        (
            "dispatchgrants.rs",
            "dispatch grants: consents the Inbox answers for every project, left out on purpose",
            &[
                "dispatch_grants_needed",
                "allow_dispatch",
                "keep_dispatch_blocked",
                "never_dispatch",
                "dispatch_standing",
                "lift_dispatch_never",
                "allow_dispatch_to_any",
                "revoke_dispatch_to_any",
                "decline_project_dispatch",
                "accept_project_dispatch",
                "give_back_dispatch",
                "remove_dormant_dispatch",
                "allow_dispatch_anywhere",
                "set_dispatch_workspace",
                "accept_project_dispatch_in",
                "decline_project_dispatch_in",
                "add_dispatch_grant",
                "dispatch_grants",
                "revoke_dispatch_grant",
                "dispatch_arrival",
                "answer_dispatch_arrival",
                "dispatch_gone_told",
            ],
        ),
        (
            "dispatchlimits.rs",
            "reads, and writes nothing",
            &["dispatch_limits"],
        ),
        (
            "dispatchunattended.rs",
            "a dispatched task",
            &["chat_attended"],
        ),
        (
            "dockerpools.rs",
            "a settings read",
            &[
                "start_runs_on",
                "chats_run_on",
                "send_leaves_out",
                "send_from_forge",
                "project_chats_run_on",
            ],
        ),
        (
            "doctor.rs",
            "the plane doctor",
            &[
                "plane_doctor",
                "plane_doctor_fix",
                "plane_doctor_move_into_repos",
                "plane_doctor_move_into_repos_plan",
                "plane_doctor_fix_identity",
                "plane_doctor_identity",
            ],
        ),
        ("extensions.rs", "opens a file", &["open_extension_record"]),
        (
            "extensions.rs",
            "reads, and writes nothing",
            &[
                "project_extensions",
                "extensions_on",
                "extension_facts",
                "project_theme",
                "project_theme_drawn",
                "project_icons_drawn",
            ],
        ),
        ("findfiles.rs", "the window's search", &["find_files_end"]),
        (
            "finished.rs",
            "finished tasks",
            &["finished_tasks", "clear_finished_tasks"],
        ),
        (
            "finishedturns.rs",
            "reads, and writes nothing",
            &["finished_turns"],
        ),
        (
            "firstrun.rs",
            "first-run acts in a shell or in memory",
            &["type_installer", "repo_instructions", "import_instructions"],
        ),
        (
            "firsttask.rs",
            "a first task",
            &["first_task_run", "first_task_started"],
        ),
        (
            "freshkept.rs",
            "a pool's runners",
            &[
                "fresh_runners_kept",
                "fetch_fresh_runner_again",
                "discard_fresh_runner",
            ],
        ),
        (
            "gitlabaccess.rs",
            "forge access on this machine",
            &["gitlab_access_list", "gitlab_access_remove"],
        ),
        (
            "handoff.rs",
            "a chat's own acts",
            &[
                "ask_persona_offer",
                "ask_persona_chat",
                "persona_chats_of",
                "close_chat_stopping",
            ],
        ),
        (
            "harnessdecls.rs",
            "reads, or opens a declaration file",
            &["project_harness_declarations", "open_harness_declaration"],
        ),
        (
            "heldacts.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["held_acts_waiting", "press_held_act", "dont_held_act"],
        ),
        (
            "hibernation.rs",
            "a chat's own acts, or a read",
            &[
                "hibernated_chats",
                "chat_hibernated",
                "hibernated_chat_screen",
                "hibernate_after",
                "hibernate_chat",
            ],
        ),
        (
            "hostlost.rs",
            "a chat lost with its host",
            &["chat_lost_with_the_host", "put_away_lost_chat"],
        ),
        (
            "humanedits.rs",
            "a chat's own acts",
            &["discard_hunk", "undo_turn"],
        ),
        (
            "inboxupdates.rs",
            "the Inbox's own state",
            &[
                "inbox_updates",
                "note_inbox_updates",
                "settle_inbox_updates",
                "snooze_inbox_asks",
                "wake_inbox_asks",
                "inbox_seen",
                "see_inbox",
                "inbox_first_open",
                "set_aside_inbox_findings",
            ],
        ),
        ("kubectl.rs", "a chat's own acts", &["point_kubectl"]),
        (
            "layout.rs",
            "the window's layout on this machine",
            &["window_layout", "reopened_layout"],
        ),
        (
            "lib.rs",
            "chats, sessions, the sidebar and this machine's pins",
            &[
                "close_plane",
                "plane_sidebar",
                "workspace_panels",
                "plane_root_panels",
                "session_record",
                "resume_session",
                "reopen_finished_task",
                "reopen_closed_chat",
                "resume_ended_chat",
                "workspace_repos",
                "start_options",
                "start_options_first",
                "start_details",
                "harness_cards",
                "approve_profile",
                "start_chat",
                "start_chat_on_item",
                "cancel_chat_start",
                "open_session",
                "open_one_job_shell",
                "open_shell_in_branch",
                "close_session",
                "ignore_needs_you",
                "task_failure_seen",
                "opened_chats",
                "chats_that_would_not_start",
                "end_task_that_did_not_start",
                "retry_chat_that_did_not_start",
                "forget_chat_that_did_not_start",
                "start_chat_fresh",
                "ask_chat_restart",
                "what_a_restart_ends",
                "restart_chat",
                "move_chat",
                "move_chat_now",
                "chat_moves",
                "put_away_chat_move",
                "chat_move_signed_in",
                "chats_on_older_sandbox",
                "chats_level_why",
                "chats_pass_on",
                "answer_pass_on",
                "cancel_pass_on_task",
                "restart_chat_without_sandbox",
                "chats_plane_updated",
                "plane_pins",
                "pin_project",
                "pin_workspace",
                "arrange_workspace_pins",
                "open_chat_tab",
                "close_chat_tab",
                "chat_order",
                "rename_chat",
                "chat_states",
                "chat_skill_runs",
                "chat_doings",
                "send_input",
                "send_input_bytes",
                "resize_session",
                "watch_session",
                "session_drawn",
                "unwatch_session",
                "running_sessions",
            ],
        ),
        (
            "live.rs",
            "a LIVE workspace's readers",
            &[
                "workspace_live_preview",
                "workspace_live",
                "plane_remote_readers",
            ],
        ),
        (
            "lockpress.rs",
            "accepts a lock's gap: a consent, left out on purpose",
            &["lock_gap_accept"],
        ),
        (
            "lockpress.rs",
            "withdraws a lock's acceptance: a consent",
            &["lock_gap_withdraw", "lock_acceptances_withdraw_all"],
        ),
        ("lockshown.rs", "reads, and writes nothing", &["lock_shown"]),
        (
            "lockwarning.rs",
            "reads, and writes nothing",
            &["lock_warning_shown"],
        ),
        (
            "loginasks.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["answer_browser_login"],
        ),
        (
            "machineprofiles.rs",
            "a harness profile on this machine",
            &[
                "type_profile_sign_in",
                "type_profile_sign_out",
                "dismiss_sign_in",
                "make_sandbox_only_profile",
                "dismiss_sandbox_only",
            ],
        ),
        (
            "mcpfailed.rs",
            "puts away a Notice",
            &["mcp_failures", "put_away_mcp_failure"],
        ),
        (
            "memories.rs",
            "memory",
            &[
                "memory_read",
                "memory_edit",
                "memory_archive",
                "memory_unarchive",
                "memory_archived",
                "memory_create",
                "memory_move",
                "memory_scopes",
            ],
        ),
        (
            "mergeholds.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "reread_held_merge",
                "view_held_merge",
                "merge_held_request",
                "dont_merge_held_request",
                "queued_merges_unread",
                "stop_waiting_for_queued_merge",
            ],
        ),
        (
            "network.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "sandbox_network",
                "chat_network",
                "sandbox_kept_blocked",
                "allow_blocked_host",
                "allow_next_time",
            ],
        ),
        (
            "oldplugins.rs",
            "a harness's old plugins",
            &["remove_old_harness_plugins", "dismiss_old_harness_plugins"],
        ),
        (
            "onelogin.rs",
            "trusts a clone",
            &["forge_trust_clone_repo", "forge_unconfirmed_clones"],
        ),
        (
            "opener.rs",
            "opens or reviews a project",
            &["retry_project", "review_plane"],
        ),
        (
            "pausing.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["answer_pause"],
        ),
        (
            "personas.rs",
            "a persona's own definition, or a read",
            &[
                "persona_create",
                "persona_remove",
                "persona_marks",
                "persona_mark_set",
                "persona_edit",
                "persona_profile",
            ],
        ),
        (
            "piecefiles.rs",
            "files and branches",
            &[
                "piece_file",
                "branch_tree",
                "branch_status",
                "repos_changed",
                "branch_ahead_behind",
                "what_changed",
                "turn_changed",
                "plane_tree",
                "plane_file",
                "workspace_tree",
                "workspace_file",
                "open_in_your_editor",
                "open_their_agents_md",
                "move_their_agents_md_aside",
                "copy_branch_path",
                "reveal_branch_path",
            ],
        ),
        (
            "piecefiles.rs",
            "Files tree act, follow-up #10038",
            &["workspace_save_with_the_project"],
        ),
        ("pin.rs", "a workspace's pins", &["plane_pin"]),
        (
            "pinproposals.rs",
            "a workspace's pins",
            &["proposed_pin", "pin_proposed"],
        ),
        (
            "policypress.rs",
            "the policy press, sealed on this machine: a consent, not a setting",
            &[
                "policy_log",
                "project_policy_state",
                "accept_project_policy",
                "accept_project_policy_with_new_key",
                "keep_project_nevers",
                "seal_unvouched_project_nevers",
            ],
        ),
        (
            "poolsetuptab.rs",
            "a pool's setup",
            &[
                "pool_setup",
                "pool_setup_try_now",
                "pool_setup_check_again",
                "pool_setup_get_help",
                "pool_setup_ask_admin",
                "pool_setup_tls_files",
                "pool_setup_connect",
                "pool_setup_trust",
                "pool_setup_trust_and_create",
                "pool_setup_check_and_trust_again",
                "pool_setup_trust_again",
                "pool_setup_sizes",
                "pool_setup_code_size",
                "pool_setup_try",
                "pool_setup_in_the_picker",
            ],
        ),
        (
            "pooltools.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["answer_pool_tool", "always_allow_pool_tool"],
        ),
        (
            "prerequisites.rs",
            "a prerequisite's list and its answer, kept in memory",
            &["project_prerequisites", "defer_project_prerequisite"],
        ),
        (
            "proposals.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "proposed_change",
                "apply_proposed_change",
                "dismiss_proposed_change",
                "secret_need_personas",
                "remember_secret_need",
            ],
        ),
        (
            "questiontrail.rs",
            "reads, and writes nothing",
            &["question_trail"],
        ),
        (
            "readiness.rs",
            "reads, and writes nothing",
            &["plane_readiness"],
        ),
        (
            "readonly.rs",
            "reads, and writes nothing",
            &["project_read_only"],
        ),
        (
            "reconnecting.rs",
            "a runner's link",
            &["runner_links_down", "runner_link_now", "chats_reconnecting"],
        ),
        (
            "references.rs",
            "a chat's own acts",
            &[
                "reference_into_chat",
                "references_into_chat",
                "start_chat_here",
            ],
        ),
        (
            "regenerate.rs",
            "a workspace's artifacts",
            &[
                "artifact_regenerate_about",
                "artifact_regenerate_approve",
                "artifact_regenerate",
            ],
        ),
        (
            "remotequestion.rs",
            "the remote question's presses, then a save",
            &["confirm_remote", "keep_recorded_remote"],
        ),
        (
            "removalasks.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["keep_asked_workspace"],
        ),
        (
            "reportdrafts.rs",
            "reads, and writes nothing",
            &["report_drafts", "members_may_always_send"],
        ),
        (
            "reposacts.rs",
            "a repo's forge and git acts",
            &[
                "repo_folder_push",
                "repo_clone_pull",
                "repo_folder_wire_again",
                "repo_check_page",
                "repo_branch_merge_when_checks_pass",
                "repo_branch_change",
            ],
        ),
        (
            "reposmodel.rs",
            "reads, and writes nothing",
            &["repos_model", "folder_why_kept"],
        ),
        (
            "routergrade.rs",
            "Skill studio",
            &[
                "router_grade_running",
                "router_grade_plan",
                "router_grade_set_cap",
                "router_grade_start",
                "router_grade_scorecard",
                "router_grade_chat",
            ],
        ),
        (
            "runnerdispatches.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "runner_dispatch",
                "approve_runner_dispatch",
                "approve_runner_dispatch_keeping",
                "refuse_runner_dispatch",
            ],
        ),
        (
            "runnerwrites.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["apply_runner_write", "runner_write", "dismiss_runner_write"],
        ),
        (
            "sandboxchoose.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "sandbox_block_choices",
                "choose_sandbox_block_target",
                "take_up_sandbox_block",
            ],
        ),
        (
            "sandboxing.rs",
            "the sandbox's asks and Notices, or a read",
            &[
                "answer_team_sandbox_off",
                "sandbox_state",
                "answer_sandbox_offer",
                "persona_grants_held",
                "allow_persona_grants",
                "acknowledge_project_hosts",
                "acknowledge_project_browser_sites",
                "acknowledge_project_presets",
                "decline_project_expects",
                "allow_persona_hosts",
                "allow_sandbox_block",
                "allow_sandbox_port",
                "keep_sandbox_block",
                "owed_restarts",
                "sandbox_grants",
                "grantable_folders",
            ],
        ),
        (
            "sandboxing.rs",
            "Allow on what a project expects: a consent, left out on purpose",
            &["allow_project_expects"],
        ),
        (
            "savefix.rs",
            "saves and syncs the project, not its settings",
            &["fix_save_request", "resolve_save_in_a_chat"],
        ),
        (
            "saving.rs",
            "saves and syncs the project, not its settings",
            &[
                "plane_saving",
                "save_plane",
                "update_project",
                "settle_save_conflict",
                "merge_save_request",
                "look_at_save_request",
                "workspace_saving",
                "save_repo",
            ],
        ),
        (
            "searchfiles.rs",
            "the window's search",
            &["search_files_end"],
        ),
        (
            "secretasks.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "answer_secret_ask",
                "link_secret_ask",
                "answer_run_grant",
                "secret_ask_entries",
                "run_ask_entries",
            ],
        ),
        (
            "secretfills.rs",
            "the person's answer to an ask: a consent, not a setting",
            &["answer_secret_fill"],
        ),
        ("setaside.rs", "reveals a folder", &["folder_reveal"]),
        (
            "settings.rs",
            "a settings read",
            &[
                "project_settings",
                "project_saving_in_force",
                "workspace_settings",
            ],
        ),
        (
            "signingsetup.rs",
            "commit signing on this machine",
            &[
                "signing_waiting",
                "signing_sign_and_retry",
                "signing_forget",
            ],
        ),
        (
            "silence.rs",
            "a quiet task",
            &["task_quiet", "put_away_task_quiet"],
        ),
        (
            "skillchange.rs",
            "Skill studio",
            &[
                "skill_templates",
                "skill_lint",
                "skill_new",
                "skill_copy",
                "skill_text",
                "skill_save",
                "skill_hint_write",
                "skill_trigger_tests_start",
                "skill_rename",
                "skill_move",
                "skill_users",
                "skill_delete",
                "skill_deletes_cut_short",
                "skills_deleted",
                "skill_deleted_text",
                "skill_restore",
                "skill_turn",
                "skill_routers",
                "skill_budget_preview",
                "skill_router_reads_prompts",
            ],
        ),
        (
            "skillchange.rs",
            "Skill studio act, not a Settings page, follow-up #10038",
            &[
                "skill_grant",
                "skill_pin",
                "skill_router_choose",
                "skill_budget_set",
            ],
        ),
        (
            "skilldrafts.rs",
            "Skill studio",
            &[
                "studio_chats_closed",
                "skill_drafts",
                "skill_draft_accept",
                "skill_level_accept",
                "skill_levels_confirm",
                "skill_draft_reject",
                "skill_draft_chat",
                "skill_trigger_tests_chat",
                "skill_outcome_evals_chat",
                "skill_checks_chat",
                "skill_improve_chat",
                "skill_draft_try",
                "skill_draft_redo_in",
                "skill_draft_redo",
            ],
        ),
        (
            "skillfiles.rs",
            "Skill studio",
            &["skill_files", "skill_file", "skill_folder_open"],
        ),
        (
            "skillgrade.rs",
            "Skill studio",
            &[
                "skill_grade_plan",
                "skill_grade_start",
                "skill_grade_set_cap",
                "skill_grade_stop",
                "skill_grade_running",
                "skill_grades",
                "skill_grade_scorecard",
                "skill_grade_chat",
            ],
        ),
        (
            "skillhistory.rs",
            "Skill studio",
            &[
                "skill_details",
                "skill_diff",
                "skill_revert_widens",
                "skill_revert",
                "skill_lifecycle",
                "skill_owners",
            ],
        ),
        (
            "skillpublish.rs",
            "Skill studio",
            &[
                "skill_publish_review",
                "skill_publish",
                "skill_export_review",
                "skill_set_export_review",
                "skill_set_export",
                "skill_export",
            ],
        ),
        (
            "skillset.rs",
            "Skill studio",
            &[
                "skill_source_installed",
                "skill_set_review",
                "skill_set_delete",
                "skill_set_restore",
                "skill_set_turn",
                "skill_set_pin",
                "skill_set_lifecycle",
                "skill_set_move",
                "skill_set_delete_now",
                "skill_set_update",
                "skill_set_update_undo",
            ],
        ),
        (
            "skillsources.rs",
            "Skill studio",
            &[
                "skill_sources",
                "skill_sources_checked",
                "skill_sources_offered",
                "skill_source_add",
                "skill_source_remove",
                "skill_source_confirm",
                "skill_source_browse",
                "skill_install_review",
                "skill_install_set_review",
                "skill_install_widenings",
                "skill_install",
                "skill_updates",
                "skill_update_review",
                "skill_update",
            ],
        ),
        (
            "skillstudio.rs",
            "Skill studio",
            &[
                "skill_stats",
                "skill_runs",
                "skill_uses",
                "skill_panels",
                "skill_studio",
                "skill_persona_skills",
                "skill_share",
                "persona_skill",
                "chat_skills_missing",
                "chat_branch_folder_skills",
                "put_away_chat_skills_missing",
                "skill_studio_switch",
            ],
        ),
        (
            "smartclose.rs",
            "a chat's own acts",
            &[
                "smart_close_offer",
                "smart_close",
                "cancel_smart_close",
                "smart_closing",
            ],
        ),
        (
            "staleclones.rs",
            "fixes a clone",
            &["stale_clones", "fix_stale_clone"],
        ),
        (
            "stopping.rs",
            "stops chats and tasks",
            &[
                "task_ending",
                "end_task",
                "all_tasks_ending",
                "stop_all_tasks",
                "stop_chat",
                "stopping_chats",
            ],
        ),
        (
            "stuck.rs",
            "a chat's own acts",
            &["chats_noticed", "stuck_fine"],
        ),
        (
            "tabwindows.rs",
            "the window's tabs",
            &[
                "move_to_window",
                "press_elsewhere",
                "pane_used",
                "tab_windows_back",
            ],
        ),
        (
            "taskblocks.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "allow_sandbox_block_for_tasks",
                "keep_sandbox_block_for_tasks",
            ],
        ),
        ("taskbrief.rs", "a dispatched task", &["task_brief"]),
        (
            "taskchanges.rs",
            "a task's branch",
            &[
                "task_changes",
                "task_branch_merge_question",
                "task_branch_merge",
                "task_branch_delete",
                "tasks_sharing_a_folder",
                "task_folder_shared",
            ],
        ),
        ("tasksused.rs", "reads, and writes nothing", &["tasks_used"]),
        (
            "themedrafts.rs",
            "theme drafts write theme folders, left out on purpose",
            &[
                "theme_drafts_of_chat",
                "hand_drafts_close_to_the_window",
                "theme_draft_keep",
                "theme_draft_revert",
                "theme_drafts_revert_here",
                "theme_move_to_project",
                "theme_copy_to_machine",
            ],
        ),
        (
            "todos.rs",
            "todos",
            &[
                "todo_read",
                "todo_add",
                "todo_done",
                "todo_reopen",
                "todo_forget_done",
                "todo_forget",
            ],
        ),
        ("usage.rs", "reads, and writes nothing", &["chat_usage"]),
        (
            "useskill.rs",
            "a chat's own acts",
            &["chat_skills", "use_skill"],
        ),
        (
            "vaultroute.rs",
            "the person's answer to an ask: a consent, not a setting",
            &[
                "vault_refusals",
                "allow_refused_vault",
                "keep_vault_blocked",
                "put_away_refused_vault",
            ],
        ),
        (
            "vaults.rs",
            "vaults and secrets",
            &[
                "vault_list",
                "vault_open",
                "vault_refresh",
                "vault_create",
                "vault_remove",
                "vault_secret_add",
                "vault_secret_set",
                "vault_secret_rename",
                "vault_secret_delete",
                "vault_secret_mark_no_seed",
                "vault_secret_unmark_no_seed",
                "vault_secret_reveal",
                "vault_identity_put",
                "vault_identity_remove_left",
                "vault_identity_move",
                "vault_setup_accounts",
                "vault_setup_begin",
                "vault_setup_test",
                "vault_setup_create",
                "vault_setup_change",
                "vault_secret_copy",
            ],
        ),
        (
            "views.rs",
            "the window's views on this machine",
            &[
                "open_view",
                "run_action",
                "reopened_views",
                "worked_here",
                "window_views",
                "reopened_focuses",
                "window_focus",
            ],
        ),
        (
            "windowprefs.rs",
            "the window's Notices on this machine",
            &["set_dismissed"],
        ),
        (
            "windows.rs",
            "which window shows a project",
            &["move_projects", "show_window_holding"],
        ),
        (
            "workitem.rs",
            "work items",
            &["work_item", "save_work_item"],
        ),
        (
            "worklinks.rs",
            "work items",
            &["chat_work_link", "chat_work_unlink", "chat_work_item"],
        ),
        ("workmodel.rs", "reads, and writes nothing", &["work_model"]),
        (
            "workspaces.rs",
            "a workspace's own life and repos",
            &[
                "workspace_create",
                "workspace_vision",
                "workspace_focused",
                "workspace_at_risk",
                "workspace_remove",
                "workspace_rename",
                "workspace_starts_fresh",
                "reachable_repos",
                "take_repos",
                "clone_repo",
                "cancel_clone_repo",
                "drop_repo",
                "drop_repo_membership",
            ],
        ),
        (
            "workspacewrites.rs",
            "the Files tree",
            &[
                "workspace_files_new_file",
                "workspace_files_new_folder",
                "workspace_files_rename",
                "workspace_files_trash",
                "workspace_files_import",
                "workspace_files_import_dropped",
            ],
        ),
        (
            "worktrees.rs",
            "branch folders",
            &[
                "worktree_of_chat",
                "worktree_list",
                "worktree_states",
                "worktree_remove",
                "worktree_done",
                "worktree_add",
                "worktree_merge",
            ],
        ),
        (
            "yoursandbox.rs",
            "a read, or a vault's move",
            &[
                "plain_file_vaults",
                "move_vault_to_keychain",
                "sandbox_levels_waiting",
            ],
        ),
        (
            "artifacts/history.rs",
            "a workspace's artifacts",
            &[
                "artifact_history",
                "artifact_open_as_of",
                "artifact_compare",
            ],
        ),
        (
            "skillgrade/after_edit.rs",
            "Skill studio",
            &[
                "skill_grade_after_edit",
                "skill_grade_after_edit_on",
                "skill_grade_after_edit_off",
            ],
        ),
        (
            "skillgrade/batch.rs",
            "Skill studio",
            &[
                "skill_grades_plan",
                "skill_grades_resume_plan",
                "skill_grades_start",
                "skill_grades_stop",
                "skill_grades_running",
            ],
        ),
        (
            "skillgrade/drafted.rs",
            "Skill studio",
            &[
                "skill_draft_grade",
                "skill_draft_grade_plan",
                "skill_draft_grade_set_cap",
                "skill_draft_grade_start",
            ],
        ),
        (
            "skillgrade/resumed.rs",
            "Skill studio",
            &["skill_grade_resume_plan", "skill_grade_resume"],
        ),
        (
            "skillsources/extension.rs",
            "Skill studio",
            &[
                "skill_extension_sources",
                "skill_extension_source_browse",
                "skill_extension_install_review",
                "skill_extension_install_set_review",
                "skill_extension_install",
                "skill_extension_update_review",
                "skill_extension_update",
            ],
        ),
        (
            "skillsources/policy.rs",
            "Skill studio",
            &["skill_policy", "skill_acts"],
        ),
    ];

    /// Every command in this crate's sources that takes a `PlaneId`, as (file under `src/`,
    /// name). Test modules are left out: their stand-ins share a real command's name.
    fn commands_naming_a_project() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, src: &std::path::Path, found: &mut Vec<(String, String)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap_or_else(|err| panic!("{} could not be read: {err}", dir.display()))
                .map(|entry| entry.expect("a source entry reads").path())
                .collect();
            entries.sort();
            for path in entries {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                if path.is_dir() {
                    if name != "tests" {
                        walk(&path, src, found);
                    }
                    continue;
                }
                if !name.ends_with(".rs") || name == "tests.rs" {
                    continue;
                }
                let file: Vec<_> = path
                    .strip_prefix(src)
                    .expect("under src")
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let file = file.join("/");
                let source = std::fs::read_to_string(&path).expect("a source file reads");
                found.extend(
                    commands_in(&source)
                        .into_iter()
                        .filter(|(_, params)| params.contains("PlaneId"))
                        .map(|(command, _)| (file.clone(), command.to_owned())),
                );
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        walk(&src, &src, &mut found);
        found
    }

    /// #10003: every command of the app that names a project is a write the table checks or one
    /// listed, with its reason, as no settings write, so a new write cannot skip the check
    /// unnoticed.
    #[test]
    fn every_command_that_names_a_project_is_a_checked_write_or_listed_with_why_it_is_not_one() {
        let unlisted: Vec<String> = commands_naming_a_project()
            .into_iter()
            .filter(|(file, name)| {
                !WINDOW_CHECKED_WRITES
                    .iter()
                    .any(|(listed_file, listed)| listed_file == file && listed == name)
                    && !NOT_SETTINGS_WRITES.iter().any(|(listed_file, _, names)| {
                        listed_file == file && names.contains(&name.as_str())
                    })
            })
            .map(|(file, name)| format!("{file}: {name}"))
            .collect();
        assert!(
            unlisted.is_empty(),
            "these commands name a project and are on neither list: {unlisted:?}"
        );
    }

    /// #10003: the list of commands that are no settings writes names only commands that are
    /// there, so a row left behind by a rename or a removal is caught.
    #[test]
    fn the_commands_listed_as_no_settings_writes_are_commands_that_name_a_project() {
        let there = commands_naming_a_project();
        let stale: Vec<String> = NOT_SETTINGS_WRITES
            .iter()
            .flat_map(|(file, _, names)| names.iter().map(move |name| (*file, *name)))
            .filter(|(file, name)| !there.iter().any(|(f, n)| f == file && n == name))
            .map(|(file, name)| format!("{file}: {name}"))
            .collect();
        assert!(
            stale.is_empty(),
            "these listed commands are not there: {stale:?}"
        );
    }

    /// #1241: a referrer changed at another level carries that level and its target on the
    /// wire, and one changed at the entry's own level carries neither.
    #[test]
    fn a_referrer_at_another_level_goes_on_the_wire_with_its_level_and_target() {
        use settings::collection::{Elsewhere, Referrer};
        let one = |elsewhere| {
            serde_json::to_value(EntryReferrer::from(Referrer {
                what: "It uses it.".to_owned(),
                group: None,
                follows: false,
                elsewhere,
            }))
            .unwrap()
        };
        let persona = one(Some(Elsewhere::Persona("devops".to_owned())));
        assert_eq!(persona["level"], "persona");
        assert_eq!(persona["target"], "devops");
        let workspace = one(Some(Elsewhere::Workspace("alpha".to_owned())));
        assert_eq!(workspace["level"], "workspace");
        assert_eq!(workspace["target"], "alpha");
        let you = one(Some(Elsewhere::You));
        assert_eq!(you["level"], "you");
        assert!(you["target"].is_null());
        let here = one(None);
        assert!(here["level"].is_null() && here["target"].is_null());
    }

    /// #2071: a level the window's own edit sets is confirmed as set; one a raw save, or
    /// anything else, writes into the file waits for Confirm.
    #[test]
    fn a_level_you_pick_is_confirmed_and_one_written_as_toml_is_not() {
        use purlis_core::sandbox::personal::{self, Choice};
        let dir = plane("schema = 1\n");
        let root = dir.path();
        let text = |word: &str| Some(SettingsValue::Text(word.to_owned()));
        let key = |k: &str| SettingsStep::Key(k.to_owned());
        let saved = save(
            root,
            SettingsWhich::Local,
            None,
            SettingsChange::Edits {
                edits: vec![SettingsEdit {
                    path: vec![key("sandbox"), key("level")],
                    value: text("off"),
                }],
            },
        )
        .unwrap();
        assert!(matches!(saved, SettingsSaved::Saved { .. }), "{saved:?}");
        assert_eq!(personal::in_force(root).level, Some(Choice::Off));

        let now = std::fs::read_to_string(root.join(purlis_core::profiles::LOCAL_FILE)).unwrap();
        let raw = format!("{now}\n[sandbox.personas]\nqa = \"off\"\n");
        let saved = save(
            root,
            SettingsWhich::Local,
            Some(&now),
            SettingsChange::Raw { text: raw },
        )
        .unwrap();
        assert!(matches!(saved, SettingsSaved::Saved { .. }), "{saved:?}");
        assert_eq!(
            personal::of(root).for_persona(Some("qa")),
            Some(Choice::Off)
        );
        assert_eq!(personal::in_force(root).personas.get("qa"), None);
        assert_eq!(personal::waiting(root).len(), 1);
    }

    /// #1405: the field's check is the core's parser, word for word.
    #[test]
    fn the_host_field_is_checked_by_the_cores_parser() {
        assert_eq!(check_sandbox_host("api.example.com:8443".to_owned()), None);
        assert_eq!(check_sandbox_host("*.example.com".to_owned()), None);
        for typed in ["https://api.example.com/v1", "10.0.0.0/8", "a b", ""] {
            let said = check_sandbox_host(typed.to_owned());
            assert_eq!(
                said,
                purlis_core::sandbox::hosts::Host::parse(typed).err(),
                "{typed}"
            );
            assert!(said.is_some(), "{typed}");
        }
    }

    fn plane(shared: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("charter.toml"), shared).unwrap();
        dir
    }

    #[test]
    fn a_forge_is_added_and_its_field_refusals_and_users_reach_the_wire_by_name() {
        let text = "schema = 1\n";
        let dir = plane(text);
        let entry = |kind: &str, host: &str| ForgeEntry {
            kind: kind.into(),
            owner: "acme".into(),
            host: host.into(),
            exclude: vec![],
        };
        let EntryWritten::Refused { fields, .. } =
            add_forge(dir.path(), Some(text), entry("svn", "")).unwrap()
        else {
            panic!("an unknown kind is refused");
        };
        assert_eq!(fields[0].field, "kind");

        let EntryWritten::Saved { file, .. } =
            add_forge(dir.path(), Some(text), entry("gitlab", "git.acme.dev")).unwrap()
        else {
            panic!("a good forge is written");
        };
        assert!(
            file.text.contains("host = \"git.acme.dev\""),
            "{}",
            file.text
        );

        std::fs::create_dir_all(dir.path().join("inventory")).unwrap();
        std::fs::write(
            dir.path().join("inventory/repos.json"),
            r#"{"repos": [{"name": "billing", "ssh_url": "git@git.acme.dev:acme/billing.git"}]}"#,
        )
        .unwrap();
        let EntryWritten::Refused { referrers, .. } =
            remove_forge(dir.path(), Some(&file.text), &file.entries.unwrap()[0].id).unwrap()
        else {
            panic!("a forge a repo is on is not removed");
        };
        assert_eq!(
            referrers,
            [EntryReferrer {
                what: "The repo billing (inventory/repos.json) is on git.acme.dev.".into(),
                group: None,
                follows: false,
                level: None,
                target: None,
            }]
        );
    }

    #[test]
    fn every_value_is_on_the_wire_by_its_path_including_a_forge_block_by_its_place() {
        let dir = plane(
            "schema = 1\n[[forge]]\nkind = \"github\"\nexclude = [\"a\"]\n[memory]\nshare = \"commit\"\n",
        );
        let file = file_of(dir.path(), SettingsWhich::Shared).unwrap();
        assert!(file.parsed && file.exists);
        assert_eq!(
            file.fields,
            [
                SettingsField {
                    path: vec![SettingsStep::Key("schema".into())],
                    value: SettingsValue::Integer(1.0),
                },
                SettingsField {
                    path: vec![
                        SettingsStep::Key("forge".into()),
                        SettingsStep::Index(0),
                        SettingsStep::Key("kind".into()),
                    ],
                    value: SettingsValue::Text("github".into()),
                },
                SettingsField {
                    path: vec![
                        SettingsStep::Key("forge".into()),
                        SettingsStep::Index(0),
                        SettingsStep::Key("exclude".into()),
                    ],
                    value: SettingsValue::List(vec!["a".into()]),
                },
                SettingsField {
                    path: vec![
                        SettingsStep::Key("memory".into()),
                        SettingsStep::Key("share".into()),
                    ],
                    value: SettingsValue::Text("commit".into()),
                },
            ]
        );
    }

    #[test]
    fn a_file_that_is_not_toml_is_on_the_wire_as_text_with_no_fields() {
        let dir = plane("[memory\n");
        let file = file_of(dir.path(), SettingsWhich::Shared).unwrap();
        assert!(!file.parsed);
        assert!(file.fields.is_empty());
        assert_eq!(file.text, "[memory\n");
        assert_eq!(file.refusals.len(), 1);
        assert_eq!(file.refusals[0].key, None, "the whole file names no key");
    }

    /// #1292: each standing refusal reaches the wire with the key it is about, so the window
    /// links it without reading the sentence, an extension id with dots in it as one step.
    #[test]
    fn a_refusal_is_on_the_wire_with_its_key() {
        let dir = plane("[extensions.\"my.ext\"]\nenabled = 1\n");
        let file = file_of(dir.path(), SettingsWhich::Shared).unwrap();
        assert_eq!(
            file.refusals,
            vec![SettingsRefusal {
                why: "extensions.my.ext.enabled in charter.toml is not true or false".into(),
                key: Some(vec!["extensions".into(), "my.ext".into(), "enabled".into()]),
            }]
        );
    }

    #[test]
    fn a_form_edit_is_saved_through_the_cores_writer_and_answers_the_new_file() {
        let body = "# keep me\n[memory]\nshare = \"local\" # why\n";
        let dir = plane(body);
        let saved = save(
            dir.path(),
            SettingsWhich::Shared,
            Some(body),
            SettingsChange::Edits {
                edits: vec![SettingsEdit {
                    path: vec![
                        SettingsStep::Key("memory".into()),
                        SettingsStep::Key("share".into()),
                    ],
                    value: Some(SettingsValue::Text("push".into())),
                }],
            },
        )
        .unwrap();
        let SettingsSaved::Saved { file } = saved else {
            panic!("saved: {saved:?}")
        };
        assert_eq!(file.text, "# keep me\n[memory]\nshare = \"push\" # why\n");
    }

    #[test]
    fn a_forges_row_that_moves_its_block_onto_another_blocks_host_is_refused() {
        // #1241: the per-key row is held to the collection's rule, and nothing is written.
        let body = "[[forge]]\nkind = \"github\"\n\n[[forge]]\nkind = \"gitlab\"\nhost = \"git.acme.dev\"\n";
        let dir = plane(body);
        let saved = save(
            dir.path(),
            SettingsWhich::Shared,
            Some(body),
            SettingsChange::Edits {
                edits: vec![SettingsEdit {
                    path: vec![
                        SettingsStep::Key("forge".into()),
                        SettingsStep::Index(1),
                        SettingsStep::Key("host".into()),
                    ],
                    value: Some(SettingsValue::Text("github.com".into())),
                }],
            },
        )
        .unwrap();
        assert_eq!(
            saved,
            SettingsSaved::Refused {
                reasons: vec![
                    "github.com is already a GitHub forge in [[forge]] block 1: one host is one \
                     forge"
                        .into()
                ]
            }
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("charter.toml")).unwrap(),
            body
        );
    }

    fn with_workspace(manifest: &str) -> tempfile::TempDir {
        let dir = plane("schema = 1\n");
        let ws = dir.path().join("workspaces/alpha");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("workspace.json"), manifest).unwrap();
        dir
    }

    fn enabled(on: bool) -> SettingsEdit {
        SettingsEdit {
            path: ["extensions", "stats", "enabled"]
                .into_iter()
                .map(|key| SettingsStep::Key(key.into()))
                .collect(),
            value: Some(SettingsValue::Bool(on)),
        }
    }

    #[test]
    fn a_workspace_settings_edit_is_saved_through_the_core_and_answers_the_new_settings() {
        let manifest = "{\n  \"name\": \"alpha\"\n}\n";
        let dir = with_workspace(manifest);
        let before = workspace_of(dir.path(), "alpha").unwrap();
        assert_eq!(before.file, "workspaces/alpha/workspace.json");
        assert!(before.exists && before.parsed && before.fields.is_empty());
        let saved =
            save_workspace(dir.path(), "alpha", Some(manifest), edits(enabled(false))).unwrap();
        let WorkspaceSettingsSaved::Saved { settings } = saved else {
            panic!("saved: {saved:?}")
        };
        assert_eq!(
            settings.fields,
            [SettingsField {
                path: ["extensions", "stats", "enabled"]
                    .into_iter()
                    .map(|key| SettingsStep::Key(key.into()))
                    .collect(),
                value: SettingsValue::Bool(false),
            }]
        );
    }

    fn edits(one: SettingsEdit) -> SettingsChange {
        SettingsChange::Edits { edits: vec![one] }
    }

    #[test]
    fn a_workspace_json_saved_as_text_is_written_through_the_core_and_read_back() {
        let manifest = "{\n  \"name\": \"alpha\"\n}\n";
        let dir = with_workspace(manifest);
        let text = "{\"name\": \"alpha\", \"settings\": {\"extensions\": {\"stats\": {\"enabled\": true}}}}\n";
        let saved = save_workspace(
            dir.path(),
            "alpha",
            Some(manifest),
            SettingsChange::Raw { text: text.into() },
        )
        .unwrap();
        let WorkspaceSettingsSaved::Saved { settings } = saved else {
            panic!("saved: {saved:?}")
        };
        assert_eq!(settings.text, text);
        assert_eq!(settings.fields.len(), 1, "{:?}", settings.fields);
        let refused = save_workspace(
            dir.path(),
            "alpha",
            Some(text),
            SettingsChange::Raw { text: "{".into() },
        )
        .unwrap();
        assert!(
            matches!(&refused, WorkspaceSettingsSaved::Refused { reasons } if reasons[0].contains("would not be a JSON object")),
            "{refused:?}"
        );
    }

    #[test]
    fn a_refused_workspace_save_answers_the_cores_sentences() {
        let manifest = "{\n  \"name\": \"alpha\"\n}\n";
        let dir = with_workspace(manifest);
        let saved = save_workspace(dir.path(), "alpha", Some("{}"), edits(enabled(true))).unwrap();
        let WorkspaceSettingsSaved::Refused { reasons } = saved else {
            panic!("refused: {saved:?}")
        };
        assert!(reasons[0].contains("changed on disk"), "{reasons:?}");
    }

    #[test]
    fn a_profile_is_added_renamed_and_refused_on_the_wire_by_field_and_by_its_users() {
        let dir = plane_with_local("schema = 1\n[harness]\ndefault = \"work\"\n", "");
        let root = dir.path();
        let entry = |name: &str| ProfileEntry {
            name: name.into(),
            kind: "claude".into(),
            command: vec!["claude".into()],
        };
        let EntryWritten::Refused { fields, .. } =
            add_profile(root, Some(""), entry("a.b")).unwrap()
        else {
            panic!("a name the rules refuse is not written");
        };
        assert_eq!(fields[0].field, "name");

        let EntryWritten::Saved { file, added, .. } =
            add_profile(root, Some(""), entry("spare")).unwrap()
        else {
            panic!("a good profile is written");
        };
        let entries = file.entries.clone().unwrap();
        assert_eq!(entries[0].collection, "profiles");
        assert_eq!(added.as_deref(), Some(entries[0].id.as_str()));

        let EntryWritten::Saved { file, .. } =
            rename_profile(root, Some(&file.text), &entries[0].id, "work", false).unwrap()
        else {
            panic!("a profile nothing uses is renamed");
        };
        let EntryWritten::Refused { referrers, .. } =
            remove_profile(root, Some(&file.text), &file.entries.unwrap()[0].id).unwrap()
        else {
            panic!("the profile the default harness names is not removed");
        };
        assert_eq!(referrers[0].group.as_deref(), Some("project.harness"));
        // The project's default is every teammate's: a rename everywhere does not change it.
        assert!(!referrers[0].follows);
    }

    /// A plane that is a git repo whose `charter.local.toml` is ignored, so the Local layer is
    /// read. git for a fixture never reads the developer's global config.
    fn plane_with_local(shared: &str, local: &str) -> tempfile::TempDir {
        let dir = plane(shared);
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "/charter.local.toml\n").unwrap();
        std::fs::write(root.join("charter.local.toml"), local).unwrap();
        let mut git = std::process::Command::new("git");
        git.arg("-C")
            .arg(root)
            .args(["init", "-q"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let out = purlis_core::forklock::output(&mut git).expect("git runs");
        assert!(out.status.success());
        dir
    }

    fn in_force(value: Option<&str>, source: &str) -> InForce {
        InForce {
            value: value.map(str::to_owned),
            source: source.to_owned(),
        }
    }

    #[test]
    fn the_planes_save_settings_in_force_say_the_file_that_decided_each() {
        let dir = plane_with_local(
            "[plane]\nmode = \"pr\"\nsign = true\nautosave_after = \"120s\"\n",
            "[plane]\nmode = \"push\"\nbranch = \"trunk\"\n",
        );
        let got = saving_in_force(dir.path()).plane;
        assert_eq!(
            got,
            PlaneInForce {
                mode: in_force(Some("push"), "local"),
                from_share: false,
                branch: in_force(Some("trunk"), "local"),
                save_branch: in_force(None, "default"),
                sign: in_force(Some("on"), "shared"),
                autosave: in_force(Some("on"), "default"),
                autosave_after: in_force(Some("2m"), "shared"),
            }
        );
    }

    #[test]
    fn a_mode_from_memory_share_says_so() {
        let dir = plane("[memory]\nshare = \"commit\"\n");
        let got = saving_in_force(dir.path()).plane;
        assert_eq!(got.mode, in_force(Some("commit"), "shared"));
        assert!(got.from_share);
        let unset = saving_in_force(plane("schema = 1\n").path()).plane;
        assert_eq!(unset.mode, in_force(None, "default"));
        assert!(!unset.from_share);
    }

    #[test]
    fn every_catalogued_repo_has_a_row_with_its_settings_in_force() {
        let dir = plane_with_local(
            "[repos.api]\nmode = \"push\"\nautosave_after = \"45s\"\n",
            "[repos.api]\nautosave = true\n",
        );
        std::fs::create_dir(dir.path().join("inventory")).unwrap();
        std::fs::write(
            dir.path().join("inventory/repos.json"),
            r#"{"group": "acme", "count": 2, "repos": [{"name": "web"}, {"name": "api"}]}"#,
        )
        .unwrap();
        let got = saving_in_force(dir.path());
        assert_eq!(
            got.repos,
            [
                RepoInForce {
                    name: "web".into(),
                    mode: in_force(Some("off"), "default"),
                    branch: in_force(None, "default"),
                    sign: in_force(Some("off"), "default"),
                    autosave: in_force(Some("off"), "default"),
                    autosave_after: in_force(Some("30s"), "default"),
                },
                RepoInForce {
                    name: "api".into(),
                    mode: in_force(Some("push"), "shared"),
                    branch: in_force(None, "default"),
                    sign: in_force(Some("off"), "default"),
                    autosave: in_force(Some("on"), "local"),
                    autosave_after: in_force(Some("45s"), "shared"),
                },
            ]
        );
        assert_eq!((got.plane_left_out, got.repos_left_out), (None, None));
    }

    #[test]
    fn a_move_answers_both_files_as_they_now_stand() {
        let shared = "[plane]\nmode = \"push\"\n";
        let dir = plane_with_local(shared, "");
        let moved = move_keys(
            dir.path(),
            SettingsWhich::Local,
            Some(shared),
            Some(""),
            vec![vec![
                SettingsStep::Key("plane".into()),
                SettingsStep::Key("mode".into()),
            ]],
        )
        .unwrap();
        let SettingsMoved::Moved { settings } = moved else {
            panic!("moved: {moved:?}")
        };
        assert!(settings.shared.fields.is_empty(), "{:?}", settings.shared);
        assert_eq!(
            settings.local.fields,
            [SettingsField {
                path: vec![
                    SettingsStep::Key("plane".into()),
                    SettingsStep::Key("mode".into()),
                ],
                value: SettingsValue::Text("push".into()),
            }]
        );
    }

    /// #1405: a host of yours taken out of the local file by hand (Edit as TOML, or an editor)
    /// leaves this machine's record of what you confirmed when Settings next reads the file, so
    /// written back later it is "not yet confirmed" again; one the file still lists stays.
    #[test]
    fn a_host_taken_out_of_the_local_file_by_hand_must_be_confirmed_again() {
        let dir = plane("[sandbox]\nmode = \"on\"\n");
        let root = dir.path();
        for host in ["kept.example.org", "gone.example.org"] {
            purlis_core::sandbox::local::confirm_host(root, host).unwrap();
        }
        std::fs::write(
            root.join("charter.local.toml"),
            "[sandbox]\nhosts = [\"kept.example.org\"]\n",
        )
        .unwrap();

        file_of(root, SettingsWhich::Local).unwrap();

        assert_eq!(
            purlis_core::sandbox::local::confirmed_hosts(root),
            ["kept.example.org"]
        );
        std::fs::write(
            root.join("charter.local.toml"),
            "[sandbox]\nhosts = [\"kept.example.org\", \"gone.example.org\"]\n",
        )
        .unwrap();
        let local = file_of(root, SettingsWhich::Local).unwrap();
        let labels: Vec<&str> = local
            .entries
            .iter()
            .flatten()
            .map(|one| one.label.as_str())
            .collect();
        assert!(
            labels
                .iter()
                .any(|label| label.starts_with("gone.example.org")
                    && label.ends_with("(not yet confirmed)")),
            "{labels:?}"
        );
        // The shared file's read never touches the record.
        file_of(root, SettingsWhich::Shared).unwrap();
        assert_eq!(
            purlis_core::sandbox::local::confirmed_hosts(root),
            ["kept.example.org"]
        );
    }

    /// #1550: the project's hosts a move brings into the shared file are the mover's own change
    /// too, and the hosts Notice does not tell them back.
    #[test]
    fn hosts_moved_into_the_shared_file_are_seen_by_whoever_moved_them() {
        let shared = "[sandbox]\nmode = \"on\"\n";
        let local = "[sandbox]\nhosts = [\"api.example.com\"]\n";
        let dir = plane_with_local(shared, local);
        assert_eq!(purlis_core::sandbox::local::hosts_changed(dir.path()), None);
        let moved = move_keys(
            dir.path(),
            SettingsWhich::Shared,
            Some(shared),
            Some(local),
            vec![vec![
                SettingsStep::Key("sandbox".into()),
                SettingsStep::Key("hosts".into()),
            ]],
        )
        .unwrap();
        assert!(matches!(moved, SettingsMoved::Moved { .. }), "{moved:?}");
        assert!(
            std::fs::read_to_string(dir.path().join("charter.toml"))
                .unwrap()
                .contains("api.example.com"),
            "the host is in the shared file now"
        );
        assert_eq!(purlis_core::sandbox::local::hosts_changed(dir.path()), None);
    }

    /// #1550: presets a move brings into the shared file are this machine's own change, as a
    /// save's are, and are not told back to the person who moved them.
    #[test]
    fn presets_moved_into_the_shared_file_are_seen_by_whoever_moved_them() {
        let shared = "[sandbox]\nmode = \"on\"\n";
        let local = "[sandbox]\negress = [\"forge\"]\n";
        let dir = plane_with_local(shared, local);
        assert_eq!(
            purlis_core::sandbox::local::presets_changed(dir.path()),
            None,
            "a project on the defaults tells nothing"
        );
        let moved = move_keys(
            dir.path(),
            SettingsWhich::Shared,
            Some(shared),
            Some(local),
            vec![vec![
                SettingsStep::Key("sandbox".into()),
                SettingsStep::Key("egress".into()),
            ]],
        )
        .unwrap();
        assert!(matches!(moved, SettingsMoved::Moved { .. }), "{moved:?}");
        assert!(
            std::fs::read_to_string(dir.path().join("charter.toml"))
                .unwrap()
                .contains("egress"),
            "the presets are in the shared file now"
        );
        assert_eq!(
            purlis_core::sandbox::local::presets_changed(dir.path()),
            None
        );
    }

    #[test]
    fn a_refused_save_answers_the_cores_sentences_and_writes_nothing() {
        let dir = plane("schema = 1\n");
        let saved = save(
            dir.path(),
            SettingsWhich::Shared,
            Some("schema = 1\n"),
            SettingsChange::Raw {
                text: "schema = 9\n".into(),
            },
        )
        .unwrap();
        let SettingsSaved::Refused { reasons } = saved else {
            panic!("refused: {saved:?}")
        };
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].contains("declares schema 9"), "{reasons:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("charter.toml")).unwrap(),
            "schema = 1\n"
        );
    }
}
