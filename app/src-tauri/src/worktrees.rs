// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The worktree verbs, as the window can reach them.
//!
//! Thin by design: every decision — what may be removed, what may be merged, which paths are
//! this workspace's — lives in `purlis_core::worktree`, and this layer converts. A rule
//! implemented here as well would be a second rule, and the two would drift.
//!
//! **A refusal crosses in the window's words, which the core chose.** The core's refusals are
//! sentences, and each has two: `charter worktree`'s, which names the command-line repair
//! (`--force`, `git -C <clone> …`), and the window's ([`worktree::Refusal::in_window`],
//! [`purlis_core::pieces::NotDeclared::in_window`]), which says it of a branch and its folder
//! (ADR 0072 §4, #989) and leaves the repair to the window's own rows. Nothing here rewords
//! either: no "failed to remove worktree", no error code the UI would then have to translate
//! back into English.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::files::Branch;
use purlis_core::worktree::Note;
use purlis_core::{chatpiece, worktree};

use crate::planes::{PlaneId, Planes};
use crate::taskchanges::BranchMerge;

// What each command was doing, for the sentence a blocking thread that did not finish is
// answered with (`crate::answer`). Every command here runs git, so each runs off the
// window's thread (SC-2, #1007): see `off_the_main_thread.rs`.
const LISTING: &str = "listing the branches";
const REMOVING: &str = "removing the branch";
const DECLARING: &str = "declaring the branch done";
const MERGING: &str = "merging the branch";

/// How long a verb waits for another one on the same repo to finish before it is refused.
const A_TURN_IS_WAITED_FOR_AT_MOST: Duration = Duration::from_secs(10);

/// What a verb says when the repo's turn did not come in time.
const BUSY_REPO: &str = "Another change to this repo's branches is still running. Try again \
                         once it has finished. Nothing was changed.";

/// The repos a mutating verb is working on now, each as its project, workspace and repo.
type Key = (PathBuf, String, String);

/// **One mutating branch verb per repo at a time, in this app** (#1610). Remove, Done, New
/// branch and Merge run off the window's thread (#1007), so two of them on one repo, from two
/// rows, two windows or a double press the window's own hold did not catch, would otherwise
/// run at once, and the second would be refused by git's lock in git's words. Each takes its
/// repo's turn first: a second verb waits for the first to finish, at most
/// [`A_TURN_IS_WAITED_FOR_AT_MOST`], then is refused with [`BUSY_REPO`].
///
/// The names are compared without regard to ASCII case, as a file system that folds case does.
/// The command line and a second app are outside this lock: git's own lock covers them.
struct Turns {
    held: Mutex<Vec<Key>>,
    freed: Condvar,
}

static TURNS: Turns = Turns {
    held: Mutex::new(Vec::new()),
    freed: Condvar::new(),
};

/// A repo's turn, held until it is dropped.
pub(crate) struct Turn(Key);

impl Drop for Turn {
    fn drop(&mut self) {
        let mut held = TURNS.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|key| *key != self.0);
        drop(held);
        TURNS.freed.notify_all();
    }
}

/// Take `repo`'s turn in `workspace` of the project at `plane`, waiting at most `wait` for a
/// verb that holds it.
fn turn_of(plane: &Path, workspace: &str, repo: &str, wait: Duration) -> Result<Turn, String> {
    let key = (
        turn_key(plane),
        workspace.to_ascii_lowercase(),
        repo.to_ascii_lowercase(),
    );
    let until = Instant::now() + wait;
    let mut held = TURNS.held.lock().unwrap_or_else(PoisonError::into_inner);
    while held.contains(&key) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(BUSY_REPO.to_owned());
        }
        held = TURNS
            .freed
            .wait_timeout(held, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    held.push(key.clone());
    Ok(Turn(key))
}

/// The project at `plane` as a turn names it (#1534): as the system resolves it, so a link to
/// it is the same project, and without regard to ASCII case, as a file system that folds case
/// compares it. Two projects that differ only in case on a file system that does not fold it
/// share a turn: they wait for each other, and nothing else.
fn turn_key(plane: &Path) -> PathBuf {
    let real = plane.canonicalize().unwrap_or_else(|_| plane.to_path_buf());
    PathBuf::from(real.to_string_lossy().to_ascii_lowercase())
}

