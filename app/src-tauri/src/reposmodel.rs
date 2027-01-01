// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's model, assembled** (V2.4, design §7.1, §7.3): `repos_model(plane)`
//! answers the whole model, as known, from what the project's sweeper has heard. The types and
//! `state()` are core's ([`purlis_core::reposmodel`]); the assembly is the app's (C35).
//!
//! No file here sleeps or reads the real clock (R-606).

use purlis_core::reposmodel::changed::{self, LowDisks};
use purlis_core::reposmodel::lines;
use purlis_core::reposmodel::{
    self, CloneState, ConfirmAction, ConfirmList, Facts, Failures, FirstReadings, FolderRow,
    FolderState, MergeWatchState, Now, Proposal, ReadState, Reading, Reason, RemovedEntry,
    RepoFolders, ReposModel, RowKind, RowWords, Size, Stays, Uses, WorkspaceRepos,
};
use purlis_core::sweep::Limits;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
/// - **After a reopen, the kept readings** (M5, R-078): the sweeper takes in the last launch's
///   listings and answers before its first git, and each such row is in its kept state, marked
///   `stale`, until the open sweep reads it again. A stale answer is no first reading, so `read`
///   stays `Reading { done, of }` behind it.
/// - **`changed` is the StateCache's** (R-281), asked on the sweeper's thread only while a
///   window holds the view open ([`Viewers`]); nothing here asks it.
/// - **Sizes are the measure worker's** (D2, [`Measured`], [`of_held`]): a gone folder is
///   `NoFolder`, one it has not measured `NotMeasured`. The totals' `can_go_build_outputs`
///   leaves out each folder a chat is mid-turn in.
/// - **Disks are the measure worker's too** (D3, R-255): one `Disk` per filesystem holding
///   folders, and each workspace's notices for the disks under pressure that hold its folders.
/// - **Each row's words and Working sub-group are core's** (M1, R-285): made by
///   [`reposmodel::words`] and [`reposmodel::working_kind`] from its state and
///   [`Limits`], at the time on the app's clock ([`Measured::now`]).
/// - **A marked folder is Removing** (#8803, R-033): its open removal mark, as the sweeper last
///   heard it ([`Seen::marks`]), Removing or set aside, in no count and with its bytes out of
///   the totals; once the mark ends `released`, the row reads as it did before. A mark's start
///   and end are heard as its line is written ([`purlis_core::marksmoved`]), never polled.
/// - **A repo's head is Changes'** (M1, R-299): read through `panels::repo_states` on the
///   sweeper's thread while a window holds the view open, as `changed` is; none while it is
///   closed.
/// - **Removed is what the sweeper last heard of it** (F3, R-283): today's lines, by the day it is
///   where the person is, and how many are under Earlier, which [`removed_earlier`] pages. What an
///   entry set aside after its removal holds is in `set_aside_bytes`, and in no count (R-120).
/// - **The forge's state is C3's** (design §13 V2). C2's merge watch reads, but nothing hands what it heard to the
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
    assembled_with(held.sweeper_seen().as_ref(), &measured_of(held))
}

/// **What `held`'s measure worker knows now**, with who is mid-turn and the clock: what a model
/// over any `Seen` of its sweeper is assembled with.
pub(crate) fn measured_of(held: &crate::planes::Held) -> Measured {
    Measured {
        sizes: held.measure_sizes(),
        mid_turn: held.mid_turn_folders(),
        disks: held.measure_disks(),
        limits: held.sweeper_limits().unwrap_or_default(),
        plane: Some(held.root().to_path_buf()),
        now: held.app_clock().and_then(|time| {
            i64::try_from(time.wall())
                .ok()
                .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        }),
    }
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
    /// The time on the app's clock, which the rows' words are said at; with none, or one it
    /// cannot say, the time the sweeper last heard a listing at, never the real clock (R-606).
    pub(crate) now: Option<jiff::Timestamp>,
    /// The limits the project's sweeper was built with, which the rows' words state (R-003).
    pub(crate) limits: Limits,
    /// The project's root, which a row's change is read from (M2, R-611); with none, no row is
    /// in a change.
    pub(crate) plane: Option<PathBuf>,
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
        self.mid_turn.everywhere || self.mid_turn.works_in(row)
    }
}

