// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The right-hand panels for the focused workspace: its repos, their branches, CI, its
//! todos and the plane's personas (spec decision 1). This module only reads: what the panels
//! write — a todo recorded, closed or forgotten, a persona made or deleted (SI-3) — goes through
//! `todos.rs` and `personas.rs`, and the panels are read again from the disk afterwards.
//!
//! # Two answers, and that is the design
//!
//! `of` is a directory listing and a handful of small files. It comes back at once, so the
//! todos and the persona row are on screen the moment a workspace is focused.
//!
//! `repo_states` runs `git status` once per clone, which is bounded at five seconds each and
//! is the only slow thing a panel does. It is its own command so that nothing else waits for
//! it, and the window draws "reading…" in the meantime.
//!
//! **Nothing here crosses a network, at all.** The CI cell is read out of
//! `.charter/cache/glstate.json`, which some other process writes; `purlis_core::cistate`
//! says why in full. A panel that fetched would put a forge token in the process that draws
//! the window and hold that window for as long as `gh` takes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use purlis_core::active::Place;
use purlis_core::cistate::{self, Reading};
use purlis_core::panel;
use purlis_core::planemodel::Sections;
use purlis_core::repos::{self, Head};
use purlis_core::sessionrecord;
use purlis_core::workspaces::Plane;

// ---------------------------------------------------------------------------------------
// The contribution contract, on the wire
// ---------------------------------------------------------------------------------------

/// What opens when a row is opened, as the window receives it.
///
/// A mirror of [`panel::Detail`] rather than the thing itself, for the reason
/// [`crate::extensions::ExtensionAsk`] is one: `purlis-core` never depends on the app, and the
/// app's wire types are what generate `app/src/bindings.ts`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum PanelDetail {
    /// The row's own words, in full — the only kind there is. A persona row runs
    /// `persona.show:<name>`, which opens the persona's view tab, rather than a card that reads
    /// the definition (`panel::Detail` retired that kind).
    Text { text: String },
}

/// One row of a panel's list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelRow {
    pub key: String,
    pub text: String,
    /// A short trailing note — a date, a word like `default`.
    pub note: Option<String>,
    /// A word out of [`panel::Mark`]'s closed set. The window maps it to a glyph it already
    /// ships; a word it does not know draws the plain one rather than nothing, because a
    /// missing icon is cosmetic and a missing row is not.
    pub mark: String,
    /// A word out of [`panel::Tone`]'s closed set.
    pub tone: String,
    pub detail: Option<PanelDetail>,
    /// The catalogue row this runs when pressed (`app/src/actions.ts`), or nothing.
    ///
    /// **Never set from a manifest** — `purlis_core::panel`'s header has the whole of why, and
    /// `panel::NO_VERB` is the sentence an extension that tried gets. What is here comes from
    /// charter's own contributions, below, and the window looks the id up in the catalogue: a
    /// row cannot invent a verb even here.
    pub runs: Option<String>,
    /// The extension's own actions this row offers (charter-app#341), each as its manifest
    /// declares it — the title and whether charter asks first are the manifest's, never the
    /// answer's. Empty on every row of charter's own.
    pub actions: Vec<RowAction>,
}

/// One action an extension's row offers, as the window draws its button (charter-app#341).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct RowAction {
    pub id: String,
    pub title: String,
    /// Whether the window asks the operator before running it: the manifest's `confirm`, and
    /// always for one that deletes (`purlis_core::extension::Action::asks_first`).
    pub asks_first: bool,
    /// Whether it says it deletes, so the question the window asks can say so.
    pub deletes: bool,
}

impl From<&purlis_core::extension::Action> for RowAction {
    fn from(it: &purlis_core::extension::Action) -> Self {
        Self {
            id: it.id.clone(),
            title: it.title.clone(),
            asks_first: it.asks_first(),
            deletes: it.deletes,
        }
    }
}

impl PanelBlock {
    /// An extension's answered blocks, each row's action ids drawn as the actions `declared`
    /// by its manifest. An id it does not declare cannot reach here — the executor refuses the
    /// whole answer — and would be dropped rather than drawn as a button with no title.
    pub(crate) fn answered(
        blocks: &[panel::Block],
        declared: &[purlis_core::extension::Action],
    ) -> Vec<Self> {
        blocks
            .iter()
            .map(|block| {
                let mut drawn = Self::from(block);
                if let (
                    Self::List {
                        rows: drawn_rows, ..
                    },
                    panel::Block::List { rows, .. },
                ) = (&mut drawn, block)
                {
                    for (drawn_row, row) in drawn_rows.iter_mut().zip(rows) {
                        drawn_row.actions = row
                            .actions
                            .iter()
                            .filter_map(|id| declared.iter().find(|it| &it.id == id))
                            .map(RowAction::from)
                            .collect();
                    }
                }
                drawn
            })
            .collect()
    }
}

/// What a list says when it has no rows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelEmpty {
    pub headline: String,
    pub body: Option<String>,
    /// The catalogue row the empty state offers as a way out. charter's own, for `runs`'s
    /// reason.
    pub offer: Option<String>,
}

/// One part of a panel's body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum PanelBlock {
    List {
        rows: Vec<PanelRow>,
        empty: PanelEmpty,
    },
    Note {
        text: String,
        tone: String,
    },
    /// Magnitudes charter draws — only ever in an answer from an extension's program
    /// (`panel::answered`), never declared. See `purlis_core::panel`'s header for why.
    Chart {
        title: String,
        /// `bars` or `columns` (`panel::Shape`).
        shape: String,
        unit: Option<String>,
        points: Vec<PanelPoint>,
    },
    /// Labelled facts, drawn as two columns (`panel::Block::Facts`).
    Facts {
        facts: Vec<PanelFact>,
    },
    /// Rows of words under named columns, drawn as a table (`panel::Block::Table`): a skill's
    /// Runs panel, and a studio panel's (ADR 0101 §6).
    Table {
        caption: String,
        columns: Vec<String>,
        rows: Vec<PanelTableRow>,
        empty: PanelEmpty,
    },
}

/// One row of a table: its key, and a cell per column.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelTableRow {
    pub key: String,
    pub cells: Vec<String>,
}

/// One labelled fact.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelFact {
    pub label: String,
    pub value: String,
}

/// One magnitude in a chart.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelPoint {
    pub label: String,
    /// A whole count. `u32` so it is a `number` in TypeScript and not a `bigint`.
    pub value: u32,
    pub note: Option<String>,
}

/// A panel, as the window receives it: a key, a title, an ordering and a body.
///
/// **This is the whole of what a panel is**, and the window's renderer takes nothing else. That
/// is the test of the contract: charter's own todos and personas arrive in this shape, an
/// approved extension's declared panel arrives in this shape, and `app/src/Panels.tsx` cannot
/// tell them apart except by [`Self::from`] — which it draws, because ADR 0041 item 5 says what
/// is in force is shown after approval and not only at it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PanelView {
    /// `charter/<id>` or `ext/<extension>/<id>` — see `panel::Panel::key`.
    pub key: String,
    pub title: String,
    pub order: i32,
    pub mark: String,
    pub blocks: Vec<PanelBlock>,
    /// The extension that contributed it, or `null` for charter's own.
    pub from: Option<String>,
    /// What it is about (`panel::Subject`), when it is about a subject charter publishes. The
    /// window offers the views about the same subject on this panel's heading — which is
    /// charter's choice of where, made once, rather than an extension's.
    pub about: Option<String>,
}

impl From<&panel::Panel> for PanelView {
    fn from(it: &panel::Panel) -> Self {
        Self {
            key: it.key(),
            title: it.title.clone(),
            order: it.order,
            mark: it.mark.as_str().to_owned(),
            blocks: it.blocks.iter().map(PanelBlock::from).collect(),
            from: match &it.from {
                panel::By::Charter => None,
                panel::By::Extension(id) => Some(id.clone()),
            },
            about: it.about.map(|about| about.as_str().to_owned()),
        }
    }
}

