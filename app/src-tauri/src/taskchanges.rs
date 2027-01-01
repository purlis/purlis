// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of what a task changed (#1511, spec #1483): the list its Changes tab draws,
//! the person's merge of a task's own branch, and the warning for two tasks in one folder.
//!
//! `purlis_core::taskchanges` argues how a task's changes are told from its siblings', and
//! `purlis_core::dispatchplace` holds the merge. This module names the task: **every command
//! here takes a dispatch's id and nothing else of it**, and the folder, the repo and the
//! branch are read from the app's own record of that dispatch. A window never names a path or
//! a branch to merge.
//!
//! - **The list** ([`task_changes`]). A task on a branch of its own: what that branch changed
//!   against the branch it was cut from, which is the task's alone. A task that worked in a
//!   folder other chats work in: the files its own edit tools wrote ([`Touched`], in memory
//!   only) that git still finds uncommitted there, each marked where another chat's edit tools
//!   wrote it too. It cannot see a shell command's edits, the person's, the task's own commits
//!   there, or anything after a restart, and the tab says so. Where purlis holds no such list it
//!   says that too.
//! - **Merge** ([`task_branch_merge_question`], [`task_branch_merge`]). The person's act, in
//!   two steps: the question reads what would land, and the answer hands it back, so what is
//!   merged is what they were shown or nothing is. A fast-forward or a refusal that says why.
//!   Refused while the task still runs or a chat stands in the folder.
//! - **Discard** is `crate::dispatches`' (#1453), asked the same way.
//!
//! **Only the person has purlis merge or discard.** Both are commands of the window alone
//! (`purlis_session_protocol::ui::WINDOW_ONLY`): no link serves them, and no line on the hook
//! channel names either. A chat may ask for a merge in words; nothing it sends to purlis
//! performs one. (A chat started without the sandbox runs as the person, and can run git in
//! the clone itself; a sandboxed one cannot.)

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::dispatchplace::{self, Standing, Tree};
use purlis_core::dispatchrecord::{self, Record};
use purlis_core::files::Branch;
use purlis_core::reopen::Mode;
use purlis_core::taskchanges::{self as core, Paths, Working};

use crate::piecefiles::{BranchStatus, ChangeMark, FileChange, RefusedFile};
use crate::planes::{Held, PlaneId, Planes};

/// The files each chat's edit tools wrote while this app has been running
/// (`purlis_core::taskchanges::Touched`): in memory only, and never written (D-86a).
#[derive(Default)]
pub struct Touched(Mutex<core::Touched>);

impl Touched {
    fn note(&self, chat: &str, name: &str, path: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .note(chat, name, path);
    }

    fn of(&self, chat: &str) -> Option<Paths> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .of(chat)
            .cloned()
    }

    /// Every other chat whose edit tools wrote `path`, by name ([`core::Touched::also`]).
    fn also(&self, but: &str, path: &str) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .also(but, path)
    }
}

/// A file tool of chat `touching.chat` named a path: kept where the tool writes
/// ([`core::keeps`]), once it is confined to that chat's own folder, as a path of the project.
/// **Every chat's, not only a task's** (#1534): a task's Changes list is its own writes, and
/// another chat's writes to the same file, the asking chat's or any other's, are what mark it
/// as maybe not the task's alone. The chat's word, so it marks nothing by itself: the Changes
/// tab lists only the ones git also finds changed.
pub(crate) fn touched(held: &Held, touching: &purlis_core::hookwire::Touching) {
    // Only what an edit tool wrote: a file a chat read is not its change.
    if !core::keeps(touching) {
        return;
    }
    let Some(at) = held.chats().chat_at(touching.chat) else {
        return;
    };
    let (Some(id), Some(cwd)) = (at.id, at.cwd) else {
        return;
    };
    let Some(inside) = purlis_core::touching::confine(&cwd, &touching.touching) else {
        return;
    };
    if let Some(path) = core::in_project(held.root(), &cwd, &inside) {
        let name = held
            .chats()
            .shown_name(touching.chat)
            .unwrap_or_else(|| "another chat".to_owned());
        held.touched_files().note(&id, &name, path);
    }
}

// ---------------------------------------------------------------------------------------
// The Changes tab
// ---------------------------------------------------------------------------------------

/// One file a task changed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct TaskFile {
    /// Its path inside the repo's or the branch's folder.
    pub path: String,
    pub mark: ChangeMark,
    /// Where a renamed file came from: a name to show, never a path to open.
    pub from: Option<String>,
    pub uncommitted: bool,
    /// The other chats whose edit tools wrote this file too, by name: a sibling task, the
    /// asking chat or any other this app heard from. Its change may be theirs in part. The
    /// person's own edits, and a shell command's, are not marked: no file tool names them.
    pub also: Vec<String>,
}

/// The files a task changed in one repo's folder, or in one branch's.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct ChangedIn {
    pub workspace: String,
    pub repo: String,
    /// The branch folder; `null` for the repo's own.
    pub piece: Option<String>,
    /// What the changes are counted against; `null` when against the last commit.
    pub base: Option<String>,
    pub files: Vec<TaskFile>,
    /// The paths it changed that purlis names and never reads (#704), each with why: drawn,
    /// and never opened or compared.
    pub refused: Vec<RefusedFile>,
    /// How many changes git found past the most it lists. Of a task in a shared folder, a file
    /// of its own past them is not listed.
    pub more: u32,
    /// Why purlis could not read what changed there, where it could not.
    pub unread: Option<String>,
}

