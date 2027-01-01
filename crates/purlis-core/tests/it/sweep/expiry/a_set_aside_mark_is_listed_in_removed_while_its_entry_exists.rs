// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-584: a set-aside mark is listed in Removed while its entry exists** (ledger C-20, design
//! §3.4, §3.6, D17.8): its line is rebuilt from the mark once the month file's is gone or older
//! than the 30 days shown, with where its folder is and why. It is listed once, goes with its
//! entry, and no month file is rewritten for it.

use std::path::{Path, PathBuf};

use purlis_core::reposmodel::SetAsideNote;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::removed::{self, Clocks, Entry, Removed};
use purlis_core::sweep::{
    BranchFate, BranchOutcome, Limits, Mark, Place, PlaceRoot, Records as _, SetAsideWhy, Step,
};

use super::{DAY, START, files_in, judged, marked, time};

const WS: &str = "alpha";

/// A removal of `piece` `days` before [`START`], its branch deleted, then set aside in the trash:
/// its mark and its entry there.
fn set_aside(records: &StateRecords, piece: &str, days: u64, n: u128) -> (Mark, PathBuf) {
    let born = START - days * DAY;
    let mark = super::mark(WS, piece, born, n);
    let place = format!("trash/{}/{piece}", mark.id);
    let entry = records.state().join(&place);
    for step in [
        marked(&mark),
        Step::Branch {
            fate: BranchOutcome::Deleted,
            why: None,
        },
        Step::Removed {
            ts: time(born).to_string(),
        },
        Step::SetAside {
            ts: time(born).to_string(),
            at: Place {
                at: PlaceRoot::State,
                path: place,
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        },
    ] {
        records.step(&mark, step).unwrap();
    }
    purlis_same_user::PrivateDirectory::open(&entry).unwrap();
    (mark, entry)
}

/// `mark`'s line, as step 14 wrote it in its month's file.
fn line_of(removed: &Removed, mark: &Mark) {
    let line = judged(mark).removed_line(mark.id, BranchFate::Deleted);
    removed.append(WS, &line).unwrap();
}

/// What Removed lists of `ws`.
fn listed(records: &StateRecords, ws: &str) -> Vec<Entry> {
    let read = records
        .removed_of(ws, time(START), Limits::default().keep_for)
        .unwrap();
    assert!(read.files.is_empty(), "{:?}", read.files);
    read.entries
}

fn note(entry: &Path) -> Option<SetAsideNote> {
    Some(SetAsideNote {
        why: SetAsideWhy::ChangedAfterRemoval,
        path: entry.display().to_string(),
    })
}

#[test]
fn a_set_aside_mark_is_listed_in_removed_while_its_entry_exists() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().canonicalize().unwrap().join("state");
    let records = StateRecords::at(&state);
    let removed = Removed::at(&state);
    let (lately, lately_at) = set_aside(&records, "lately", 20, 1);
    let (shown, shown_at) = set_aside(&records, "shown", 40, 2);
    let (expired, expired_at) = set_aside(&records, "expired", 70, 3);
    for mark in [&lately, &shown, &expired] {
        line_of(&removed, mark);
    }
    // A removal that ended, as old: nothing keeps it listed.
    let ended = super::mark(WS, "ended", START - 40 * DAY, 4);
    records.step(&ended, marked(&ended)).unwrap();
    for step in [
        Step::Removed {
            ts: time(START - 40 * DAY).to_string(),
        },
        Step::Deleted {
            ts: time(START - 40 * DAY).to_string(),
            bytes: 1,
        },
    ] {
        records.step(&ended, step).unwrap();
    }
    line_of(&removed, &ended);
    let gone = removed::expire(
        &removed,
        time(START),
        Limits::default().keep_for,
        Clocks::Agree,
    )
    .unwrap();
    assert_eq!(gone.gone.len(), 1, "September's file alone: {gone:?}");
    let months = files_in(removed.folder());

    let now = listed(&records, WS);
    assert_eq!(
        now.iter().map(|one| one.id).collect::<Vec<_>>(),
        [lately.id, shown.id, expired.id],
        "each set aside once, the newest first"
    );
    for (entry, at) in now.iter().zip([&lately_at, &shown_at, &expired_at]) {
        assert_eq!(entry.set_aside, note(at), "where it is, and why");
    }
    let rebuilt = &now[2];
    assert_eq!(rebuilt.piece, "expired");
    assert_eq!(rebuilt.branch_name, "expired");
    assert_eq!(rebuilt.title.as_deref(), Some("Fix the merge queue retry"));
    assert_eq!(rebuilt.branch, BranchFate::Deleted, "from its branch line");
    assert_eq!(rebuilt.checkout_bytes, 412_000_000);
    assert_eq!(rebuilt.ts, time(START - 70 * DAY).to_string());
    assert!(listed(&records, "beta").is_empty(), "another workspace's");

    // Removed by hand, its entry lists no longer; the one still in the 30 days shown does, as a
    // removal like any other.
    for entry in [&lately_at, &shown_at, &expired_at] {
        std::fs::remove_dir_all(entry).unwrap();
    }
    let now = listed(&records, WS);
    assert_eq!(
        now.iter().map(|one| one.id).collect::<Vec<_>>(),
        [lately.id]
    );
    assert_eq!(now[0].set_aside, None);
    assert_eq!(files_in(removed.folder()), months, "no month file moved");
}

#[test]
fn broken_not_rebuilt_a_set_aside_mark_is_listed_in_removed_while_its_entry_exists() {
    purlis_core::sweep::broken::now("not rebuilt");
    a_set_aside_mark_is_listed_in_removed_while_its_entry_exists();
}

#[test]
fn broken_listed_for_ever_a_set_aside_mark_is_listed_in_removed_while_its_entry_exists() {
    purlis_core::sweep::broken::now("listed for ever");
    a_set_aside_mark_is_listed_in_removed_while_its_entry_exists();
}