impl MidTurn {
    /// Whether a chat is known to be mid-turn in `row`'s folder, at it or below it. One that may
    /// be in any folder is not said to be in this one: a clearing keeps only what a chat stands in.
    pub(crate) fn works_in(&self, row: &FolderRow) -> bool {
        row.path.as_deref().is_some_and(|path| {
            self.folders
                .iter()
                .any(|at| at.starts_with(Path::new(path)))
        })
    }
}

/// **[`assembled`], with the sizes the measure worker knows** and who is mid-turn.
pub(crate) fn assembled_with(seen: Option<&Seen>, measured: &Measured) -> ReposModel {
    let workspaces = seen.map_or_else(Vec::new, |seen| {
        // A row is only ever drawn under a listing, so with no clock its time is the latest.
        let at = measured
            .now
            .or_else(|| seen.listings.values().map(|listing| listing.at).max())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        let say = Saying {
            now: Now::here(at),
            limits: measured.limits.clone(),
        };
        seen.workspaces
            .iter()
            .map(|ws| workspace(seen, ws, measured, &say))
            .collect()
    });
    let model = ReposModel {
        // Why purlis only proposes here, and what (F2.2, R-190).
        proposal: seen.and_then(|seen| Proposal::of(&workspaces, seen)),
        workspaces,
        disks: measured.disks.disks.clone(),
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: purlis_core::sweep::view_is_mounted(),
        set_aside_notices: seen.map_or_else(Vec::new, set_aside_notices),
        badge: 0,
    };
    // The one count (R-293): every reader takes it from here.
    ReposModel {
        badge: reposmodel::badge_of(&model),
        ..model
    }
}

/// **Every standing set-aside mark's notice** (R-628), each workspace's as its marks' last read
/// said, in the order the marks were made.
fn set_aside_notices(seen: &Seen) -> Vec<purlis_core::reposmodel::SetAsideNotice> {
    let mut notices: Vec<_> = seen.set_aside.values().flatten().cloned().collect();
    notices.sort_by(|a, b| a.mark.cmp(&b.mark));
    notices
}

/// One workspace, as its last listing and the answers heard since say.
/// **What a row's words are said by**: the time, and the limits they state (M1, R-003).
struct Saying {
    now: Now,
    limits: Limits,
}

fn workspace(seen: &Seen, ws: &str, measured: &Measured, say: &Saying) -> WorkspaceRepos {
    let (read, repos) = match seen.listings.get(ws) {
        None => (ReadState::Reading { done: 0, of: 0 }, Vec::new()),
        Some(listing) => {
            let mut first = FirstReadings::of(
                listing.folders.iter().map(|listed| listed.folder.clone()),
                listing.at,
            );
            for listed in &listing.folders {
                // A reading kept from an earlier launch is not this launch's first (R-078).
                if let Some(answer) = seen.answers.get(&listed.folder).filter(|a| !a.stale) {
                    first.ended(&listed.folder, answer.at);
                }
            }
            let repos = listing
                .repos
                .iter()
                .map(|repo| repo_folders(seen, ws, listing, repo, measured, say))
                .collect();
            (first.state(), repos)
        }
    };
    let lines = seen
        .removed
        .get(ws)
        .map_or(&[][..], |lines| lines.as_slice());
    let (removed, earlier) = lines::shown(lines, &say.now, &say.limits);
    let (counts, mut totals) = reposmodel::tally(
        repos.iter().flat_map(|repo: &RepoFolders| &repo.folders),
        &|row| measured.mid_turn_in(row),
    );
    // What purlis set aside after removing it has no row any more (R-120).
    totals.set_aside_bytes += lines::set_aside_bytes(lines, &|folder| {
        let listed = seen.listings.get(ws).is_some_and(|listing| {
            let mut folders = listing.folders.iter();
            folders.any(|listed| listed.folder == *folder)
        });
        // A folder cut again under the name is another folder, and its size is its own.
        match measured.sizes.get(folder) {
            Some(Size::Known { total, .. }) if !listed => Some(*total),
            _ => None,
        }
    });
    WorkspaceRepos {
        workspace: ws.to_owned(),
        read,
        totals,
        counts,
        repos,
        removed,
        earlier,
        notices: measured.disks.notices.get(ws).cloned().unwrap_or_default(),
    }
}

