// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A held finished folder is heard as held** (D28.6, V2.5): a run tells each workspace's
//! answers as it goes ([`purlis_core::sweep::run_heard`]), and the Repos view's model reads a
//! folder by its last answer. A finished folder an open chat claims is told as
//! `Removal::Held`, as the run lists it, so a row a chat came to hold moves with it.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::Who;
use purlis_core::sweep::{Folder, Heard, Mode, Removal, Scope};
use purlis_core::worktree::Located;

use super::super::support;
use super::{cut, heard_with};

const HOLDER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";

fn holder() -> Live {
    Live {
        id: HOLDER.to_owned(),
        chat: Some(3),
        back: true,
        title: None,
    }
}

/// Every answer the run told for `folder`.
fn told(heard: &[Heard], folder: &Folder) -> Vec<Result<Removal, purlis_core::sweep::Kept>> {
    heard
        .iter()
        .filter_map(|one| match one {
            Heard::Read { answers, .. } => Some(answers),
            Heard::Listed { .. } | Heard::Marks { .. } => None,
        })
        .flatten()
        .filter(|(of, _)| of == folder)
        .map(|(_, answer)| answer.clone())
        .collect()
}

#[test]
fn a_held_finished_folder_is_heard_as_held() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "held");
    cut(&f.plane, "alpha", "api", "free");
    let who = Who {
        chat: Some(HOLDER.to_owned()),
        ..Who::here(None, None, None)
    };
    piececlaim::take(
        &f.plane,
        &Located {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "held".to_owned(),
        },
        &who,
        Some(&[holder()]),
        Act::Commit,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    )
    .unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let open = || OpenChats {
        live: Some(vec![holder()]),
        ..OpenChats::nobody()
    };

    let (swept, heard) = heard_with(
        &f.plane,
        Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        Mode::Propose,
        &open,
    );
    let listed_held: Vec<_> = swept
        .proposed
        .iter()
        .filter(|(of, _)| *of == folder("held"))
        .map(|(_, removal)| removal.clone())
        .collect();
    assert!(
        matches!(listed_held.as_slice(), [Removal::Held { .. }]),
        "listed held: {listed_held:?}"
    );
    assert_eq!(
        told(&heard, &folder("held")),
        listed_held.into_iter().map(Ok).collect::<Vec<_>>(),
        "told as it is listed"
    );
    // The positive control: the free folder beside it is told, proposed.
    assert!(
        matches!(
            told(&heard, &folder("free")).as_slice(),
            [Ok(Removal::Proposed(_))]
        ),
        "{heard:?}"
    );
}
