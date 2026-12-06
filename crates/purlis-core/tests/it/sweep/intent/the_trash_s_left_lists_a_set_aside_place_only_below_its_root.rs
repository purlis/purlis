// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`trash::left` names a set-aside place only where it is plainly below its root** (#9115's
//! first item; R-501, R-628). Doctor's rows list each set-aside entry by its place. A mark whose
//! recorded place climbs out with `..` or is absolute is never listed at that place, though a
//! folder stands there: its entry is listed as it stands in the trash, a leftover, and the place
//! outside is never named.

use purlis_core::sweep::{FailWhy, Place, PlaceRoot, Records, SetAsideWhy, Step, trash};

use super::{TS, mark, marked, state};

fn set_aside(path: &str) -> Step {
    Step::SetAside {
        ts: TS.to_owned(),
        at: Place {
            at: PlaceRoot::Project,
            path: path.to_owned(),
        },
        why: SetAsideWhy::CouldNotPutBack(FailWhy::InUse),
    }
}

#[test]
fn the_trash_s_left_lists_a_set_aside_place_only_below_its_root() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    let outside = s.project.parent().expect("its folder").join("outside");
    std::fs::create_dir_all(&outside).unwrap();

    let mut entries = Vec::new();
    for (n, path) in [
        None,
        Some("../outside".to_owned()),
        Some(outside.display().to_string()),
    ]
    .into_iter()
    .enumerate()
    {
        let one = mark(&format!("fix-{n}"), u128::try_from(n).unwrap() + 1);
        // Each mark's entry stands in the project's trash, under its id.
        let entry = s.project.join("trash").join(one.id.to_string());
        std::fs::create_dir_all(entry.join("piece")).unwrap();
        let place = path.unwrap_or_else(|| format!("trash/{}/piece", one.id));
        s.records.step(&one, marked(&one, 1)).unwrap();
        s.records.step(&one, set_aside(&place)).unwrap();
        entries.push(entry);
    }

    let left = trash::left(&[&s.state, &s.project], &s.records, None, 4).unwrap();
    assert_eq!(left.set_aside, [entries[0].join("piece")]);
    let mut leftovers: Vec<_> = left.leftovers.iter().map(|l| l.path.clone()).collect();
    leftovers.sort();
    assert_eq!(leftovers, [entries[1].clone(), entries[2].clone()]);
    assert!(
        !left
            .set_aside
            .iter()
            .chain(&leftovers)
            .any(|path| path.starts_with(&outside) || path.ends_with("outside")),
        "the place outside is never named: {left:?}"
    );
}
