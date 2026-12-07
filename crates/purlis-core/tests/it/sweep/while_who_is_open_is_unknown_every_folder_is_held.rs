// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **While who is open is unknown, every folder is held** (R-069's core half, V2.3): a run read
//! with `OpenChats.unknown` keeps a folder on its base with `Kept::Held`, and the same run with it
//! known proposes it. The app's half, with a session host that has not answered, is
//! `a_finished_folder_is_kept_until_the_session_host_answers`.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Counting, Folder, Kept, Mode, Scope};

use super::super::support;
use super::{cut, swept_with};

#[test]
fn while_who_is_open_is_unknown_every_folder_is_held() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "on-base");
    let on_base = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "on-base".to_owned(),
    };
    let every = || Scope::Every {
        ws: vec!["alpha".to_owned()],
    };

    let unknown = || OpenChats {
        unknown: true,
        unknown_why: None,
        ..OpenChats::nobody()
    };
    let (held, _) = swept_with(
        &f.plane,
        every(),
        Mode::Propose,
        &Counting::default(),
        &unknown,
    );
    assert!(held.proposed.is_empty(), "{held:?}");
    assert_eq!(
        held.kept,
        [(
            on_base.clone(),
            Kept::HeldNotKnown {
                why: "purlis does not know yet which chats are open".to_owned(),
                host: Some(purlis_core::dispatchplace::HostUnknown::NotAnswered),
            }
        )]
    );

    // The control: the same folder, once who is open is known, is proposed.
    let (known, _) = swept_with(
        &f.plane,
        every(),
        Mode::Propose,
        &Counting::default(),
        &OpenChats::nobody,
    );
    assert_eq!(
        known.proposed.iter().map(|(at, _)| at).collect::<Vec<_>>(),
        [&on_base]
    );
}
