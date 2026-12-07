// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removed** (R1.1, #8139, design §3.6): monthly append-only files under the newline rule,
//! their reader, their expiry, the small files beside them, and the fake `Records` the removal
//! path's tests run on. Every test here is named for the sweep, so the no-sleep lint reads it
//! (R-606).

use std::path::PathBuf;

use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{BranchFate, LastCommit, RemovedLine, RemovedWhy, Trigger};

mod a_month_file_is_deleted_whole_once_its_month_ended_thirty_days_ago;
mod a_reader_joins_later_lines_to_one_entry;
mod a_removed_line_lands_in_the_month_file_of_its_time;
mod a_removed_line_round_trips_design_3_6_s_example;
mod a_removed_line_that_does_not_parse_is_skipped_and_counted;
mod an_append_cut_short_by_a_full_disk_leaves_the_file_as_it_was;
mod bytes_freed_is_the_deleted_size_never_a_change_in_free_space;
mod every_trigger_writes_its_own_string;
mod reading_removed_writes_nothing_and_one_bad_file_hides_nothing;
mod removed_files_survive_torn_and_foreign_lines;
mod removed_is_private_and_follows_no_link;
mod the_clone_s_state_is_its_app_state;
mod the_fake_records_fails_at_step_n_and_holds_a_mark_s_lock;
mod the_hidden_ref_is_always_derived_from_the_id;
mod the_model_carries_no_trigger;
mod the_small_state_files_read_unreadable_as_empty_and_write_by_rename;

/// The workspace every test here writes.
pub const WS: &str = "smart-ide";

/// The time `at` names (RFC 3339).
pub fn time(at: &str) -> jiff::Timestamp {
    at.parse().expect("a time")
}

/// A mark's id of the time `at`, its random part `n`.
pub fn id_at(at: &str, n: u128) -> ulid::Ulid {
    let ms = u64::try_from(time(at).as_millisecond()).expect("after 1970");
    ulid::Ulid::from_parts(ms, n)
}

/// A Removed line of a removal at `at`, its mark minted then.
pub fn line_at(at: &str, n: u128) -> RemovedLine {
    RemovedLine {
        v: 1,
        id: id_at(at, n),
        ts: at.to_owned(),
        repo: "purlis".to_owned(),
        title: Some("Fix the merge queue retry".to_owned()),
        branch_name: format!("fix-{n}"),
        piece: format!("fix-{n}"),
        base: "main".to_owned(),
        last_commit: LastCommit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 1_400_000_000,
        why: RemovedWhy::PrMerged {
            number: 8015,
            forge: "github".to_owned(),
        },
        trigger: Trigger::PrMergeSeen(8015),
        branch: BranchFate::Kept,
        bytes_freed: None,
    }
}

/// A `<state>` of its own, and Removed in it.
pub fn store() -> (tempfile::TempDir, Removed) {
    let dir = tempfile::tempdir().expect("a folder");
    let state = std::fs::canonicalize(dir.path())
        .expect("real")
        .join("state");
    let removed = Removed::at(&state);
    (dir, removed)
}

/// `ws`'s month file `month` (`yyyy-mm`).
pub fn month_file(removed: &Removed, month: &str) -> PathBuf {
    removed.folder().join(WS).join(format!("{month}.jsonl"))
}

/// The thirty days Removed keeps.
pub fn keep_for() -> std::time::Duration {
    purlis_core::sweep::Limits::default().keep_for
}
