// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **#9115's Reveal rule, for the view** (A4.3, #8160): `view_mark`'s `SetAsideNote.path` is the
//! place plainly below its root, or no note at all. A shown path is never one outside purlis's
//! places, and nothing acts on it.

use purlis_core::sweep::Records;

use super::{WS, mark, marked, set_aside_in_project as set_aside, state};

#[test]
fn the_view_s_set_aside_note_names_only_a_place_plainly_below_its_root() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    std::fs::create_dir_all(s.project.join("trash/a/plain")).unwrap();
    let outside = s.project.parent().expect("its folder").join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let mut marks = Vec::new();
    for (n, path) in [
        "trash/a/plain".to_owned(),
        "../outside".to_owned(),
        outside.display().to_string(),
    ]
    .into_iter()
    .enumerate()
    {
        let one = mark(&format!("fix-{n}"), u128::try_from(n).unwrap() + 1);
        s.records.step(&one, marked(&one, 1)).unwrap();
        s.records.step(&one, set_aside(&path)).unwrap();
        marks.push(one);
    }

    let open = s.records.view_marks(WS).unwrap();
    let notes: Vec<Option<String>> = marks
        .iter()
        .map(|one| {
            let (_, marked) = open
                .iter()
                .find(|(folder, _)| *folder == one.folder)
                .expect("still an open removal");
            marked.set_aside.as_ref().map(|note| note.path.clone())
        })
        .collect();
    assert_eq!(
        notes,
        [
            Some(s.project.join("trash/a/plain").display().to_string()),
            None,
            None
        ]
    );
}