/// A task's own branch, as its Changes tab says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct OwnBranch {
    pub repo: String,
    pub branch: Option<String>,
    /// `kept`, `merged`, `merged-branch-kept`, `discarded` or `gone`
    /// (`purlis_core::dispatchplace::Standing::word`).
    pub standing: String,
    /// Whether Merge and Discard are offered: its folder is there and the task has ended.
    /// Each is still refused while a chat stands in the folder.
    pub acts: bool,
    /// The branch, where its folder is gone and the branch is still in the repo (#1472):
    /// discarded, removed by other hands, or merged while git kept the branch. `null` while
    /// the folder is there, and where the branch is gone too or could not be read.
    pub left: Option<LeftBranch>,
}

/// A task's own branch whose folder is gone, as its Changes tab says it (#1472).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct LeftBranch {
    /// The commit it is at, by its full id: what a delete is of.
    pub tip: String,
    /// The branch it was cut from, as the repo recorded it; `null` where none was, and then it
    /// is measured against the branch the repo is on.
    pub base: Option<String>,
    /// `merged`, `squashed` (its changes are in that branch, not its commits) or `not-merged`:
    /// against the branch it was cut from, as its row says it.
    pub landed: String,
    /// How many of its commits that branch does not hold.
    pub ahead: u32,
    /// Whether the repo is on it now: git deletes no such branch.
    pub checked_out: bool,
    /// Whether Delete branch is offered: git's own `branch -d` would delete it (the branch the
    /// repo is on holds every commit of it, and the repo is not on it).
    pub deletable: bool,
}

/// What a task changed, as its Changes tab draws it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct TaskChanges {
    /// The dispatch's id.
    pub id: String,
    /// The task's name.
    pub task: String,
    /// Whether the task is still running: what is listed is what it has changed so far.
    pub running: bool,
    /// Its own branch, where the dispatch gave it one: then `places` is everything that
    /// branch changed since it was cut.
    pub own: Option<OwnBranch>,
    /// The files it changed, by where they are.
    pub places: Vec<ChangedIn>,
    /// Paths its edit tools wrote that lie in no repo, relative to the project: purlis has
    /// nothing to compare them against, so they are named and not said to have changed.
    pub elsewhere: Vec<String>,
    /// Whether its edit tools wrote more files than purlis kept.
    pub more: bool,
    /// What its report says changed, in the task's own words.
    pub said: Option<String>,
    /// Why no file is listed, where purlis cannot say which files were this task's.
    pub unknown: Option<String>,
}

/// What a shared-folder task's tab says where purlis holds no list of its files.
const NOT_KEPT: &str = "purlis cannot say which files this task changed. It worked in a folder \
                        other chats work in, where what tells tasks apart is the files each \
                        one's own edit tools wrote. Those are kept in memory only, and none is \
                        held for this task: the app was started again since it ran, more than \
                        128 chats were heard from since, its harness reports no file tool, or it \
                        wrote no file with one (a shell command's edits are not seen).";

/// The task's name: the one its dispatch gave it, else its chat's.
fn name_of(record: &Record) -> String {
    record
        .task
        .clone()
        .unwrap_or_else(|| record.worker.chat.name.clone())
}

/// What a log line calls the dispatch of `record` (#9770): a handoff is no task.
fn called(record: &Record) -> &'static str {
    match record.mode {
        dispatchrecord::Mode::Task => "task",
        dispatchrecord::Mode::Handoff => "handoff",
    }
}

/// The dispatch `id`, where purlis has a record of it that it draws.
fn record_of(held: &Held, id: &str) -> Result<Record, String> {
    dispatchrecord::read(held.root(), id)
        .filter(dispatchrecord::sound)
        .ok_or_else(|| "purlis has no record of that task.".to_owned())
}

/// What `branch` changed, as one place of a Changes tab, each file as `file` makes it and each
/// refused path that `keeps` names.
fn changed_in(
    held: &Held,
    (workspace, repo, piece): (&str, &str, Option<&str>),
    file: impl Fn(FileChange) -> Option<TaskFile>,
    keeps: impl Fn(&str) -> bool,
) -> ChangedIn {
    let named = piece.map(str::to_owned);
    let read = crate::piecefiles::status_of(
        held.root(),
        crate::piecefiles::branch(workspace, repo, &named),
    );
    place_from(read, (workspace, repo, named), file, keeps)
}

/// One place of a Changes tab from what was read of it: the files `file` keeps, the refused
/// paths `keeps` names, or why it was not read.
fn place_from(
    read: Result<BranchStatus, String>,
    (workspace, repo, piece): (&str, &str, Option<String>),
    file: impl Fn(FileChange) -> Option<TaskFile>,
    keeps: impl Fn(&str) -> bool,
) -> ChangedIn {
    let (base, files, refused, more, unread) = match read {
        Ok(status) => (
            status.base,
            status.changes.into_iter().filter_map(file).collect(),
            status
                .refused
                .into_iter()
                .filter(|one| keeps(&one.path))
                .collect(),
            status.more,
            None,
        ),
        Err(why) => (None, Vec::new(), Vec::new(), 0, Some(why)),
    };
    ChangedIn {
        workspace: workspace.to_owned(),
        repo: repo.to_owned(),
        piece,
        base,
        files,
        refused,
        more,
        unread,
    }
}

