// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's new acts, each carried by a command of its own** (M2, R-300, design
//! §7.1's act table): See check, Wire again, Pull N commits, Push N commits and Merge when
//! checks pass, and the change a branch belongs to, which Land the change… lands.
//!
//! Each is the person's act from their window, served on no link
//! (`purlis_session_protocol::ui::WINDOW_ONLY`):
//!
//! - **Push N commits** ([`repo_folder_push`]) is `purlis worktree push` for the folder: its
//!   own branch to its remote, after purlis's scan of what it would publish. **It never
//!   commits**: what the folder holds uncommitted stays uncommitted.
//! - **Pull N commits** ([`repo_clone_pull`]) is `purlis worktree update` standing in the
//!   repo's clone: a fast-forward, or its own commits replayed, and refused over uncommitted
//!   changes.
//! - **Wire again** ([`repo_folder_wire_again`]) writes the project's layer into the folder,
//!   as a cut does.
//! - **See check** ([`repo_check_page`]) answers the request's checks page on its forge; the
//!   window opens it.
//! - **Merge when checks pass** ([`repo_branch_merge_when_checks_pass`]) asks the forge to
//!   merge the branch's open request once its checks pass, pinned to the head the forge has
//!   now, behind the one refusal every merge carrier meets for a change's branch
//!   ([`purlis_core::provenance::merge_alone_refused`], R-611).

use std::path::Path;

use purlis_core::forge::Kind;
use purlis_core::forge::pr::{self, AutoMerge};
use purlis_core::hookwire::UpdateStep;
use purlis_core::repocmd::Say;
use purlis_core::{pieceupdate, provenance, repofolder, worktree};

use crate::planes::{PlaneId, Planes};