/// [`turn_of`], waiting the usual time.
pub(crate) fn turn(plane: &Path, workspace: &str, repo: &str) -> Result<Turn, String> {
    turn_of(plane, workspace, repo, A_TURN_IS_WAITED_FOR_AT_MOST)
}

/// The piece a chat's directory sits in, against a root the registry has already vouched for.
///
/// Split out from the command for the reason every other verb in this file is: the tests
/// below drive a plane they made, and a `tauri::State<'_, Planes>` is not something a test
/// can hold.
fn piece_of_chat(plane: &Path, cwd: &Path) -> Result<Option<ChatWorktree>, String> {
    let Some(found) = worktree::locate(plane, cwd) else {
        return Ok(None);
    };
    let pieces = worktree::list(plane, &found.workspace, &found.repo)
        .map_err(|refusal| refusal.in_window())?;
    let Some(row) = pieces.into_iter().find(|p| p.piece == found.piece) else {
        // git no longer has a registration for it, though the directory is where a piece
        // goes. Reported as itself rather than as nothing: the row is not a chat working
        // outside every worktree.
        return Ok(Some(ChatWorktree {
            workspace: found.workspace,
            repo: found.repo,
            piece: found.piece,
            branch: None,
            wired: false,
            stale: true,
        }));
    };
    Ok(Some(ChatWorktree {
        workspace: found.workspace,
        repo: found.repo,
        piece: found.piece,
        branch: row.branch,
        wired: row.wired,
        stale: row.prunable.is_some(),
    }))
}

/// One piece, as the window shows it.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct Piece {
    pub piece: String,
    pub path: String,
    pub branch: Option<String>,
    /// What the folder is called: its Repos row's `RowWords.name`, made by the one rule
    /// (`reposmodel::folder_name`, D28.37), which the narrowed head draws (#8804). The window
    /// cleans no name of its own.
    pub name: String,
    /// Whether charter's harness layer is in this tree.
    ///
    /// Since M1.x a worktree charter cuts is wired as it is cut, so `false` now means a tree
    /// cut by plain git, one whose wire did not land, or a plane with no layer to carry. The
    /// row still says so, because a chat in such a tree runs without the plane's ask/deny
    /// rules, without its persona's agents and without `$CHARTER_HARNESS` — and starting one
    /// there is what writes the layer or refuses.
    pub wired: bool,
    /// Set when git still has a registration whose directory is gone.
    pub stale: bool,
    /// What the piece has said: `done`, `abandoned: <reason>`, `silent <age>` for a piece
    /// charter cut that has declared nothing, or empty (charter#368). An age, never a verdict.
    pub said: String,
    /// How long ago purlis cut this branch for a chat that never started in it (#835): a
    /// coarse age, `3d`. `null` for every other branch, among them any made with plain git.
    /// The window only says so; removing it stays the row's own action.
    #[specta(optional)]
    pub unclaimed: Option<String>,
    /// How many files its own folder has uncommitted, changed and untracked alike, as a clone's
    /// row counts them (#1701, #1718): what the Changes icon adds to its clones' count. `null`
    /// where purlis could not read the folder, and for a folder that is gone (`stale`), which
    /// mean "not known" and never "clean".
    #[specta(optional)]
    pub uncommitted: Option<u32>,
    /// Why `uncommitted` is `null` for a folder purlis could not read (#1476): the link check's
    /// sentence where it refused the folder, else git's own first line. `null` where the folder
    /// was read, and for one that is gone (`stale`).
    #[specta(optional)]
    pub unread: Option<String>,
    /// `true` while this folder's state (`uncommitted`, `unread`) is still to come (#5321): the
    /// list's first answer names the folders without reading any of them, and
    /// `worktree_states` reads them. `null` once read, and for a folder that is gone (`stale`),
    /// which has nothing to read.
    #[specta(optional)]
    pub reading: Option<bool>,
}

/// Where a chat is working, when it is working in a piece.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ChatWorktree {
    pub workspace: String,
    pub repo: String,
    pub piece: String,
    pub branch: Option<String>,
    pub wired: bool,
    pub stale: bool,
}