/// One repo's rows, in the order git listed its folders, and its head as Changes reads it.
fn repo_folders(
    seen: &Seen,
    ws: &str,
    listing: &Listing,
    repo: &str,
    measured: &Measured,
    say: &Saying,
) -> RepoFolders {
    let folders: Vec<FolderRow> = listing
        .folders
        .iter()
        .filter(|listed| listed.folder.repo == repo)
        .filter_map(|listed| row(seen, listed, measured, say))
        .collect();
    let (_, subtotal) = reposmodel::tally(&folders, &|row| measured.mid_turn_in(row));
    RepoFolders {
        repo: repo.to_owned(),
        clone: CloneState::Cloned,
        subtotal,
        head: seen
            .heads
            .get(ws)
            .and_then(|heads| heads.get(repo))
            .cloned(),
        folders,
    }
}

/// A listed folder's row: its state from what was heard of it, by `state()`. `None` only where
/// it lacks what its kind is keyed by, which a listed folder never does.
fn row(seen: &Seen, listed: &ListedFolder, measured: &Measured, say: &Saying) -> Option<FolderRow> {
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
    let answer = seen.answers.get(folder);
    let reading = answer.map(|answer| Reading::from(answer.answer.clone()));
    let facts = Facts {
        needs_you: needs_of(seen, listed, reading.as_ref()),
        reading,
        gone: listed.gone,
        // Its open removal mark, as the intent record last said (#8803, R-033): Removing, or
        // set aside, until it ends.
        mark: seen.marks.get(folder).cloned(),
        // A removal the person asked for that failed: Failed at once, never Retrying (R-195).
        failures: seen
            .failures
            .get(folder)
            .cloned()
            .map(Failures::of_your_act),
        // The grace and the trash places have their movers in phase 3.
        ..Facts::default()
    };
    let mut row = FolderRow {
        id,
        kind,
        repo: folder.repo.clone(),
        piece: Some(folder.piece.clone()),
        branch: listed.branch.clone(),
        path: Some(listed.path.display().to_string()),
        title: folder_title(),
        state: reposmodel::state(&facts),
        // Every reason it is kept for, in window words (F2.1, R-297), and where its clone
        // borrows objects and so no commit was read, why it shows none (#9112, D41).
        reasons: {
            let mut reasons = reposmodel::reasons::said(&facts, &say.limits, &say.now);
            if listed.borrows_objects {
                reasons.push(reposmodel::reasons::no_commit());
            }
            reasons
        },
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
        // As the sweep's listing read it from the clone's files (#8995), shown only where it is
        // the tip the needs pass judged its checks at, so the commit a row shows, and Merge
        // when checks pass is pinned to, is the one its checks are about. A folder on no branch
        // has no checks, so its commit, the one its HEAD names (#9112), is shown as read.
        last_commit: listed.last_commit.clone().filter(|commit| {
            listed.branch.is_none()
                || seen.needs.get(folder).and_then(|read| read.tip.as_deref())
                    == Some(commit.sha.as_str())
        }),
        request: None,
        ahead: None,
        behind: None,
        // The StateCache's, asked only while a window holds the view open (R-281).
        changed: seen.changed.get(folder).copied(),
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
        stale: answer.is_some_and(|answer| answer.stale),
    };
    // Its sub-group and its words, as the core makes them (M1, R-285).
    row.working = reposmodel::working_kind(&facts, row.untouched_since, &say.limits, say.now.at);
    row.words = reposmodel::words(&row, &say.limits, &say.now);
    // A change's branch lands with its change, never alone (R-611): read from the change
    // records only, so the model starts no process (R-279).
    // Only a needs-you row has an act, so only its change is read.
    if let (Some(plane), Some(branch), FolderState::NeedsYou(_)) =
        (&measured.plane, &listed.branch, &row.state)
    {
        let change =
            purlis_core::provenance::change_of_branch(plane, &folder.ws, &folder.repo, branch);
        reposmodel::in_change(&mut row.words, &row.id, change.as_deref());
    }
    Some(row)
}

