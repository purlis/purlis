// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The machine's build slots, as the window shows them** (#9561, part 3 of
//! `docs/design/build-slots.md`): the status bar's Builds item lists who holds a slot and who
//! waits, each by its chat, workspace and project, with the build's label and how long.
//!
//! The pool is the session host's ([`purlis_core::buildslots`]); this asks the window's own host
//! (session protocol 1.110) and names each build by what this window holds of its chat. A build
//! of a project this window does not hold is listed by its label and time alone: the host names
//! no project the asking link does not hold, and a chat's name is never sent between projects.
//! Nothing here is written anywhere.

use crate::planes::{PlaneId, Planes};
use purlis_session_protocol::session;

/// **The build slots, as the Builds item lists them.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BuildSlotsShown {
    /// How many slots the machine has.
    pub slots: u32,
    /// Holders first, then builds past their wait, then waiters in their places.
    pub builds: Vec<BuildShown>,
}

/// **Where a build stands**, as the Builds item says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BuildStanding {
    /// It holds a slot.
    Held,
    /// It waited its longest and builds at once, narrow.
    Narrow,
    /// It waits its turn.
    Waiting,
}

/// **One build the pool holds or keeps waiting.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BuildShown {
    /// The project its chat is in, where this window holds it.
    pub plane: Option<PlaneId>,
    /// Its chat's number there, where this window holds the project.
    pub chat: Option<u32>,
    /// Its chat's name, where the chat is open in this window.
    pub name: Option<String>,
    /// The workspace its chat works in, where the chat is open in this window.
    pub workspace: Option<String>,
    /// What it is, from a closed set: `cargo test`, `a build`.
    pub label: String,
    pub standing: BuildStanding,
    /// Its place in line, from 1, where it waits.
    pub place: Option<u32>,
    /// How many whole seconds it has held its slot, built narrow, or waited.
    pub for_secs: u32,
}

/// **`slots` as the window shows them**: each build of a project in `open` named by what that
/// project holds of its chat, any other by its label and time alone.
pub(crate) fn shown(
    slots: session::BuildSlots,
    open: &[(PlaneId, String, std::sync::Arc<crate::planes::Held>)],
) -> BuildSlotsShown {
    let builds = slots
        .builds
        .into_iter()
        .map(|build| {
            let held = build
                .project
                .as_deref()
                .and_then(|project| open.iter().find(|(_, key, _)| key == project));
            let (plane, chat, name, workspace) = match held {
                Some((plane, _, held)) => {
                    let chats = held.chats();
                    let workspace = chats
                        .open_now()
                        .into_iter()
                        .find(|one| one.session == build.chat)
                        .and_then(|one| one.workspace);
                    (
                        Some(plane.clone()),
                        Some(build.chat),
                        chats.shown_name(build.chat),
                        workspace,
                    )
                }
                None => (None, None, None, None),
            };
            BuildShown {
                plane,
                chat,
                name,
                workspace,
                label: build.label,
                standing: match build.standing {
                    session::BuildStanding::Held => BuildStanding::Held,
                    session::BuildStanding::Narrow => BuildStanding::Narrow,
                    session::BuildStanding::Waiting => BuildStanding::Waiting,
                },
                place: build.place,
                for_secs: u32::try_from(build.for_secs).unwrap_or(u32::MAX),
            }
        })
        .collect();
    BuildSlotsShown {
        slots: slots.slots,
        builds,
    }
}

/// Each project open in this window, with the name the session host holds it by: read off the
/// window's thread, as each name is read from its project's files.
fn keyed(
    open: Vec<(PlaneId, std::sync::Arc<crate::planes::Held>)>,
) -> Vec<(PlaneId, String, std::sync::Arc<crate::planes::Held>)> {
    open.into_iter()
        .filter_map(|(plane, held)| {
            let key = purlis_core::scaffold::planefile::id_to_hold_by(held.root()).ok()?;
            Some((plane, key, held))
        })
        .collect()
}

/// **Who holds the machine's build slots, and who waits** (#9561): none where the session host
/// keeps none, is too old to say, or does not run here. Off the window's thread: the host is
/// waited on for at most two seconds.
#[tauri::command]
#[specta::specta]
pub async fn build_slots(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
) -> Result<Option<BuildSlotsShown>, String> {
    #[cfg(unix)]
    {
        use tauri::Manager;
        let Some(host) = app.try_state::<crate::sessionhost::SessionHost>() else {
            return Ok(None);
        };
        let connection = host.connection();
        let open: Vec<_> = planes
            .open_now()
            .into_iter()
            .filter_map(|plane| Some((plane.clone(), planes.held(&plane).ok()?)))
            .collect();
        crate::answer("build_slots", "who holds the build slots", move || {
            let Some(slots) = connection.build_slots()? else {
                return Ok(None);
            };
            Ok(Some(shown(slots, &keyed(open))))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, planes);
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A build of a project this window does not hold is listed by its label and time
    /// alone** (#9561): no chat, name or workspace of another project's is guessed at.
    #[test]
    fn a_build_of_a_project_not_held_here_is_shown_by_its_label_and_time_alone() {
        let slots = session::BuildSlots {
            slots: 3,
            width: 4,
            builds: vec![
                session::SlottedBuild {
                    project: None,
                    chat: 4,
                    label: "cargo test".to_owned(),
                    standing: session::BuildStanding::Held,
                    place: None,
                    for_secs: 95,
                },
                session::SlottedBuild {
                    project: Some("not-open-here".to_owned()),
                    chat: 7,
                    label: "a build".to_owned(),
                    standing: session::BuildStanding::Waiting,
                    place: Some(1),
                    for_secs: 30,
                },
            ],
        };
        let shown = shown(slots, &[]);
        assert_eq!(shown.slots, 3);
        assert_eq!(
            shown.builds,
            vec![
                BuildShown {
                    plane: None,
                    chat: None,
                    name: None,
                    workspace: None,
                    label: "cargo test".to_owned(),
                    standing: BuildStanding::Held,
                    place: None,
                    for_secs: 95,
                },
                BuildShown {
                    plane: None,
                    chat: None,
                    name: None,
                    workspace: None,
                    label: "a build".to_owned(),
                    standing: BuildStanding::Waiting,
                    place: Some(1),
                    for_secs: 30,
                },
            ]
        );
    }
}