/// [`repo_folder_push`], without a runtime: `purlis worktree push` for the folder, in its
/// repo's turn, with the window's own forge login. It runs no `commit`, no `add` and no
/// `stash`, so the folder's uncommitted changes are left as they are.
pub(crate) fn push_in(
    root: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<Vec<String>, String> {
    let _turn = crate::worktrees::turn(root, ws, repo)?;
    let folder = pieceupdate::Piece {
        root,
        ws,
        repo,
        piece,
    };
    let mut said = Vec::new();
    let code = crate::forgeaccounts::window_git(|| {
        pieceupdate::push(&folder, &pieceupdate::Reach::default(), &mut |line| {
            said.push(line);
        })
    });
    said_of(code, said)
}

/// [`repo_clone_pull`], without a runtime: `purlis worktree update` standing in the repo's
/// clone, in its turn. Refused over uncommitted changes, as that verb is.
pub(crate) fn pull_in(root: &Path, ws: &str, repo: &str) -> Result<Vec<String>, String> {
    let _turn = crate::worktrees::turn(root, ws, repo)?;
    let clone = pieceupdate::CloneAt { root, ws, repo };
    // Stopped before this press, by an update of the person's or a chat's: never this pull's
    // to put back, which would throw away a resolution in progress. Start refuses it as it is.
    if let Some(stopped) = repofolder::folder(root, ws, repo)
        .ok()
        .and_then(|folder| purlis_core::gitstate::stopped(&folder))
    {
        return Err(format!(
            "Not pulled: this clone was already stopped before the pull ({}). Nothing was \
             changed. Finish it in a chat in the clone, or from a terminal, then pull again.",
            stopped.why()
        ));
    }
    let mut said = Vec::new();
    let code = crate::forgeaccounts::window_git(|| {
        pieceupdate::update_clone(
            &clone,
            &UpdateStep::Start { base: None },
            &pieceupdate::Reach::default(),
            &mut |line| said.push(line),
        )
    });
    if code != 0 && put_back_if_stopped(root, ws, repo, &clone) {
        said.push(Say::Fail(
            "The pull stopped on a conflict with this clone's own commits, so purlis put the \
             clone back as it was. Resolve it in a chat in the clone, or pull from a terminal."
                .into(),
        ));
    }
    said_of(code, said)
}

/// **A pull the window starts never leaves the clone stopped part-way** (the window has no
/// Continue or Abort for it): where git stopped in the clone, its update is taken back. Called
/// only for a clone that was not stopped before the pull ([`pull_in`]), so the update taken back
/// is the pull's own. Answers whether it was.
fn put_back_if_stopped(root: &Path, ws: &str, repo: &str, clone: &pieceupdate::CloneAt) -> bool {
    let Ok(folder) = repofolder::folder(root, ws, repo) else {
        return false;
    };
    if purlis_core::gitstate::stopped(&folder).is_none() {
        return false;
    }
    crate::forgeaccounts::window_git(|| {
        pieceupdate::update_clone(
            clone,
            &UpdateStep::Abort,
            &pieceupdate::Reach::default(),
            &mut |_| {},
        )
    });
    purlis_core::gitstate::stopped(&folder).is_none()
}

/// [`repo_folder_wire_again`], without a runtime: the project's layer written into the folder
/// the plane places, as a cut writes it. A layer that could not be written whole is refused
/// with the sentence that names the path and the repair.
pub(crate) fn wire_in(root: &Path, ws: &str, repo: &str, piece: &str) -> Result<String, String> {
    let _turn = crate::worktrees::turn(root, ws, repo)?;
    // Confined per guest::wire's contract, and written through the paths that were checked.
    let worktree::Confined { folder, exclude } =
        worktree::confined(root, ws, repo, piece).map_err(|why| why.in_window())?;
    if !folder.is_dir() {
        return Err(format!(
            "The folder of '{piece}' is not there, so there is nothing to wire. Cut the branch's \
             folder again, then wire it."
        ));
    }
    let wired = purlis_core::guest::wire_to(root, &folder, &exclude);
    if wired.complete() {
        Ok("This folder has the project's ask rules again.".to_owned())
    } else {
        Err(wired.refusal(&folder))
    }
}

/// [`repo_check_page`], without a runtime: the page of request `request`'s checks on the forge
/// the plane declares for the clone's origin.
pub(crate) fn check_page_in(
    root: &Path,
    ws: &str,
    repo: &str,
    request: u64,
) -> Result<String, String> {
    let clone = repofolder::folder(root, ws, repo).map_err(|why| why.to_string())?;
    let on = pr::Repo::of_clone(root, &clone)?;
    Ok(pr::checks_page(&on.forge, &on.path, request))
}

/// **What Merge when checks pass asks of a forge**: the request on a branch, the commit the
/// forge has it at, and the ask to merge it at that commit once its checks pass. The seam its
/// tests fake; [`OnTheForge`] is the real one.
pub(crate) trait AutoMergeForge {
    /// Whose words name a request: `#12` and "pull request", or `!12` and "merge request".
    fn kind(&self) -> Kind;
    fn by_head(&self, branch: &str) -> Result<Option<pr::Request>, String>;
    fn head(&self, request: &pr::Pr) -> Result<String, String>;
    fn request_auto_merge(&self, request: &pr::Pr, head: &str) -> Result<AutoMerge, String>;
}

/// The repo's own forge, asked with the window's login.
struct OnTheForge {
    on: pr::Repo,
    backend: Box<dyn purlis_core::forge::ForgeBackend>,
    caller: purlis_core::forge::Caller,
}

impl AutoMergeForge for OnTheForge {
    fn kind(&self) -> Kind {
        self.on.forge.kind
    }
    fn by_head(&self, branch: &str) -> Result<Option<pr::Request>, String> {
        self.backend
            .by_head(&self.caller, &self.on.path, branch)
            .map_err(|why| why.to_string())
    }
    fn head(&self, request: &pr::Pr) -> Result<String, String> {
        self.backend
            .head(&self.caller, &self.on.path, request)
            .map(|at| at.sha)
            .map_err(|why| why.to_string())
    }
    fn request_auto_merge(&self, request: &pr::Pr, head: &str) -> Result<AutoMerge, String> {
        self.backend
            .request_auto_merge(&self.caller, &self.on.path, request, head)
            .map_err(|why| why.to_string())
    }
}

/// [`repo_branch_merge_when_checks_pass`], without a runtime, on `forge`: refused for a change's
/// branch (R-611) before the forge is read, and again in the repo's turn, which is held only
/// for the ask itself ([`merge_when_checks_pass_with`]), so a change written for this branch
/// meanwhile waits for it, while Push, Pull, Merge and Wire again never wait on the forge's reads.
pub(crate) fn merge_when_checks_pass_in(
    root: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    seen: &str,
    forge: &dyn AutoMergeForge,
) -> Result<String, String> {
    let in_turn = || {
        let turn = crate::worktrees::turn(root, ws, repo)?;
        match provenance::merge_alone_refused(root, ws, repo, branch) {
            Some(refused) => Err(refused),
            None => Ok(turn),
        }
    };
    merge_when_checks_pass_with(forge, branch, seen, in_turn)
}

/// **The forge asked to merge `branch`'s open request once its checks pass, at `seen`**, the
/// commit the person was shown on the row, and only while the forge has the request at exactly
/// that commit: a commit pushed since is refused and never merged unseen (#1511's rule, as a
/// task's merge refuses a branch that moved). The ask names that commit to the forge
/// ([`purlis_core::forge::backend::Requests::request_auto_merge`]), so a later push is not
/// taken either. A request that is not open is never asked about.
/// `held` is what may refuse, and what is held across the ask: it is asked once before the
/// forge is read, and again just before the ask, whose answer it outlives.
pub(crate) fn merge_when_checks_pass_with<Held>(
    forge: &dyn AutoMergeForge,
    branch: &str,
    seen: &str,
    held: impl Fn() -> Result<Held, String>,
) -> Result<String, String> {
    drop(held()?);
    let kind = forge.kind();
    let open = forge
        .by_head(branch)?
        .filter(|request| request.state == pr::State::Open)
        .ok_or_else(|| {
            format!(
                "No open {} merges {branch}, so there is nothing to merge when checks pass. \
                 Open one first.",
                kind.request_noun()
            )
        })?;
    let named = format!("{}{}", pr::request_mark(kind), open.number);
    let request = pr::Pr {
        number: open.number,
        url: open.url,
    };
    let head = forge.head(&request)?;
    if head != seen {
        // The row's commit is the folder's: the forge may be behind it (not pushed yet) or
        // ahead of it (pushed from elsewhere). Which is not known here, so both are said.
        return Err(format!(
            "Not set to merge: {named} is not at the commit you were shown. Push the branch, or \
             look at what was pushed, then press Merge when checks pass again."
        ));
    }
    let _held = held()?;
    match forge.request_auto_merge(&request, &head)? {
        AutoMerge::Queued => Ok(format!(
            "{named} merges once its checks pass, at the commit it is at now."
        )),
        AutoMerge::JoinedTrain => Ok(format!(
            "{named} joined its merge train, and merges in its turn once the train's checks pass."
        )),
        AutoMerge::NotQueued(why) => Err(format!(
            "{named} was not set to merge: {why}. Nothing was merged. Use Merge once its checks \
             have passed."
        )),
        AutoMerge::Unavailable(_) => Err(format!(
            "The forge offers no merge when checks pass for this repo: its setting is off, or \
             its plan has none. Nothing was asked of {named}. Turn on auto-merge in the \
             repository's settings, or use Merge once its checks have passed."
        )),
    }
}

/// [`merge_when_checks_pass_with`] on the repo's own forge.
fn merge_when_checks_pass_on_the_forge(
    root: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    seen: &str,
) -> Result<String, String> {
    let clone = repofolder::folder(root, ws, repo).map_err(|why| why.to_string())?;
    let on = pr::Repo::of_clone(root, &clone)?;
    let backend = on.backend();
    let forge = OnTheForge {
        on,
        backend,
        caller: purlis_core::forge::Caller::window(),
    };
    merge_when_checks_pass_in(root, ws, repo, branch, seen, &forge)
}

/// The lines a verb said, as the window is told them.
fn said_of(code: u8, said: Vec<Say>) -> Result<Vec<String>, String> {
    crate::workspaces::ran(code, said)
}

/// **Push N commits**: the folder's own branch pushed to its remote. Never a commit.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_folder_push(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<Vec<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_folder_push", "pushing the branch", move || {
        push_in(&root, &workspace, &repo, &piece)
    })
    .await
}

