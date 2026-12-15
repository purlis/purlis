// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The machine's build slots, as the window shows them** (#9561, part 3 of
//! `docs/design/build-slots.md`): the status bar's Builds item lists who holds a slot and who
//! waits, with the build's label and how long, and names the chat of each build of the project
//! whose line it stands on.
//!
//! The pool is the session host's ([`purlis_core::buildslots`]); this asks the window's own host
//! (session protocol 1.112) and names a build only by what the project in front holds of its
//! chat. A build of any other project, one this window holds too among them, is listed by its
//! label and time alone: a status line says nothing of a project that is not its own, and the
//! host names no project the asking link does not hold, nor a chat of one. Nothing here is
//! written anywhere.

use crate::planes::{Held, PlaneId, Planes};
use purlis_session_protocol::session;
use std::sync::Arc;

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

/// **One build the pool holds or keeps waiting.** Its chat, name and workspace only where it is
/// a build of the project whose line asked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BuildShown {
    /// The pool's number for it, the same while it holds or waits: what its row is kept by.
    pub id: u32,
    /// Its chat's number, where it is a build of the project that asked.
    pub chat: Option<u32>,
    /// Its chat's name, where the chat is open there.
    pub name: Option<String>,
    /// The workspace its chat works in, where the chat is open there.
    pub workspace: Option<String>,
    /// What it is, from a closed set: `cargo test`, `a build`.
    pub label: String,
    pub standing: BuildStanding,
    /// Its place in line, from 1, where it waits.
    pub place: Option<u32>,
    /// How many whole seconds it has held its slot, built narrow, or waited.
    pub for_secs: u32,
}

/// The project a line asks for, with the name the session host holds it by.
pub(crate) struct InFront {
    key: String,
    held: Arc<Held>,
}

impl InFront {
    /// The project `held`, by the name the host holds it by: read from its project's files, so
    /// off the window's thread. None where it has no name to hold it by.
    pub(crate) fn of(held: Arc<Held>) -> Option<Self> {
        let key = purlis_core::scaffold::planefile::id_to_hold_by(held.root()).ok()?;
        Some(Self { key, held })
    }
}