impl From<&panel::Block> for PanelBlock {
    fn from(it: &panel::Block) -> Self {
        match it {
            panel::Block::List { rows, empty } => Self::List {
                rows: rows.iter().map(PanelRow::from).collect(),
                empty: PanelEmpty {
                    headline: empty.headline.clone(),
                    body: empty.body.clone(),
                    offer: empty.offer.clone(),
                },
            },
            panel::Block::Note { text, tone } => Self::Note {
                text: text.clone(),
                tone: tone.as_str().to_owned(),
            },
            panel::Block::Chart(chart) => Self::Chart {
                title: chart.title.clone(),
                shape: chart.shape.as_str().to_owned(),
                unit: chart.unit.clone(),
                points: chart
                    .points
                    .iter()
                    .map(|point| PanelPoint {
                        label: point.label.clone(),
                        value: point.value,
                        note: point.note.clone(),
                    })
                    .collect(),
            },
            panel::Block::Facts(facts) => Self::Facts {
                facts: facts
                    .iter()
                    .map(|fact| PanelFact {
                        label: fact.label.clone(),
                        value: fact.value.clone(),
                    })
                    .collect(),
            },
            panel::Block::Table(table) => Self::Table {
                caption: table.caption.clone(),
                columns: table.columns.clone(),
                rows: table
                    .rows
                    .iter()
                    .map(|row| PanelTableRow {
                        key: row.key.clone(),
                        cells: row.cells.clone(),
                    })
                    .collect(),
                empty: PanelEmpty {
                    headline: table.empty.headline.clone(),
                    body: table.empty.body.clone(),
                    offer: table.empty.offer.clone(),
                },
            },
        }
    }
}

impl From<&panel::Row> for PanelRow {
    fn from(it: &panel::Row) -> Self {
        Self {
            key: it.key.clone(),
            text: it.text.clone(),
            note: it.note.clone(),
            mark: it.mark.as_str().to_owned(),
            tone: it.tone.as_str().to_owned(),
            detail: it.detail.as_ref().map(|detail| match detail {
                panel::Detail::Text(text) => PanelDetail::Text { text: text.clone() },
            }),
            runs: it.runs.clone(),
            // Drawn only through `PanelBlock::answered`, which holds the manifest's actions.
            actions: Vec::new(),
        }
    }
}

/// One todo, open or done. There is no state field: an open todo is a file in `todos/` and a
/// done one a file in `todos/archive/` (ADR 0106, amending ADR 0004), so which list it is in
/// says which it is.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct PanelTodo {
    /// The file stem, which is what a todo is closed by.
    slug: String,
    title: String,
    /// The date the todo was written, as the file records it.
    stamp: String,
}

/// Everything the panels can draw without running git.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct Panels {
    /// The workspace this is about, so a late answer can be matched to the ask and an answer
    /// for a workspace that is no longer focused can be thrown away.
    workspace: String,
    /// The clones on disk, by name, in the order the directory lists them.
    repos: Vec<String>,
    /// Where each clone in `repos` is, by name: the path `repos::clones` **checked**, so the
    /// window never joins one together (charter-app#174). It is what lets a clone be picked as
    /// where the next chat starts, from the explorer's heading and the bottom bar's row.
    ///
    /// Beside `repos` rather than in place of it, so the order the directory lists them in and
    /// every reader of the names stay as they are.
    paths: BTreeMap<String, String>,
    /// Repos `workspace.json` names that are not cloned here. Membership, not presence.
    absent: Vec<String>,
    /// What charter would not look at, by name and reason. Shown, never dropped: a row that
    /// is missing is otherwise merely missing.
    refused: Vec<(String, String)>,
    todos: Vec<PanelTodo>,
    /// The done todos (ADR 0106), for the catalogue's Reopen and Delete rows. Never counted:
    /// the status line counts `todos`, which are the open ones.
    done_todos: Vec<PanelTodo>,
    /// Why the todos could not be read, where they could not. A store that is a link out of
    /// the plane is refused, and "no todos" would be the wrong thing to draw for it.
    todos_refused: Option<String>,
    /// The plane's personas, and the one a chat started here would adopt.
    personas: Vec<String>,
    persona: Option<String>,
    /// The workspace's session records, newest first (SI-8d) — facts for the palette's
    /// `session.open` and `session.resume` rows, beside the Sessions panel that draws them.
    sessions: Vec<SessionRecordRow>,
    /// **The same facts again, as contributions** — charter's own two panels, in the shape a
    /// stranger's extension contributes one in (`purlis_core::panel`).
    ///
    /// # Why the fields above survived, which is a decision and not an oversight
    ///
    /// `todos`, `personas` and `persona` are not panel bodies. They are facts about the
    /// workspace that three other surfaces read: the status line counts the todos, the
    /// catalogue builds a `persona.show:<name>` row per persona, and a test pins the default.
    /// Deleting them would have moved those three onto a shape designed for drawing, which is
    /// the opposite of the separation this change is for. **What moved is the drawing**:
    /// `Panels.tsx` reads `contributed` and nothing else, so the panels on screen do come
    /// through the seam.
    ///
    /// # And why they are in THIS call, when the brief said a contributed panel cannot be
    ///
    /// The thing a contributed panel cannot be is a *field*. `Panels` names `todos` and
    /// `personas`; there is no field for a panel nobody has written yet, and there is no
    /// honest way to add one. A *list* has room for every contributor. The round trip was never
    /// the problem, and splitting it would cost something real: focusing a workspace has 100 ms
    /// and this command is the one that has to answer inside it.
    ///
    /// **A contributed panel needs no round trip of its own.** An extension's panel is
    /// declared, so its rows came off the disk at survey time, and charter's own are produced
    /// from the plane read this command already does. What an extension answers LIVE is a
    /// *view* (`crate::views`), asked when the operator opens it and never on this path: a
    /// program started on every workspace focus would spend the 100 ms on a fork.
    contributed: Vec<PanelView>,
}

/// The persona view's `Vault` line: the vault's NAME and where it came from, or why there is
/// none — the answer `charter persona list` gives, from the same resolution
/// (`purlis_core::personaverbs::vault`), in words that keep apart what charter-app#185 was
/// about.
///
/// **The vault is a NAME and nothing else.** charter refuses a secret by kind and never echoes
/// one, and a panel is the last place that rule should get a special case. Nothing here ever
/// opens the vault; the registry is read for which vault is tagged with the persona, not for
/// anything in it.
///
/// "Holds no credentials" is said only where the definition says `vault: none`. A persona
/// neither the definition nor the registry names a vault for has none, which is a different
/// fact, and a registry that does not read is a third: no answer, and charter's sentence why.
fn vault_line(vault: purlis_core::personas::Vault) -> String {
    use purlis_core::personas::Vault;
    match vault {
        Vault::Named(vault) => format!("{vault} — the name; what is in it is never shown here"),
        Vault::Registered(vault) => format!(
            "{vault} — the name, from the vault registry (its definition names none); what is \
             in it is never shown here"
        ),
        Vault::DeclaredNone => "none; this persona holds no credentials of its own".into(),
        Vault::Unnamed => "none — neither its definition nor the vault registry names one".into(),
        Vault::RegistryUnreadable(why) => format!(
            "unknown — its definition names none, and the vault registry does not read: {why}"
        ),
    }
}

/// One clone's git state, and what the forge cache last recorded for its branch.
#[derive(Debug, Clone, Default, serde::Serialize, specta::Type)]
pub(crate) struct RepoState {
    name: String,
    /// The branch the checkout is on, where it is on one.
    branch: Option<String>,
    /// Whether that branch holds no commit yet.
    unborn: bool,
    /// The commit HEAD sits on when it is on no branch.
    detached: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    /// Changed files git is tracking.
    tracked: u32,
    /// Files git is not tracking.
    untracked: u32,
    /// Why charter could not read the tree. Every count above is zero when this is set, and
    /// it means charter does not know — not that the tree is clean.
    unreadable: Option<String>,
    /// What the forge cache last recorded, one of the seven states charter knows.
    ci: Option<String>,
    change: Option<u32>,
    sigil: Option<String>,
    /// How long ago the cache entry was written, which is how old this answer is.
    fetched_seconds_ago: Option<u32>,
    /// Why there is nothing from the forge to show. Absent when something was fetched, even
    /// when what was fetched named no pipeline.
    not_fetched: Option<String>,
    /// The branches of the pool's runner this workspace's chats run on, as this machine last
    /// fetched them (#2046): each ready to push or open as a pull request here. Left out where
    /// there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[specta(optional)]
    on_a_runner: Vec<RunnerBranch>,
    /// The changed or new files the last send of this clone to its pool's runner left out, as a
    /// save to the forge would refuse them (#2046, the operator's ruling of 2026-10-25), by their
    /// paths in the clone. Left out where none was.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[specta(optional)]
    left_out_of_send: Vec<String>,
}

