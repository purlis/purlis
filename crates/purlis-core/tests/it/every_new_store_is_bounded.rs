// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every new store of the Repos view effort is bounded** (ADR 0086 row D4, design §8.2; R-250,
//! R-482).
//!
//! One row per store: the row names the store, builds it on a temp data or state folder, runs
//! its retention rule, and asserts what is kept and what goes. [`STORES`] names every store, and
//! the table fails when a store has no row, or a row's case is not its own store's, so a store
//! cannot be listed without its case. R1.2 (#8161) added the rows of what the removal path keeps,
//! each bounded by the one daily pass ([`purlis_core::sweep::expiry`]) under the clock rule.
//! Other tickets' rows: D1's `folder-sizes/`, M5's `folder-readings/`, A4.2's
//! `removing/<mark>.restore.jsonl`; the trash's own retention is A4.1's
//! (`the_trash_keeps_only_what_retention_allows`), and the merge watch's watermark C3.2's.

#[cfg(unix)]
use std::collections::BTreeSet;

#[cfg(unix)]
use purlis_core::measure::sizes::{FolderSizes, Sizes};
#[cfg(unix)]
use purlis_core::sweep::Folder;

/// Every store the effort adds that grows, by its path under its home.
#[cfg(unix)]
const STORES: [&str; 12] = [
    "folder-sizes/",
    "folder-readings/",
    "removing/<mark>.restore.jsonl",
    "removed-folders/",
    "removing/<mark>.jsonl",
    "removing/<mark>.lock",
    "trash/<mark>.manifest",
    "removing/open/",
    "reserve",
    "clock.json",
    "sweep-consent.json",
    "folders-seen.json",
];

/// Each store's case: builds it, runs its retention rule, and asserts what stays and what goes.
/// A row's case: it builds its store, bounds it, asserts, and answers the store's name.
#[cfg(unix)]
type Case = fn() -> &'static str;

#[cfg(unix)]
const ROWS: [(&str, Case); 12] = [
    ("folder-sizes/", folder_sizes),
    ("folder-readings/", folder_readings),
    ("removing/<mark>.restore.jsonl", restore_records),
    ("removed-folders/", removed_folders),
    ("removing/<mark>.jsonl", ended_marks),
    ("removing/<mark>.lock", locks_with_no_mark),
    ("trash/<mark>.manifest", set_aside_manifests),
    ("removing/open/", open_markers),
    ("reserve", reserve),
    ("clock.json", clock),
    ("sweep-consent.json", sweep_consent),
    ("folders-seen.json", folders_seen),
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
const HOUR: u64 = 60 * 60 * 1000;
#[cfg(unix)]
const DAY: u64 = 24 * HOUR;
/// 2025-11-24T16:00:00Z.
#[cfg(unix)]
const NOW: u64 = 1_764_000_000_000;

/// A project's `<state>`, and its root, with no workspace.
#[cfg(unix)]
struct Kept {
    _dir: tempfile::TempDir,
    state: std::path::PathBuf,
    plane: std::path::PathBuf,
}

#[cfg(unix)]
impl Kept {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let (state, plane) = (base.join("state"), base.join("plane"));
        purlis_same_user::PrivateDirectory::open(&state).unwrap();
        std::fs::create_dir_all(plane.join("workspaces")).unwrap();
        Self {
            _dir: dir,
            state,
            plane,
        }
    }

    fn records(&self) -> purlis_core::sweep::intent::StateRecords {
        purlis_core::sweep::intent::StateRecords::reading(&self.state, &self.plane)
    }

    /// The daily pass at `now`, under the clock rule: three runs a day apart, of which the last
    /// expires.
    fn pass_at(&self, now: u64) {
        pass_at(&self.state, &self.plane, now);
    }

    /// The names in `<state>/removing` that begin with `mark`'s id.
    fn files_of(&self, id: ulid::Ulid) -> BTreeSet<String> {
        std::fs::read_dir(self.state.join("removing"))
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.strip_prefix(&id.to_string()).map(str::to_owned))
            .collect()
    }

    /// A mark of `piece` minted at `born`, with `steps` after its `marked`.
    fn marked(
        &self,
        piece: &str,
        born: u64,
        n: u128,
        steps: Vec<purlis_core::sweep::Step>,
    ) -> purlis_core::sweep::Mark {
        use crate::sweep::expiry::{mark, marked};
        use purlis_core::sweep::Records as _;
        let one = mark("alpha", piece, born, n);
        let records = self.records();
        records.step(&one, marked(&one)).unwrap();
        for step in steps {
            records.step(&one, step).unwrap();
        }
        one
    }
}