/// The piece a chat's working directory sits in, or `None`.
///
/// Called for every chat the sidebar draws. `worktree::locate` is path arithmetic and spawns
/// nothing; the one git call is the listing, made once per repo and only for chats that are
/// in a piece at all.
// **The fourth command charter-app#127 is about, and the one its title does not name.** The
// other three took the plane as a `String`; this one took a chat's `cwd` and ran
// `plane::resolve` on it — a walk UP from a path the window chose, landing on whatever plane
// that walk happened to reach, which is the same defect arrived at from below. #125 closed the
// identical instance in `workspace_panels`/`workspace_repos`, where the path came from
// `current_dir()` instead of from an argument.
//
// The `cwd` stays, because it is not the plane: it is where a chat is working, and which piece
// that is is arithmetic INSIDE the plane the registry vouched for. A cwd that leaves that plane
// now answers `None` — `worktree::locate` is relative to the root it is given — where before it
// answered about a different plane's worktrees.
#[tauri::command]
#[specta::specta]
pub async fn worktree_of_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    cwd: String,
) -> Result<Option<ChatWorktree>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("worktree_of_chat", LISTING, move || {
        piece_of_chat(&root, Path::new(&cwd))
    })
    .await
}

/// This workspace's pieces for one repo.
// **It names its plane, and the registry vouches for it** (charter-app#127). It used to take
// the root as a `String` and hand it straight to the core, so whatever could reach the command
// chose which directory git ran in. A `PlaneId` has no constructor outside `planes.rs` — a
// caller hands one back, it never spells one — and `held` refuses one this window never
// opened. Not a doc comment, because the generated bindings carry those and this is about the
// Rust.
#[tauri::command]
#[specta::specta]
pub async fn worktree_list(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
) -> Result<Vec<Piece>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("worktree_list", LISTING, move || {
        pieces_of(&root, &workspace, &repo)
    })
    .await
}

/// The listing itself, against a root the registry has already vouched for: each folder by
/// name, none of them read (#5321). What a folder has uncommitted is [`states_of`]'s, asked
/// after this answer, so sixty folders are named as fast as one.
pub(crate) fn pieces_of(plane: &Path, workspace: &str, repo: &str) -> Result<Vec<Piece>, String> {
    let now = jiff::Timestamp::now();
    worktree::list(plane, workspace, repo)
        .map(|pieces| {
            let mut unclaimed =
                purlis_core::pieces::unclaimed(plane, workspace, repo, &pieces, now);
            pieces
                .into_iter()
                .map(|p| Piece {
                    // Its title from where its Repos row takes it (D28.37).
                    name: purlis_core::reposmodel::folder_name(
                        crate::reposmodel::folder_title().as_deref(),
                        p.branch.as_deref(),
                        Some(&p.piece),
                    ),
                    said: purlis_core::pieces::said(plane, workspace, repo, &p.piece, now),
                    unclaimed: unclaimed.remove(&p.piece),
                    uncommitted: None,
                    unread: None,
                    // A folder that is gone has nothing to read.
                    reading: p.prunable.is_none().then_some(true),
                    piece: p.piece,
                    path: p.path.display().to_string(),
                    branch: p.branch,
                    wired: p.wired,
                    stale: p.prunable.is_some(),
                })
                .collect()
        })
        .map_err(|refusal| refusal.in_window())
}

/// One branch folder's state, as `worktree_states` reads it (#5321).
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PieceState {
    pub piece: String,
    /// As [`Piece::uncommitted`].
    #[specta(optional)]
    pub uncommitted: Option<u32>,
    /// As [`Piece::unread`].
    #[specta(optional)]
    pub unread: Option<String>,
    /// Still being read: ask again (H16). Neither of the others is said while it is.
    #[specta(optional)]
    pub reading: Option<bool>,
    /// The refresh this answer belongs to, the same on every folder of one answer: the window
    /// names it when it asks again for the folders still reading (#7667).
    #[specta(optional)]
    pub round: Option<crate::statecache::Round>,
}

/// Every branch folder's state, kept until something in the folder moves and read in the
/// background, so an ask answers what is known and the window asks again for the rest (H16).
static STATES: std::sync::LazyLock<crate::statecache::StateCache> =
    std::sync::LazyLock::new(|| {
        crate::statecache::StateCache::new(|path| counted(purlis_core::repos::state_of(path)))
    });