/// What the last send of each clone to a runner left out, by the clone's folder (#2046): in this
/// window's memory alone, as Changes names it.
static LEFT_OUT_OF_SEND: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, Vec<String>>>,
> = std::sync::LazyLock::new(Default::default);

/// **The send of the clone at `clone` to a runner left out `paths`** (#2046): what Changes says
/// under the clone, until the next send of it says otherwise.
pub(crate) fn sent_leaving(clone: &Path, paths: Vec<String>) {
    let mut left = LEFT_OUT_OF_SEND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if paths.is_empty() {
        left.remove(clone);
    } else {
        left.insert(clone.to_path_buf(), paths);
    }
}

/// How many left-out files a line names before it says how many more there are.
const LEFT_OUT_NAMED: usize = 5;

/// **What a send left out, in one line** (#2046): the first few paths, drawn inertly, and how
/// many more, with the words agreeing with how many there are.
pub(crate) fn left_out_said(of: &str, paths: &[String]) -> String {
    let named: Vec<String> = paths
        .iter()
        .take(LEFT_OUT_NAMED)
        .map(|path| purlis_core::dispatchgrant::inert(path))
        .collect();
    let more = paths.len().saturating_sub(LEFT_OUT_NAMED);
    let more = if more == 0 {
        String::new()
    } else {
        format!(", and {more} more")
    };
    let (them, stay) = if paths.len() == 1 {
        ("it", "It stays")
    } else {
        ("them", "They stay")
    };
    format!(
        "The last send of {of} to its pool's runner left out {}, as a save to the forge would \
         refuse {them}: {}{more}. {stay} on this machine.",
        purlis_core::counts::counted(paths.len(), "file", "files"),
        named.join(", ")
    )
}

/// The plane root's panel naming what the last send of the project's own repository to a
/// runner left out (#2046), where it left out anything.
fn sent_to_runners_panel(root: &Path) -> Option<panel::Panel> {
    let paths = left_out_of_send(root);
    if paths.is_empty() {
        return None;
    }
    Some(panel::Panel {
        id: "sent-to-runners".into(),
        title: "Sent to runners".into(),
        // After the sessions: something to know, not to work on.
        order: 40,
        mark: panel::Mark::Note,
        blocks: vec![panel::Block::Note {
            text: left_out_said("the project", &paths),
            tone: panel::Tone::Plain,
        }],
        from: panel::By::Charter,
        about: None,
    })
}

/// What the last send of the clone at `clone` left out, as [`sent_leaving`] was told.
pub(crate) fn left_out_of_send(clone: &Path) -> Vec<String> {
    LEFT_OUT_OF_SEND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(clone)
        .cloned()
        .unwrap_or_default()
}

/// One branch of a pool's runner, as this machine last fetched it (#2046).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct RunnerBranch {
    pub(crate) pool: String,
    pub(crate) branch: String,
    /// The commits it has that this machine's branch of that name does not, or what this
    /// checkout is on where there is none.
    pub(crate) ahead: u32,
    /// The forget that kept it, where its pool was forgotten since and it was kept apart (#9793).
    /// Absent for a pool kept here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub(crate) forgotten: Option<String>,
}

/// Every clone of one workspace, as the panels draw them.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct RepoStates {
    workspace: String,
    repos: Vec<RepoState>,
    /// Why the forge cache was not read at all, where it was not. Reported once for the
    /// listing rather than repeated on every row.
    cache_refused: Option<String>,
}

/// The panels that need no git, for one workspace of one project.
///
/// **The project is handed in, never resolved here.** This used to walk up from the process's
/// working directory — the singleton resolver ADR 0034 was written to remove — which was
/// already wrong the moment #121 let a window open a project the launch had not, and is
/// plainly wrong now that a window holds several: the panels would have drawn the workspace of
/// whichever project the process happened to start in, under the heading of the one on screen.
pub(crate) fn of(root: &Path, workspace: &str) -> Result<Panels, String> {
    let plane = Plane::open(root);
    let sections = Sections::read(root, workspace)?;
    let personas = plane.personas().map_err(|why| why.to_string())?;
    Ok(drawn(
        workspace,
        sections,
        personas,
        plane.default_persona(),
        &mut |persona| purlis_core::personas::memory_count(root, persona),
    ))
}

/// The panels of `workspace` of the plane `held`, served from its model (FD-10c): each
/// section is read once, and from then on again only when a change the watch names is part
/// of it — a memory saved re-reads the workspace's `memory/`, not its todos, its records or
/// its clones. A plane that is not watched reads them fresh ([`of`]).
pub(crate) fn served(held: &crate::planes::Held, workspace: &str) -> Result<Panels, String> {
    served_reading(held, workspace, Sections::read)
}

/// [`served`], with `read` reading a workspace's sections off the disk.
///
/// **A first ask reads with the model's lock let go** (#1160). It opens every todo, memory and
/// session record of the workspace, and the commands that make and remove a workspace wait on
/// that lock on the thread that draws the window ([`crate::planes::Held::workspaces_moved`]).
/// So the model is asked what it holds, the rest is read with no lock held, and the model is
/// handed what was read, which it keeps unless a change overtook the read
/// ([`purlis_core::planemodel`]). An ask the model can answer whole takes the lock once.
fn served_reading(
    held: &crate::planes::Held,
    workspace: &str,
    read: impl FnOnce(&Path, &str) -> Result<Sections, String>,
) -> Result<Panels, String> {
    let root = held.root();
    let (warm, personas, persona, mut counts) = {
        let Some(mut model) = held.watched_model() else {
            return of(root, workspace);
        };
        let warm = model.sections_held(workspace);
        let personas = model.personas();
        // Every count the Personas panel draws ([`personas_panel`]).
        let counts: BTreeMap<String, Option<usize>> = personas
            .iter()
            .flatten()
            .map(String::as_str)
            .chain([purlis_core::personas::SHARED])
            .map(|name| (name.to_owned(), model.memory_count_held(name)))
            .collect();
        let persona = model.default_persona().map(str::to_owned);
        (warm, personas, persona, counts)
    };
    let cold = warm.is_none();
    let mut sections = match warm {
        Some(held) => Ok(held),
        None => read(root, workspace),
    };
    let counted: Vec<(String, usize)> = counts
        .iter()
        .filter(|(_, held)| held.is_none())
        .map(|(name, _)| {
            (
                name.clone(),
                purlis_core::personas::memory_count(root, name),
            )
        })
        .collect();
    // A plane that stopped being watched meanwhile holds nothing: its next ask reads fresh.
    if (cold || !counted.is_empty())
        && let Some(mut model) = held.watched_model()
    {
        if cold {
            sections = model.sections_read(workspace, sections);
        }
        for (name, count) in &counted {
            model.memory_count_read(name, *count);
        }
    }
    for (name, count) in counted {
        counts.insert(name, Some(count));
    }
    Ok(drawn(
        workspace,
        sections?,
        personas?,
        persona,
        &mut |name| {
            counts
                .get(name)
                .copied()
                .flatten()
                .unwrap_or_else(|| purlis_core::personas::memory_count(root, name))
        },
    ))
}

