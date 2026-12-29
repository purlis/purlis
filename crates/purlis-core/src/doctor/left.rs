// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `removed folders`: what purlis left behind when it removed folders (R-501's A4 part, A4.2b,
//! #8160; design §10, D24.6, B-12), in window words. **Shown only when there is one**:
//!
//! - **Folders purlis began to remove and left**, with each one's path and size and "Look
//!   inside, then delete them yourself.": a trash entry with no mark, or whose mark did not end
//!   `removed`, or cannot be read, or ended `removed` where the deleting child refuses it (#9065's
//!   item 3), in either trash place. A set-aside entry is listed apart, with its path and no
//!   delete advice: its notice says what to do (R-628). From a chat, whose sandbox denies the
//!   trash to a read, the row says it cannot read it, and never a count.
//! - **Something is where a removed folder was**: a directory at a branch-folder place whose
//!   name is a piece in Removed or in an open mark, and that git does not list.
//! - **Why purlis removes none by itself here** (F2.2, R-190), where something is wrong: the one
//!   cause a run reads of its own stores ([`crate::sweep::Because::of_records`]). A choice of the
//!   person's is no row.
//! - **Folders are deleted at normal priority**: the deleting queue found the background class
//!   refused ([`crate::sweep::small::Priority`]).
//!
//! purlis leaves every one of these alone: nothing here deletes or writes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::{Doctor, Row};
use crate::sweep::intent::{MarkFile, StateRecords};
use crate::sweep::small::{self, Priority, Small};
use crate::sweep::{Because, Limits, Step, StepKind, removed::Removed, trash};

const NAME: &str = "removed folders";

/// The leftovers row's advice, said once over the paths.
const LOOK_INSIDE: &str = "Look inside, then delete them yourself.";

/// What the leftovers row says from a chat.
const FROM_A_CHAT: &str = "purlis cannot read this from a chat";

/// What the priority row says.
const NORMAL_PRIORITY: &str =
    "Folders are deleted at normal priority: this system refused the background class.";

pub(super) fn rows(d: &Doctor) -> Vec<Row> {
    // A chat's sandbox denies the app state and the data home that names it, so a read there
    // would only go quiet (a denied look, a denied file read as empty, a denial that reads as
    // nothing there): it says so once, for all three rows, before it looks at anything.
    if d.confined {
        return vec![Row::warn(
            NAME,
            FROM_A_CHAT,
            "Run `purlis doctor` in your own terminal to see what purlis left in its trash.",
        )];
    }
    if !crate::appstate::kept_here(&d.root) {
        return proposes(&Because::NoDataFolder).into_iter().collect();
    }
    let Some(state) = crate::appstate::dir(&d.root)
        .filter(|state| std::fs::symlink_metadata(state).is_ok_and(|meta| meta.is_dir()))
    else {
        return Vec::new();
    };
    let records = StateRecords::reading(&state, &d.root);
    let depth = Limits::default().manifest_depth;
    let mut rows = leftovers(d, &state, &records, depth);
    rows.extend(proposes(&match may_be_written(&state) {
        Ok(()) => Because::of_records(&records),
        Err(why) => Because::StateUnwritable(why.to_string()),
    }));
    rows.extend(where_removed(d, &state, &records, depth));
    let priority: Priority = small::read(&state, Small::DeletingPriority);
    if priority.plain.is_some() {
        rows.push(Row::warn(NAME, NORMAL_PRIORITY, ""));
    }
    rows
}