/// [`Kept::pass_at`], of the project at `plane` with its state at `state`.
#[cfg(unix)]
fn pass_at(state: &std::path::Path, plane: &std::path::Path, now: u64) {
    use purlis_core::forge::budget::VirtualClock;
    use purlis_core::sweep::{Expiring, Limits, Steady, expiry, intent::StateRecords};
    let limits = Limits::default();
    let clock = VirtualClock::new(now - 2 * DAY, 0);
    let mut steady = Steady::begun(&clock, &limits);
    let mut expiring = Expiring::default();
    let _ = std::fs::remove_file(state.join("clock.json"));
    for _ in 0..2 {
        assert_eq!(expiring.ran(state, &mut steady, &clock, &limits), None);
        clock.advance(DAY);
    }
    let at = expiring.ran(state, &mut steady, &clock, &limits);
    assert_eq!(at, Some(crate::sweep::expiry::time(now)), "a pass is due");
    expiry::run(
        &expiry::Expires {
            plane,
            records: &StateRecords::reading(state, plane),
            limits: &limits,
            isolation: &Default::default(),
            stopped: &|| false,
        },
        at.unwrap(),
    );
}

#[cfg(unix)]
fn deleted_at(ms: u64) -> purlis_core::sweep::Step {
    purlis_core::sweep::Step::Deleted {
        ts: crate::sweep::expiry::time(ms).to_string(),
        bytes: 1,
    }
}

#[cfg(unix)]
fn names<const N: usize>(names: [&str; N]) -> BTreeSet<String> {
    names.into_iter().map(str::to_owned).collect()
}

/// `removing/<mark>.restore.jsonl` (R-169's later part, A4.2b; design §3.6's retention table):
/// the restore record and Restore's own lock are kept while their mark is, and go with it.
#[cfg(unix)]
fn restore_records() -> &'static str {
    let kept = Kept::new();
    let records = kept.records();
    let restoring = serde_json::json!({"v": 1, "step": "restoring"});
    let old = NOW - 31 * DAY;
    let ended = kept.marked("ended", old, 1, vec![deleted_at(old)]);
    let live = kept.marked("live", old, 2, vec![]);
    let lately = kept.marked("lately", NOW - DAY, 3, vec![deleted_at(NOW - DAY)]);
    for one in [&ended, &live, &lately] {
        records.restore_step(one.id, &restoring).unwrap();
        drop(records.lock_restore(one.id).unwrap().expect("its lock"));
    }

    kept.pass_at(NOW);

    assert_eq!(
        kept.files_of(ended.id),
        names([]),
        "an expired mark takes its restore record and Restore's lock with it"
    );
    for (one, why) in [(&live, "under way"), (&lately, "ended lately")] {
        assert!(
            kept.files_of(one.id).is_superset(&names([
                ".jsonl",
                ".restore.jsonl",
                ".restore.lock"
            ])),
            "a mark {why} keeps its record: {:?}",
            kept.files_of(one.id)
        );
    }
    "removing/<mark>.restore.jsonl"
}