/// The panels drawn from what was read: the workspace's sections, the plane's personas and
/// the default one, and each persona's memory count as `count` answers it.
fn drawn(
    workspace: &str,
    sections: Sections,
    personas: Vec<String>,
    persona: Option<String>,
    count: &mut dyn FnMut(&str) -> usize,
) -> Panels {
    let Sections {
        clones: found,
        declared,
        todos: read,
        done_todos: done_read,
        memories,
        sessions: records,
    } = sections;
    let here: Vec<String> = found.repos.iter().map(|repo| repo.name.clone()).collect();
    let paths = found
        .repos
        .iter()
        .map(|repo| (repo.name.clone(), repo.path.display().to_string()))
        .collect();
    let absent = declared
        .into_iter()
        .filter(|name| !here.contains(name))
        .collect();
    let (todos, todos_refused): (Vec<PanelTodo>, Option<String>) = match &read {
        Ok(open) => (
            open.iter()
                .map(|todo| PanelTodo {
                    slug: todo.slug.clone(),
                    title: todo.title.clone(),
                    stamp: todo.stamp.clone(),
                })
                .collect(),
            None,
        ),
        Err(why) => (Vec::new(), Some(why.clone())),
    };
    // A done list that could not be read draws none: the open ones are the work, and their
    // own refusal is the one said.
    let done: &[purlis_core::workspaces::Entry] = done_read.as_deref().unwrap_or(&[]);
    let done_todos = done
        .iter()
        .map(|todo| PanelTodo {
            slug: todo.slug.clone(),
            title: todo.title.clone(),
            stamp: todo.stamp.clone(),
        })
        .collect();
    let place = Place::Workspace(workspace.to_owned());
    let mut contributed = charters_own(
        read.as_deref().unwrap_or(&[]),
        done,
        todos_refused.as_deref(),
        &personas,
        persona.as_deref(),
        count,
    );
    contributed.push(PanelView::from(&memory_panel(workspace, memories)));
    // One sort over all of them, so the Memory section lands between Todos and Personas by
    // its `order` and not by where it was pushed.
    contributed.sort_by_key(|panel| panel.order);
    contributed.push(PanelView::from(&sessions_panel(&place, &records)));
    Panels {
        workspace: workspace.to_string(),
        repos: here,
        paths,
        absent,
        refused: found.refused,
        todos,
        done_todos,
        todos_refused,
        personas,
        persona,
        sessions: records.iter().map(SessionRecordRow::from).collect(),
        contributed,
    }
}

// ---------------------------------------------------------------------------------------
// Session records (SI-8d): the Sessions panel, per workspace and for the plane root
// ---------------------------------------------------------------------------------------

/// One session record, as the palette and the Sessions panel name it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct SessionRecordRow {
    /// Its plane-relative path — what it is opened and resumed by (`sessionrecord::locate`).
    pub path: String,
    pub title: String,
    /// `YYYY-MM-DD HH:MM`, from its file name.
    pub when: String,
    pub persona: Option<String>,
    pub harness: Option<String>,
    /// Whether it holds a conversation id, so Resume can give its harness the conversation.
    pub resumable: bool,
}

impl From<&sessionrecord::Listed> for SessionRecordRow {
    fn from(it: &sessionrecord::Listed) -> Self {
        Self {
            path: it.shown.clone(),
            title: it.title.clone(),
            when: it.when.clone(),
            persona: it.persona.clone(),
            harness: it.harness.clone(),
            resumable: it.conversation.is_some(),
        }
    }
}

/// The key the Sessions panel has (`charter/sessions`).
const SESSIONS: &str = "sessions";

/// **The Sessions panel**: a place's session records, newest first — charter's own panel, in the
/// vocabulary a stranger's arrives in, like the Todos and the Personas.
///
/// Each row is the record's title, and its note says when, as whom and on what, and — `↻
/// resumable` — whether it holds a conversation its harness can be given back. The row runs
/// `session.open:<path>`, the catalogue row that opens the record as a view tab; its menu adds
/// `session.resume:<path>`. Both are catalogue rows, so the palette, the menu and the row are one
/// verb each.
pub(crate) fn sessions_panel(place: &Place, records: &[sessionrecord::Listed]) -> panel::Panel {
    panel::Panel {
        id: SESSIONS.into(),
        title: "Sessions".into(),
        // After the todos and the personas: what was done here is looked up, not worked on.
        order: 30,
        mark: panel::Mark::Note,
        blocks: vec![panel::Block::List {
            rows: records
                .iter()
                .map(|record| panel::Row {
                    key: record.shown.clone(),
                    text: record.title.clone(),
                    note: Some(session_note(record)),
                    mark: panel::Mark::Note,
                    tone: panel::Tone::Plain,
                    detail: None,
                    runs: Some(format!("session.open:{}", record.shown)),
                    actions: Vec::new(),
                })
                .collect(),
            empty: panel::Empty {
                headline: "No session records yet".into(),
                body: Some(match place {
                    Place::PlaneRoot => "A chat at the project root writes one when it closes \
                                         through Smart close."
                        .into(),
                    Place::Workspace(_) => "A chat in this workspace writes one when it closes \
                                            through Smart close."
                        .into(),
                }),
                offer: None,
            },
        }],
        from: panel::By::Charter,
        about: None,
    }
}

/// What a session row's note says: when, as whom, on what, and whether it can be resumed.
fn session_note(record: &sessionrecord::Listed) -> String {
    let mut said = vec![record.when.clone()];
    said.extend(record.persona.clone());
    said.extend(record.harness.clone());
    if record.conversation.is_some() {
        said.push("↻ resumable".to_owned());
    }
    said.join(" · ")
}

/// What the right region draws for the plane root (SI-1): not a workspace's panels — it has no
/// todos or memory — but its own session records, and the project's personas (#1686).
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct PlaneRootPanels {
    sessions: Vec<SessionRecordRow>,
    contributed: Vec<PanelView>,
}

/// The plane root's panels: its Sessions, from the one function the workspaces' come from, and
/// the project's Personas (#1686), which are no workspace's and so are drawn here too.
pub(crate) fn plane_root(root: &Path) -> PlaneRootPanels {
    let place = Place::PlaneRoot;
    let records = sessionrecord::list(root, &place);
    let plane = Plane::open(root);
    let personas = match plane.personas() {
        Ok(personas) => PanelView::from(&personas_panel(
            &personas,
            plane.default_persona().as_deref(),
            &mut |persona| purlis_core::personas::memory_count(root, persona),
        )),
        // Said, never drawn as a project with no personas: the panel's list is empty and its
        // note is why, as the Todos panel says a store it would not read.
        Err(why) => {
            let mut panel = personas_panel(&[], None, &mut |_| 0);
            panel.blocks.insert(
                0,
                panel::Block::Note {
                    text: why.to_string(),
                    tone: panel::Tone::Trouble,
                },
            );
            PanelView::from(&panel)
        }
    };
    PlaneRootPanels {
        sessions: records.iter().map(SessionRecordRow::from).collect(),
        contributed: [personas, PanelView::from(&sessions_panel(&place, &records))]
            .into_iter()
            .chain(sent_to_runners_panel(root).as_ref().map(PanelView::from))
            .collect(),
    }
}

/// One session record opened as a view tab: its facts and its text, for the window to render
/// as Markdown (SI-8d).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct SessionRecordView {
    pub row: SessionRecordRow,
    /// `plane root`, or the workspace's name.
    pub place: String,
    /// The record after charter's frontmatter: its `# title` and its five sections.
    pub body: String,
    /// The hosts the record's persona is granted in this project (#1362), each as the sandbox
    /// spells it: what a Resume as that persona could reach. Empty for none.
    pub persona_hosts: Vec<String>,
    /// Whether a Resume holds back those hosts until the person allows them on the new chat's
    /// tab, because they reach past the default persona's (#1362, D-1362-6).
    pub resume_holds: bool,
    /// Where an administrator's policy forbids a persona's own hosts (#1343): why, naming the
    /// policy and who set it. No chat as this persona reaches them, Resume or not.
    pub persona_hosts_locked: Option<String>,
    /// Whether the persona's hosts also wait for the person's Allow on this machine (#1362,
    /// D-1362-7): until then no chat as this persona reaches them, Resume or not.
    pub persona_hosts_wait: bool,
    /// The dispatches the record's chat made before it wrote it (#1452), in the order it made
    /// them: persona, task and outcome, from this machine's dispatch records. Empty for none,
    /// and for a record another machine wrote.
    pub dispatches: Vec<crate::dispatches::DispatchMade>,
    /// The number of the chat that wrote it, where that chat is open here (R-226).
    pub session: Option<u32>,
}

