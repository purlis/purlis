// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-124 and #9115's Reveal rule** (A4.3, #8160; design §7.3): **Reveal in {Finder}** on a
//! set-aside entry is `folder_reveal(plane, ws, mark)`. The mark must be a ULID and a standing
//! set-aside mark of that workspace, and every path comes from the mark, none from the caller.
//! A set-aside place's shown path decides only what is shown: Reveal opens the place with
//! `Place::open_held` from the mark, the held walk `gone()` uses, and never acts on the shown
//! string, so a link part-way down the place is refused though it leads to a folder. The same
//! rule holds for `view_mark`'s `SetAsideNote.path`: it is the place plainly below its root, or
//! no note at all.

use std::path::PathBuf;

use purlis_core::sweep::{FailWhy, Place, PlaceRoot, Records, SetAsideWhy, Step};

use super::{State, TS, WS, mark, marked, state};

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

/// What Reveal handed the file manager for `mark` of `ws`, or its refusal.
fn revealed(s: &State, ws: &str, mark: &str) -> Result<PathBuf, String> {
    let mut shown = None;
    s.records
        .reveal_set_aside(ws, mark, |path| shown = Some(path.to_path_buf()))?;
    Ok(shown.expect("Reveal shows the place it opened"))
}

#[test]
fn reveal_opens_a_standing_set_aside_place_from_its_mark() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    std::fs::create_dir_all(s.project.join("trash/a/aside")).unwrap();
    let aside = mark("fix-aside", 1);
    s.records.step(&aside, marked(&aside, 1)).unwrap();
    s.records.step(&aside, set_aside("trash/a/aside")).unwrap();

    assert_eq!(
        revealed(&s, WS, &aside.id.to_string()),
        Ok(s.project.join("trash/a/aside"))
    );
}

#[test]
fn reveal_refuses_what_is_not_a_standing_set_aside_mark_of_the_workspace() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    std::fs::create_dir_all(s.project.join("trash/a/aside")).unwrap();
    let aside = mark("fix-aside", 1);
    s.records.step(&aside, marked(&aside, 1)).unwrap();
    s.records.step(&aside, set_aside("trash/a/aside")).unwrap();
    // Marked, never set aside.
    let removing = mark("fix-removing", 2);
    s.records.step(&removing, marked(&removing, 1)).unwrap();
    // Set aside, then settled.
    std::fs::create_dir_all(s.project.join("trash/b/settled")).unwrap();
    let settled = mark("fix-settled", 3);
    s.records.step(&settled, marked(&settled, 1)).unwrap();
    s.records
        .step(&settled, set_aside("trash/b/settled"))
        .unwrap();
    s.records
        .step(
            &settled,
            Step::Deleted {
                ts: TS.to_owned(),
                bytes: 0,
            },
        )
        .unwrap();
    let unknown = ulid::Ulid::from_parts(1_764_000_000_000, 99).to_string();

    for (ws, asked, what) in [
        (WS, "../../etc", "not a ULID"),
        (WS, "trash/a/aside", "a path, not a mark"),
        (
            "another",
            aside.id.to_string().as_str(),
            "another workspace's",
        ),
        (WS, removing.id.to_string().as_str(), "never set aside"),
        (WS, settled.id.to_string().as_str(), "settled"),
        (WS, unknown.as_str(), "no such mark"),
    ] {
        let mut called = false;
        let refused = s.records.reveal_set_aside(ws, asked, |_| called = true);
        assert!(refused.is_err(), "{what}: refused");
        assert!(!called, "{what}: nothing is shown");
    }
}

#[test]
fn reveal_refuses_a_link_part_way_down_the_place_and_never_acts_on_the_shown_string() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    // The place's first part is a link to a real folder that holds the rest: the joined string
    // names a folder, but the held walk refuses the link.
    let real = s.project.join("elsewhere");
    std::fs::create_dir_all(real.join("aside")).unwrap();
    std::os::unix::fs::symlink(&real, s.project.join("trash")).unwrap();
    assert!(
        s.project.join("trash/aside").is_dir(),
        "the string leads somewhere"
    );
    let linked = mark("fix-linked", 1);
    s.records.step(&linked, marked(&linked, 1)).unwrap();
    s.records.step(&linked, set_aside("trash/aside")).unwrap();

    let mut called = false;
    let refused = s
        .records
        .reveal_set_aside(WS, &linked.id.to_string(), |_| called = true);
    assert!(refused.is_err(), "a link part-way down is refused");
    assert!(!called, "nothing is shown");

    // A place that climbs out or is absolute is refused too, though a folder stands there.
    let outside = s.project.parent().expect("its folder").join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    for (n, path) in ["../outside".to_owned(), outside.display().to_string()]
        .into_iter()
        .enumerate()
    {
        let one = mark(&format!("fix-out-{n}"), u128::try_from(n).unwrap() + 2);
        s.records.step(&one, marked(&one, 1)).unwrap();
        s.records.step(&one, set_aside(&path)).unwrap();
        let mut called = false;
        let refused = s
            .records
            .reveal_set_aside(WS, &one.id.to_string(), |_| called = true);
        assert!(refused.is_err(), "{path}: refused");
        assert!(!called, "{path}: nothing is shown");
    }
}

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