/// **Pull N commits**: the repo's clone brought up to the remote branch it follows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_clone_pull(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
) -> Result<Vec<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_clone_pull", "pulling the repo's commits", move || {
        pull_in(&root, &workspace, &repo)
    })
    .await
}

/// **Wire again**: the project's layer written into the folder again.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_folder_wire_again(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_folder_wire_again", "wiring the folder", move || {
        wire_in(&root, &workspace, &repo, &piece)
    })
    .await
}

/// **See check**: the page of request `request`'s checks on the repo's forge. `request` is a
/// `u32`, as the row's `RequestRef` gives it to the window (a JavaScript number), widened to the
/// core's `u64`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_check_page(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    request: u32,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_check_page", "finding the check's page", move || {
        check_page_in(&root, &workspace, &repo, u64::from(request))
    })
    .await
}

/// **Merge when checks pass**: the forge asked to merge `branch`'s open request once its checks
/// pass, at `seen`, the commit the row showed, and refused where the forge has it at any other.
/// Refused for a change's branch (R-611).
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_branch_merge_when_checks_pass(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    branch: String,
    seen: String,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "repo_branch_merge_when_checks_pass",
        "asking the forge to merge when checks pass",
        move || merge_when_checks_pass_on_the_forge(&root, &workspace, &repo, &branch, &seen),
    )
    .await
}

/// **The change `branch` belongs to**, which Land the change… lands: `None` where none names
/// it. Read from the change records alone, as the row's act and the refusal read it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_branch_change(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    branch: String,
) -> Result<Option<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "repo_branch_change",
        "reading the branch's change",
        move || {
            Ok(purlis_core::provenance::change_of_branch(
                &root, &workspace, &repo, &branch,
            ))
        },
    )
    .await
}

#[cfg(test)]
mod tests;