/// **`slots` as project `front`'s line shows them**: each of its builds named by what it holds
/// of the build's chat, every other by its label and time alone.
pub(crate) fn shown(slots: session::BuildSlots, front: Option<&InFront>) -> BuildSlotsShown {
    let builds = slots
        .builds
        .into_iter()
        .map(|build| {
            let its = front.filter(|front| build.project.as_deref() == Some(front.key.as_str()));
            let (chat, name, workspace) = match (its, build.chat) {
                (Some(front), Some(chat)) => {
                    let chats = front.held.chats();
                    let workspace = chats
                        .open_now()
                        .into_iter()
                        .find(|one| one.session == chat)
                        .and_then(|one| one.workspace);
                    (Some(chat), chats.shown_name(chat), workspace)
                }
                _ => (None, None, None),
            };
            BuildShown {
                id: u32::try_from(build.id).unwrap_or(u32::MAX),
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

/// **Who holds the machine's build slots, and who waits, as project `plane`'s line shows them**
/// (#9561): none where the session host keeps none, is too old to say, or does not run here.
/// Off the window's thread: the host is waited on for at most two seconds.
#[tauri::command]
#[specta::specta]
pub async fn build_slots(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Option<BuildSlotsShown>, String> {
    #[cfg(unix)]
    {
        use tauri::Manager;
        let Some(host) = app.try_state::<crate::sessionhost::SessionHost>() else {
            return Ok(None);
        };
        let connection = host.connection();
        // Only the project whose line asks: no other project's chat is named on its line.
        let held = planes.held(&plane).ok();
        crate::answer("build_slots", "who holds the build slots", move || {
            let Some(slots) = connection.build_slots()? else {
                return Ok(None);
            };
            Ok(Some(shown(slots, held.and_then(InFront::of).as_ref())))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, planes, plane);
        Ok(None)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A build in the host's answer: `project` as the host names it to this window.
    pub(crate) fn slotted(
        id: u64,
        project: Option<&str>,
        chat: Option<u32>,
        standing: session::BuildStanding,
        place: Option<u32>,
    ) -> session::SlottedBuild {
        session::SlottedBuild {
            id,
            project: project.map(str::to_owned),
            chat,
            label: "cargo test".to_owned(),
            standing,
            place,
            for_secs: 95,
        }
    }

    /// **Of two projects the window holds, the line of the one in front names only its own
    /// build** (#9650's review): the host names both projects to the window, and the other's
    /// build reaches this line with nothing of its project, its root, or its chat's number.
    /// No chat is open, so no name is read: the named case is
    /// `handoff::tests::build_slots_shown`, which a sandboxed run cannot start.
    #[test]
    fn of_two_held_projects_the_line_in_front_carries_nothing_of_the_other() {
        let project = |dir: &tempfile::TempDir| {
            let root = std::fs::canonicalize(dir.path()).expect("canonical");
            std::fs::write(root.join(purlis_core::plane::MANIFEST), "").expect("a plane");
            root
        };
        let (one, other) = (
            tempfile::tempdir().expect("a folder"),
            tempfile::tempdir().expect("a folder"),
        );
        let (one, other) = (project(&one), project(&other));
        let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
        let front = planes.held(&planes.open(&one)).expect("held");
        let behind = planes.held(&planes.open(&other)).expect("held");
        let key = |held: &Held| {
            purlis_core::scaffold::planefile::id_to_hold_by(held.root()).expect("its name")
        };
        let (front_key, behind_key) = (key(&front), key(&behind));
        let slots = session::BuildSlots {
            slots: 1,
            width: 4,
            builds: vec![
                slotted(
                    1,
                    Some(&front_key),
                    Some(4),
                    session::BuildStanding::Held,
                    None,
                ),
                slotted(
                    2,
                    Some(&behind_key),
                    Some(7),
                    session::BuildStanding::Waiting,
                    Some(1),
                ),
            ],
        };
        let said = shown(slots, InFront::of(front).as_ref());
        assert_eq!(said.builds[0].chat, Some(4), "its own build's chat");
        assert_eq!(
            (
                said.builds[1].chat,
                &said.builds[1].name,
                &said.builds[1].workspace
            ),
            (None, &None, &None),
            "the other held project's build is its label and time alone"
        );
        let wire = serde_json::to_string(&said).expect("serialised");
        for leaked in [
            behind_key.as_str(),
            behind.root().to_str().expect("utf-8"),
            "\"chat\":7",
        ] {
            assert!(!wire.contains(leaked), "{leaked:?} is on the wire: {wire}");
        }
    }

    /// **A build of a project this window does not hold is listed by its label and time
    /// alone** (#9561): no chat, name or workspace of another project's is guessed at.
    #[test]
    fn a_build_of_a_project_not_held_here_is_shown_by_its_label_and_time_alone() {
        let slots = session::BuildSlots {
            slots: 3,
            width: 4,
            builds: vec![
                slotted(1, None, None, session::BuildStanding::Held, None),
                slotted(
                    2,
                    Some("not-open-here"),
                    Some(7),
                    session::BuildStanding::Waiting,
                    Some(1),
                ),
            ],
        };
        let shown = shown(slots, None);
        assert_eq!(shown.slots, 3);
        let alone = |id, standing, place| BuildShown {
            id,
            chat: None,
            name: None,
            workspace: None,
            label: "cargo test".to_owned(),
            standing,
            place,
            for_secs: 95,
        };
        assert_eq!(
            shown.builds,
            vec![
                alone(1, BuildStanding::Held, None),
                alone(2, BuildStanding::Waiting, Some(1)),
            ]
        );
    }
}