/// What a task on its own branch changed: everything that branch holds against the branch it
/// was cut from. Nobody else works in its folder, so it is the task's alone.
fn of_its_own_branch(held: &Held, record: &Record, changes: &mut TaskChanges) {
    let Some(recorded) = record.place.worktree.as_ref() else {
        return;
    };
    let standing = dispatchplace::standing(held.root(), record).unwrap_or(Standing::Gone);
    let tree = Tree::of(record).filter(|_| standing == Standing::Kept);
    // Its folder gone, what is left of its branch: an ordinary branch of the repo now.
    let left = match (&tree, Tree::of(record)) {
        (None, Some(named)) => {
            dispatchplace::branch_left(held.root(), &named, &crate::gitbroker::isolation())
                .ok()
                .flatten()
                .map(|left| LeftBranch {
                    tip: left.tip,
                    base: left.base,
                    landed: left.landed.word().to_owned(),
                    ahead: left.ahead,
                    checked_out: left.checked_out,
                    deletable: left.deletable,
                })
        }
        _ => None,
    };
    changes.own = Some(OwnBranch {
        repo: recorded.repo.clone(),
        branch: recorded.branch.clone(),
        standing: standing.word().to_owned(),
        acts: tree.is_some() && !record.running(),
        left,
    });
    match tree {
        Some(tree) => changes.places.push(changed_in(
            held,
            (&tree.workspace, &tree.repo, Some(&tree.piece)),
            |change| {
                Some(TaskFile {
                    path: change.path,
                    mark: change.mark,
                    from: change.from,
                    uncommitted: change.uncommitted,
                    also: Vec::new(),
                })
            },
            // Its branch is the task's alone, so every path it names is the task's.
            |_| true,
        )),
        None => {
            changes.unknown = Some(
                match standing {
                    Standing::Merged | Standing::MergedBranchKept => {
                        "Its branch was merged into the branch it was cut from, and its folder \
                         is gone: what it changed is in that branch now."
                    }
                    Standing::Discarded => {
                        "Its branch's folder was discarded, so there is no folder to compare. A \
                         branch that held a commit is still in the repo."
                    }
                    Standing::Kept | Standing::Gone => {
                        "Its branch's folder is gone, so there is no folder to compare. The \
                         branch may still be in the repo."
                    }
                }
                .to_owned(),
            );
        }
    }
}

/// What a task that worked in a folder other chats work in changed: the files its own edit
/// tools wrote that git still finds uncommitted there, and nothing else of that folder's.
fn of_a_shared_folder(held: &Held, record: &Record, changes: &mut TaskChanges) {
    let Some(chat) = record.worker.chat.id.as_deref() else {
        changes.unknown = Some(NOT_KEPT.to_owned());
        return;
    };
    let Some(kept) = held.touched_files().of(chat) else {
        changes.unknown = Some(NOT_KEPT.to_owned());
        return;
    };
    changes.more = kept.more;
    // By place, each with the paths named inside it and the project's path for each.
    let mut by_place: BTreeMap<(String, String, Option<String>), BTreeMap<String, String>> =
        BTreeMap::new();
    for path in &kept.paths {
        match core::placed(path) {
            Some(at) => {
                by_place
                    .entry((at.workspace, at.repo, at.piece))
                    .or_default()
                    .insert(at.path, path.clone());
            }
            None => changes.elsewhere.push(path.clone()),
        }
    }
    for ((workspace, repo, piece), named) in by_place {
        let place = changed_in(
            held,
            (&workspace, &repo, piece.as_deref()),
            |change| {
                let whole = named.get(&change.path)?;
                Some(TaskFile {
                    also: held.touched_files().also(chat, whole),
                    path: change.path,
                    mark: change.mark,
                    from: change.from,
                    uncommitted: change.uncommitted,
                })
            },
            // Only what this task's own tools wrote, as for the files.
            |path| named.contains_key(path),
        );
        // Listed in a place is what this task wrote there. `more` stays git's count past its
        // cap: a file of this task's past it is not listed, and the tab says so.
        changes.places.push(place);
    }
}

/// What `record`'s report says changed, in its words, masked as a view draws them (#1872).
fn said_of(record: &Record) -> Option<String> {
    record
        .report
        .as_ref()
        .and_then(dispatchrecord::Report::changed_said_masked)
}

/// What the task of dispatch `id` changed, read now.
pub(crate) fn changes_of(held: &Held, id: &str) -> Result<TaskChanges, String> {
    let record = record_of(held, id)?;
    let mut changes = TaskChanges {
        id: record.id.clone(),
        task: name_of(&record),
        running: record.running(),
        own: None,
        places: Vec::new(),
        elsewhere: Vec::new(),
        more: false,
        said: said_of(&record),
        unknown: None,
    };
    if record.place.worktree.is_some() {
        of_its_own_branch(held, &record, &mut changes);
    } else {
        of_a_shared_folder(held, &record, &mut changes);
    }
    Ok(changes)
}

/// What the task of dispatch `id` changed, and no other task's (#1511): for a task on a
/// branch of its own, everything that branch holds against the branch it was cut from; for a
/// task that worked in a folder other chats work in, the files its own edit tools wrote that
/// git still finds uncommitted there, each marked where another chat's edit tools wrote it too:
/// not a shell command's edits, and not what the task committed there. Where purlis cannot
/// say which files were the task's, it says so and lists none.
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_changes(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
) -> Result<TaskChanges, String> {
    let held = planes.held(&plane)?;
    crate::answer("task_changes", "reading what the task changed", move || {
        changes_of(&held, &id)
    })
    .await
}