/// **The app's one StateCache** (M5, R-281): the Repos view's model asks this one, never a
/// second, which would double the watches and the reads.
pub(crate) fn states() -> &'static crate::statecache::StateCache {
    &STATES
}

/// The state of each of this repo's branch folders, asked once `worktree_list` has named them
/// (#5321): what each has uncommitted, or why it could not be read.
///
/// **An answer may be partial** (H16): a folder still being read has `reading` set and nothing
/// else, and the window asks again at once, which waits for the next folder to finish. The
/// whole of 133 folders took 47 s in one answer; the first now comes in about one status's time,
/// and an ask with nothing changed reads nothing.
///
/// **`round` is the refresh an ask continues** (#7667): an ask with none is a new refresh, and
/// reads again what no watch vouches for; one naming the `round` an answer carried is given
/// what that refresh has read. Each ask without a `round` starts a new round, so a window that
/// never names one makes every ask a refresh of its own.
#[tauri::command]
#[specta::specta]
pub async fn worktree_states(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    round: Option<crate::statecache::Round>,
) -> Result<Vec<PieceState>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("worktree_states", LISTING, move || {
        states_of(&root, &workspace, &repo, round)
    })
    .await
}

/// Each branch folder's state as far as it is known, in the listing's order. A folder that is
/// gone is left out: it has nothing to read.
fn states_of(
    plane: &Path,
    workspace: &str,
    repo: &str,
    round: Option<crate::statecache::Round>,
) -> Result<Vec<PieceState>, String> {
    let pieces: Vec<worktree::Piece> = worktree::list(plane, workspace, repo)
        .map_err(|refusal| refusal.in_window())?
        .into_iter()
        .filter(|p| p.prunable.is_none())
        .collect();
    let folders: Vec<crate::statecache::Folder> = pieces
        .iter()
        .map(|p| crate::statecache::Folder {
            path: p.path.clone(),
        })
        .collect();
    let (round, said) = STATES.states(&folders, round);
    Ok(pieces
        .iter()
        .zip(said)
        .map(|(piece, said)| match said {
            Some((uncommitted, unread)) => PieceState {
                piece: piece.piece.clone(),
                uncommitted,
                unread,
                reading: None,
                round: Some(round),
            },
            None => PieceState {
                piece: piece.piece.clone(),
                uncommitted: None,
                unread: None,
                reading: Some(true),
                round: Some(round),
            },
        })
        .collect())
}

/// A folder's uncommitted count from its status read, or why the read failed: the sentence the
/// refusal carries, never "clean" and never nothing (#1476).
fn counted(
    read: Result<purlis_core::repos::TreeState, purlis_core::repos::Unreadable>,
) -> (Option<u32>, Option<String>) {
    match read {
        Ok(state) => (Some(state.tracked.saturating_add(state.untracked)), None),
        Err(unreadable) => (None, Some(unreadable.why)),
    }
}