/// `removed-folders/`: a month's file goes whole once the month ended over 30 days ago.
#[cfg(unix)]
fn removed_folders() -> &'static str {
    use crate::sweep::expiry::{judged, mark};
    use purlis_core::sweep::BranchFate;
    use purlis_core::sweep::removed::Removed;
    let kept = Kept::new();
    let removed = Removed::at(&kept.state);
    // September ended at 2025-10-01T00:00:00Z.
    let ended = u64::try_from(
        "2025-10-01T00:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_millisecond(),
    )
    .unwrap();
    let line = |ms: u64, n: u128| {
        let one = mark("alpha", "done", ms, n);
        let line = judged(&one).removed_line(one.id, BranchFate::Deleted);
        removed.append("alpha", &line).unwrap();
        removed.file_of("alpha", &line.ts).unwrap()
    };
    let (september, october) = (line(ended - DAY, 1), line(ended + DAY, 2));
    kept.pass_at(ended + 30 * DAY - HOUR);
    assert!(september.is_file(), "its month ended under 30 days ago");
    kept.pass_at(ended + 30 * DAY + HOUR);
    assert!(!september.exists(), "its month ended over 30 days ago");
    assert!(october.is_file(), "a later month stays");
    "removed-folders/"
}

/// `removing/<mark>.jsonl`: a mark's file and its lock go 30 days after it ended, and not before.
/// One under way, and one that cannot be read, never go.
#[cfg(unix)]
fn ended_marks() -> &'static str {
    use purlis_core::sweep::Step;
    let kept = Kept::new();
    let records = kept.records();
    let month = 30 * DAY;
    let released = |ms: u64| Step::Released {
        ts: crate::sweep::expiry::time(ms).to_string(),
        why: "a chat opened in it".to_owned(),
    };
    let over = NOW - month - HOUR;
    let under = NOW - month + HOUR;
    let deleted = kept.marked("deleted", over, 1, vec![deleted_at(over)]);
    let back = kept.marked("back", over, 2, vec![released(over)]);
    let young = kept.marked("young", under, 3, vec![deleted_at(under)]);
    let late = kept.marked("late", NOW - 90 * DAY, 4, vec![deleted_at(under)]);
    let live = kept.marked("live", NOW - 90 * DAY, 5, vec![]);
    let torn = kept.marked("torn", NOW - 90 * DAY, 6, vec![deleted_at(NOW - 90 * DAY)]);
    std::fs::write(records.file_of(torn.id), "{\"v\":1,\"step\":\n").unwrap();
    for one in [&deleted, &back, &young, &late, &live, &torn] {
        drop(records.lock_id(one.id).unwrap().expect("its lock"));
    }

    kept.pass_at(NOW);

    assert_eq!(kept.files_of(deleted.id), names([]), "deleted long ago");
    assert_eq!(kept.files_of(back.id), names([]), "released long ago");
    for (one, why) in [
        (&young, "ended under 30 days ago"),
        (&late, "old, and ended under 30 days ago"),
        (&live, "under way"),
        (&torn, "one that cannot be read"),
    ] {
        assert!(
            kept.files_of(one.id)
                .is_superset(&names([".jsonl", ".lock"])),
            "{why} stays: {:?}",
            kept.files_of(one.id)
        );
    }
    "removing/<mark>.jsonl"
}

/// `removing/<mark>.lock` with no mark file: 30 days by its ULID, and never while it is held.
#[cfg(unix)]
fn locks_with_no_mark() -> &'static str {
    let kept = Kept::new();
    let records = kept.records();
    let id = |ms: u64, n: u128| ulid::Ulid::from_parts(ms, n);
    let (over, under) = (id(NOW - 30 * DAY - HOUR, 1), id(NOW - 30 * DAY + HOUR, 2));
    let held = id(NOW - 90 * DAY, 3);
    drop(records.lock_id(over).unwrap().expect("free"));
    drop(records.lock_id(under).unwrap().expect("free"));
    let holding = records.lock_id(held).unwrap().expect("free");

    kept.pass_at(NOW);

    assert_eq!(kept.files_of(over), names([]), "over 30 days old");
    assert_eq!(kept.files_of(under), names([".lock"]), "under 30 days old");
    assert_eq!(kept.files_of(held), names([".lock"]), "held by another");
    drop(holding);
    "removing/<mark>.lock"
}