// ---------------------------------------------------------------------------------------
// Merge
// ---------------------------------------------------------------------------------------

/// What merging a branch would land, a task's own or another branch folder's (#11264), as the
/// window shows it before it asks, and as the window hands it back with the answer: **what is merged is what the person was shown,
/// or nothing is.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct BranchMerge {
    /// The task, by the name its row has; `null` for a branch folder that is no task's.
    pub task: Option<String>,
    /// The repo the branch is in.
    pub repo: String,
    /// The branch its folder is on.
    pub branch: String,
    /// The branch it was cut from, which is where it lands; `null` where purlis has no record
    /// of one, and the merge is then refused with that reason.
    pub into: Option<String>,
    /// The commit that branch is at.
    pub tip: String,
    /// How many commits it would land.
    pub ahead: u32,
    /// How many commits the branch it was cut from has gained since. Above 0 the merge is
    /// refused: purlis fast-forwards or does nothing.
    pub behind: u32,
    /// The uncommitted paths in its folder. Any, and the merge is refused.
    pub uncommitted: Vec<String>,
}

/// What a merge did: the branch it merged. What becomes of the task's folder is not known yet:
/// its tidy runs after the merge has answered (#8021), and its record says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct TaskMerged {
    pub branch: String,
}

/// Why a task's branch is not merged while the task runs or a chat stands in its folder.
fn still_open(task: &str) -> String {
    format!(
        "'{task}' is still running, or a chat is still open in its branch's folder. purlis \
         merges a task's branch once the task has ended and no chat works in that folder."
    )
}

/// What a merge is told of a branch whose folder is no longer there.
const NOTHING_TO_MERGE: &str =
    "That branch's folder is gone, so purlis has nothing to merge from. Nothing was merged.";

/// The dispatch `id` and its worktree, where it has one that is still kept, the task has
/// ended and no chat stands in the way.
fn mergeable(held: &Held, id: &str) -> Result<(Record, Tree), String> {
    let record = record_of(held, id)?;
    if dispatchplace::standing(held.root(), &record) != Some(Standing::Kept) {
        return Err(NOTHING_TO_MERGE.to_owned());
    }
    let tree = Tree::of(&record).ok_or_else(|| NOTHING_TO_MERGE.to_owned())?;
    if crate::dispatches::chat_in_the_way(held, &record, &tree) {
        return Err(still_open(&name_of(&record)));
    }
    Ok((record, tree))
}

/// What merging the branch of dispatch `id` would land, read now and nothing changed.
pub(crate) fn merge_asked(held: &Held, id: &str) -> Result<BranchMerge, String> {
    let (record, tree) = mergeable(held, id)?;
    let branch = tree.branch.clone().unwrap_or_else(|| tree.piece.clone());
    let read = dispatchplace::merge_asked(held.root(), &tree, &crate::gitbroker::isolation())
        .map_err(|not| not.in_window(&tree.repo, &branch))?;
    let apart = crate::piecefiles::ahead_behind_of(
        held.root(),
        Branch::piece(&tree.workspace, &tree.repo, &tree.piece),
    )?;
    Ok(BranchMerge {
        task: Some(name_of(&record)),
        repo: tree.repo.clone(),
        branch: read.branch,
        into: apart.base,
        tip: read.tip,
        ahead: apart.ahead,
        behind: apart.behind,
        uncommitted: read.uncommitted,
    })
}

/// **Merges the branch of dispatch `id` into the branch it was cut from**, where that is
/// exactly what `seen` says the person was shown. A fast-forward or nothing: a branch that
/// does not apply cleanly is refused with the reason, and nothing is changed.
///
/// Read again at this moment and compared: a commit made, or the branch it was cut from moved,
/// since the question was asked is something the person did not agree to, so nothing is merged
/// and they are asked again. Once merged, it answers; its folder is then looked at as a closed
/// chat's is, and goes where it holds nothing else ([`tidy_merged`]).
pub(crate) fn merge(held: &Arc<Held>, id: &str, seen: &BranchMerge) -> Result<TaskMerged, String> {
    let now = merge_asked(held, id)?;
    if now != *seen {
        return Err(
            "What that branch would land has changed since you were asked, so nothing was \
             merged. Press Merge again to see what would land now."
                .to_owned(),
        );
    }
    // Asked once more, last: a chat started there while git was read stands in the way too.
    let (record, tree) = mergeable(held, id)?;
    let isolation = crate::gitbroker::isolation();
    let merged = dispatchplace::merge(held.root(), &tree, &seen.tip, &isolation)
        .map_err(|not| not.in_window(&tree.repo, &seen.branch))?;
    let called = called(&record);
    tracing::info!(
        "purlis: the person merged the branch of {called} '{}' in {}",
        purlis_core::shown::short(&name_of(&record)),
        tree.repo
    );
    // A merge purlis made is read at once (R-214).
    if let Some(watches) = crate::mergewatch::app() {
        watches.prompt(&crate::mergewatch::CloneAt {
            plane: held.root().to_path_buf(),
            ws: tree.workspace.clone(),
            repo: tree.repo.clone(),
        });
    }
    let name = name_of(&record);
    // Off the person's press (#8021): the tidy runs git, and may ask the forge.
    // A tidy that gets no thread is not run, and the folder stays as it is (fail closed).
    let tidying = Arc::clone(held);
    let tidy = Box::new(move || tidy_merged(&tidying, &record, &isolation));
    if let Err(why) = held.start_tidy(tidy) {
        tracing::warn!(
            "purlis: the folder of merged {called} '{}' is kept: no thread to look at it on ({why})",
            purlis_core::shown::short(&name)
        );
    }
    Ok(TaskMerged {
        branch: merged.branch,
    })
}