/// Remove a piece. The refusal is the core's sentence for the window.
///
/// `force` is the operator saying to discard work the guards found — it is never passed on
/// their behalf, and the window asks for it only after showing them what the refusal said.
// Its plane is a `PlaneId` the registry vouches for, like every other command's
// (charter-app#127); see `worktree_list` above. Not a doc comment, for the reason given there.
#[tauri::command]
#[specta::specta]
pub async fn worktree_remove(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
    force: bool,
    clock: tauri::State<'_, crate::sweeper::AppClock>,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    // Who is open, as the project's sweeper reads it (#8005).
    let reading = crate::sweeper::who_is_open(&held, &clock.0);
    // Its removed entry goes to the project's deleting queue (A4.2, D28.34).
    let deleting = held.deleting();
    crate::answer("worktree_remove", REMOVING, move || {
        remove_piece(
            &root,
            &workspace,
            &repo,
            &piece,
            force,
            &|| reading.open_chats(),
            deleting
                .as_deref()
                .map(|queue| queue as &dyn purlis_core::sweep::Later),
        )
    })
    .await
}

/// **The explorer's own Merge and Remove never act on a branch folder purlis cut for a task**
/// (#1534). A task's folder is merged or discarded from its Changes tab, where the guards a
/// task's folder needs hold (`purlis_core::dispatchplace::merge` and `discard`): the commit the
/// person was shown, the task ended and no chat standing in the folder, the brokered route, and
/// only the branch purlis cut. These two have none of them, so a folder the dispatch store
/// holds is refused here with where to go instead, `force` or not, unless it is a finished
/// folder (ADR 0110): its task ended and nothing in it would be lost, removed without `force`.
///
/// The rule is the core's (`dispatchplace::kept_from_the_explorer`), read as `purlis worktree
/// remove` reads it: a record that does not read holds the folder its text names, and names
/// match without regard to case. Two Removes are let through: one whose folder is already
/// gone, and one of an ended task in a repo the brokered route runs no git in.
fn not_a_task_s(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    merging: bool,
    force: bool,
) -> Result<(), String> {
    let no_discard = || no_discard_there(plane, workspace, repo);
    purlis_core::dispatchplace::kept_from_the_explorer(
        plane,
        workspace,
        repo,
        piece,
        merging,
        force,
        no_discard,
        purlis_core::finished::Forge::asking(&purlis_core::finished::merged::of_the_plane(
            plane,
            workspace,
            &purlis_core::forge::Caller::window(),
        )),
    )
    .map_or(Ok(()), Err)
}

/// Whether the brokered route refuses to run git in `repo`'s clone, so a task's Discard there
/// is refused too (`purlis_core::gitbroker::runs_a_program`).
fn no_discard_there(plane: &Path, workspace: &str, repo: &str) -> bool {
    // A name no repo has is refused, as a clone git cannot be run in safely would be.
    let Ok(clone) = purlis_core::repofolder::folder(plane, workspace, repo) else {
        return true;
    };
    purlis_core::worktree::git::isolated(&crate::gitbroker::isolation(), || {
        purlis_core::gitbroker::runs_a_program(&clone).is_err()
    })
}

/// The removal itself, against a root the registry has already vouched for.
fn remove_piece(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    force: bool,
    open: &(dyn Fn() -> purlis_core::dispatchplace::OpenChats + Sync),
    queue: Option<&dyn purlis_core::sweep::Later>,
) -> Result<(), String> {
    let _turn = turn(plane, workspace, repo)?;
    // The removal's steps (A2.4, R-133): the mark under the claims lock, judged again in place,
    // its Removed line; the window deletes no branch. Who is open is the app's reading, as its
    // sweeper reads it, so a chat that stands in the folder keeps it (#8005).
    let isolation = crate::gitbroker::isolation();
    // The finished test `purlis worktree remove` reads, past git's guard where it finds nothing
    // lost (#5476); the window deletes no branch.
    purlis_core::dispatchplace::remove_from_the_explorer(
        plane,
        workspace,
        repo,
        piece,
        force,
        || no_discard_there(plane, workspace, repo),
        purlis_core::finished::Forge::asking(&purlis_core::finished::merged::of_the_plane(
            plane,
            workspace,
            &purlis_core::forge::Caller::window(),
        )),
        &purlis_core::dispatchplace::ExplorerRemove {
            open,
            isolation: &isolation,
            now: jiff::Timestamp::now(),
            queue,
        },
    )
}

/// Declare a piece done, from its row (charter#368).
///
/// The operator speaking for the piece, which is theirs to call: the worker's own `charter
/// worktree done` writes the same line from inside it. Recorded with no session or persona —
/// the window is neither — and this machine's name, so the listing's claimant reads as the
/// host. Refused, in the core's words, for a piece git no longer has.
// Its plane is a `PlaneId` the registry vouches for, like every other command's
// (charter-app#127); see `worktree_list` above. Not a doc comment, for the reason given there.
#[tauri::command]
#[specta::specta]
pub async fn worktree_done(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    crate::answer("worktree_done", DECLARING, move || {
        declare_done(&root, config.as_deref(), &workspace, &repo, &piece)
    })
    .await
}

/// The declaration itself, against a root the registry has already vouched for. `config` is
/// the machine store the device id is read from (FD-25).
fn declare_done(
    plane: &Path,
    config: Option<&Path>,
    workspace: &str,
    repo: &str,
    piece: &str,
) -> Result<(), String> {
    let _turn = turn(plane, workspace, repo)?;
    let who = window(config);
    purlis_core::pieces::declare(
        plane,
        workspace,
        repo,
        piece,
        purlis_core::pieces::Declaration::Done,
        &who,
        jiff::Timestamp::now(),
    )
    .map(|_| ())
    .map_err(|why| why.in_window())
}

/// The window speaking for a piece: no session or persona, this machine's name as the label,
/// and the log named by the device id the store at `config` keeps (FD-25).
fn window(config: Option<&Path>) -> purlis_core::pieces::Who {
    purlis_core::pieces::Who::here(config, None, None)
}

/// Said when a branch was cut but the piece log could not be written.
const UNLOGGED: &str = "purlis could not record that it cut this branch, so it will not say \
                        how long the branch has been quiet.";

/// Log a branch the window cut as `claimed`, and say what there is to say about it in the
/// window's words: what the cut found (ADR 0072 §3), and a log that could not be written.
fn claimed(plane: &Path, config: Option<&Path>, cut: &chatpiece::Cut) -> Vec<String> {
    let mut said: Vec<String> = cut.notes.iter().map(Note::in_window).collect();
    if chatpiece::claim(plane, cut, &window(config), jiff::Timestamp::now()).is_none() {
        said.push(UNLOGGED.to_string());
    }
    said
}

/// The line a chat started on its own branch says first: which branch, in which repo, and what
/// it was cut from (ADR 0072 §4's *`chat-1` in api*). The first-run chat, which no picker
/// asked about, is told this way too.
fn on_branch(cut: &chatpiece::Cut) -> String {
    let from = match &cut.base {
        worktree::Base::Branch(base) => base.clone(),
        worktree::Base::Detached(sha) => format!("commit {}", &sha[..sha.len().min(12)]),
    };
    format!(
        "On branch {} in {}, a branch of its own cut from {from}.",
        cut.branch, cut.repo
    )
}

/// A branch the window cut: the piece it is, and what git calls it (ADR 0072 §4).
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct NewBranch {
    pub piece: String,
    pub path: String,
    pub branch: String,
    /// What the cut found to say — a dirty clone whose changes stayed behind, a layer that did
    /// not land — in the window's words.
    pub warnings: Vec<String>,
}

/// **New branch**, from a repo's row (GL-1): cut a piece off the clone's HEAD and log it
/// `claimed`. It starts nothing. `branch` is the name the operator typed, used exactly or
/// refused; `None` is charter's next free `chat-<n>`.
///
/// Off the main thread: a checkout can take seconds on a large repo, and the window must not
/// freeze for it (GL-1 review S3).
// Its plane is a `PlaneId` the registry vouches for, like every other command's
// (charter-app#127); see `worktree_list` above. Not a doc comment, for the reason given there.
#[tauri::command]
#[specta::specta]
pub async fn worktree_add(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    branch: Option<String>,
) -> Result<NewBranch, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    tauri::async_runtime::spawn_blocking(move || {
        cut_branch(
            &root,
            config.as_deref(),
            &workspace,
            &repo,
            branch.as_deref(),
        )
    })
    .await
    .map_err(|err| format!("purlis could not cut the branch: {err}"))?
}

