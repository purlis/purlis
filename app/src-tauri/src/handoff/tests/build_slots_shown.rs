// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's Builds item names only its own builds** (#9561, #9650's review): the window
//! holds two projects, the host names a build of each to it, and the line of the one in front
//! says nothing of the other's, neither its root, its name to the host, nor its chat's number,
//! name or workspace.

use super::*;
use crate::buildslots::tests::slotted;
use crate::buildslots::{BuildShown, BuildStanding, InFront, shown};
use purlis_session_protocol::session;

/// A project with a steward chat named `name` in workspace `alpha`, held in `planes`.
fn a_project_building(planes: &Planes, plane: &Plane, name: &str) -> (Arc<Held>, String, u32) {
    let held = planes.held(&planes.open(&plane.root)).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let chat = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    held.chats().rename(chat, name).expect("renamed");
    let key = purlis_core::scaffold::planefile::id_to_hold_by(held.root()).expect("its name");
    (held, key, chat)
}

#[test]
fn the_line_of_the_project_in_front_names_its_own_build_and_nothing_of_another_held_project() {
    let (one, other) = (a_plane_with_personas(), a_plane_with_personas());
    let host = Pretend::default();
    let planes = planes_on(&host);
    let (front, front_key, front_chat) = a_project_building(&planes, &one, "release notes");
    let (behind, behind_key, behind_chat) =
        a_project_building(&planes, &other, "the other project's chat");
    assert_ne!(front_key, behind_key);
    // The window holds both, so the host names both projects to it.
    let slots = session::BuildSlots {
        slots: 1,
        width: 4,
        builds: vec![
            slotted(
                1,
                Some(&front_key),
                Some(front_chat),
                session::BuildStanding::Held,
                None,
            ),
            slotted(
                2,
                Some(&behind_key),
                Some(behind_chat),
                session::BuildStanding::Waiting,
                Some(1),
            ),
        ],
    };

    let said = shown(slots, InFront::of(front.clone()).as_ref());

    assert_eq!(
        said.builds[0],
        BuildShown {
            id: 1,
            chat: Some(front_chat),
            name: Some("release notes".to_owned()),
            workspace: Some("alpha".to_owned()),
            label: "cargo test".to_owned(),
            standing: BuildStanding::Held,
            place: None,
            for_secs: 95,
        },
        "its own build is named by what it holds of the chat"
    );
    assert_eq!(
        said.builds[1],
        BuildShown {
            id: 2,
            chat: None,
            name: None,
            workspace: None,
            label: "cargo test".to_owned(),
            standing: BuildStanding::Waiting,
            place: Some(1),
            for_secs: 95,
        },
        "another held project's build is its label and time alone"
    );
    let wire = serde_json::to_string(&said).expect("serialised");
    for leaked in [
        behind_key.as_str(),
        behind.root().to_str().expect("utf-8"),
        "the other project's chat",
    ] {
        assert!(!wire.contains(leaked), "{leaked:?} is on the wire: {wire}");
    }
}
