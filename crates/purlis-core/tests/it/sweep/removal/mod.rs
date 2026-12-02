// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A finished folder is removed under the claims lock** (A2.2, #8142, design §3.4): steps 1 to
//! 6 and 12 to 15, today's guarded removal standing in for steps 7 to 11. Real git, on a plane
//! with one clone. Every test here is named for the sweep, so the no-sleep lint reads it
//! (R-606): who is open is scripted by its call, and a wait is counted in turns, never a clock.

use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{self, Folder, Judge, Mark, Memory, Mode, Scope, Step, StepKind};

use super::super::support;

mod a_brokered_prune_keeps_a_folder_a_chat_stands_in;
mod a_brokered_prune_writes_only_what_the_app_read;
mod a_chat_opening_after_the_first_read_keeps_the_folder;
mod a_crash_in_steps_fourteen_and_fifteen_rolls_forward_once;
mod a_crash_or_a_full_disk_after_git_removes_the_folder_is_rolled_forward;
mod a_folder_that_changed_after_its_mark_is_released_at_step_nine;
mod a_holder_task_or_link_found_at_step_six_releases_the_mark;
mod a_record_that_cannot_be_read_keeps_the_folder;
mod an_older_purlis_tidies_beside_the_new_records;
mod every_removal_path_takes_the_mark_the_line_and_the_hidden_ref;
mod steps_two_to_five_start_no_process_and_ask_no_host;
mod ten_concurrent_removals_all_finish;
mod the_claims_lock_is_held_over_no_process;
mod the_explorer_s_remove_refuses_an_unfinished_folder_and_keeps_its_ignored_files;
mod the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch;

/// The person's Remove of a finished folder.
pub fn you() -> Mode {
    Mode::You {
        judge: Judge::Finished,
    }
}

/// `f`'s folder `piece`, as the sweep names it.
pub fn folder(f: &support::Fixture, piece: &str) -> Folder {
    Folder {
        ws: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    }
}

/// A plain folder `name` of `f`'s clone, cut from its HEAD: finished, on its base.
pub fn cut(f: &support::Fixture, name: &str) -> PathBuf {
    super::cut(&f.plane, &f.ws, &f.repo, name)
}

/// Every folder of `f`'s workspace.
pub fn every(f: &support::Fixture) -> Scope {
    Scope::Every {
        ws: vec![f.ws.clone()],
    }
}

/// The kinds of the steps `records` holds of the marks of `piece`, in order.
pub fn kinds_of(records: &Memory, piece: &str) -> Vec<StepKind> {
    records
        .steps()
        .iter()
        .filter(|(mark, _)| mark.folder.piece == piece)
        .map(|(_, step)| step.kind())
        .collect()
}

/// The marks `records` holds of `piece`, each once.
pub fn marks_of(records: &Memory, piece: &str) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for (mark, _) in records.steps() {
        if mark.folder.piece == piece && !marks.contains(&mark) {
            marks.push(mark);
        }
    }
    marks
}

/// Who is open: a chat standing in `at`.
pub fn standing_in(at: &Path) -> OpenChats {
    OpenChats {
        stand_at: vec![at.to_path_buf()],
        ..OpenChats::nobody()
    }
}

/// The `removed` lines of the workspace's piece logs that name `piece`.
pub fn removed_in_piece_log(f: &support::Fixture, piece: &str) -> Vec<serde_json::Value> {
    purlis_core::pieces::events(&f.plane, &f.ws)
        .into_iter()
        .filter(|e| {
            e.get("event").and_then(|v| v.as_str()) == Some("removed")
                && e.get("piece").and_then(|v| v.as_str()) == Some(piece)
        })
        .collect()
}

/// A `marked` of `mark` as another removal writes it.
pub fn marked_by_another(mark: &Mark) -> Step {
    Step::Marked(Box::new(sweep::Marked {
        ts: "2026-11-29T09:12:03Z".to_owned(),
        ws: mark.folder.ws.clone(),
        repo: mark.folder.repo.clone(),
        piece: mark.folder.piece.clone(),
        branch: mark.folder.piece.clone(),
        judged_tip: String::new(),
        base: "main".to_owned(),
        fate: sweep::BranchFate::Kept,
        last_commit: sweep::LastCommit {
            sha: String::new(),
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: sweep::RemovedWhy::YouRemoved,
        trigger: sweep::Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: sweep::Writer { pid: 1 },
    }))
}