/// The record at `path`, or charter's sentence saying why not. `Ok(None)` is a record that is
/// not there any more — a tab put back at a launch can name one — which the window draws as a
/// view whose source has gone, not as a failure. Its chat is named by the number `session_of`
/// finds its id open under, where the record names its chat by id.
pub(crate) fn session_record(
    root: &Path,
    path: &str,
    session_of: &dyn Fn(&str) -> Option<u32>,
) -> Result<Option<SessionRecordView>, String> {
    let (place, file) = sessionrecord::locate(path)?;
    let Some(dir) = sessionrecord::dir(root, &place) else {
        return Err(format!("no workspace '{}'", place.word()));
    };
    if dir.join(&file).symlink_metadata().is_err() {
        return Ok(None);
    }
    let opened = sessionrecord::open(root, path)?;
    let persona = opened
        .listed
        .persona
        .clone()
        .filter(|who| purlis_core::start::persona_for(root, who));
    let persona_hosts = purlis_core::sandbox::Plane::read(root)
        .in_force(&purlis_core::sandbox::policy::Locks::of(root))
        .and_then(|policy| {
            let who = persona.as_deref()?;
            policy
                .personas
                .get(who)
                .map(|grants| grants.hosts.iter().map(ToString::to_string).collect())
        })
        .unwrap_or_default();
    Ok(Some(SessionRecordView {
        row: SessionRecordRow::from(&opened.listed),
        place: opened.place.word().to_owned(),
        body: opened.body().to_owned(),
        persona_hosts,
        resume_holds: purlis_core::sessionresume::resumed_holds(root, persona.as_deref()).is_some(),
        persona_hosts_locked: crate::sandboxing::persona_hosts_locked(root),
        persona_hosts_wait: crate::sandboxing::persona_hosts_wait(root, persona.as_deref()),
        // With no chat counted as open: the command that answers the window fills these in
        // from the chats it holds (`dispatches::made_by`).
        dispatches: crate::dispatches::made_on(root, path, &[]),
        session: opened.listed.chat_id.as_deref().and_then(session_of),
    }))
}

/// What a done todo's row key starts with, before its slug (ADR 0106): `PanelList` and the
/// Todos view tell a done row by it (`app/src/todos.ts`).
pub(crate) const DONE_ROW: &str = "done/";

/// charter's own two panels, built through the seam a stranger's extension contributes through.
///
/// **This is the proof, and it is the whole reason the contract is worth having.** These two
/// were hardcoded React fed by named fields; they are now `panel::Panel` values that go down the
/// same wire, into the same renderer, drawn by the same list primitive as a declared panel.
/// Everything the window knows about a todo row it learned from the vocabulary.
///
/// **Where they differ from a stranger's, said out loud rather than smoothed over.** Two things,
/// and both are the same thing: charter is code that is already in the process.
///
/// 1. **Their rows carry `runs`** — a persona row runs `persona.show:<name>` and a todo row
///    `todo.open:<slug>` (#1214), each a catalogue row the palette and a context menu already
///    run (charter-app#174). A declared or answered row may not (`panel::NO_VERB`): a row that
///    ran a charter verb on an extension's say-so would be charter acting with nothing in front
///    of it.
/// 2. **What a persona row opens is a view charter itself draws** — the persona's view tab,
///    which reads the plane. A stranger's row opens a card of its own words and nothing else.
///
/// Neither is a privilege of being charter, and neither is permanent. The grant that lifts the
/// first is *this extension may offer this catalogue row*, consented per extension per row —
/// and nobody has asked for it yet, which under ADR 0041 is the reason it does not exist.
fn charters_own(
    todos: &[purlis_core::workspaces::Entry],
    done: &[purlis_core::workspaces::Entry],
    todos_refused: Option<&str>,
    personas: &[String],
    default: Option<&str>,
    count: &mut dyn FnMut(&str) -> usize,
) -> Vec<PanelView> {
    let mut panels = Vec::new();

    // **The todos, at 10.** `order` is a hint charter sorts by and these two are deliberately
    // ten apart, so a contributed panel has somewhere to land between them without either of
    // charter's moving.
    let mut blocks = Vec::new();
    if let Some(why) = todos_refused {
        // Drawn and never swallowed: a store charter would not read is not a workspace with
        // nothing to do, and "Nothing to do" is what an empty list would say about it.
        blocks.push(panel::Block::Note {
            text: why.to_owned(),
            tone: panel::Tone::Trouble,
        });
    }
    blocks.push(panel::Block::List {
        rows: todos
            .iter()
            .map(|todo| panel::Row {
                key: todo.slug.clone(),
                text: todo.title.clone(),
                note: (!todo.stamp.is_empty()).then(|| todo.stamp.clone()),
                mark: panel::Mark::Todo,
                tone: panel::Tone::Plain,
                // The whole of it, which is what the row's search reads. The body when the todo
                // has one, and the untruncated title when it does not.
                detail: Some(panel::Detail::Text(if todo.body.trim().is_empty() {
                    todo.title.clone()
                } else {
                    todo.body.clone()
                })),
                // **A todo opens as a view tab** (#1214, the operator's ruling of 2026-09-23
                // that tabs hold views): the catalogue row the palette and the row's menu run
                // too. A row that runs opens no card, so the tab is the one surface for it.
                runs: Some(format!("todo.open:{}", todo.slug)),
                actions: Vec::new(),
            })
            // **Then the done ones, which stay** (ADR 0106, R131): drawn struck through with
            // their box ticked, and unticked to reopen. Keyed `done/<slug>`, which no open
            // todo's key can be (a slug is one path segment), so an open and a done todo with
            // one name are two rows. A done row opens its card, not a tab: the tab is the open
            // todo's.
            .chain(done.iter().map(|todo| panel::Row {
                key: format!("{DONE_ROW}{}", todo.slug),
                text: todo.title.clone(),
                note: (!todo.stamp.is_empty()).then(|| todo.stamp.clone()),
                mark: panel::Mark::Todo,
                tone: panel::Tone::Plain,
                detail: Some(panel::Detail::Text(if todo.body.trim().is_empty() {
                    todo.title.clone()
                } else {
                    todo.body.clone()
                })),
                runs: None,
                actions: Vec::new(),
            }))
            .collect(),
        empty: panel::Empty {
            headline: "Nothing to do".into(),
            body: Some("Add one in the box above.".into()),
            offer: None,
        },
    });
    panels.push(panel::Panel {
        id: "todos".into(),
        title: "Todos".into(),
        order: 10,
        mark: panel::Mark::Todo,
        blocks,
        from: panel::By::Charter,
        about: None,
    });
    panels.push(personas_panel(personas, default, count));

    panel::Panel::sort(&mut panels);
    panels.iter().map(PanelView::from).collect()
}

/// **The Personas panel**: the project's personas, each with its memory count and whether the
/// project defaults to it, then the shared store's row. It is the project's and no workspace's,
/// so the plane root draws the same panel a workspace does (#1686, [`plane_root`]).
fn personas_panel(
    personas: &[String],
    default: Option<&str>,
    count: &mut dyn FnMut(&str) -> usize,
) -> panel::Panel {
    let mut rows: Vec<panel::Row> = personas
        .iter()
        .map(|name| panel::Row {
            key: name.clone(),
            text: name.clone(),
            // **The word stays a word, and now it carries a count.** The region's
            // scenario spec asks the panel whether it says `default`, and a screen
            // reader gets the sentence a sighted reader does; the star the tone draws
            // is decoration on top of it.
            //
            // The count is `personas::memory_count`, which is a `read_dir` and no file
            // opens — once per persona on the path that has 100 ms to draw. Reading
            // them is the persona's view (`persona_view`), when a reader opens it.
            note: Some(note_for(count(name), Some(name.as_str()) == default)),
            mark: panel::Mark::Persona,
            tone: if Some(name.as_str()) == default {
                panel::Tone::Default
            } else {
                panel::Tone::Plain
            },
            // **No card: the row opens the persona's view tab** (the operator's ruling of
            // 2026-09-23, *"Its own tab"*). `persona.show:<name>` is the catalogue row the
            // palette and a context menu run too, so the three are one verb.
            detail: None,
            runs: Some(format!("persona.show:{name}")),
            actions: Vec::new(),
        })
        .collect();
    if let Some(shared) = shared_row(count(purlis_core::personas::SHARED), personas) {
        rows.push(shared);
    }
    panel::Panel {
        blocks: vec![panel::Block::List {
            rows,
            empty: panel::Empty {
                headline: "No personas in this project".into(),
                body: Some("Make one with the + above, or New persona… in the palette.".into()),
                offer: None,
            },
        }],
        id: "personas".into(),
        title: "Personas".into(),
        order: 20,
        mark: panel::Mark::Persona,
        from: panel::By::Charter,
        // **What makes the statistics button appear on this heading**, and the only thing:
        // an approved extension's view about personas is offered where charter's panel about
        // personas is. charter chose the place; the extension chose nothing but its subject.
        about: Some(panel::Subject::Personas),
    }
}

