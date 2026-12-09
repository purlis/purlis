// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every new store of the Repos view effort is bounded** (ADR 0086 row D4, design §8.2; R-250,
//! R-482).
//!
//! One row per store: the row names the store, builds it on a temp data or state folder, runs
//! its retention rule, and asserts what is kept and what goes. [`STORES`] names every store, and
//! the table fails when a store has no row, or a row's case is not its own store's, so a store
//! cannot be listed without its case. Later tickets add a row each and change nothing else: R1.2
//! the removal path's stores, M5 `folder-readings/`, C3.2 the merge watch's watermark.

#[cfg(unix)]
use std::collections::BTreeSet;

#[cfg(unix)]
use purlis_core::measure::sizes::{FolderSizes, Sizes};
#[cfg(unix)]
use purlis_core::sweep::Folder;

/// Every store the effort adds that grows, by its path under its home.
#[cfg(unix)]
const STORES: [&str; 3] = [
    "folder-sizes/",
    "folder-readings/",
    "removing/<mark>.restore.jsonl",
];

/// Each store's case: builds it, runs its retention rule, and asserts what stays and what goes.
/// A row's case: it builds its store, bounds it, asserts, and answers the store's name.
#[cfg(unix)]
type Case = fn() -> &'static str;

#[cfg(unix)]
const ROWS: [(&str, Case); 3] = [
    ("folder-sizes/", folder_sizes),
    ("folder-readings/", folder_readings),
    ("removing/<mark>.restore.jsonl", restore_records),
];

/// The sizes file is kept on Unix only before G1.
#[cfg(unix)]
#[test]
fn every_new_store_is_bounded() {
    purlis_core::unsteered!();
    let listed: BTreeSet<&str> = STORES.into_iter().collect();
    let rowed: BTreeSet<&str> = ROWS.iter().map(|(store, _)| *store).collect();
    assert_eq!(listed, rowed, "every store has exactly one row");
    assert_eq!(rowed.len(), ROWS.len(), "and no store two");
    let mut run = BTreeSet::new();
    for (store, case) in ROWS {
        // Each case answers the store it built and bounded, so a row whose case is another
        // store's, or that never reaches its assertions, fails here.
        assert_eq!(case(), store, "the row's case is its own store's");
        run.insert(store);
    }
    assert_eq!(run, listed, "every row ran");
}

#[cfg(unix)]
/// `folder-sizes/`: an entry for a folder that no longer exists is dropped, and one for a folder
/// that exists is kept.
fn folder_sizes() -> &'static str {
    let data = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(plane.path()).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let there = folder("there");
    let gone = folder("gone");
    std::fs::create_dir_all(
        purlis_core::worktree::path_for(&plane, "alpha", "api", "there").unwrap(),
    )
    .unwrap();
    let figures = FolderSizes {
        total: Some(4096),
        build_outputs: Some(0),
        measured_at: 1,
        dirty: false,
    };
    let mut sizes = Sizes::load(data.path(), &plane);
    sizes.set(there.clone(), figures);
    sizes.set(gone.clone(), figures);
    sizes.save().unwrap();

    let mut kept = Sizes::load(data.path(), &plane);
    kept.keep_existing(&plane);
    kept.save().unwrap();

    let after = Sizes::load(data.path(), &plane);
    assert_eq!(
        after.get(&there),
        Some(&figures),
        "a folder that exists keeps its sizes"
    );
    assert_eq!(
        after.get(&gone),
        None,
        "a folder that is gone loses its entry"
    );
    "folder-sizes/"
}