/// **A folder's title, for its Repos row and for the Explorer's listing alike** (D28.37, #8930's
/// review): both name the folder by `reposmodel::folder_name`, and the narrowed head draws the
/// listing's name, so a title given to one and not the other would name one folder twice. None
/// has a source yet; wire one here, and both get it.
pub(crate) fn folder_title() -> Option<String> {
    None
}

/// **What needs the person in a listed folder** (M2, R-287): its sources, as the sweeper read
/// them after its last run ([`Seen::needs`]), the view open or closed (D28.35), passed through
/// core's one rule.
///
/// `behind` is not in the sweep's reading yet, so `BehindDirty` is not made here (D28.33).
/// A chat is in the folder where the reading says its task runs or a chat holds it.
fn needs_of(
    seen: &Seen,
    listed: &ListedFolder,
    reading: Option<&Reading>,
) -> Vec<purlis_core::reposmodel::FolderNeedsYou> {
    use purlis_core::sweep::{Kept, Removal};
    let Some(read) = seen.needs.get(&listed.folder) else {
        return Vec::new();
    };
    let chat_in_it = reading.is_some_and(|reading| {
        matches!(reading.finished, Some(Removal::Held { .. }))
            || reading
                .kept
                .iter()
                .any(|kept| matches!(kept, Kept::Task(_) | Kept::Held(_)))
    });
    reposmodel::needs_you(&reposmodel::Sources {
        request: read.request.clone(),
        ci: read.ci.clone(),
        behind: None,
        changed: seen.changed.get(&listed.folder).copied(),
        chat_in_it,
        plane_layers: read.plane_layers.clone(),
        folder_layers: read.folder_layers.clone(),
        tip: read.tip.clone(),
    })
}

