// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-637, J-8**: where neither trash place is on the folder's disk, purlis's own clearing
//! leaves every output and says so in its draft sentence; the person's records each one and the
//! deleting child deletes it where it stands, by its identity, with no rename. One in use again
//! by then, or another folder in its place, stays.

use purlis_core::sweep::clearing::NotCleared;
use purlis_core::sweep::{ClearedBecause, Ended, Records as _, SetAsideWhy, Step, StepKind};

use super::{Ask, Bench, EXDEV, MountedAt, Scripted, before, under_pressure};
use crate::support::git;

const OUTPUTS: [&str; 2] = ["target", "node_modules"];

/// A bench whose renames answer `EXDEV` for both trash places.
fn on_another_disk() -> (Bench, [std::path::PathBuf; 2]) {
    let mut bench = Bench::built(&OUTPUTS);
    bench.rename = Scripted::answering(&[EXDEV, EXDEV]);
    let paths = OUTPUTS.map(|below| bench.at("one").join(below));
    (bench, paths)
}

#[test]
fn a_clearing_on_another_disk_is_skipped_by_the_sweep_and_done_in_place_by_the_person() {
    purlis_core::unsteered!();
    for because in [ClearedBecause::Pressure, ClearedBecause::ReachedBase] {
        let (bench, paths) = on_another_disk();
        let now = bench.later();
        let cleared = bench.clear(
            &Ask {
                because,
                reached_base: true,
                ..under_pressure()
            },
            &paths,
            now,
        );
        assert!(cleared.entries.is_empty(), "{cleared:?}");
        assert_eq!(cleared.bytes, 0);
        assert_eq!(
            cleared.refused,
            paths.clone().map(|path| (path, NotCleared::OtherDisk))
        );
        assert_eq!(
            cleared.refused[0].1.to_string(),
            "It is on another disk, so purlis does not clear its build outputs by itself."
        );
        assert!(bench.rename.renamed.lock().unwrap().is_empty());
        // Its mark ends, and says nothing in Removed.
        for mark in bench.handed() {
            assert_eq!(bench.child(mark, now).ended, Some(Ended::Deleted(0)));
        }
        assert!(bench.removed(now).is_empty());
        assert!(bench.heard.borrow().is_empty());
        assert!(paths.iter().all(|path| path.join("made.txt").is_file()));
        for place in [&bench.state, &bench.project_state] {
            let left = std::fs::read_dir(place.join("trash")).map(|entries| {
                entries
                    .filter(|e| e.as_ref().unwrap().file_type().unwrap().is_dir())
                    .count()
            });
            assert_eq!(left.unwrap_or(0), 0, "no empty mark folder stays");
        }
    }

    let (bench, paths) = on_another_disk();
    let now = bench.later();
    let cleared = bench.clear(&Ask::default(), &paths, now);
    assert_eq!(cleared.entries, paths, "{cleared:?}");
    assert!(cleared.refused.is_empty());
    assert!(paths.iter().all(|path| path.join("made.txt").is_file()));
    let handed = bench.handed();
    let out = bench.child(handed[0], now);
    assert_eq!(out.ended, Some(Ended::Deleted(8)), "{out:?}");
    assert!(paths.iter().all(|path| !path.exists()));
    assert!(bench.at("one").join("Cargo.toml").is_file());
    assert!(bench.rename.renamed.lock().unwrap().is_empty());
    assert_eq!(bench.kinds().last(), Some(&StepKind::Deleted));
    assert_eq!(bench.removed(now).len(), 1);
}

#[test]
fn an_output_in_use_again_or_replaced_is_not_deleted_where_it_stands() {
    purlis_core::unsteered!();
    let (bench, paths) = on_another_disk();
    let now = bench.later();
    let cleared = bench.clear(&Ask::default(), &paths, now);
    assert_eq!(cleared.entries, paths, "{cleared:?}");
    // One is built in again, a minute after; the other is another folder now.
    std::fs::File::open(paths[0].join("made.txt"))
        .unwrap()
        .set_modified(before(now, -1).into())
        .unwrap();
    std::fs::rename(&paths[1], bench.at("one").join("was")).unwrap();
    bench.build("one", "node_modules");

    let handed = bench.handed();
    let out = bench.child(handed[0], now);

    assert_eq!(out.ended, Some(Ended::Deleted(0)), "{out:?}");
    assert!(paths.iter().all(|path| path.join("made.txt").is_file()));
    assert!(bench.at("one").join("was/made.txt").is_file());
    // Its line says what went, which is nothing, not what was to go.
    let freed: Vec<_> = bench.removed(now).iter().map(|l| l.bytes_freed).collect();
    assert_eq!(freed, [Some(0)]);
}