/// **The tidy of a task's folder its merge has answered for** (#8021), on a thread of its own:
/// the folder goes where it holds nothing else, and its record says so. The chats open are
/// read now, as it runs, so a chat that came to stand in the folder or hold it after the press
/// keeps it (decision #7992). Its end tells the window the task's row changed.
fn tidy_merged(held: &Held, record: &Record, isolation: &purlis_core::worktree::git::Isolated) {
    // Told however the tidy ends, a panic too: the rows the window holds are read again.
    struct TellsTheRows<'a>(&'a Held);
    impl Drop for TellsTheRows<'_> {
        fn drop(&mut self) {
            self.0.rows_changed();
        }
    }
    let _told = TellsTheRows(held);
    let ask = held.forges();
    // Read after the forges are set up, last before the folder is judged.
    let open = crate::dispatches::tidy_open_chats(held);
    dispatchplace::tidy_recorded(
        held.root(),
        record,
        &open,
        isolation,
        purlis_core::finished::Forges::asking(&*ask),
    );
}

/// What merging the own branch of the task of dispatch `id` would land (#1511): the branch,
/// the branch it was cut from, its commit, how many commits it is ahead and behind, and what
/// is not committed in its folder, for the question the window asks before it merges. Refused
/// while the task still runs or a chat is open in the folder.
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_branch_merge_question(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
) -> Result<BranchMerge, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_branch_merge_question",
        "reading what the branch would land",
        move || merge_asked(&held, &id),
    )
    .await
}

/// **Merge** on a finished task's own branch (#1511): lands it in the branch it was cut from,
/// as a fast-forward or not at all. `seen` is what the window showed the person would land,
/// as `task_branch_merge_question` answered it: where the branch holds anything else by now,
/// nothing is merged. A merge that does not apply cleanly changes nothing and says why. The
/// person's own act: this is a command of the window alone, served on no link.
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_branch_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
    seen: BranchMerge,
) -> Result<TaskMerged, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_branch_merge",
        "merging the task's branch",
        move || merge(&held, &id, &seen),
    )
    .await
}

/// **Deletes the own branch of the task of dispatch `id`, whose folder is gone, where git finds
/// it merged and it is still at `tip`**, the commit the window showed (#1472). git's own
/// `branch -d`: a branch that holds work stays, whatever the window asked. Refused while the
/// task still runs.
pub(crate) fn delete_branch(held: &Held, id: &str, tip: &str) -> Result<(), String> {
    let record = record_of(held, id)?;
    let tree = Tree::of(&record)
        .ok_or("That task was given no branch of its own, so there is none to delete.")?;
    let branch = tree.branch.clone().unwrap_or_else(|| tree.piece.clone());
    if record.running() {
        return Err(format!(
            "'{}' is still running. purlis deletes its branch once it has ended. Nothing was \
             deleted.",
            name_of(&record)
        ));
    }
    dispatchplace::delete_left_branch(held.root(), &tree, tip, &crate::gitbroker::isolation())
        .map_err(|not| not.in_window(&tree.repo, &branch))?;
    tracing::info!(
        "purlis: the person deleted the merged branch of {} '{}' in {}",
        called(&record),
        purlis_core::shown::short(&name_of(&record)),
        tree.repo
    );
    Ok(())
}

/// **Delete branch** on a finished task's own branch whose folder is gone (#1472): deletes the
/// branch where git finds it merged into the branch the repo is on, and only then. `tip` is the
/// commit the window showed it at, as `task_changes` answered it: where the branch is anywhere
/// else by now, nothing is deleted. The person's own act: a command of the window alone, served
/// on no link.
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_branch_delete(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
    tip: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_branch_delete",
        "deleting the task's branch",
        move || delete_branch(&held, &id, &tip),
    )
    .await
}

// ---------------------------------------------------------------------------------------
// Two tasks in one folder
// ---------------------------------------------------------------------------------------

/// One open task, as the same-folder question reads it: its own chat, the chat that asked for
/// it, and it.
struct OpenTask {
    session: u32,
    asker: u32,
    working: Working,
}

/// Every open task of the project, of whichever chat asked for it, in the order they started.
/// `but` leaves one out.
fn open_tasks(held: &Held, but: Option<u32>) -> Vec<OpenTask> {
    let mut open: Vec<_> = held
        .chats()
        .open_now()
        .into_iter()
        .filter(|chat| Some(chat.session) != but)
        .filter_map(|chat| {
            let from = chat.from.as_ref().filter(|from| from.mode == Mode::Task)?;
            Some((from.chat, chat))
        })
        .collect();
    // A chat's number is dealt as it starts, so the numbers are the order they started in.
    open.sort_by_key(|(_, chat)| chat.session);
    open.into_iter()
        .filter_map(|(asker, chat)| {
            Some(OpenTask {
                session: chat.session,
                asker,
                working: Working {
                    name: held
                        .chats()
                        .shown_name(chat.session)
                        .unwrap_or_else(|| chat.name.clone()),
                    cwd: chat.cwd?,
                },
            })
        })
        .collect()
}