/// **What needs the person in a workspace's `folders`, beyond the sweep's reading** (M2,
/// R-287, R-288), as [`crate::sweeper::Asks`] answers [`Status::needs`]: each folder's
/// pipeline as the forge cache last recorded it for its branch, as Changes reads it
/// (`cistate`), and its layers against the plane's (`guest::layers`). The open request is the
/// RequestCache's, added by the sweeper's own status. Asked on the sweeper's thread after every
/// run, the view open or closed (D28.35), with every workspace's folders at once; it reads the
/// forge cache and the plane's layer names once, looks for each layer's files in each folder,
/// and starts no process.
///
/// The forge cache's entries are aged against `now`, in seconds on the sweeper's clock, never
/// the real one (R-606), and served as Changes serves them: two hours at most.
///
/// **The tip** is the commit the folder's listed branch is at in the repo's clone, the one its
/// listing came from, read from git's own files ([`purlis_core::glrefresh::tip_of`]), never
/// through the folder's own `.git`, and read again at each pass, so a listing kept from earlier
/// never stands for it: the recorded CI stands for an open request's checks only where it is
/// about that commit (#8855), and a row shows its listed commit only where it is this one
/// (#8995, [`row`]). A clone reached through a link out of its workspace gives none, as the
/// listing reads none from it (#9071).
///
/// **The layers** are what the plane wires into a checkout (`guest::layers`): each generated
/// document, and each mirrored root as one, never a fact per file, named without reading any
/// file's text. A folder lacks a layer where a file of it is not there.
///
/// [`Status::needs`]: purlis_core::sweep::sweeper::Status::needs
pub(crate) fn needs_read(
    plane: &Path,
    folders: &[ListedFolder],
    now: u64,
) -> BTreeMap<Folder, purlis_core::reposmodel::NeedsRead> {
    use purlis_core::cistate::{self, Reading as Ci};
    use purlis_core::reposmodel::{NeedsRead, RecordedCi};
    let cache = cistate::read_at(plane, now).ok();
    let layers = purlis_core::guest::layers(plane);
    let plane_layers: Vec<String> = layers.keys().cloned().collect();
    // Each repo's clone, found once and held to its workspace as the listing holds it: the
    // folder git listed came from it, and its branches are the clone's. Files alone, as the
    // rest of this reading.
    let mut clones: BTreeMap<(String, String), Option<std::path::PathBuf>> = BTreeMap::new();
    folders
        .iter()
        .filter(|listed| !listed.gone)
        .map(|listed| {
            let ci = cache
                .as_ref()
                .zip(listed.branch.as_deref())
                .and_then(|(cache, branch)| match cache.about(&listed.path, branch) {
                    Ci::Fetched {
                        state, change, sha, ..
                    } => Some(RecordedCi {
                        state,
                        request: change,
                        at: cache.written_at(&listed.path)?,
                        head: sha,
                    }),
                    Ci::NotFetched(_) => None,
                });
            // A layer is there where every file of it is: no git, and no file read.
            let folder_layers = layers
                .iter()
                .filter(|(_, paths)| {
                    paths
                        .iter()
                        .all(|path| std::fs::symlink_metadata(listed.path.join(path)).is_ok())
                })
                .map(|(layer, _)| layer.clone())
                .collect();
            let read = NeedsRead {
                request: None,
                ci,
                plane_layers: plane_layers.clone(),
                folder_layers,
                // From the clone's files alone, as the layers are: the reader starts no process.
                tip: listed.branch.as_deref().and_then(|branch| {
                    let clone = clones
                        .entry((listed.folder.ws.clone(), listed.folder.repo.clone()))
                        .or_insert_with(|| {
                            purlis_core::worktree::clone_within(
                                plane,
                                &listed.folder.ws,
                                &listed.folder.repo,
                            )
                            .ok()
                        });
                    purlis_core::glrefresh::tip_of(clone.as_deref()?, branch)
                }),
            };
            (listed.folder.clone(), read)
        })
        .collect()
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
/// no longer, until it asks [`repos_model`] again, and where no window holds it now its
/// sweeper asks the StateCache nothing (M5, R-281, D28.21). In memory, under `Viewers`' lock. It does
/// not wait for an ask still out: [`repos_model`] answers off the window's thread and this on
/// it, so a close sent at once could land first. The window sends it once its last ask settled.
#[tauri::command]
#[specta::specta]
pub fn repos_view_closed(
    planes: tauri::State<'_, Planes>,
    viewers: tauri::State<'_, Viewers>,
    window: tauri::Window,
    plane: PlaneId,
) {
    view_closed(&planes, &viewers, window.label(), &plane);
}

/// **The project's low disks, as last read** (#10747, R-258): what the title bar's notice is
/// drawn from as a window opens the project, before anything moves. The window does not hold the
/// Repos view by asking, so its sweeper does nothing for it (R-281).
#[tauri::command]
#[specta::specta]
pub fn low_disks(planes: tauri::State<'_, Planes>, plane: PlaneId) -> Result<LowDisks, String> {
    Ok(low_disks_of(&planes.held(&plane)?.measure_disks()))
}

/// What [`low_disks`] answers of what the measure worker has `seen`: what the glance would say.
pub(crate) fn low_disks_of(seen: &purlis_core::measure::disks::Seen) -> LowDisks {
    changed::low_disks(
        &seen.disks,
        seen.notices
            .iter()
            .map(|(ws, notices)| (ws.as_str(), notices.as_slice())),
    )
}

/// **The window labelled `window` closed `plane`'s view** (V3; M5, R-281): where no window holds
/// it now, the project's sweeper asks the StateCache nothing. Answered at once: it swaps a flag
/// and wakes the sweeper's thread.
pub(crate) fn view_closed(planes: &Planes, viewers: &Viewers, window: &str, plane: &PlaneId) {
    viewers.closes(window, plane, || {
        if let Ok(held) = planes.held(plane) {
            held.repos_view(false);
        }
    });
}

/// What [`removed_earlier`]'s door says it is doing.
pub(crate) const EARLIER: &str = "reading what was removed earlier";

/// **A page of what was removed before today** (F3, R-309; class `Model`): `ws`'s lines under
/// Earlier, newest first, older than line `before`, or the first page with none. Answered from what
/// the sweeper last heard: it reads no file and starts no process (R-294, R-539).
#[tauri::command]
#[specta::specta]
pub async fn removed_earlier(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    before: Option<String>,
) -> Result<Vec<RemovedEntry>, String> {
    let read = earlier(&planes, &plane, ws, before)?;
    crate::answer("removed_earlier", EARLIER, read).await
}

/// What [`removed_earlier`] reads off the window's thread.
pub(crate) fn earlier(
    planes: &Planes,
    plane: &PlaneId,
    ws: String,
    before: Option<String>,
) -> Result<impl FnOnce() -> Result<Vec<RemovedEntry>, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    Ok(move || {
        let Some(removed) = held
            .sweeper_seen()
            .and_then(|mut seen| seen.removed.remove(&ws))
        else {
            return Ok(Vec::new());
        };
        let measured = measured_of(&held);
        let now = Now::here(measured.now.unwrap_or(jiff::Timestamp::UNIX_EPOCH));
        Ok(lines::earlier(
            &removed,
            before.as_deref(),
            &now,
            &measured.limits,
        ))
    })
}