/// The cut itself, against a root the registry has already vouched for.
pub(crate) fn cut_branch(
    plane: &Path,
    config: Option<&Path>,
    workspace: &str,
    repo: &str,
    branch: Option<&str>,
) -> Result<NewBranch, String> {
    let _turn = turn(plane, workspace, repo)?;
    let naming = match branch {
        Some(typed) => chatpiece::Naming::Exactly(typed.to_string()),
        None => chatpiece::Naming::After(None),
    };
    let cut = chatpiece::cut(plane, workspace, repo, &naming).map_err(|why| why.in_window())?;
    let warnings = claimed(plane, config, &cut);
    Ok(NewBranch {
        piece: cut.piece,
        path: cut.path.display().to_string(),
        branch: cut.branch,
        warnings,
    })
}

/// **A writing chat starts on a branch of its own** (GL-1, ADR 0072 §4).
///
/// When `cwd` is a repo's clone and `new_branch` is set — the picker's default — a piece is cut
/// off the clone's HEAD, named after the chat's `label` or `chat-<n>`, and `start` is handed
/// that piece's directory instead. Anywhere else, or with `new_branch` cleared, `start` is
/// handed `cwd` as it came and nothing is cut.
///
/// Answers what `start` answered and the lines the chat's pane should say: which branch it is
/// on, then what the cut found. **A start that is refused or fails takes its branch back**
/// (`chatpiece::Held`). Nothing has written to it, so git's safe removal takes the folder and
/// the branch, and the refusal the operator reads is the start's own sentence, followed by what
/// could not be taken back if anything. A branch is logged `claimed` only once its chat has
/// started. A crash between the cut and the start is not covered: the release build aborts on
/// a panic, so no cleanup runs and the branch and its folder stay (see `chatpiece::Held`); the
/// listing then says the branch is unclaimed, and how long it has been (#835).
///
/// The app's starts call [`on_a_branch_as`] since W15 (the picker's start names its branch either
/// way); this form is its tests'.
#[cfg(test)]
pub fn on_a_branch<T>(
    plane: &Path,
    config: Option<&Path>,
    cwd: Option<&Path>,
    label: Option<&str>,
    new_branch: bool,
    start: impl FnOnce(Option<PathBuf>) -> Result<T, String>,
) -> Result<(T, Vec<String>), String> {
    on_a_branch_cut(plane, config, cwd, label, new_branch, |cwd, _| start(cwd))
}

