// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's model, assembled** (V2.4, design §7.1, §7.3): `repos_model(plane)`
//! answers the whole model, as known, from what the project's sweeper has heard. The types and
//! `state()` are core's ([`purlis_core::reposmodel`]); the assembly is the app's (C35).
//!
//! No file here sleeps or reads the real clock (R-606).

use purlis_core::reposmodel::{
    self, CloneState, Facts, FirstReadings, FolderRow, MergeWatchState, ReadState, Reading,
    RepoFolders, ReposModel, RowKind, RowWords, Size, WorkspaceRepos,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use purlis_core::sweep::sweeper::{Listing, Seen};
use purlis_core::sweep::{Folder, ListedFolder};

use crate::planes::{PlaneId, Planes};
use crate::reposevents::Viewers;

/// **The model, assembled from what the sweeper has seen** (design §7.1): each workspace it
/// reads, each repo its listing names, and a row per listed folder in its state. Nothing here
/// asks git or reads a file: what has not been heard is not known.
///
/// - **A workspace not listed yet** is `Reading { done: 0, of: 0 }` with no rows: nothing is
///   known of its folders until git has listed them on the sweeper's thread.
/// - **A listed folder whose first reading has not ended** is [`FolderState::NotRead`], and
///   is in no count, and leaves every size total unknown until it is read (C94, D28.20).
/// - **Sizes are the measure worker's** (D2, [`Measured`], [`of_held`]): a gone folder is
///   `NoFolder`, one it has not measured `NotMeasured`. The totals' `can_go_build_outputs`
///   leaves out each folder a chat is mid-turn in.
/// - **Disks are the measure worker's too** (D3, R-255): one `Disk` per filesystem holding
///   folders, and each workspace's notices for the disks under pressure that hold its folders.
/// - **Phase 1 fills no more** (design §13 V2): `RepoHead` and Removed are their empty values
///   until phase 2's F3 and C3. C2's merge watch reads, but nothing hands what it heard to the
///   model before C3.1, so `merge_watch` is `NotYet` (D28.11), never a time it was not read at.
///   `generation` is the last event's, which [`answer`] sets.
///
/// [`FolderState::NotRead`]: purlis_core::reposmodel::FolderState::NotRead
#[cfg(test)]
pub(crate) fn assembled(seen: Option<&Seen>) -> ReposModel {
    assembled_with(seen, &Measured::default())
}

/// **`held`'s model, as known**: what its sweeper has seen, with the sizes its measure worker
/// knows and who is mid-turn ([`Measured`]). What `repos_model` answers and each
/// Repos view event carries.
pub(crate) fn of_held(held: &crate::planes::Held) -> ReposModel {
    let measured = Measured {
        sizes: held.measure_sizes(),
        mid_turn: held.mid_turn_folders(),
        disks: held.measure_disks(),
    };
    assembled_with(held.sweeper_seen().as_ref(), &measured)
}

/// **What the measure worker knows**, beside what the sweeper has seen (D2).
#[derive(Debug, Clone, Default)]
pub(crate) struct Measured {
    /// Each folder's size, as measured.
    pub(crate) sizes: BTreeMap<Folder, Size>,
    /// The folders a chat is mid-turn in.
    pub(crate) mid_turn: MidTurn,
    /// The disks holding the project's folders, and each workspace's disk notices (D3).
    pub(crate) disks: purlis_core::measure::disks::Seen,
}

/// **Where chats are mid-turn**: in these branch folders, or, for a chat in its turn in none of
/// them (at a clone, the workspace or the plane root), possibly in any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MidTurn {
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) everywhere: bool,
}

impl Measured {
    /// Whether a chat may be mid-turn in `row`'s folder: one works at it or below it, or one in
    /// its turn is somewhere that could be any folder.
    fn mid_turn_in(&self, row: &FolderRow) -> bool {
        self.mid_turn.everywhere
            || row.path.as_deref().is_some_and(|path| {
                self.mid_turn
                    .folders
                    .iter()
                    .any(|at| at.starts_with(Path::new(path)))
            })
    }
}

/// **[`assembled`], with the sizes the measure worker knows** and who is mid-turn.
pub(crate) fn assembled_with(seen: Option<&Seen>, measured: &Measured) -> ReposModel {
    let workspaces = seen.map_or_else(Vec::new, |seen| {
        seen.workspaces
            .iter()
            .map(|ws| workspace(seen, ws, measured))
            .collect()
    });
    ReposModel {
        workspaces,
        disks: measured.disks.disks.clone(),
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: purlis_core::sweep::view_is_mounted(),
    }
}

