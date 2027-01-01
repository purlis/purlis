// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A finished folder is removed under the claims lock** (A2.2, #8142, design §3.4): steps 1 to
//! 6 and 12 to 15, today's guarded removal standing in for steps 7 to 11. Real git, on a plane
//! with one clone. Every test here is named for the sweep, so the no-sleep lint reads it
//! (R-606): who is open is scripted by its call, and a wait is counted in turns, never a clock.

use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::filelock::Held;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    self, BranchFate, Folder, Judge, Mark, Memory, Mode, Records, RemovedLine, Scope, Step,
    StepKind, UnreadableMark, Unrecorded,
};

use super::super::support;

mod a_brokered_prune_keeps_a_folder_a_chat_stands_in;
mod a_brokered_prune_writes_only_what_the_app_read;
mod a_chat_opening_after_the_first_read_keeps_the_folder;
mod a_crash_in_steps_fourteen_and_fifteen_rolls_forward_once;
mod a_crash_or_a_full_disk_after_git_removes_the_folder_is_rolled_forward;
mod a_folder_that_changed_after_its_mark_is_released_at_step_nine;
mod a_gone_path_skips_a_marked_folder;
mod a_held_folder_is_never_removed;
mod a_holder_task_or_link_found_at_step_six_releases_the_mark;
mod a_re_cut_at_a_folder_git_is_removing_is_refused;
mod a_re_cut_folder_s_claim_survives_a_roll_forward;
mod a_record_that_cannot_be_read_keeps_the_folder;
mod a_removal_s_line_says_who_asked_and_what_is_known;
mod a_roll_forward_records_the_mark_s_own_actor;
mod a_sibling_another_removal_is_taking_is_read_as_going;
mod a_start_and_a_mark_never_both_proceed;
mod an_older_purlis_tidies_beside_the_new_records;
mod being_removed_refuses_a_chat_s_git;
mod each_reader_gets_its_being_removed_sentence;
mod every_claim_act_on_a_marked_folder_is_refused;
mod every_removal_path_takes_the_mark_the_line_and_the_hidden_ref;
mod production_removes_in_place_until_the_trash_is_on;
mod steps_two_to_five_start_no_process_and_ask_no_host;
mod ten_concurrent_removals_all_finish;
mod the_claims_lock_is_held_over_no_process;
mod the_explorer_s_remove_refuses_an_unfinished_folder_and_keeps_its_ignored_files;
mod the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch;
mod the_terminal_says_a_recorded_removal_in_the_design_s_words;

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

/// `f`'s folder `piece` claimed by a chat no app names as open: one a chat with no id open
/// could have made, so such a chat keeps it (#8867).
pub fn claimed_by_a_chat_not_open(f: &support::Fixture, piece: &str) {
    purlis_core::piececlaim::take(
        &f.plane,
        &purlis_core::worktree::Located {
            workspace: f.ws.clone(),
            repo: f.repo.clone(),
            piece: piece.to_owned(),
        },
        &purlis_core::pieces::Who {
            chat: Some("01NOTOPENBYID".to_owned()),
            ..purlis_core::pieces::Who::here(None, None, None)
        },
        None,
        purlis_core::piececlaim::Act::Update,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    )
    .expect("the chat claims it");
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

/// **The project's own app state, made** as a prune makes it, and its records: the `<state>`
/// whose open markers every reader of the plane `stat`s.
pub fn project_state(f: &support::Fixture) -> (PathBuf, StateRecords) {
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&f.plane, false, false, now).expect("the state is made");
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    let records = StateRecords::at(&state);
    (state, records)
}

/// **`inner`, telling `on` of each step** once it is written, with its mark: the seam a test
/// acts through between a removal's steps, in a fixed order and never by a clock.
pub struct Hooked<'a> {
    pub inner: &'a dyn Records,
    pub on: &'a (dyn Fn(StepKind, &Mark) + Sync),
}

impl Records for Hooked<'_> {
    fn step(&self, mark: &Mark, step: Step) -> std::io::Result<()> {
        let kind = step.kind();
        self.inner.step(mark, step)?;
        (self.on)(kind, mark);
        Ok(())
    }
    fn removed(&self, line: &RemovedLine) -> std::io::Result<()> {
        self.inner.removed(line)
    }
    fn open_marks(&self, ws: &str) -> std::io::Result<Vec<Mark>> {
        self.inner.open_marks(ws)
    }
    fn lock_mark(&self, mark: &Mark) -> std::io::Result<Option<Held>> {
        self.inner.lock_mark(mark)
    }
    fn newer_version(&self) -> std::io::Result<bool> {
        self.inner.newer_version()
    }
    fn unreadable_marks(&self, ws: &str) -> std::io::Result<Vec<UnreadableMark>> {
        self.inner.unreadable_marks(ws)
    }
    fn unrecorded(&self) -> Option<Unrecorded> {
        self.inner.unrecorded()
    }
    fn being_removed(&self, folder: &Folder) -> std::io::Result<bool> {
        self.inner.being_removed(folder)
    }
    fn steps_of(&self, id: ulid::Ulid) -> std::io::Result<Option<Vec<Step>>> {
        self.inner.steps_of(id)
    }
    fn has_removed(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.has_removed(mark)
    }
    fn settle_marker(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.settle_marker(mark)
    }
    fn branch_for(
        &self,
        mark: &Mark,
        fate: BranchFate,
        now: jiff::Timestamp,
    ) -> std::io::Result<()> {
        self.inner.branch_for(mark, fate, now)
    }
    fn restoring(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.restoring(mark)
    }
    fn forget_manifest(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.forget_manifest(mark)
    }

    fn kept_manifest(&self, mark: &Mark, tree: &str) -> std::io::Result<Vec<u8>> {
        self.inner.kept_manifest(mark, tree)
    }

    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> std::io::Result<()> {
        self.inner.keep_manifest(mark, lines)
    }
}

/// The kinds of the steps `records` holds of mark `id`, in order.
pub fn kinds_in(records: &StateRecords, id: ulid::Ulid) -> Vec<StepKind> {
    records
        .steps_of(id)
        .expect("the mark reads")
        .unwrap_or_default()
        .iter()
        .map(Step::kind)
        .collect()
}

/// The ids of the marks `records` holds of `piece`, oldest first.
pub fn marks_in(records: &StateRecords, piece: &str) -> Vec<ulid::Ulid> {
    let mut ids: Vec<ulid::Ulid> = records
        .marks()
        .expect("the marks list")
        .into_iter()
        .filter_map(|(id, file)| match file {
            purlis_core::sweep::intent::MarkFile::Lines(lines) => match lines.first() {
                Some(line) => match &line.step {
                    Step::Marked(marked) if marked.piece == piece => Some(id),
                    _ => None,
                },
                None => None,
            },
            purlis_core::sweep::intent::MarkFile::Unreadable(_) => None,
        })
        .collect();
    ids.sort();
    ids
}

/// A live chat, back in this launch.
pub fn live(id: &str, number: u32) -> purlis_core::piececlaim::Live {
    purlis_core::piececlaim::Live {
        id: id.to_owned(),
        chat: Some(number),
        back: true,
        title: None,
    }
}

/// Chat `number`, whose stable id is `id`, on this machine.
pub fn chat(id: &str, number: u32) -> purlis_core::pieces::Who {
    purlis_core::pieces::Who::here(None, Some(number.to_string()), None).for_chat(Some(id.into()))
}

/// `folder` of `f`, as the claims name it.
pub fn located(f: &support::Fixture, piece: &str) -> purlis_core::worktree::Located {
    purlis_core::worktree::Located {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    }
}