/// What [`folder_why_kept`]'s door says it is doing.
pub(crate) const WHY_KEPT: &str = "reading why the folder was kept";

/// **Why a folder was kept** (F2.1, R-310, R-502; class `Model`): every reason the row
/// `id` of workspace `ws` is kept for, in window words, at once from the readings held; then its
/// sweeper reads that folder again, and a fresh reading follows through the event. A row
/// purlis does not know has no reason it knows of, and nothing is read for it.
#[tauri::command]
#[specta::specta]
pub async fn folder_why_kept(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    id: String,
) -> Result<Vec<Reason>, String> {
    let read = why_kept(&planes, &plane, &ws, &id, AskedBy::Window)?;
    crate::answer("folder_why_kept", WHY_KEPT, read).await
}

/// What [`folder_why_kept`] reads off the window's thread: the row's reasons from the model as
/// known, and, asked by the person's window, the folder handed to its sweeper to read again,
/// once however often it is asked before a run takes it. Asked over a link, it reads only what
/// is held: a link's handler passes [`AskedBy::Link`]. It starts no process (ADR 0086
/// 2026-11-27, row A1): the reading is the sweeper's, on its own thread.
/// Who asked why a folder was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskedBy {
    /// The person's own window, through its command.
    Window,
    /// A link, served the same read.
    #[cfg_attr(not(test), expect(dead_code, reason = "no host serves the UI RPC yet"))]
    Link,
}

pub(crate) fn why_kept(
    planes: &Planes,
    plane: &PlaneId,
    ws: &str,
    id: &str,
    by: AskedBy,
) -> Result<impl FnOnce() -> Result<Vec<Reason>, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    let (ws, id) = (ws.to_owned(), id.to_owned());
    Ok(move || {
        let model = of_held(&held);
        let Some(row) = model
            .workspaces
            .iter()
            .filter(|one| one.workspace == ws)
            .flat_map(|one| &one.repos)
            .flat_map(|repo| &repo.folders)
            .find(|row| row.id == id)
        else {
            return Ok(Vec::new());
        };
        // A re-read is the person's window's alone: a link reads what is held (F2.1).
        if let (AskedBy::Window, Some(piece)) = (by, &row.piece) {
            held.read_folder_once(Folder {
                ws: ws.clone(),
                repo: row.repo.clone(),
                piece: piece.clone(),
            });
        }
        Ok(row.reasons.clone())
    })
}

/// What the two previews' doors say they are doing.
pub(crate) const LISTING: &str = "listing what goes and what stays";

/// **What `action` over the rows `ids` of workspace `ws` takes and leaves** (F2.2, R-311; class
/// `Model`), for the person to say yes to: from the readings held, so it starts no process. The
/// same list is handed to `folders_apply`, which judges every folder again.
#[tauri::command]
#[specta::specta]
pub async fn folders_preview(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    action: ConfirmAction,
    ids: Vec<String>,
) -> Result<ConfirmList, String> {
    let read = listed(&planes, &plane, move |model, seen, (held, measured)| {
        let chats = ChatsNow {
            held,
            measured,
            #[cfg(unix)]
            open: std::cell::OnceCell::new(),
        };
        let uses = Uses {
            by_a_chat: &|row| chats.keep(&ws, row),
            unused_before: unused_before(held, seen, measured),
        };
        ConfirmList::preview(model, seen, &ws, action, &ids, &uses)
    })?;
    crate::answer("folders_preview", LISTING, read).await
}

