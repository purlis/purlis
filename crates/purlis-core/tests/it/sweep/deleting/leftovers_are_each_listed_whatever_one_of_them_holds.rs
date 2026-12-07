// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-141's leftovers, each listed** (the #8881 review): a folder in a trash place that no
//! mark's record names is listed for the person, never deleted, whatever another leftover
//! holds. One with a folder purlis may not read is listed with no size; one deeper than the
//! walk goes is listed with no size; neither hides the others, which keep their sizes.

use std::os::unix::fs::PermissionsExt as _;

use purlis_core::sweep::trash;

use super::Bench;

#[test]
fn leftovers_are_each_listed_whatever_one_of_them_holds() {
    purlis_core::unsteered!();
    let bench = Bench::new(&[]);
    let trash = bench.state.join("trash");
    let plain = trash.join("plain");
    std::fs::create_dir_all(plain.join("in")).unwrap();
    std::fs::write(plain.join("in/notes.md"), "twelve bytes").unwrap();
    let shut = trash.join("shut");
    std::fs::create_dir_all(shut.join("locked")).unwrap();
    std::fs::write(shut.join("locked/x"), "x").unwrap();
    let deep = trash.join("deep");
    let mut at = deep.clone();
    for n in 0..4 {
        at = at.join(format!("d{n}"));
    }
    std::fs::create_dir_all(&at).unwrap();

    std::fs::set_permissions(shut.join("locked"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let left = trash::leftovers(&[&bench.state, &bench.project_state], &bench.state, 3);
    std::fs::set_permissions(shut.join("locked"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut left = left.expect("one leftover's contents never fail the list");
    left.sort_by(|a, b| a.path.cmp(&b.path));
    let seen: Vec<_> = left
        .iter()
        .map(|l| (l.path.file_name().unwrap().to_owned(), l.bytes))
        .collect();
    assert_eq!(
        seen,
        [
            ("deep".into(), None),
            ("plain".into(), Some(12)),
            ("shut".into(), None),
        ],
        "{left:?}"
    );
    assert!(shut.join("locked/x").is_file() && plain.join("in/notes.md").is_file());
}