/// One workspace, as its last listing and the answers heard since say.
fn workspace(seen: &Seen, ws: &str, measured: &Measured) -> WorkspaceRepos {
    let (read, repos) = match seen.listings.get(ws) {
        None => (ReadState::Reading { done: 0, of: 0 }, Vec::new()),
        Some(listing) => {
            let mut first = FirstReadings::of(
                listing.folders.iter().map(|listed| listed.folder.clone()),
                listing.at,
            );
            for listed in &listing.folders {
                if let Some(answer) = seen.answers.get(&listed.folder) {
                    first.ended(&listed.folder, answer.at);
                }
            }
            let repos = listing
                .repos
                .iter()
                .map(|repo| repo_folders(seen, listing, repo, measured))
                .collect();
            (first.state(), repos)
        }
    };
    let (counts, totals) = reposmodel::tally(
        repos.iter().flat_map(|repo: &RepoFolders| &repo.folders),
        &|row| measured.mid_turn_in(row),
    );
    WorkspaceRepos {
        workspace: ws.to_owned(),
        read,
        totals,
        counts,
        repos,
        removed: Vec::new(),
        earlier: 0,
        notices: measured.disks.notices.get(ws).cloned().unwrap_or_default(),
    }
}

/// One repo's rows, in the order git listed its folders.
fn repo_folders(seen: &Seen, listing: &Listing, repo: &str, measured: &Measured) -> RepoFolders {
    let folders: Vec<FolderRow> = listing
        .folders
        .iter()
        .filter(|listed| listed.folder.repo == repo)
        .filter_map(|listed| row(seen, listed, measured))
        .collect();
    let (_, subtotal) = reposmodel::tally(&folders, &|row| measured.mid_turn_in(row));
    RepoFolders {
        repo: repo.to_owned(),
        clone: CloneState::Cloned,
        subtotal,
        head: None,
        folders,
    }
}

/// A listed folder's row: its state from what was heard of it, by `state()`. `None` only where
/// it lacks what its kind is keyed by, which a listed folder never does.
fn row(seen: &Seen, listed: &ListedFolder, measured: &Measured) -> Option<FolderRow> {
    let folder = &listed.folder;
    let kind = match listed.branch {
        Some(_) => RowKind::Branch,
        None => RowKind::Detached,
    };
    let id = reposmodel::row_id(
        kind,
        &folder.repo,
        listed.branch.as_deref(),
        Some(&folder.piece),
    )?;
    let facts = Facts {
        reading: seen
            .answers
            .get(folder)
            .map(|answer| Reading::from(answer.answer.clone())),
        gone: listed.gone,
        mark: None,
        needs_you: Vec::new(),
        // The grace, the trash places and failed removals have their movers in phase 3.
        ..Facts::default()
    };
    Some(FolderRow {
        id,
        kind,
        repo: folder.repo.clone(),
        piece: Some(folder.piece.clone()),
        branch: listed.branch.clone(),
        path: Some(listed.path.display().to_string()),
        title: None,
        state: reposmodel::state(&facts),
        reasons: Vec::new(),
        size: if listed.gone {
            Size::NoFolder
        } else {
            measured
                .sizes
                .get(folder)
                .cloned()
                .unwrap_or(Size::NotMeasured)
        },
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
    })
}

/// **The Repos view's model of the project, as known** (R-308, class `Model`). The asking
/// window holds the view open from here on (R-305): it is sent the Repos view's event until it
/// is gone.
#[tauri::command]
#[specta::specta]
pub async fn repos_model(
    planes: tauri::State<'_, Planes>,
    viewers: tauri::State<'_, Viewers>,
    window: tauri::Window,
    plane: PlaneId,
) -> Result<ReposModel, String> {
    let read = asked(&planes, &viewers, window.label(), &plane)?;
    crate::answer("repos_model", READING, read).await
}

/// **The window closed `plane`'s Repos view** (V3, #8135; R-305): it is sent the view's event
/// no longer, until it asks [`repos_model`] again. In memory, under `Viewers`' lock. It does
/// not wait for an ask still out: [`repos_model`] answers off the window's thread and this on
/// it, so a close sent at once could land first. The window sends it once its last ask settled.
#[tauri::command]
#[specta::specta]
pub fn repos_view_closed(
    viewers: tauri::State<'_, Viewers>,
    window: tauri::Window,
    plane: PlaneId,
) {
    viewers.closes(window.label(), &plane);
}

/// What [`repos_model`]'s door says it is doing.
pub(crate) const READING: &str = "reading the branch folders";

/// **What [`repos_model`] reads off the window's thread**, asked by the window labelled
/// `window`, which holds the view open from here on: the model, and the generation of the last
/// event sent, read together.
pub(crate) fn asked(
    planes: &Planes,
    viewers: &Viewers,
    window: &str,
    plane: &PlaneId,
) -> Result<impl FnOnce() -> Result<ReposModel, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    viewers.holds(window, plane);
    Ok(move || {
        let (generation, model) = held.repos_answered(|| of_held(&held));
        Ok(ReposModel {
            generation,
            ..model
        })
    })
}

#[cfg(test)]
pub(crate) mod tests;