/// `trash/<mark>.manifest`: a set-aside mark and its manifest are kept while the entry exists, at
/// any age, and go once it is gone.
#[cfg(unix)]
fn set_aside_manifests() -> &'static str {
    use purlis_core::sweep::{Place, PlaceRoot, SetAsideWhy, Step, trash};
    let kept = Kept::new();
    let born = NOW - 90 * DAY;
    let id = ulid::Ulid::from_parts(born, 1);
    let place = format!("trash/{id}/aside");
    let aside = kept.marked(
        "aside",
        born,
        1,
        vec![Step::SetAside {
            ts: crate::sweep::expiry::time(born).to_string(),
            at: Place {
                at: PlaceRoot::State,
                path: place.clone(),
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        }],
    );
    trash::keep_manifest(&kept.state, id, b"a manifest").unwrap();
    let entry = kept.state.join(place);
    purlis_same_user::PrivateDirectory::open(&entry).unwrap();
    let manifest = kept.state.join("trash").join(format!("{id}.manifest"));

    kept.pass_at(NOW);
    assert!(manifest.is_file(), "kept while the entry is there");
    assert!(kept.files_of(aside.id).contains(".jsonl"), "and its mark");

    std::fs::remove_dir_all(entry).unwrap();
    kept.pass_at(NOW);
    assert!(!manifest.exists(), "gone once the entry is");
    assert_eq!(kept.files_of(aside.id), names([]), "and its mark");
    "trash/<mark>.manifest"
}

/// `removing/open/`: rebuilt from the marks. One of a mark that is open is made again, and one whose
/// mark was read whole and ended is removed. One whose mark cannot be read or has no file stays, and
/// no mark is ended by it.
#[cfg(unix)]
fn open_markers() -> &'static str {
    use purlis_core::sweep::intent::MarkFile;
    let kept = Kept::new();
    let open = kept.marked("open", NOW - DAY, 1, vec![]);
    let ended = kept.marked("ended", NOW - DAY, 2, vec![deleted_at(NOW - DAY)]);
    let at = kept.state.join("removing/open/alpha/api");
    std::fs::remove_file(at.join("open")).expect("the mark's marker");
    std::fs::write(at.join("ended"), ended.id.to_string()).unwrap();
    let torn = kept.marked("torn", NOW - 90 * DAY, 4, vec![]);
    std::fs::write(kept.records().file_of(torn.id), "{\"v\":1,\n").unwrap();
    let gone = ulid::Ulid::from_parts(NOW - DAY, 3);
    std::fs::write(at.join("gone"), gone.to_string()).unwrap();

    kept.pass_at(NOW);

    assert_eq!(
        std::fs::read_to_string(at.join("open")).unwrap(),
        open.id.to_string(),
        "an open mark's marker is made again"
    );
    assert!(!at.join("ended").exists(), "an ended mark's goes");
    assert!(
        at.join("torn").is_file(),
        "one that cannot be read keeps its"
    );
    assert!(
        at.join("gone").is_file(),
        "and one with no file, for recovery"
    );
    let Some(MarkFile::Lines(lines)) = kept.records().read(open.id).unwrap() else {
        panic!("the open mark reads");
    };
    assert_eq!(lines.len(), 1, "the open mark is as it was");
    "removing/open/"
}

/// A file of `<state>` the pass never expires, whatever its age, and never writes.
#[cfg(unix)]
fn never_expired(name: &str) {
    let kept = Kept::new();
    let file = kept.state.join(name);
    std::fs::write(&file, "kept").unwrap();
    let old = NOW - 400 * DAY;
    kept.marked("ended", old, 1, vec![deleted_at(old)]);
    let was = std::fs::read(&file).unwrap();
    kept.pass_at(NOW);
    assert_eq!(std::fs::read(&file).unwrap(), was, "{name} is as it was");
}

/// `reserve`: one file, kept.
#[cfg(unix)]
fn reserve() -> &'static str {
    never_expired("reserve");
    "reserve"
}

/// `clock.json`: one small file, written by each run and never expired.
#[cfg(unix)]
fn clock() -> &'static str {
    let kept = Kept::new();
    kept.pass_at(NOW);
    let written = std::fs::read(kept.state.join("clock.json")).expect("kept");
    assert!(written.len() < 200, "one record, never a log");
    "clock.json"
}

/// `sweep-consent.json`: the person's answer, never expired.
#[cfg(unix)]
fn sweep_consent() -> &'static str {
    never_expired("sweep-consent.json");
    "sweep-consent.json"
}