/// What a build output must have been last used before for the person's clear to take it;
/// `None` where no age can be told now, as in the half hour after a launch.
fn unused_before(
    held: &crate::planes::Held,
    seen: &Seen,
    measured: &Measured,
) -> Option<jiff::Timestamp> {
    held.app_clock().filter(|time| seen.ages_told(&**time))?;
    let hour = jiff::SignedDuration::try_from(measured.limits.unused_after).ok()?;
    measured.now?.checked_sub(hour).ok()
}

/// **The project's chats, as one list for Clear build outputs is made.**
struct ChatsNow<'a> {
    held: &'a Arc<crate::planes::Held>,
    measured: &'a Measured,
    /// Who is open and where, asked once for the list, and only where a folder needs it.
    #[cfg(unix)]
    open: std::cell::OnceCell<purlis_core::sweep::clearing::OpenNow>,
}

impl ChatsNow<'_> {
    /// **Why a chat keeps the build outputs of `row`'s folder now**, by the clearing's own judge
    /// (`sweep::clearing::unused`): one works there, or did within the hour, or that is not known.
    /// It reads the window's chats and the event log, and starts no process.
    fn keep(&self, ws: &str, row: &FolderRow) -> Option<Stays> {
        if self.measured.mid_turn.works_in(row) {
            return Some(Stays::ChatWorking);
        }
        self.used(ws, row)
    }

    #[cfg(unix)]
    fn used(&self, ws: &str, row: &FolderRow) -> Option<Stays> {
        use purlis_core::sweep::clearing::{chosen, unused};
        let folder = Folder {
            ws: ws.to_owned(),
            repo: row.repo.clone(),
            piece: row.piece.clone()?,
        };
        let open = self.open.get_or_init(|| {
            let held = Arc::downgrade(self.held);
            crate::sweeper::open_now(&held, &crate::sweeper::Window(held.clone()))
        });
        unused(
            self.held.root(),
            &folder,
            open,
            &|| self.held.turns_now(),
            // Whether an age can be told at all is said for every folder alike.
            purlis_core::sweep::removed::Clocks::Agree,
            &self.measured.limits,
            self.measured.now?,
        )
        .err()
        .map(|why| chosen::in_use(&why))
    }

    /// Nothing is cleared here yet: each folder reads as not read.
    #[cfg(not(unix))]
    fn used(&self, _: &str, _: &FolderRow) -> Option<Stays> {
        None
    }
}

/// **The first proposal's list** (F2.2, R-186, R-313; class `Model`): every finished folder of
/// every workspace of the project, from the readings held.
#[tauri::command]
#[specta::specta]
pub async fn proposal_preview(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<ConfirmList, String> {
    let read = listed(&planes, &plane, |model, seen, _| {
        Ok(ConfirmList::first(model, seen))
    })?;
    crate::answer("proposal_preview", LISTING, read).await
}

/// `list`, made off the window's thread from one reading of what the project's sweeper has
/// seen, and what the project's worker measured: the model and the branches' fates are never of two.
pub(crate) fn listed(
    planes: &Planes,
    plane: &PlaneId,
    list: impl FnOnce(
        &ReposModel,
        &Seen,
        (&Arc<crate::planes::Held>, &Measured),
    ) -> Result<ConfirmList, String>
    + Send
    + 'static,
) -> Result<impl FnOnce() -> Result<ConfirmList, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    Ok(move || {
        let seen = held.sweeper_seen().unwrap_or_default();
        let measured = measured_of(&held);
        let model = assembled_with(Some(&seen), &measured);
        list(&model, &seen, (&held, &measured))
    })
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
    // While a window holds the view, its sweeper asks the StateCache (M5, R-281, D28.21).
    viewers.holds(window, plane, || held.repos_view(true));
    Ok(move || {
        let (generation, model) = held.repos_answered(|| of_held(&held));
        Ok(ReposModel {
            generation,
            ..model
        })
    })
}

/// **The window labelled `window` is gone** (R-305; M5, R-281): it holds no view, and each
/// project no window holds the view of now asks the StateCache nothing.
pub(crate) fn window_gone(planes: Option<&Planes>, viewers: &Viewers, window: &str) {
    viewers.forget(window, |plane| {
        if let Some(held) = planes.and_then(|planes| planes.held(plane).ok()) {
            held.repos_view(false);
        }
    });
}

#[cfg(test)]
pub(crate) mod tests;