/// What a persona row's note says: whether the plane defaults to it, and how much it remembers.
///
/// **Both in one string, because `note` is one string and a second field would be a second
/// vocabulary word invented for one row.** `panel::Row::note` is *a short trailing note*; a
/// contributed panel that wants a count puts it here too, so nothing charter's own row does is
/// out of reach of a declared one.
///
/// `0 memories` is said rather than left off: a persona with none reads as one nobody has
/// taught anything, and a row that silently omits the count reads as one charter did not look
/// at. They are different facts.
fn note_for(held: usize, is_default: bool) -> String {
    let memories = format!("{held} {}", if held == 1 { "memory" } else { "memories" });
    if is_default {
        format!("default · {memories}")
    } else {
        memories
    }
}

/// The Personas panel's row key for the shared store: `_shared`, which no persona can be
/// called (`personas::valid_name`), so it never collides with a persona's row.
pub(crate) const SHARED_ROW: &str = purlis_core::personas::SHARED;

/// **The "shared" row at the foot of the Personas panel** (ADR 0065 Q6): `shared · N memories`,
/// opening the shared store's own list (`memory.shared`, [`shared_memory_view`]).
///
/// `_shared` is not a persona, so this is a row and never a card, and it is not in
/// `Panels::personas` — the list the palette's persona rows are made from. The count is
/// `memory_count`'s `read_dir`, as a persona row's is. A plane with no persona and nothing
/// shared has no row, so its panel still says it has no personas.
fn shared_row(held: usize, personas: &[String]) -> Option<panel::Row> {
    if personas.is_empty() && held == 0 {
        return None;
    }
    Some(panel::Row {
        key: SHARED_ROW.to_owned(),
        text: "shared".to_owned(),
        note: Some(format!(
            "{held} {}",
            if held == 1 { "memory" } else { "memories" }
        )),
        mark: panel::Mark::Note,
        tone: panel::Tone::Plain,
        detail: None,
        runs: Some("memory.shared".to_owned()),
        actions: Vec::new(),
    })
}

/// **The focused workspace's Memory section, directly under Todos** (ADR 0065 Q5): its journal,
/// newest first, in the rows a persona's tab lists its memories in ([`memory_rows_of`]).
///
/// Order 15, between Todos (10) and Personas (20). Read on every workspace focus and every
/// reread, which is the trigger the Todos panel refreshes on (Q10). A journal charter will not
/// read is said, never drawn as an empty list — `todos`' rule for the same question.
fn memory_panel(
    workspace: &str,
    read: Result<Vec<purlis_core::workspaces::Entry>, String>,
) -> panel::Panel {
    let mut blocks = Vec::new();
    let mut entries = match read {
        Ok(entries) => entries,
        Err(why) => {
            blocks.push(panel::Block::Note {
                text: why,
                tone: panel::Tone::Trouble,
            });
            Vec::new()
        }
    };
    // The journal's filenames begin with their stamp, so the store's order is oldest first.
    entries.reverse();
    blocks.push(panel::Block::List {
        rows: memory_rows_of(
            &crate::memories::MemoryScope::Workspace {
                name: workspace.to_owned(),
            },
            &entries,
        ),
        empty: panel::Empty {
            headline: "Nothing remembered yet".into(),
            body: Some(format!(
                "A chat records one with the memory_add tool, or `purlis workspace remember -w \
                 {workspace}`."
            )),
            // The `+` on the list's heading, drawn again where the list is empty (#1156).
            offer: Some(format!("memory.new:workspace/{workspace}")),
        },
    });
    panel::Panel {
        id: "memory".into(),
        title: "Memory".into(),
        order: 15,
        mark: panel::Mark::Note,
        blocks,
        from: panel::By::Charter,
        about: None,
    }
}

/// **The shared store's own list** (ADR 0065 Q6): the view the Personas panel's "shared" row
/// opens, in the vocabulary a persona's tab answers in — what it is, how many, and the
/// memories as rows opening `shared/<slug>` tabs. A plane with no shared store has an empty one.
pub(crate) fn shared_memory_view(root: &Path) -> Result<Vec<panel::Block>, String> {
    let store = Plane::open(root)
        .persona(purlis_core::personas::SHARED)
        .map_err(|why| why.to_string())?;
    let mut blocks = vec![panel::Block::Note {
        text: "What every persona on this plane reads, whoever is asked.".into(),
        tone: panel::Tone::Default,
    }];
    match store.memories() {
        Err(why) => blocks.push(panel::Block::Note {
            text: why.to_string(),
            tone: panel::Tone::Trouble,
        }),
        Ok(entries) => {
            let held = entries.len();
            blocks.push(panel::Block::Note {
                text: format!(
                    "It holds {held} {}.",
                    if held == 1 { "memory" } else { "memories" }
                ),
                tone: panel::Tone::Plain,
            });
            blocks.push(panel::Block::List {
                rows: memory_rows_of(&crate::memories::MemoryScope::Shared, &entries),
                empty: panel::Empty {
                    headline: "Nothing shared yet".into(),
                    body: Some(
                        "A chat records one with the persona_remember tool and shared, or \
                         `purlis persona remember <persona> --shared`."
                            .into(),
                    ),
                    offer: Some("memory.new:shared".into()),
                },
            });
        }
    }
    Ok(blocks)
}

/// One persona's memories, as rows of the same vocabulary a panel is drawn from.
///
/// **Rows, and that is the point rather than a convenience.** The window's list primitive
/// shortens a row, opens its card, bounds the count, offers more and grows a search once there
/// is more than a page of them — and it does all of that for these without knowing what a
/// memory is, because they arrive as rows. They are read when the persona's view is opened
/// ([`persona_view`]) and never on a workspace focus: `workspace_panels` carries the *count*,
/// which is a `read_dir`, and this reads every memory file.
fn memory_rows(root: &Path, persona: &str) -> Result<Vec<panel::Row>, String> {
    Ok(memory_rows_of(
        &crate::memories::MemoryScope::Persona {
            name: persona.to_owned(),
        },
        &purlis_core::personas::memories(root, persona)?,
    ))
}

/// **Every memory list's rows, whichever store** — a persona's tab, a workspace's Memory
/// section, the shared list: one function, so the three cannot drift apart in style or verb.
fn memory_rows_of(
    scope: &crate::memories::MemoryScope,
    entries: &[purlis_core::workspaces::Entry],
) -> Vec<panel::Row> {
    entries
        .iter()
        .map(|memory| panel::Row {
            key: memory.slug.clone(),
            text: memory.title.clone(),
            note: (!memory.stamp.is_empty()).then(|| memory.stamp.clone()),
            mark: panel::Mark::Note,
            tone: panel::Tone::Plain,
            // The whole of it, which is what the operator asked for: *"user will be able to
            // read all memories from ui"*. A memory's body is the durable fact; the title
            // is the sentence it is filed under. **A row that runs opens no card** (SI-9b):
            // the body is here for the list's search and its snippet, and the memory's tab is
            // where it is read.
            detail: Some(panel::Detail::Text(if memory.body.trim().is_empty() {
                memory.title.clone()
            } else {
                memory.body.clone()
            })),
            // **Its own tab** (SI-9b, ADR 0065): the catalogue row named for the store and the
            // slug, the name `memories::view_key` gives every memory's tab.
            // Only for a slug the core acts on (SI-9d): any other opens a tab every operation
            // refuses, and one of them is the key a new memory's tab is (`memories::DRAFT`).
            runs: purlis_core::memstore::slug_ok(&memory.slug).then(|| {
                format!(
                    "memory.open:{}",
                    crate::memories::view_key(scope, &memory.slug)
                )
            }),
            actions: Vec::new(),
        })
        .collect()
}