/// `folders-seen.json`: bounded to the folders git lists. A folder git no longer lists, and one
/// of a workspace or a repo that is gone, loses its entry; what cannot be asked about keeps its.
#[cfg(unix)]
fn folders_seen() -> &'static str {
    use purlis_core::sweep::small::{self, Small};
    use std::collections::BTreeMap;
    let f = crate::support::plane_with_clone("api");
    crate::sweep::cut(&f.plane, &f.ws, &f.repo, "there");
    let broken = f.workspace().join("broken");
    std::fs::create_dir_all(broken.join(".git")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().canonicalize().unwrap().join("state");
    let seen = |keys: &[&str]| -> BTreeMap<String, serde_json::Value> {
        keys.iter()
            .map(|key| {
                (
                    (*key).to_owned(),
                    serde_json::json!({"stood": "2025-11-01T00:00:00Z"}),
                )
            })
            .collect()
    };
    let stays = ["alpha/api/there", "alpha/broken/one", "not a folder"];
    let goes = ["alpha/api/gone", "alpha/never/one", "beta/api/one"];
    small::write(
        &state,
        Small::FoldersSeen,
        &seen(&[&stays[..], &goes[..]].concat()),
    )
    .unwrap();

    pass_at(&state, &f.plane, NOW);

    let after: BTreeMap<String, serde_json::Value> = small::read(&state, Small::FoldersSeen);
    assert_eq!(after, seen(&stays), "only what git no longer lists goes");
    "folders-seen.json"
}

#[cfg(unix)]
#[test]
fn broken_restore_for_ever_restore_records() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("restore for ever");
    restore_records();
}

#[cfg(unix)]
#[test]
fn broken_restore_early_restore_records() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("restore early");
    restore_records();
}

#[cfg(unix)]
#[test]
fn broken_month_for_ever_removed_folders() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("month for ever");
    removed_folders();
}

#[cfg(unix)]
#[test]
fn broken_month_early_removed_folders() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("month early");
    removed_folders();
}

#[cfg(unix)]
#[test]
fn broken_mark_for_ever_ended_marks() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("mark for ever");
    ended_marks();
}

#[cfg(unix)]
#[test]
fn broken_mark_early_ended_marks() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("mark early");
    ended_marks();
}

#[cfg(unix)]
#[test]
fn broken_lock_for_ever_locks_with_no_mark() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("lock for ever");
    locks_with_no_mark();
}

#[cfg(unix)]
#[test]
fn broken_lock_early_locks_with_no_mark() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("lock early");
    locks_with_no_mark();
}

#[cfg(unix)]
#[test]
fn broken_lock_held_locks_with_no_mark() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("lock held");
    locks_with_no_mark();
}

#[cfg(unix)]
#[test]
fn broken_manifest_for_ever_set_aside_manifests() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("manifest for ever");
    set_aside_manifests();
}

#[cfg(unix)]
#[test]
fn broken_manifest_early_set_aside_manifests() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("manifest early");
    set_aside_manifests();
}

#[cfg(unix)]
#[test]
fn broken_marker_for_ever_open_markers() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("marker for ever");
    open_markers();
}

#[cfg(unix)]
#[test]
fn broken_marker_early_open_markers() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("marker early");
    open_markers();
}

#[cfg(unix)]
#[test]
fn broken_reserve_reserve() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("reserve");
    reserve();
}

#[cfg(unix)]
#[test]
fn broken_log_clock() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("log");
    clock();
}

#[cfg(unix)]
#[test]
fn broken_clock_goes_clock() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("clock goes");
    clock();
}

#[cfg(unix)]
#[test]
fn broken_consent_sweep_consent() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("consent");
    sweep_consent();
}

#[cfg(unix)]
#[test]
fn broken_seen_for_ever_folders_seen() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("seen for ever");
    folders_seen();
}

#[cfg(unix)]
#[test]
fn broken_seen_early_folders_seen() {
    purlis_core::unsteered!();
    purlis_core::sweep::broken::now("seen early");
    folders_seen();
}
