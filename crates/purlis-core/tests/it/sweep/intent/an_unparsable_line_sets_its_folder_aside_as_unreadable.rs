// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A whole line that does not parse sets its folder aside as `Unreadable`** (R-102): three
//! finished folders, one with a mark whose second line is garbage; Auto, over the real records,
//! sets that one aside where it stands and removes the other two. Where the intent record
//! cannot be read at all, nothing is removed (D26.11).

use std::io::Write as _;

use purlis_core::sweep::{Because, Mode, Records, Removal, SetAsideWhy};

use super::super::super::support;
use super::super::{cut, every, swept};
use super::{marked, state};

#[test]
fn an_unparsable_line_sets_its_folder_aside_as_unreadable() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let kept = cut(&f.plane, "alpha", "api", "kept");
    let one = cut(&f.plane, "alpha", "api", "one");
    let two = cut(&f.plane, "alpha", "api", "two");
    let (s, _) = state();
    let m = purlis_core::sweep::Mark {
        id: ulid::Ulid::from_parts(1_764_000_000_000, 9),
        folder: purlis_core::sweep::Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "kept".to_owned(),
        },
    };
    s.records.step(&m, marked(&m, 1)).unwrap();
    std::fs::OpenOptions::new()
        .append(true)
        .open(s.records.file_of(m.id))
        .unwrap()
        .write_all(b"garbage\n")
        .unwrap();

    let (answered, said) = swept(&f.plane, every(&["alpha"]), Mode::Auto, &s.records);
    assert_eq!(
        answered.proposed,
        [(
            m.folder.clone(),
            Removal::SetAside {
                why: SetAsideWhy::Unreadable,
                path: kept.display().to_string(),
            }
        )],
        "{said:?}"
    );
    assert!(kept.is_dir(), "nothing automatic touches it");
    let mut went: Vec<&str> = answered.removed.iter().map(|l| l.piece.as_str()).collect();
    went.sort_unstable();
    assert_eq!(went, ["one", "two"], "{said:?}\n{answered:?}");
    assert!(!one.exists() && !two.exists());
    assert!(answered.failed.is_empty(), "{:?}", answered.failed);

    // An intent record that cannot be read at all holds every folder.
    let f = support::plane_with_clone("api");
    let held = cut(&f.plane, "alpha", "api", "held");
    let (s, _) = state();
    std::fs::create_dir_all(&s.state).unwrap();
    std::fs::write(s.state.join("removing"), "not a folder").unwrap();
    let (answered, said) = swept(&f.plane, every(&["alpha"]), Mode::Auto, &s.records);
    assert!(held.is_dir(), "{said:?}");
    assert!(answered.removed.is_empty());
    assert!(matches!(
        answered.proposed.as_slice(),
        [(_, Removal::Proposed(Because::StateUnwritable(_)))]
    ));
}
