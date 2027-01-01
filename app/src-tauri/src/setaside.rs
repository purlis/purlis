// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person does with a set-aside folder** (A4.3, #8160, and M4, #8170; R-124, R-318,
//! design §7.3, UI.8): **Reveal in {Finder}**, over the window's existing reveal, **Put it back**,
//! and **Delete it…** with its question. Each names a mark of its workspace, never a path. They are
//! the person's alone (`personcommands`), served on no link (`purlis_session_protocol::ui::
//! WINDOW_ONLY`), and the only commands in this file, so the core entries they call are named in a
//! file of the person's commands alone.

use crate::foldersapply::Accepted;
use crate::planes::{PlaneId, Planes};

// **Reveal in {Finder} of set-aside mark `mark` of workspace `ws`** (R-124). The window names a
// mark, never a path: the mark must be a ULID and a standing set-aside mark of `ws`, and the
// place comes from it. The core opens that place by the held walk (#9115's Reveal rule), checks
// that the path it hands over is the held folder, and the opener plugin's reveal gets only that
// path; the path a notice shows is never what is acted on. Placed on a blocking thread, never
// the one that draws (#1007). Not a doc comment, because the generated bindings carry those.
#[tauri::command]
#[specta::specta]
pub async fn folder_reveal(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    mark: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "folder_reveal",
        "showing the folder purlis set aside",
        move || {
            revealed(&root, &ws, &mark, |path| {
                use tauri_plugin_opener::OpenerExt as _;
                app.opener()
                    .reveal_item_in_dir(path)
                    .map_err(|e| format!("The system did not show the folder: {e}"))
            })
        },
    )
    .await
}

/// [`folder_reveal`] of the project at `root`, with `reveal` in place of the file manager: the
/// mark's place opened by the core's held walk, and `reveal` handed what that walk reached.
/// Windows records no removal yet (D27.2), so there is none to show there.
pub(crate) fn revealed(
    root: &std::path::Path,
    ws: &str,
    mark: &str,
    reveal: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        records(root)?.reveal_set_aside(ws, mark, reveal)?
    }
    #[cfg(not(unix))]
    {
        let _ = (root, reveal);
        Err(format!("purlis has no folder set aside as {mark} in {ws}."))
    }
}

/// **What Delete it… asks about** (M4, R-125, R-318), as the folder was last read.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SetAsideDelete {
    /// The first files that changed since purlis judged the folder, in order.
    pub changed: Vec<String>,
    /// How many more changed.
    pub more: u32,
    /// What the folder holds; none where not all of it could be read.
    pub bytes: Option<f64>,
    /// What this showed: handed back with the yes, which deletes nothing else.
    pub seen: String,
    /// Said in place of the list where purlis cannot tell what changed (R-111).
    pub said: Option<String>,
}

/// What the person does with a set-aside folder on the sweeper's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SetAsideAct {
    PutBack,
    /// Only what the question with this `seen` showed.
    Delete {
        seen: String,
    },
}

impl SetAsideAct {
    /// What its door says it is doing.
    pub(crate) fn doing(&self) -> &'static str {
        match self {
            Self::PutBack => "putting back the folder purlis set aside",
            Self::Delete { .. } => "deleting the folder purlis set aside",
        }
    }
}

/// **Put it back** (M4, R-122): the folder of set-aside mark `mark` of workspace `ws` goes back to
/// where it was, while git's record of it stands. Answered at once; what it came to follows in the
/// Repos view's event.
#[tauri::command]
#[specta::specta]
pub async fn folder_put_back(
    planes: tauri::State<'_, Planes>,
    window: tauri::Window,
    plane: PlaneId,
    ws: String,
    mark: String,
) -> Result<Accepted, String> {
    let act = SetAsideAct::PutBack;
    let doing = act.doing();
    let hand = handed(&planes, window.label(), &plane, (ws, mark), act)?;
    crate::answer("folder_put_back", doing, hand).await
}

/// **The question of Delete it…** (M4, R-125): what changed in the folder of set-aside mark `mark`
/// of workspace `ws`, from the walk purlis keeps of it. It reads nothing of the folder itself.
#[tauri::command]
#[specta::specta]
pub async fn set_aside_delete_question(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    mark: String,
) -> Result<SetAsideDelete, String> {
    let asked = asked(&planes, &plane, ws, mark)?;
    crate::answer(
        "set_aside_delete_question",
        "reading what changed in the folder purlis set aside",
        asked,
    )
    .await
}