/// What `tasks` are, as the core's same-folder rules read them.
fn working(tasks: Vec<OpenTask>) -> Vec<Working> {
    tasks.into_iter().map(|task| task.working).collect()
}

/// `path` with its links resolved, or as it is where it cannot be.
fn real(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The chats above chat `asker` along who asked for whom, nearest first, as far as the open
/// tasks reach: the chat that asked for it where it is an open task, then that chat's asker,
/// and so on. The walk stops at an asker that is no longer `open`: a task outlives the chat
/// that asked for it, and a closed chat's tab draws nothing, so it says nothing in its place.
fn above(asker: u32, tasks: &[OpenTask], open: &[u32]) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut at = asker;
    while let Some(task) = tasks.iter().find(|task| task.session == at) {
        if task.asker == asker || chain.contains(&task.asker) || !open.contains(&task.asker) {
            break;
        }
        chain.push(task.asker);
        at = task.asker;
    }
    chain
}

/// **The folders chat `asker`'s tab says** (#1645): each folder where an open task of
/// `asker` works beside another open task, of that chat or of any other (#1534), unless a
/// chat above `asker` ([`above`]) also asked for a task working there. A pane draws the
/// Notices of every chat in its tab, a session and its tasks together, so a folder a lineage
/// shares is said once, by the topmost chat of it that asked for a task there and is still
/// `open`.
fn said_by(asker: u32, tasks: &[OpenTask], open: &[u32]) -> Vec<core::Shared> {
    let up = above(asker, tasks, open);
    let askers_in = |folder: &std::path::Path| -> Vec<u32> {
        let folder = real(folder);
        tasks
            .iter()
            .filter(|task| real(&task.working.cwd) == folder)
            .map(|task| task.asker)
            .collect()
    };
    let all: Vec<Working> = tasks.iter().map(|task| task.working.clone()).collect();
    core::shared(&all)
        .into_iter()
        .filter(|shared| {
            let here = askers_in(&shared.folder);
            here.contains(&asker) && !up.iter().any(|chat| here.contains(chat))
        })
        .collect()
}

/// **What is said beside the start of task `new`, where another open task already works in its
/// folder** (V100-68): both by name, whichever chat asked for the other (#1534). To the asking chat, with the word that gives a task a branch of its own;
/// to the person, who chose the place in the window, in the window's words. Nothing where it
/// works alone: a task given a branch of its own stands in a folder cut for it.
pub(crate) fn shares_a_folder(held: &Held, new: u32, by_person: bool) -> Option<String> {
    let at = held.chats().chat_at(new)?;
    let cwd = at.cwd?;
    let others = core::sharing(&cwd, &working(open_tasks(held, Some(new))));
    if others.is_empty() {
        return None;
    }
    let name = held.chats().shown_name(new)?;
    let folder = crate::dispatches::folder(held.root(), &cwd);
    Some(if by_person {
        let mut all = others;
        all.push(name);
        core::said_in_window(&all, &folder)
            .trim_end_matches('.')
            .to_owned()
    } else {
        core::told_the_asker(&name, &others, &folder)
    })
}

/// A folder two or more open tasks work in at once, one of them a task of the chat whose tab
/// says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct SharedFolder {
    /// The folder, relative to the project.
    pub folder: String,
    /// The tasks working in it, by name, in the order they started.
    pub tasks: Vec<String>,
    /// The sentence the tab says.
    pub says: String,
}

/// The folders where an open task of chat `asker` works beside another open task, of that chat
/// or of any other (#1534), and no chat above `asker`, along who asked for whom, also asked
/// for a task there: such a folder is said once, by the topmost of them (#1645, [`said_by`]).
pub(crate) fn shared_by(held: &Held, asker: u32) -> Vec<SharedFolder> {
    let open: Vec<u32> = held
        .chats()
        .open_now()
        .into_iter()
        .map(|chat| chat.session)
        .collect();
    said_by(asker, &open_tasks(held, None), &open)
        .into_iter()
        .map(|shared| {
            let folder = crate::dispatches::folder(held.root(), &shared.folder);
            SharedFolder {
                says: core::said_in_window(&shared.tasks, &folder),
                folder,
                tasks: shared.tasks,
            }
        })
        .collect()
}

/// The folders where an open task of chat `session` works with no branch of its own beside
/// another open task, of that chat or of any other (#1511, #1534, V100-68): what its tab warns
/// about, by every task's name. There are no file locks between tasks, so a file two of them
/// change cannot be told apart afterwards.
#[tauri::command]
#[specta::specta]
///
/// Off the window's thread: every open task's folder is resolved on the disk, once for each
/// folder shared (H6b).
pub(crate) async fn tasks_sharing_a_folder(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<Vec<SharedFolder>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "tasks_sharing_a_folder",
        "reading which tasks share a folder",
        move || Ok(shared_by(&held, session)),
    )
    .await
}