/// **The persona view: charter's own view, in the vocabulary a stranger's view answers in.**
///
/// A tab can hold a view (ADR 0043, as amended), and this is the first built-in one —
/// what the persona card was, as a sheet over the centre, until the operator ruled on
/// 2026-09-23 that it is a tab. It is produced HERE, in Rust, as `purlis_core::panel` blocks,
/// and the window draws it with exactly the code that draws persona statistics' answer
/// (`app/src/Views.tsx`). That is the test the operator set — *"100% pluggable"*, with the
/// personas as a pure example of a plugin: nothing the window does for this view is something
/// an extension's view cannot also have done for it, because the window cannot tell them apart.
///
/// What it holds, in order: the role, what the definition says (a facts block — label and
/// value, the two columns the card used to draw), how many memories there are, and the
/// memories themselves as a list — searched and paged by the list primitive, each row opening
/// the memory's own tab (SI-9b, ADR 0065).
///
/// `None` is a persona the plane does not have (any more): the window draws that as a view
/// whose source has gone, not as a failure. A definition charter will not read is a trouble
/// note, and the memories are still drawn under it.
///
/// `executor` asks the extensions' lints its Skills line counts, as the studio does (#3940):
/// `None` counts purlis's own alone. `state` is the plane's state directory: the vault
/// registry's local half is there. `waiting`
/// is the files purlis's own proposed changes wait on, which its Skills line counts no more.
pub(crate) fn persona_view(
    executor: Option<&purlis_core::executor::Executor>,
    root: &Path,
    state: &Path,
    waiting: &[String],
    name: &str,
) -> Result<Option<Vec<panel::Block>>, String> {
    if !purlis_core::personas::valid_name(name) {
        return Err(format!("{name:?} is not a persona name purlis would read"));
    }
    let on_plane = Plane::open(root)
        .personas()
        .map_err(|why| why.to_string())?;
    if !on_plane.iter().any(|one| one == name) {
        return Ok(None);
    }
    let note = |text: String| panel::Block::Note {
        text,
        tone: panel::Tone::Plain,
    };
    let mut blocks = Vec::new();
    match purlis_core::personas::details(root, state, name) {
        // charter's own sentence, which names the fix. Drawn rather than swallowed: a view that
        // came up empty reads as a persona with nothing in it.
        Err(why) => blocks.push(panel::Block::Note {
            text: why,
            tone: panel::Tone::Trouble,
        }),
        Ok(shown) => {
            if let Some(role) = shown.role.filter(|role| !role.trim().is_empty()) {
                blocks.push(panel::Block::Note {
                    text: role,
                    tone: panel::Tone::Default,
                });
            }
            let fact = |label: &str, value: String| panel::Fact {
                label: label.to_owned(),
                value,
            };
            let mut facts = vec![
                fact(
                    "Dispatch to it for",
                    match shown.delegate_when {
                        Some(when) if !when.trim().is_empty() => when,
                        // `delegate-when` is what makes a persona findable — it becomes the
                        // description whoever is routing reads — so a definition without one is
                        // worth saying.
                        _ => "nothing declared, so nothing routes here by itself".to_owned(),
                    },
                ),
                fact(
                    "Tools",
                    if shown.tools.is_empty() {
                        "none auto-approved".to_owned()
                    } else {
                        shown.tools.join(", ")
                    },
                ),
                // **The vault's NAME, and never a thing inside it** — see `vault_line`.
                fact("Vault", vault_line(shown.vault)),
            ];
            // The profile its chats start on (#1445): what its definition names, held to what
            // the project offers. Set from this view's heading. The read that shows, which
            // asks git nothing: this is drawn on every read of a persona.
            facts.push(fact(
                "Profile",
                purlis_core::personaprofile::line(
                    &purlis_core::personaprofile::named_by(root, name),
                    &purlis_core::personaprofile::offers_shown(root),
                ),
            ));
            if shown.lineage.len() > 1 {
                facts.push(fact("Inherits", shown.lineage.join(" → ")));
            }
            facts.push(fact("Defined in", shown.file));
            blocks.push(panel::Block::Facts(facts));
        }
    }
    // Its skills (SK-5, #2768), behind the Skill studio's flag: a count of what it brings into
    // every workspace, which opens the studio on it, and what needs the person (#3695).
    if purlis_core::skills::studio_on_here() {
        let needing = crate::skillstudio::needing_here(executor, root, waiting, None, Some(name));
        blocks.extend(crate::personaskills::blocks(root, name, needing));
    }
    match memory_rows(root, name) {
        Err(why) => blocks.push(panel::Block::Note {
            text: why,
            tone: panel::Tone::Trouble,
        }),
        Ok(rows) => {
            // Said rather than left to the list's length: `0 memories` is a persona nobody has
            // taught anything, and that is a fact about it (`note_for`'s reason).
            let held = rows.len();
            blocks.push(note(format!(
                "It remembers {held} {}.",
                if held == 1 { "thing" } else { "things" }
            )));
            blocks.push(panel::Block::List {
                rows,
                empty: panel::Empty {
                    headline: "Nothing remembered yet".into(),
                    body: Some(format!(
                        "A chat as {name} records one with the persona_remember tool, or \
                         `purlis persona remember {name}`."
                    )),
                    offer: Some(format!("memory.new:persona/{name}")),
                },
            });
        }
    }
    Ok(Some(blocks))
}

/// The panel that needs git. Call it off the thread that draws, for one project's workspace.
pub(crate) fn repo_states(root: &Path, workspace: &str) -> Result<RepoStates, String> {
    let binary = crate::charter_binary();
    // The pool this workspace's chats run on, where it runs them on one this machine keeps
    // (#2046): read here, so a test of what the panel draws reads no machine store.
    let config = purlis_core::machine::config_root();
    let pool = config
        .as_ref()
        .and_then(|config| purlis_core::pools::runs_on(config, root, Some(workspace)).ok())
        .flatten();
    let mut states = states_of(root, workspace, binary.as_deref())?;
    // Every pool this machine keeps: a pool it has left still has what came back from it (#4590).
    let left: Vec<String> = config
        .and_then(|config| purlis_core::runners::pool_names(&config).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|kept| Some(kept) != pool.as_ref())
        .collect();
    on_the_pools_it_left(&mut states, root, workspace, &left);
    from_pools_forgotten(&mut states, root, workspace);
    if let Some(pool) = pool {
        on_its_runner(&mut states, root, workspace, &pool);
    }
    Ok(states)
}

/// **The repo heads of `workspace`, as Changes reads them** (M1, R-299; D15.1, C74): its clones
/// through [`clone_states`], each as the Repos view's [`RepoHead`]: git and the CI cache, never a
/// forge refresh nor the pools' and runners' reads. It runs git, so only the project's sweeper asks
/// it, on its own thread and only while a window holds the Repos view open (M5's rule). A clone it
/// could not read, or one on no branch, has no head; `None` where the workspace's clones could not
/// be listed at all.
///
/// [`RepoHead`]: purlis_core::reposmodel::RepoHead
pub(crate) fn repo_heads(
    root: &Path,
    workspace: &str,
) -> Option<std::collections::BTreeMap<String, purlis_core::reposmodel::RepoHead>> {
    heads_of(root, workspace, clone_states(root, workspace))
}

/// What a repo head says of a branch whose name, made one plain line, is nothing (D28.14).
pub(crate) const UNNAMED_BRANCH: &str = "(unnamed branch)";

/// [`repo_heads`] from `states`, as read.
pub(crate) fn heads_of(
    root: &Path,
    workspace: &str,
    states: Result<RepoStates, String>,
) -> Option<std::collections::BTreeMap<String, purlis_core::reposmodel::RepoHead>> {
    use purlis_core::reposmodel::{Checks, ForgeState, RepoHead};
    let states = match states {
        Ok(states) => states,
        Err(why) => {
            tracing::warn!("purlis: the repo heads of '{workspace}' could not be read ({why})");
            return None;
        }
    };
    let heads = states
        .repos
        .into_iter()
        .filter(|state| state.unreadable.is_none())
        .filter_map(|state| {
            let branch = state.branch?;
            let clone = purlis_core::repofolder::folder(root, workspace, &state.name).ok();
            // Said off its default only where that is known: a branch purlis cannot place is
            // never said to be off it.
            let on_default = clone
                .and_then(|clone| purlis_core::reposave::default_branch(root, &state.name, &clone))
                .is_none_or(|default| default == branch);
            let head = RepoHead {
                // Git's text, which anyone could have written: one plain line (D28.14).
                // Never dropped: a name only of what draws as nothing is said as unnamed.
                branch: purlis_core::reposmodel::one_line(&branch)
                    .unwrap_or_else(|| UNNAMED_BRANCH.to_owned()),
                on_default,
                ahead: state.ahead,
                behind: state.behind,
                checks: Checks::of_ci(state.ci.as_deref()),
                uncommitted: state.tracked.saturating_add(state.untracked),
                // The forge's own state is C3's (design §4.3): until then it reads as not asked.
                forge: ForgeState::NotAskedYet,
                facts: Vec::new(),
            };
            Some((state.name, head))
        })
        .collect();
    Some(heads)
}