/// **The yes to Delete it…** (M4, R-125): the folder of set-aside mark `mark` of workspace `ws`
/// deleted for good, only as the question whose `seen` this is showed it. Answered at once; what
/// it came to follows in the Repos view's event.
#[tauri::command]
#[specta::specta]
pub async fn set_aside_delete(
    planes: tauri::State<'_, Planes>,
    window: tauri::Window,
    plane: PlaneId,
    ws: String,
    mark: String,
    seen: String,
) -> Result<Accepted, String> {
    let act = SetAsideAct::Delete { seen };
    let doing = act.doing();
    let hand = handed(&planes, window.label(), &plane, (ws, mark), act)?;
    crate::answer("set_aside_delete", doing, hand).await
}

/// The removals' records of the project at `root`, to read.
#[cfg(unix)]
fn records(root: &std::path::Path) -> Result<purlis_core::sweep::intent::StateRecords, String> {
    let state = purlis_core::appstate::dir(root)
        .ok_or_else(|| "purlis has no data folder on this machine.".to_owned())?;
    Ok(purlis_core::sweep::intent::StateRecords::reading(
        &state, root,
    ))
}

/// What [`set_aside_delete_question`] does off the window's thread. A folder with no walk kept yet
/// is asked to be walked, and the answer says to try again. Windows records no removal yet
/// (D27.2), so none is set aside there.
pub(crate) fn asked(
    planes: &Planes,
    plane: &PlaneId,
    ws: String,
    mark: String,
) -> Result<impl FnOnce() -> Result<SetAsideDelete, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    Ok(move || {
        #[cfg(unix)]
        {
            use purlis_core::sweep::setaside::{Stop, delete_question};
            use purlis_core::sweep::sweeper::Sweeper;

            let limits = purlis_core::sweep::Limits::default();
            let asked = delete_question(&records(held.root())?, &ws, &mark, &limits);
            if asked == Err(Stop::NotReadYet) {
                held.with_sweeper(Sweeper::walk_set_asides);
            }
            let asked = asked.map_err(|why| why.in_window())?;
            #[expect(clippy::cast_precision_loss, reason = "bytes are f64 in the bindings")]
            let bytes = asked.bytes.map(|bytes| bytes as f64);
            Ok(SetAsideDelete {
                changed: asked.changed,
                more: asked.more,
                bytes,
                seen: asked.seen,
                said: asked.said.map(str::to_owned),
            })
        }
        #[cfg(not(unix))]
        {
            let _ = held;
            Err(format!("purlis has no folder set aside as {mark} in {ws}."))
        }
    })
}

/// What [`folder_put_back`] and [`set_aside_delete`] do off the window's thread, asked by the
/// window labelled `window`: a mark that is not a set-aside one of its workspace is refused, and
/// any other is handed to the project's sweeper, which acts on its own thread.
pub(crate) fn handed(
    planes: &Planes,
    window: &str,
    plane: &PlaneId,
    (ws, mark): (String, String),
    act: SetAsideAct,
) -> Result<impl FnOnce() -> Result<Accepted, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    let window = window.to_owned();
    Ok(move || {
        #[cfg(unix)]
        {
            use purlis_core::reposmodel::changed::{ActOutcome, ActResult, Applied};
            use purlis_core::reposmodel::{Reason, ReasonKind};
            use purlis_core::sweep::setaside::{Stop, stands};

            stands(&records(held.root())?, &ws, &mark).map_err(|why| why.in_window())?;
            let id = crate::foldersapply::next_id();
            let (tells, of) = (std::sync::Arc::downgrade(&held), id.clone());
            let tell = Box::new(move |came_to: Result<(), Stop>| {
                let outcome = match came_to {
                    Ok(()) => ActOutcome::Applied(Applied::default()),
                    Err(why) => ActOutcome::Refused(Reason {
                        kind: match why {
                            Stop::Failed(_) => ReasonKind::Failed,
                            _ => ReasonKind::SetAside,
                        },
                        in_window: why.in_window(),
                        next_step: None,
                        act: None,
                    }),
                };
                if let Some(held) = tells.upgrade() {
                    held.repos_acted(&window, ActResult { id: of, outcome });
                }
            });
            held.with_sweeper(|sweeper| match &act {
                SetAsideAct::PutBack => sweeper.put_aside_back(&ws, &mark, tell),
                SetAsideAct::Delete { seen } => sweeper.delete_the_aside(&ws, &mark, seen, tell),
            })
            .map(|_| Accepted { id })
            .ok_or_else(|| crate::foldersapply::NO_SWEEPER.to_owned())
        }
        #[cfg(not(unix))]
        {
            let _ = (held, window, act);
            Err(format!("purlis has no folder set aside as {mark} in {ws}."))
        }
    })
}

#[cfg(all(test, unix))]
mod tests;
