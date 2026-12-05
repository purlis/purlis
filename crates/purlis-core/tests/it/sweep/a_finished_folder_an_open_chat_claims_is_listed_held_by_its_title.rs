// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A finished folder an open chat claims is listed held, by its title** (R-036's sweep half;
//! D28.6, D28.14): a propose run answers it as `Removal::Held { by }` with the holding chat's
//! title, never proposed for removal; a prune of the same folder keeps it, saying why as it
//! always did; and an Auto run removes nothing of it.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::Who;
use purlis_core::sweep::{Counting, Folder, Kept, Mode, Removal, Scope};
use purlis_core::worktree::Located;

use super::super::support;
use super::{cut, swept_with};

const HOLDER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";

fn holder() -> Live {
    Live {
        id: HOLDER.to_owned(),
        chat: Some(7),
        back: true,
        title: Some("Fix the login form".to_owned()),
    }
}

#[test]
fn a_finished_folder_an_open_chat_claims_is_listed_held_by_its_title() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tree = cut(&f.plane, "alpha", "api", "claimed");
    let who = Who {
        session: Some("7".to_owned()),
        persona: None,
        chat: Some(HOLDER.to_owned()),
        host: "box".into(),
        log: "box".into(),
    };
    piececlaim::take(
        &f.plane,
        &Located {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "claimed".to_owned(),
        },
        &who,
        Some(&[holder()]),
        Act::Commit,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    )
    .unwrap();
    let claimed = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "claimed".to_owned(),
    };
    let open = || OpenChats {
        live: Some(vec![holder()]),
        ..OpenChats::nobody()
    };
    let every = || Scope::Every {
        ws: vec!["alpha".to_owned()],
    };

    let (proposed, _) = swept_with(
        &f.plane,
        every(),
        Mode::Propose,
        &Counting::default(),
        &open,
    );
    assert_eq!(
        proposed.proposed,
        [(
            claimed.clone(),
            Removal::Held {
                by: "Fix the login form".to_owned()
            }
        )]
    );
    assert!(proposed.kept.is_empty(), "{proposed:?}");

    let records = Counting::default();
    let (auto, _) = swept_with(&f.plane, every(), Mode::Auto, &records, &open);
    assert!(
        auto.removed.is_empty() && auto.failed.is_empty(),
        "{auto:?}"
    );
    assert!(tree.is_dir(), "an Auto run left it");
    assert_eq!(records.calls().step, 0, "{:?}", records.calls());

    let (pruned, _) = swept_with(
        &f.plane,
        every(),
        Mode::Prune {
            dry_run: true,
            keep_branches: false,
            repo: None,
        },
        &Counting::default(),
        &open,
    );
    assert!(pruned.proposed.is_empty(), "{pruned:?}");
    assert_eq!(
        pruned.kept,
        [(
            claimed.clone(),
            Kept::HeldBy {
                by: "Fix the login form".to_owned(),
                why: "chat 7 holds it and has declared neither done nor abandoned".to_owned(),
            }
        )]
    );

    // The usual case: the chat stands in the folder it claims. prune says it stands there, as
    // it always has; the listing still names the chat by its claim's title.
    let at = std::fs::canonicalize(&tree).unwrap();
    let standing = move || OpenChats {
        live: Some(vec![holder()]),
        stand_at: vec![at.join("src")],
        ..OpenChats::nobody()
    };
    let (pruned, _) = swept_with(
        &f.plane,
        every(),
        Mode::Prune {
            dry_run: true,
            keep_branches: false,
            repo: None,
        },
        &Counting::default(),
        &standing,
    );
    assert_eq!(
        pruned.kept,
        [(
            claimed.clone(),
            Kept::HeldBy {
                by: "Fix the login form".to_owned(),
                why: "an open chat stands in it".to_owned(),
            }
        )]
    );
    let (proposed, _) = swept_with(
        &f.plane,
        every(),
        Mode::Propose,
        &Counting::default(),
        &standing,
    );
    assert_eq!(
        proposed.proposed,
        [(
            claimed,
            Removal::Held {
                by: "Fix the login form".to_owned()
            }
        )]
    );
}
