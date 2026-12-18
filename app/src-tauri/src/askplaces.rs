// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What "Ask <persona>…" is told of the places its task could work** (#9733, #3912, #9727), in
//! one answer: whether the persona works on a branch of its own by default; of the asking
//! chat's folder and of each other workspace, which repos a branch can be cut from and where a
//! chat there runs; and the pools this machine keeps. The window reads no folder and guesses
//! none of it, so what the dialog offers is what the core would do
//! ([`purlis_core::dispatchplace`], [`purlis_core::pools::chat_place`]), and a place that would
//! be refused is off with the core's sentence before anything is asked.

use std::path::Path;

use purlis_core::dispatchplace::{self, BranchThere};

use crate::handoff::Wanted;
use crate::planes::{Held, PlaneId, Planes};
use crate::poolsetuptab::PoolInPicker;

/// Why a chat at the project's root is offered no pool.
const ROOT_RUNS_HERE: &str =
    "A chat at the project's root runs on this machine, so it can't run on a pool.";

/// Whether a branch of its own can be cut somewhere, and from which repo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskBranch {
    /// The repos a branch can be cut from, by their clones' names: with two or more, the
    /// person says which.
    pub repos: Vec<String>,
    /// The repo the asking chat itself works in, whose branch is cut from where it stands.
    pub stands_in: Option<String>,
    /// Why no branch can be cut there, in the window's words.
    pub refused: Option<String>,
}

impl From<BranchThere> for AskBranch {
    fn from(there: BranchThere) -> Self {
        Self {
            repos: there.repos,
            stands_in: there.stands_in,
            refused: there.refused.map(|refused| refused.in_window()),
        }
    }
}

/// One place a task could work: the asking chat's folder, or another workspace.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskPlace {
    /// The workspace, or `null` for a chat at the project's root.
    pub workspace: Option<String>,
    /// Why no chat can start there, in the window's words.
    pub refused: Option<String>,
    /// A branch of its own there.
    pub branch: AskBranch,
    /// The pool a chat there runs on where nothing else is picked, or `null` for this machine.
    pub pool: Option<String>,
    /// Why none can start there as things are set: the pool named is gone, or can't start one.
    pub pool_refused: Option<String>,
    /// Why no pool is offered there.
    pub no_pool: Option<String>,
}

/// What the "Ask <persona>…" dialog is told of where its task could work.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskPlaces {
    /// Whether the persona works on a branch of its own unless the person chooses otherwise
    /// (`dispatch-isolation: worktree`).
    pub isolates: bool,
    /// The asking chat's folder.
    pub here: AskPlace,
    /// Every other workspace of the project, by name.
    pub workspaces: Vec<AskPlace>,
    /// The pools this machine keeps, as Start chat offers them.
    pub pools: Vec<PoolInPicker>,
    /// The pool the asking chat itself runs on: its files there are not the files here.
    pub asker_on: Option<String>,
}

/// [`AskPlaces`] for `persona`, asked from chat `session`'s tab.
pub(crate) fn places(held: &Held, session: u32, persona: &str) -> Result<AskPlaces, String> {
    let root = held.root();
    let asking = held
        .chats()
        .recorded_chat(session)
        .ok_or_else(|| format!("chat {session} is not one this app has open"))?;
    let cwd = asking.cwd.as_deref();
    let config = held.chats().pools_in();
    // Unread, none is offered; a workspace that names one still says why it can't start there.
    let pools = config.as_deref().map(pools_kept).unwrap_or_default();
    let place = |workspace: Option<String>, refused, branch: BranchThere| {
        let (pool, pool_refused) =
            runs_by_default(config.as_deref(), root, workspace.as_deref(), &pools);
        AskPlace {
            no_pool: workspace.is_none().then(|| ROOT_RUNS_HERE.to_owned()),
            workspace,
            refused,
            branch: branch.into(),
            pool,
            pool_refused,
        }
    };
    let own = cwd.and_then(|cwd| crate::handoff::workspace_of(root, cwd));
    let workspaces = purlis_core::workspaces::Plane::open(root)
        .workspaces()
        .map_err(|why| format!("purlis could not read this project's workspaces: {why}"))?
        .into_iter()
        .filter(|ws| own.as_deref() != Some(ws.as_str()))
        .map(|ws| {
            let refused = dispatchplace::workspace_folder(root, &ws)
                .err()
                .map(|refused| refused.in_window());
            let branch = dispatchplace::branch_there(root, &ws, cwd);
            place(Some(ws), refused, branch)
        })
        .collect();
    Ok(AskPlaces {
        isolates: dispatchplace::isolates(root, persona),
        here: place(own, None, dispatchplace::branch_here(root, cwd)),
        workspaces,
        pools,
        asker_on: held.chats().pool_of(session),
    })
}

