// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-628, the core half: every standing set-aside mark, with its sentence and its path**
//! (A4.2b, #8160; D24.6, D25.5). Read from the marks, never from what one recovery did: a mark
//! set aside before `removed` (a run's, or an earlier session's) and one set aside after it (the
//! deleting child's `ChangedAfterRemoval`, which no run of this app wrote) are both listed. A
//! mark that went on to `deleted` (settled, R-629), one whose entry is gone, one never set aside,
//! and another workspace's are not. The read writes nothing.

use purlis_core::reposmodel::SetAsideNotice;
use purlis_core::sweep::{FailWhy, Place, PlaceRoot, Records, SetAsideWhy, Step};

use super::{TS, WS, mark, marked, state};

fn set_aside(path: &str, why: SetAsideWhy) -> Step {
    Step::SetAside {
        ts: TS.to_owned(),
        at: Place {
            at: PlaceRoot::Project,
            path: path.to_owned(),
        },
        why,
    }
}

#[test]
fn the_records_list_every_standing_set_aside_mark() {
    purlis_core::unsteered!();
    let (s, volume) = state();
    for entry in [
        "trash/a/before",
        "trash/b/after",
        "trash/c/settled",
        "trash/e/other",
    ] {
        std::fs::create_dir_all(s.project.join(entry)).unwrap();
    }

    // Set aside before `removed`: it could not be put back.
    let before = mark("fix-before", 1);
    s.records.step(&before, marked(&before, 1)).unwrap();
    s.records
        .step(
            &before,
            set_aside(
                "trash/a/before",
                SetAsideWhy::CouldNotPutBack(FailWhy::InUse),
            ),
        )
        .unwrap();
    // Set aside after `removed`, as the deleting child sets an entry that changed.
    let after = mark("fix-after", 2);
    s.records.step(&after, marked(&after, 1)).unwrap();
    s.records
        .step(&after, Step::Removed { ts: TS.to_owned() })
        .unwrap();
    s.records
        .step(
            &after,
            set_aside("trash/b/after", SetAsideWhy::ChangedAfterRemoval),
        )
        .unwrap();
    // Set aside, then settled: it ended `deleted`.
    let settled = mark("fix-settled", 3);
    s.records.step(&settled, marked(&settled, 1)).unwrap();
    s.records
        .step(
            &settled,
            set_aside("trash/c/settled", SetAsideWhy::Unexpected),
        )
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
    // Set aside where nothing is now: its path was removed by hand.
    let gone = mark("fix-gone", 4);
    s.records.step(&gone, marked(&gone, 1)).unwrap();
    s.records
        .step(&gone, set_aside("trash/d/gone", SetAsideWhy::Unexpected))
        .unwrap();
    // Never set aside.
    let removed = mark("fix-removed", 5);
    s.records.step(&removed, marked(&removed, 1)).unwrap();
    s.records
        .step(&removed, Step::Removed { ts: TS.to_owned() })
        .unwrap();
    // Another workspace's.
    let mut other = mark("fix-other", 6);
    other.folder.ws = "another".to_owned();
    s.records.step(&other, marked(&other, 1)).unwrap();
    s.records
        .step(&other, set_aside("trash/e/other", SetAsideWhy::Unexpected))
        .unwrap();
    let syncs = volume.syncs();

    let at = |entry: &str| s.project.join(entry).display().to_string();
    assert_eq!(
        s.records.set_aside_notices_of(&[WS]).unwrap(),
        [
            SetAsideNotice {
                mark: before.id.to_string(),
                ws: WS.to_owned(),
                sentence: format!(
                    "purlis moved this folder aside and could not finish: something has files \
                     open in it. It is at `{}`.",
                    at("trash/a/before")
                ),
                path: at("trash/a/before"),
            },
            SetAsideNotice {
                mark: after.id.to_string(),
                ws: WS.to_owned(),
                sentence: format!(
                    "purlis kept this folder aside: files changed while it was being removed. It \
                     is at `{}`.",
                    at("trash/b/after")
                ),
                path: at("trash/b/after"),
            },
        ]
    );
    assert_eq!(
        s.records
            .set_aside_notices_of(&["another"])
            .unwrap()
            .into_iter()
            .map(|notice| notice.mark)
            .collect::<Vec<_>>(),
        [other.id.to_string()]
    );
    assert_eq!(volume.syncs(), syncs, "the read writes nothing");
}

/// R-628: a notice names only a place plainly below its root. One whose recorded path climbs out
/// or is absolute is not listed, though something stands where it leads: what the window would
/// reveal is never a place outside purlis's trash.
#[test]
fn a_set_aside_place_that_is_not_plainly_below_its_root_is_never_a_notice() {
    purlis_core::unsteered!();
    let (s, _volume) = state();
    std::fs::create_dir_all(s.project.join("trash/a/plain")).unwrap();
    let outside = s.project.parent().expect("its folder").join("outside");
    std::fs::create_dir_all(&outside).unwrap();

    let mut listed = Vec::new();
    for (n, path) in [
        "trash/a/plain".to_owned(),
        "../outside".to_owned(),
        "trash/../../outside".to_owned(),
        outside.display().to_string(),
    ]
    .into_iter()
    .enumerate()
    {
        let one = mark(&format!("fix-{n}"), u128::try_from(n).unwrap() + 1);
        s.records.step(&one, marked(&one, 1)).unwrap();
        s.records
            .step(&one, set_aside(&path, SetAsideWhy::Unexpected))
            .unwrap();
        listed.push(one);
    }
    let notices: Vec<String> = s
        .records
        .set_aside_notices_of(&[WS])
        .unwrap()
        .into_iter()
        .map(|notice| notice.path)
        .collect();
    assert_eq!(
        notices,
        [s.project.join("trash/a/plain").display().to_string()]
    );
    assert_eq!(s.records.set_aside_said(listed[1].id), None);
}