/// Whether purlis's app can write its records in `state`, told as the app tells it: its lock
/// file opens for writing. Nothing is written, and one not made yet says nothing.
fn may_be_written(state: &Path) -> std::io::Result<()> {
    let lock = state.join(crate::sweep::sweeper::LOCK_FILE);
    match std::fs::OpenOptions::new().write(true).open(lock) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// The row of why purlis only proposes here; none where it is the person's to choose.
fn proposes(because: &Because) -> Option<Row> {
    Some(Row::warn(NAME, because.in_doctor()?, ""))
}

/// The leftovers rows: the count with its advice, each path with its size, then each set-aside
/// entry with its path alone.
fn leftovers(d: &Doctor, state: &Path, records: &StateRecords, depth: usize) -> Vec<Row> {
    let project = crate::names::state(&d.root);
    let data = crate::appstate::data_home(&d.root);
    let left = match trash::left(&[state, &project], records, data.as_deref(), depth) {
        Ok(left) => left,
        Err(why) => {
            return vec![Row::warn(
                NAME,
                format!("purlis could not read its trash: {why}"),
                "Check that the folder is yours, not a link, and that only you can open it.",
            )];
        }
    };
    let mut rows = Vec::new();
    if !left.leftovers.is_empty() {
        rows.push(Row::warn(
            NAME,
            format!(
                "Folders purlis began to remove and left: {}",
                left.leftovers.len()
            ),
            LOOK_INSIDE,
        ));
        rows.extend(left.leftovers.iter().map(|one| {
            let size = match (&one.unread, one.bytes) {
                (Some(why), _) => format!("purlis could not read it: {why}"),
                (None, Some(bytes)) => crate::browserfiles::bytes_said(bytes),
                (None, None) => "size unknown".to_owned(),
            };
            Row::warn(NAME, format!("{} · {size}", one.path.display()), "")
        }));
    }
    rows.extend(left.set_aside.iter().map(|path| {
        Row::warn(
            NAME,
            format!("{}: set aside, see the notice", path.display()),
            "",
        )
    }));
    rows
}

/// The rows of directories at a removed folder's place that git does not list.
fn where_removed(d: &Doctor, state: &Path, records: &StateRecords, depth: usize) -> Vec<Row> {
    let mut pieces: BTreeSet<(String, String, String)> = BTreeSet::new();
    if let Ok(every) = Removed::at(state).every_entry() {
        pieces.extend(
            every
                .into_iter()
                // A clearing removed no folder.
                .filter(|(_, entry)| {
                    !matches!(
                        entry.why,
                        crate::sweep::RemovedWhy::BuildOutputsCleared { .. }
                    )
                })
                .map(|(ws, entry)| (ws, entry.repo, entry.piece)),
        );
    }
    if let Ok(marks) = records.marks() {
        pieces.extend(
            marks
                .into_iter()
                .filter_map(|(_, read)| open_mark_piece(read)),
        );
    }
    let mut listed: BTreeMap<(String, String), Option<Vec<String>>> = BTreeMap::new();
    let mut found: Vec<PathBuf> = Vec::new();
    for (ws, repo, piece) in pieces {
        let Ok(path) = crate::worktree::path_for(&d.root, &ws, &repo, &piece) else {
            continue;
        };
        if !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) {
            continue;
        }
        let names = listed.entry((ws.clone(), repo.clone())).or_insert_with(|| {
            crate::worktree::list(&d.root, &ws, &repo)
                .ok()
                .map(|listed| listed.into_iter().map(|one| one.piece).collect())
        });
        // Where git cannot answer, nothing is said of what it would list.
        if names.as_ref().is_some_and(|names| !names.contains(&piece)) {
            found.push(path);
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![Row::warn(
        NAME,
        format!("Something is where a removed folder was: {}", found.len()),
        "",
    )];
    rows.extend(found.iter().map(|path| {
        let size = trash::size_of(path, depth).map_or_else(
            || "size unknown".to_owned(),
            crate::browserfiles::bytes_said,
        );
        Row::warn(NAME, format!("{} · {size}", path.display()), "")
    }));
    rows
}

/// The folder an open removal mark names, as `(workspace, repo, piece)`: a mark with no
/// `removed` whose last step (a `forward_failed` aside) is not `released` or `deleted`.
fn open_mark_piece(read: MarkFile) -> Option<(String, String, String)> {
    let MarkFile::Lines(lines) = read else {
        return None;
    };
    let Some(Step::Marked(marked)) = lines.first().map(|line| &line.step) else {
        return None;
    };
    let removed = lines
        .iter()
        .any(|line| line.step.kind() == StepKind::Removed);
    let last = crate::sweep::intent::last_step(&lines).map(|line| line.step.kind());
    if removed || matches!(last, Some(StepKind::Released | StepKind::Deleted)) {
        return None;
    }
    Some((marked.ws.clone(), marked.repo.clone(), marked.piece.clone()))
}