fn runner_branches(
    pool: &str,
    branches: Vec<purlis_core::codelink::OnARunner>,
) -> impl Iterator<Item = RunnerBranch> {
    let pool = pool.to_owned();
    branches.into_iter().map(move |branch| RunnerBranch {
        pool: pool.clone(),
        branch: branch.branch,
        ahead: branch.ahead,
        forgotten: None,
    })
}

/// What each clone of `workspace` in `states` kept from pools forgotten since (#9793): listed
/// apart from what a pool kept here has, with the pool it came from.
fn from_pools_forgotten(states: &mut RepoStates, root: &Path, workspace: &str) {
    for row in &mut states.repos {
        let Ok(clone) = purlis_core::repofolder::folder(root, workspace, &row.name) else {
            continue;
        };
        let kept = purlis_core::codelink::left_by_pools_forgotten(&clone);
        row.on_a_runner
            .extend(kept.into_iter().map(|one| RunnerBranch {
                pool: one.pool,
                branch: one.on.branch,
                ahead: one.on.ahead,
                forgotten: Some(one.forget),
            }));
    }
}

/// What came back of each clone of `workspace` in `states` from `pools`, which it no longer runs
/// on (#4590): a move of the setting leaves those branches where Changes shows them.
fn on_the_pools_it_left(states: &mut RepoStates, root: &Path, workspace: &str, pools: &[String]) {
    for row in &mut states.repos {
        let Ok(clone) = purlis_core::repofolder::folder(root, workspace, &row.name) else {
            continue;
        };
        for pool in pools {
            let left = purlis_core::codelink::on_a_pool_left(&clone, pool);
            row.on_a_runner.extend(runner_branches(pool, left));
        }
    }
}

/// What the runner of `pool` has of each clone of `workspace` in `states`, as fetched (#2046).
fn on_its_runner(states: &mut RepoStates, root: &Path, workspace: &str, pool: &str) {
    for row in &mut states.repos {
        let Ok(clone) = purlis_core::repofolder::folder(root, workspace, &row.name) else {
            continue;
        };
        let on_it = purlis_core::codelink::on_a_runner(&clone, pool);
        row.on_a_runner.extend(runner_branches(pool, on_it));
        row.left_out_of_send = left_out_of_send(&clone);
    }
}

/// [`repo_states`] with the `charter` binary said out loud rather than discovered.
///
/// Split so the refresh trigger below is a test's to drive: `charter_binary` looks beside the
/// running executable, and a test that may not touch the environment cannot point it anywhere
/// (`std::env::set_var` is `unsafe`, and this workspace forbids that).
pub(crate) fn states_of(
    root: &Path,
    workspace: &str,
    binary: Option<&Path>,
) -> Result<RepoStates, String> {
    // Read FIRST, then decide whether to refresh: this listing draws what the cache holds now,
    // and the refresh is for the next one. Python's render path does the two in this order for
    // the same reason (`glstate.read_for`, then `glstate.maybe_spawn`).
    let states = clone_states(root, workspace)?;
    refresh_if_it_is_due(root, workspace, binary);
    Ok(states)
}

/// **Each clone's git state and its branch's CI cell, and nothing more** (M1, R-299): what
/// [`states_of`] reads, without the forge refresh a person's look may start. The Repos view's
/// repo heads read it on every round the view is open, so it never starts one.
pub(crate) fn clone_states(root: &Path, workspace: &str) -> Result<RepoStates, String> {
    let found = repos::clones(root, workspace).map_err(|why| why.to_string())?;
    // Read once for the whole listing, so every row ages against the same instant and a
    // refusal is reported once rather than on every row.
    let (cache, cache_refused) = match cistate::read(root) {
        Ok(cache) => (Some(cache), None),
        Err(why) => (None, Some(why.to_string())),
    };
    Ok(RepoStates {
        workspace: workspace.to_string(),
        repos: found
            .repos
            .iter()
            .map(|repo| one(repo, cache.as_ref()))
            .collect(),
        cache_refused,
    })
}

/// Kick off a background forge refresh for this workspace, if the policy says one is due —
/// charter-app#69.
///
/// **This is the trigger, and it is a user action rather than a timer.** Focusing a workspace
/// is what runs this panel, and no daemon runs anywhere in charter-app: an app nobody touches
/// makes no forge call, ever. `purlis_core::glstate` holds the decision — the refresh window,
/// the cooldown, the stuck window, and the lock that names the refresh in flight — so that two
/// panels in quick succession are one refresh and a wedged one is not replaced every two
/// minutes, each replacement holding the forge credential.
///
/// It **spawns**, never waits: the spec's budget for a workspace switch is 100 ms, and the
/// slow thing in this command is already the one `git status` per clone above.
///
/// Silent where a refusal is routine — cooling down, already running, nothing stale — and out
/// loud where it is not, because a CI column that never fills over a `charter` binary that
/// went missing would otherwise look exactly like one nobody has refreshed.
fn refresh_if_it_is_due(root: &Path, workspace: &str, binary: Option<&Path>) {
    use purlis_core::glstate::Refreshing;

    // With a purlis sign-in, the refresh runs here, as the person in the window, so it uses
    // that sign-in and needs no `gh` or `glab`: a `purlis gl-refresh` child never holds one
    // (#1816).
    let here = purlis_core::forge::signin::holds_a_sign_in();
    if !here && binary.is_none() {
        // Already said once, at startup, by the launch that could not find it. Saying it again
        // on every workspace focus would be the same sentence fifty times an hour.
        return;
    }
    // The same list the refresher itself walks, and the same one the panel draws.
    let Ok(targets) = purlis_core::glrefresh::trees(root, workspace) else {
        return;
    };
    let refreshing = match binary {
        Some(binary) if !here => {
            purlis_core::glstate::maybe_spawn(root, workspace, &targets.trees, binary)
        }
        _ => purlis_core::glstate::maybe_refresh_here(
            root,
            &targets.trees,
            purlis_core::forge::Caller::window().background(),
        ),
    };
    match refreshing {
        // Cooling down, one already in flight, nothing stale, or the operator's own brake:
        // every one of these is the policy working, and none of them is news.
        Refreshing::Started { .. } | Refreshing::Declined(_) => {}
        Refreshing::NotStarted { why } => {
            tracing::warn!("purlis: a forge refresh for '{workspace}' would not start ({why})");
        }
    }
}

/// One row: what git said, and then what the cache says about the branch git named.
fn one(repo: &repos::Repo, cache: Option<&cistate::Cache>) -> RepoState {
    let mut row = RepoState {
        name: repo.name.clone(),
        ..RepoState::default()
    };
    let state = match repos::state_of(&repo.path) {
        Ok(state) => state,
        Err(why) => {
            row.unreadable = Some(why.to_string());
            // The cache is keyed by branch, and charter does not know which branch this is.
            row.not_fetched = Some(
                "purlis could not read the checkout, so it cannot say which branch to ask \
                 about"
                    .into(),
            );
            return row;
        }
    };
    let branch = match &state.head {
        Head::Branch(name) => {
            row.branch = Some(name.clone());
            Some(name.clone())
        }
        Head::Unborn(name) => {
            row.branch = Some(name.clone());
            row.unborn = true;
            Some(name.clone())
        }
        Head::Detached(at) => {
            row.detached = Some(at.clone());
            None
        }
    };
    row.upstream = state.upstream;
    row.ahead = state.ahead;
    row.behind = state.behind;
    row.tracked = state.tracked;
    row.untracked = state.untracked;

    let Some(branch) = branch else {
        row.not_fetched =
            Some("this checkout is on no branch, and forge state is recorded per branch".into());
        return row;
    };
    // A cache charter refused is reported once for the listing; leaving the row's own reason
    // empty is what keeps the window from saying the same sentence on every line.
    let Some(cache) = cache else {
        return row;
    };
    match cache.about(&repo.path, &branch) {
        Reading::Fetched {
            state,
            change,
            sigil,
            seconds_ago,
            ..
        } => {
            row.ci = state;
            row.change = u32::try_from(change.unwrap_or(0)).ok().filter(|n| *n > 0);
            row.sigil = sigil.map(String::from);
            row.fetched_seconds_ago = Some(u32::try_from(seconds_ago).unwrap_or(u32::MAX));
        }
        Reading::NotFetched(why) => row.not_fetched = Some(why),
    }
    row
}

#[cfg(all(test, unix))]
mod tests;