/// The pools `config` keeps, as a picker offers them. None runs on a platform with no pools.
fn pools_kept(config: &Path) -> Vec<PoolInPicker> {
    #[cfg(unix)]
    {
        crate::poolsetuptab::pools_in_the_picker(config).unwrap_or_default()
    }
    #[cfg(not(unix))]
    {
        let _ = config;
        Vec::new()
    }
}

/// Where a chat of `workspace` runs as things are set, and why none can start there, where none
/// can: the start's own answer ([`purlis_core::pools::chat_place`]), read ahead of it.
fn runs_by_default(
    config: Option<&Path>,
    root: &Path,
    workspace: Option<&str>,
    pools: &[PoolInPicker],
) -> (Option<String>, Option<String>) {
    let (Some(config), Some(workspace)) = (config, workspace) else {
        return (None, None);
    };
    #[cfg(unix)]
    {
        let pool = purlis_core::machine::read(config)
            .store
            .chat_place(root, workspace, None)
            .pool;
        let refused = purlis_core::pools::chat_place(config, root, Some(workspace), None)
            .err()
            .or_else(|| {
                pools
                    .iter()
                    .find(|one| Some(&one.pool) == pool.as_ref() && !one.offered)
                    .and_then(|one| one.said.clone())
            });
        (pool, refused)
    }
    #[cfg(not(unix))]
    {
        let _ = (config, root, workspace, pools);
        (None, None)
    }
}

/// **Whether a task can run where the person picked** (#9727): a pool this machine doesn't
/// keep, or any pool for a task at the project's root, starts nothing, and is said before a
/// branch is cut for it. A place that is refused itself is left for the dispatch to say.
pub(crate) fn can_run_there(held: &Held, wanted: &Wanted) -> Result<(), String> {
    use purlis_core::machine::StartChoice;
    let Some(StartChoice::Pool(pool)) = &wanted.runs_on else {
        return Ok(());
    };
    let Some(config) = held.chats().pools_in() else {
        return Err(format!(
            "Pool {pool} isn't one this machine keeps, so nothing was started. Choose another \
             place for the task to run."
        ));
    };
    let Ok(would) = crate::handoff::would_start(held, wanted) else {
        return Ok(());
    };
    #[cfg(unix)]
    {
        purlis_core::pools::chat_place(
            &config,
            held.root(),
            would.workspace.as_deref(),
            wanted.runs_on.as_ref(),
        )
        .map(|_| ())
    }
    #[cfg(not(unix))]
    {
        let _ = (config, would);
        Err(format!(
            "No pool runs on this system, so the task can't run on pool {pool}. Nothing was started."
        ))
    }
}

/// **Whether a task left on its place's default runs where the dialog said** (#9727). The dialog
/// reads the default as it opens, and the person may change a workspace's setting while it is
/// up: the task would then run on a pool its button never named. `shown` is the pool the dialog
/// said, none for this machine. A pick of the person's own follows no default, and a place that
/// is refused itself is left for the dispatch to say.
pub(crate) fn default_as_shown(
    held: &Held,
    wanted: &Wanted,
    shown: Option<&str>,
) -> Result<(), String> {
    if wanted.runs_on.is_some() {
        return Ok(());
    }
    let Ok(would) = crate::handoff::would_start(held, wanted) else {
        return Ok(());
    };
    let config = held.chats().pools_in();
    let (now, _) = runs_by_default(
        config.as_deref(),
        held.root(),
        would.workspace.as_deref(),
        &[],
    );
    if now.as_deref() == shown {
        return Ok(());
    }
    let place = |pool: Option<&str>| {
        pool.map_or_else(
            || "this machine".to_owned(),
            |pool| format!("pool {}", purlis_core::shown::short(pool)),
        )
    };
    Err(format!(
        "Where this task would run has changed while you were writing: it is {} now, and it was \
         {}. Nothing was started. Check where it runs, then ask again.",
        place(now.as_deref()),
        place(shown),
    ))
}

/// What **Ask <persona>…** from chat `session`'s tab is told of where the task could work and
/// where it would run: whether `persona` works on a branch of its own by default, which repos a
/// branch can be cut from in each workspace, and which pools it can run on. It starts nothing
/// and changes nothing.
///
/// Off the window's thread: it reads the persona's definition and the workspaces' folders.
#[tauri::command]
#[specta::specta]
pub(crate) async fn ask_places(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    persona: String,
) -> Result<AskPlaces, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "ask_places",
        "reading where the task could work",
        move || places(&held, session, &persona),
    )
    .await
}