/// [`on_a_branch`], with `start` also handed the branch it cut, when it cut one: what a caller
/// needs to say what the branch was cut from (the first task's diff, FR-28).
pub fn on_a_branch_cut<T>(
    plane: &Path,
    config: Option<&Path>,
    cwd: Option<&Path>,
    label: Option<&str>,
    new_branch: bool,
    start: impl FnOnce(Option<PathBuf>, Option<&chatpiece::Cut>) -> Result<T, String>,
) -> Result<(T, Vec<String>), String> {
    let naming = chatpiece::Naming::After(label.map(str::to_string));
    on_a_branch_as(plane, config, cwd, naming, new_branch, start)
}

/// [`on_a_branch_cut`], with the branch named by `naming`: what "Start a chat on this" (W15)
/// cuts under the name W14 gives an issue's branch, exactly (`chatpiece::Naming::Exactly`).
///
/// **A branch named exactly is always cut**: where `cwd` is no repo's clone, the start is
/// refused, never made in `cwd` on whatever branch it is on, and the named branch, once taken,
/// is a refusal too (`chatpiece::cut`), so a second start under it starts nothing.
pub fn on_a_branch_as<T>(
    plane: &Path,
    config: Option<&Path>,
    cwd: Option<&Path>,
    naming: chatpiece::Naming,
    new_branch: bool,
    start: impl FnOnce(Option<PathBuf>, Option<&chatpiece::Cut>) -> Result<T, String>,
) -> Result<(T, Vec<String>), String> {
    let clone = cwd
        .filter(|_| new_branch)
        .and_then(|at| chatpiece::clone_at(plane, at));
    let Some((workspace, repo)) = clone else {
        if let (chatpiece::Naming::Exactly(branch), true) = (&naming, new_branch) {
            return Err(format!(
                "The chat did not start: the branch {branch} is cut only in a repo's clone, and {} is not one.",
                cwd.map_or_else(|| "no folder".to_owned(), |at| at.display().to_string())
            ));
        }
        return start(cwd.map(Path::to_path_buf), None).map(|started| (started, Vec::new()));
    };
    // The cut and its taking back each take the repo's turn, as the window's own branch verbs
    // do (#1534), so neither runs beside a Remove or a Merge of the same repo; the chat's start
    // runs without it, so a slow start keeps no verb waiting.
    let cut = {
        let _turn = purlis_core::opening::phase("repo_turn", || turn(plane, &workspace, &repo))?;
        purlis_core::opening::phase("branch_cut", || {
            chatpiece::cut(plane, &workspace, &repo, &naming)
        })
        .map_err(|why| why.in_window())?
    };
    let held = chatpiece::Held::new(plane, cut);
    match start(Some(held.cut().path.clone()), Some(held.cut())) {
        Ok(started) => {
            let cut = held.keep();
            let mut said = vec![on_branch(&cut)];
            said.extend(claimed(plane, config, &cut));
            Ok((started, said))
        }
        Err(refused) => match taken_back(plane, &workspace, &repo, held) {
            (_, Ok(chatpiece::Undone::Gone)) => Err(refused),
            (cut, Ok(chatpiece::Undone::BranchKept)) => Err(format!(
                "{refused}\nIts folder was taken back, and git kept the branch {} in {}.",
                cut.branch, cut.repo
            )),
            (cut, Err(kept)) => Err(format!(
                "{refused}\nThe branch {} cut for it in {} could not be taken back: {}",
                cut.branch,
                cut.repo,
                kept.in_window()
            )),
        },
    }
}