#[cfg(unix)]
/// `folder-readings/` (M5, R-078): bounded to the folders git lists. A folder its workspace's
/// next listing lacks loses its entry and its answer, and a listed one keeps both, in memory and
/// in the file.
fn folder_readings() -> &'static str {
    use purlis_core::sweep::kept::Readings;
    use purlis_core::sweep::{Kept, ListedFolder};

    let data = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(piece.to_owned()),
        path: plane.path().join(piece),
        gone: false,
        last_commit: None,
    };
    let (there, gone) = (folder("there"), folder("gone"));
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let mut readings = Readings::default();
    readings.listed(
        "alpha",
        at,
        vec!["api".to_owned()],
        vec![listed("there"), listed("gone")],
    );
    readings.answered(there.clone(), Err(Kept::Locked(None)), at);
    readings.answered(gone.clone(), Err(Kept::Locked(None)), at);
    readings.save(data.path(), plane.path()).unwrap();

    let mut kept = Readings::load(data.path(), plane.path());
    assert!(
        kept.answer(&gone).is_some(),
        "kept until git lists the workspace again"
    );
    kept.listed("alpha", at, vec!["api".to_owned()], vec![listed("there")]);
    assert!(
        kept.answer(&gone).is_none(),
        "a folder git no longer lists loses its answer"
    );
    kept.save(data.path(), plane.path()).unwrap();

    let after = Readings::load(data.path(), plane.path());
    let entries: Vec<&Folder> = after
        .listing("alpha")
        .expect("alpha is kept")
        .folders
        .iter()
        .map(|one| &one.folder)
        .collect();
    assert_eq!(entries, [&there], "only the folder git lists has an entry");
    assert_eq!(
        after.answer(&there).map(|answer| &answer.answer),
        Some(&Err(Kept::Locked(None))),
        "a listed folder keeps its answer"
    );
    assert!(after.answer(&gone).is_none(), "and the other has none");
    "folder-readings/"
}

#[cfg(unix)]
/// `removing/<mark>.restore.jsonl` (R-169's later part, A4.2b; design §3.6's retention table):
/// the restore record and Restore's own lock are kept while their mark is, and go with it, under
/// [`purlis_core::sweep::intent::mark_expires`]: a mark ended over `keep_for` ago takes them
/// with its own file; a mark still under way, and one that ended lately, keep theirs.
fn restore_records() -> &'static str {
    use purlis_core::sweep::intent::StateRecords;
    use purlis_core::sweep::{Limits, Mark, Records, Step};

    use crate::sweep::intent::marked;

    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().canonicalize().unwrap().join("state");
    let records = StateRecords::at(&state);
    let keep_for = Limits::default().keep_for;
    let day: u64 = 24 * 60 * 60 * 1000;
    let now_ms: u64 = 1_764_000_000_000;
    let now = jiff::Timestamp::from_millisecond(i64::try_from(now_ms).unwrap()).unwrap();
    let mark = |piece: &str, age_days: u64, n: u128| Mark {
        id: ulid::Ulid::from_parts(now_ms - age_days * day, n),
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
    };
    let deleted = Step::Deleted {
        ts: "2026-10-01T00:00:00Z".to_owned(),
        bytes: 0,
    };
    let restoring = serde_json::json!({"v": 1, "step": "restoring"});
    let (ended, live, lately) = (
        mark("ended", 31, 1),
        mark("live", 31, 2),
        mark("lately", 1, 3),
    );
    for (one, ends) in [(&ended, true), (&live, false), (&lately, true)] {
        records.step(one, marked(one, 1)).unwrap();
        if ends {
            records.step(one, deleted.clone()).unwrap();
        }
        records.restore_step(one.id, &restoring).unwrap();
        drop(
            records
                .lock_restore(one.id)
                .unwrap()
                .expect("Restore's lock"),
        );
    }

    let going = records.expired_files(now, keep_for).unwrap();
    let of = |mark: &Mark| -> BTreeSet<String> {
        going
            .iter()
            .filter(|name| name.starts_with(&mark.id.to_string()))
            .cloned()
            .collect()
    };
    let id = ended.id;
    assert!(
        of(&ended).is_superset(&BTreeSet::from([
            format!("{id}.jsonl"),
            format!("{id}.restore.jsonl"),
            format!("{id}.restore.lock"),
        ])),
        "an expired mark takes its restore record and Restore's lock with it: {going:?}"
    );
    assert!(
        of(&live).is_empty(),
        "a mark under way keeps its record: {going:?}"
    );
    assert!(
        of(&lately).is_empty(),
        "a mark ended lately keeps it: {going:?}"
    );
    "removing/<mark>.restore.jsonl"
}
