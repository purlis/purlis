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

use purlis_core::worktree::Note;
use purlis_core::{chatpiece, worktree};

use crate::planes::{PlaneId, Planes};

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
struct Turn(Key);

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
fn turn(plane: &Path, workspace: &str, repo: &str) -> Result<Turn, String> {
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
fn pieces_of(plane: &Path, workspace: &str, repo: &str) -> Result<Vec<Piece>, String> {
    let now = jiff::Timestamp::now();
    worktree::list(plane, workspace, repo)
        .map(|pieces| {
            let mut unclaimed =
                purlis_core::pieces::unclaimed(plane, workspace, repo, &pieces, now);
            pieces
                .into_iter()
                .map(|p| Piece {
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
    crate::answer("worktree_remove", REMOVING, move || {
        remove_piece(&root, &workspace, &repo, &piece, force, &|| {
            reading.open_chats()
        })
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
fn cut_branch(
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
    let clone = cwd
        .filter(|_| new_branch)
        .and_then(|at| chatpiece::clone_at(plane, at));
    let Some((workspace, repo)) = clone else {
        return start(cwd.map(Path::to_path_buf), None).map(|started| (started, Vec::new()));
    };
    let naming = chatpiece::Naming::After(label.map(str::to_string));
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

/// Land a piece in its clone, fast-forward only. Never pushes.
// Its plane is a `PlaneId` the registry vouches for, like every other command's
// (charter-app#127); see `worktree_list` above. Not a doc comment, for the reason given there.
#[tauri::command]
#[specta::specta]
pub async fn worktree_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<Merged, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("worktree_merge", MERGING, move || {
        merge_piece(&root, &workspace, &repo, &piece)
    })
    .await
}

/// The merge itself, against a root the registry has already vouched for.
fn merge_piece(plane: &Path, workspace: &str, repo: &str, piece: &str) -> Result<Merged, String> {
    let _turn = turn(plane, workspace, repo)?;
    not_a_task_s(plane, workspace, repo, piece, true, false)?;
    worktree::merge(plane, workspace, repo, piece)
        .map(|m| Merged {
            branch: m.branch,
            was: m.was,
            now: m.now,
        })
        .map_err(|refusal| refusal.in_window())
}

#[cfg(test)]
mod tests {
    use super::*;
    use purlis_core::dispatchplace::OpenChats;

    /// The states as the window gets them: asked again, at once, each folder taken from the
    /// first answer that has it, until every folder has one.
    fn all_states(plane: &Path, workspace: &str, repo: &str) -> Vec<PieceState> {
        let mut got: Vec<Option<PieceState>> = Vec::new();
        let mut round = None;
        loop {
            let states = states_of(plane, workspace, repo, round).unwrap();
            round = states.first().and_then(|s| s.round);
            got.resize_with(states.len(), || None);
            for (slot, state) in got.iter_mut().zip(states) {
                if slot.is_none() && state.reading.is_none() {
                    *slot = Some(state);
                }
            }
            if got.iter().all(Option::is_some) {
                return got.into_iter().flatten().collect();
            }
        }
    }

    /// #1476: a branch folder the link check refused carries its sentence beside its unknown
    /// count, and one that read carries its count and no reason.
    #[test]
    fn a_folder_that_did_not_read_says_why_beside_its_unknown_count() {
        let why = purlis_core::worktree::link::CHANGED;
        let refused = counted(Err(purlis_core::repos::Unreadable {
            path: "/p/.worktrees/thing/piece".to_owned(),
            why: why.to_owned(),
        }));
        assert_eq!(refused, (None, Some(why.to_owned())));

        let read = counted(Ok(purlis_core::repos::TreeState {
            head: purlis_core::repos::Head::Branch("piece".to_owned()),
            upstream: None,
            ahead: 0,
            behind: 0,
            tracked: 2,
            untracked: 1,
        }));
        assert_eq!(read, (Some(3), None));
    }

    /// A plane with a clone and one piece in it.
    fn plane() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
        let clone = root.join("workspaces/alpha/thing");
        std::fs::create_dir_all(&clone).unwrap();
        // Through `git`, which checks the exit status and never signs: a fixture whose setup
        // failed must not pass for a plane, and the developer's signer must not be asked.
        git(&clone, &["init", "-q", "-b", "main", "."]);
        git(&clone, &["config", "user.email", "t@e.invalid"]);
        git(&clone, &["config", "user.name", "t"]);
        git(&clone, &["config", "commit.gpgsign", "false"]);
        std::fs::write(clone.join("README.md"), "one\n").unwrap();
        git(&clone, &["add", "-A"]);
        git(&clone, &["commit", "-q", "-m", "one"]);
        (dir, root, clone)
    }

    #[test]
    fn two_verbs_on_one_repo_run_one_at_a_time() {
        // #1610: the second waits for the first to finish, then goes.
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let plane = dir.path().to_path_buf();
        let first = turn(&plane, "alpha", "thing").unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let second = {
            let (plane, running) = (plane.clone(), Arc::clone(&running));
            std::thread::spawn(move || {
                let _turn = turn(&plane, "Alpha", "THING").unwrap();
                running.load(Ordering::SeqCst)
            })
        };
        std::thread::sleep(Duration::from_millis(200));
        running.store(false, Ordering::SeqCst);
        drop(first);
        assert!(
            !second.join().unwrap(),
            "the second ran only once the first had finished"
        );
        // Another repo, workspace or project is never kept waiting.
        let _held = turn(&plane, "alpha", "thing").unwrap();
        let other = tempfile::tempdir().unwrap();
        for (plane, workspace, repo) in [
            (plane.as_path(), "alpha", "other"),
            (plane.as_path(), "beta", "thing"),
            (other.path(), "alpha", "thing"),
        ] {
            turn_of(plane, workspace, repo, Duration::ZERO).expect("not this repo's turn");
        }
    }

    #[cfg(unix)]
    #[test]
    fn one_project_spelled_two_ways_has_one_turn_per_repo() {
        // #1534: the turn is keyed by the project as the system resolves it, without regard to
        // case, so a link to the project or its path typed in another case is the same repo.
        let dir = tempfile::tempdir().unwrap();
        let plane = std::fs::canonicalize(dir.path()).unwrap().join("Project");
        std::fs::create_dir_all(&plane).unwrap();
        let link = plane.with_file_name("by-a-link");
        std::os::unix::fs::symlink(&plane, &link).unwrap();
        let _held = turn(&plane, "alpha", "thing").unwrap();

        let shouted = PathBuf::from(plane.display().to_string().to_ascii_uppercase());
        for spelling in [link.as_path(), shouted.as_path()] {
            let refused = turn_of(spelling, "alpha", "thing", Duration::ZERO)
                .err()
                .unwrap_or_else(|| panic!("{} had a turn of its own", spelling.display()));
            assert_eq!(refused, BUSY_REPO);
        }
    }

    #[test]
    fn a_branch_cut_for_a_chat_waits_for_the_repo_s_turn_and_does_not_hold_it_while_the_chat_starts()
     {
        // #1534: the cut takes the repo's turn, as the window's own New branch does, so it never
        // runs beside a Remove or a Merge of the same repo; the chat's start runs without it.
        let (_dir, root, clone) = plane();
        let held = turn(&root, "alpha", "thing").unwrap();
        let started = {
            let (root, clone) = (root.clone(), clone.clone());
            std::thread::spawn(move || {
                on_a_branch(&root, None, Some(&clone), Some("check"), true, |cwd| {
                    // The turn is free while the chat starts.
                    turn_of(&root, "alpha", "thing", Duration::ZERO).map(|_| cwd)
                })
            })
        };
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            !started.is_finished(),
            "the cut ran beside a verb holding the repo"
        );
        drop(held);
        let (cwd, _) = started.join().unwrap().expect("started");
        assert!(cwd.is_some_and(|cwd| cwd.starts_with(root.join("workspaces/alpha/.worktrees"))));
    }

    #[test]
    fn a_verb_whose_repo_stays_busy_is_refused_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let _held = turn(dir.path(), "alpha", "thing").unwrap();

        let refused = turn_of(dir.path(), "alpha", "thing", Duration::from_millis(50))
            .err()
            .expect("still busy");

        assert_eq!(refused, BUSY_REPO);
        in_the_windows_words(&refused);
    }

    #[test]
    fn a_chat_outside_every_worktree_has_none() {
        let (_dir, root, clone) = plane();

        let seen = piece_of_chat(&root, &clone).unwrap();

        assert!(seen.is_none(), "the shared clone is not a piece");
    }

    #[test]
    fn a_chat_in_a_piece_reports_its_branch_and_that_the_layer_is_there() {
        let (_dir, root, _clone) = plane();
        // A plane with something to carry. Without it `want` is empty, charter writes
        // nothing, and this would assert `wired` against a plane that has no layer at all —
        // a test that passes whatever the wire does.
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        std::fs::write(
            root.join(".claude/settings.json"),
            "{\"env\": {\"CHARTER_HARNESS\": \"claude-code\"}}\n",
        )
        .unwrap();
        let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();

        let seen = piece_of_chat(&root, &added.path)
            .unwrap()
            .expect("a chat in a piece has one");

        assert_eq!(seen.piece, "piece");
        assert_eq!(seen.branch.as_deref(), Some("piece"));
        assert!(
            seen.wired,
            "a worktree charter cut carries the plane's layer (M1.x, closing ADR 0027's gap)"
        );
        assert!(!seen.stale);
    }

    #[test]
    fn a_piece_of_another_plane_is_no_piece_of_this_one() {
        // **charter-app#127, in the shape that caused it.** The command used to take the
        // chat's `cwd` alone and walk UP from it (`plane::resolve`), so the plane it answered
        // about was whatever that walk landed on — never the project whose sidebar was
        // asking. With project tabs (#125) the window holds several planes at once, so a chat
        // working in one of them would have been reported as a piece of another's repo.
        //
        // Now the plane is the one the registry vouched for and the `cwd` is only arithmetic
        // inside it, so the answer is `None`: this plane has no such piece.
        let (_dir, root, _clone) = plane();
        let (_other_dir, other, _other_clone) = plane();
        let added = worktree::add(&other, "alpha", "thing", "piece", None).unwrap();

        assert!(
            piece_of_chat(&other, &added.path).unwrap().is_some(),
            "the plane it belongs to does have it — without this the next line passes \
             against a command that answers None for everything"
        );
        assert!(
            piece_of_chat(&root, &added.path).unwrap().is_none(),
            "a chat in another project's worktree was reported as a piece of this one"
        );
    }

    #[test]
    fn a_worktree_cut_by_plain_git_still_reads_unwired() {
        // The label is derived from the tree, not from what charter remembers doing, so it is
        // still the honest answer for a tree charter did not wire.
        let (_dir, root, clone) = plane();
        let by_hand = root.join("workspaces/alpha/.worktrees/thing/hand");
        std::fs::create_dir_all(by_hand.parent().unwrap()).unwrap();
        purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(["worktree", "add", "-q", "-b", "hand"])
                .arg(&by_hand),
        )
        .unwrap();

        let seen = piece_of_chat(&root, &by_hand)
            .unwrap()
            .expect("a chat in a piece has one");

        assert!(!seen.wired);
    }

    /// Whether `said` is in the window's words: of a branch and its folder, never of a
    /// worktree, and with no command-line repair in it (#989, ADR 0072 §4).
    fn in_the_windows_words(said: &str) {
        for word in ["worktree", "git -C", "--force"] {
            assert!(
                !said.to_lowercase().contains(&word.to_lowercase()),
                "the window was handed {word:?}: {said}"
            );
        }
    }

    #[test]
    fn a_removal_is_refused_in_the_windows_words_and_removes_nothing() {
        // The removal's steps keep a folder that is not finished (A2.4, #8020), and the window
        // says what kept it, in its own words: no `--force`, since the window's answer to the
        // refusal is its discard row, not a flag.
        let (_dir, root, _clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
        std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

        let through = remove_piece(&root, "alpha", "thing", "piece", false, &OpenChats::nobody)
            .expect_err("a dirty piece is refused");

        assert!(through.contains("uncommitted"), "{through}");
        assert!(
            through.contains("wip.txt"),
            "it names what kept it: {through}"
        );
        assert!(through.contains("Nothing was removed"), "{through}");
        assert!(!through.contains("--force"), "{through}");
        in_the_windows_words(&through);
        assert!(added.path.is_dir(), "and nothing was removed");
        in_the_windows_words(
            &remove_piece(&root, "alpha", "thing", "nope", false, &OpenChats::nobody)
                .expect_err("no such piece"),
        );
    }

    #[test]
    fn a_merge_is_refused_in_the_windows_words() {
        let (_dir, root, _clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
        std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

        let dirty = merge_piece(&root, "alpha", "thing", "piece").expect_err("a dirty piece");
        assert!(dirty.contains("uncommitted"), "{dirty}");
        in_the_windows_words(&dirty);
        let missing = merge_piece(&root, "alpha", "thing", "nope").expect_err("no such piece");
        assert!(
            missing.contains("no branch folder called 'nope'"),
            "{missing}"
        );
        in_the_windows_words(&missing);
    }

    /// A dispatch record that names branch folder `piece` of `thing` in `alpha` as its
    /// worktree, for a task called `check the queue` that is still running. Answers its id.
    fn a_task_in(root: &Path, piece: &str) -> String {
        use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
        let chat = |n: u32, name: &str| ChatRef {
            chat: n,
            id: None,
            name: name.to_owned(),
            persona: None,
        };
        let opening = Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: chat(3, "steward 3"),
                ..Default::default()
            },
            persona: None,
            worker: Worker {
                chat: chat(7, "devops 7"),
                ..Default::default()
            },
            task: Some("check the queue".to_owned()),
            place: Place {
                workspace: Some("alpha".to_owned()),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: "thing".to_owned(),
                    piece: piece.to_owned(),
                    branch: Some(piece.to_owned()),
                    removed: None,
                    kept: Vec::new(),
                }),
            },
            brief: "b".to_owned(),
            report_owed: true,
        };
        dispatchrecord::open(root, opening, jiff::Timestamp::now())
            .unwrap()
            .id
    }

    #[test]
    fn a_task_s_branch_folder_is_merged_and_discarded_from_its_changes_and_not_here() {
        // #1534: the explorer's own Merge and Remove have none of the guards a task's folder
        // needs, so a folder a dispatch record names is refused with where to go instead.
        let (_dir, root, clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
        std::fs::write(added.path.join("work.txt"), "work\n").unwrap();
        git(&added.path, &["add", "-A"]);
        git(&added.path, &["commit", "-q", "-m", "work"]);
        a_task_in(&root, "check");

        let merged = merge_piece(&root, "alpha", "thing", "check").unwrap_err();
        assert_eq!(
            merged,
            purlis_core::dispatchplace::left_to_its_task("check the queue", "check", true)
        );
        in_the_windows_words(&merged);
        // A Remove not forced says why the folder is not finished (ADR 0110); a forced one is
        // left to the task's Changes tab, finished or not.
        let removed =
            remove_piece(&root, "alpha", "thing", "check", false, &OpenChats::nobody).unwrap_err();
        assert!(
            removed.contains("not finished: its task has not ended"),
            "{removed}"
        );
        assert!(removed.contains("Changes tab"), "{removed}");
        in_the_windows_words(&removed);
        let removed =
            remove_piece(&root, "alpha", "thing", "check", true, &OpenChats::nobody).unwrap_err();
        assert_eq!(
            removed,
            purlis_core::dispatchplace::left_to_its_task("check the queue", "check", false)
        );
        in_the_windows_words(&removed);
        assert!(added.path.is_dir(), "nothing was removed");
        assert!(!clone.join("work.txt").exists(), "nothing was merged");

        // A branch folder no record names is the explorer's, as before.
        worktree::add(&root, "alpha", "thing", "mine", None).unwrap();
        remove_piece(&root, "alpha", "thing", "mine", false, &OpenChats::nobody)
            .expect("not a task's");
    }

    #[test]
    fn the_explorer_reads_the_dispatch_store_as_purlis_worktree_remove_does() {
        // #1534: a record that does not read still holds the folder its text names, and a name
        // typed in another case is the same folder where the file system folds case.
        let (_dir, root, clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
        std::fs::write(added.path.join("work.txt"), "work\n").unwrap();
        git(&added.path, &["add", "-A"]);
        git(&added.path, &["commit", "-q", "-m", "work"]);
        let id = a_task_in(&root, "check");
        #[cfg(target_os = "macos")]
        assert!(
            remove_piece(&root, "ALPHA", "Thing", "CHECK", true, &OpenChats::nobody)
                .unwrap_err()
                .contains("Changes tab"),
            "a case variant of a task's folder is the task's"
        );

        let file = purlis_core::dispatchrecord::dir(&root).join(format!("{id}.json"));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, &text[..text.find("\"brief\"").unwrap()]).unwrap();

        let merged = merge_piece(&root, "alpha", "thing", "check").unwrap_err();
        assert!(merged.contains("cannot read"), "{merged}");
        assert!(merged.contains(&id), "{merged}");
        assert!(merged.ends_with("Nothing was merged."), "{merged}");
        in_the_windows_words(&merged);
        for force in [false, true] {
            let removed = remove_piece(&root, "alpha", "thing", "check", force, &OpenChats::nobody)
                .unwrap_err();
            assert!(removed.contains(&id), "{removed}");
            assert!(removed.ends_with("Nothing was removed."), "{removed}");
            in_the_windows_words(&removed);
        }
        assert!(added.path.join("work.txt").is_file(), "nothing was removed");
        assert!(!clone.join("work.txt").exists(), "nothing was merged");
    }

    #[test]
    fn a_task_s_folder_that_is_already_gone_can_still_be_cleared_from_the_explorer() {
        let (_dir, root, _clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
        a_task_in(&root, "check");
        std::fs::remove_dir_all(&added.path).unwrap();

        let removed = remove_piece(&root, "alpha", "thing", "check", false, &OpenChats::nobody);

        assert!(
            !removed
                .as_ref()
                .is_err_and(|why| why.contains("Changes tab")),
            "a stale registration is the core's to answer: {removed:?}"
        );
        assert!(
            merge_piece(&root, "alpha", "thing", "check")
                .unwrap_err()
                .contains("Changes tab")
        );
    }

    #[test]
    fn an_ended_task_s_folder_in_a_repo_purlis_runs_no_git_in_is_kept_naming_the_way_out() {
        // The explorer's Remove takes the removal's steps (A2.4), whose git runs only in a
        // checked clone: where the repo's own git settings name a program, it is refused (fail
        // closed), and its sentence names the key and the way out.
        let (_dir, root, clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "check", None).unwrap();
        let id = a_task_in(&root, "check");
        git(&clone, &["config", "filter.lfs.clean", "cat"]);
        assert!(
            remove_piece(&root, "alpha", "thing", "check", false, &OpenChats::nobody)
                .unwrap_err()
                .contains("Changes tab"),
            "a running task's folder stays the task's"
        );

        purlis_core::dispatchrecord::close(
            &root,
            &id,
            purlis_core::dispatchrecord::Ending {
                report: None,
                usage: None,
            },
            jiff::Timestamp::now(),
        )
        .unwrap();

        let kept = remove_piece(&root, "alpha", "thing", "check", false, &OpenChats::nobody)
            .expect_err("no git runs in a repo whose settings name a program");
        assert!(kept.contains("filter.lfs.clean"), "{kept}");
        assert!(kept.contains("your own terminal"), "{kept}");
        assert!(kept.contains("Nothing was removed"), "{kept}");
        assert!(added.path.is_dir(), "and nothing was removed");
        assert!(
            merge_piece(&root, "alpha", "thing", "check").is_err(),
            "and a merge is still never the explorer's"
        );
    }

    #[test]
    fn a_listing_is_refused_in_the_windows_words() {
        let (_dir, root, _clone) = plane();

        let refused = pieces_of(&root, "alpha", "nothing-here").expect_err("no such clone");

        assert!(refused.contains("nothing-here"), "{refused}");
        in_the_windows_words(&refused);
    }

    #[test]
    fn each_branch_row_counts_the_files_its_own_folder_has_uncommitted() {
        // #1701 line 3 / #1718: the Changes icon counts a branch folder's uncommitted files as
        // well as its clone's, so each row carries its own folder's count, changed and
        // untracked alike, and none from the clone it was cut from.
        let (_dir, root, clone) = plane();
        worktree::add(&root, "alpha", "thing", "clean", None).unwrap();
        worktree::add(&root, "alpha", "thing", "busy", None).unwrap();
        std::fs::write(clone.join("README.md"), "the clone's own change\n").unwrap();
        let busy = PathBuf::from(
            pieces_of(&root, "alpha", "thing")
                .unwrap()
                .into_iter()
                .find(|row| row.piece == "busy")
                .expect("the busy row")
                .path,
        );
        std::fs::write(busy.join("README.md"), "changed\n").unwrap();
        std::fs::write(busy.join("new.txt"), "untracked\n").unwrap();

        let counts: Vec<(String, Option<u32>)> = all_states(&root, "alpha", "thing")
            .into_iter()
            .map(|row| (row.piece, row.uncommitted))
            .collect();

        assert!(counts.contains(&("busy".to_owned(), Some(2))), "{counts:?}");
        assert!(
            counts.contains(&("clean".to_owned(), Some(0))),
            "{counts:?}"
        );
    }

    #[test]
    fn a_piece_declared_done_from_its_row_says_so_on_the_row() {
        let (_dir, root, _clone) = plane();
        worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
        assert_eq!(
            pieces_of(&root, "alpha", "thing").unwrap()[0].said,
            "",
            "cut by the core directly, so nothing claimed it and nothing is silent"
        );

        declare_done(&root, None, "alpha", "thing", "piece").unwrap();

        assert_eq!(pieces_of(&root, "alpha", "thing").unwrap()[0].said, "done");
        let refused = declare_done(&root, None, "alpha", "thing", "nope").unwrap_err();
        assert!(
            refused.contains("no branch folder called 'nope'"),
            "{refused}"
        );
        in_the_windows_words(&refused);
    }

    #[test]
    fn a_branch_cut_for_a_chat_that_never_started_says_so_on_its_row_and_stays() {
        let (_dir, root, clone) = plane();
        // Cut and never claimed, as a crash between the cut and the start leaves it.
        let added = worktree::add(&root, "alpha", "thing", "chat-1", None).unwrap();
        // A cut is dated by its branch's reflog, and by the tree's `.git` file only where there
        // is none (#835): both are aged, as a cut three days old has them.
        let three_days_ago = |tree: &Path, branch: &str| {
            let ago = std::time::Duration::from_secs(3 * 86400);
            std::fs::File::options()
                .write(true)
                .open(tree.join(".git"))
                .unwrap()
                .set_modified(std::time::SystemTime::now() - ago)
                .unwrap();
            let reflog = clone.join(".git/logs/refs/heads").join(branch);
            let text = std::fs::read_to_string(&reflog).unwrap();
            let (first, rest) = text.split_once('\n').unwrap();
            let (head, message) = first.split_once('\t').unwrap();
            assert!(message.starts_with("branch: Created from"), "{first}");
            let mut fields: Vec<&str> = head.rsplitn(3, ' ').collect();
            let seconds = (jiff::Timestamp::now() - jiff::SignedDuration::try_from(ago).unwrap())
                .as_second()
                .to_string();
            fields[1] = &seconds;
            fields.reverse();
            std::fs::write(&reflog, format!("{}\t{message}\n{rest}", fields.join(" "))).unwrap();
        };
        three_days_ago(&added.path, &added.branch);

        let listed = pieces_of(&root, "alpha", "thing").unwrap();

        assert_eq!(listed[0].unclaimed.as_deref(), Some("3d"));
        let row = serde_json::to_value(&listed[0]).unwrap();
        assert_eq!(row["unclaimed"], "3d", "{row}");
        assert!(added.path.is_dir() && has_branch(&clone, "chat-1"));

        // A chat started on a branch of its own is claimed, and its row carries no such word,
        // however old the branch.
        let (started, _) = on_a_branch(&root, None, Some(&clone), None, true, started_in).unwrap();
        let chat_2_branch = pieces_of(&root, "alpha", "thing")
            .unwrap()
            .into_iter()
            .find(|p| p.piece == "chat-2")
            .and_then(|p| p.branch)
            .expect("chat-2 is on a branch");
        three_days_ago(&started.unwrap(), &chat_2_branch);
        let claimed = pieces_of(&root, "alpha", "thing").unwrap();
        let chat_2 = claimed.iter().find(|p| p.piece == "chat-2").unwrap();
        assert_eq!(chat_2.unclaimed, None);
        assert!(serde_json::to_value(chat_2).unwrap()["unclaimed"].is_null());
    }

    /// How many branch folders the slow-repo tests cut: about what the person had when the
    /// list took 21.5 s (#5321).
    const MANY: usize = 60;

    /// A plane whose clone has [`MANY`] branch folders, each far behind an upstream, so that
    /// reading one folder's state (`git status --branch` counts behind) costs about a fifth of
    /// a second, as a large real repo's does. The folders' names, in order.
    fn a_plane_of_slow_folders() -> (tempfile::TempDir, PathBuf, PathBuf, Vec<String>) {
        let (dir, root, clone) = plane();
        // 50,000 empty commits on `far`, through fast-import: well under a second to make.
        let stream = dir.path().join("far.stream");
        let mut text = String::from(
            "commit refs/heads/far\ncommitter t <t@e.invalid> 0 +0000\ndata 1\nx\nfrom refs/heads/main\n\n",
        );
        for at in 1..50_000 {
            text.push_str(&format!(
                "commit refs/heads/far\ncommitter t <t@e.invalid> {at} +0000\ndata 1\nx\n\n"
            ));
        }
        std::fs::write(&stream, text).unwrap();
        let imported = purlis_core::forklock::spawn(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(["fast-import", "--quiet"])
                .stdin(std::fs::File::open(&stream).unwrap()),
        )
        .unwrap()
        .wait()
        .unwrap();
        assert!(imported.success(), "fast-import: {imported:?}");
        let names: Vec<String> = (0..MANY).map(|n| format!("folder-{n:02}")).collect();
        let mut upstreams = String::new();
        for name in &names {
            worktree::add(&root, "alpha", "thing", name, None).unwrap();
            upstreams.push_str(&format!(
                "[branch \"{name}\"]\n\tremote = .\n\tmerge = refs/heads/far\n"
            ));
        }
        let config = clone.join(".git/config");
        let mut was = std::fs::read_to_string(&config).unwrap();
        was.push_str(&upstreams);
        std::fs::write(&config, was).unwrap();
        (dir, root, clone, names)
    }

    /// #5321: with many branch folders, each slow to read, the list's first answer names them
    /// all at once, without waiting on any folder's state, and says each state is still coming.
    #[test]
    fn many_slow_branch_folders_are_named_within_two_seconds() {
        let (_dir, root, _clone, names) = a_plane_of_slow_folders();

        let asked = Instant::now();
        let listed = pieces_of(&root, "alpha", "thing").unwrap();
        let took = asked.elapsed();

        let mut named: Vec<String> = listed.iter().map(|p| p.piece.clone()).collect();
        named.sort();
        assert_eq!(named, names);
        assert!(
            took < Duration::from_secs(2),
            "the first answer took {took:?} for {MANY} folders"
        );
        assert!(
            listed
                .iter()
                .all(|p| p.reading == Some(true) && p.uncommitted.is_none()),
            "each folder's state is still coming: {listed:?}"
        );
    }

    /// #5321: each slow folder's state, once read, is still its own, and the reads overlap:
    /// one after another, sixty of these would take a dozen seconds.
    #[test]
    fn many_slow_branch_folders_each_fill_in_their_own_state() {
        let (_dir, root, _clone, names) = a_plane_of_slow_folders();
        let busy = PathBuf::from(
            pieces_of(&root, "alpha", "thing")
                .unwrap()
                .into_iter()
                .find(|row| row.piece == names[7])
                .expect("the busy row")
                .path,
        );
        std::fs::write(busy.join("README.md"), "changed\n").unwrap();
        std::fs::write(busy.join("new.txt"), "untracked\n").unwrap();

        let asked = Instant::now();
        let states = all_states(&root, "alpha", "thing");
        let took = asked.elapsed();

        let mut counts: Vec<(&str, Option<u32>)> = states
            .iter()
            .map(|s| (s.piece.as_str(), s.uncommitted))
            .collect();
        counts.sort_unstable();
        let expected: Vec<(&str, Option<u32>)> = names
            .iter()
            .map(|name| (name.as_str(), Some(if *name == names[7] { 2 } else { 0 })))
            .collect();
        assert_eq!(counts, expected);
        assert!(states.iter().all(|s| s.unread.is_none()), "{states:?}");
        assert!(
            took < Duration::from_secs(8),
            "reading {MANY} folders took {took:?}"
        );
    }

    /// What a start was handed, for the tests that stand in for the harness.
    fn started_in(cwd: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
        Ok(cwd)
    }

    /// git in `dir`, for a test's own setup.
    fn git(dir: &Path, args: &[&str]) {
        let ran = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args),
        )
        .unwrap();
        assert!(ran.status.success(), "git {args:?}: {ran:?}");
    }

    /// Whether the clone still has `branch`.
    fn has_branch(clone: &Path, branch: &str) -> bool {
        let listed = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(clone)
                .args(["branch", "--list", branch]),
        )
        .unwrap();
        !listed.stdout.is_empty()
    }

    #[test]
    fn a_chat_started_in_a_clone_starts_on_a_branch_of_its_own_and_is_told_which() {
        let (_dir, root, clone) = plane();

        let (cwd, said) = on_a_branch(&root, None, Some(&clone), None, true, started_in).unwrap();

        assert_eq!(
            cwd,
            Some(root.join("workspaces/alpha/.worktrees/thing/chat-1")),
            "the chat starts on its branch's folder"
        );
        assert_eq!(
            said,
            ["On branch chat-1 in thing, a branch of its own cut from main."],
            "ADR 0072 §4: the operator is told the branch and the repo"
        );
        let listed = pieces_of(&root, "alpha", "thing").unwrap();
        assert_eq!(listed.len(), 1);
        assert!(
            listed[0].said.starts_with("silent"),
            "logged claimed once the chat started: {:?}",
            listed[0].said
        );
    }

    #[test]
    fn a_chat_told_to_share_the_clone_starts_in_the_clone() {
        let (_dir, root, clone) = plane();

        let (cwd, said) = on_a_branch(&root, None, Some(&clone), None, false, started_in).unwrap();

        assert!(said.is_empty());
        assert_eq!(cwd, Some(clone));
        assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
    }

    #[test]
    fn a_chat_that_does_not_start_in_a_clone_is_cut_nothing() {
        let (_dir, root, _clone) = plane();
        let workspace = root.join("workspaces/alpha");

        for cwd in [None, Some(workspace.as_path()), Some(root.as_path())] {
            let (_, said) = on_a_branch(&root, None, cwd, None, true, started_in).unwrap();
            assert!(said.is_empty(), "{cwd:?} is not a repo's clone");
        }
        assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
    }

    #[test]
    fn a_start_that_panics_takes_its_branch_back_on_the_way_out() {
        let (_dir, root, clone) = plane();

        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            on_a_branch(
                &root,
                None,
                Some(&clone),
                None,
                true,
                |_| -> Result<(), String> { panic!("the start fell over") },
            )
        }));

        assert!(unwound.is_err());
        assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
        assert!(!has_branch(&clone, "chat-1"));
    }

    #[test]
    fn a_refused_start_whose_branch_git_keeps_says_so_in_the_windows_words() {
        let (_dir, root, clone) = plane();

        let refused = on_a_branch(
            &root,
            None,
            Some(&clone),
            None,
            true,
            |cwd| -> Result<(), String> {
                // Work lands on the branch, and another ref holds it: the folder can go, and
                // `branch -d` still refuses, because it is not merged.
                let at = cwd.unwrap();
                std::fs::write(at.join("work.txt"), "work\n").unwrap();
                git(&at, &["add", "-A"]);
                git(&at, &["commit", "-q", "-m", "work"]);
                git(&at, &["branch", "also"]);
                Err("agents are stopped".to_string())
            },
        )
        .unwrap_err();

        assert_eq!(
            refused,
            "agents are stopped\nIts folder was taken back, and git kept the branch chat-1 in thing."
        );
        assert!(has_branch(&clone, "chat-1"));
    }

    #[test]
    fn a_chat_that_was_refused_takes_its_branch_back_with_it() {
        let (_dir, root, clone) = plane();

        let refused = on_a_branch(&root, None, Some(&clone), Some("fix login"), true, |_| {
            Err::<(), _>("agents are stopped".to_string())
        })
        .unwrap_err();

        assert_eq!(refused, "agents are stopped", "the start's own sentence");
        assert!(pieces_of(&root, "alpha", "thing").unwrap().is_empty());
        let branch = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(["branch", "--list", "fix-login"]),
        )
        .unwrap();
        assert!(branch.stdout.is_empty(), "the branch went with its folder");
    }

    #[test]
    fn a_branch_cut_from_the_window_is_refused_in_the_windows_words() {
        let (_dir, root, _clone) = plane();
        cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap();

        let taken = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap_err();

        assert_eq!(
            taken,
            "branch 'spike' already exists in thing. Pick another name, or delete that branch \
             if nothing on it is needed."
        );
    }

    #[test]
    fn a_branch_cut_from_the_window_is_named_as_typed_and_logged() {
        let (_dir, root, _clone) = plane();

        let cut = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap();
        let generated = cut_branch(&root, None, "alpha", "thing", None).unwrap();
        let taken = cut_branch(&root, None, "alpha", "thing", Some("spike")).unwrap_err();

        assert_eq!(
            (cut.piece.as_str(), cut.branch.as_str()),
            ("spike", "spike")
        );
        assert_eq!(generated.branch, "chat-1");
        assert!(taken.contains("already exists"), "{taken}");
        let listed = pieces_of(&root, "alpha", "thing").unwrap();
        assert!(
            listed.iter().all(|p| p.said.starts_with("silent")),
            "{listed:?}"
        );
    }

    #[test]
    fn forcing_is_a_second_decision_and_it_goes_through() {
        let (_dir, root, _clone) = plane();
        let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
        std::fs::write(added.path.join("wip.txt"), "unsaved\n").unwrap();

        remove_piece(&root, "alpha", "thing", "piece", true, &OpenChats::nobody)
            .expect("the operator said to discard it");

        assert!(!added.path.exists());
    }
}