/// What the dialog asking for a task from chat `session`'s tab says before it starts one at
/// `place`, where open tasks already work there with no branch of their own; `None` where none
/// does. `place` is the dialog's word: `here` or `None` for that chat's folder, `workspace:<name>` for
/// another workspace's. A task given a branch of its own works in a folder purlis cuts for it
/// alone, so nothing is said of `worktree`.
pub(crate) fn sharing_before_asking(
    held: &Held,
    session: u32,
    place: Option<&str>,
) -> Option<String> {
    let folder = match dispatchplace::asked(place).ok()? {
        None | Some(dispatchplace::Where::Here) => held.chats().chat_at(session)?.cwd?,
        Some(dispatchplace::Where::Workspace(name)) => {
            dispatchplace::workspace_folder(held.root(), &name).ok()?.1
        }
        Some(
            dispatchplace::Where::Worktree(_)
            | dispatchplace::Where::WorktreeThere { .. }
            | dispatchplace::Where::WorktreeOn { .. },
        ) => {
            return None;
        }
    };
    let others = core::sharing(&folder, &working(open_tasks(held, None)));
    (!others.is_empty()).then(|| {
        core::said_before_asking(&others, &crate::dispatches::folder(held.root(), &folder))
    })
}

/// What **Ask a persona…** from chat `session`'s tab says before it starts a task at `place`
/// (#1534): the open tasks already working in that folder with no branch of their own, by
/// name, or `null` where none is. `place` is the dialog's word for where it works: `here` for
/// that chat's folder, `workspace:<name>` for another workspace, `worktree` for a branch of its
/// own, of which nothing is said. It starts nothing and changes nothing.
#[tauri::command]
#[specta::specta]
///
/// Off the window's thread: the place is read from the workspace and the open tasks' folders
/// resolved on the disk (H6b).
pub(crate) async fn task_folder_shared(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    place: Option<String>,
) -> Result<Option<String>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_folder_shared",
        "reading whether a task's folder is shared",
        move || Ok(sharing_before_asking(&held, session, place.as_deref())),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(path: &str) -> RefusedFile {
        RefusedFile {
            path: path.to_owned(),
            mark: ChangeMark::Added,
            why: "Named and not read.".to_owned(),
            uncommitted: true,
        }
    }

    /// #704: a place carries the refused paths the engine named, the ones `keeps` names, and
    /// none where the branch could not be read.
    #[test]
    fn a_place_carries_the_refused_paths_its_task_s_own_and_none_unread() {
        let status = BranchStatus {
            changes: Vec::new(),
            refused: vec![refused(".git/hooks/x"), refused("src/.GIT/y")],
            folders: Vec::new(),
            more: 0,
            base: Some("main".to_owned()),
        };
        let none = |_: FileChange| None;
        let at = ("alpha", "thing", Some("piece".to_owned()));

        let every = place_from(Ok(status.clone()), at.clone(), none, |_| true);
        assert_eq!(every.refused, status.refused);

        let own = place_from(Ok(status), at.clone(), none, |path| path == "src/.GIT/y");
        assert_eq!(own.refused, [refused("src/.GIT/y")]);

        let unread = place_from(Err("no folder".to_owned()), at, none, |_| true);
        assert!(unread.refused.is_empty());
        assert_eq!(unread.unread.as_deref(), Some("no folder"));
    }

    #[test]
    fn a_secret_in_what_a_report_says_changed_is_masked() {
        // #1872: a token built here from its parts, so no line of this file holds one.
        let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let chat = |chat: u32, name: &str| dispatchrecord::ChatRef {
            chat,
            id: None,
            name: name.to_owned(),
            persona: None,
        };
        let opened = dispatchrecord::open(
            &root,
            dispatchrecord::Opening {
                mode: dispatchrecord::Mode::Task,
                asker: dispatchrecord::Asker {
                    chat: chat(3, "steward 3"),
                    ..dispatchrecord::Asker::default()
                },
                persona: None,
                worker: dispatchrecord::Worker {
                    chat: chat(7, "talk"),
                    ..dispatchrecord::Worker::default()
                },
                task: Some("talk".to_owned()),
                place: dispatchrecord::Place::default(),
                brief: "Rotate it.".to_owned(),
                report_owed: true,
            },
            jiff::Timestamp::now(),
        )
        .unwrap();
        let ending = dispatchrecord::Ending {
            report: Some(dispatchrecord::Report {
                outcome: dispatchrecord::Outcome::Done,
                text: "Done.".to_owned(),
                changed: dispatchrecord::Changed {
                    said: Some(format!("Rotated {token} in values.yaml")),
                    ..dispatchrecord::Changed::default()
                },
                rest: Default::default(),
            }),
            usage: None,
        };
        assert!(dispatchrecord::close(&root, &opened.id, ending, jiff::Timestamp::now()).unwrap());
        let record = dispatchrecord::read(&root, &opened.id).expect("it reads");

        assert_eq!(
            said_of(&record).as_deref(),
            Some("Rotated *** in values.yaml")
        );

        // #9770: what a log line calls it.
        assert_eq!(called(&record), "task");
        let moved = Record {
            mode: dispatchrecord::Mode::Handoff,
            ..record
        };
        assert_eq!(called(&moved), "handoff");
    }

    #[test]
    fn the_files_a_task_s_tools_named_are_kept_by_its_chat_and_no_other_s() {
        let touched = Touched::default();
        touched.note("talk", "talk", "workspaces/alpha/api/a.rs".to_owned());
        touched.note("review", "review", "workspaces/alpha/api/b.rs".to_owned());

        let talk = touched.of("talk").expect("heard from");

        assert_eq!(
            talk.paths.into_iter().collect::<Vec<_>>(),
            ["workspaces/alpha/api/a.rs"]
        );
        assert_eq!(touched.of("nobody"), None);
    }

    #[test]
    fn the_cannot_tell_sentence_names_the_number_of_tasks_kept() {
        assert!(
            NOT_KEPT.contains(&format!("more than {} chats", core::CHATS_KEPT)),
            "{NOT_KEPT}"
        );
    }

    /// Open task `session`, asked for by chat `asker`, working in `cwd`.
    fn task(session: u32, asker: u32, name: &str, cwd: &str) -> OpenTask {
        OpenTask {
            session,
            asker,
            working: Working {
                name: name.to_owned(),
                cwd: std::path::PathBuf::from(cwd),
            },
        }
    }

    /// The folders chat `asker`'s tab says, each with its tasks' names, while every chat named
    /// in `tasks` is open.
    fn said(asker: u32, tasks: &[OpenTask]) -> Vec<(String, Vec<String>)> {
        let open: Vec<u32> = tasks
            .iter()
            .flat_map(|task| [task.session, task.asker])
            .collect();
        said_while(asker, tasks, &open)
    }

    /// The folders chat `asker`'s tab says while only the chats in `open` are open.
    fn said_while(asker: u32, tasks: &[OpenTask], open: &[u32]) -> Vec<(String, Vec<String>)> {
        said_by(asker, tasks, open)
            .into_iter()
            .map(|shared| (shared.folder.display().to_string(), shared.tasks))
            .collect()
    }

    #[test]
    fn a_folder_a_session_and_its_task_both_asked_for_tasks_in_is_said_by_the_session_alone() {
        // The operator's screenshot: 'steward 12' asked for #2962 and #3046, #3046 asked for
        // "log watch", and all three work in one folder.
        let tasks = [
            task(20, 12, "#2962", "/nowhere/ws/ai"),
            task(21, 12, "#3046", "/nowhere/ws/ai"),
            task(22, 21, "log watch", "/nowhere/ws/ai"),
        ];

        assert_eq!(
            said(12, &tasks),
            [(
                "/nowhere/ws/ai".to_owned(),
                vec![
                    "#2962".to_owned(),
                    "#3046".to_owned(),
                    "log watch".to_owned()
                ]
            )]
        );
        assert_eq!(said(21, &tasks), [], "the task's own Notice says it again");
        assert_eq!(said(20, &tasks), [], "it asked for no task");
    }

    #[test]
    fn a_chat_further_up_the_chain_that_asked_for_a_task_there_says_it_instead() {
        let tasks = [
            task(10, 1, "a", "/nowhere/x"),
            task(11, 10, "b", "/nowhere/y"),
            task(12, 11, "c", "/nowhere/x"),
        ];

        assert_eq!(said(1, &tasks).len(), 1);
        assert_eq!(said(11, &tasks), [], "chat 1, two steps up, says it");
    }

    #[test]
    fn two_unrelated_chats_whose_tasks_share_a_folder_each_say_it() {
        let tasks = [
            task(10, 1, "a", "/nowhere/x"),
            task(11, 2, "b", "/nowhere/x"),
        ];

        assert_eq!(said(1, &tasks).len(), 1);
        assert_eq!(said(2, &tasks).len(), 1);
    }

    #[test]
    fn a_task_whose_own_tasks_share_a_folder_no_chat_above_it_works_in_says_it() {
        let tasks = [
            task(21, 12, "#3046", "/nowhere/ws/ai"),
            task(30, 21, "one", "/nowhere/ws/b"),
            task(31, 21, "two", "/nowhere/ws/b"),
        ];

        assert_eq!(
            said(21, &tasks),
            [(
                "/nowhere/ws/b".to_owned(),
                vec!["one".to_owned(), "two".to_owned()]
            )]
        );
        assert_eq!(said(12, &tasks), [], "its one task works alone");
    }

    #[test]
    fn a_task_whose_asker_has_closed_says_it_in_its_place() {
        // 'steward 12' was closed and its tasks kept running (EndingChat): no tab draws 12's
        // Notices, so #3046's own tab says the folder its "log watch" shares with #2962.
        let tasks = [
            task(20, 12, "#2962", "/nowhere/ws/ai"),
            task(21, 12, "#3046", "/nowhere/ws/ai"),
            task(22, 21, "log watch", "/nowhere/ws/ai"),
        ];

        assert_eq!(said_while(21, &tasks, &[20, 21, 22]).len(), 1);
        assert_eq!(said_while(21, &tasks, &[12, 20, 21, 22]), []);
    }

    #[test]
    fn a_chain_that_comes_back_on_itself_still_answers() {
        // Not a state the app makes, but the walk must end on it.
        let tasks = [task(1, 2, "a", "/nowhere/x"), task(2, 1, "b", "/nowhere/x")];

        assert!(said(1, &tasks).len() <= 1);
        assert!(said(2, &tasks).len() <= 1);
    }

    #[test]
    fn a_merge_and_a_discard_are_commands_no_link_serves() {
        // The person's acts on a task's branch (#1511): the window invokes them over Tauri's
        // IPC, and the UI RPC a host serves on a link never carries either. Nor the delete of
        // a merged branch whose folder is gone (#1472).
        for command in [
            "task_branch_merge",
            "dispatch_worktree_discard",
            "task_branch_delete",
        ] {
            assert!(
                purlis_session_protocol::ui::WINDOW_ONLY.contains(&command),
                "{command} would be served on a link"
            );
        }
    }
}