/// The output is still in the folder until the child comes, so a chat may have used it since:
/// each thing the clearing asked is asked again, and any of them keeps it whole.
#[test]
fn an_output_a_chat_came_back_to_is_not_deleted_where_it_stands() {
    purlis_core::unsteered!();
    type Meanwhile = fn(&Bench, &std::path::Path, jiff::Timestamp);
    let cases: [(&str, i64, Meanwhile); 3] = [
        ("a file deep in it was changed", 0, |_, target, now| {
            let deep = std::fs::File::create(target.join("debug/deps/deep.txt")).unwrap();
            deep.set_modified(before(now, -1).into()).unwrap();
        }),
        ("a file in it was added to git", 0, |bench, _, _| {
            git(&bench.at("one"), &["add", "-f", "target/made.txt"]);
        }),
        ("the child comes too late to know", 61, |_, _, _| {}),
    ];
    for (said, late, meanwhile) in cases {
        let (bench, paths) = on_another_disk();
        let target = &paths[0];
        let now = bench.later();
        let cleared = bench.clear(&Ask::default(), std::slice::from_ref(target), now);
        assert_eq!(
            cleared.entries,
            std::slice::from_ref(target),
            "{said}: {cleared:?}"
        );
        meanwhile(&bench, target, now);

        let out = bench.child(bench.handed()[0], before(now, -late));

        assert_eq!(out.ended, Some(Ended::Deleted(0)), "{said}: {out:?}");
        assert!(target.join("made.txt").is_file(), "{said}");
        assert!(target.join("debug/deps").is_dir(), "{said}");
        assert!(!bench.kinds().contains(&StepKind::Deleting), "{said}");
    }
}

#[test]
fn an_in_place_delete_that_stopped_is_never_recorded_deleted() {
    purlis_core::unsteered!();
    // It died before its first unlink: the next try deletes it all.
    let (bench, paths) = on_another_disk();
    let now = bench.later();
    bench.clear(&Ask::default(), &paths[..1], now);
    let (mark, _) = bench.marks().remove(0);
    let began = || Step::Deleting {
        ts: now.to_string(),
    };
    bench.records.step(&mark, began()).unwrap();
    assert_eq!(bench.child(mark.id, now).ended, Some(Ended::Deleted(4)));
    assert!(!paths[0].exists());

    // It died with some of it gone: what is left may be a chat's by now, so it stays, and after
    // three tries the person is told, never that it was deleted.
    let (bench, paths) = on_another_disk();
    let now = bench.later();
    bench.clear(&Ask::default(), &paths[..1], now);
    let (mark, _) = bench.marks().remove(0);
    bench.records.step(&mark, began()).unwrap();
    std::fs::remove_file(paths[0].join("made.txt")).unwrap();
    std::fs::File::open(&paths[0])
        .unwrap()
        .set_modified(before(now, -1).into())
        .unwrap();
    for _ in 0..2 {
        let out = bench.child(mark.id, now);
        assert!(matches!(out.ended, Some(Ended::Later(_))), "{out:?}");
    }
    let out = bench.child(mark.id, now);
    assert!(
        matches!(
            out.ended,
            Some(Ended::SetAside(SetAsideWhy::CouldNotDelete(_)))
        ),
        "{out:?}"
    );
    assert!(paths[0].join("debug/deps").is_dir());
    assert!(!bench.kinds().contains(&StepKind::Deleted));
}

#[test]
fn an_output_with_a_mount_in_it_is_not_emptied_where_it_stands() {
    purlis_core::unsteered!();
    let (bench, paths) = on_another_disk();
    let now = bench.later();
    bench.clear(&Ask::default(), &paths[..1], now);
    let mounted = MountedAt(Some(paths[0].join("debug")));
    let out = bench.child_among(bench.handed()[0], now, &mounted);
    assert!(matches!(out.ended, Some(Ended::Later(_))), "{out:?}");
    assert!(paths[0].join("made.txt").is_file());
    assert!(!bench.kinds().contains(&StepKind::Deleting));
}