/// `held` taken back in its repo's turn (#1534), waited for as long as any verb waits. A turn
/// that never comes takes it back all the same, with git's own lock beside it, rather than leave
/// the branch behind.
fn taken_back(
    plane: &Path,
    workspace: &str,
    repo: &str,
    held: chatpiece::Held<'_>,
) -> (chatpiece::Cut, Result<chatpiece::Undone, worktree::Refusal>) {
    let _turn = turn(plane, workspace, repo);
    held.take_back()
}

/// What a merge did, for the window to report.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct Merged {
    pub branch: String,
    pub was: String,
    pub now: String,
}

/// What merging the branch folder `piece` would land (#11264), for the question the window asks
/// before it merges. Reads and changes nothing. Refused where the merge would be for a reason
/// already visible: a task's own folder, a change's branch, a folder on no branch.
// Its plane is a `PlaneId`, as `worktree_merge`'s is.
#[tauri::command]
#[specta::specta]
pub(crate) async fn worktree_merge_question(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<BranchMerge, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "worktree_merge_question",
        "reading what the branch would land",
        move || merge_asked(&root, &workspace, &repo, &piece),
    )
    .await
}

/// Land a piece in its clone, fast-forward only, where it is still what `seen` says the person
/// was shown. Never pushes.
// Its plane is a `PlaneId` the registry vouches for, like every other command's
// (charter-app#127); see `worktree_list` above. Not a doc comment, for the reason given there.
#[tauri::command]
#[specta::specta]
pub(crate) async fn worktree_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
    seen: BranchMerge,
) -> Result<Merged, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("worktree_merge", MERGING, move || {
        merge_seen(&root, &workspace, &repo, &piece, &seen)
    })
    .await
}

/// What a merge of `piece` would land, read now.
fn merge_asked(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
) -> Result<BranchMerge, String> {
    not_a_task_s(plane, workspace, repo, piece, true, false)?;
    let read = worktree::merge_asked(plane, workspace, repo, piece)
        .map_err(|refusal| refusal.in_window())?;
    let apart = crate::piecefiles::ahead_behind_of(plane, Branch::piece(workspace, repo, piece))?;
    Ok(BranchMerge {
        task: None,
        repo: repo.to_owned(),
        branch: read.branch,
        into: apart.base,
        tip: read.tip,
        ahead: apart.ahead,
        behind: apart.behind,
        uncommitted: read.uncommitted,
    })
}

/// **The merge the window's yes asks for** (#11264), where what the folder would land is still
/// what `seen` says the person was shown: read again and compared in the repo's turn, and the
/// commit shown is what lands, whatever the branch points at by the time git runs.
fn merge_seen(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    seen: &BranchMerge,
) -> Result<Merged, String> {
    let _turn = turn(plane, workspace, repo)?;
    if merge_asked(plane, workspace, repo, piece)? != *seen {
        return Err(
            "What that branch would land has changed since you were asked, so nothing was \
             merged. Press Merge again to see what would land now."
                .to_owned(),
        );
    }
    landed(plane, workspace, repo, piece, Some(&seen.tip))
}

/// The merge itself, against a root the registry has already vouched for, with the repo's turn
/// held and the piece known to be no task's.
fn landed(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    commit: Option<&str>,
) -> Result<Merged, String> {
    worktree::merge_at(plane, workspace, repo, piece, commit)
        .map(|m| Merged {
            branch: m.branch,
            was: m.was,
            now: m.now,
        })
        .map_err(|refusal| refusal.in_window())
}

/// A merge of whatever the branch is at, for the tests of what a merge refuses: the window
/// merges through `worktree_merge` alone.
#[cfg(test)]
pub(crate) fn merge_piece(
    plane: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
) -> Result<Merged, String> {
    let _turn = turn(plane, workspace, repo)?;
    not_a_task_s(plane, workspace, repo, piece, true, false)?;
    landed(plane, workspace, repo, piece, None)
}

#[cfg(test)]
mod tests;
